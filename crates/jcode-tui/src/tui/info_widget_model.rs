//! Runtime widget: the detail layer behind the status line's model segment.
//!
//! The overscroll status line owns the identity facts: model, reasoning
//! effort, provider, auth method, directory, and branch. This widget never
//! repeats those. It shows only the runtime facts the line has no room for:
//! the OpenAI service tier, the upstream route, the transport, live
//! throughput, and which session/swarm this is.

use super::InfoWidgetData;
use super::frame::{self, Framed};
<<<<<<< HEAD
use super::text::truncate_smart;
||||||| 752df77d3
use super::text::{truncate_chars, truncate_smart};
use super::{AuthMethod, InfoWidgetData};
=======
>>>>>>> origin/feat/desktop-canvas-journal
use crate::tui::color_support::rgb;
use ratatui::prelude::*;

/// Content rows the Runtime widget renders, mirroring [`render_model_widget`].
<<<<<<< HEAD
pub(super) fn runtime_height(data: &InfoWidgetData) -> u16 {
    runtime_rows(data).len() as u16
||||||| 752df77d3
pub(super) fn render_model_widget(data: &InfoWidgetData, inner: Rect) -> Vec<Line<'static>> {
    let Some(model) = &data.model else {
        return Vec::new();
    };

    let mut lines: Vec<Line> = Vec::new();

    let short_name = crate::tui::session_facts::pretty_model(model);
    let max_len = inner.width.saturating_sub(2) as usize;

    let mut spans = vec![
        Span::styled("⚡ ", Style::default().fg(rgb(140, 180, 255))),
        Span::styled(
            truncate_smart(&short_name, max_len.saturating_sub(2)),
            Style::default().fg(rgb(255, 150, 200)).bold(),
        ),
    ];

    append_model_runtime_metadata(&mut spans, data);

    lines.push(Line::from(spans));

    if data.session_count.is_some() || data.session_name.is_some() {
        let mut parts = Vec::new();

        if let Some(sessions) = data.session_count {
            parts.push(format!(
                "{} session{}",
                sessions,
                if sessions == 1 { "" } else { "s" }
            ));
        }

        if let Some(name) = data.session_name.as_deref()
            && !name.trim().is_empty()
        {
            parts.push(name.to_string());
        }

        if !parts.is_empty() {
            let detail = truncate_smart(&parts.join(" · "), max_len.saturating_sub(2));
            lines.push(Line::from(vec![Span::styled(
                detail,
                Style::default().fg(rgb(140, 140, 150)),
            )]));
        }
    }

    // Current working directory.
    if let Some(dir) = data
        .working_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let display = home_relative_dir(dir);
        let mut dir_spans = vec![
            Span::styled(" ", Style::default().fg(rgb(140, 180, 255))),
            Span::styled(
                truncate_smart(&display, max_len.saturating_sub(2)),
                Style::default().fg(rgb(140, 140, 150)),
            ),
        ];
        if let Some(branch) = data
            .git_info
            .as_ref()
            .map(|g| g.branch.trim())
            .filter(|b| !b.is_empty())
        {
            dir_spans.push(Span::styled(
                format!("  {}", truncate_chars(branch, 24)),
                Style::default().fg(rgb(150, 170, 140)),
            ));
        }
        lines.push(Line::from(dir_spans));
    }

    if let Some(provider) = data
        .provider_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let mut provider_spans = vec![
            Span::styled("☁ ", Style::default().fg(rgb(140, 180, 255))),
            Span::styled(
                provider.to_lowercase(),
                Style::default().fg(rgb(140, 180, 255)),
            ),
        ];
        if let Some(upstream) = data.upstream_provider.as_deref().map(str::trim)
            && !upstream.is_empty()
        {
            provider_spans.push(Span::styled(
                " -> ",
                Style::default().fg(rgb(100, 100, 110)),
            ));
            provider_spans.push(Span::styled(
                upstream.to_string(),
                Style::default().fg(rgb(220, 190, 120)),
            ));
        }
        lines.push(Line::from(provider_spans));
    }

    if let Some(connection) = data
        .connection_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        lines.push(Line::from(vec![
            Span::styled("↔ ", Style::default().fg(rgb(140, 180, 255))),
            Span::styled(
                connection.to_lowercase(),
                Style::default().fg(rgb(140, 180, 255)),
            ),
        ]));
    }

    if data.auth_method != AuthMethod::Unknown {
        let (icon, label, color) = match data.auth_method {
            AuthMethod::ApiKey => ("🔑", "API Key", rgb(180, 180, 190)),
            AuthMethod::AnthropicOAuth => ("🔐", "OAuth", rgb(255, 160, 100)),
            AuthMethod::AnthropicApiKey => ("🔑", "API Key", rgb(180, 180, 190)),
            AuthMethod::OpenAIOAuth => ("🔐", "OAuth", rgb(100, 200, 180)),
            AuthMethod::OpenAIApiKey => ("🔑", "API Key", rgb(180, 180, 190)),
            AuthMethod::OpenRouterApiKey => ("🔑", "API Key", rgb(140, 180, 255)),
            AuthMethod::OpenCodeApiKey => ("🔑", "API Key", rgb(140, 180, 255)),
            AuthMethod::CopilotOAuth => ("🔐", "OAuth", rgb(110, 200, 140)),
            AuthMethod::GeminiOAuth => ("🔐", "OAuth", rgb(120, 190, 255)),
            AuthMethod::Unknown => unreachable!(),
        };

        if let Some(ref upstream) = data.upstream_provider {
            lines.push(Line::from(vec![
                Span::styled(format!("{} ", icon), Style::default().fg(color)),
                Span::styled(label, Style::default().fg(rgb(140, 140, 150))),
                Span::styled(" via ", Style::default().fg(rgb(100, 100, 110))),
                Span::styled(upstream.clone(), Style::default().fg(rgb(200, 180, 100))),
            ]));
        } else {
            lines.push(Line::from(vec![
                Span::styled(format!("{} ", icon), Style::default().fg(color)),
                Span::styled(label, Style::default().fg(rgb(140, 140, 150))),
            ]));
        }
    }

    if let Some(tps) = data.tokens_per_second
        && tps.is_finite()
        && tps > 0.1
    {
        lines.push(Line::from(vec![
            Span::styled("⏱ ", Style::default().fg(rgb(140, 180, 255))),
            Span::styled(
                format!("{:.1} t/s", tps),
                Style::default().fg(rgb(140, 140, 150)),
            ),
        ]));
    }

    lines
