#[path = "ui_input/command_suggestions.rs"]
mod command_suggestions;
use command_suggestions::*;
#[path = "ui_input_status_rendering.rs"]
mod status_rendering;
pub(super) use status_rendering::build_notification_spans;
pub(super) use status_rendering::draw_input;
pub(super) use status_rendering::draw_status;

use super::inline_interactive_ui::format_elapsed;
use super::selection_highlight::highlight_line_selection;
use super::tools_ui::{get_tool_activity_detail, summarize_batch_running_tools_compact};
use super::visual_debug::{self, FrameCaptureBuilder};
use super::{
    ProcessingStatus, TuiState, accent_color, ai_color, asap_color, dim_color, pending_color,
    queued_color, rainbow_prompt_color, status_text_color, user_color,
};
use crate::message::ConnectionPhase;
use crate::tui::app;
use crate::tui::color_support::rgb;
use crate::tui::detect_kv_cache_problem;
use crate::tui::info_widget::occasional_status_tip;
use crate::tui::layout_utils;
use crate::tui::session_facts;
use ratatui::{prelude::*, style::Modifier, widgets::Paragraph};

fn shell_mode_color() -> Color {
    rgb(110, 214, 151)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ComposerMode {
    Chat,
    SlashCommand,
    ShellLocal,
    ShellRemote,
}

impl ComposerMode {
    fn is_shell(self) -> bool {
        matches!(self, Self::ShellLocal | Self::ShellRemote)
    }
}

fn composer_mode(input: &str, is_remote_mode: bool) -> ComposerMode {
    if app::extract_input_shell_command(input).is_some() {
        if is_remote_mode {
            ComposerMode::ShellRemote
        } else {
            ComposerMode::ShellLocal
        }
    } else if app::has_safe_slash_command_token(input) {
        ComposerMode::SlashCommand
    } else {
        ComposerMode::Chat
    }
}

fn shell_mode_hint(mode: ComposerMode) -> Option<&'static str> {
    match mode {
        ComposerMode::ShellLocal => Some("  shell mode · Enter runs locally"),
        ComposerMode::ShellRemote => Some("  shell mode · Enter runs on server"),
        _ => None,
    }
}

fn normalize_repaint_sensitive_notice_text(text: &str) -> String {
    text.replace("⚠️", "⚠")
}

fn command_suggestion_window_start(selected: usize, suggestion_count: usize) -> usize {
    if suggestion_count <= app::COMMAND_SUGGESTION_VISIBLE_LIMIT {
        0
    } else {
        selected
            .saturating_add(1)
            .saturating_sub(app::COMMAND_SUGGESTION_VISIBLE_LIMIT)
            .min(suggestion_count.saturating_sub(app::COMMAND_SUGGESTION_VISIBLE_LIMIT))
    }
}

/// Where the command-suggestion popover should render, given the input chunk.
///
/// Suggestions are an overlay: they never participate in the vertical layout,
/// so opening the palette never moves the transcript, the status line, or the
/// pinned footer. Preferred position is directly below the input (over blank
/// rows / the pinned footer); when the input sits at the bottom of the screen
/// the popover flips above the input, covering the last transcript rows
/// instead of reflowing them.
fn command_suggestions_overlay_rect(
    input_area: Rect,
    line_count: u16,
    frame_area: Rect,
) -> Option<Rect> {
    if line_count == 0 || input_area.width == 0 {
        return None;
    }
    let below_start = input_area.y.saturating_add(input_area.height);
    let space_below = frame_area.bottom().saturating_sub(below_start);
    if space_below >= line_count {
        return Some(Rect::new(
            input_area.x,
            below_start,
            input_area.width,
            line_count,
        ));
    }
    let space_above = input_area.y.saturating_sub(frame_area.y);
    let above_rows = line_count.min(space_above);
    if above_rows >= line_count.min(space_below.max(1)) && above_rows > 0 {
        return Some(Rect::new(
            input_area.x,
            input_area.y - above_rows,
            input_area.width,
            above_rows,
        ));
    }
    if space_below > 0 {
        return Some(Rect::new(
            input_area.x,
            below_start,
            input_area.width,
            space_below,
        ));
    }
    None
}

/// Whether the command palette is active for the current composer state.
fn command_suggestions_active(app: &dyn TuiState, suggestions: &[(String, &'static str)]) -> bool {
    let mode = composer_mode(app.input(), app.is_remote_mode());
    !suggestions.is_empty()
        && matches!(mode, ComposerMode::SlashCommand | ComposerMode::Chat)
        && (matches!(mode, ComposerMode::SlashCommand) || !app.is_processing())
}

/// Draw the Ctrl+R reverse prompt-history search overlay. Reuses the
/// command-palette positioning: floats below (or above) the input without
/// reserving layout height. Shows the query line plus the match list with the
/// selected row highlighted.
pub(super) fn draw_prompt_history_search_overlay(
    frame: &mut Frame,
    app: &dyn TuiState,
    area: Rect,
) {
    let Some(view) = app.prompt_history_search() else {
        return;
    };
    const VISIBLE_LIMIT: usize = 8;

    let accent = Style::default().fg(rgb(255, 213, 128));
    let dim = Style::default().fg(dim_color());
    let normal = Style::default().fg(rgb(128, 203, 196));

    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled("(history search) ", dim),
        Span::styled(view.query.clone(), accent),
        Span::styled("█", accent),
        Span::styled(
            "  ↑↓ select · ↵ insert · Esc cancel",
            Style::default().fg(dim_color()),
        ),
    ]));

    if view.matches.is_empty() {
        if view.query.trim().is_empty() {
            lines.push(Line::from(Span::styled("  type to search history", dim)));
        } else {
            lines.push(Line::from(Span::styled("  no matches", dim)));
        }
    } else {
        // Keep the selected row inside the visible window.
        let window_start = view
            .selected
            .saturating_sub(VISIBLE_LIMIT.saturating_sub(1))
            .min(
                view.matches
                    .len()
                    .saturating_sub(VISIBLE_LIMIT.min(view.matches.len())),
            );
        let visible = view
            .matches
            .iter()
            .enumerate()
            .skip(window_start)
            .take(VISIBLE_LIMIT);
        for (index, preview) in visible {
            let is_selected = index == view.selected;
            let marker = if is_selected { "▸ " } else { "  " };
            let style = if is_selected { accent } else { normal };
            let mut spans = vec![
                Span::styled(marker.to_string(), style),
                Span::styled(preview.clone(), style),
            ];
            if index == window_start + VISIBLE_LIMIT - 1
                && view.matches.len() > window_start + VISIBLE_LIMIT
            {
                spans.push(Span::styled(
                    format!(
                        "  +{} more",
                        view.matches.len() - (window_start + VISIBLE_LIMIT)
                    ),
                    dim,
                ));
            }
            lines.push(Line::from(spans));
        }
    }

    let Some(rect) = command_suggestions_overlay_rect(area, lines.len() as u16, frame.area())
    else {
        return;
    };
    lines.truncate(rect.height as usize);
    frame.render_widget(ratatui::widgets::Clear, rect);
    frame.render_widget(Paragraph::new(lines), rect);
}

/// Draw the command-suggestion popover as a late overlay pass.
///
/// Called after the chunked layout (and info widgets) have rendered so the
/// palette floats over existing rows instead of reserving layout height.
pub(super) fn draw_command_suggestions_overlay(frame: &mut Frame, app: &dyn TuiState, area: Rect) {
    if let Some(picker) = app.inline_interactive_state()
        && picker.kind == crate::tui::PickerKind::Model
    {
        // Use the command palette surface, not a separate bordered picker.
        // Keep it above the composer and size the window before building rows
        // so the selected model remains visible even on short terminals.
        let height = area.y.saturating_sub(frame.area().y);
        let lines = super::inline_interactive_ui::model_suggestion_lines(picker, height as usize);
        if !lines.is_empty() && area.width > 0 {
            let rect = Rect::new(
                area.x,
                area.y - lines.len() as u16,
                area.width,
                lines.len() as u16,
            );
            frame.render_widget(ratatui::widgets::Clear, rect);
            frame.render_widget(Paragraph::new(lines), rect);
        }
        return;
    }
    let suggestions = app.command_suggestions();
    if !command_suggestions_active(app, &suggestions) {
        return;
    }
    let mut lines = command_suggestion_lines(app, &suggestions);
    let Some(rect) = command_suggestions_overlay_rect(area, lines.len() as u16, frame.area())
    else {
        return;
    };
    lines.truncate(rect.height as usize);
    if app.centered_mode() {
        lines = lines
            .into_iter()
            .map(|l| l.alignment(Alignment::Center))
            .collect();
    }
    frame.render_widget(ratatui::widgets::Clear, rect);
    frame.render_widget(Paragraph::new(lines), rect);
}

/// Extract the slash-command portion of the typed input that should be matched
/// against suggestion command tokens for highlighting purposes.
fn command_suggestion_needle(input: &str) -> Option<String> {
    let trimmed = input.trim_start();
    if !trimmed.starts_with('/') {
        return None;
    }
    Some(trimmed.to_string())
}

/// Blend a palette color toward white to emphasize a matched character while
/// keeping its original hue.
pub(crate) fn brighten_command_color(color: Option<Color>) -> Color {
    match color {
        Some(Color::Rgb(r, g, b)) => {
            let lift = |c: u8| -> u8 { c.saturating_add((255 - c) / 2) };
            rgb(lift(r), lift(g), lift(b))
        }
        _ => rgb(255, 255, 255),
    }
}

/// Blend a palette color toward black so unmatched characters recede.
pub(crate) fn dim_command_color(color: Option<Color>) -> Color {
    match color {
        Some(Color::Rgb(r, g, b)) => rgb(r / 2, g / 2, b / 2),
        other => other.unwrap_or_else(dim_color),
    }
}

pub(super) fn input_hint_line_height(app: &dyn TuiState) -> u16 {
    if app.login_input_hint().is_some() || app.voice_composer_preview().is_some() {
        return 1;
    }
    // Command suggestions render as an overlay (see
    // `draw_command_suggestions_overlay`) and intentionally reserve no layout
    // height: opening the palette must not move the transcript or footer.
    if command_suggestions_active(app, &app.command_suggestions()) {
        return 0;
    }
    let mode = composer_mode(app.input(), app.is_remote_mode());

    u16::from(
        shell_mode_hint(mode).is_some()
            || app.next_prompt_new_session_armed()
            || (app.is_processing() && !app.input().is_empty()),
    )
}

pub(super) fn send_mode_reserved_width(app: &dyn TuiState) -> usize {
    let (icon, _) = send_mode_indicator(app);
    if icon.is_empty() { 0 } else { icon.len() + 1 }
}

pub(super) fn input_prompt(app: &dyn TuiState) -> (&'static str, Color) {
    if app.login_input_hint().is_some() {
        return (" login> ", accent_color());
    }
    let mode = composer_mode(app.input(), app.is_remote_mode());
    if mode.is_shell() {
        ("$ ", shell_mode_color())
    } else if app.is_processing() {
        ("… ", queued_color())
    } else if app.active_skill().is_some() {
        ("» ", accent_color())
    } else {
        ("> ", user_color())
    }
}

pub(crate) fn input_prompt_len(app: &dyn TuiState, next_prompt: usize) -> usize {
    let (prompt_char, _) = input_prompt(app);
    next_prompt.to_string().chars().count() + prompt_char.chars().count()
}

pub(crate) fn next_input_prompt_number(app: &dyn TuiState) -> usize {
    app.compacted_hidden_user_prompts()
        .saturating_add(app.display_user_message_count())
        .saturating_add(1)
}

pub(super) fn wrapped_input_line_count(
    app: &dyn TuiState,
    area_width: u16,
    next_prompt: usize,
) -> usize {
    let reserved_width = send_mode_reserved_width(app);
    let prompt_len = input_prompt_len(app, next_prompt);
    let line_width = (area_width as usize).saturating_sub(prompt_len + reserved_width);
    if line_width == 0 {
        return 1;
    }

    let num_str = next_prompt.to_string();
    let (prompt_char, caret_color) = input_prompt(app);
    let preview = app.voice_composer_preview();
    let (lines, _, _) = wrap_input_text_with_ghost(
        app.input(),
        app.cursor_pos(),
        line_width,
        &num_str,
        prompt_char,
        caret_color,
        prompt_len,
        &|number| app.input_image_attached(number),
        voice_ghost(preview.as_ref()),
    );
    lines.len().max(1)
}

pub(super) fn pending_prompt_count(app: &dyn TuiState) -> usize {
    let pending_count = if app.is_processing() {
        app.pending_soft_interrupts().len()
    } else {
        0
    };
    let interleave = app.is_processing()
        && app
            .interleave_message()
            .map(|msg| !msg.is_empty())
            .unwrap_or(false);
    app.queued_messages()
        .iter()
        .filter(|msg| !crate::todo::is_auto_poke_message(msg))
        .count()
        + app.queued_commands().len()
        + pending_count
        + if interleave { 1 } else { 0 }
}

pub(super) fn pending_queue_preview(app: &dyn TuiState) -> Vec<String> {
    let mut previews = Vec::new();
    if app.is_processing() {
        for msg in app.pending_soft_interrupts() {
            if !msg.is_empty() {
                let normalized = normalize_repaint_sensitive_notice_text(msg);
                previews.push(format!(
                    "↻ {}",
                    normalized.chars().take(100).collect::<String>()
                ));
            }
        }
        if let Some(msg) = app.interleave_message()
            && !msg.is_empty()
        {
            let normalized = normalize_repaint_sensitive_notice_text(msg);
            previews.push(format!(
                "⚡ {}",
                normalized.chars().take(100).collect::<String>()
            ));
        }
    }
    for msg in app.queued_commands() {
        let normalized = normalize_repaint_sensitive_notice_text(msg);
        previews.push(format!(
            "⏳ {}",
            normalized.chars().take(100).collect::<String>()
        ));
    }
    for msg in app
        .queued_messages()
        .iter()
        .filter(|msg| !crate::todo::is_auto_poke_message(msg))
    {
        let normalized = normalize_repaint_sensitive_notice_text(msg);
        previews.push(format!(
            "⏳ {}",
            normalized.chars().take(100).collect::<String>()
        ));
    }
    previews
}

pub(super) fn draw_queued(frame: &mut Frame, app: &dyn TuiState, area: Rect, start_num: usize) {
    let mut items: Vec<(QueuedMsgType, &str)> = Vec::new();
    if app.is_processing() {
        for msg in app.pending_soft_interrupts() {
            if !msg.is_empty() {
                items.push((QueuedMsgType::Pending, msg.as_str()));
            }
        }
        if let Some(msg) = app.interleave_message()
            && !msg.is_empty()
        {
            items.push((QueuedMsgType::Interleave, msg));
        }
    }
    for msg in app.queued_commands() {
        items.push((QueuedMsgType::Queued, msg.as_str()));
    }
    for msg in app
        .queued_messages()
        .iter()
        .filter(|msg| !crate::todo::is_auto_poke_message(msg))
    {
        items.push((QueuedMsgType::Queued, msg.as_str()));
    }

    let pending_count = items.len();
    let lines: Vec<Line> = items
        .iter()
        .take(3)
        .enumerate()
        .map(|(i, (msg_type, msg))| {
            let normalized_msg = normalize_repaint_sensitive_notice_text(msg);
            let distance = pending_count.saturating_sub(i);
            let num_color = rainbow_prompt_color(distance);
            let (indicator, indicator_color, msg_color, dim) = match msg_type {
                QueuedMsgType::Pending => ("↻", pending_color(), pending_color(), false),
                QueuedMsgType::Interleave => ("⚡", asap_color(), asap_color(), false),
                QueuedMsgType::Queued => ("⏳", queued_color(), queued_color(), true),
            };
            let mut msg_style = Style::default().fg(msg_color);
            if dim {
                msg_style = msg_style.dim();
            }
            Line::from(vec![
                Span::styled(format!("{}", start_num + i), Style::default().fg(num_color)),
                Span::raw(" "),
                Span::styled(indicator, Style::default().fg(indicator_color)),
                Span::raw(" "),
                Span::styled(normalized_msg, msg_style),
            ])
        })
        .collect();

    let paragraph = if app.centered_mode() {
        Paragraph::new(
            lines
                .iter()
                .map(|line| line.clone().alignment(Alignment::Center))
                .collect::<Vec<_>>(),
        )
    } else {
        Paragraph::new(lines)
    };
    frame.render_widget(paragraph, area);
}

fn format_stream_tokens(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000 {
        format!("{:.0}k", tokens as f64 / 1_000.0)
    } else {
        tokens.to_string()
    }
}

fn occasional_session_history_warning(
    total_tokens: u64,
    compaction_count: usize,
    context_limit: Option<usize>,
    width: usize,
    elapsed_secs: u64,
) -> Option<String> {
    let context_limit = context_limit.and_then(|limit| u64::try_from(limit).ok());
    let token_threshold = context_limit.unwrap_or(250_000).max(1);

    if total_tokens < token_threshold || width < 64 {
        return None;
    }

    // This is not current context usage, so keep it an occasional nudge rather
    // than a persistent warning. The first reminder is never shown before the
    // session has processed a full model context window, then it reappears at
    // context-window-sized token intervals as the session grows. Keep the
    // existing time gate as a short visibility window within each interval.
    let token_interval = token_threshold;
    let token_window = (token_interval / 20).clamp(10_000, 100_000);
    if (total_tokens - token_threshold) % token_interval >= token_window {
        return None;
    }
    if elapsed_secs % 300 >= 10 {
        return None;
    }

    let tokens = format_stream_tokens(total_tokens);
    let compactions = if compaction_count > 0 {
        format!(
            " and {compaction_count} compact{}",
            if compaction_count == 1 { "" } else { "s" }
        )
    } else {
        String::new()
    };

    Some(format!(
        "Session history: {tokens} tokens processed{compactions}; /clear starts fresh context"
    ))
}

fn connection_phase_label(phase: &ConnectionPhase) -> String {
    match phase {
        ConnectionPhase::Authenticating => "refreshing auth".to_string(),
        ConnectionPhase::Connecting => "connecting".to_string(),
        ConnectionPhase::SendingRequest => "sending context".to_string(),
        ConnectionPhase::WaitingForResponse => "waiting for response".to_string(),
        ConnectionPhase::Streaming => "streaming".to_string(),
        ConnectionPhase::Retrying { attempt, max } => format!("retrying {}/{}", attempt, max),
    }
}

fn display_connection_type(connection_type: &str) -> String {
    match connection_type.trim() {
        "https/sse" => "https".to_string(),
        "websocket/persistent-fresh" => "websocket".to_string(),
        "websocket/persistent-reuse" => "existing websocket".to_string(),
        other => other.to_string(),
    }
}

fn normalize_status_detail(detail: &str) -> Option<String> {
    let trimmed = detail.trim();
    if trimmed.is_empty() {
        return None;
    }

    Some(
        match trimmed {
            "fresh websocket" => "opening websocket",
            "reusing websocket" => "using existing websocket",
            "websocket healthcheck" => "verifying websocket",
            "https fallback" => "using https fallback",
            other => other,
        }
        .to_string(),
    )
}

fn transport_label_overlaps(left: &str, right: &str) -> bool {
    let left = left.trim().to_ascii_lowercase();
    let right = right.trim().to_ascii_lowercase();
    !left.is_empty()
        && !right.is_empty()
        && (left == right || left.contains(&right) || right.contains(&left))
}

fn collect_transport_context_labels(
    detail: Option<String>,
    connection: Option<String>,
    upstream: Option<String>,
) -> Vec<String> {
    let mut labels = Vec::new();

    if let Some(detail) = detail.filter(|detail| !detail.trim().is_empty()) {
        labels.push(detail);
    }

    if let Some(connection) = connection.filter(|conn| !conn.trim().is_empty()) {
        let overlaps_existing = labels
            .iter()
            .any(|existing| transport_label_overlaps(existing, &connection));
        if !overlaps_existing {
            labels.push(connection);
        }
    }

    if let Some(upstream) = upstream
        .map(|upstream| upstream.trim().to_string())
        .filter(|upstream| !upstream.is_empty())
    {
        labels.push(format!("via {}", upstream));
    }

    labels
}

fn streaming_liveness_label(
    time_str: String,
    stale_secs: Option<f32>,
    stream_message_ended: bool,
) -> String {
    if stream_message_ended {
        return time_str;
    }
    match stale_secs {
        Some(s) if s > 10.0 => format!("(stalled {:.0}s) · {}", s, time_str),
        Some(s) if s > 2.0 => format!("(no tokens {:.0}s) · {}", s, time_str),
        _ => time_str,
    }
}

