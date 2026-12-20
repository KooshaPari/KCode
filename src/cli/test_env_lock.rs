//! Crate-wide process-environment lock for the `src/cli` test binary.
//!
//! The test binary previously declared two competing locks in two different
//! modules — a `Mutex` in `tui_launch::tests` and a `OnceLock<Mutex<()>>` in
//! `provider_init_tests`. Two statics in one process give no mutual exclusion,
//! so a test in one module could mutate `std::env` while a test in the other
//! observed it. This module is the single shared lock those modules (and any
//! future env-touching test) route through.

use std::sync::{Mutex, MutexGuard};

static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Acquire the crate-wide process-environment lock.
///
/// Recovers from poisoning so one panicking test does not wedge every later
/// env-touching test in the binary.
pub(crate) fn acquire() -> MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
