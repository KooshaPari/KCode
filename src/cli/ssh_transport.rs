//! Native TUI transport over owned, non-interactive OpenSSH connections.
//!
//! The private local socket is only an adapter. Each connection carries the
//! native Request/ServerEvent protocol, not the SDK harness API. Closing it
//! closes SSH and its bridge, never the remote shared daemon.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
};
use tokio::net::{UnixListener, UnixStream};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

mod bridge;
mod handshake;
mod timing;

pub(crate) use bridge::run_stdio;
use bridge::bridge_stream;
use handshake::{read_handshake, verify_daemon_protocol};

const PROTOCOL: u32 = 1;
const HANDSHAKE_LIMIT: usize = 8192;
const STDERR_LIMIT: usize = 16 * 1024;
const STARTUP_TIMEOUT: Duration = Duration::from_secs(30);
const CLOUD_WAKE_TIMEOUT: Duration = Duration::from_secs(150);
const MAX_CONNECTIONS: usize = 32;
const RECONNECT_BACKOFF_MAX: Duration = Duration::from_secs(30);

/// Backoff for failed SSH reconnects. Without it a client that retries
/// promptly (e.g. during a DNS outage) spawns SSH several times a second and
/// floods the log with identical errors.
#[derive(Default)]
struct ReconnectBackoff {
    failures: u32,
    retry_after: Option<std::time::Instant>,
}

impl ReconnectBackoff {
    fn delay(failures: u32) -> Duration {
        let secs = 1u64 << failures.saturating_sub(1).min(5);
        Duration::from_secs(secs).min(RECONNECT_BACKOFF_MAX)
    }
    fn blocked(&self, now: std::time::Instant) -> bool {
        self.retry_after.is_some_and(|at| now < at)
    }
    fn should_defer(&self, now: std::time::Instant, user_requested_retry: bool) -> bool {
        !user_requested_retry && self.blocked(now)
    }
    /// Record a failure. Returns true when it should be logged (first failure,
    /// then every power of two) so long outages produce a handful of lines.
    fn fail(&mut self, now: std::time::Instant) -> bool {
        self.failures = self.failures.saturating_add(1);
        self.retry_after = Some(now + Self::delay(self.failures));
        self.failures.is_power_of_two()
    }
    fn succeed(&mut self) -> Option<u32> {
        let previous = std::mem::take(&mut self.failures);
        self.retry_after = None;
        (previous > 0).then_some(previous)
    }
}

