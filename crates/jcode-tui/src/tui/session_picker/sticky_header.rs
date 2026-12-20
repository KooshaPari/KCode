//! Sticky "previous prompt" header rendering for the session preview pane.
//!
//! Kept in its own module so `session_picker.rs` stays within the code-size
//! budget ratchet. The behavior is identical to the original in-module helper:
//! find the last user prompt whose wrapped start scrolled above the viewport and
//! draw it dimmed at the top of the preview content area.

use super::*;

impl SessionPicker {
    /// Render the pinned "previous prompt" header for the preview pane. Mirrors
    /// the main chat viewport's `prompt_preview`: find the last user prompt whose
    /// wrapped start has scrolled above the viewport and draw it dimmed at the top.
    pub(super) fn render_preview_prompt_header(
        &self,
        frame: &mut Frame,
        content_area: Rect,
        scroll: usize,
        user_color: Color,
        user_text: Color,
        align: Alignment,
    ) {
        // Read the prompt markers + wrap map from the cached preview content so
        // the header costs nothing extra during a scroll burst.
        let Some(cache) = self.preview_cache.as_ref() else {
            return;
        };
        let prewrap_to_wrapped = &cache.prewrap_to_wrapped;
        // The last prompt whose wrapped start index is above the current scroll.
        let Some((_, prompt_num, text)) =
            cache
                .user_prompt_markers
                .iter()
                .rev()
                .find(|(prewrap_idx, _, _)| {
                    prewrap_to_wrapped
                        .get(*prewrap_idx)
                        .is_some_and(|wrapped_start| *wrapped_start < scroll)
                })
        else {
            return;
        };

        let text_flat = text.replace('\n', " ");
        let text_flat = text_flat.trim();
        if text_flat.is_empty() {
            return;
        }

        let num_str = format!("{}", prompt_num);
        let prefix_len = num_str.len() + 2;
        let content_width = (content_area.width as usize).saturating_sub(prefix_len + 1);
        if content_width == 0 {
            return;
        }
        let dim_style = Style::default().dim();
        let dim_num = rgb(80, 80, 80);
        let user_bg = rgb(30, 34, 42);

        let text_chars: Vec<char> = text_flat.chars().collect();
        let is_long = text_chars.len() > content_width;
        let preview_lines: Vec<Line<'static>> = if !is_long {
            vec![
                Line::from(vec![
                    Span::styled(num_str.clone(), dim_style.fg(dim_num).bg(user_bg)),
                    Span::styled("› ", dim_style.fg(user_color).bg(user_bg)),
                    Span::styled(text_flat.to_string(), dim_style.fg(user_text).bg(user_bg)),
                ])
                .alignment(align),
            ]
        } else {
            let half = content_width.max(4);
            let head: String = text_chars[..half.min(text_chars.len())].iter().collect();
            let tail_start = text_chars.len().saturating_sub(half);
            let tail: String = text_chars[tail_start..].iter().collect();
            let first = Line::from(vec![
                Span::styled(num_str.clone(), dim_style.fg(dim_num).bg(user_bg)),
                Span::styled("› ", dim_style.fg(user_color).bg(user_bg)),
                Span::styled(
                    format!("{} ...", head.trim_end()),
                    dim_style.fg(user_text).bg(user_bg),
                ),
            ])
            .alignment(align);
            let padding: String = " ".repeat(prefix_len);
            let second = Line::from(vec![
                Span::styled(padding, dim_style.bg(user_bg)),
                Span::styled(
                    format!("... {}", tail.trim_start()),
                    dim_style.fg(user_text).bg(user_bg),
                ),
            ])
            .alignment(align);
            vec![first, second]
        };

        let line_count = (preview_lines.len() as u16).min(content_area.height);
        if line_count == 0 {
            return;
        }
        let header_area = Rect {
            x: content_area.x,
            y: content_area.y,
            width: content_area.width,
            height: line_count,
        };
        frame.render_widget(Clear, header_area);
        frame.render_widget(Paragraph::new(preview_lines), header_area);
    }
}