=======
#[cfg(test)]
pub(super) fn runtime_height(data: &InfoWidgetData) -> u16 {
    runtime_frame_rows(data).0.len() as u16
>>>>>>> origin/feat/desktop-canvas-journal
}

<<<<<<< HEAD
pub(super) fn runtime_has_data(data: &InfoWidgetData) -> bool {
    !runtime_rows(data).is_empty()
}

/// Border layout: ` Runtime ` top-left, live throughput bottom-right (it is
/// the one value that changes every turn), the rest as icon rows.
pub(super) fn render_model_widget(data: &InfoWidgetData, inner: Rect) -> Framed {
    let max_len = inner.width as usize;
    let tps = throughput(data);
    let lines: Vec<Line<'static>> = runtime_rows(data)
        .into_iter()
        .filter(|row| tps.is_none() || row.icon != TPS_ICON)
        .map(|row| row.into_line(max_len))
        .collect();
    let mut framed = Framed::body(lines).title(frame::label("Runtime"));
    if let Some(tps) = tps {
        framed = framed.footer_right(Line::from(vec![
            Span::styled(
                format!("{TPS_ICON} "),
                Style::default().fg(rgb(140, 180, 255)),
            ),
            frame::dim(format!("{tps:.0} tok/s")),
        ]));
    }
    framed
||||||| 752df77d3
=======
/// Content rows in the unframed overview, which retains every runtime fact.
pub(super) fn overview_runtime_height(data: &InfoWidgetData) -> u16 {
    runtime_rows(data).len() as u16
}

pub(super) fn runtime_has_data(data: &InfoWidgetData) -> bool {
    !runtime_rows(data).is_empty()
}

/// Keep a distinct runtime fact on the border without duplicating body facts.
pub(super) fn render_model_widget(data: &InfoWidgetData, inner: Rect) -> Framed {
    let max_len = inner.width as usize;
    let (rows, footer) = runtime_frame_rows(data);
    let lines = rows.into_iter().map(|row| row.into_line(max_len)).collect();
    Framed::body(lines)
        .title(frame::label("Runtime"))
        .footer_right(footer.into_line(max_len))
>>>>>>> origin/feat/desktop-canvas-journal
}

/// Overview section: every runtime fact as a row, no border.
pub(super) fn render_model_info(data: &InfoWidgetData, inner: Rect) -> Vec<Line<'static>> {
    let max_len = inner.width.saturating_sub(2) as usize;
    runtime_rows(data)
        .into_iter()
        .map(|row| row.into_line(max_len))
        .collect()
}

