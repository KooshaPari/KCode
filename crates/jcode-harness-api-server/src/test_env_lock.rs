//! Crate-wide serialization for tests that touch process environment.
//!
//! Process environment is global to the whole test binary, so an unsynchronised
//! `set_var`/`remove_var` in one test races every other test that reads OR
//! writes the same keys. That includes tests which never call `set_var`
//! themselves but observe a key through production code (home-directory
//! resolution, config-directory resolution, session paths).
//!
//! [`acquire`] installs one guard on the calling test thread. It is
//! re-entrant, so a test may reach several env-touching helpers, and the guard
//! lives until that test's thread ends, so the lock covers the test's whole
//! body rather than a single call. Every test that mutates environment or
//! observes it through production code therefore serializes against every
//! other such test.

use std::cell::RefCell;
use std::sync::{Mutex, MutexGuard};

/// The single environment lock for this crate's tests.
pub(crate) static ENV_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    /// Guard owned by the current test thread. The field is `None` until the
    /// thread first touches environment; it is released when the test thread
    /// ends.
    static HELD: RefCell<Option<MutexGuard<'static, ()>>> = const { RefCell::new(None) };
}

/// Serialize the current test thread against every other env-touching test.
///
/// Re-entrant and idempotent: a second call on the same thread is a no-op, so
/// a test can call several helpers that each defend themselves. A panic in one
/// env test must not turn every later env test into a spurious failure, so the
/// guard is recovered from a poisoned mutex.
pub(crate) fn acquire() {
    HELD.with(|held| {
        if held.borrow().is_none() {
            let guard = ENV_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *held.borrow_mut() = Some(guard);
        }
    });
}