fn batch_progress_state(
    batch_prog: Option<crate::bus::BatchProgress>,
    initial_total: Option<usize>,
) -> (usize, usize, Option<String>) {
    match batch_prog {
        Some(progress) => (progress.completed, progress.total, progress.last_completed),
        None => (0, initial_total.unwrap_or(0), None),
    }
}

fn batch_running_summary(batch_prog: &crate::bus::BatchProgress) -> Option<String> {
    summarize_batch_running_tools_compact(&batch_prog.running)
}

fn append_batch_progress_spans(
    spans: &mut Vec<Span<'static>>,
    anim_color: Color,
    batch_prog: Option<crate::bus::BatchProgress>,
    initial_total: Option<usize>,
) {
    let running_summary = batch_prog.as_ref().and_then(batch_running_summary);
    let (completed, total, last_completed) = batch_progress_state(batch_prog, initial_total);

    if total > 0 {
        spans.push(Span::styled(
            format!(" · {}/{} done", completed, total),
            Style::default().fg(anim_color).bold(),
        ));
    }

    if let Some(running) = running_summary {
        spans.push(Span::styled(
            format!(" · running: {}", running),
            Style::default().fg(dim_color()),
        ));
    }

    if let Some(tool_name) = last_completed.filter(|_| completed < total) {
        spans.push(Span::styled(
            format!(" · last done: {}", tool_name),
            Style::default().fg(dim_color()),
        ));
    }
}

/// Shared by the open session status line and its lightweight todo-lane observer.
/// No provider or worker state is inferred here: absent telemetry stays absent.
pub(super) fn live_processing_status_line(
    status: &crate::protocol::SwarmLiveStatus,
    stale_secs: Option<f32>,
    spinner: &'static str,
) -> Line<'static> {
    let single_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let elapsed = format_elapsed(status.elapsed_ms as f32 / 1000.0);
    let transport = collect_transport_context_labels(
        status
            .status_detail
            .as_deref()
            .and_then(normalize_status_detail),
        status
            .connection_type
            .as_deref()
            .map(display_connection_type),
        None,
    );
    let tokens = match (status.input_tokens, status.output_tokens) {
        (None, None) => None,
        (input, output) => Some(format!(
            "↑{} ↓{}",
            input
                .map(format_stream_tokens)
                .unwrap_or_else(|| "?".into()),
            output
                .map(format_stream_tokens)
                .unwrap_or_else(|| "?".into())
        )),
    };