fn private_directory() -> Result<tempfile::TempDir> {
    use std::os::unix::fs::PermissionsExt;
    let permissions = std::fs::Permissions::from_mode(0o700);
    // tempfile's directory default is 0777 subject to umask, unlike its file
    // default. Set the creation mode, so there is no permissive chmod window.
    let directory = tempfile::Builder::new()
        .prefix("kcode-ssh-")
        .permissions(permissions.clone())
        .tempdir()?;
    // Restore owner access even under an unusually restrictive owner umask.
    std::fs::set_permissions(directory.path(), permissions)?;
    Ok(directory)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct NativeHandshake {
    pub kind: String,
    pub protocol: u32,
    pub version: String,
    pub working_dir: String,
    pub socket_path: String,
}

impl NativeHandshake {
    fn verify_target_metadata(&self, observed: &Self) -> Result<()> {
        let changed = if self.working_dir != observed.working_dir {
            Some("workspace")
        } else if self.socket_path != observed.socket_path {
            Some("socket")
        } else if self.version != observed.version {
            Some("bridge version")
        } else {
            None
        };
        if let Some(changed) = changed {
            bail!("SSH reconnect refused: remote {changed} changed; reconnect explicitly")
        }
        Ok(())
    }
}

/// Lifetime guard for the private socket and all its SSH children.
pub(crate) struct NativeSsh {
    _directory: tempfile::TempDir,
    socket: PathBuf,
    host: String,
    handshake: NativeHandshake,
    stop: watch::Sender<bool>,
    manager: Option<JoinHandle<()>>,
}

impl NativeSsh {
    pub async fn connect_with_workspace(
        host: &str,
        remote_binary: &str,
        daemon_socket: Option<&str>,
        remote_working_dir: Option<&str>,
    ) -> Result<Self> {
        let mut options = SshOptions::new(host, remote_binary)?;
        if daemon_socket
            .is_some_and(|socket| socket.is_empty() || socket.chars().any(char::is_control))
        {
            bail!(
                "remote daemon socket must be a literal nonempty path without control characters"
            );
        }
        options.daemon_socket = daemon_socket.map(str::to_owned);
        if remote_working_dir
            .is_some_and(|path| path.is_empty() || path.chars().any(char::is_control))
        {
            bail!(
                "remote working directory must be a literal nonempty path without control characters"
            );
        }
        options.working_dir = remote_working_dir.map(str::to_owned);
        let probe = SshConnection::connect(&options).await?;
        let handshake = probe.handshake.clone();
        // Keep reconnects on the workspace already resolved and verified by remote --cwd.
        options.working_dir = Some(handshake.working_dir.clone());

        let directory = private_directory()?;
        let socket = directory.path().join("native.sock");
        let listener = UnixListener::bind(&socket)?;
        let (stop, stopped) = watch::channel(false);
        let manager = tokio::spawn(accept_connections(listener, options, handshake.clone(), stopped, Some(probe)));
        Ok(Self {
            _directory: directory,
            socket,
            host: host.into(),
            handshake,
            stop,
            manager: Some(manager),
        })
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket
    }
    pub fn host(&self) -> &str {
        &self.host
    }
    pub fn handshake(&self) -> &NativeHandshake {
        &self.handshake
    }
    pub fn remote_working_dir(&self) -> &str {
        &self.handshake.working_dir
    }

    /// Close and reap owned SSH children before the Tokio runtime shuts down.
    /// Keep the guard outside a signal/TUI select and await this on either exit.
    pub async fn close(&mut self) -> Result<()> {
        let _ = self.stop.send(true);
        let _ = std::fs::remove_file(&self.socket);
        let Some(mut manager) = self.manager.take() else {
            return Ok(());
        };
        match tokio::time::timeout(Duration::from_secs(5), &mut manager).await {
            Ok(result) => result.context("native SSH cleanup task failed"),
            Err(_) => {
                // Dropping the manager's JoinSet drops every owned-child guard.
                manager.abort();
                let _ = manager.await;
                bail!("native SSH cleanup timed out; owned child tasks were aborted")
            }
        }
    }
}

impl Drop for NativeSsh {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
        // Remove the address immediately so nobody can dial after guard drop.
        let _ = std::fs::remove_file(&self.socket);
    }
}

#[derive(Clone)]
struct SshOptions {
    host: String,
    remote_binary: String,
    daemon_socket: Option<String>,
    working_dir: Option<String>,
}

impl SshOptions {
    fn new(host: &str, remote_binary: &str) -> Result<Self> {
        let valid_user = |s: &str| {
            !s.is_empty()
                && !s.starts_with('-')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        };
        let hostname = match host.split_once('@') {
            Some((user, hostname)) if valid_user(user) => hostname,
            Some(_) => bail!("invalid SSH user in host"),
            None => host,
        };
        if hostname.is_empty()
            || hostname.starts_with('-')
            || !hostname
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-:[]%".contains(&b))
        {
            bail!("invalid SSH host: use a configured alias, hostname, or user@host");
        }
        if remote_binary.is_empty()
            || remote_binary.starts_with('-')
            || remote_binary.chars().any(char::is_control)
        {
            bail!(
                "remote binary must be an executable name or literal path without control characters"
            );
        }
        Ok(Self {
            host: host.into(),
            remote_binary: remote_binary.into(),
            daemon_socket: None,
            working_dir: None,
        })
    }