const TPS_ICON: &str = "⏱";

<<<<<<< HEAD
/// Throughput worth showing on the border, only when another row keeps the
/// body non-empty (a lone tok/s row stays in the body).
fn throughput(data: &InfoWidgetData) -> Option<f32> {
    let tps = data
        .tokens_per_second
        .filter(|t| t.is_finite() && *t > 0.1)?;
    (runtime_rows(data).len() > 1).then_some(tps)
}

struct RuntimeRow {
    icon: &'static str,
    icon_color: Color,
    text: String,
    text_color: Color,
}

impl RuntimeRow {
    fn into_line(self, max_len: usize) -> Line<'static> {
        Line::from(vec![
            Span::styled(
                format!("{} ", self.icon),
                Style::default().fg(self.icon_color),
            ),
            Span::styled(
                truncate_smart(&self.text, max_len.saturating_sub(2)),
                Style::default().fg(self.text_color),
            ),
        ])
||||||| 752df77d3

    let mut spans = vec![Span::styled(
        if short_name.chars().count() > max_len {
            format!(
                "{}...",
                truncate_chars(&short_name, max_len.saturating_sub(3))
            )
        } else {
            short_name
        },
        Style::default().fg(rgb(180, 180, 190)).bold(),
    )];

    append_model_runtime_metadata(&mut spans, data);

    if let Some(mode) = &data.native_compaction_mode {
        let label = if let Some(tokens) = data.native_compaction_threshold_tokens {
            format!("native {} @ {}k", mode, tokens / 1000)
        } else {
            format!("native {}", mode)
        };
        spans.push(Span::styled(" ", Style::default()));
        spans.push(Span::styled(label, Style::default().fg(rgb(120, 210, 230))));
    }

    let mut lines = vec![Line::from(spans)];

    let has_provider = data
        .provider_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_some();
    let has_auth = data.auth_method != AuthMethod::Unknown;

    if has_provider || has_auth {
        let mut detail_spans: Vec<Span> = Vec::new();

        if let Some(provider) = data
            .provider_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            detail_spans.push(Span::styled(
                provider.to_lowercase(),
                Style::default().fg(rgb(140, 180, 255)),
            ));
        }

