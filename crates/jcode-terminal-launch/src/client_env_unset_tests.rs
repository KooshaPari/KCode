//! Regression tests for #425: an attached client snapshot that omits a known
//! key must remove the inherited server value from the hook and built-in spawn
//! paths, not merely add the keys it does report.

use super::*;
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

struct KcodeHomeGuard(Option<std::ffi::OsString>);

impl Drop for KcodeHomeGuard {
    fn drop(&mut self) {
        match self.0.take() {
            Some(value) => unsafe { std::env::set_var("KCODE_HOME", value) },
            None => unsafe { std::env::remove_var("KCODE_HOME") },
        }
    }
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kcode-425-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

/// Writes the recording child. It is always invoked as `/bin/sh <script>` so the
/// file needs no execute bit; a literal `chmod` here trips SonarCloud `rust:S2612`.
fn write_child(dir: &Path, record: &Path) -> PathBuf {
    let path = dir.join("child.sh");
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\nprintf '%s' \"${{KCODE_HOME:-<unset>}}\" > {}\n",
            sh_escape(&record.to_string_lossy())
        ),
    )
    .expect("write child");
    path
}

fn wait_for_file(path: &Path) -> String {
    for _ in 0..100 {
        if let Ok(data) = std::fs::read_to_string(path)
            && !data.is_empty()
        {
            return data;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("child did not write {}", path.display());
}

#[test]
fn hook_spawn_removes_server_home_when_attached_snapshot_omits_it() {
    let _lock = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _guard = KcodeHomeGuard(std::env::var_os("KCODE_HOME"));
    unsafe { std::env::set_var("KCODE_HOME", "/tmp/server-store") };

    let dir = scratch_dir("hook");
    let record = dir.join("child.txt");
    let child_path = write_child(&dir, &record);

    // The hook itself is `/bin/sh`, so it runs the script by path: no execute bit needed.
    let command = TerminalCommand::new(child_path, Vec::new())
        .client_terminal_env(vec![("TMUX_PANE".to_string(), "%1".to_string())])
        .kind("swarm-agent");
    let mut hook = build_hook_spawn_command("/bin/sh", &command, &dir).expect("hook command");
    let mut child = hook.spawn().expect("hook spawns");
    child.wait().expect("hook exits");

    assert_eq!(
        wait_for_file(&record),
        "<unset>",
        "hook child must not inherit the server KCODE_HOME when the client snapshot omits it"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn builtin_spawn_removes_server_home_when_attached_snapshot_is_empty() {
    let _lock = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _guard = KcodeHomeGuard(std::env::var_os("KCODE_HOME"));
    unsafe { std::env::set_var("KCODE_HOME", "/tmp/server-store") };

    let dir = scratch_dir("fallback");
    let record = dir.join("child.txt");
    let child_path = write_child(&dir, &record);

    let command = TerminalCommand::new(child_path.clone(), Vec::new())
        .client_terminal_env(Vec::new())
        .kind("swarm-agent");
    // No terminal wrapper here, so hand the script to a shell instead of chmod-ing it.
    let mut cmd = Command::new("/bin/sh");
    cmd.arg(&child_path);
    apply_spawn_metadata(&mut cmd, &command, &dir);
    let mut child = cmd.spawn().expect("fallback child spawns");
    child.wait().expect("fallback child exits");

    assert_eq!(
        wait_for_file(&record),
        "<unset>",
        "an attached-but-empty snapshot must still remove the server KCODE_HOME"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn builtin_spawn_keeps_server_home_when_no_snapshot_attached() {
    let _lock = ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _guard = KcodeHomeGuard(std::env::var_os("KCODE_HOME"));
    unsafe { std::env::set_var("KCODE_HOME", "/tmp/server-store") };

    let dir = scratch_dir("absent");
    let record = dir.join("child.txt");
    let child_path = write_child(&dir, &record);

    // No `.client_terminal_env(...)`: this spawn has no attached client snapshot,
    // so the server-owned KCODE_HOME must remain visible to the child.
    let command = TerminalCommand::new(child_path.clone(), Vec::new()).kind("swarm-agent");
    let mut cmd = Command::new("/bin/sh");
    cmd.arg(&child_path);
    apply_spawn_metadata(&mut cmd, &command, &dir);
    let mut child = cmd.spawn().expect("absent child spawns");
    child.wait().expect("absent child exits");

    assert_eq!(
        wait_for_file(&record),
        "/tmp/server-store",
        "an absent snapshot must leave the server KCODE_HOME visible to the child"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
