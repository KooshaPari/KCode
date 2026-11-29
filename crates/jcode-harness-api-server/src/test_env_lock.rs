//! Crate-wide serialization for tests that touch process environment.
//!
//! Process environment is global to the whole test binary, so an unsynchronised
//! `set_var`/`remove_var` in one test races every other test that reads or
//! writes the same keys. Every env-mutating or env-asserting test in this crate
//! takes [`acquire`] for its whole body and restores the keys it changed on
//! drop, so the suite is deterministic in a shell that already carries ambient
//! values (for example a herdr-hosted session).

use std::sync::{Mutex, MutexGuard};

/// The single environment lock for this crate's tests.
pub(crate) static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Serialize a test against every other env-touching test in the crate.
///
/// A panic in one env test must not turn every later env test into a spurious
/// failure, so the guard is recovered from a poisoned mutex.
pub(crate) fn acquire() -> MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