        if has_auth {
            let (icon, label, _color) = match data.auth_method {
                AuthMethod::ApiKey => ("🔑", "API Key", rgb(180, 180, 190)),
                AuthMethod::AnthropicOAuth => ("🔐", "OAuth", rgb(255, 160, 100)),
                AuthMethod::AnthropicApiKey => ("🔑", "API Key", rgb(180, 180, 190)),
                AuthMethod::OpenAIOAuth => ("🔐", "OAuth", rgb(100, 200, 180)),
                AuthMethod::OpenAIApiKey => ("🔑", "API Key", rgb(180, 180, 190)),
                AuthMethod::OpenRouterApiKey => ("🔑", "API Key", rgb(140, 180, 255)),
                AuthMethod::OpenCodeApiKey => ("🔑", "API Key", rgb(140, 180, 255)),
                AuthMethod::CopilotOAuth => ("🔐", "OAuth", rgb(110, 200, 140)),
                AuthMethod::GeminiOAuth => ("🔐", "OAuth", rgb(120, 190, 255)),
                AuthMethod::Unknown => unreachable!(),
            };
            if !detail_spans.is_empty() {
                detail_spans.push(Span::styled(" · ", Style::default().fg(rgb(80, 80, 90))));
            }
            detail_spans.push(Span::styled(
                format!("{} {}", icon, label),
                Style::default().fg(rgb(140, 140, 150)),
            ));
        }

        if !detail_spans.is_empty() {
            lines.push(Line::from(detail_spans));
        }
    }

    if data.session_count.is_some() || data.session_name.is_some() {
        let mut parts = Vec::new();

        if let Some(sessions) = data.session_count {
            parts.push(format!(
                "{} session{}",
                sessions,
                if sessions == 1 { "" } else { "s" }
            ));
        }

        if let Some(name) = data.session_name.as_deref()
            && !name.trim().is_empty()
        {
            parts.push(name.to_string());
        }

        if !parts.is_empty() {
            let detail = truncate_smart(&parts.join(" · "), max_len.saturating_sub(2));
            lines.push(Line::from(vec![Span::styled(
                detail,
                Style::default().fg(rgb(140, 140, 150)),
            )]));
        }
    }

    lines
}