    fn command(&self) -> Command {
        let mut command = Command::new("ssh");
        let mut managed_config = false;
        if let Some(id) = super::cloud_ephemeral::host_id(&self.host) {
            // The caller validates/prepares this private config before connecting.
            // Never fall through to the persistent host's SSH identity.
            if let Ok(path) = super::cloud_ephemeral::ssh_config_path(id) {
                command.arg("-F").arg(path);
            }
        } else if super::cloud_managed::is_managed(&self.host)
            && let Ok(args) = super::cloud_managed::ssh_args()
        {
            command.args(args);
            managed_config = true;
        }
        configure_transport(&mut command, managed_config);
        let binary = format!("'{}'", self.remote_binary.replace('\'', "'\\''"));
        let socket = self
            .daemon_socket
            .as_ref()
            .map(|socket| format!(" --socket '{}'", socket.replace('\'', "'\\''")))
            .unwrap_or_default();
        let cwd = self
            .working_dir
            .as_ref()
            .map(|path| format!(" --cwd '{}'", path.replace('\'', "'\\''")))
            .unwrap_or_default();
        let remote = format!(
            "PATH=\"$HOME/.local/bin:$HOME/.cargo/bin:$PATH\"; export PATH; exec {binary} --no-update --no-selfdev{socket}{cwd} server stdio"
        );
        command.arg("--").arg(&self.host).arg(remote);
        command
    }
}

fn configure_transport(command: &mut Command, managed_config: bool) {
    command.args([
        "-T",
        "-C",
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "ForwardAgent=no",
        "-o",
        "ClearAllForwardings=yes",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=2",
        "-o",
        "PermitLocalCommand=no",
        "-o",
        "ForkAfterAuthentication=no",
        "-o",
        "StdinNull=no",
        "-o",
        "RemoteCommand=none",
        "-o",
        "SessionType=default",
        "-o",
        "ControlMaster=no",
        "-o",
        "ControlPersist=no",
        "-o",
        "ConnectTimeout=30",
    ]);
    // Only the generated managed config has an account/API-scoped path in
    // a private directory. Borrow an existing master, never create one or
    // send it exit/stop commands. The owned child is just its session client.
    // With no master, ControlMaster=no falls back to an owned direct SSH.
    // Compression on a borrowed master is determined when it was created.
    if !managed_config {
        command.args(["-S", "none"]);
    }
}

struct OwnedChild(Child);
impl OwnedChild {
    fn kill(&mut self) {
        if let Some(pid) = self.0.id() {
            // Only the dedicated group we created, including ProxyCommand helpers.
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
            let _ = self.0.start_kill();
        }
    }
}
impl Drop for OwnedChild {
    fn drop(&mut self) {
        self.kill();
    }
}

struct SshConnection {
    child: OwnedChild,
    reader: BufReader<ChildStdout>,
    writer: ChildStdin,
    stderr: Arc<Mutex<Vec<u8>>>,
    stderr_task: JoinHandle<()>,
    handshake: NativeHandshake,
}

impl SshConnection {
    async fn connect(options: &SshOptions) -> Result<Self> {
        // Waking cloud hosts and starting their daemon exceeds the plain SSH deadline.
        let cloud = super::cloud_managed::is_managed(&options.host)
            || super::cloud_ephemeral::host_id(&options.host).is_some();
        let (deadline, attempts) = if cloud {
            (CLOUD_WAKE_TIMEOUT, 2)
        } else {
            (STARTUP_TIMEOUT, 1)
        };
        let mut last = anyhow::anyhow!("no SSH connection attempt was made");
        for _ in 0..attempts {
            // Sessions on the shared master skip authorization and key exchange.
            super::cloud_mux::ensure(&options.host, deadline).await;
            match Self::spawn(options.command(), deadline).await {
                Ok(connection) => return Ok(connection),
                Err(error) => last = error,
            }
        }
        Err(last.context(format!("connecting native Jcode on {}", options.host)))
    }

