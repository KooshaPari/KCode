#![cfg_attr(test, allow(clippy::await_holding_lock))]

use super::runtime::ServerRuntime;
use super::socket::wait_for_existing_server;
use super::{Client, Server, is_server_ready};
use crate::message::{Message, ToolDefinition};
use crate::provider::{EventStream, Provider};
use crate::transport::Listener;
use anyhow::Result;
use async_trait::async_trait;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::Duration;

struct TestProvider;

#[async_trait]
impl Provider for TestProvider {
    async fn complete(
        &self,
        _messages: &[Message],
        _tools: &[ToolDefinition],
        _system: &str,
        _resume_session_id: Option<&str>,
    ) -> Result<EventStream> {
        Err(anyhow::anyhow!(
            "test provider complete should not be called in startup tests"
        ))
    }

    fn name(&self) -> &str {
        "test"
    }

    fn fork(&self) -> Arc<dyn Provider> {
        Arc::new(TestProvider)
    }
}

#[tokio::test]
async fn server_run_reports_live_socket_with_remedies() {
    let _guard = crate::storage::lock_test_env();
    let temp = tempfile::tempdir().expect("tempdir");
    let prev_runtime = std::env::var_os("KCODE_RUNTIME_DIR");
    crate::env::set_var("KCODE_RUNTIME_DIR", temp.path());
    let socket_path = temp.path().join("kcode.sock");
    let debug_socket_path = temp.path().join("kcode-debug.sock");
    let _listener = Listener::bind(&socket_path).expect("bind existing live socket");
    let provider: Arc<dyn Provider> = Arc::new(TestProvider);
    let server = Server::new_with_paths(provider, socket_path, debug_socket_path);

    let error = server
        .run()
        .await
        .expect_err("should refuse live socket takeover");
    let message = format!("{error:#}");
    assert!(
        message.contains("is already listening on"),
        "unexpected error: {message}"
    );
    assert!(
        message.contains("--replace") && message.contains("server stop --force"),
        "error must tell the operator how to take over: {message}"
    );

    if let Some(prev_runtime) = prev_runtime {
        crate::env::set_var("KCODE_RUNTIME_DIR", prev_runtime);
    } else {
        crate::env::remove_var("KCODE_RUNTIME_DIR");
    }
}

#[tokio::test]
async fn is_server_ready_returns_false_immediately_for_missing_socket() {
    let _guard = crate::storage::lock_test_env();
    let temp = tempfile::tempdir().expect("tempdir");
    let socket_path = temp.path().join("missing.sock");

    let ready = tokio::time::timeout(Duration::from_millis(50), is_server_ready(&socket_path))
        .await
        .expect("missing socket probe should return quickly");

    assert!(!ready, "missing socket should not report ready");
}

#[tokio::test]
async fn wait_for_existing_server_tolerates_delayed_listener() {
    let _guard = crate::storage::lock_test_env();
    let temp = tempfile::tempdir().expect("tempdir");
    let socket_path = temp.path().join("kcode.sock");
    let bind_path = socket_path.clone();

    let bind_task = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let listener = Listener::bind(&bind_path).expect("bind delayed listener");
        tokio::time::sleep(Duration::from_millis(200)).await;
        drop(listener);
    });

    let ready = wait_for_existing_server(&socket_path, Duration::from_secs(1)).await;
    assert!(ready, "delayed live listener should be detected");

    bind_task.await.expect("bind task should complete");
}

#[test]
fn server_initializes_schedule_runner_even_when_ambient_disabled() {
    let provider: Arc<dyn Provider> = Arc::new(TestProvider);
    let server = Server::new(provider);

    assert!(
        server.ambient_runner.is_some(),
        "schedule/session tasks need the runner even when ambient is disabled"
    );
}

#[tokio::test]
async fn readiness_probes_do_not_contend_with_group_transfer_admission() {
    let _guard = crate::storage::lock_test_env();
    let temp = tempfile::tempdir().expect("tempdir");
    let socket_path = temp.path().join("jcode.sock");
    let debug_socket_path = temp.path().join("jcode-debug.sock");
    let provider: Arc<dyn Provider> = Arc::new(TestProvider);
    let server = Server::new_with_paths(provider, socket_path.clone(), debug_socket_path.clone());
    let runtime = ServerRuntime::from_server(&server);
    let main_handle = runtime.spawn_main_accept_loop(Listener::bind(&socket_path).unwrap());
    let debug_handle = runtime.spawn_debug_accept_loop(
        Listener::bind(&debug_socket_path).unwrap(),
        std::time::Instant::now(),
    );

    // Deterministically overlap the exact read-only health RPC with exclusive
    // admission, rather than relying on CI to hit the Pong/write-drop race.
    let idle = crate::runtime_activity::global()
        .try_idle()
        .expect("idle runtime");
    for path in [socket_path, debug_socket_path] {
        let mut client = Client::connect_with_path(path).await.unwrap();
        assert!(client.ping().await.expect("read-only Ping during transfer"));
    }
    assert!(server.sessions.read().await.is_empty());
    assert_eq!(*server.client_count.read().await, 0);
    drop(idle);
    assert!(crate::runtime_activity::global().try_idle().is_some());

    runtime.shutdown().await;
    main_handle.await.unwrap();
    debug_handle.await.unwrap();
}

#[tokio::test]
async fn main_accept_loop_reports_exact_runtime_identity() {
    let _guard = crate::storage::lock_test_env();
    let temp = tempfile::tempdir().expect("tempdir");
    let socket_path = temp.path().join("kcode.sock");
    let debug_socket_path = temp.path().join("kcode-debug.sock");
    let provider: Arc<dyn Provider> = Arc::new(TestProvider);
    let server = Server::new_with_paths(provider, socket_path.clone(), debug_socket_path);
    let runtime = ServerRuntime::from_server(&server);
    let listener = Listener::bind(&socket_path).expect("bind main socket");
    let main_handle = runtime.spawn_main_accept_loop(listener);

    let mut client = tokio::time::timeout(
        Duration::from_secs(1),
        Client::connect_with_path(socket_path),
    )
    .await
    .expect("main connect should complete")
    .expect("main client should connect");

    let identity = client
        .ping_identity()
        .await
        .expect("main ping should complete")
        .expect("main ping should return daemon identity");
    assert_eq!(
        identity.version.as_deref(),
        Some(jcode_build_meta::version())
    );
    assert_eq!(
        identity.git_hash.as_deref(),
        Some(jcode_build_meta::git_hash())
    );
    assert_eq!(identity.pid, Some(std::process::id()));
    let digest = identity
        .binary_sha256
        .as_deref()
        .expect("daemon should report its executable digest");
    let executable = std::fs::read(std::env::current_exe().expect("current executable"))
        .expect("read current executable");
    let expected_digest = format!("{:x}", Sha256::digest(&executable));
    assert_eq!(digest, expected_digest);
    assert_eq!(identity.native_ssh_protocol, Some(1));

    tokio::time::timeout(Duration::from_secs(1), runtime.shutdown())
        .await
        .expect("runtime shutdown should join main connection tasks");
    tokio::time::timeout(Duration::from_secs(1), main_handle)
        .await
        .expect("main accept loop should observe runtime cancellation")
        .expect("main accept loop should exit cleanly");
}
