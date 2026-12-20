//! OSC 7501 status reports for herdr-core (HC).
//!
//! herdr-core has no report verb. A program inside an HC terminal tells the
//! core what it is doing by printing an OSC 7501 record on its own output:
//!
//! ```text
//! ESC ] 7 5 0 1 ; f i e l d s ESC \
//! ```
//!
//! `fields` is a `:`-separated list. The first field is `state=`, one of
//! `idle`, `working`, `done`, `blocked`, `error`, or `clear`. Optional fields
//! are `id=`, `kind=`, `progress=`, `app=`, `title=` and `msg=`. `title` and
//! `msg` are base64 because a record may not contain raw control bytes; the
//! core decodes them. A record with no `id` replaces the terminal's root
//! status, and a record carrying an `id` is kept as a child record under it.
//!
//! This crate does not implement the wire format: the single canonical,
//! hardened encoder lives in [`jcode_hc_reporter::osc`] (bounded `id`/`app`
//! fields, allowlist sanitization that strips Unicode format characters, and a
//! validated `emit`). Everything here is a re-export so existing herdr callers
//! keep compiling against `crate::osc::*`, plus [`write_record`], which herdr
//! exposes to callers that already know they are inside HC and skip the
//! environment probe.

pub use jcode_hc_reporter::osc::{
    HC_TERMINAL_ID, HcKind, HcState, Record, active, clear, emit, encode,
};

/// Write one record without consulting the environment. Used by callers that
/// already know the runtime, and by tests.
///
/// This is herdr's own entry point: it writes exactly the bytes it is given
/// (callers pass the output of [`encode`] or [`clear`]) and returns `false`
/// only when stdout rejects the write. The validated, environment-gated path
/// is [`emit`], which delegates to the canonical encoder.
pub fn write_record(document: &str) -> bool {
    use std::io::Write;
    let mut stdout = std::io::stdout().lock();
    if stdout.write_all(document.as_bytes()).is_err() {
        return false;
    }
    stdout.flush().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // These assert that the re-exported canonical encoder is reachable and
    // still produces the herdr wire format. Exhaustive encoder tests live with
    // the implementation in `jcode_hc_reporter::osc`.

    #[test]
    fn reexported_encoder_keeps_the_wire_format() {
        assert_eq!(
            encode(HcState::Working, Some("t7/worker"), &Record::new()),
            "\u{1b}]7501;state=working:id=t7/worker\u{1b}\\"
        );
        assert_eq!(clear(None), "\u{1b}]7501;state=clear\u{1b}\\");
    }
}