<<<<<<< HEAD

    let mut line = if let Some(build_progress) = crate::build::read_build_progress() {
        let spinner = super::activity_indicator(elapsed, 12.5);
        Line::from(vec![
            Span::styled(spinner, Style::default().fg(rgb(255, 193, 7))),
            Span::styled(
                format!(" {}", build_progress),
                Style::default().fg(rgb(255, 193, 7)),
            ),
        ])
    } else if let Some(remaining) = app.rate_limit_remaining() {
        let secs = remaining.as_secs();
        let spinner = super::activity_indicator(elapsed, 4.0);
        let time_str = if secs >= 3600 {
            let hours = secs / 3600;
            let mins = (secs % 3600) / 60;
            format!("{}h {}m", hours, mins)
        } else if secs >= 60 {
            let mins = secs / 60;
            let s = secs % 60;
            format!("{}m {}s", mins, s)
        } else {
            format!("{}s", secs)
        };
        Line::from(vec![
            Span::styled(spinner, Style::default().fg(rgb(255, 193, 7))),
            Span::styled(
                format!(
                    " Rate limited. Auto-retry in {}...{}",
                    time_str, queued_suffix
                ),
                Style::default().fg(rgb(255, 193, 7)),
            ),
        ])
    } else if app.is_processing() {
        let spinner = super::activity_indicator(elapsed, 12.5);

        match app.status() {
            ProcessingStatus::Idle => {
                let stats = app.swarm_stats();
                if stats.active > 0 || stats.failed > 0 {
                    let mut spans = Vec::new();
                    if stats.active > 0 {
                        spans.push(Span::styled(
                            format!("\u{25b8} {} active", stats.active),
                            Style::default().fg(rgb(0, 200, 0)),
                        ));
                    }
                    if stats.completed > 0 {
                        if !spans.is_empty() {
                            spans.push(Span::styled(" ", Style::default().fg(dim_color())));
                        }
                        spans.push(Span::styled(
                            format!("\u{25cf} {} done", stats.completed),
                            Style::default().fg(dim_color()),
                        ));
                    }
                    if stats.failed > 0 {
                        if !spans.is_empty() {
                            spans.push(Span::styled(" ", Style::default().fg(dim_color())));
                        }
                        spans.push(Span::styled(
                            format!("\u{2717} {} failed", stats.failed),
                            Style::default().fg(rgb(255, 80, 80)),
                        ));
                    }
                    Line::from(spans)
                } else {
                    Line::from("")
                }
            }
            ProcessingStatus::Sending => {
                let mut spans = vec![
                    Span::styled(spinner, Style::default().fg(ai_color())),
                    Span::styled(
                        format!(" [sending] {}", format_elapsed(elapsed)),
                        Style::default().fg(status_text_color()),
                    ),
                ];
                push_queued_suffix(&mut spans, &queued_suffix);
                Line::from(spans)
            }
            ProcessingStatus::Connecting(ref phase) => {
                let mut label = format!(
                    " [{}] {}",
                    connection_phase_label(phase),
                    format_elapsed(elapsed)
                );
                append_transport_context(&mut label, app);
                // "Suspiciously long" is measured per connection attempt, not
                // across the whole turn, so later round-trips don't immediately
                // render yellow just because the turn has been running a while.
                let phase_elapsed = app
                    .connection_phase_elapsed()
                    .map_or(elapsed, |d| d.as_secs_f32());
                let label_color = match phase {
                    crate::message::ConnectionPhase::Retrying { .. } => rgb(255, 193, 7),
                    crate::message::ConnectionPhase::Authenticating if phase_elapsed > 10.0 => {
                        rgb(255, 193, 7)
                    }
                    crate::message::ConnectionPhase::Connecting if phase_elapsed > 10.0 => {
                        rgb(255, 193, 7)
                    }
                    crate::message::ConnectionPhase::SendingRequest if phase_elapsed > 10.0 => {
                        rgb(255, 193, 7)
                    }
                    _ => status_text_color(),
                };
                let mut spans = vec![
                    Span::styled(spinner, Style::default().fg(ai_color())),
                    Span::styled(label, Style::default().fg(label_color)),
                ];
                push_queued_suffix(&mut spans, &queued_suffix);
                Line::from(spans)
            }
            ProcessingStatus::Thinking(_start) => {
                let mut label = format!(" [thinking] {}", format_elapsed(elapsed));
                append_transport_context(&mut label, app);
                let mut spans = vec![
                    Span::styled(spinner, Style::default().fg(ai_color())),
                    Span::styled(label, Style::default().fg(status_text_color())),
                ];
                push_queued_suffix(&mut spans, &queued_suffix);
                Line::from(spans)
            }
            ProcessingStatus::Streaming => {
                let time_str = format_elapsed(elapsed);
                let (input_tokens, output_tokens) = app.streaming_tokens();
                let stream_message_ended = app.stream_message_ended();
                let mut status_text =
                    streaming_liveness_label(time_str, stale_secs, stream_message_ended);
                if let Some(tps) = app.output_tps() {
                    status_text = format!("{} · {:.1} tps", status_text, tps);
                }
                if input_tokens > 0 || output_tokens > 0 {
                    status_text = format!(
                        "{} · ↑{} ↓{}",
                        status_text,
                        format_stream_tokens(input_tokens),
                        format_stream_tokens(output_tokens)
                    );
                }
                append_transport_context(&mut status_text, app);
                if let Some(problem) = kv_cache_problem {
                    let miss_tokens = problem.affected_tokens.unwrap_or(0);
                    let miss_str = if miss_tokens >= 1000 {
                        format!("{}k", miss_tokens / 1000)
                    } else if miss_tokens > 0 {
                        format!("{}", miss_tokens)
                    } else {
                        "kv".to_string()
                    };
                    status_text = format!("⚠ {} cache miss · {}", miss_str, status_text);
                }
                let spans = streaming_status_spans(
                    spinner,
                    status_text,
                    stream_message_ended,
                    kv_cache_problem.is_some(),
                    &queued_suffix,
                );
                Line::from(spans)
            }
            ProcessingStatus::WaitingForNetwork { listener } => {
                let mut spans = vec![
                    Span::styled("↻ ", Style::default().fg(rgb(255, 193, 7))),
                    Span::styled(
                        format!(
                            "[offline] waiting to retry · {} · {}",
                            listener,
                            format_elapsed(elapsed)
                        ),
                        Style::default().fg(rgb(255, 193, 7)),
                    ),
                ];
                push_queued_suffix(&mut spans, &queued_suffix);
                Line::from(spans)
            }
            ProcessingStatus::RunningTool(ref name) => {
                let anim_color = ai_color();
                let batch_prog = app.batch_progress();
                let is_batch = name == "batch";
                // For batch: compute initial total from the streaming tool call input
                let batch_total_initial = if is_batch {
                    app.streaming_tool_calls()
                        .last()
                        .and_then(|tc| tc.input.get("tool_calls"))
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                } else {
                    None
                };
                let tool_detail = if is_batch {
                    None // batch always uses progress display
                } else {
                    app.streaming_tool_calls()
                        .last()
                        .map(get_tool_activity_detail)
                        .filter(|s| !s.is_empty())
                };
                let experimental_notice = app.active_experimental_feature_notice();
                let subagent = app.subagent_status();

                let mut spans =
                    running_tool_header_spans(spinner, name, tool_detail.as_deref(), anim_color);

                // For batch tool: show "completed/total · last_tool" progress
                if is_batch {
                    append_batch_progress_spans(
                        &mut spans,
                        anim_color,
                        batch_prog,
                        batch_total_initial,
                    );
                }

                if let Some(notice) = experimental_notice {
                    spans.push(Span::styled(
                        format!(" · ⚠ {}", notice),
                        Style::default().fg(rgb(255, 193, 7)).bold(),
                    ));
                }

                if let Some(status) = subagent {
                    spans.push(Span::styled(
                        format!(" ({})", status),
                        Style::default().fg(status_text_color()),
                    ));
                }
                for label in transport_context_labels(app) {
                    spans.push(Span::styled(
                        format!(" · {}", label),
                        Style::default().fg(status_text_color()),
                    ));
                }
                spans.push(Span::styled(
                    format!(" · {}", format_elapsed(elapsed)),
                    Style::default().fg(status_text_color()),
                ));

                if let Some(problem) = kv_cache_problem {
                    let miss_tokens = problem.affected_tokens.unwrap_or(0);
                    let miss_str = if miss_tokens >= 1000 {
                        format!("{}k", miss_tokens / 1000)
                    } else if miss_tokens > 0 {
                        format!("{}", miss_tokens)
                    } else {
                        "kv".to_string()
                    };
                    spans.push(Span::styled(
                        format!(" · ⚠ {} cache miss", miss_str),
                        Style::default().fg(rgb(255, 193, 7)),
                    ));
                }

||||||| 752df77d3

    let line = if let Some(build_progress) = crate::build::read_build_progress() {
        let spinner = super::activity_indicator(elapsed, 12.5);
        Line::from(vec![
            Span::styled(spinner, Style::default().fg(rgb(255, 193, 7))),
            Span::styled(
                format!(" {}", build_progress),
                Style::default().fg(rgb(255, 193, 7)),
            ),
        ])
    } else if let Some(remaining) = app.rate_limit_remaining() {
        let secs = remaining.as_secs();
        let spinner = super::activity_indicator(elapsed, 4.0);
        let time_str = if secs >= 3600 {
            let hours = secs / 3600;
            let mins = (secs % 3600) / 60;
            format!("{}h {}m", hours, mins)
        } else if secs >= 60 {
            let mins = secs / 60;
            let s = secs % 60;
            format!("{}m {}s", mins, s)
        } else {
            format!("{}s", secs)
        };
        Line::from(vec![
            Span::styled(spinner, Style::default().fg(rgb(255, 193, 7))),
            Span::styled(
                format!(
                    " Rate limited. Auto-retry in {}...{}",
                    time_str, queued_suffix
                ),
                Style::default().fg(rgb(255, 193, 7)),
            ),
        ])
    } else if app.is_processing() {
        let spinner = super::activity_indicator(elapsed, 12.5);

        match app.status() {
            ProcessingStatus::Idle => Line::from(""),
            ProcessingStatus::Sending => {
                let mut spans = vec![
                    Span::styled(spinner, Style::default().fg(ai_color())),
                    Span::styled(
                        format!(" sending… {}", format_elapsed(elapsed)),
                        Style::default().fg(dim_color()),
                    ),
                ];
                push_queued_suffix(&mut spans, &queued_suffix);
                Line::from(spans)
            }
            ProcessingStatus::Connecting(ref phase) => {
                let mut label = format!(
                    " {}… {}",
                    connection_phase_label(phase),
                    format_elapsed(elapsed)
                );
                append_transport_context(&mut label, app);
                // "Suspiciously long" is measured per connection attempt, not
                // across the whole turn, so later round-trips don't immediately
                // render yellow just because the turn has been running a while.
                let phase_elapsed = app
                    .connection_phase_elapsed()
                    .map_or(elapsed, |d| d.as_secs_f32());
                let label_color = match phase {
                    crate::message::ConnectionPhase::Retrying { .. } => rgb(255, 193, 7),
                    crate::message::ConnectionPhase::Authenticating if phase_elapsed > 10.0 => {
                        rgb(255, 193, 7)
                    }
                    crate::message::ConnectionPhase::Connecting if phase_elapsed > 10.0 => {
                        rgb(255, 193, 7)
                    }
                    crate::message::ConnectionPhase::SendingRequest if phase_elapsed > 10.0 => {
                        rgb(255, 193, 7)
                    }
                    _ => dim_color(),
                };
                let mut spans = vec![
                    Span::styled(spinner, Style::default().fg(ai_color())),
                    Span::styled(label, Style::default().fg(label_color)),
                ];
                push_queued_suffix(&mut spans, &queued_suffix);
                Line::from(spans)
            }
            ProcessingStatus::Thinking(_start) => {
                let mut label = format!(" thinking… {}", format_elapsed(elapsed));
                append_transport_context(&mut label, app);
                let mut spans = vec![
                    Span::styled(spinner, Style::default().fg(ai_color())),
                    Span::styled(label, Style::default().fg(dim_color())),
                ];
                push_queued_suffix(&mut spans, &queued_suffix);
                Line::from(spans)
            }
            ProcessingStatus::Streaming => {
                let time_str = format_elapsed(elapsed);
                let (input_tokens, output_tokens) = app.streaming_tokens();
                let stream_message_ended = app.stream_message_ended();
                let mut status_text =
                    streaming_liveness_label(time_str, stale_secs, stream_message_ended);
                if let Some(tps) = app.output_tps() {
                    status_text = format!("{} · {:.1} tps", status_text, tps);
                }
                if input_tokens > 0 || output_tokens > 0 {
                    status_text = format!(
                        "{} · ↑{} ↓{}",
                        status_text,
                        format_stream_tokens(input_tokens),
                        format_stream_tokens(output_tokens)
                    );
                }
                append_transport_context(&mut status_text, app);
                if let Some(problem) = kv_cache_problem {
                    let miss_tokens = problem.affected_tokens.unwrap_or(0);
                    let miss_str = if miss_tokens >= 1000 {
                        format!("{}k", miss_tokens / 1000)
                    } else if miss_tokens > 0 {
                        format!("{}", miss_tokens)
                    } else {
                        "kv".to_string()
                    };
                    status_text = format!("⚠ {} cache miss · {}", miss_str, status_text);
                }
                let spans = streaming_status_spans(
                    spinner,
                    status_text,
                    stream_message_ended,
                    kv_cache_problem.is_some(),
                    &queued_suffix,
                );
                Line::from(spans)
            }
            ProcessingStatus::WaitingForNetwork { listener } => {
                let mut spans = vec![
                    Span::styled("↻ ", Style::default().fg(rgb(255, 193, 7))),
                    Span::styled(
                        format!(
                            "network disconnected, waiting to retry · {} · {}",
                            listener,
                            format_elapsed(elapsed)
                        ),
                        Style::default().fg(rgb(255, 193, 7)),
                    ),
                ];
                push_queued_suffix(&mut spans, &queued_suffix);
                Line::from(spans)
            }
            ProcessingStatus::RunningTool(ref name) => {
                let anim_color = ai_color();
                let batch_prog = app.batch_progress();
                let is_batch = name == "batch";
                // For batch: compute initial total from the streaming tool call input
                let batch_total_initial = if is_batch {
                    app.streaming_tool_calls()
                        .last()
                        .and_then(|tc| tc.input.get("tool_calls"))
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                } else {
                    None
                };
                let tool_detail = if is_batch {
                    None // batch always uses progress display
                } else {
                    app.streaming_tool_calls()
                        .last()
                        .map(get_tool_activity_detail)
                        .filter(|s| !s.is_empty())
                };
                let experimental_notice = app.active_experimental_feature_notice();
                let subagent = app.subagent_status();

                let mut spans =
                    running_tool_header_spans(spinner, name, tool_detail.as_deref(), anim_color);

                // For batch tool: show "completed/total · last_tool" progress
                if is_batch {
                    append_batch_progress_spans(
                        &mut spans,
                        anim_color,
                        batch_prog,
                        batch_total_initial,
                    );
                }

                if let Some(notice) = experimental_notice {
                    spans.push(Span::styled(
                        format!(" · ⚠ {}", notice),
                        Style::default().fg(rgb(255, 193, 7)).bold(),
                    ));
                }

                if let Some(status) = subagent {
                    spans.push(Span::styled(
                        format!(" ({})", status),
                        Style::default().fg(dim_color()),
                    ));
                }
                for label in transport_context_labels(app) {
                    spans.push(Span::styled(
                        format!(" · {}", label),
                        Style::default().fg(dim_color()),
                    ));
                }
                spans.push(Span::styled(
                    format!(" · {}", format_elapsed(elapsed)),
                    Style::default().fg(dim_color()),
                ));

                if let Some(problem) = kv_cache_problem {
                    let miss_tokens = problem.affected_tokens.unwrap_or(0);
                    let miss_str = if miss_tokens >= 1000 {
                        format!("{}k", miss_tokens / 1000)
                    } else if miss_tokens > 0 {
                        format!("{}", miss_tokens)
                    } else {
                        "kv".to_string()
                    };
                    spans.push(Span::styled(
                        format!(" · ⚠ {} cache miss", miss_str),
                        Style::default().fg(rgb(255, 193, 7)),
                    ));
                }

=======
    let mut spans = match status.phase.as_str() {
        "running" => {
            let mut spans = vec![
                Span::styled(spinner, Style::default().fg(ai_color())),
                Span::styled(
                    format!(" working… {elapsed}"),
                    Style::default().fg(dim_color()),
                ),
            ];
            if let Some(activity) = &status.tool_intent {
>>>>>>> origin/feat/desktop-canvas-journal
                spans.push(Span::styled(
                    format!(" · {}", single_line(activity)),
                    Style::default().fg(ai_color()),
                ));
            }
            spans
        }
        "running_tool" => running_tool_header_spans(
            spinner,
            &single_line(status.tool_name.as_deref().unwrap_or("tool")),
            status.tool_intent.as_deref().map(single_line).as_deref(),
            ai_color(),
        ),
        "streaming" => {
            let mut label =
                streaming_liveness_label(elapsed.clone(), stale_secs, status.stream_message_ended);
            if let Some(tps) = status.output_tps_milli {
                label.push_str(&format!(" · {:.1} tps", tps as f64 / 1000.0));
            }
            streaming_status_spans(spinner, label, status.stream_message_ended, false, "")
        }
        "sending" | "thinking" | "connecting" => {
            let label = if status.phase == "connecting" {
                match status.connection_phase.as_deref().unwrap_or("connecting") {
                    "authenticating" => "refreshing auth",
                    "sending_request" => "sending context",
                    "waiting_for_response" => "waiting for response",
                    phase => phase,
                }
            } else {
                status.phase.as_str()
            };
            vec![
                Span::styled(spinner, Style::default().fg(ai_color())),
                Span::styled(
                    format!(" {}… {elapsed}", single_line(label)),
                    Style::default().fg(dim_color()),
                ),
            ]
        }
        _ => {
            let reason = status
                .stop_reason
                .as_deref()
                .or(status.status_detail.as_deref())
                .unwrap_or(match status.phase.as_str() {
                    "completed" | "done" => "completed",
                    "failed" | "crashed" => "failed",
                    "stopped" => "stopped",
                    "cancelled" => "cancelled",
                    "waiting" => "waiting",
                    "blocked" => "blocked",
                    "waiting_network" => "network disconnected, waiting to retry",
                    "ready" => "ready",
                    "queued" => "queued",
                    _ => "idle",
                });
            let glyph = match status.phase.as_str() {
                "completed" | "done" => "✓",
                "failed" | "crashed" => "✗",
                "waiting" => "◷",
                "blocked" => "⊘",
                _ => "◼",
            };
            return Line::from(vec![Span::styled(
                format!("{glyph} {} · {elapsed}", single_line(reason)),
                Style::default().fg(rgb(225, 165, 90)),
            )]);
        }
    };
<<<<<<< HEAD

    crate::memory::check_staleness();

    // In very narrow panes (< 35 cols) truncate the status line to avoid
    // wrapping or visual overflow.  For streaming/tool lines, strip the
    // " [tag] " prefix first so the actual status text gets most of the space.
    let effective_width = area.width as usize;
    if effective_width > 0 && effective_width < 35 {
        line = truncate_line_for_narrow(line, effective_width);
    }

    if app.centered_mode() {
        frame.render_widget(Paragraph::new(line.alignment(Alignment::Center)), area);
        return;
||||||| 752df77d3

    crate::memory::check_staleness();

    if app.centered_mode() {
        frame.render_widget(Paragraph::new(line.alignment(Alignment::Center)), area);
        return;
=======
    if let Some(tokens) = tokens {
        spans.push(Span::styled(
            format!(" · {tokens}"),
            Style::default().fg(dim_color()),
        ));
>>>>>>> origin/feat/desktop-canvas-journal
    }
    for label in transport {
        spans.push(Span::styled(
            format!(" · {}", single_line(&label)),
            Style::default().fg(dim_color()),
        ));
    }
    if status.phase == "running_tool" {
        spans.push(Span::styled(
            format!(" · {elapsed}"),
            Style::default().fg(dim_color()),
        ));
    }
    Line::from(spans)
}

fn live_status_snapshot(app: &dyn TuiState, elapsed: f32) -> crate::protocol::SwarmLiveStatus {
    let (input, output) = app.streaming_tokens();
    crate::protocol::SwarmLiveStatus {
        elapsed_ms: (elapsed * 1000.0) as u64,
        input_tokens: Some(input),
        output_tokens: Some(output),
        output_tps_milli: app.output_tps().map(|tps| (tps * 1000.0) as u64),
        connection_type: app.connection_type(),
        status_detail: app.status_detail(),
        stream_message_ended: app.stream_message_ended(),
        ..Default::default()
    }
}

/// Background launches finish their tool call immediately, but the work and
/// its intent must remain visible while the agent moves on to another tool.
fn status_with_background_tasks(
    foreground: Line<'static>,
    tasks: &[crate::tui::BackgroundTaskRow],
    width: usize,
    processing: bool,
) -> Line<'static> {
    use crate::tui::BackgroundTaskRowStatus;
    use jcode_tui_render::truncate_line_with_ellipsis_to_width as fit;

    let running: Vec<_> = tasks
        .iter()
        .filter(|task| task.status == BackgroundTaskRowStatus::Running)
        .collect();
    if running.is_empty() {
        return fit(&foreground, width);
    }
    let labels = running
        .iter()
        .map(|task| task.label.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join(" · ");
    let background = Line::from(Span::styled(
        format!("bg {}: {}", running.len(), labels),
        Style::default().fg(ai_color()),
    ));
    // Idle tips must not displace actual work. While processing, reserve space
    // for both activities rather than letting a long foreground intent hide bg.
    if !processing || foreground.width() == 0 || width < 24 {
        return fit(&background, width);
    }
    let background_width = background.width().min(width / 2);
    let mut line = fit(&foreground, width.saturating_sub(background_width + 3));
    line.spans
        .push(Span::styled(" · ", Style::default().fg(dim_color())));
    line.spans.extend(fit(&background, background_width).spans);
    line
}

fn running_tool_header_spans(
    spinner: &'static str,
    name: &str,
    detail: Option<&str>,
    anim_color: Color,
) -> Vec<Span<'static>> {
    let mut spans = vec![
        Span::styled(spinner, Style::default().fg(anim_color)),
        Span::styled(
            format!(" [tool: {}]", name),
            Style::default().fg(status_text_color()).bold(),
        ),
    ];
    if let Some(detail) = detail {
        spans.push(Span::styled(
            format!(" {}", detail),
            Style::default().fg(status_text_color()),
        ));
    }
    spans
}

/// Append the "+N queued" suffix span (in the queued accent color) when there
/// are queued follow-up messages. Centralizes the repeated check/styling shared
/// by every processing-status branch in `draw_status`.
fn push_queued_suffix(spans: &mut Vec<Span<'static>>, queued_suffix: &str) {
    if !queued_suffix.is_empty() {
        spans.push(Span::styled(
            queued_suffix.to_string(),
            Style::default().fg(queued_color()),
        ));
    }
}

/// Truncate a status line to fit within `max_cols` characters.
///
/// In narrow panes (< 35 cols) the full status lines (which include spinners,
/// bracketed state labels, token counts, etc.) would overflow the available
/// width.  Ratatui handles visual clipping automatically, but we also strip
/// the bracketed prefix for streaming/tool statuses so the actual status text
/// gets the limited horizontal space rather than wasting it on the spinner and
/// tag.
fn truncate_line_for_narrow(line: Line<'static>, max_cols: usize) -> Line<'static> {
    use unicode_width::UnicodeWidthStr;
    let mut remaining = max_cols;
    let spans: Vec<Span<'static>> = line
        .spans
        .into_iter()
        .filter_map(|span| {
            if remaining == 0 {
                return None;
            }
            let s: &str = span.content.as_ref();
            let w = UnicodeWidthStr::width(s);
            if w == 0 {
                return None;
            }
            if w <= remaining {
                remaining -= w;
                Some(Span::styled(s.to_string(), span.style))
            } else {
                // Truncate with ellipsis.  Stop one character early so the
                // ellipsis fits within `remaining` when it is appended.
                let mut out = String::with_capacity(remaining);
                let mut used = 0;
                for ch in s.chars() {
                    let cw = UnicodeWidthStr::width(ch.to_string().as_str());
                    // Would this char leave room for the ellipsis?
                    if used + cw + 1 > remaining {
                        break;
                    }
                    out.push(ch);
                    used += cw;
                }
                if used < remaining {
                    out.push('…');
                }
                remaining = 0;
                Some(Span::styled(out, span.style))
            }
        })
        .collect();
    Line::from(spans)
}

fn streaming_status_spans(
    spinner: &'static str,
    status_text: String,
    _stream_message_ended: bool,
    has_warning: bool,
    queued_suffix: &str,
) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    spans.push(Span::styled(spinner, Style::default().fg(ai_color())));
    spans.push(Span::styled(
        format!(" [streaming] {}", status_text),
        Style::default().fg(if has_warning {
            rgb(255, 193, 7)
        } else {
            status_text_color()
        }),
    ));
    push_queued_suffix(&mut spans, queued_suffix);
    spans
}

#[cfg(test)]
#[path = "ui_input/status_tests.rs"]
mod tests;

<<<<<<< HEAD
    #[test]
    fn reset_status_hint_requires_openai_oauth_and_fresh_exhausted_account() {
        use crate::tui::info_widget::AuthMethod;
        let mut usage = crate::usage::OpenAIUsageData {
            openai_reset_credits: Some(crate::usage::OpenAiResetCredits {
                available_count: 2,
                available_expirations: Vec::new(),
                account_label: Some("work".into()),
                ordinary_usage_allowed: Some(false),
            }),
            fetched_at: Some(std::time::Instant::now()),
            ..Default::default()
        };
        assert_eq!(
            openai_reset_status_hint(AuthMethod::OpenAIOAuth, &usage, Some("work")),
            Some(
                "2 resets available · expiry unknown (2 resets) · /reset usage limits openai"
                    .to_owned()
            )
        );
        for auth in [
            AuthMethod::OpenAIApiKey,
            AuthMethod::AnthropicOAuth,
            AuthMethod::Unknown,
        ] {
            assert_eq!(openai_reset_status_hint(auth, &usage, Some("work")), None);
        }
        assert_eq!(
            openai_reset_status_hint(AuthMethod::OpenAIOAuth, &usage, Some("other")),
            None
        );
        usage
            .openai_reset_credits
            .as_mut()
            .unwrap()
            .ordinary_usage_allowed = Some(true);
        assert_eq!(
            openai_reset_status_hint(AuthMethod::OpenAIOAuth, &usage, Some("work")),
            None
        );
        usage
            .openai_reset_credits
            .as_mut()
            .unwrap()
            .ordinary_usage_allowed = Some(false);
        usage.fetched_at = None;
        assert_eq!(
            openai_reset_status_hint(AuthMethod::OpenAIOAuth, &usage, Some("work")),
            None
        );
    }

    #[test]
    fn reset_status_hint_lists_each_expiry_and_marks_missing_metadata() {
        use crate::tui::info_widget::AuthMethod;
        let mut usage = crate::usage::OpenAIUsageData {
            openai_reset_credits: Some(crate::usage::OpenAiResetCredits {
                available_count: 4,
                available_expirations: vec![
                    Some("2099-05-01T03:30:00+03:00".into()),
                    Some("2099-06-01T00:00:00Z".into()),
                    Some("not-a-date".into()),
                ],
                account_label: None,
                ordinary_usage_allowed: Some(false),
            }),
            fetched_at: Some(std::time::Instant::now()),
            ..Default::default()
        };
        assert_eq!(
            openai_reset_status_hint(AuthMethod::OpenAIOAuth, &usage, None).unwrap(),
            "4 resets available · expires 2099-05-01 00:30 UTC, expires 2099-06-01 00:00 UTC, expiry unknown (2 resets) · /reset usage limits openai"
        );
        let credits = usage.openai_reset_credits.as_mut().unwrap();
        credits.available_count = 1;
        credits.available_expirations = vec![None];
        assert_eq!(
            openai_reset_status_hint(AuthMethod::OpenAIOAuth, &usage, None).unwrap(),
            "1 reset available · expiry unknown (1 reset) · /reset usage limits openai"
        );
        usage.openai_reset_credits.as_mut().unwrap().available_count = 0;
        assert!(openai_reset_status_hint(AuthMethod::OpenAIOAuth, &usage, None).is_none());
    }

    #[test]
    fn swarm_effort_model_status_uses_shared_label() {
        for mode in ["swarm", "swarm-deep"] {
            assert_eq!(
                overscroll_short_reasoning(mode),
                Some(crate::tui::app::effort_display_label(mode))
            );
        }
        assert_eq!(overscroll_short_reasoning(" high "), Some("high"));
        assert_eq!(overscroll_short_reasoning(" "), None);
    }

    #[test]
    fn running_tool_header_emphasizes_detail_over_tool_name() {
        let accent = Color::Rgb(12, 34, 56);
        let spans = running_tool_header_spans("*", "bash", Some("cargo test"), accent);

        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].content.as_ref(), "*");
        assert_eq!(spans[0].style.fg, Some(accent));
        assert_eq!(spans[1].content.as_ref(), " [tool: bash]");
        assert_eq!(spans[1].style.fg, Some(status_text_color()));
        assert!(spans[1].style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(spans[2].content.as_ref(), " cargo test");
        assert_eq!(spans[2].style.fg, Some(status_text_color()));
    }

    #[test]
    fn truncate_line_for_narrow_short_text_unchanged() {
        let line = Line::from(vec![Span::styled("hello", Style::default())]);
        let truncated = truncate_line_for_narrow(line, 35);
        assert_eq!(truncated.spans.len(), 1);
        assert_eq!(truncated.spans[0].content.as_ref(), "hello");
    }

    #[test]
    fn truncate_line_for_narrow_long_text_truncated_with_ellipsis() {
        use unicode_width::UnicodeWidthStr;
        let text = "[sending] 4.2s · ↑120 ↓340";
        let line = Line::from(vec![Span::styled(text, Style::default())]);
        let truncated = truncate_line_for_narrow(line, 15);
        // The function clips display width, not byte length.  The string
        // contains a 2-byte '·' (U+00B7) so the UTF-8 byte count can exceed
        // `max_cols` even when the display width is exactly `max_cols`.
        let rendered: String = truncated.spans.iter().map(|s| s.content.as_ref()).collect();
        let display_cols = UnicodeWidthStr::width(rendered.as_str());
        assert!(
            display_cols <= 15,
            "got display_cols={display_cols} (bytes={}): {rendered}",
            rendered.len()
        );
        assert!(rendered.ends_with('…'), "expected ellipsis: {rendered}");
    }

    #[test]
    fn truncate_line_for_narrow_multiple_spans() {
        let line = Line::from(vec![
            Span::styled("⏳ ", Style::default()),
            Span::styled("[sending] 4.2s", Style::default()),
        ]);
        let truncated = truncate_line_for_narrow(line, 8);
        let total_width: usize = truncated
            .spans
            .iter()
            .map(|s| unicode_width::UnicodeWidthStr::width(s.content.as_ref()))
            .sum();
        // Span 1 "⏳ " = 2 display cols; span 2 is truncated to the
        // remaining 6 display cols, which fills 5 ASCII chars ('[send')
        // plus a 1-col '…' ellipsis.  Total = 2 + 6 = 8 display cols.
        assert_eq!(total_width, 8, "exact cumulative width: got {total_width}");
        // Sanity: at least one span must end with the ellipsis so the
        // truncation is visible to the operator.
        let rendered: String = truncated.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(
            rendered.ends_with('…'),
            "expected ellipsis in truncated line: {rendered}"
        );
    }

    #[test]
    fn truncate_line_for_narrow_zero_width_line() {
        let line = Line::from(vec![]);
        let truncated = truncate_line_for_narrow(line, 10);
        assert!(truncated.spans.is_empty());
||||||| 752df77d3
    #[test]
    fn running_tool_header_emphasizes_detail_over_tool_name() {
        let accent = Color::Rgb(12, 34, 56);
        let spans = running_tool_header_spans("*", "bash", Some("cargo test"), accent);

        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].content.as_ref(), "*");
        assert_eq!(spans[0].style.fg, Some(accent));
        assert_eq!(spans[1].content.as_ref(), " running bash");
        assert_eq!(spans[1].style.fg, Some(dim_color()));
        assert!(!spans[1].style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(spans[2].content.as_ref(), " · cargo test");
        assert_eq!(spans[2].style.fg, Some(accent));
        assert!(spans[2].style.add_modifier.contains(Modifier::BOLD));
=======
pub(crate) fn openai_reset_status_hint(
    auth_method: super::info_widget::AuthMethod,
    usage: &crate::usage::OpenAIUsageData,
    account_label: Option<&str>,
) -> Option<String> {
    if auth_method != super::info_widget::AuthMethod::OpenAIOAuth
        || !usage.banked_reset_available_for_account(account_label)
    {
        return None;
>>>>>>> origin/feat/desktop-canvas-journal
    }
<<<<<<< HEAD

    #[test]
    fn visual_line_move_follows_soft_wrapped_rows() {
        // 20 chars, width 10 => two visual rows, no newline in the input.
        let input = "abcdefghijklmnopqrst";
        // Cursor at col 3 of row 1 (char 13) moving up lands on col 3 of row 0.
        assert_eq!(visual_line_move(input, 13, 10, -1), Some(3));
        // And back down again.
        assert_eq!(visual_line_move(input, 3, 10, 1), Some(13));
        // Already on the first/last row => None so history recall can take over.
        assert_eq!(visual_line_move(input, 3, 10, -1), None);
        assert_eq!(visual_line_move(input, 13, 10, 1), None);
    }

    #[test]
    fn visual_line_move_clamps_to_shorter_target_row() {
        let input = "abcdefghij\nxy";
        // Cursor at end of the short second row, up goes to col 2 of row 0.
        assert_eq!(visual_line_move(input, input.len(), 10, -1), Some(2));
        // From far along row 0, down clamps to the end of the short row.
        assert_eq!(visual_line_move(input, 8, 10, 1), Some(input.len()));
    }

    #[test]
    fn overscroll_provider_display_is_credential_neutral() {
        // The credential (OAuth vs API key) is reported by the adjacent auth
        // chip from canonical resolution; the provider name must not bake in a
        // credential or the two can contradict (e.g. "Claude OAuth · API key").
        assert_eq!(overscroll_provider_display("claude"), "Claude");
        assert_eq!(overscroll_provider_display("anthropic"), "Anthropic");
        assert!(!overscroll_provider_display("claude").contains("OAuth"));
        assert!(!overscroll_provider_display("anthropic").contains("API"));
    }

    #[test]
    fn session_history_warning_is_clear_and_occasional() {
        assert!(occasional_session_history_warning(249_999, 0, None, 100, 0).is_none());
        assert!(occasional_session_history_warning(300_000, 0, None, 63, 0).is_none());
        assert!(occasional_session_history_warning(300_000, 0, None, 100, 10).is_none());
        assert!(occasional_session_history_warning(199_999, 0, Some(200_000), 100, 0).is_none());
        assert!(occasional_session_history_warning(300_000, 0, Some(400_000), 100, 0).is_none());
        assert!(occasional_session_history_warning(450_000, 0, Some(400_000), 100, 0).is_none());

        let warning = occasional_session_history_warning(2_500_000, 4, Some(500_000), 100, 0)
            .expect("large sessions should get a brief reminder");
        assert!(warning.contains("Session history: 2.5M tokens processed and 4 compacts"));
        assert!(warning.contains("/clear starts fresh context"));
        assert!(!warning.contains("Context usage"));
    }

    #[test]
    fn command_suggestion_window_start_scrolls_after_visible_limit() {
        let limit = app::COMMAND_SUGGESTION_VISIBLE_LIMIT;
        assert_eq!(command_suggestion_window_start(0, limit + 3), 0);
        assert_eq!(command_suggestion_window_start(limit - 1, limit + 3), 0);
        assert_eq!(command_suggestion_window_start(limit, limit + 3), 1);
        assert_eq!(command_suggestion_window_start(limit + 2, limit + 3), 3);
    }

    #[test]
    fn command_suggestions_overlay_prefers_space_below_input() {
        let frame = Rect::new(0, 0, 80, 20);
        let input_area = Rect::new(0, 10, 80, 1);

        assert_eq!(
            command_suggestions_overlay_rect(input_area, 3, frame),
            Some(Rect::new(0, 11, 80, 3))
        );
    }

    #[test]
    fn command_suggestions_overlay_flips_above_at_terminal_bottom() {
        let frame = Rect::new(0, 0, 80, 20);
        let input_area = Rect::new(0, 19, 80, 1);

        assert_eq!(
            command_suggestions_overlay_rect(input_area, 3, frame),
            Some(Rect::new(0, 16, 80, 3))
        );
    }

    #[test]
    fn command_suggestions_overlay_handles_zero_lines_and_no_space() {
        let frame = Rect::new(0, 0, 80, 20);
        let input_area = Rect::new(0, 10, 80, 1);
        assert_eq!(command_suggestions_overlay_rect(input_area, 0, frame), None);

        // Input fills the whole frame: nowhere to float, so no popover.
        let full = Rect::new(0, 0, 80, 20);
        assert_eq!(command_suggestions_overlay_rect(full, 3, frame), None);
    }

    #[test]
    fn batch_progress_spans_use_batch_chroma_for_initial_count() {
        let mut spans = Vec::new();
        let anim_color = rgb(12, 34, 56);

        append_batch_progress_spans(&mut spans, anim_color, None, Some(3));

        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].content.as_ref(), " · 0/3 done");
        assert_eq!(spans[0].style.fg, Some(anim_color));
        assert!(spans[0].style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn batch_progress_spans_make_last_completed_explicit() {
        let mut spans = Vec::new();

        append_batch_progress_spans(
            &mut spans,
            rgb(120, 130, 140),
            Some(crate::bus::BatchProgress {
                session_id: "s".to_string(),
                tool_call_id: "tc".to_string(),
                total: 3,
                completed: 1,
                last_completed: Some("read".to_string()),
                running: Vec::new(),
                subcalls: Vec::new(),
            }),
            Some(3),
        );

        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].content.as_ref(), " · 1/3 done");
        assert_eq!(spans[1].content.as_ref(), " · last done: read");
    }

    #[test]
    fn batch_progress_spans_hide_last_completed_when_batch_finished() {
        let mut spans = Vec::new();

        append_batch_progress_spans(
            &mut spans,
            rgb(120, 130, 140),
            Some(crate::bus::BatchProgress {
                session_id: "s".to_string(),
                tool_call_id: "tc".to_string(),
                total: 3,
                completed: 3,
                last_completed: Some("read".to_string()),
                running: Vec::new(),
                subcalls: Vec::new(),
            }),
            Some(3),
        );

        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].content.as_ref(), " · 3/3 done");
    }

    #[test]
    fn batch_progress_spans_show_running_subcall_detail() {
        let mut spans = Vec::new();

        append_batch_progress_spans(
            &mut spans,
            rgb(120, 130, 140),
            Some(crate::bus::BatchProgress {
                session_id: "s".to_string(),
                tool_call_id: "tc".to_string(),
                total: 2,
                completed: 0,
                last_completed: None,
                running: vec![crate::message::ToolCall {
                    id: "batch-1-bash".to_string(),
                    name: "bash".to_string(),
                    input: serde_json::json!({"command": "cargo test -p jcode"}),
                    intent: None,
                    thought_signature: None,
                }],
                subcalls: Vec::new(),
            }),
            Some(2),
        );

        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].content.as_ref(), " · 0/2 done");
        assert_eq!(spans[1].content.as_ref(), " · running: #1 bash");
    }

    #[test]
    fn batch_progress_spans_show_multiple_running_subcalls() {
        let mut spans = Vec::new();

        append_batch_progress_spans(
            &mut spans,
            rgb(120, 130, 140),
            Some(crate::bus::BatchProgress {
                session_id: "s".to_string(),
                tool_call_id: "tc".to_string(),
                total: 3,
                completed: 0,
                last_completed: None,
                running: vec![
                    crate::message::ToolCall {
                        id: "batch-2-grep".to_string(),
                        name: "grep".to_string(),
                        input: serde_json::json!({"pattern": "foo", "path": "src"}),
                        intent: None,
                        thought_signature: None,
                    },
                    crate::message::ToolCall {
                        id: "batch-1-bash".to_string(),
                        name: "bash".to_string(),
                        input: serde_json::json!({"command": "cargo build --release --workspace"}),
                        intent: None,
                        thought_signature: None,
                    },
                    crate::message::ToolCall {
                        id: "batch-3-read".to_string(),
                        name: "read".to_string(),
                        input: serde_json::json!({"file_path": "README.md"}),
                        intent: None,
                        thought_signature: None,
                    },
                ],
                subcalls: Vec::new(),
            }),
            Some(3),
        );

        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].content.as_ref(), " · 0/3 done");
        assert_eq!(spans[1].content.as_ref(), " · running: #1 bash +2");
    }

    #[test]
    fn connection_phase_waiting_label_is_generic_response_wait() {
        assert_eq!(
            connection_phase_label(&ConnectionPhase::WaitingForResponse),
            "waiting for response"
        );
    }

    #[test]
    fn streaming_liveness_label_shows_quiet_stream_warning_before_message_end() {
        assert_eq!(
            streaming_liveness_label("4.2s".to_string(), Some(3.4), false),
            "(no tokens 3s) · 4.2s"
        );
        assert_eq!(
            streaming_liveness_label("12.0s".to_string(), Some(12.1), false),
            "(stalled 12s) · 12.0s"
        );
    }

    #[test]
    fn streaming_liveness_label_suppresses_quiet_stream_warning_after_message_end() {
        assert_eq!(
            streaming_liveness_label("4.2s".to_string(), Some(3.4), true),
            "4.2s"
        );
        assert_eq!(
            streaming_liveness_label("12.0s".to_string(), Some(12.1), true),
            "12.0s"
        );
    }

    #[test]
    fn streaming_status_spans_keep_spinner_while_finalizing() {
        let spans = streaming_status_spans("⠋", "4.2s".to_string(), false, false, " · +1 queued");

        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].content.as_ref(), "⠋");
        assert_eq!(spans[1].content.as_ref(), " [streaming] 4.2s");
        assert_eq!(spans[2].content.as_ref(), " · +1 queued");
    }

    #[test]
    fn streaming_status_spans_keep_spinner_after_message_end_while_finalizing() {
        let spans = streaming_status_spans("⠋", "finalizing".to_string(), true, false, "");

        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].content.as_ref(), "⠋");
        assert_eq!(spans[1].content.as_ref(), " [streaming] finalizing");
    }

    #[test]
    fn push_queued_suffix_appends_only_when_present() {
        let mut spans: Vec<Span<'static>> = Vec::new();
        push_queued_suffix(&mut spans, "");
        assert!(spans.is_empty(), "empty suffix should add no span");

        push_queued_suffix(&mut spans, " · +2 queued");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].content.as_ref(), " · +2 queued");
        assert_eq!(spans[0].style.fg, Some(queued_color()));
    }

    #[test]
    fn display_connection_type_uses_reader_friendly_labels() {
        assert_eq!(display_connection_type("https/sse"), "https");
        assert_eq!(
            display_connection_type("websocket/persistent-fresh"),
            "websocket"
        );
        assert_eq!(
            display_connection_type("websocket/persistent-reuse"),
            "existing websocket"
        );
    }

    #[test]
    fn normalize_status_detail_uses_reader_friendly_labels() {
        assert_eq!(
            normalize_status_detail("fresh websocket").as_deref(),
            Some("opening websocket")
        );
        assert_eq!(
            normalize_status_detail("reusing websocket").as_deref(),
            Some("using existing websocket")
        );
        assert_eq!(
            normalize_status_detail("websocket healthcheck").as_deref(),
            Some("verifying websocket")
        );
        assert_eq!(
            normalize_status_detail("https fallback").as_deref(),
            Some("using https fallback")
        );
    }

    #[test]
    fn collect_transport_context_labels_dedupes_overlapping_transport_text() {
        assert_eq!(
            collect_transport_context_labels(
                normalize_status_detail("reusing websocket"),
                Some(display_connection_type("websocket/persistent-reuse")),
                Some("OpenRouter".to_string())
            ),
            vec![
                "using existing websocket".to_string(),
                "via OpenRouter".to_string()
            ]
        );

        assert_eq!(
            collect_transport_context_labels(
                normalize_status_detail("https fallback"),
                Some(display_connection_type("https/sse")),
                None,
            ),
            vec!["using https fallback".to_string()]
        );
    }

    #[test]
    fn composer_mode_detects_shell_input_before_commands() {
        assert_eq!(
            composer_mode(" ! cargo test ", false),
            ComposerMode::ShellLocal
        );
        assert_eq!(
            composer_mode("! cargo test", true),
            ComposerMode::ShellRemote
        );
        assert_eq!(composer_mode(" /help", false), ComposerMode::SlashCommand);
        assert_eq!(composer_mode("hello", false), ComposerMode::Chat);
    }

    #[test]
    fn shell_mode_hint_reflects_execution_target() {
        assert_eq!(
            shell_mode_hint(ComposerMode::ShellLocal),
            Some("  shell mode · Enter runs locally")
        );
        assert_eq!(
            shell_mode_hint(ComposerMode::ShellRemote),
            Some("  shell mode · Enter runs on server")
        );
        assert_eq!(shell_mode_hint(ComposerMode::Chat), None);
    }

    #[test]
    fn shell_mode_color_is_distinct() {
        assert_eq!(shell_mode_color(), rgb(110, 214, 151));
    }

    #[test]
    fn normalize_repaint_sensitive_notice_text_drops_warning_variation_selector() {
        assert_eq!(
            normalize_repaint_sensitive_notice_text("⚠️ File activity: read lines 1-9"),
            "⚠ File activity: read lines 1-9"
        );
        assert_eq!(
            normalize_repaint_sensitive_notice_text("all clear"),
            "all clear"
        );
||||||| 752df77d3

    #[test]
    fn visual_line_move_follows_soft_wrapped_rows() {
        // 20 chars, width 10 => two visual rows, no newline in the input.
        let input = "abcdefghijklmnopqrst";
        // Cursor at col 3 of row 1 (char 13) moving up lands on col 3 of row 0.
        assert_eq!(visual_line_move(input, 13, 10, -1), Some(3));
        // And back down again.
        assert_eq!(visual_line_move(input, 3, 10, 1), Some(13));
        // Already on the first/last row => None so history recall can take over.
        assert_eq!(visual_line_move(input, 3, 10, -1), None);
        assert_eq!(visual_line_move(input, 13, 10, 1), None);
    }

    #[test]
    fn visual_line_move_clamps_to_shorter_target_row() {
        let input = "abcdefghij\nxy";
        // Cursor at end of the short second row, up goes to col 2 of row 0.
        assert_eq!(visual_line_move(input, input.len(), 10, -1), Some(2));
        // From far along row 0, down clamps to the end of the short row.
        assert_eq!(visual_line_move(input, 8, 10, 1), Some(input.len()));
    }

    #[test]
    fn right_fact_stack_shifts_up_as_a_unit_when_bottom_row_is_occupied() {
        let area = Rect::new(0, 0, 40, 5);
        let mut buffer = ratatui::buffer::Buffer::empty(area);
        for x in 12..40 {
            buffer[(x, 4)].set_symbol("x");
        }
        let lines = ["oauth", "model", "dir", "context"]
            .into_iter()
            .map(|text| RightFactLine::new(vec![Span::raw(text)]).expect("fact line"))
            .collect();

        let placements = right_fact_placements(
            &buffer,
            lines,
            0,
            5,
            0,
            40,
            Rect::new(0, 0, 40, 3),
            false,
            None,
        );
        let rows = placements
            .iter()
            .map(|placement| placement.area.y)
            .collect::<Vec<_>>();
        assert_eq!(rows, vec![0, 1, 2, 3]);
        assert!(placements.iter().all(|placement| placement.area.y != 4));
    }

    #[test]
    fn right_fact_stack_never_leaves_an_occupied_row_between_facts() {
        let area = Rect::new(0, 0, 40, 7);
        let mut buffer = ratatui::buffer::Buffer::empty(area);
        buffer[(39, 4)].set_symbol("x");
        let lines = ["oauth", "model", "dir", "context"]
            .into_iter()
            .map(|text| RightFactLine::new(vec![Span::raw(text)]).expect("fact line"))
            .collect();

        let placements = right_fact_placements(
            &buffer,
            lines,
            0,
            7,
            0,
            40,
            Rect::new(0, 0, 40, 5),
            false,
            None,
        );
        let rows = placements
            .iter()
            .map(|placement| placement.area.y)
            .collect::<Vec<_>>();
        assert_eq!(rows, vec![0, 1, 2, 3]);
        assert_eq!(
            placements
                .iter()
                .map(|placement| placement.line.spans[0].content.as_ref())
                .collect::<Vec<_>>(),
            vec!["oauth", "model", "dir", "context"]
        );
    }

    #[test]
    fn right_fact_stack_collision_state_space_is_contiguous_or_hidden() {
        const HEIGHT: u16 = 8;
        const STACK_HEIGHT: u16 = 4;

        for occupied_mask in 0_u16..(1 << HEIGHT) {
            let area = Rect::new(0, 0, 40, HEIGHT);
            let mut buffer = ratatui::buffer::Buffer::empty(area);
            for row in 0..HEIGHT {
                if occupied_mask & (1 << row) != 0 {
                    buffer[(39, row)].set_symbol("x");
                }
            }
            let lines = ["oauth", "model", "dir", "context"]
                .into_iter()
                .map(|text| RightFactLine::new(vec![Span::raw(text)]).expect("fact line"))
                .collect();

            let placements = right_fact_placements(
                &buffer,
                lines,
                0,
                HEIGHT,
                0,
                40,
                Rect::new(0, 0, 40, HEIGHT),
                false,
                None,
            );
            let expected_top = (0..=HEIGHT - STACK_HEIGHT).rev().find(|&start| {
                (start..start + STACK_HEIGHT).all(|row| occupied_mask & (1 << row) == 0)
            });

            match expected_top {
                Some(start) => {
                    assert_eq!(
                        placements.len(),
                        STACK_HEIGHT as usize,
                        "mask {occupied_mask:08b}"
                    );
                    assert_eq!(
                        placements
                            .iter()
                            .map(|placement| placement.area.y)
                            .collect::<Vec<_>>(),
                        (start..start + STACK_HEIGHT).collect::<Vec<_>>(),
                        "mask {occupied_mask:08b}"
                    );
                    assert_eq!(
                        placements
                            .iter()
                            .map(|placement| placement.line.spans[0].content.as_ref())
                            .collect::<Vec<_>>(),
                        vec!["oauth", "model", "dir", "context"],
                        "mask {occupied_mask:08b}"
                    );
                }
                None => assert!(placements.is_empty(), "mask {occupied_mask:08b}"),
            }
        }
    }

    #[test]
    fn right_fact_stack_treats_styled_blank_cells_as_occupied() {
        let area = Rect::new(0, 0, 32, 2);
        let mut buffer = ratatui::buffer::Buffer::empty(area);
        for x in 12..32 {
            buffer[(x, 1)].set_bg(Color::Blue);
        }
        let line = RightFactLine::new(vec![Span::raw("context")]).expect("fact line");
        let placements = right_fact_placements(
            &buffer,
            vec![line],
            0,
            2,
            0,
            32,
            Rect::new(0, 0, 32, 1),
            false,
            None,
        );
        assert_eq!(placements.len(), 1);
        assert_eq!(placements[0].area.y, 0);
    }

    #[test]
    fn right_fact_stack_never_draws_over_the_input_cursor() {
        let area = Rect::new(0, 0, 32, 2);
        let buffer = ratatui::buffer::Buffer::empty(area);
        let line = RightFactLine::new(vec![Span::raw("context")]).expect("fact line");
        let placements = right_fact_placements(
            &buffer,
            vec![line],
            0,
            2,
            0,
            32,
            Rect::new(0, 0, 32, 1),
            false,
            Some(Position::new(28, 1)),
        );
        assert_eq!(placements.len(), 1);
        assert_eq!(placements[0].area.y, 0);
    }

    #[test]
    fn overscroll_provider_display_is_credential_neutral() {
        // The credential (OAuth vs API key) is reported by the adjacent auth
        // chip from canonical resolution; the provider name must not bake in a
        // credential or the two can contradict (e.g. "Claude OAuth · API key").
        assert_eq!(overscroll_provider_display("claude"), "Claude");
        assert_eq!(overscroll_provider_display("anthropic"), "Anthropic");
        assert!(!overscroll_provider_display("claude").contains("OAuth"));
        assert!(!overscroll_provider_display("anthropic").contains("API"));
    }

    #[test]
    fn session_history_warning_is_clear_and_occasional() {
        assert!(occasional_session_history_warning(249_999, 0, None, 100, 0).is_none());
        assert!(occasional_session_history_warning(300_000, 0, None, 63, 0).is_none());
        assert!(occasional_session_history_warning(300_000, 0, None, 100, 10).is_none());
        assert!(occasional_session_history_warning(199_999, 0, Some(200_000), 100, 0).is_none());
        assert!(occasional_session_history_warning(300_000, 0, Some(400_000), 100, 0).is_none());
        assert!(occasional_session_history_warning(450_000, 0, Some(400_000), 100, 0).is_none());

        let warning = occasional_session_history_warning(2_500_000, 4, Some(500_000), 100, 0)
            .expect("large sessions should get a brief reminder");
        assert!(warning.contains("Session history: 2.5M tokens processed and 4 compacts"));
        assert!(warning.contains("/clear starts fresh context"));
        assert!(!warning.contains("Context usage"));
    }

    #[test]
    fn command_suggestion_window_start_scrolls_after_visible_limit() {
        let limit = app::COMMAND_SUGGESTION_VISIBLE_LIMIT;
        assert_eq!(command_suggestion_window_start(0, limit + 3), 0);
        assert_eq!(command_suggestion_window_start(limit - 1, limit + 3), 0);
        assert_eq!(command_suggestion_window_start(limit, limit + 3), 1);
        assert_eq!(command_suggestion_window_start(limit + 2, limit + 3), 3);
    }

    #[test]
    fn command_suggestions_overlay_prefers_space_below_input() {
        let frame = Rect::new(0, 0, 80, 20);
        let input_area = Rect::new(0, 10, 80, 1);

        assert_eq!(
            command_suggestions_overlay_rect(input_area, 3, frame),
            Some(Rect::new(0, 11, 80, 3))
        );
    }

    #[test]
    fn command_suggestions_overlay_flips_above_at_terminal_bottom() {
        let frame = Rect::new(0, 0, 80, 20);
        let input_area = Rect::new(0, 19, 80, 1);

        assert_eq!(
            command_suggestions_overlay_rect(input_area, 3, frame),
            Some(Rect::new(0, 16, 80, 3))
        );
    }

    #[test]
    fn command_suggestions_overlay_handles_zero_lines_and_no_space() {
        let frame = Rect::new(0, 0, 80, 20);
        let input_area = Rect::new(0, 10, 80, 1);
        assert_eq!(command_suggestions_overlay_rect(input_area, 0, frame), None);

        // Input fills the whole frame: nowhere to float, so no popover.
        let full = Rect::new(0, 0, 80, 20);
        assert_eq!(command_suggestions_overlay_rect(full, 3, frame), None);
    }

    #[test]
    fn batch_progress_spans_use_batch_chroma_for_initial_count() {
        let mut spans = Vec::new();
        let anim_color = rgb(12, 34, 56);

        append_batch_progress_spans(&mut spans, anim_color, None, Some(3));

        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].content.as_ref(), " · 0/3 done");
        assert_eq!(spans[0].style.fg, Some(anim_color));
        assert!(spans[0].style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn batch_progress_spans_make_last_completed_explicit() {
        let mut spans = Vec::new();

        append_batch_progress_spans(
            &mut spans,
            rgb(120, 130, 140),
            Some(crate::bus::BatchProgress {
                session_id: "s".to_string(),
                tool_call_id: "tc".to_string(),
                total: 3,
                completed: 1,
                last_completed: Some("read".to_string()),
                running: Vec::new(),
                subcalls: Vec::new(),
            }),
            Some(3),
        );

        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].content.as_ref(), " · 1/3 done");
        assert_eq!(spans[1].content.as_ref(), " · last done: read");
    }

    #[test]
    fn batch_progress_spans_hide_last_completed_when_batch_finished() {
        let mut spans = Vec::new();

        append_batch_progress_spans(
            &mut spans,
            rgb(120, 130, 140),
            Some(crate::bus::BatchProgress {
                session_id: "s".to_string(),
                tool_call_id: "tc".to_string(),
                total: 3,
                completed: 3,
                last_completed: Some("read".to_string()),
                running: Vec::new(),
                subcalls: Vec::new(),
            }),
            Some(3),
        );

        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].content.as_ref(), " · 3/3 done");
    }

    #[test]
    fn batch_progress_spans_show_running_subcall_detail() {
        let mut spans = Vec::new();

        append_batch_progress_spans(
            &mut spans,
            rgb(120, 130, 140),
            Some(crate::bus::BatchProgress {
                session_id: "s".to_string(),
                tool_call_id: "tc".to_string(),
                total: 2,
                completed: 0,
                last_completed: None,
                running: vec![crate::message::ToolCall {
                    id: "batch-1-bash".to_string(),
                    name: "bash".to_string(),
                    input: serde_json::json!({"command": "cargo test -p jcode"}),
                    intent: None,
                    thought_signature: None,
                }],
                subcalls: Vec::new(),
            }),
            Some(2),
        );

        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].content.as_ref(), " · 0/2 done");
        assert_eq!(spans[1].content.as_ref(), " · running: #1 bash");
    }

    #[test]
    fn batch_progress_spans_show_multiple_running_subcalls() {
        let mut spans = Vec::new();

        append_batch_progress_spans(
            &mut spans,
            rgb(120, 130, 140),
            Some(crate::bus::BatchProgress {
                session_id: "s".to_string(),
                tool_call_id: "tc".to_string(),
                total: 3,
                completed: 0,
                last_completed: None,
                running: vec![
                    crate::message::ToolCall {
                        id: "batch-2-grep".to_string(),
                        name: "grep".to_string(),
                        input: serde_json::json!({"pattern": "foo", "path": "src"}),
                        intent: None,
                        thought_signature: None,
                    },
                    crate::message::ToolCall {
                        id: "batch-1-bash".to_string(),
                        name: "bash".to_string(),
                        input: serde_json::json!({"command": "cargo build --release --workspace"}),
                        intent: None,
                        thought_signature: None,
                    },
                    crate::message::ToolCall {
                        id: "batch-3-read".to_string(),
                        name: "read".to_string(),
                        input: serde_json::json!({"file_path": "README.md"}),
                        intent: None,
                        thought_signature: None,
                    },
                ],
                subcalls: Vec::new(),
            }),
            Some(3),
        );

        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].content.as_ref(), " · 0/3 done");
        assert_eq!(spans[1].content.as_ref(), " · running: #1 bash +2");
    }

    #[test]
    fn connection_phase_waiting_label_is_generic_response_wait() {
        assert_eq!(
            connection_phase_label(&ConnectionPhase::WaitingForResponse),
            "waiting for response"
        );
    }

    #[test]
    fn streaming_liveness_label_shows_quiet_stream_warning_before_message_end() {
        assert_eq!(
            streaming_liveness_label("4.2s".to_string(), Some(3.4), false),
            "(no tokens 3s) · 4.2s"
        );
        assert_eq!(
            streaming_liveness_label("12.0s".to_string(), Some(12.1), false),
            "(stalled 12s) · 12.0s"
        );
    }

    #[test]
    fn streaming_liveness_label_suppresses_quiet_stream_warning_after_message_end() {
        assert_eq!(
            streaming_liveness_label("4.2s".to_string(), Some(3.4), true),
            "4.2s"
        );
        assert_eq!(
            streaming_liveness_label("12.0s".to_string(), Some(12.1), true),
            "12.0s"
        );
    }

    #[test]
    fn streaming_status_spans_keep_spinner_while_finalizing() {
        let spans = streaming_status_spans("⠋", "4.2s".to_string(), false, false, " · +1 queued");

        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].content.as_ref(), "⠋");
        assert_eq!(spans[1].content.as_ref(), " 4.2s");
        assert_eq!(spans[2].content.as_ref(), " · +1 queued");
    }

    #[test]
    fn streaming_status_spans_keep_spinner_after_message_end_while_finalizing() {
        let spans = streaming_status_spans("⠋", "finalizing".to_string(), true, false, "");

        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].content.as_ref(), "⠋");
        assert_eq!(spans[1].content.as_ref(), " finalizing");
    }

    #[test]
    fn push_queued_suffix_appends_only_when_present() {
        let mut spans: Vec<Span<'static>> = Vec::new();
        push_queued_suffix(&mut spans, "");
        assert!(spans.is_empty(), "empty suffix should add no span");

        push_queued_suffix(&mut spans, " · +2 queued");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].content.as_ref(), " · +2 queued");
        assert_eq!(spans[0].style.fg, Some(queued_color()));
    }

    #[test]
    fn display_connection_type_uses_reader_friendly_labels() {
        assert_eq!(display_connection_type("https/sse"), "https");
        assert_eq!(
            display_connection_type("websocket/persistent-fresh"),
            "websocket"
        );
        assert_eq!(
            display_connection_type("websocket/persistent-reuse"),
            "existing websocket"
        );
    }

    #[test]
    fn normalize_status_detail_uses_reader_friendly_labels() {
        assert_eq!(
            normalize_status_detail("fresh websocket").as_deref(),
            Some("opening websocket")
        );
        assert_eq!(
            normalize_status_detail("reusing websocket").as_deref(),
            Some("using existing websocket")
        );
        assert_eq!(
            normalize_status_detail("websocket healthcheck").as_deref(),
            Some("verifying websocket")
        );
        assert_eq!(
            normalize_status_detail("https fallback").as_deref(),
            Some("using https fallback")
        );
    }

    #[test]
    fn collect_transport_context_labels_dedupes_overlapping_transport_text() {
        assert_eq!(
            collect_transport_context_labels(
                normalize_status_detail("reusing websocket"),
                Some(display_connection_type("websocket/persistent-reuse")),
                Some("OpenRouter".to_string())
            ),
            vec![
                "using existing websocket".to_string(),
                "via OpenRouter".to_string()
            ]
        );

        assert_eq!(
            collect_transport_context_labels(
                normalize_status_detail("https fallback"),
                Some(display_connection_type("https/sse")),
                None,
            ),
            vec!["using https fallback".to_string()]
        );
    }

    #[test]
    fn composer_mode_detects_shell_input_before_commands() {
        assert_eq!(
            composer_mode(" ! cargo test ", false),
            ComposerMode::ShellLocal
        );
        assert_eq!(
            composer_mode("! cargo test", true),
            ComposerMode::ShellRemote
        );
        assert_eq!(composer_mode(" /help", false), ComposerMode::SlashCommand);
        assert_eq!(composer_mode("hello", false), ComposerMode::Chat);
    }

    #[test]
    fn shell_mode_hint_reflects_execution_target() {
        assert_eq!(
            shell_mode_hint(ComposerMode::ShellLocal),
            Some("  shell mode · Enter runs locally")
        );
        assert_eq!(
            shell_mode_hint(ComposerMode::ShellRemote),
            Some("  shell mode · Enter runs on server")
        );
        assert_eq!(shell_mode_hint(ComposerMode::Chat), None);
    }

    #[test]
    fn shell_mode_color_is_distinct() {
        assert_eq!(shell_mode_color(), rgb(110, 214, 151));
    }

    #[test]
    fn normalize_repaint_sensitive_notice_text_drops_warning_variation_selector() {
        assert_eq!(
            normalize_repaint_sensitive_notice_text("⚠️ File activity: read lines 1-9"),
            "⚠ File activity: read lines 1-9"
        );
        assert_eq!(
            normalize_repaint_sensitive_notice_text("all clear"),
            "all clear"
        );
=======
    let credits = usage.openai_reset_credits.as_ref()?;
    let count = credits.available_count;
    let noun = if count == 1 { "reset" } else { "resets" };
    let mut expiries = Vec::new();
    for expiry in credits
        .available_expirations
        .iter()
        .take(count.try_into().unwrap_or(usize::MAX))
    {
        if let Some(expiry) = expiry
            .as_deref()
            .and_then(|expiry| chrono::DateTime::parse_from_rfc3339(expiry).ok())
        {
            expiries.push(expiry);
        }
    }
    let detail = expiries.into_iter().min().map_or_else(
        || "expiry unknown".to_string(),
        |expiry| {
            format!(
                "expires in {}",
                crate::usage::format_reset_time(&expiry.to_rfc3339())
            )
        },
    );
    Some(format!("{count} {noun} available · {detail} · /reset"))
}

