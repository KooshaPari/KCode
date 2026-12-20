//! Full conversation canvas with a bounded, positive-space resume control card.
//!
//! Semantic port of the PR452 resume-canvas feature (commits `d163248e6` and
//! `f144d0c7f`) onto master's simpler preview core. The preview is the canvas:
//! the session/search controls live in a small card painted over the right edge,
//! so the conversation keeps the full frame instead of a 40/60 split pane.
//!
//! Master intentionally removed the fork's `preview_chrome` / image-region
//! machinery, so this adaptation reserves cells for the card directly in
//! `render_preview` and preserves master's `prewrap_to_wrapped` wrapping cache.

use super::*;

/// Bounded card geometry: ~36% of width clamped to 30..52 cols, ~60% of height
/// clamped to 6..24 rows, offset below the header band and inside the frame.
pub(super) fn panel_area(area: Rect, header_rows: u16) -> Rect {
    if area.width == 0 || area.height == 0 {
        return Rect::new(area.x, area.y, 0, 0);
    }
    let width = ((area.width as u32 * 36 / 100) as u16)
        .clamp(30, 52)
        .min(area.width.saturating_sub(12).max(1));
    let top = header_rows
        .saturating_add(1)
        .min(area.height.saturating_sub(4));
    let available = area.height.saturating_sub(top).saturating_sub(2).max(1);
    let height = ((area.height as u32 * 3 / 5) as u16)
        .clamp(6, 24)
        .min(available);
    Rect::new(
        area.right()
            .saturating_sub(width + area.width.saturating_sub(width).min(2)),
        area.y + top,
        width,
        height,
    )
}

impl SessionPicker {
    /// Render the full-frame resume canvas: the selected conversation painted
    /// across `frame.area()` with a compact session/search card reserved over
    /// the right edge. Master has no `build_preview_header`, so the reserve
    /// height is derived from the sticky prompt header's row count instead.
    pub(super) fn render_resume_canvas(&mut self, frame: &mut Frame) {
        let area = frame.area();
        frame.render_widget(Clear, area);

        // Measure after polling so a completed preview load moves the card this
        // frame, matching f144's bounded-preview reuse behavior.
        let _ = self.poll_preview_load();
        self.ensure_selected_preview_loading();

        // Reserve one row past the sticky previous-prompt header band. The
        // header itself is conservative: 3 rows when no session is selected.
        let header_rows = self.selected_session().map_or(3, |session| {
            let model = session.model.as_deref().unwrap_or("");
            // 1 title row + optional server + short-name + model rows.
            1 + u16::from(session.server_name.is_some())
                + u16::from(!session.short_name.is_empty())
                + u16::from(!model.is_empty())
        });
        let panel = panel_area(area, header_rows);
        self.reserved_panel_area = Some(panel);
        self.last_preview_area = Some(area);

        // Paint the transcript canvas first; render_preview narrows wrapping to
        // the columns left of the reserved card.
        self.render_preview(frame, area);
        let panel = self.reserved_panel_area.unwrap_or(panel);

        // Search and session selection share one bounded overlay card. Painting
        // it last leaves the underlying session's wrapping and scroll unchanged.
        frame.render_widget(Clear, panel);
        let banner_rows = u16::from(self.crashed_sessions.is_some() && panel.height > 5);
        if banner_rows > 0 {
            self.render_crash_banner(frame, Rect { height: 1, ..panel });
        }
        let search = Rect {
            y: panel.y + banner_rows,
            height: u16::from(panel.height > banner_rows),
            ..panel
        };
        let query = if self.search_query.is_empty() && !self.search_active {
            Line::from(vec![
                Span::styled(" / ", Style::default().fg(rgb(186, 139, 255))),
                Span::styled("Search sessions", Style::default().fg(rgb(130, 130, 145))),
            ])
        } else {
            Line::from(vec![
                Span::styled(" 🔍 ", Style::default().fg(rgb(186, 139, 255))),
                Span::styled(
                    self.search_query.clone(),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    if self.search_active { "▎" } else { "" },
                    Style::default().fg(rgb(186, 139, 255)),
                ),
            ])
        };
        let query =
            jcode_tui_render::truncate_line_with_ellipsis_to_width(&query, search.width as usize);
        frame.render_widget(
            Paragraph::new(query).style(Style::default().bg(rgb(25, 25, 30))),
            search,
        );
        let controls_height = banner_rows + search.height;
        let list = Rect {
            y: panel.y + controls_height,
            height: panel.height.saturating_sub(controls_height),
            ..panel
        };
        self.last_list_area = Some(list);
        self.render_session_list(frame, list);
        self.render_claude_takeover_confirmation(frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_area_reserves_a_bounded_right_hand_card() {
        let area = Rect::new(0, 0, 120, 40);
        let panel = panel_area(area, 4);
        // Width is ~36% clamped to 30..52; height ~60% clamped to 6..24.
        assert!((30..=52).contains(&panel.width), "width={}", panel.width);
        assert!((6..=24).contains(&panel.height), "height={}", panel.height);
        // Card sits inside the frame, right-aligned with a small gutter.
        assert!(panel.x > area.x);
        assert!(panel.right() <= area.right());
        assert!(panel.y > area.y);
        assert!(panel.bottom() <= area.bottom());
    }

    #[test]
    fn panel_area_collapses_on_zero_sized_frame() {
        let panel = panel_area(Rect::new(0, 0, 0, 0), 4);
        assert_eq!((panel.width, panel.height), (0, 0));
    }

    #[test]
    fn panel_area_never_exceeds_a_small_frame() {
        let area = Rect::new(0, 0, 44, 10);
        let panel = panel_area(area, 4);
        assert!(panel.width <= area.width.saturating_sub(12).max(1));
        assert!(panel.right() <= area.right());
        assert!(panel.bottom() <= area.bottom());
    }
}
