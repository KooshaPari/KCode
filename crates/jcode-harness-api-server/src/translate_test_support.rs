//! Shared helpers for the `translate` test module.
//!
//! Lives in a sibling module so `translate_tests.rs` stays within the
//! test-size budget; these are pure filesystem helpers with no assertions.

use serde_json::json;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn write_session_record(home: &Path, session_id: &str, working_dir: &Path) -> PathBuf {
    write_session_record_with_titles(home, session_id, working_dir, None, None)
}

pub(crate) fn write_session_record_with_titles(
    home: &Path,
    session_id: &str,
    working_dir: &Path,
    title: Option<&str>,
    custom_title: Option<&str>,
) -> PathBuf {
    let sessions = home.join("sessions");
    std::fs::create_dir_all(&sessions).expect("create sessions directory");
    let path = sessions.join(format!("{session_id}.json"));
    std::fs::write(
        &path,
        json!({
            "working_dir": working_dir,
            "title": title,
            "custom_title": custom_title,
            "messages": [{"role": "user", "content": "hello"}],
        })
        .to_string(),
    )
    .expect("write session record");
    path
}

/// An isolated `KCODE_HOME`/`KCODE_RUNTIME_DIR` for one test.
///
/// Constructing it takes the crate-wide environment guard, which the test thread
/// then holds until it exits, and dropping it restores both prior values.
pub(crate) struct ScopedJcodeHome {
    pub(crate) path: PathBuf,
    previous: Option<OsString>,
    previous_runtime: Option<OsString>,
}

impl ScopedJcodeHome {
    pub(crate) fn new(label: &str) -> Self {
        // Re-entrant: a no-op if this test thread already holds the guard.
        crate::test_env_lock::acquire();
        let previous = std::env::var_os("KCODE_HOME");
        let previous_runtime = std::env::var_os("KCODE_RUNTIME_DIR");
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kcode-harness-api-{label}-{}-{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create isolated KCODE_HOME");
        // SAFETY: every test that mutates env in this crate shares the crate-wide
        // `test_env_lock`, and this guard restores the prior values before it is
        // released.
        unsafe { std::env::set_var("KCODE_HOME", &path) };
        // Deterministic runtime baseline so an ambient KCODE_RUNTIME_DIR from a
        // herdr-hosted shell cannot leak into these tests.
        unsafe { std::env::set_var("KCODE_RUNTIME_DIR", path.join("runtime")) };
        Self {
            path,
            previous,
            previous_runtime,
        }
    }
}

impl Drop for ScopedJcodeHome {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(value) => unsafe { std::env::set_var("KCODE_HOME", value) },
            None => unsafe { std::env::remove_var("KCODE_HOME") },
        }
        match self.previous_runtime.take() {
            Some(value) => unsafe { std::env::set_var("KCODE_RUNTIME_DIR", value) },
            None => unsafe { std::env::remove_var("KCODE_RUNTIME_DIR") },
        }
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