fn caption_line(row: &crate::tui::JarvisCaption, width: u16) -> Line<'static> {
    let (prefix, color) = match row.score {
        None => ("Heard: ".to_owned(), Color::DarkGray),
        Some((p, accepted)) => {
            let label = if accepted { "Trigger" } else { "Heard" };
            let color = if accepted {
                Color::Green
            } else if p >= 0.5 {
                Color::Yellow
            } else {
                Color::DarkGray
            };
            (format!("{:.0}% {label}: ", p * 100.0), color)
        }
    };
    Line::styled(
        truncate_cells(&format!("{prefix}{}", row.text), width as usize),
        Style::default().fg(color),
    )
}

#[cfg(test)]
#[test]
fn caption_cells_show_score_and_do_not_wrap() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut terminal = Terminal::new(TestBackend::new(18, 2)).unwrap();
    for (score, expected, prefix) in [
        (None, Color::DarkGray, "Heard:"),
        (Some((0.12, false)), Color::DarkGray, "12% Heard:"),
        (Some((0.55, false)), Color::Yellow, "55% Heard:"),
        (Some((0.94, false)), Color::Yellow, "94% Heard:"),
        (Some((0.95, true)), Color::Green, "95% Trigger:"),
    ] {
        let row = crate::tui::JarvisCaption {
            id: 1,
            text: "界".repeat(40),
            score,
        };
        terminal
            .draw(|f| f.render_widget(Paragraph::new(caption_line(&row, 18)), f.area()))
            .unwrap();
        let buffer = terminal.backend().buffer();
        for (x, c) in prefix.chars().enumerate() {
            assert_eq!(buffer[(x as u16, 0)].symbol(), c.to_string());
            assert_eq!(buffer[(x as u16, 0)].fg, expected);
        }
        assert!((0..18).all(|x| buffer[(x, 1)].symbol() == " "));
>>>>>>> origin/feat/desktop-canvas-journal
    }
}

