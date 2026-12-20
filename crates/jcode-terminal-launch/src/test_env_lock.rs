//! One crate-wide lock guarding process-environment access in this crate's tests.
//!
//! `std::env` is process-global, so any test that sets, removes, or asserts on
//! an ambient variable races every other such test. Only a single lock shared
//! by the whole crate serializes them: two module-local `ENV_LOCK` statics give
//! no mutual exclusion at all, which is what #425 fixed here.
//!
//! The lock also makes each test's *starting* environment deterministic, so the
//! suite passes under an ambient shell that exports `HERDR_ENV`, `HC_TERMINAL_ID`,
//! `TERM_PROGRAM`, etc. (see [`TERMINAL_DETECTION_KEYS`]). Restoration guards stay
//! in place for cleanup; they are not relied on for concurrency.

use std::ffi::OsString;
use std::sync::{Mutex, MutexGuard};

static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Acquire the crate-wide environment lock, recovering from a poisoned mutex so
/// one panicking test does not wedge every later environment test.
pub(crate) fn acquire() -> MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Ambient variables `detected_resume_terminal*` consults, all of which a
/// hosting shell (herdr/HC pane, tmux, terminal emulator) may export.
pub(crate) const TERMINAL_DETECTION_KEYS: &[&str] = &[
    "HERDR_ENV",
    "HERDR_PANE_ID",
    "HERDR_SOCKET_PATH",
    "HERDR_BIN_PATH",
    "HERDR_WORKSPACE_ID",
    "HERDR_TAB_ID",
    "HC_TERMINAL_ID",
    "HC_TERMINAL_SOCKET",
    "HC_SOCKET",
    "HC_SESSION",
    "HC_SCOPE",
    "HANDTERM_SESSION",
    "HANDTERM_PID",
    "TERM_PROGRAM",
    "ZELLIJ",
    "ZELLIJ_PANE_ID",
    "ZELLIJ_SESSION_NAME",
    "STY",
    "KITTY_PID",
    "WEZTERM_EXECUTABLE",
    "WEZTERM_PANE",
    "ALACRITTY_WINDOW_ID",
    "GHOSTTY_RESOURCES_DIR",
    "GHOSTTY_BIN_DIR",
    "KCODE_TERMINAL",
];

/// Clears the named ambient variables for a deterministic baseline and restores
/// their prior values on drop. Hold [`acquire`] for the test's whole body first.
pub(crate) struct EnvBaseline {
    saved: Vec<(&'static str, Option<OsString>)>,
}

impl EnvBaseline {
    pub(crate) fn clear(keys: &[&'static str]) -> Self {
        let saved = keys
            .iter()
            .map(|&key| (key, std::env::var_os(key)))
            .collect();
        for key in keys {
            // SAFETY: the caller holds the crate-wide lock, so no other test
            // thread touches the process environment concurrently.
            unsafe { std::env::remove_var(key) };
        }
        Self { saved }
    }

    /// Set a key to a known value for the duration of the test.
    pub(crate) fn set(&self, key: &str, value: &str) {
        // SAFETY: see `clear`.
        unsafe { std::env::set_var(key, value) };
    }
}

impl Drop for EnvBaseline {
    fn drop(&mut self) {
        for (key, value) in self.saved.drain(..) {
            // SAFETY: see `clear`.
            match value {
                Some(value) => unsafe { std::env::set_var(key, value) },
                None => unsafe { std::env::remove_var(key) },
            }
        }
    }
}
