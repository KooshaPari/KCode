//! Resume-after-reload system-notice display test.
//!
//! Split out of `tests.rs` to keep that oversized test file within the
//! ratcheting test-size budget. Helpers are local so this module is
//! self-contained and the shared glyph-env lock in `tests.rs` is untouched.

use super::*;

fn extract_line_text(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect::<String>()
}

fn system_glyph_env_lock() -> std::sync::MutexGuard<'static, ()> {
    use std::sync::{Mutex, OnceLock};

    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn successful_reload_notice_hides_internal_directive() {
    let _guard = system_glyph_env_lock();
    for content in [
        "[auto] Reload succeeded (old → new-dirty). Continue immediately from where you left off.",
        "[auto] Reload complete. Resuming your task.\n\nContinue the user's latest request.\nBuild: old → new.",
        "Reload complete. Resuming your task.\nBuild: old → new.",
    ] {
        let msg = DisplayMessage::system(content);
        for width in [15_u16, 30, 80, 120] {
            let lines = render_system_message(&msg, width, crate::config::DiffDisplayMode::Off);
            assert_eq!(lines.len(), 1, "notice wrapped at width {width}: {lines:?}");
            assert!(lines[0].width() <= width as usize);
            if width >= 80 {
                assert_eq!(
                    extract_line_text(&lines[0]).trim(),
                    "Reload complete. Resuming your task."
                );
            }
        }
        assert_eq!(msg.content, content);
    }
}