<<<<<<< HEAD
/// Build the spans for the notification line. Returns empty vec when there is nothing to show.
/// This is the single source of truth for notification content - both the layout height
/// calculation (via `has_notification`) and the renderer call this.
pub(super) fn build_notification_spans(app: &dyn TuiState) -> Vec<Span<'static>> {
    let mut spans: Vec<Span<'static>> = Vec::new();

    let push_sep = |spans: &mut Vec<Span<'static>>| {
        if !spans.is_empty() {
            spans.push(Span::styled(" · ", Style::default().fg(dim_color())));
        }
    };

    if let Some((recording, text)) = app.voice_input_status() {
        let color = if recording {
            rgb(255, 110, 110)
        } else {
            rgb(140, 200, 255)
        };
        spans.push(Span::styled(text, Style::default().fg(color).bold()));
    }

    if let Some(selection) = app.copy_selection_status() {
        let pane_label = selection.pane.label();
        let label = if selection.has_action {
            if selection.selected_lines > 1 {
                format!(
                    "{} selection · {} chars · {} lines · Enter/Y copy · Esc exit",
                    pane_label, selection.selected_chars, selection.selected_lines
                )
||||||| 752df77d3
/// Build the spans for the notification line. Returns empty vec when there is nothing to show.
/// This is the single source of truth for notification content - both the layout height
/// calculation (via `has_notification`) and the renderer call this.
pub(super) fn build_notification_spans(app: &dyn TuiState) -> Vec<Span<'static>> {
    let mut spans: Vec<Span<'static>> = Vec::new();

    let push_sep = |spans: &mut Vec<Span<'static>>| {
        if !spans.is_empty() {
            spans.push(Span::styled(" · ", Style::default().fg(dim_color())));
        }
    };

    if let Some(selection) = app.copy_selection_status() {
        let pane_label = selection.pane.label();
        let label = if selection.has_action {
            if selection.selected_lines > 1 {
                format!(
                    "{} selection · {} chars · {} lines · Enter/Y copy · Esc exit",
                    pane_label, selection.selected_chars, selection.selected_lines
                )
=======
fn notification_lines(app: &dyn TuiState, width: u16) -> Vec<Line<'static>> {
    let spans = build_notification_spans(app);
    if width == 0 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for row in app.jarvis_transcript().into_iter().flatten() {
        lines.push(caption_line(row, width));
    }
    if !spans.is_empty() {
        lines.push(Line::from(spans));
    }
    lines
        .into_iter()
        .map(|line| {
            if app.centered_mode() {
                line.alignment(Alignment::Center)
>>>>>>> origin/feat/desktop-canvas-journal
            } else {
                line
            }
        })
        .collect()
}

pub(super) fn notification_height(app: &dyn TuiState, width: u16) -> u16 {
    if app.openai_reset_hint().is_some() {
        notification_lines(app, width)
            .len()
            .try_into()
            .unwrap_or(u16::MAX)
    } else {
        u16::from(app.has_notification())
            + app.jarvis_transcript().map_or(0, |rows| rows.len() as u16)
    }
<<<<<<< HEAD

    if let Some(flicker_notice) = super::recent_flicker_ui_notice() {
        let copy_badge_ui = app.copy_badge_ui();
        let copy_badge_now = std::time::Instant::now();
        let key = super::FLICKER_NOTICE_COPY_KEY;
        let alt_style = if copy_badge_ui.alt_active {
            Style::default().fg(accent_color()).bold()
        } else {
            Style::default().fg(dim_color())
        };
        let shift_style = if copy_badge_ui.shift_active {
            Style::default().fg(accent_color()).bold()
        } else {
            Style::default().fg(dim_color())
        };
        let key_style = if copy_badge_ui.key_is_active(key, copy_badge_now) {
            Style::default().fg(accent_color()).bold()
        } else {
            Style::default().fg(dim_color())
        };

        push_sep(&mut spans);
        spans.push(Span::styled(
            flicker_notice.summary,
            Style::default().fg(rgb(255, 193, 7)),
        ));
        push_sep(&mut spans);
        spans.push(Span::styled(
            flicker_notice.hint,
            Style::default().fg(rgb(140, 180, 255)),
        ));
        spans.push(Span::raw(" "));
        if let Some(success) = copy_badge_ui.feedback_for_key(key, copy_badge_now) {
            let feedback_style = if success {
                Style::default().fg(ai_color()).bold()
            } else {
                Style::default().fg(Color::Red).bold()
            };
            let feedback_text = if success {
                "✓ Copied! "
            } else {
                "✗ Copy failed "
            };
            spans.push(Span::styled(feedback_text, feedback_style));
        }
        spans.push(Span::styled(
            super::viewport::copy_badge_alt_badge(),
            alt_style,
        ));
        spans.push(Span::raw(" "));
        spans.push(Span::styled("[⇧]", shift_style));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(
            format!("[{}]", key.to_ascii_uppercase()),
            key_style,
        ));
    }

    if let Some(notice) = app.status_notice() {
        push_sep(&mut spans);
        spans.push(Span::styled(
            normalize_repaint_sensitive_notice_text(&notice),
            Style::default().fg(accent_color()),
        ));
    }

    // Learned-keybinding nudge: distinct bright color + bold so the user reads
    // it as "the system noticed I'm not using a shortcut", not a normal status.
    if let Some(hint) = app.learn_hint() {
        push_sep(&mut spans);
        spans.push(Span::styled(
            normalize_repaint_sensitive_notice_text(&hint),
            Style::default().fg(rgb(214, 122, 255)).bold(),
        ));
    }

    // Inline hotkey feedback: what a rarely-used chord just did, or the nearest
    // binding for an unbound chord. Cool cyan so it reads as informational.
    if let Some(feedback) = app.hotkey_feedback() {
        push_sep(&mut spans);
        spans.push(Span::styled(
            normalize_repaint_sensitive_notice_text(&feedback),
            Style::default().fg(rgb(102, 204, 221)),
        ));
    }

    if !app.is_processing() {
        let info = app.info_widget_data();
        if let Some(hint) = app.openai_reset_hint() {
            push_sep(&mut spans);
            spans.push(Span::styled(hint, Style::default().fg(rgb(255, 193, 7))));
        }
        if let Some(schedule_notice) =
            crate::tui::scheduled_notification_text(info.ambient_info.as_ref())
        {
            push_sep(&mut spans);
            spans.push(Span::styled(
                schedule_notice,
                Style::default().fg(rgb(140, 180, 255)),
            ));
        }

        if let Some(cache_info) = app.cache_ttl_status()
            && cache_info.expiry_notification_active()
        {
            if cache_info.is_cold {
                let tokens_str = cache_info
                    .cached_tokens
                    .map(|t| {
                        if t >= 1_000_000 {
                            format!(" ({:.1}M tok)", t as f64 / 1_000_000.0)
                        } else if t >= 1_000 {
                            format!(" ({}K tok)", t / 1000)
                        } else {
                            format!(" ({} tok)", t)
                        }
                    })
                    .unwrap_or_default();
                push_sep(&mut spans);
                spans.push(Span::styled(
                    format!("🧊 cache cold{}", tokens_str),
                    Style::default().fg(rgb(140, 180, 255)),
                ));
                // Small gray age since the retention window elapsed, e.g. `1h 1m`.
                spans.push(Span::styled(
                    format!(
                        " {}",
                        crate::tui::format_compact_age(cache_info.cold_for_secs)
                    ),
                    Style::default().fg(dim_color()),
                ));
            } else if cache_info.expiring_soon() {
                let tokens_str = cache_info
                    .cached_tokens
                    .map(|t| {
                        if t >= 1_000 {
                            format!(" {}K", t / 1000)
                        } else {
                            format!(" {}", t)
                        }
                    })
                    .unwrap_or_default();
                // Above a minute, a raw seconds count is hard to read at a
                // glance; show minutes granularity instead.
                let remaining = cache_info.remaining_secs;
                let time_str = if remaining > 60 {
                    format!("{}m", remaining.div_ceil(60))
                } else {
                    format!("{}s", remaining)
                };
                push_sep(&mut spans);
                spans.push(Span::styled(
                    format!("⏳ cache {}{}", time_str, tokens_str),
                    Style::default().fg(rgb(255, 193, 7)),
                ));
            }
        }
    }

    if app.has_stashed_input() {
        push_sep(&mut spans);
        spans.push(Span::styled(
            "📋 stash",
            Style::default().fg(rgb(255, 193, 7)),
        ));
    }

    spans
||||||| 752df77d3

    if let Some(flicker_notice) = super::recent_flicker_ui_notice() {
        let copy_badge_ui = app.copy_badge_ui();
        let copy_badge_now = std::time::Instant::now();
        let key = super::FLICKER_NOTICE_COPY_KEY;
        let alt_style = if copy_badge_ui.alt_active {
            Style::default().fg(accent_color()).bold()
        } else {
            Style::default().fg(dim_color())
        };
        let shift_style = if copy_badge_ui.shift_active {
            Style::default().fg(accent_color()).bold()
        } else {
            Style::default().fg(dim_color())
        };
        let key_style = if copy_badge_ui.key_is_active(key, copy_badge_now) {
            Style::default().fg(accent_color()).bold()
        } else {
            Style::default().fg(dim_color())
        };

        push_sep(&mut spans);
        spans.push(Span::styled(
            flicker_notice.summary,
            Style::default().fg(rgb(255, 193, 7)),
        ));
        push_sep(&mut spans);
        spans.push(Span::styled(
            flicker_notice.hint,
            Style::default().fg(rgb(140, 180, 255)),
        ));
        spans.push(Span::raw(" "));
        if let Some(success) = copy_badge_ui.feedback_for_key(key, copy_badge_now) {
            let feedback_style = if success {
                Style::default().fg(ai_color()).bold()
            } else {
                Style::default().fg(Color::Red).bold()
            };
            let feedback_text = if success {
                "✓ Copied! "
            } else {
                "✗ Copy failed "
            };
            spans.push(Span::styled(feedback_text, feedback_style));
        }
        spans.push(Span::styled(
            super::viewport::copy_badge_alt_badge(),
            alt_style,
        ));
        spans.push(Span::raw(" "));
        spans.push(Span::styled("[⇧]", shift_style));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(
            format!("[{}]", key.to_ascii_uppercase()),
            key_style,
        ));
    }

    if let Some(notice) = app.status_notice() {
        push_sep(&mut spans);
        spans.push(Span::styled(
            normalize_repaint_sensitive_notice_text(&notice),
            Style::default().fg(accent_color()),
        ));
    }

    // Learned-keybinding nudge: distinct bright color + bold so the user reads
    // it as "the system noticed I'm not using a shortcut", not a normal status.
    if let Some(hint) = app.learn_hint() {
        push_sep(&mut spans);
        spans.push(Span::styled(
            normalize_repaint_sensitive_notice_text(&hint),
            Style::default().fg(rgb(214, 122, 255)).bold(),
        ));
    }

    // Inline hotkey feedback: what a rarely-used chord just did, or the nearest
    // binding for an unbound chord. Cool cyan so it reads as informational.
    if let Some(feedback) = app.hotkey_feedback() {
        push_sep(&mut spans);
        spans.push(Span::styled(
            normalize_repaint_sensitive_notice_text(&feedback),
            Style::default().fg(rgb(102, 204, 221)),
        ));
    }

    if !app.is_processing() {
        let info = app.info_widget_data();
        if let Some(schedule_notice) =
            crate::tui::scheduled_notification_text(info.ambient_info.as_ref())
        {
            push_sep(&mut spans);
            spans.push(Span::styled(
                schedule_notice,
                Style::default().fg(rgb(140, 180, 255)),
            ));
        }

        if let Some(cache_info) = app.cache_ttl_status() {
            if cache_info.is_cold {
                let tokens_str = cache_info
                    .cached_tokens
                    .map(|t| {
                        if t >= 1_000_000 {
                            format!(" ({:.1}M tok)", t as f64 / 1_000_000.0)
                        } else if t >= 1_000 {
                            format!(" ({}K tok)", t / 1000)
                        } else {
                            format!(" ({} tok)", t)
                        }
                    })
                    .unwrap_or_default();
                push_sep(&mut spans);
                spans.push(Span::styled(
                    format!("🧊 cache cold{}", tokens_str),
                    Style::default().fg(rgb(140, 180, 255)),
                ));
                // Small gray "how long ago it went cold" hint, e.g. `1h 1m`.
                spans.push(Span::styled(
                    format!(
                        " {}",
                        crate::tui::format_compact_age(cache_info.cold_for_secs)
                    ),
                    Style::default().fg(dim_color()),
                ));
            } else if cache_info.expiring_soon() {
                let tokens_str = cache_info
                    .cached_tokens
                    .map(|t| {
                        if t >= 1_000 {
                            format!(" {}K", t / 1000)
                        } else {
                            format!(" {}", t)
                        }
                    })
                    .unwrap_or_default();
                // Above a minute, a raw seconds count is hard to read at a
                // glance; show minutes granularity instead.
                let remaining = cache_info.remaining_secs;
                let time_str = if remaining > 60 {
                    format!("{}m", remaining.div_ceil(60))
                } else {
                    format!("{}s", remaining)
                };
                push_sep(&mut spans);
                spans.push(Span::styled(
                    format!("⏳ cache {}{}", time_str, tokens_str),
                    Style::default().fg(rgb(255, 193, 7)),
                ));
            }
        }
    }

    if app.has_stashed_input() {
        push_sep(&mut spans);
        spans.push(Span::styled(
            "📋 stash",
            Style::default().fg(rgb(255, 193, 7)),
        ));
    }

    spans
=======
>>>>>>> origin/feat/desktop-canvas-journal
}

<<<<<<< HEAD
pub(crate) fn openai_reset_status_hint(
    auth_method: super::info_widget::AuthMethod,
    usage: &crate::usage::OpenAIUsageData,
    account_label: Option<&str>,
) -> Option<String> {
    if auth_method != super::info_widget::AuthMethod::OpenAIOAuth
        || !usage.banked_reset_available_for_account(account_label)
    {
        return None;
    }
    let credits = usage.openai_reset_credits.as_ref()?;
    let count = credits.available_count;
    let noun = if count == 1 { "reset" } else { "resets" };
    let mut details = Vec::new();
    let mut unknown = count;
    for expiry in credits
        .available_expirations
        .iter()
        .take(count.try_into().unwrap_or(usize::MAX))
    {
        if let Some(expiry) = expiry
            .as_deref()
            .and_then(|expiry| chrono::DateTime::parse_from_rfc3339(expiry).ok())
        {
            details.push(format!(
                "expires {}",
                expiry
                    .with_timezone(&chrono::Utc)
                    .format("%Y-%m-%d %H:%M UTC")
            ));
            unknown -= 1;
        }
    }
    if unknown > 0 {
        details.push(format!(
            "expiry unknown ({unknown} {})",
            if unknown == 1 { "reset" } else { "resets" }
        ));
    }
    Some(format!(
        "{count} {noun} available · {} · /reset usage limits openai",
        details.join(", ")
    ))
||||||| 752df77d3
pub(super) fn draw_notification(frame: &mut Frame, app: &dyn TuiState, area: Rect) {
    let spans = build_notification_spans(app);
    if spans.is_empty() {
        return;
    }
    let line = Line::from(spans);
    let aligned_line = if app.centered_mode() {
        line.alignment(Alignment::Center)
    } else {
        line
    };
    frame.render_widget(Paragraph::new(aligned_line), area);
=======
pub(super) fn draw_notification(frame: &mut Frame, app: &dyn TuiState, area: Rect) {
    frame.render_widget(Paragraph::new(notification_lines(app, area.width)), area);
>>>>>>> origin/feat/desktop-canvas-journal
}

<<<<<<< HEAD
fn notification_lines(app: &dyn TuiState, width: u16) -> Vec<Line<'static>> {
    let spans = build_notification_spans(app);
    if spans.is_empty() || width == 0 {
        return Vec::new();
    }
    let line = Line::from(spans);
    // Keep existing one-line notices unchanged, but never clip reset expiries.
    let lines = if app.openai_reset_hint().is_some() {
        super::markdown::wrap_line(line, usize::from(width))
    } else {
        vec![line]
    };
    lines
        .into_iter()
        .map(|line| {
            if app.centered_mode() {
                line.alignment(Alignment::Center)
            } else {
                line
            }
        })
        .collect()
}

pub(super) fn notification_height(app: &dyn TuiState, width: u16) -> u16 {
    if app.openai_reset_hint().is_some() {
        notification_lines(app, width)
            .len()
            .try_into()
            .unwrap_or(u16::MAX)
    } else {
        u16::from(app.has_notification())
    }
}

pub(super) fn draw_notification(frame: &mut Frame, app: &dyn TuiState, area: Rect) {
    frame.render_widget(Paragraph::new(notification_lines(app, area.width)), area);
}

||||||| 752df77d3
/// Draw the elastic overscroll status line, revealed below the input when the
/// user scrolls past the bottom of the transcript. Shows model, provider,
/// access method, reasoning level, and context usage percentage, with a live
/// `(overscroll x.x)` countdown pinned to the right so users can see the line
/// is temporary and rebounds away on its own.
=======
>>>>>>> origin/feat/desktop-canvas-journal
/// Draw the session status line, pinned directly below the input. Shows the
/// directory, branch, git status, context usage, access method, provider, and
/// model, compacting facts step by step as the terminal narrows.
pub(super) fn draw_overscroll_status(frame: &mut Frame, app: &dyn TuiState, area: Rect) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let data = app.info_widget_data();

    let model = data
        .model
        .clone()
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| app.provider_model());
    let provider = data
        .provider_name
        .clone()
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| app.provider_name());
    let facts = OverscrollFacts {
<<<<<<< HEAD
        dir: app.working_dir().and_then(|d| overscroll_dir_label(&d)),
        branch: overscroll_git_branch(&data),
        git: data.git_info.clone(),
        context: overscroll_context_usage(&data),
        auth: overscroll_auth_label(data.auth_method),
        provider: (!provider.is_empty() && !overscroll_is_runtime_placeholder(&provider))
            .then(|| overscroll_provider_display(&provider)),
        model: (!model.is_empty() && !overscroll_is_placeholder(&model))
            .then(|| session_facts::pretty_model(&model)),
        effort: data
            .reasoning_effort
            .as_deref()
            .and_then(overscroll_short_reasoning)
            .map(str::to_string),
    };

    let alignment = if app.centered_mode() {
        Alignment::Center
    } else {
        Alignment::Right
    };
    let (spans, _) = overscroll_fit_facts(&facts, area.width as usize);
    if spans.is_empty() {
        return;
    }
    let line = Line::from(spans).alignment(alignment);
    frame.render_widget(Paragraph::new(line), area);
}