#[allow(dead_code)] // Retained for status-bar model rendering; currently unused after a layout change.
pub(crate) fn shorten_model_name(model: &str) -> String {
    if model.contains("claude") {
        if model.contains("opus-4-5") || model.contains("opus-4.5") {
            return "opus-4.5".to_string();
        }
        if model.contains("sonnet-4") {
            return "sonnet-4".to_string();
        }
        if model.contains("sonnet-3-5") || model.contains("sonnet-3.5") {
            return "sonnet-3.5".to_string();
        }
        if model.contains("haiku") {
            return "haiku".to_string();
        }
        if let Some(idx) = model.find("claude-") {
            let rest = &model[idx + 7..];
            if let Some(end) = rest.find('-') {
                return rest[..end].to_string();
            }
        }
    }

    if model.contains("gpt")
        && let Some(start) = model.find("gpt-")
    {
        let rest = &model[start..];
        let parts: Vec<&str> = rest.splitn(3, '-').collect();
        if parts.len() >= 2 {
            return format!("{}-{}", parts[0], parts[1]);
        }
    }

    if model.len() > 15 {
        format!("{}…", crate::util::truncate_str(model, 14))
    } else {
        model.to_string()
=======
/// Only move a fact when another nonempty fact remains, never a startup spacer.
/// The overview still uses the complete, unchanged runtime row list.
fn runtime_frame_rows(data: &InfoWidgetData) -> (Vec<RuntimeRow>, RuntimeRow) {
    let mut rows = runtime_rows(data);
    if rows.iter().filter(|row| !row.text.is_empty()).count() > 1 {
        let index = [TPS_ICON, "↔", "⚡", "◆", "☁"]
            .iter()
            .find_map(|icon| rows.iter().position(|row| row.icon == *icon));
        if let Some(index) = index {
            let footer = rows.remove(index);
            return (rows, footer);
        }
    }
    let has_tps = rows.iter().any(|row| row.icon == TPS_ICON);
    let footer = RuntimeRow {
        icon: if has_tps { "↔" } else { TPS_ICON },
        icon_color: rgb(140, 180, 255),
        text: if has_tps {
            "transport n/a".into()
        } else if data.startup_runtime_pending {
            "tok/s pending".into()
        } else {
            "tok/s n/a".into()
        },
        text_color: rgb(140, 140, 150),
    };
    (rows, footer)
}

struct RuntimeRow {
    icon: &'static str,
    icon_color: Color,
    text: String,
    text_color: Color,
}

impl RuntimeRow {
    fn into_line(self, max_len: usize) -> Line<'static> {
        let line = if self.icon.is_empty() {
            Line::from(Span::styled(
                self.text,
                Style::default().fg(self.text_color),
            ))
        } else {
            Line::from(vec![
                Span::styled(
                    format!("{} ", self.icon),
                    Style::default().fg(self.icon_color),
                ),
                Span::styled(self.text, Style::default().fg(self.text_color)),
            ])
        };
        jcode_tui_render::truncate_line_with_ellipsis_to_width(&line, max_len)
>>>>>>> origin/feat/desktop-canvas-journal
    }
}

fn runtime_rows(data: &InfoWidgetData) -> Vec<RuntimeRow> {
    let accent = rgb(140, 180, 255);
    let muted = rgb(140, 140, 150);
    let mut rows = Vec::new();

    let is_openai = data
        .provider_name
        .as_deref()
        .is_some_and(|provider| provider.trim().to_ascii_lowercase().starts_with("openai"));
    if is_openai && let Some(tier) = data.service_tier.as_deref().and_then(short_service_tier) {
        rows.push(RuntimeRow {
            icon: "⚡",
            icon_color: rgb(200, 140, 255),
<<<<<<< HEAD
            text: format!("{tier} tier"),
||||||| 752df77d3
        spans.push(Span::styled(" ", Style::default()));
        spans.push(Span::styled(
            format!("[{tier}]"),
            Style::default().fg(rgb(200, 140, 255)).bold(),
        ));
=======
            text: if tier.contains(" ← ") || tier.ends_with(" ?") {
                tier.to_string()
            } else {
                format!("{tier} tier")
            },
>>>>>>> origin/feat/desktop-canvas-journal
            text_color: rgb(200, 140, 255),
        });
    }

    if let Some(upstream) = non_empty(data.upstream_provider.as_deref()) {
        rows.push(RuntimeRow {
            icon: "☁",
            icon_color: accent,
            text: format!("via {upstream}"),
            text_color: rgb(220, 190, 120),
        });
    }

    if let Some(connection) = non_empty(data.connection_type.as_deref()) {
        rows.push(RuntimeRow {
            icon: "↔",
            icon_color: accent,
            text: connection.to_lowercase(),
            text_color: muted,
        });
    }

    if let Some(tps) = data.tokens_per_second
        && tps.is_finite()
        && tps > 0.1
    {
        rows.push(RuntimeRow {
            icon: TPS_ICON,
            icon_color: accent,
            text: format!("{tps:.0} tok/s"),
            text_color: muted,
        });
    }

    let mut session_parts = Vec::new();
    if let Some(name) = non_empty(data.session_name.as_deref()) {
        session_parts.push(name.to_string());
    }
    if let Some(sessions) = data.session_count.filter(|n| *n > 1) {
        session_parts.push(format!("{sessions} sessions"));
    }
    if !session_parts.is_empty() {
        rows.push(RuntimeRow {
            icon: "◆",
            icon_color: accent,
            text: session_parts.join(" · "),
            text_color: muted,
        });
    }

<<<<<<< HEAD
||||||| 752df77d3
=======
    // The initial remote snapshot normally supplies the tier and session rows.
    // Keep two transient slots so applying it does not push Changes down. Never
    // guess either value, and never retain slots after the owner clears pending.
    if data.startup_runtime_pending {
        while rows.len() < 2 {
            rows.push(RuntimeRow {
                icon: "",
                icon_color: muted,
                text: if rows.is_empty() {
                    "Loading…".into()
                } else {
                    String::new()
                },
                text_color: muted,
            });
        }
    }

>>>>>>> origin/feat/desktop-canvas-journal
    rows
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

fn short_service_tier(service_tier: &str) -> Option<&str> {
    let service_tier = service_tier.trim();
    if service_tier.is_empty() || service_tier == "off" || service_tier == "default" {
        return None;
    }
    Some(match service_tier {
        "priority" => "fast",
        "ultrafast" => "ultrafast",
        "flex" => "flex",
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::info_widget::{AuthMethod, InfoWidgetData};

    fn data() -> InfoWidgetData {
        InfoWidgetData {
            model: Some("gpt-5-codex".to_string()),
            reasoning_effort: Some("high".to_string()),
            service_tier: Some("priority".to_string()),
            provider_name: Some("openai".to_string()),
            auth_method: AuthMethod::OpenAIOAuth,
            working_dir: Some("/home/me/jcode".to_string()),
            ..Default::default()
        }
    }

    fn text(lines: Vec<Line<'static>>) -> String {
        lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn runtime_widget_never_repeats_status_line_identity() {
        let mut d = data();
        d.connection_type = Some("websocket".to_string());
        d.tokens_per_second = Some(61.7);
        let out = text(render_model_widget(&d, Rect::new(0, 0, 30, 8)).all_lines());
        for owned in ["GPT", "codex", "high", "(hi)", "openai", "OAuth", "jcode"] {
            assert!(
                !out.contains(owned),
                "{owned:?} belongs to the status line: {out}"
            );
        }
        assert!(out.contains("fast tier"), "{out}");
        assert!(out.contains("websocket"), "{out}");
        assert!(out.contains("62 tok/s"), "{out}");
    }

    #[test]
<<<<<<< HEAD
||||||| 752df77d3
=======
    fn compact_tier_reports_keep_reported_tier_visible() {
        let mut d = data();
        for status in ["default ← Ultrafast", "Ultrafast ?"] {
            d.service_tier = Some(status.into());
            let out = text(render_model_info(&d, Rect::new(0, 0, 34, 8)));
            assert!(out.contains(status), "{out}");
            assert!(!out.contains(" tier"), "{out}");
            let framed = text(render_model_widget(&d, Rect::new(0, 0, 38, 8)).all_lines());
            assert!(framed.contains(status), "{framed}");
            for width in [18, 24, 34] {
                let lines = render_model_info(&d, Rect::new(0, 0, width, 8));
                for line in &lines {
                    assert!(line.width() <= width as usize, "{line:?}");
                }
                if status.starts_with("default") {
                    assert!(text(lines).contains("default"));
                }
            }
        }
    }

    #[test]
>>>>>>> origin/feat/desktop-canvas-journal
    fn service_tier_only_for_openai() {
        let mut d = data();
        d.provider_name = Some("deepseek".to_string());
        assert!(
            !text(render_model_widget(&d, Rect::new(0, 0, 30, 8)).all_lines()).contains("tier")
        );
        for tier in [None, Some("off"), Some("default")] {
            let mut d = data();
            d.service_tier = tier.map(str::to_string);
            assert!(!runtime_has_data(&d), "tier {tier:?}");
        }
    }

    #[test]
    fn identity_only_session_has_no_runtime_widget() {
        let mut d = data();
        d.service_tier = None;
        assert!(!runtime_has_data(&d));
        assert_eq!(runtime_height(&d), 0);
    }

    #[test]
<<<<<<< HEAD
||||||| 752df77d3
        assert!(!first_line_text(render_model_widget(&data, rect)).contains("[fast]"));
        assert!(!first_line_text(render_model_info(&data, rect)).contains("[fast]"));
=======
    fn footer_moves_facts_once_and_preserves_overview() {
        for (connection, tps, session, expected) in [
            (Some("websocket"), None, None, "websocket"),
            (None, None, Some("sauropod"), "fast tier"),
            (Some("websocket"), Some(61.7), Some("sauropod"), "62 tok/s"),
        ] {
            let mut d = data();
            d.connection_type = connection.map(str::to_string);
            d.tokens_per_second = tps;
            d.session_name = session.map(str::to_string);
            let overview = text(render_model_info(&d, Rect::new(0, 0, 80, 8)));
            let (rows, footer) = runtime_frame_rows(&d);
            assert_eq!(footer.text, expected);
            assert!(!rows.is_empty());
            assert!(rows.iter().all(|row| row.text != expected));
            let framed = render_model_widget(&d, Rect::new(0, 0, 80, 8));
            assert_eq!(framed.lines.len() as u16, runtime_height(&d));
            assert_eq!(text(framed.all_lines()).matches(expected).count(), 1);
            assert_eq!(overview.matches(expected).count(), 1);
        }
    }

    #[test]
    fn single_facts_keep_body_and_use_distinct_unavailable_metric() {
        for icon in ["⚡", "↔", "☁", "◆", TPS_ICON] {
            let mut d = data();
            d.service_tier = (icon == "⚡").then(|| "priority".into());
            d.connection_type = (icon == "↔").then(|| "websocket".into());
            d.upstream_provider = (icon == "☁").then(|| "fireworks".into());
            d.session_name = (icon == "◆").then(|| "sauropod".into());
            d.tokens_per_second = (icon == TPS_ICON).then_some(61.7);
            let (rows, footer) = runtime_frame_rows(&d);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].icon, icon);
            assert_ne!(footer.icon, icon);
            assert!(footer.text.ends_with("n/a"));
            assert_eq!(runtime_height(&d), 1);
        }
    }

    #[test]
    fn startup_slots_keep_height_and_report_pending_throughput() {
        for tier in [None, Some("priority")] {
            let mut d = data();
            d.service_tier = tier.map(str::to_string);
            d.startup_runtime_pending = true;
            let (rows, footer) = runtime_frame_rows(&d);
            assert_eq!(rows.len(), 2);
            assert_eq!(runtime_height(&d), 2);
            assert_eq!(footer.text, "tok/s pending");
            assert!(rows.iter().all(|row| row.text != footer.text));
        }
    }

    #[test]
    fn invalid_throughput_is_unavailable_not_a_live_metric() {
        for tps in [0.0, 0.1, -1.0, f32::NAN, f32::INFINITY] {
            let mut d = data();
            d.tokens_per_second = Some(tps);
            let (rows, footer) = runtime_frame_rows(&d);
            assert_eq!(rows.len(), 1);
            assert_eq!(footer.text, "tok/s n/a");
        }
    }

    #[test]
    fn overview_height_counts_all_facts_including_moved_footer() {
        let mut d = data();
        d.connection_type = Some("websocket".into());
        d.tokens_per_second = Some(61.7);
        d.session_name = Some("sauropod".into());
        let overview = render_model_info(&d, Rect::new(0, 0, 80, 8));
        assert_eq!(overview.len() as u16, overview_runtime_height(&d));
        assert_eq!(overview_runtime_height(&d), runtime_height(&d) + 1);
        d.startup_runtime_pending = true;
        d.service_tier = None;
        d.connection_type = None;
        d.tokens_per_second = None;
        d.session_name = None;
        assert_eq!(
            render_model_info(&d, Rect::new(0, 0, 80, 8)).len() as u16,
            overview_runtime_height(&d)
        );
        assert_eq!(overview_runtime_height(&d), 2);
    }

    #[test]
>>>>>>> origin/feat/desktop-canvas-journal
    fn height_matches_rendered_rows() {
        let mut d = data();
        d.upstream_provider = Some("fireworks".to_string());
        d.session_name = Some("sauropod".to_string());
        d.session_count = Some(3);
        let framed = render_model_widget(&d, Rect::new(0, 0, 30, 8));
        assert_eq!(framed.lines.len() as u16, runtime_height(&d));
        assert!(text(framed.all_lines()).contains("sauropod · 3 sessions"));
    }
}