    async fn spawn(command: Command, deadline: Duration) -> Result<Self> {
        let mut timing = timing::StartupTiming::new();
        let mut connection = Self::spawn_process(command)?;
        if let Err(error) = connection.establish(deadline).await {
            connection.shutdown().await;
            return Err(error.context(connection.diagnostic()));
        }
        timing.success();
        Ok(connection)
    }

    fn spawn_process(mut command: Command) -> Result<Self> {
        command.as_std_mut().process_group(0);
        #[cfg(target_os = "linux")]
        {
            let parent_pid = std::process::id();
            // SIGKILL/process::exit skip guards, so bind SSH lifetime to this UI.
            unsafe {
                command.as_std_mut().pre_exec(move || {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    if libc::getppid() as u32 != parent_pid {
                        libc::raise(libc::SIGKILL);
                    }
                    Ok(())
                });
            }
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = OwnedChild(command.spawn().context("starting system ssh")?);
        let reader = BufReader::new(child.0.stdout.take().context("SSH stdout missing")?);
        let writer = child.0.stdin.take().context("SSH stdin missing")?;
        let mut stderr_pipe = child.0.stderr.take().context("SSH stderr missing")?;
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let buffer = Arc::clone(&stderr);
        let stderr_task = tokio::spawn(async move {
            let mut chunk = [0u8; 4096];
            while let Ok(n) = stderr_pipe.read(&mut chunk).await {
                if n == 0 {
                    break;
                }
                if let Ok(mut bytes) = buffer.lock() {
                    bytes.extend_from_slice(&chunk[..n]);
                    if bytes.len() > STDERR_LIMIT {
                        let excess = bytes.len() - STDERR_LIMIT;
                        bytes.drain(..excess);
                    }
                }
            }
        });
        Ok(Self {
            child,
            reader,
            writer,
            stderr,
            stderr_task,
            handshake: NativeHandshake {
                kind: String::new(),
                protocol: 0,
                version: String::new(),
                working_dir: String::new(),
                socket_path: String::new(),
            },
        })
    }

    async fn establish(&mut self, deadline: Duration) -> Result<()> {
        self.handshake = tokio::time::timeout(deadline, read_handshake(&mut self.reader))
            .await
            .context("SSH startup/handshake timed out")??;
        Ok(())
    }

    fn diagnostic(&self) -> String {
        let stderr = self
            .stderr
            .lock()
            .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
            .unwrap_or_default();
        format!(
            "Native SSH connection closed. Verify SSH credentials/known_hosts and remote `jcode server stdio` support. {stderr}"
        )
    }

    async fn shutdown(&mut self) {
        self.child.kill();
        let _ = tokio::time::timeout(Duration::from_secs(2), self.child.0.wait()).await;
        if tokio::time::timeout(Duration::from_millis(100), &mut self.stderr_task)
            .await
            .is_err()
        {
            self.stderr_task.abort();
        }
    }
}

impl Drop for SshConnection {
    fn drop(&mut self) {
        self.stderr_task.abort();
    }
}

async fn forward_matching_connection(
    stream: UnixStream,
    mut ssh: SshConnection,
    expected: &NativeHandshake,
    mut stopped: watch::Receiver<bool>,
) -> Result<()> {
    if let Err(error) = expected.verify_target_metadata(&ssh.handshake) {
        eprintln!("{error:#}");
        ssh.shutdown().await;
        return Err(error);
    }
    let (mut read, mut write) = stream.into_split();
    let outcome = tokio::select! {
        biased;
        _ = stopped.changed() => Ok(0),
        result = tokio::io::copy(&mut read, &mut ssh.writer) => result,
        result = tokio::io::copy(&mut ssh.reader, &mut write) => result,
    };
    ssh.shutdown().await;
    if let Err(error) = outcome {
        bail!("native SSH stream failed: {error}; {}", ssh.diagnostic());
    }
    Ok(())
}

async fn accept_connections(
    listener: UnixListener,
    options: SshOptions,
    expected: NativeHandshake,
    mut stopped: watch::Receiver<bool>,
    mut initial: Option<SshConnection>,
) {
    let mut connections = JoinSet::new();
    let backoff = Arc::new(Mutex::new(ReconnectBackoff::default()));
    loop {
        tokio::select! {
            biased;
            _ = stopped.changed() => break,
            Some(_) = connections.join_next(), if !connections.is_empty() => {},
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else { break; };
                if connections.len() >= MAX_CONNECTIONS { continue; }
                let user_requested_retry = crate::tui::take_immediate_ssh_reconnect_request();
                if backoff.lock().map(|b| b.should_defer(std::time::Instant::now(), user_requested_retry)).unwrap_or(false) {
                    // Drop the stream: the client sees a closed connection and retries later.
                    continue;
                }
                let backoff = backoff.clone();
                let options = options.clone();
                let expected = expected.clone();
                let mut stopped = stopped.clone();
                let initial = initial.take();
                connections.spawn(async move {
                    let established = initial.is_some();
                    if !established { super::cloud_mux::ensure(&options.host, STARTUP_TIMEOUT).await; }
                    let mut ssh = match initial.map(Ok).unwrap_or_else(|| SshConnection::spawn_process(options.command())) {
                        Ok(ssh) => ssh,
                        Err(error) => {
                            let (log, failures) = record_reconnect_failure(&backoff);
                            if log { crate::logging::warn(&format!("Native SSH reconnect failed (attempt {failures}, backing off): {error:#}")); }
                            return;
                        }
                    };
                    let connected = tokio::select! {
                        biased;
                        _ = stopped.changed() => None,
                        connected = async { if established { Ok(()) } else { ssh.establish(STARTUP_TIMEOUT).await } } => Some(connected),
                    };
                    if !matches!(connected, Some(Ok(()))) {
                        ssh.shutdown().await;
                        if let Some(Err(error)) = connected {
                            let (log, failures) = record_reconnect_failure(&backoff);
                            if log {
                                crate::logging::warn(&format!("Native SSH reconnect failed (attempt {failures}, backing off): {error:#}; {}", ssh.diagnostic()));
                            }
                        }
                        return;
                    }
                    if let Some(previous) = backoff.lock().ok().and_then(|mut b| b.succeed()) {
                        crate::logging::info(&format!("Native SSH reconnected after {previous} failed attempts"));
                    }
                    let (mut read, mut write) = stream.into_split();
                    let outcome = tokio::select! {
                        biased;
                        _ = stopped.changed() => Ok(0),
                        result = tokio::io::copy(&mut read, &mut ssh.writer) => result,
                        result = tokio::io::copy(&mut ssh.reader, &mut write) => result,
                    };
                    ssh.shutdown().await;
                    if let Err(error) = outcome {
                        crate::logging::warn(&format!("Native SSH stream failed: {error}; {}", ssh.diagnostic()));
                    }
                });
            }
        }
    }
    drop(listener);
    if let Some(mut ssh) = initial.take() {
        ssh.shutdown().await;
    }
    // Guard drop wakes all children, which explicitly kill and reap SSH.
    while connections.join_next().await.is_some() {}
}

fn record_reconnect_failure(backoff: &Mutex<ReconnectBackoff>) -> (bool, u32) {
    match backoff.lock() {
        Ok(mut b) => {
            let log = b.fail(std::time::Instant::now());
            (log, b.failures)
        }
        Err(_) => (true, 0),
    }
}

/// CLI-only stdin/stdout bridge to an already-running persistent native server.
#[cfg(test)]
#[path = "ssh_transport_tests.rs"]
mod tests;