/// Model name color on the overscroll status line.
const OVERSCROLL_MODEL_PINK: Color = Color::Rgb(255, 135, 200);

/// Raw facts for the overscroll status line, before width fitting.
struct OverscrollFacts {
    dir: Option<String>,
    branch: Option<String>,
    git: Option<crate::tui::info_widget::GitInfo>,
    context: Option<(usize, usize)>,
    auth: Option<(&'static str, Color)>,
    provider: Option<String>,
    model: Option<String>,
    effort: Option<String>,
}

/// Per-fact detail level. 0 is the fullest form. Higher levels are more
/// compact, and the last level of each optional fact hides it.
#[derive(Clone, Copy, Default)]
struct OverscrollLevels {
    dir: u8,
    branch: u8,
    git: u8,
    context: u8,
    auth: u8,
    provider: u8,
    model: u8,
}

/// Compaction ladder, applied one step at a time until the line fits.
///
/// Priority (most to least important): directory, model, context usage,
/// git branch, git status, provider, auth. Low-value facts are shortened or
/// hidden first. The directory, model, and context usage are never hidden,
/// only shortened, so the line always answers "where am I, what am I running,
/// how full is the context".
const OVERSCROLL_LADDER: &[fn(&mut OverscrollLevels)] = &[
    |l| l.auth = 1,     // hide auth ("OAuth"/"API key")
    |l| l.git = 1,      // "~3 +1 ?2 ↑1" -> "±6 ↑1"
    |l| l.context = 1,  // "74k/256k ▰▰▰▱▱▱▱▱▱▱ 29%" -> "▰▱▱▱ 29%"
    |l| l.branch = 1,   // long branch -> 12 chars
    |l| l.provider = 1, // hide provider
    |l| l.context = 2,  // "▰▱▱▱ 29%" -> "29%"
    |l| l.git = 2,      // hide git status
    |l| l.branch = 2,   // hide branch
    |l| l.model = 1,    // drop reasoning effort
    |l| l.dir = 1,      // "~/…/jcode" -> "jcode"
];

fn overscroll_fact_spans(
    facts: &OverscrollFacts,
    levels: OverscrollLevels,
) -> Vec<Vec<Span<'static>>> {
    let muted = Style::default().fg(rgb(140, 140, 150));
    let mut out: Vec<Vec<Span<'static>>> = Vec::new();

    if let Some(dir) = &facts.dir {
        let label = if levels.dir == 0 {
            dir.clone()
        } else {
            dir.rsplit('/')
                .find(|seg| !seg.is_empty())
                .unwrap_or(dir)
                .to_string()
        };
        out.push(vec![
            Span::styled(" ", Style::default().fg(rgb(140, 180, 255))),
            Span::styled(label, muted),
        ]);
    }
||||||| 752df77d3
    if !provider.is_empty() && !overscroll_is_runtime_placeholder(&provider) {
        if !spans.is_empty() {
            spans.push(sep());
        }
        spans.push(Span::styled(
            overscroll_provider_display(&provider),
            Style::default().fg(rgb(140, 180, 255)),
        ));
    }
=======
        machine: app.remote_machine(),
        dir: overscroll_directory_transition(
            data.original_working_dir.as_deref(),
            app.working_dir().as_deref(),
        ),
        branch: overscroll_git_branch(&data),
        git: overscroll_git_info(&data).cloned(),
        context: overscroll_context_usage(&data),
        account_remaining: overscroll_account_remaining(&data),
        auth: overscroll_auth_label(data.auth_method),
        provider: (!provider.is_empty() && !overscroll_is_runtime_placeholder(&provider))
            .then(|| overscroll_provider_display(&provider)),
        model: (!model.is_empty() && !overscroll_is_placeholder(&model))
            .then(|| session_facts::pretty_model(&model)),
        effort: data
            .reasoning_effort
            .as_deref()
            .and_then(overscroll_short_reasoning)
            .map(str::to_string),
    };
>>>>>>> origin/feat/desktop-canvas-journal

