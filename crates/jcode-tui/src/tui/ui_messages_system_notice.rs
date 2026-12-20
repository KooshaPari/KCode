//! Compact system notices rendered as a single width-bounded line.
//!
//! Kept in its own module so `ui_messages.rs` stays within the ratcheting
//! code-size budget while the reload-directive display logic evolves.

use super::*;

/// Render a compact, transient status notice as one bounded line.
///
/// Internal reload directives are summarized for display only. The stored
/// message and the model's instructions keep their full semantics; the
/// continuation directive is multi-line and collapses here to one sentence.
pub(super) fn render_single_line_system_notice(
    msg: &DisplayMessage,
    width: u16,
) -> Option<Vec<Line<'static>>> {
    let is_launch_hotkey_notice = msg.title.as_deref() == Some("Launch hotkeys");
    let is_update_divergence_notice = msg.content.starts_with("Update diverged. Press ")
        || msg.content.starts_with("Local and upstream have diverged");
    let is_cold_cache_notice = msg.content.starts_with("🧊 Prompt cache went cold");
    let is_reload_notice = ["Reload succeeded (", "Reload complete."]
        .iter()
        .any(|prefix| {
            msg.content
                .strip_prefix("[auto] ")
                .unwrap_or(&msg.content)
                .starts_with(prefix)
        });
    if !is_cold_cache_notice
        && !is_launch_hotkey_notice
        && !is_update_divergence_notice
        && !is_reload_notice
    {
        return None;
    }

    let centered = markdown::center_code_blocks();
    let line_width = centered_wrap_width(width.saturating_sub(4), centered, 96);
    let display_content = normalize_system_content_for_display(&msg.content);
    // Keep only the first sentence of a reload directive so a narrow viewport
    // never turns the resume instructions into a paragraph.
    let compact_source: &str = if is_reload_notice {
        "Reload complete. Resuming your task."
    } else {
        display_content.as_ref()
    };
    let compact = compact_source
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let line = Line::from(Span::styled(compact, system_message_color()));
    let mut lines = vec![super::super::truncate_line_with_ellipsis_to_width(
        &line, line_width,
    )];
    if centered {
        left_pad_lines_for_centered_mode(&mut lines, width);
    }
    for span in &mut lines[0].spans {
        span.style.fg = Some(system_message_color());
    }
    Some(lines)
}
