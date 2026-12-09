//! Native chat view data extraction from session journals.
//!
//! The GPUI client renders `NativeChatView` directly. This module performs the
//! portable part: read `.journal.jsonl` records, skip malformed lines, and
//! surface the major asks in rank order.

use serde_json::Value;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

const MAX_LINE_BYTES: usize = 2 * 1024 * 1024;
const MAX_ASK_CHARS: usize = 400;

/// A major ask surfaced from the active chat, absorbed chats, pastes, markdown
/// or attached documents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MajorAsk {
    pub text: String,
    pub source: AskSource,
    pub score: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskSource {
    Journal,
    Snapshot,
    Attachment,
}

/// Bounded, read-only native view over a session journal.
#[derive(Clone, Debug)]
pub struct NativeChatView {
    session_id: String,
    journal_path: PathBuf,
    asks: Vec<MajorAsk>,
    records_read: usize,
    records_skipped: usize,
}

impl NativeChatView {
    /// Read a journal. A missing journal returns an empty view; malformed lines
    /// are counted and skipped instead of failing the whole chat view.
    pub fn load(session_id: impl Into<String>, journal_path: impl AsRef<Path>) -> io::Result<Self> {
        let mut view = Self {
            session_id: session_id.into(),
            journal_path: journal_path.as_ref().to_path_buf(),
            asks: Vec::new(),
            records_read: 0,
            records_skipped: 0,
        };

        let bytes = match fs::read(view.journal_path.as_path()) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(view),
            Err(error) => return Err(error),
        };

        for line in bytes.split(|byte| *byte == b'\n') {
            if line.len() > MAX_LINE_BYTES {
                view.records_skipped += 1;
                continue;
            }
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            match serde_json::from_slice::<Value>(line) {
                Ok(value) => {
                    view.records_read += 1;
                    view.add_record(value, AskSource::Journal);
                }
                Err(_) => view.records_skipped += 1,
            }
        }

        view.asks
            .sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.text.cmp(&b.text)));
        Ok(view)
    }

    /// Add a session snapshot or attached document. This is how absorbed
    /// chats, large pastes, markdown and zip/document previews enter the same
    /// ask list without screen scraping.
    pub fn add_text(&mut self, text: &str, source: AskSource) {
        let value = serde_json::json!({ "text": text });
        self.add_record(value, source);
        self.asks
            .sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.text.cmp(&b.text)));
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn journal_path(&self) -> &Path {
        &self.journal_path
    }

    pub fn asks(&self) -> &[MajorAsk] {
        &self.asks
    }

    pub fn records_read(&self) -> usize {
        self.records_read
    }

    pub fn records_skipped(&self) -> usize {
        self.records_skipped
    }

    fn add_record(&mut self, value: Value, default_source: AskSource) {
        let mut seen = HashSet::new();
        let mut texts = Vec::new();
        collect_text(&value, &mut texts, 0);

        for text in texts {
            let text = normalize_ask(&text);
            if text.is_empty() || !seen.insert(text.clone()) {
                continue;
            }
            let source = classify_source(&value, default_source);
            let score = ask_score(&text);
            if score >= 3 {
                self.asks.push(MajorAsk {
                    text,
                    source,
                    score,
                });
            }
        }
    }
}

fn collect_text(value: &Value, output: &mut Vec<String>, depth: usize) {
    if depth > 8 || output.len() >= 64 {
        return;
    }
    match value {
        Value::String(text) => output.push(text.clone()),
        Value::Array(items) => {
            for item in items {
                collect_text(item, output, depth + 1);
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                if key.eq_ignore_ascii_case("secret")
                    || key.eq_ignore_ascii_case("api_key")
                    || key.eq_ignore_ascii_case("token")
                {
                    continue;
                }
                collect_text(item, output, depth + 1);
            }
        }
        _ => {}
    }
}

fn classify_source(value: &Value, default_source: AskSource) -> AskSource {
    let marker = value.get("source").and_then(Value::as_str).unwrap_or("");
    if marker.contains("attach") || marker.contains("paste") || marker.contains("document") {
        AskSource::Attachment
    } else if marker.contains("snapshot") {
        AskSource::Snapshot
    } else {
        default_source
    }
}

fn normalize_ask(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() > MAX_ASK_CHARS {
        let cut = trimmed
            .char_indices()
            .nth(MAX_ASK_CHARS)
            .map(|(index, _)| index)
            .unwrap_or(trimmed.len());
        return format!("{}…", &trimmed[..cut]);
    }
    trimmed.to_string()
}

fn ask_score(text: &str) -> usize {
    if text.len() < 8 || text.starts_with("...") || text.starts_with("system-reminder") {
        return 0;
    }
    let lower = text.to_ascii_lowercase();
    let mut score = 1;
    for marker in [
        "please ",
        "implement ",
        "fix ",
        "write ",
        "build ",
        "research ",
        "commit ",
        "push ",
        "review ",
        "?",
        "important",
        "must ",
        "need ",
    ] {
        if lower.contains(marker) {
            score += 2;
        }
    }
    score
}