<<<<<<< HEAD
||||||| 752df77d3
    // Access method (auth)
    if let Some((label, color)) = overscroll_auth_label(data.auth_method) {
        if !spans.is_empty() {
            spans.push(sep());
        }
        spans.push(Span::styled(label.to_string(), Style::default().fg(color)));
    }

    // Context usage as a rounded bar
    if let Some((used, limit)) = overscroll_context_usage(&data) {
        if !spans.is_empty() {
            spans.push(sep());
        }
        spans.push(Span::styled(
            format!(
                "{}/{} ",
                overscroll_format_tokens(used),
                overscroll_format_tokens(limit)
            ),
            Style::default().fg(rgb(140, 140, 150)),
        ));
        spans.extend(overscroll_context_bar(used, limit, 10));
    }

    // Working directory last, shown as a home-relative path, with the git
    // branch alongside when available.
    if let Some(dir) = app.working_dir().and_then(|d| overscroll_dir_label(&d)) {
        if !spans.is_empty() {
            spans.push(sep());
        }
        spans.push(Span::styled(" ", Style::default().fg(rgb(140, 180, 255))));
        spans.push(Span::styled(dir, Style::default().fg(rgb(140, 140, 150))));
        if let Some(branch) = overscroll_git_branch(&data) {
            spans.push(Span::styled(
                format!("  {branch}"),
=======
    let alignment = if app.centered_mode() {
        Alignment::Center
    } else {
        Alignment::Right
    };
    let (spans, _) = overscroll_fit_facts(&facts, area.width as usize);
    if spans.is_empty() {
        return;
    }
    let line = Line::from(spans).alignment(alignment);
    frame.render_widget(Paragraph::new(line), area);
}

/// Render only the supplied session facts. Unlike the live adapter this never
/// falls back to the current App, process directory, SSH host or credentials.
#[cfg(test)]
pub(crate) fn preview_overscroll_line(
    data: &crate::tui::info_widget::InfoWidgetData,
    width: u16,
) -> Line<'static> {
    preview_overscroll_line_for_host(data, width, None)
}

/// The host belongs to the selected preview, never the attached live session.
#[cfg(test)]
pub(crate) fn preview_overscroll_line_for_host(
    data: &crate::tui::info_widget::InfoWidgetData,
    width: u16,
    host: Option<&str>,
) -> Line<'static> {
    let facts = OverscrollFacts {
        machine: host
            .filter(|host| !host.trim().is_empty())
            .map(str::to_owned),
        dir: overscroll_directory_transition(
            data.original_working_dir.as_deref(),
            data.working_dir.as_deref(),
        ),
        branch: overscroll_git_branch(data),
        git: overscroll_git_info(data).cloned(),
        context: overscroll_context_usage(data),
        account_remaining: overscroll_account_remaining(data),
        auth: overscroll_auth_label(data.auth_method),
        provider: data
            .provider_name
            .as_ref()
            .filter(|name| !name.is_empty() && !overscroll_is_runtime_placeholder(name))
            .map(|name| overscroll_provider_display(name)),
        model: data
            .model
            .as_ref()
            .filter(|name| !name.is_empty() && !overscroll_is_placeholder(name))
            .map(|name| session_facts::pretty_model(name)),
        effort: data
            .reasoning_effort
            .as_deref()
            .and_then(overscroll_short_reasoning)
            .map(str::to_string),
    };
    let label = if data.historical_context {
        "saved · "
    } else {
        ""
    };
    let label_width = unicode_width::UnicodeWidthStr::width(label);
    let mut spans = overscroll_fit_facts(&facts, (width as usize).saturating_sub(label_width)).0;
    if !label.is_empty() && width as usize > label_width {
        spans.insert(0, Span::styled(label, Style::default().fg(dim_color())));
    }
    Line::from(spans).alignment(Alignment::Right)
}

/// Model name color on the overscroll status line.
const OVERSCROLL_MODEL_PINK: Color = Color::Rgb(255, 135, 200);

/// Raw facts for the overscroll status line, before width fitting.
struct OverscrollFacts {
    /// Remote machine this session runs on (cloud VM or SSH host).
    machine: Option<String>,
    dir: Option<String>,
    branch: Option<String>,
    git: Option<crate::tui::info_widget::GitInfo>,
    context: Option<(usize, usize)>,
    account_remaining: Option<u8>,
    auth: Option<(&'static str, Color)>,
    provider: Option<String>,
    model: Option<String>,
    effort: Option<String>,
}

/// Per-fact detail level. 0 is the fullest form. Higher levels are more
/// compact, and the last level of each optional fact hides it.
#[derive(Clone, Copy, Default)]
struct OverscrollLevels {
    machine: u8,
    dir: u8,
    branch: u8,
    git: u8,
    context: u8,
    account_bar: u8,
    context_bar: u8,
    auth: u8,
    provider: u8,
    model: u8,
}

/// Compaction ladder, applied one step at a time until the line fits.
///
/// Priority (most to least important): directory, model, context usage,
/// git branch, git status, provider, auth. Low-value facts are shortened or
/// hidden first. The directory, model, and context usage are never hidden,
/// only shortened, so the line always answers "where am I, what am I running,
/// how full is the context".
const OVERSCROLL_LADDER: &[fn(&mut OverscrollLevels)] = &[
    |l| l.account_bar = 1, // drop account bar before shortening other facts
    |l| l.context_bar = 1, // keep token counts when the context bar cannot fit
    |l| l.auth = 1,        // hide auth ("OAuth"/"API key")
    |l| l.git = 1,         // "~3 +1 ?2 ↑1" -> "±6 ↑1"
    |l| l.branch = 1,      // long branch -> 12 chars
    |l| l.provider = 1,    // hide provider
    |l| l.context = 1,     // "74k/256k 29%" -> "29%"
    |l| l.git = 2,         // hide git status
    |l| l.branch = 2,      // hide branch
    |l| l.model = 1,       // drop reasoning effort
    |l| l.machine = 1,     // "☁ jcode-cloud:" -> "☁ "
    |l| l.dir = 1,         // "~/…/jcode" -> "jcode"
];

fn overscroll_fact_spans(
    facts: &OverscrollFacts,
    levels: OverscrollLevels,
) -> Vec<Vec<Span<'static>>> {
    let muted = Style::default().fg(rgb(140, 140, 150));
    let mut out: Vec<Vec<Span<'static>>> = Vec::new();

    let machine_spans = |levels: OverscrollLevels| -> Vec<Span<'static>> {
        let Some(machine) = &facts.machine else {
            return Vec::new();
        };
        let cloud = Style::default().fg(rgb(170, 200, 255));
        let mut spans = vec![Span::styled("☁ ", cloud)];
        if levels.machine == 0 {
            spans.push(Span::styled(
                overscroll_truncate_label(machine, 24),
                cloud.bold(),
            ));
            if facts.dir.is_some() {
                spans.push(Span::styled(":", muted));
            }
        }
        spans
    };

    if let Some(dir) = &facts.dir {
        let label = if levels.dir == 0 {
            dir.clone()
        } else {
            dir.split(" → ")
                .map(|path| path.rsplit('/').find(|seg| !seg.is_empty()).unwrap_or(path))
                .collect::<Vec<_>>()
                .join(" → ")
        };
        let mut group = machine_spans(levels);
        if group.is_empty() {
            group.push(Span::styled(" ", Style::default().fg(rgb(140, 180, 255))));
        }
        group.push(Span::styled(label, muted));
        out.push(group);
    } else if facts.machine.is_some() {
        out.push(machine_spans(levels));
    }

>>>>>>> origin/feat/desktop-canvas-journal
    if let Some(branch) = &facts.branch {
        let label = match levels.branch {
            0 => Some(branch.clone()),
            1 => Some(overscroll_truncate_label(branch, 12)),
            _ => None,
        };
        if let Some(label) = label {
            out.push(vec![Span::styled(
                format!(" {label}"),
                Style::default().fg(rgb(150, 170, 140)),
            )]);
<<<<<<< HEAD
||||||| 752df77d3
            ));
=======
        }
    }

    if let Some(git) = &facts.git
        && let Some(spans) = overscroll_git_status_spans(git, levels.git)
    {
        out.push(spans);
    }

    if let Some((used, limit)) = facts.context {
        let mut spans = Vec::new();
        if levels.context == 0 {
            spans.push(Span::styled(
                format!(
                    "{}/{} ",
                    overscroll_format_tokens(used),
                    overscroll_format_tokens(limit)
                ),
                muted,
            ));
>>>>>>> origin/feat/desktop-canvas-journal
        }
<<<<<<< HEAD
    }

    if let Some(git) = &facts.git
        && let Some(spans) = overscroll_git_status_spans(git, levels.git)
    {
        out.push(spans);
    }

    if let Some((used, limit)) = facts.context {
        match levels.context {
            // Roomy: token counts plus the full-width bar.
            0 => {
                let mut group = vec![Span::styled(
                    format!(
                        "{}/{} ",
                        overscroll_format_tokens(used),
                        overscroll_format_tokens(limit)
                    ),
                    muted,
                )];
                group.extend(overscroll_context_bar(
                    used,
                    limit,
                    OVERSCROLL_CONTEXT_CELLS_FULL,
                ));
                out.push(group);
            }
            // Compact bar plus percentage.
            1 => out.push(overscroll_context_bar(
                used,
                limit,
                OVERSCROLL_CONTEXT_CELLS_COMPACT,
            )),
            // Percentage only (the colored last span of the bar).
            _ => out.push(
                overscroll_context_bar(used, limit, 0)
                    .into_iter()
                    .last()
                    .map(|span| Span::styled(span.content.trim_start().to_string(), span.style))
                    .into_iter()
                    .collect(),
            ),
||||||| 752df77d3
    }

    let total_width = area.width as usize;

    // No countdown active: just render the info line (centered or not) as before.
    let Some(countdown) = countdown else {
        if spans.is_empty() {
            return;
=======
        if levels.context == 0 && levels.context_bar == 0 {
            let pct = ((used as f64 / limit.max(1) as f64).clamp(0.0, 1.0) * 100.0).round() as u8;
            spans.extend(crate::tui::info_widget::render_inline_limit_bar(
                100 - pct,
                4,
                true,
            ));
        } else {
            spans.push(overscroll_context_percentage(used, limit));
>>>>>>> origin/feat/desktop-canvas-journal
        }
<<<<<<< HEAD
||||||| 752df77d3
        let line = Line::from(overscroll_truncate_spans(spans, total_width));
        let aligned_line = if app.centered_mode() {
            line.alignment(Alignment::Center)
        } else {
            line
        };
        frame.render_widget(Paragraph::new(aligned_line), area);
        return;
    };

    let countdown_width = countdown.content.chars().count();

    // Tight width: if there is not even room for the countdown plus a single
    // space of breathing room, drop the info entirely and just show the
    // countdown (truncated as a last resort). The affordance survives.
    if total_width <= countdown_width + 1 {
        let countdown_line = Line::from(overscroll_truncate_spans(vec![countdown], total_width))
            .alignment(Alignment::Right);
        frame.render_widget(Paragraph::new(countdown_line), area);
        return;
=======
        out.push(spans);
>>>>>>> origin/feat/desktop-canvas-journal
    }

    if levels.auth == 0
        && let Some((label, color)) = facts.auth
    {
        out.push(vec![Span::styled(
            label.to_string(),
            Style::default().fg(color),
        )]);
    }

    if levels.provider == 0
        && let Some(provider) = &facts.provider
    {
<<<<<<< HEAD
        out.push(vec![Span::styled(provider.clone(), muted)]);
||||||| 752df77d3
    let countdown_line = Line::from(vec![countdown]).alignment(Alignment::Right);
    frame.render_widget(Paragraph::new(countdown_line), right_area);
=======
        let mut group = vec![Span::styled(provider.clone(), muted)];
        if let Some(remaining) = facts.account_remaining {
            let cells = if levels.account_bar == 0 { 4 } else { 0 };
            if cells > 0 {
                group.push(Span::raw(" "));
            }
            group.extend(crate::tui::info_widget::render_inline_limit_bar(
                remaining, cells, false,
            ));
        }
        out.push(group);
>>>>>>> origin/feat/desktop-canvas-journal
    }

    if let Some(model) = &facts.model {
        let mut group = vec![Span::styled(
            model.clone(),
            Style::default().fg(OVERSCROLL_MODEL_PINK).bold(),
        )];
        if levels.model == 0
            && let Some(effort) = &facts.effort
        {
            group.push(Span::styled(format!(" {effort}"), muted));
        }
        out.push(group);
    }

    out
}

/// Fit the facts into `max_width` by walking the compaction ladder. Returns
/// the spans and whether they fit without last-resort character truncation.
fn overscroll_fit_facts(facts: &OverscrollFacts, max_width: usize) -> (Vec<Span<'static>>, bool) {
    use unicode_width::UnicodeWidthStr;
    let render = |levels: OverscrollLevels| {
        let mut out: Vec<Span<'static>> = Vec::new();
        for group in overscroll_fact_spans(facts, levels) {
            if !out.is_empty() {
                out.push(Span::raw(" "));
            }
            out.extend(group);
        }
        out
    };
    let width = |spans: &[Span<'static>]| spans.iter().map(|s| s.content.width()).sum::<usize>();

    let mut levels = OverscrollLevels::default();
    let mut spans = render(levels);
    for step in OVERSCROLL_LADDER {
        if width(&spans) <= max_width {
            return (spans, true);
        }
        step(&mut levels);
        spans = render(levels);
    }
    if width(&spans) <= max_width {
        return (spans, true);
    }
    (overscroll_truncate_spans(spans, max_width), false)
}

fn overscroll_truncate_label(label: &str, max_chars: usize) -> String {
    if label.chars().count() <= max_chars {
        return label.to_string();
    }
    let mut out: String = label.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Truncate a list of spans to at most `max_width` display columns, appending a
/// single-cell ellipsis when content is dropped. Preserves per-span styling.
fn overscroll_truncate_spans(spans: Vec<Span<'static>>, max_width: usize) -> Vec<Span<'static>> {
    use unicode_width::UnicodeWidthStr;
    if max_width == 0 {
        return Vec::new();
    }
    let total: usize = spans.iter().map(|s| s.content.width()).sum();
    if total <= max_width {
        return spans;
    }
    // Leave room for a trailing ellipsis.
    let budget = max_width.saturating_sub(1);
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut used = 0usize;
    for span in spans {
        let w = span.content.width();
        if used + w <= budget {
            used += w;
            out.push(span);
            continue;
        }
        // Partial: take as many chars as fit within the remaining budget.
        let remaining = budget - used;
        if remaining > 0 {
            let mut taken = String::new();
            let mut tw = 0usize;
            for ch in span.content.chars() {
                let cw = UnicodeWidthStr::width(ch.to_string().as_str());
                if tw + cw > remaining {
                    break;
                }
                tw += cw;
                taken.push(ch);
            }
            if !taken.is_empty() {
                out.push(Span::styled(taken, span.style));
            }
        }
        break;
    }
    out.push(Span::styled("…", Style::default().fg(rgb(100, 100, 110))));
    out
}

/// Format a working dir path home-relative (~/foo/bar), keeping the last 2 segments.
/// Git facts for the status line. Cloud sessions keep their repository in
/// `dual_git_info.cloud`, so prefer that over the (absent) local `git_info`.
fn overscroll_git_info(
    data: &crate::tui::info_widget::InfoWidgetData,
) -> Option<&crate::tui::info_widget::GitInfo> {
    if let Some(dual) = &data.dual_git_info
        && let crate::tui::cloud_git::RepoState::Ready(info) = &dual.cloud
    {
        return Some(info);
    }
    data.git_info.as_ref()
}

/// Compact git branch label for the status line and fact stack. Truncated so
/// long branch names cannot crowd out the other facts.
fn overscroll_git_branch(data: &crate::tui::info_widget::InfoWidgetData) -> Option<String> {
    let branch = overscroll_git_info(data)?.branch.trim();
    if branch.is_empty() {
        return None;
    }
    let mut label: String = branch.chars().take(24).collect();
    if branch.chars().count() > 24 {
        label.push('…');
    }
    Some(label)
}

/// Git status counts using the git widget palette. Level 0 is the full
/// `~modified +staged ?untracked ↑ahead ↓behind` form, level 1 collapses the
/// local changes into a single `±N` count, and level 2 hides it. `None` when
/// the tree is clean and in sync.
fn overscroll_git_status_spans(
    info: &crate::tui::info_widget::GitInfo,
    level: u8,
) -> Option<Vec<Span<'static>>> {
    let parts: Vec<(usize, &str, Color)> = match level {
        0 => vec![
            (info.modified, "~", rgb(240, 200, 80)),
            (info.staged, "+", rgb(100, 200, 100)),
            (info.untracked, "?", rgb(140, 140, 150)),
            (info.ahead, "↑", rgb(100, 200, 100)),
            (info.behind, "↓", rgb(255, 140, 100)),
        ],
        1 => vec![
            (
                info.modified + info.staged + info.untracked,
                "±",
                rgb(240, 200, 80),
            ),
            (info.ahead, "↑", rgb(100, 200, 100)),
            (info.behind, "↓", rgb(255, 140, 100)),
        ],
        _ => return None,
    };
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (count, symbol, color) in parts {
        if count == 0 {
            continue;
        }
        if !spans.is_empty() {
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(
            format!("{symbol}{count}"),
            Style::default().fg(color),
        ));
    }
    (!spans.is_empty()).then_some(spans)
}

fn overscroll_dir_label(path: &str) -> Option<String> {
    session_facts::dir_label_short(path)
}

fn overscroll_directory_transition(
    original: Option<&str>,
    current: Option<&str>,
) -> Option<String> {
    let current = current.filter(|path| !path.trim().is_empty())?;
    let label = overscroll_dir_label(current).unwrap_or_else(|| current.to_string());
    let Some(original) = original.filter(|path| !path.trim().is_empty()) else {
        return Some(label);
    };
    if std::path::Path::new(original) == std::path::Path::new(current) {
        return Some(label);
    }
    let origin_label = overscroll_dir_label(original).unwrap_or_else(|| original.to_string());
    // Elision can hide the differing ancestor. Keep both paths distinguishable.
    if origin_label == label {
        Some(format!("{original} → {current}"))
    } else {
        Some(format!("{origin_label} → {label}"))
    }
}

/// Placeholder header strings used during remote startup; not real model names.
fn overscroll_is_placeholder(model: &str) -> bool {
    let m = model.trim().to_ascii_lowercase();
    m.starts_with("connecting")
        || m.starts_with("loading")
        || m == "connected"
        || m.contains("connecting to server")
}

/// Inert runtime provider labels (remote/replay/test-harness) shown before the
/// real provider name is known; not real provider names.
fn overscroll_is_runtime_placeholder(provider: &str) -> bool {
    matches!(
        provider.trim().to_ascii_lowercase().as_str(),
        "remote" | "replay" | "test-harness"
    )
}

fn overscroll_provider_display(provider: &str) -> String {
    match provider.to_ascii_lowercase().as_str() {
        // Keep provider labels credential-neutral: the adjacent auth chip
        // (`overscroll_auth_label`) reports OAuth vs API key from the canonical
        // credential resolution. Baking a credential into the provider name
        // used to produce contradictions like "Claude OAuth · API key" when
        // the Anthropic route was pinned to the API key.
        "claude" => "Claude".to_string(),
        "anthropic" => "Anthropic".to_string(),
        "openai" => "OpenAI".to_string(),
        "openrouter" => "OpenRouter".to_string(),
        "opencode" => "OpenCode".to_string(),
        "gemini" => "Gemini".to_string(),
        "copilot" => "GitHub Copilot".to_string(),
        "cursor" => "Cursor".to_string(),
        "bedrock" => "AWS Bedrock".to_string(),
        "antigravity" => "Antigravity".to_string(),
        _ => provider.to_string(),
    }
}

fn overscroll_auth_label(
    method: crate::tui::info_widget::AuthMethod,
) -> Option<(&'static str, Color)> {
    use crate::tui::info_widget::AuthMethod;
    match method {
        AuthMethod::Unknown => None,
        AuthMethod::ApiKey | AuthMethod::AnthropicApiKey | AuthMethod::OpenAIApiKey => {
            Some(("API key", rgb(180, 180, 190)))
        }
        AuthMethod::OpenRouterApiKey | AuthMethod::OpenCodeApiKey => {
            Some(("API key", rgb(140, 180, 255)))
        }
        AuthMethod::AnthropicOAuth => Some(("OAuth", rgb(255, 160, 100))),
        AuthMethod::OpenAIOAuth => Some(("OAuth", rgb(100, 200, 180))),
        AuthMethod::CopilotOAuth => Some(("OAuth", rgb(110, 200, 140))),
        AuthMethod::GeminiOAuth => Some(("OAuth", rgb(120, 190, 255))),
    }
}

fn overscroll_short_reasoning(effort: &str) -> Option<&str> {
    let effort = effort.trim();
    if effort.is_empty() {
        return None;
    }
    Some(match effort {
<<<<<<< HEAD
        "swarm" | "swarm-deep" => crate::tui::app::effort_display_label(effort),
||||||| 752df77d3
=======
        "swarm" => crate::tui::app::effort_display_label(effort),
>>>>>>> origin/feat/desktop-canvas-journal
        "max" => "max",
        "xhigh" => "xhigh",
        "high" => "high",
        "medium" => "medium",
        "low" => "low",
        "none" => "none",
        other => other,
    })
}

fn overscroll_context_usage(
    data: &crate::tui::info_widget::InfoWidgetData,
) -> Option<(usize, usize)> {
    let used_tokens = if let Some(observed) = data.observed_context_tokens {
        observed as usize
    } else {
        let info = data.context_info.as_ref()?;
        if info.total_chars == 0 {
            return None;
        }
        info.estimated_tokens()
    };
    let limit = data
        .context_limit
        .unwrap_or(crate::provider::DEFAULT_CONTEXT_LIMIT)
        .max(1);
    Some((used_tokens, limit))
}

/// The tightest subscription window determines the remaining account allowance.
/// Never turn missing usage or an API-key cost total into a fictional quota.
fn overscroll_account_remaining(data: &crate::tui::info_widget::InfoWidgetData) -> Option<u8> {
    use crate::tui::info_widget::{AuthMethod, UsageProvider};
    let info = data.usage_info.as_ref()?;
    if !matches!(
        (data.auth_method, info.provider),
        (AuthMethod::OpenAIOAuth, UsageProvider::OpenAI)
            | (AuthMethod::AnthropicOAuth, UsageProvider::Anthropic)
    ) {
        return None;
    }
    if info.limit_reached {
        return Some(0);
    }
    if !info.available
        || !info.five_hour.is_finite()
        || !info.seven_day.is_finite()
        || info.spark.is_some_and(|value| !value.is_finite())
    {
        return None;
    }
    Some(100u8.saturating_sub(info.max_usage_pct()))
}

/// Format context counts compactly while retaining useful precision.
fn overscroll_format_tokens(tokens: usize) -> String {
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 10_000 {
        format!("{}k", tokens / 1000)
    } else if tokens >= 1_000 {
        format!("{:.1}k", tokens as f64 / 1000.0)
    } else {
        tokens.to_string()
    }
}

/// Render the colored percentage alongside the context token counts.
fn overscroll_context_percentage(used: usize, limit: usize) -> Span<'static> {
    let limit = limit.max(1);
    let ratio = (used as f64 / limit as f64).clamp(0.0, 1.0);
    let pct = (ratio * 100.0).round() as u16;

    // Match the info widget usage bar palette (based on remaining context).
    let left_pct = 100u16.saturating_sub(pct);
    let fill_color = if left_pct <= 20 {
        rgb(255, 100, 100)
    } else if left_pct <= 50 {
        rgb(255, 200, 100)
    } else {
        rgb(100, 200, 100)
    };
    Span::styled(format!("{}%", pct), Style::default().fg(fill_color).bold())
}

<<<<<<< HEAD
/// Context bar widths in the overscroll status line: full when there is room,
/// compact when the directory and model need the space.
const OVERSCROLL_CONTEXT_CELLS_FULL: usize = 10;
const OVERSCROLL_CONTEXT_CELLS_COMPACT: usize = 4;
pub(super) fn draw_input(
    frame: &mut Frame,
    app: &dyn TuiState,
    area: Rect,
    next_prompt: usize,
    debug_capture: &mut Option<FrameCaptureBuilder>,
) -> Option<Position> {
    let input_text = app.input();
    let cursor_pos = app.cursor_pos();

    let mode = composer_mode(input_text, app.is_remote_mode());
    // Command suggestions render later as an overlay pass
    // (`draw_command_suggestions_overlay`), never inline: they must not shift
    // the input rows or anything below them.
    let has_suggestions = command_suggestions_active(app, &app.command_suggestions());

    let (prompt_char, caret_color) = input_prompt(app);
    let num_str = format!("{}", next_prompt);
    let prompt_len = input_prompt_len(app, next_prompt);
    let reserved_width = send_mode_reserved_width(app);
    let line_width = (area.width as usize).saturating_sub(prompt_len + reserved_width);

    if line_width == 0 {
        return None;
    }

    let (all_lines, cursor_line, cursor_col) = wrap_input_text(
        input_text,
        cursor_pos,
||||||| 752df77d3
const RIGHT_FACT_CONTEXT_CELLS: usize = 6;
const RIGHT_FACT_GAP: u16 = 2;
const RIGHT_FACT_PAD: u16 = 1;
const RIGHT_FACT_TRANSCRIPT_ROWS: u16 = 4;

fn right_fact_neutral_style() -> Style {
    Style::default().fg(rgb(140, 140, 150))
}

#[derive(Clone)]
struct RightFactLine {
    spans: Vec<Span<'static>>,
    width: u16,
}

impl RightFactLine {
    fn new(spans: Vec<Span<'static>>) -> Option<Self> {
        use unicode_width::UnicodeWidthStr;
        let width: usize = spans.iter().map(|span| span.content.width()).sum();
        let width = u16::try_from(width).ok()?;
        (width > 0).then_some(Self { spans, width })
    }
}

#[derive(Clone)]
struct RightFactPlacement {
    line: RightFactLine,
    area: Rect,
}

/// Draw session facts as a bottom-anchored stack in otherwise unused cells on
/// the right side of the composer chrome. When chrome rows are occupied, the
/// stack may climb into at most the last few transcript rows, but only where
/// the final rendered buffer has a genuinely blank suffix. It never reflows or
/// overwrites transcript, status, notification, inline UI, or input content.
pub(super) fn draw_right_fact_stack(
    frame: &mut Frame,
    app: &dyn TuiState,
    messages_area: Rect,
    input_area: Rect,
    transcript_scrollbar_visible: bool,
    input_cursor: Option<Position>,
) {
    // The legacy overscroll row owns these same facts while it is visible.
    // Standing down here avoids duplicates and keeps its elastic reveal from
    // changing transcript-tail overlays mid-gesture. Users with overscroll off
    // get the compact stack continuously.
    if app.chat_overscroll_active() || input_area.width == 0 || input_area.height == 0 {
        return;
    }

    let lines = right_fact_lines(app);
    if lines.is_empty() {
        return;
    }

    // Never composite into a live transcript while a turn is processing. Its
    // tail changes every frame, so even collision-safe facts could appear to
    // jump as streaming rows arrive. Chrome rows remain available.
    let transcript_rows = if app.auto_scroll_paused() || app.is_processing() {
        0
    } else {
        RIGHT_FACT_TRANSCRIPT_ROWS.min(messages_area.height)
    };
    let top = messages_area.bottom().saturating_sub(transcript_rows);
    let bottom = input_area.bottom();
    if top >= bottom {
        return;
    }

    let placements = {
        let buffer = frame.buffer_mut();
        right_fact_placements(
            buffer,
            lines,
            top,
            bottom,
            input_area.x,
            input_area.right(),
            messages_area,
            transcript_scrollbar_visible,
            input_cursor,
        )
    };

    for placement in placements {
        frame.render_widget(
            Paragraph::new(Line::from(placement.line.spans)),
            placement.area,
        );
    }
}

/// Build fact rows in their visual top-to-bottom order: provider/auth, model,
/// directory, then context usage. Placement walks this list in reverse so the
/// context row is anchored nearest the input whenever space permits.
fn right_fact_lines(app: &dyn TuiState) -> Vec<RightFactLine> {
    let data = app.info_widget_data();
    let sep = || Span::styled(" · ", right_fact_neutral_style());
    let mut lines = Vec::with_capacity(4);

    let mut access = Vec::new();
    let provider = data
        .provider_name
        .clone()
        .filter(|provider| !provider.trim().is_empty())
        .unwrap_or_else(|| app.provider_name());
    if !provider.is_empty() && !overscroll_is_runtime_placeholder(&provider) {
        access.push(Span::styled(
            overscroll_provider_display(&provider),
            right_fact_neutral_style(),
        ));
    }
    if let Some((label, _)) = overscroll_auth_label(data.auth_method) {
        if !access.is_empty() {
            access.push(sep());
        }
        access.push(Span::styled(label.to_string(), right_fact_neutral_style()));
    }
    if let Some(line) = RightFactLine::new(access) {
        lines.push(line);
    }

    let model = data
        .model
        .clone()
        .filter(|model| !model.trim().is_empty())
        .unwrap_or_else(|| app.provider_model());
    if !model.is_empty() && !overscroll_is_placeholder(&model) {
        let mut spans = vec![Span::styled(
            session_facts::pretty_model(&model),
            right_fact_neutral_style(),
        )];
        if let Some(effort) = data
            .reasoning_effort
            .as_deref()
            .and_then(overscroll_short_reasoning)
        {
            spans.push(Span::styled(
                format!(" {effort}"),
                right_fact_neutral_style(),
            ));
        }
        if let Some(line) = RightFactLine::new(spans) {
            lines.push(line);
        }
    }

    if let Some(dir) = app
        .working_dir()
        .and_then(|path| overscroll_dir_label(&path))
    {
        let mut spans = vec![Span::styled(dir, right_fact_neutral_style())];
        if let Some(branch) = overscroll_git_branch(&data) {
            spans.push(Span::styled(
                format!("  {branch}"),
                right_fact_neutral_style(),
            ));
        }
        if let Some(line) = RightFactLine::new(spans) {
            lines.push(line);
        }
    }

    if let Some((used, limit)) = overscroll_context_usage(&data) {
        let mut spans = vec![Span::styled(
            format!(
                "{}/{} ",
                overscroll_format_tokens(used),
                overscroll_format_tokens(limit)
            ),
            right_fact_neutral_style(),
        )];
        spans.extend(overscroll_context_bar(
            used,
            limit,
            RIGHT_FACT_CONTEXT_CELLS,
        ));
        if let Some(line) = RightFactLine::new(spans) {
            lines.push(line);
        }
    }

    lines
}

#[allow(clippy::too_many_arguments)]
fn right_fact_placements(
    buffer: &ratatui::buffer::Buffer,
    lines: Vec<RightFactLine>,
    top: u16,
    bottom: u16,
    left: u16,
    right: u16,
    messages_area: Rect,
    transcript_scrollbar_visible: bool,
    protected_position: Option<Position>,
) -> Vec<RightFactPlacement> {
    if top >= bottom || left >= right || lines.is_empty() {
        return Vec::new();
    }

    let Ok(block_height) = u16::try_from(lines.len()) else {
        return Vec::new();
    };
    if bottom.saturating_sub(top) < block_height {
        return Vec::new();
    }

    // Facts are one visual object. Probe complete consecutive blocks from the
    // bottom upward; if any row collides, move the entire stack rather than
    // skipping that row and letting unrelated content split the facts apart.
    let mut block_bottom = bottom;
    loop {
        let Some(block_top) = block_bottom.checked_sub(block_height) else {
            return Vec::new();
        };
        if block_top < top {
            return Vec::new();
        }

        let areas = lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                let row = block_top + index as u16;
                right_fact_area_on_row(
                    buffer,
                    line,
                    row,
                    left,
                    right,
                    messages_area,
                    transcript_scrollbar_visible,
                    protected_position,
                )
            })
            .collect::<Option<Vec<_>>>();
        if let Some(areas) = areas {
            return lines
                .into_iter()
                .zip(areas)
                .map(|(line, area)| RightFactPlacement { line, area })
                .collect();
        }

        if block_top == top {
            return Vec::new();
        }
        block_bottom = block_bottom.saturating_sub(1);
    }
}

#[allow(clippy::too_many_arguments)]
fn right_fact_area_on_row(
    buffer: &ratatui::buffer::Buffer,
    line: &RightFactLine,
    row: u16,
    left: u16,
    right: u16,
    messages_area: Rect,
    transcript_scrollbar_visible: bool,
    protected_position: Option<Position>,
) -> Option<Rect> {
    let row_right =
        if transcript_scrollbar_visible && row >= messages_area.y && row < messages_area.bottom() {
            right.saturating_sub(1)
        } else {
            right
        };

    let required = line
        .width
        .saturating_add(RIGHT_FACT_GAP)
        .saturating_add(RIGHT_FACT_PAD);
    if row_right.saturating_sub(left) < required {
        return None;
    }

    let fact_right = row_right.saturating_sub(RIGHT_FACT_PAD);
    let fact_left = fact_right.saturating_sub(line.width);
    let probe_left = fact_left.saturating_sub(RIGHT_FACT_GAP);
    if probe_left < left
        || !(probe_left..row_right).all(|x| {
            protected_position != Some(Position::new(x, row))
                && right_fact_cell_is_blank(&buffer[(x, row)])
        })
    {
        return None;
    }

    Some(Rect::new(fact_left, row, line.width, 1))
}

fn right_fact_cell_is_blank(cell: &ratatui::buffer::Cell) -> bool {
    cell.symbol().trim().is_empty()
        && cell.bg == Color::Reset
        && cell.modifier.is_empty()
        && !cell.skip
}

pub(super) fn draw_input(
    frame: &mut Frame,
    app: &dyn TuiState,
    area: Rect,
    next_prompt: usize,
    debug_capture: &mut Option<FrameCaptureBuilder>,
) -> Option<Position> {
    let input_text = app.input();
    let cursor_pos = app.cursor_pos();

    let mode = composer_mode(input_text, app.is_remote_mode());
    // Command suggestions render later as an overlay pass
    // (`draw_command_suggestions_overlay`), never inline: they must not shift
    // the input rows or anything below them.
    let has_suggestions = command_suggestions_active(app, &app.command_suggestions());

    let (prompt_char, caret_color) = input_prompt(app);
    let num_str = format!("{}", next_prompt);
    let prompt_len = input_prompt_len(app, next_prompt);
    let reserved_width = send_mode_reserved_width(app);
    let line_width = (area.width as usize).saturating_sub(prompt_len + reserved_width);

    if line_width == 0 {
        return None;
    }

    let (all_lines, cursor_line, cursor_col) = wrap_input_text(
        input_text,
        cursor_pos,
=======
/// The idle resume composer uses the live input wrapper, but never reads the
/// currently open session's draft, queue, selection, or cursor state.
#[cfg(test)]
pub(crate) fn draw_preview_input(frame: &mut Frame, area: Rect, next_prompt: usize) {
    let number = next_prompt.to_string();
    let prompt = "> ";
    let prompt_len = number.len() + prompt.len();
    let line_width = (area.width as usize).saturating_sub(prompt_len);
    if area.height == 0 || line_width == 0 {
        return;
    }
    let (lines, _, _) = wrap_input_text_with_images(
        "",
        0,
>>>>>>> origin/feat/desktop-canvas-journal
        line_width,
        &number,
        prompt,
        user_color(),
        prompt_len,
        &|_| false,
    );
    frame.render_widget(Paragraph::new(lines), area);
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WrappedInputSegment {
    text: String,
    start_char: usize,
    end_char: usize,
    display_width: usize,
}

/// Wrapped/raw text plus the wrapped-to-raw line map for the composer's
/// copy-selection snapshot. Wrapped rows mirror `wrap_input_segments` exactly
/// (the same function that lays out the rendered rows), while raw lines are
/// the logical `\n`-separated input lines, so copying a selection that spans
/// a soft wrap yields the original text without injected line breaks.
fn input_copy_snapshot_parts(
    input: &str,
    line_width: usize,
) -> (Vec<String>, Vec<String>, Vec<super::WrappedLineMap>) {
    use unicode_width::UnicodeWidthChar;

    let segments = wrap_input_segments(input, line_width);
    let raw_lines: Vec<String> = input.split('\n').map(str::to_owned).collect();

    // (raw_line, display_col) at each char boundary of the input.
    let mut boundaries = Vec::with_capacity(input.chars().count() + 1);
    let mut raw_line = 0usize;
    let mut col = 0usize;
    boundaries.push((raw_line, col));
    for ch in input.chars() {
        if ch == '\n' {
            raw_line += 1;
            col = 0;
        } else {
            col += ch.width().unwrap_or(0);
        }
        boundaries.push((raw_line, col));
    }

    let mut wrapped_plain = Vec::with_capacity(segments.len());
    let mut line_map = Vec::with_capacity(segments.len());
    for segment in &segments {
        let (raw_line, start_col) = boundaries
            .get(segment.start_char)
            .copied()
            .unwrap_or((0, 0));
        line_map.push(super::WrappedLineMap {
            raw_line,
            start_col,
            end_col: start_col + segment.display_width,
        });
        wrapped_plain.push(segment.text.clone());
    }
    (wrapped_plain, raw_lines, line_map)
}

fn wrap_input_segments(input: &str, line_width: usize) -> Vec<WrappedInputSegment> {
    use unicode_width::UnicodeWidthChar;

    let chars: Vec<char> = input.chars().collect();
    if chars.is_empty() {
        return vec![WrappedInputSegment {
            text: String::new(),
            start_char: 0,
            end_char: 0,
            display_width: 0,
        }];
    }

    let mut segments = Vec::new();
    let mut pos = 0;
    let mut char_count = 0;

    while pos <= chars.len() {
        let newline_pos = chars[pos..].iter().position(|&c| c == '\n');
        let segment_end = match newline_pos {
            Some(rel_pos) => pos + rel_pos,
            None => chars.len(),
        };

        let segment = &chars[pos..segment_end];
        let mut seg_pos = 0;
        loop {
            let mut display_width = 0;
            let mut end = seg_pos;
            while end < segment.len() {
                let cw = segment[end].width().unwrap_or(0);
                if display_width + cw > line_width {
                    break;
                }
                display_width += cw;
                end += 1;
            }
            if end == seg_pos && seg_pos < segment.len() {
                end = seg_pos + 1;
                display_width = segment[seg_pos].width().unwrap_or(0);
            }

            let text: String = segment[seg_pos..end].iter().collect();
            let start_char = char_count;
            let end_char = char_count + (end - seg_pos);
            segments.push(WrappedInputSegment {
                text,
                start_char,
                end_char,
                display_width,
            });
            char_count = end_char;

            if end >= segment.len() {
                break;
            }
            seg_pos = end;
        }

        if newline_pos.is_some() {
            char_count += 1;
            pos = segment_end + 1;
        } else {
            break;
        }
    }

    segments
}

fn cursor_col_for_segment(segment: &WrappedInputSegment, cursor_char_pos: usize) -> usize {
    use unicode_width::UnicodeWidthChar;

    let chars_before = cursor_char_pos.saturating_sub(segment.start_char);
    segment
        .text
        .chars()
        .take(chars_before)
        .map(|c| c.width().unwrap_or(0))
        .sum()
}

fn char_offset_for_clicked_column(text: &str, target_col: usize, display_width: usize) -> usize {
    use unicode_width::UnicodeWidthChar;

    if target_col >= display_width {
        return text.chars().count();
    }

    let mut display_col = 0;
    let mut chars_before = 0;
    for c in text.chars() {
        let cw = c.width().unwrap_or(0);
        if cw == 0 {
            chars_before += 1;
            continue;
        }
        if target_col < display_col + cw {
            if (target_col - display_col).saturating_mul(2) >= cw {
                chars_before += 1;
            }
            return chars_before;
        }
        display_col += cw;
        chars_before += 1;
    }

    chars_before
}

pub(crate) fn input_cursor_pos_from_screen(
    app: &dyn TuiState,
    area: Rect,
    next_prompt: usize,
    column: u16,
    row: u16,
) -> Option<usize> {
    if !layout_utils::point_in_rect(column, row, area) {
        return None;
    }

    let input_text = app.input();
    let reserved_width = send_mode_reserved_width(app);
    let prompt_len = input_prompt_len(app, next_prompt);
    let line_width = (area.width as usize).saturating_sub(prompt_len + reserved_width);
    if line_width == 0 {
        return Some(app.cursor_pos().min(input_text.len()));
    }

    let wrapped_lines = wrap_input_segments(input_text, line_width);
    let hint_lines = input_hint_line_height(app) as usize;
    let visible_height = area.height as usize;
    let total_input_lines = wrapped_lines.len().max(1);

    let scroll_offset = if total_input_lines + hint_lines <= visible_height {
        0
    } else {
        let available_for_input = visible_height.saturating_sub(hint_lines);
        let cursor_char_pos =
            crate::tui::core::byte_offset_to_char_index(input_text, app.cursor_pos());
        let cursor_line = wrapped_lines
            .iter()
            .position(|segment| {
                cursor_char_pos >= segment.start_char && cursor_char_pos <= segment.end_char
            })
            .unwrap_or_else(|| wrapped_lines.len().saturating_sub(1));
        if cursor_line < available_for_input {
            0
        } else {
            cursor_line.saturating_sub(available_for_input.saturating_sub(1))
        }
    };

    let screen_line = row.saturating_sub(area.y) as usize;
    if screen_line < hint_lines {
        return None;
    }

    let max_visible_input_lines = visible_height.saturating_sub(hint_lines).max(1);
    let input_screen_line = screen_line.saturating_sub(hint_lines);
    let line_index = (scroll_offset
        + input_screen_line.min(max_visible_input_lines.saturating_sub(1)))
    .min(wrapped_lines.len().saturating_sub(1));
    let segment = &wrapped_lines[line_index];

    let actual_line_width = prompt_len + segment.display_width;
    let text_start_x = if app.centered_mode() {
        let center_offset = (area.width as usize).saturating_sub(actual_line_width) / 2;
        area.x as usize + center_offset + prompt_len
    } else {
        area.x as usize + prompt_len
    };
    let target_col = column.saturating_sub(text_start_x as u16) as usize;
    let char_offset =
        char_offset_for_clicked_column(&segment.text, target_col, segment.display_width);
    let char_index = segment.start_char + char_offset;

    Some(crate::tui::core::char_index_to_byte_offset(
        input_text, char_index,
    ))
}

#[cfg(test)]
pub(crate) fn wrap_input_text<'a>(
    input: &str,
    cursor_pos: usize,
    line_width: usize,
    num_str: &str,
    prompt_char: &'a str,
    caret_color: Color,
    prompt_len: usize,
) -> (Vec<Line<'a>>, usize, usize) {
    wrap_input_text_with_images(
        input,
        cursor_pos,
        line_width,
        num_str,
        prompt_char,
        caret_color,
        prompt_len,
        &|_| false,
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn wrap_input_text_with_images<'a>(
    input: &str,
    cursor_pos: usize,
    line_width: usize,
    num_str: &str,
    prompt_char: &'a str,
    caret_color: Color,
    prompt_len: usize,
    attached: &dyn Fn(usize) -> bool,
) -> (Vec<Line<'a>>, usize, usize) {
    wrap_input_text_with_ghost(
        input,
        cursor_pos,
        line_width,
        num_str,
        prompt_char,
        caret_color,
        prompt_len,
        attached,
        None,
    )
}

/// Like [`wrap_input_text_with_images`], with an optional live voice
/// transcript appended as ghost text. The ghost wraps with the input but is
/// never editable, so the cursor stays at its real position.
#[allow(clippy::too_many_arguments)]
fn wrap_input_text_with_ghost<'a>(
    input: &str,
    cursor_pos: usize,
    line_width: usize,
    num_str: &str,
    prompt_char: &'a str,
    caret_color: Color,
    prompt_len: usize,
    attached: &dyn Fn(usize) -> bool,
    ghost: Option<(&str, Style)>,
) -> (Vec<Line<'a>>, usize, usize) {
    let ghost_start = input.chars().count();
    let combined;
    let (input, ghost_style) = match ghost.filter(|(text, _)| !text.is_empty()) {
        Some((text, style)) => {
            let sep = if input.is_empty() || input.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            combined = format!("{input}{sep}{text}");
            (combined.as_str(), Some(style))
        }
        None => (input, None),
    };
    let image_ranges: Vec<(std::ops::Range<usize>, bool)> = input
        .match_indices("[image ")
        .filter_map(|(start, _)| {
            let suffix = &input[start + 7..];
            let digits = suffix.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 || !suffix[digits..].starts_with(']') {
                return None;
            }
            let char_start = input[..start].chars().count();
            let present = suffix[..digits].parse::<usize>().is_ok_and(attached);
            Some((char_start..char_start + 8 + digits, present))
        })
        .collect();
    let cursor_char_pos = crate::tui::core::byte_offset_to_char_index(input, cursor_pos);
    let wrapped_segments = wrap_input_segments(input, line_width);
    let mut lines: Vec<Line> = Vec::new();
    let mut cursor_line = 0;
    let mut cursor_col = 0;
    let mut found_cursor = false;

    for (idx, segment) in wrapped_segments.iter().enumerate() {
        if !found_cursor
            && cursor_char_pos >= segment.start_char
            && cursor_char_pos <= segment.end_char
        {
            cursor_line = idx;
            cursor_col = cursor_col_for_segment(segment, cursor_char_pos);
            found_cursor = true;
        }

        let mut spans = if idx == 0 {
            let num_color = rainbow_prompt_color(0);
            vec![
                Span::styled(num_str.to_string(), Style::default().fg(num_color)),
                Span::styled(prompt_char.to_string(), Style::default().fg(caret_color)),
            ]
        } else {
            vec![Span::raw(" ".repeat(prompt_len))]
        };
        // Apply styling after wrapping, preserving cursor and click geometry
        // even when an attachment tag crosses a terminal row boundary.
        let mut text = String::new();
        let mut previous_style = Style::default();
        for (offset, ch) in segment.text.chars().enumerate() {
            let position = segment.start_char + offset;
            let style = if let Some(ghost_style) = ghost_style.filter(|_| position >= ghost_start) {
                ghost_style
            } else if let Some((_, present)) = image_ranges
                .iter()
                .find(|(range, _)| range.contains(&position))
            {
                let color = if *present {
                    rgb(102, 204, 221)
                } else {
                    rgb(255, 193, 7)
                };
                Style::default().fg(color).bold()
            } else {
                Style::default()
            };
            if style != previous_style && !text.is_empty() {
                spans.push(Span::styled(std::mem::take(&mut text), previous_style));
            }
            previous_style = style;
            text.push(ch);
        }
        if !text.is_empty() {
            spans.push(Span::styled(text, previous_style));
        }
        lines.push(Line::from(spans));
    }

    if !found_cursor {
        cursor_line = wrapped_segments.len().saturating_sub(1);
        cursor_col = wrapped_segments
            .last()
            .map(|segment| segment.display_width)
            .unwrap_or(0);
    }

    (lines, cursor_line, cursor_col)
}

/// Ghost text for the live voice transcript: italic and dim while
/// recording, accent colored while the final pass runs.
#[path = "ui_input/voice_preview.rs"]
mod voice_preview;
use voice_preview::{truncate_cells, voice_ghost, voice_waveform_line};

fn send_mode_indicator(app: &dyn TuiState) -> (&'static str, Color) {
    let mode = composer_mode(app.input(), app.is_remote_mode());
    if mode.is_shell() {
        ("$", shell_mode_color())
    } else if app.next_prompt_new_session_armed() {
        ("↗", rgb(120, 200, 255))
    } else if app.queue_mode() {
        ("⏳", queued_color())
    } else if let Some(ref conn) = app.connection_type() {
        let lower = conn.to_lowercase();
        if lower.contains("websocket") {
            ("󰌘", rgb(100, 200, 180))
        } else if lower.contains("subprocess") || lower.contains("cli") {
            ("󰆍", rgb(180, 160, 220))
        } else {
            ("󰖟", rgb(140, 180, 255))
        }
    } else {
        ("", asap_color())
    }
}

fn draw_send_mode_indicator(frame: &mut Frame, app: &dyn TuiState, area: Rect) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let indicator_area = Rect {
        x: area.x,
        y: area.y + area.height.saturating_sub(1),
        width: area.width,
        height: 1,
    };

    let (icon, color) = send_mode_indicator(app);
    if !icon.is_empty() {
        let line = Line::from(Span::styled(icon, Style::default().fg(color)));
        let paragraph = Paragraph::new(line).alignment(Alignment::Right);
        frame.render_widget(paragraph, indicator_area);
    }
}

#[derive(Clone, Copy)]
enum QueuedMsgType {
    Pending,
    Interleave,
    Queued,
}

/// The usable text width of one composer row, i.e. the width used by
/// `wrap_input_segments` when the composer is rendered into `area_width`.
/// Returns `None` when there is no room for text.
pub(crate) fn composer_line_width(
    app: &dyn TuiState,
    area_width: u16,
    next_prompt: usize,
) -> Option<usize> {
    let prompt_len = input_prompt_len(app, next_prompt);
    let reserved = send_mode_reserved_width(app);
    let width = (area_width as usize).saturating_sub(prompt_len + reserved);
    (width > 0).then_some(width)
}

/// Move the cursor one *visual* (wrapped) row up (`delta = -1`) or down
/// (`delta = 1`) within the composer, keeping the display column.
///
/// Returns the new byte offset, or `None` when the cursor is already on the
/// first/last visual row (so callers can fall through to prompt history).
pub(crate) fn visual_line_move(
    input: &str,
    cursor_pos: usize,
    line_width: usize,
    delta: isize,
) -> Option<usize> {
    use unicode_width::UnicodeWidthChar;

    if line_width == 0 {
        return None;
    }
    let cursor_char_pos = crate::tui::core::byte_offset_to_char_index(input, cursor_pos);
    let segments = wrap_input_segments(input, line_width);
    if segments.len() < 2 {
        return None;
    }
    let current = segments
        .iter()
        .position(|s| cursor_char_pos >= s.start_char && cursor_char_pos <= s.end_char)?;
    let target_idx = current.checked_add_signed(delta)?;
    let target = segments.get(target_idx)?;
    let col = cursor_col_for_segment(&segments[current], cursor_char_pos);

    // Walk the target row to the same display column.
    let mut display = 0usize;
    let mut chars_in = 0usize;
    for ch in target.text.chars() {
        if display >= col {
            break;
        }
        display += ch.width().unwrap_or(0);
        chars_in += 1;
    }
    Some(crate::tui::core::char_index_to_byte_offset(
        input,
        target.start_char + chars_in,
    ))
}
