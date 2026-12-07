//! Todo persistence plus a re-export of the shared pure policy in
//! `jcode-todo-policy`, so existing `crate::todo::*` callers are unchanged.

use crate::storage;
use anyhow::Result;
use std::path::PathBuf;

pub use jcode_todo_policy::*;

use jcode_todo_policy::store::{TodoFile, TodoReviewState, todo_file_path};

#[cfg(test)]
const TODO_LONG_SESSION_REVIEW_AFTER: chrono::Duration =
    chrono::Duration::seconds(jcode_todo_policy::store::LONG_SESSION_REVIEW_AFTER_SECS);

fn todo_state_path(session_id: &str, file: TodoFile) -> Result<PathBuf> {
    Ok(todo_file_path(&storage::jcode_dir()?, session_id, file))
}

pub fn load_todos(session_id: &str) -> Result<Vec<TodoItem>> {
    let path = todo_path(session_id)?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    storage::read_json(&path).or_else(|_| Ok(Vec::new()))
}

pub fn todos_exist(session_id: &str) -> Result<bool> {
    Ok(todo_path(session_id)?.exists())
}

/// Save a session's todos and mirror the change across any swarm lane links.
pub fn save_todos(session_id: &str, todos: &[TodoItem]) -> Result<()> {
    let todos = jcode_todo_policy::store::canonicalize_worker_todos(
        &storage::jcode_dir()?,
        session_id,
        todos,
    );
    write_todos(session_id, &todos)?;
    sync_lanes_after_save(session_id, &todos);
    Ok(())
}

/// Save without lane mirroring (used by the mirror itself).
fn write_todos(session_id: &str, todos: &[TodoItem]) -> Result<()> {
    let path = todo_path(session_id)?;
    storage::write_json_fast(&path, todos)?;
    publish_stored(session_id);
    if let Err(error) = crate::recent_session_index::refresh_todo_title(session_id) {
        crate::logging::warn(&format!(
            "Failed to refresh indexed todo title for {session_id}: {error}"
        ));
    }
    Ok(())
}

fn todo_path(session_id: &str) -> Result<PathBuf> {
    todo_state_path(session_id, TodoFile::Todos)
}

fn todo_review_path(session_id: &str) -> Result<PathBuf> {
    todo_state_path(session_id, TodoFile::ReviewState)
}

/// Record the beginning of a fresh todo cycle without exposing timing metadata
/// through the model-facing todo payload. Replacing a fully completed list with
/// new open work starts a new cycle; ordinary edits retain the original clock.
pub fn update_todo_review_cycle(
    session_id: &str,
    previous: &[TodoItem],
    incoming: &[TodoItem],
) -> Result<()> {
    if incoming.is_empty() {
        return Ok(());
    }
    let path = todo_review_path(session_id)?;
    let previous_complete = !previous.is_empty()
        && previous
            .iter()
            .all(|todo| todo.status.eq_ignore_ascii_case("completed"));
    let incoming_has_open = incoming
        .iter()
        .any(|todo| !todo.status.eq_ignore_ascii_case("completed"));
    if !path.exists() || (previous_complete && incoming_has_open) {
        storage::write_json_fast(
            &path,
            &TodoReviewState {
                cycle_started_at: chrono::Utc::now(),
                review_delivered: false,
            },
        )?;
    }
    Ok(())
}

/// Atomically decide and mark whether the one-shot long-session assessment
/// review is due. Marking before queueing prevents reloads from duplicating it.
pub fn take_long_session_review_if_due(session_id: &str) -> Result<bool> {
    let path = todo_review_path(session_id)?;
    if !path.exists() {
        return Ok(false);
    }
    let mut state: TodoReviewState = storage::read_json(&path)?;
    if !state.is_due(chrono::Utc::now()) {
        return Ok(false);
    }
    state.review_delivered = true;
    storage::write_json_fast(&path, &state)?;
    Ok(true)
}

/// Goal-level assessments live beside the todo list in a separate file so the
/// todo list format (a bare `Vec<TodoItem>` array) stays readable by every
/// existing consumer.
pub fn load_goals(session_id: &str) -> Result<Vec<TodoGoal>> {
    let path = goals_path(session_id)?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    storage::read_json(&path).or_else(|_| Ok(Vec::new()))
}

/// Summary of a session's persisted todo state for picker display and search.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SessionTodoSummary {
    pub title: Option<String>,
    pub user_intention: Option<String>,
    pub todo_statuses: Vec<String>,
}

/// Load todo state for a session once and derive its title hint, user intention,
/// and non-cancelled todo statuses.
pub fn load_session_todo_summary(session_id: &str) -> SessionTodoSummary {
    let todos = load_todos(session_id).unwrap_or_default();
    let plan = load_plan(session_id).unwrap_or_default();
    let title = derive_session_title(&todos, &plan);
    let user_intention = plan
        .user_intention
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let todo_statuses = todos
        .into_iter()
        .filter(|todo| !todo_status_is_cancelled(&todo.status))
        .map(|todo| todo.status)
        .collect();
    SessionTodoSummary {
        title,
        user_intention,
        todo_statuses,
    }
}

/// Load todo state for a session and derive its best title hint.
pub fn load_session_title(session_id: &str) -> Option<String> {
    let todos = load_todos(session_id).ok()?;
    let plan = load_plan(session_id).unwrap_or_default();
    derive_session_title(&todos, &plan)
}

pub fn save_goals(session_id: &str, goals: &[TodoGoal]) -> Result<()> {
    let path = goals_path(session_id)?;
    storage::write_json_fast(&path, goals)?;
    publish_stored(session_id);
    Ok(())
}

/// Tell client connections that this session's stored todo state changed, so
/// they push a snapshot instead of each window polling for one.
fn publish_stored(session_id: &str) {
    crate::bus::Bus::global().publish(crate::bus::BusEvent::TodoStateStored(
        session_id.to_string(),
    ));
}

fn goals_path(session_id: &str) -> Result<PathBuf> {
    todo_state_path(session_id, TodoFile::Goals)
}

/// The plan-level intent assessment lives in its own file beside the todo list
/// and per-group goals, so each format stays independently readable.
pub fn load_plan(session_id: &str) -> Result<TodoPlan> {
    let path = plan_path(session_id)?;
    if !path.exists() {
        return Ok(TodoPlan::default());
    }
    storage::read_json(&path).or_else(|_| Ok(TodoPlan::default()))
}

pub fn save_plan(session_id: &str, plan: &TodoPlan) -> Result<()> {
    let path = plan_path(session_id)?;
    storage::write_json_fast(&path, plan)?;
    publish_stored(session_id);
    if let Err(error) = crate::recent_session_index::refresh_todo_title(session_id) {
        crate::logging::warn(&format!(
            "Failed to refresh indexed todo title for {session_id}: {error}"
        ));
    }
    Ok(())
}

fn plan_path(session_id: &str) -> Result<PathBuf> {
    todo_state_path(session_id, TodoFile::Plan)
}

/// Deferred quality-check observations for the current turn.
///
/// Kept in its own file for the same reason goals and plan are: each format
/// stays independently readable. This one is turn-scoped rather than durable,
/// cleared once the digest has been delivered.
pub fn load_gate_observations(session_id: &str) -> Result<Vec<GateObservation>> {
    let path = gate_observations_path(session_id)?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    storage::read_json(&path).or_else(|_| Ok(Vec::new()))
}

pub fn save_gate_observations(session_id: &str, observations: &[GateObservation]) -> Result<()> {
    let path = gate_observations_path(session_id)?;
    storage::write_json_fast(&path, observations)
}

/// Append this write's observations, capped so a very long iterative turn
/// cannot grow the file without bound. The digest collapses repeats anyway, so
/// dropping the oldest entries past the cap costs no information the reminder
/// would have used.
pub fn append_gate_observations(session_id: &str, new: &[GateObservation]) -> Result<()> {
    if new.is_empty() {
        return Ok(());
    }
    let mut observations = load_gate_observations(session_id).unwrap_or_default();
    observations.extend(new.iter().cloned());
    if observations.len() > MAX_GATE_OBSERVATIONS {
        let excess = observations.len() - MAX_GATE_OBSERVATIONS;
        observations.drain(0..excess);
    }
    save_gate_observations(session_id, &observations)
}

pub fn clear_gate_observations(session_id: &str) -> Result<()> {
    let path = gate_observations_path(session_id)?;
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    Ok(())
}

/// Upper bound on retained observations per turn.
const MAX_GATE_OBSERVATIONS: usize = 256;

fn gate_observations_path(session_id: &str) -> Result<PathBuf> {
    todo_state_path(session_id, TodoFile::GateObservations)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intent_observation(state: Option<IntentUnderstanding>) -> GateObservation {
        GateObservation {
            kind: GateObservationKind::IntentUnderstanding,
            group: None,
            state: state.map(|state| state.as_str().to_string()),
        }
    }

    fn loop_observation(group: Option<&str>, state: Option<FeedbackLoopState>) -> GateObservation {
        GateObservation {
            kind: GateObservationKind::ClosedFeedbackLoop,
            group: group.map(str::to_string),
            state: state.map(|state| state.as_str().to_string()),
        }
    }

    #[test]
    fn gate_observations_round_trip_and_clear() {
        let _guard = crate::storage::lock_test_env();
        let previous_home = std::env::var_os("KCODE_HOME");
        let dir = crate::test_temp::tempdir().expect("tempdir");
        crate::env::set_var("KCODE_HOME", dir.path());

        let session = "gate-observation-round-trip";
        assert!(
            load_gate_observations(session)
                .expect("load empty")
                .is_empty()
        );
        append_gate_observations(
            session,
            &[intent_observation(Some(IntentUnderstanding::Partial))],
        )
        .expect("append");
        append_gate_observations(
            session,
            &[loop_observation(
                Some("perf"),
                Some(FeedbackLoopState::Strong),
            )],
        )
        .expect("append");
        let stored = load_gate_observations(session).expect("load");
        assert_eq!(stored.len(), 2);
        assert_eq!(stored[0].kind, GateObservationKind::IntentUnderstanding);
        assert_eq!(stored[1].group.as_deref(), Some("perf"));

        clear_gate_observations(session).expect("clear");
        assert!(load_gate_observations(session).expect("reload").is_empty());
        // Clearing an absent log is not an error, since the digest path clears
        // unconditionally.
        clear_gate_observations(session).expect("clear again");

        match previous_home {
            Some(value) => crate::env::set_var("KCODE_HOME", value),
            None => crate::env::remove_var("KCODE_HOME"),
        }
    }

    /// A very long turn must not grow the log without bound. Repeats collapse in
    /// the digest anyway, so dropping the oldest costs nothing it would report.
    #[test]
    fn gate_observation_log_is_capped() {
        let _guard = crate::storage::lock_test_env();
        let previous_home = std::env::var_os("KCODE_HOME");
        let dir = crate::test_temp::tempdir().expect("tempdir");
        crate::env::set_var("KCODE_HOME", dir.path());

        let session = "gate-observation-cap";
        let batch: Vec<GateObservation> = (0..MAX_GATE_OBSERVATIONS + 50)
            .map(|_| intent_observation(Some(IntentUnderstanding::Partial)))
            .collect();
        append_gate_observations(session, &batch).expect("append");
        assert_eq!(
            load_gate_observations(session).expect("load").len(),
            MAX_GATE_OBSERVATIONS
        );

        match previous_home {
            Some(value) => crate::env::set_var("KCODE_HOME", value),
            None => crate::env::remove_var("KCODE_HOME"),
        }
    }

    #[test]
    fn built_auto_poke_messages_are_detected() {
        assert!(is_auto_poke_message(&build_auto_poke_message(1)));
        assert!(is_auto_poke_message(&build_auto_poke_message(3)));
        assert!(is_auto_poke_message(
            TODO_CLOSED_FEEDBACK_LOOP_CONTINUATION_MESSAGE
        ));
        assert!(is_auto_poke_message(
            "Your alignment score is not high enough. Build a requirement inventory"
        ));
        assert!(is_auto_poke_message(
            TODO_INTENT_UNDERSTANDING_CONTINUATION_MESSAGE
        ));
        assert!(is_auto_poke_message(TODO_OWNERSHIP_CONTINUATION_MESSAGE));
        assert!(is_auto_poke_message(TODO_COMPLETION_CONTINUATION_MESSAGE));
        assert!(is_auto_poke_message(
            TODO_CONFIDENCE_SPIKE_CONTINUATION_MESSAGE
        ));
        assert!(is_auto_poke_message(
            TODO_FINAL_RESPONSE_CONTINUATION_MESSAGE
        ));
        assert_eq!(
            auto_poke_display_summary(TODO_FINAL_RESPONSE_CONTINUATION_MESSAGE),
            Some("✅ Preparing the final response...")
        );
        assert!(is_auto_poke_message("All todos are done. Todo confidence summary:"));
        assert!(is_auto_poke_message(
            "[automated todo quality review - not a user message] Before you treat this turn as finished"
        ));
    }

    #[test]
    fn quality_continuations_are_actionable_without_private_calibration() {
        for (message, category) in [
            (
                TODO_CLOSED_FEEDBACK_LOOP_CONTINUATION_MESSAGE,
                "feedback loop isn't good enough",
            ),
            (
                TODO_INTENT_UNDERSTANDING_CONTINUATION_MESSAGE,
                "understand the user's intent better",
            ),
            (TODO_OWNERSHIP_CONTINUATION_MESSAGE, "continue the work"),
            (TODO_COMPLETION_CONTINUATION_MESSAGE, "more validation"),
            (
                TODO_CONFIDENCE_SPIKE_CONTINUATION_MESSAGE,
                "confidence jump",
            ),
        ] {
            let lower = message.to_ascii_lowercase();
            assert!(lower.contains(category));
            assert!(!message.chars().any(|ch| ch.is_ascii_digit()));
            for disclosure in ["threshold", "percent", "quality gate"] {
                assert!(
                    !lower.contains(disclosure),
                    "category-only continuation disclosed {disclosure}: {message}"
                );
            }
            if category != "alignment score" {
                assert!(
                    !lower.contains("score"),
                    "category-only continuation disclosed score: {message}"
                );
            }
        }

        assert!(TODO_CLOSED_FEEDBACK_LOOP_CONTINUATION_MESSAGE.contains("Think about"));
        assert!(TODO_INTENT_UNDERSTANDING_CONTINUATION_MESSAGE.contains("Try to avoid asking"));
        for message in [
            TODO_OWNERSHIP_CONTINUATION_MESSAGE,
            TODO_COMPLETION_CONTINUATION_MESSAGE,
        ] {
            let lower = message.to_ascii_lowercase();
            for evaluator_term in ["gate", "flagged", "failed", "threshold", "confidence"] {
                assert!(
                    !lower.contains(evaluator_term),
                    "disclosed {evaluator_term}: {message}"
                );
            }
        }
        let spike = TODO_CONFIDENCE_SPIKE_CONTINUATION_MESSAGE.to_ascii_lowercase();
        for evaluator_term in ["gate", "flagged", "failed", "threshold", "score"] {
            assert!(
                !spike.contains(evaluator_term),
                "disclosed {evaluator_term}"
            );
        }
    }

    #[test]
    fn static_quality_gate_messages_stay_within_token_budget() {
        for (name, message) in [
            ("long session review", TODO_LONG_SESSION_REVIEW_MESSAGE),
            (
                "intent understanding",
                TODO_INTENT_UNDERSTANDING_CONTINUATION_MESSAGE,
            ),
            (
                "closed feedback loop",
                TODO_CLOSED_FEEDBACK_LOOP_CONTINUATION_MESSAGE,
            ),
            ("ownership", TODO_OWNERSHIP_CONTINUATION_MESSAGE),
            ("completion", TODO_COMPLETION_CONTINUATION_MESSAGE),
            (
                "confidence jump",
                TODO_CONFIDENCE_SPIKE_CONTINUATION_MESSAGE,
            ),
            ("final response", TODO_FINAL_RESPONSE_CONTINUATION_MESSAGE),
            ("turn digest", TODO_GATE_DIGEST_PREFIX),
        ] {
            assert!(
                message.starts_with("[auto] "),
                "{name} quality gate does not use the compact automation prefix: {message}"
            );
            let tokens = jcode_core::util::estimate_tokens(message);
            assert!(
                tokens <= TODO_QUALITY_GATE_MAX_APPROX_TOKENS,
                "{name} quality-gate message is about {tokens} tokens; budget is {TODO_QUALITY_GATE_MAX_APPROX_TOKENS}: {message}"
            );
        }
    }

    #[test]
    fn working_quality_gates_remind_the_model_to_update_todos() {
        for (name, message) in [
            ("long session review", TODO_LONG_SESSION_REVIEW_MESSAGE),
            (
                "intent understanding",
                TODO_INTENT_UNDERSTANDING_CONTINUATION_MESSAGE,
            ),
            (
                "closed feedback loop",
                TODO_CLOSED_FEEDBACK_LOOP_CONTINUATION_MESSAGE,
            ),
            ("ownership", TODO_OWNERSHIP_CONTINUATION_MESSAGE),
            ("completion", TODO_COMPLETION_CONTINUATION_MESSAGE),
            (
                "confidence jump",
                TODO_CONFIDENCE_SPIKE_CONTINUATION_MESSAGE,
            ),
        ] {
            assert!(
                message.to_ascii_lowercase().contains("todo"),
                "{name} quality gate does not remind the model to update the todo: {message}"
            );
        }
    }

    /// The model must be told which items it should recheck, otherwise the
    /// nudge is a guess-the-weak-spot puzzle. Scores stay private.
    #[test]
    fn completion_continuation_names_the_failing_todos() {
        let mut missing = todo("write the parser", "completed", None);
        missing.completion_confidence = None;
        let mut weak = todo("wire up the CLI flag", "completed", None);
        weak.completion_confidence = Some(ConfidenceState::Plausible);
        let mut strong = todo("rename the module", "completed", None);
        strong.completion_confidence = Some(ConfidenceState::Validated);
        let open = todo("ship it", "in_progress", None);

        let message =
            build_todo_completion_continuation_message(&[missing, weak, strong.clone(), open]);
        assert!(message.starts_with(TODO_COMPLETION_CONTINUATION_MESSAGE));
        assert!(message.contains("\"write the parser\""));
        assert!(message.contains("\"wire up the CLI flag\""));
        // Passing and unfinished todos are not what the gate is asking about.
        assert!(!message.contains("\"rename the module\""));
        assert!(!message.contains("\"ship it\""));
        for disclosure in ["70", "99", "threshold"] {
            assert!(!message.contains(disclosure), "disclosed {disclosure}");
        }

        // Only the weighted average failed: no individual item is nameable, so
        // the fallback still tells the model what to do.
        let average_only = build_todo_completion_continuation_message(&[strong]);
        assert!(average_only.starts_with(TODO_COMPLETION_CONTINUATION_MESSAGE));
        assert!(average_only.contains("Validate further:"));
        assert!(average_only.contains("rename the module"));
    }

    #[test]
    fn spike_continuation_names_the_spiked_todos() {
        let mut spiked = todo("port the tests", "completed", None);
        spiked.completion_confidence = Some(ConfidenceState::Verified);
        spiked.confidence_history = vec![ConfidenceState::Plausible, ConfidenceState::Verified];
        let mut steady = todo("update docs", "completed", None);
        steady.completion_confidence = Some(ConfidenceState::Validated);
        steady.confidence_history = vec![ConfidenceState::Plausible, ConfidenceState::Validated];

        let message = build_todo_confidence_spike_continuation_message(&[spiked, steady]);
        assert!(message.starts_with(TODO_CONFIDENCE_SPIKE_CONTINUATION_MESSAGE));
        assert!(message.contains("\"port the tests\""));
        assert!(!message.contains("\"update docs\""));
    }

    /// A 40-item plan must not turn one gate nudge into a wall of text.
    #[test]
    fn completion_continuation_caps_named_todos() {
        // Mirrors jcode-todo-policy's private GATE_NAMED_TODO_LIMIT.
        const GATE_NAMED_TODO_LIMIT: usize = 6;
        let todos: Vec<TodoItem> = (0..40)
            .map(|index| {
                let mut item = todo(&format!("task {index}"), "completed", None);
                item.completion_confidence = None;
                item
            })
            .collect();
        let message = build_todo_completion_continuation_message(&todos);
        assert!(message.contains("\"task 0\""));
        assert!(!message.contains("\"task 30\""));
        assert!(message.contains(&format!("(and {} more)", 40 - GATE_NAMED_TODO_LIMIT)));
    }

    #[test]
    fn detailed_gate_continuations_are_not_mistaken_for_user_messages() {
        let mut item = todo("do the thing", "completed", None);
        item.completion_confidence = Some(ConfidenceState::Speculative);
        item.confidence_history = vec![ConfidenceState::Speculative];
        let todos = [item];
        assert!(is_auto_poke_message(
            &build_todo_completion_continuation_message(&todos)
        ));
        assert!(is_auto_poke_message(
            &build_todo_confidence_spike_continuation_message(&todos)
        ));
    }

    /// The transcript must not replay model-facing gate instructions at the
    /// user; they get a short "we are checking" line instead.
    #[test]
    fn gate_continuations_have_short_user_facing_summaries() {
        let mut item = todo("do the thing", "completed", None);
        item.completion_confidence = Some(ConfidenceState::Speculative);
        item.confidence_history = vec![ConfidenceState::Speculative];
        let todos = [item];

        for message in [
            build_todo_completion_continuation_message(&todos),
            build_todo_confidence_spike_continuation_message(&todos),
            TODO_OWNERSHIP_CONTINUATION_MESSAGE.to_string(),
            TODO_INTENT_UNDERSTANDING_CONTINUATION_MESSAGE.to_string(),
            TODO_CLOSED_FEEDBACK_LOOP_CONTINUATION_MESSAGE.to_string(),
        ] {
            let summary = auto_poke_display_summary(&message).expect("summary");
            assert!(summary.chars().count() < 70, "too long: {summary}");
            assert!(!summary.contains("do the thing"));
            assert!(!summary.contains("completion_confidence"));
        }

        // The incomplete-todos poke is already short and its count is useful.
        assert!(auto_poke_display_summary(&build_auto_poke_message(3)).is_none());
        // Real user prompts are never rewritten.
        assert!(auto_poke_display_summary("fix the login bug").is_none());
    }

    #[test]
    fn confidence_spike_classifier_distinguishes_bulk_stamp_from_stepped_rise() {
        let mut bulk = todo("bulk", "completed", None);
        bulk.confidence = Some(ConfidenceState::Speculative);
        bulk.completion_confidence = Some(ConfidenceState::Verified);
        bulk.confidence_history = vec![ConfidenceState::Speculative, ConfidenceState::Verified];

        let mut stepped = todo("stepped", "completed", None);
        stepped.confidence = Some(ConfidenceState::Verified);
        stepped.completion_confidence = Some(ConfidenceState::Verified);
        stepped.confidence_history = vec![
            ConfidenceState::Plausible,
            ConfidenceState::Validated,
            ConfidenceState::Verified,
        ];

        let todos = [bulk, stepped];
        let spiked = spike_completed_todos(&todos);
        assert_eq!(spiked.len(), 1);
        assert_eq!(spiked[0].content, "bulk");
    }

    #[test]
    fn confidence_spike_classifier_requires_extreme_recorded_jump() {
        let mut boundary = todo("boundary", "completed", None);
        boundary.confidence = Some(ConfidenceState::Speculative);
        boundary.completion_confidence = Some(ConfidenceState::Verified);
        boundary.confidence_history = vec![ConfidenceState::Speculative, ConfidenceState::Verified];

        let mut legacy = todo("legacy", "completed", None);
        legacy.confidence = Some(ConfidenceState::Speculative);
        legacy.completion_confidence = Some(ConfidenceState::Verified);

        let todos = [boundary, legacy];
        let spiked = spike_completed_todos(&todos);
        assert_eq!(
            spiked
                .iter()
                .map(|todo| todo.content.as_str())
                .collect::<Vec<_>>(),
            vec!["boundary"]
        );
    }

    #[test]
    fn confidence_spikes_ignore_normal_validation_gains_and_stale_history() {
        use ConfidenceState::*;
        for (history, completion) in [
            (vec![Plausible, Verified], Some(Verified)),
            (vec![Speculative, Validated], Some(Validated)),
            (vec![Speculative, Validated, Verified], Some(Verified)),
            (vec![Verified], Some(Verified)),
            (vec![], Some(Verified)),
            (vec![Speculative, Verified], Some(Validated)),
            (vec![Speculative, Verified], None),
            (vec![Verified, Speculative], Some(Speculative)),
        ] {
            let mut item = todo("validated normally", "completed", None);
            item.confidence = Some(Speculative);
            item.completion_confidence = completion;
            item.confidence_history = history;
            assert!(spike_completed_todos(&[item]).is_empty());
        }
        for status in ["pending", "in_progress", "cancelled"] {
            let mut item = todo("not completed", status, None);
            item.completion_confidence = Some(Verified);
            item.confidence_history = vec![Speculative, Verified];
            assert!(spike_completed_todos(&[item]).is_empty());
        }
    }

    #[test]
    fn real_user_prompts_are_not_detected_as_pokes() {
        assert!(!is_auto_poke_message("fix the login bug"));
        assert!(!is_auto_poke_message(
            "You have 2 incomplete todos. Continue working, or update the todo tool.\n\nalso please fix the tests"
        ));
        assert!(!is_auto_poke_message(""));
    }

    #[test]
    fn final_handoff_preserves_limitations_and_legacy_transcript_classification() {
        assert!(TODO_FINAL_RESPONSE_CONTINUATION_MESSAGE.contains("limitations or blockers"));
        assert!(!TODO_FINAL_RESPONSE_CONTINUATION_MESSAGE.contains("checks passed"));
        for message in [
            TODO_FINAL_RESPONSE_CONTINUATION_MESSAGE,
            "[auto] Quality checks passed. Give the user a concise final response now.",
            "[automated follow-up - not a user message] Quality checks passed. Give the user a concise final response now.",
            "[automated follow-up - not a user message] All work and quality checks are complete. Give the user the final response now.",
        ] {
            assert!(is_auto_poke_message(message));
            assert_eq!(
                auto_poke_display_summary(message),
                Some("✅ Preparing the final response...")
            );
        }
    }
    fn todo(content: &str, status: &str, group: Option<&str>) -> TodoItem {
        TodoItem {
            content: content.to_string(),
            status: status.to_string(),
            priority: "high".to_string(),
            id: content.to_ascii_lowercase().replace(' ', "-"),
            group: group.map(str::to_string),
            lane_after: None,
            lane_owner: None,
            confidence: None,
            completion_confidence: None,
            confidence_history: Vec::new(),
            blocked_by: Vec::new(),
            requires_user_auth: None,
            waiting_reason: None,
            waiting_on: Vec::new(),
            assigned_to: None,
            stage: None,
            details: None,
        }
    }

    #[test]
    fn long_session_review_is_private_durable_and_one_shot() {
        let _guard = storage::lock_test_env();
        let previous_home = std::env::var_os("KCODE_HOME");
        let dir = crate::test_temp::tempdir().expect("tempdir");
        crate::env::set_var("KCODE_HOME", dir.path());
        let session = "long-review-one-shot";
        let todos = vec![todo("work", "in_progress", Some("ship"))];

        update_todo_review_cycle(session, &[], &todos).expect("start cycle");
        assert!(!take_long_session_review_if_due(session).expect("fresh cycle"));

        let path = todo_review_path(session).expect("review path");
        storage::write_json_fast(
            &path,
            &TodoReviewState {
                cycle_started_at: chrono::Utc::now()
                    - TODO_LONG_SESSION_REVIEW_AFTER
                    - chrono::Duration::seconds(1),
                review_delivered: false,
            },
        )
        .expect("age cycle");
        assert!(take_long_session_review_if_due(session).expect("due review"));
        assert!(!take_long_session_review_if_due(session).expect("one shot"));
        assert!(!TODO_LONG_SESSION_REVIEW_MESSAGE.contains("30"));
        assert!(
            !TODO_LONG_SESSION_REVIEW_MESSAGE
                .to_ascii_lowercase()
                .contains("threshold")
        );
        assert!(is_auto_poke_message(TODO_LONG_SESSION_REVIEW_MESSAGE));

        match previous_home {
            Some(value) => crate::env::set_var("KCODE_HOME", value),
            None => crate::env::remove_var("KCODE_HOME"),
        }
    }

    fn delivery_goal(group: Option<&str>, delivery: Option<DeliveryState>) -> TodoGoal {
        TodoGoal {
            group: group.map(str::to_string),
            delivery_state: delivery,
            autonomy: Some(Autonomy::NecessaryFollowthrough),
            iteration_maturity: Some(IterationMaturity::OutcomeReached),
            feedback_loop_relevance: Some(FeedbackLoopRelevance::Representative),
            feedback_loop_coverage: Some(FeedbackLoopCoverage::MainPaths),
            feedback_loop_traceability: Some(FeedbackLoopTraceability::Complete),
            ..Default::default()
        }
    }

    #[test]
    fn newly_completed_group_requires_sufficient_delivery() {
        let previous = vec![todo("work", "in_progress", Some("ship"))];
        let completed = vec![todo("work", "completed", Some("ship"))];

        for delivery in [
            None,
            Some(DeliveryState::Undelivered),
            Some(DeliveryState::PartiallyDelivered),
        ] {
            assert!(!newly_completed_groups_have_sufficient_delivery(
                &previous,
                &completed,
                &[delivery_goal(Some("ship"), delivery)],
            ));
        }
        assert!(newly_completed_groups_have_sufficient_delivery(
            &previous,
            &completed,
            &[delivery_goal(
                Some("ship"),
                Some(DeliveryState::Delivered)
            )],
        ));
    }

    /// Difficulty never raises the delivery-state bar by itself. Operational
    /// outcome delivery comes from the request, not implementation difficulty.
    #[test]
    fn difficulty_is_descriptive_and_never_raises_the_delivery_bar() {
        let previous = vec![todo("work", "in_progress", Some("ship"))];
        let completed = vec![todo("work", "completed", Some("ship"))];

        // Difficulty and end-to-end verification cannot substitute for delivery.
        let mut hard = delivery_goal(Some("ship"), Some(DeliveryState::PartiallyDelivered));
        hard.verification_state = Some(VerificationState::CheckedEndToEnd);
        hard.difficulty = Some(Difficulty::Hard);
        hard.feedback_loop_relevance = Some(FeedbackLoopRelevance::AcceptanceAligned);
        hard.feedback_loop_coverage = Some(FeedbackLoopCoverage::EdgeAndIntegrationPaths);
        assert!(!newly_completed_groups_have_sufficient_delivery(
            &previous,
            &completed,
            &[hard.clone()],
        ));
        hard.delivery_state = Some(DeliveryState::Delivered);
        assert!(newly_completed_groups_have_sufficient_delivery(
            &previous,
            &completed,
            &[hard],
        ));

        // Delivered work passes regardless of difficulty.
        for difficulty in [None, Some(Difficulty::Trivial), Some(Difficulty::Routine)] {
            let mut goal = delivery_goal(Some("ship"), Some(DeliveryState::Delivered));
            goal.difficulty = difficulty;
            assert!(newly_completed_groups_have_sufficient_delivery(
                &previous,
                &completed,
                &[goal],
            ));
        }

        assert_eq!(
            required_delivery_state(Some(Difficulty::Involved)),
            DeliveryState::Delivered
        );
        assert_eq!(
            required_delivery_state(None),
            DeliveryState::Delivered
        );
    }

    #[test]
    fn feedback_loop_completion_bar_scales_at_involved_difficulty() {
        let mut ordinary = delivery_goal(None, Some(DeliveryState::Delivered));
        assert!(delivery_state_passes(&ordinary));
        ordinary.feedback_loop_relevance = Some(FeedbackLoopRelevance::Indirect);
        assert!(!delivery_state_passes(&ordinary));
        ordinary.feedback_loop_relevance = Some(FeedbackLoopRelevance::Representative);
        ordinary.feedback_loop_coverage = Some(FeedbackLoopCoverage::Narrow);
        assert!(!delivery_state_passes(&ordinary));

        let mut involved = delivery_goal(None, Some(DeliveryState::Delivered));
        involved.difficulty = Some(Difficulty::Involved);
        assert!(!delivery_state_passes(&involved));
        involved.feedback_loop_relevance = Some(FeedbackLoopRelevance::AcceptanceAligned);
        involved.feedback_loop_coverage = Some(FeedbackLoopCoverage::EdgeAndIntegrationPaths);
        assert!(delivery_state_passes(&involved));

        involved.feedback_loop_relevance = None;
        assert!(!delivery_state_passes(&involved));
        involved.feedback_loop_relevance = Some(FeedbackLoopRelevance::AcceptanceAligned);
        involved.feedback_loop_coverage = None;
        assert!(!delivery_state_passes(&involved));
    }

    #[test]
    fn feedback_loop_traceability_scales_at_involved_difficulty() {
        let mut goal = delivery_goal(None, Some(DeliveryState::Delivered));
        goal.feedback_loop_traceability = Some(FeedbackLoopTraceability::Partial);
        assert!(delivery_state_passes(&goal));

        goal.difficulty = Some(Difficulty::Involved);
        goal.feedback_loop_relevance = Some(FeedbackLoopRelevance::AcceptanceAligned);
        goal.feedback_loop_coverage = Some(FeedbackLoopCoverage::EdgeAndIntegrationPaths);
        assert!(!delivery_state_passes(&goal));

        goal.feedback_loop_traceability = Some(FeedbackLoopTraceability::Complete);
        assert!(delivery_state_passes(&goal));
        goal.feedback_loop_traceability = None;
        assert!(!delivery_state_passes(&goal));
    }

    #[test]
    fn research_completion_requires_stopping_evidence() {
        let previous = vec![todo("work", "in_progress", Some("ship"))];
        let completed = vec![todo("work", "completed", Some("ship"))];
        let mut goal = delivery_goal(Some("ship"), Some(DeliveryState::Delivered));
        goal.difficulty = Some(Difficulty::Research);
        goal.feedback_loop_relevance = Some(FeedbackLoopRelevance::AcceptanceAligned);
        goal.feedback_loop_coverage = Some(FeedbackLoopCoverage::EdgeAndIntegrationPaths);
        goal.iteration_maturity = Some(IterationMaturity::PlateauConfirmed);

        assert!(!newly_completed_groups_have_sufficient_delivery(
            &previous,
            &completed,
            &[goal.clone()],
        ));
        goal.stopping_evidence =
            Some("Three materially different approaches plateaued at the same score".to_string());
        assert!(newly_completed_groups_have_sufficient_delivery(
            &previous,
            &completed,
            &[goal],
        ));
    }

    #[test]
    fn autonomy_requires_necessary_followthrough_at_completion() {
        let previous = vec![todo("work", "in_progress", Some("ship"))];
        let completed = vec![todo("work", "completed", Some("ship"))];
        for autonomy in [None, Some(Autonomy::RequestedOnly)] {
            let mut goal = delivery_goal(Some("ship"), Some(DeliveryState::Delivered));
            goal.autonomy = autonomy;
            assert!(!newly_completed_groups_have_sufficient_delivery(
                &previous,
                &completed,
                &[goal],
            ));
        }
        for autonomy in [
            Autonomy::NecessaryFollowthrough,
            Autonomy::Proactive,
            Autonomy::Stewardship,
        ] {
            let mut goal = delivery_goal(Some("ship"), Some(DeliveryState::Delivered));
            goal.autonomy = Some(autonomy);
            assert!(newly_completed_groups_have_sufficient_delivery(
                &previous,
                &completed,
                &[goal],
            ));
        }
    }

    #[test]
    fn iteration_maturity_requires_terminal_basis_and_supporting_evidence() {
        let previous = vec![todo("work", "in_progress", Some("search"))];
        let completed = vec![todo("work", "completed", Some("search"))];
        for maturity in [
            None,
            Some(IterationMaturity::NotStarted),
            Some(IterationMaturity::Exploring),
            Some(IterationMaturity::Improving),
            Some(IterationMaturity::PlateauUnproven),
        ] {
            let mut goal = delivery_goal(Some("search"), Some(DeliveryState::Delivered));
            goal.iteration_maturity = maturity;
            assert!(!newly_completed_groups_have_sufficient_delivery(
                &previous,
                &completed,
                &[goal],
            ));
        }

        let mut plateau = delivery_goal(Some("search"), Some(DeliveryState::Delivered));
        plateau.iteration_maturity = Some(IterationMaturity::PlateauConfirmed);
        assert!(!newly_completed_groups_have_sufficient_delivery(
            &previous,
            &completed,
            &[plateau.clone()],
        ));
        plateau.stopping_evidence = Some(
            "Two distinct post-best approaches regressed under the same benchmark".to_string(),
        );
        assert!(newly_completed_groups_have_sufficient_delivery(
            &previous,
            &completed,
            &[plateau],
        ));

        let outcome = delivery_goal(Some("search"), Some(DeliveryState::Delivered));
        assert!(newly_completed_groups_have_sufficient_delivery(
            &previous,
            &completed,
            &[outcome],
        ));
    }

    #[test]
    fn delivery_is_not_required_before_group_completion() {
        let previous = vec![todo("work", "pending", Some("ship"))];
        let in_progress = vec![todo("work", "in_progress", Some("ship"))];

        assert!(newly_completed_groups_have_sufficient_delivery(
            &previous,
            &in_progress,
            &[],
        ));
    }

    #[test]
    fn delivery_gate_normalizes_groups_and_supports_ungrouped_work() {
        let previous = vec![todo("work", "in_progress", Some(" ship "))];
        let completed = vec![todo("work", "completed", Some("ship"))];
        assert!(newly_completed_groups_have_sufficient_delivery(
            &previous,
            &completed,
            &[delivery_goal(
                Some(" ship"),
                Some(DeliveryState::Delivered)
            )],
        ));

        let previous = vec![todo("work", "in_progress", None)];
        let completed = vec![todo("work", "completed", None)];
        assert!(newly_completed_groups_have_sufficient_delivery(
            &previous,
            &completed,
            &[delivery_goal(None, Some(DeliveryState::Delivered))],
        ));
    }

    /// The turn-finish gate must tell the model how to clear it without implying
    /// that the todo write which triggered the check was discarded.
    #[test]
    fn ownership_message_names_the_field_that_must_be_raised() {
        assert!(TODO_OWNERSHIP_CONTINUATION_MESSAGE.contains("Continue the work below"));
        for private_calibration in [
            "necessary_followthrough",
            "outcome_reached",
            "plateau_confirmed",
            "budget_exhausted",
        ] {
            assert!(!TODO_OWNERSHIP_CONTINUATION_MESSAGE.contains(private_calibration));
        }
        assert!(
            TODO_OWNERSHIP_CONTINUATION_MESSAGE.contains("Keep the todo up to date"),
            "the ownership nudge must say how to update the assessment"
        );
        assert!(
            !TODO_OWNERSHIP_CONTINUATION_MESSAGE.contains("rejected")
                && !TODO_OWNERSHIP_CONTINUATION_MESSAGE.contains("unchanged"),
            "the turn-finish nudge must not claim the already-saved write was discarded"
        );
        assert!(TODO_COMPLETION_CONTINUATION_MESSAGE.contains("more validation"));
    }

    #[test]
    fn ownership_continuation_identifies_each_failing_field_and_goal() {
        let todos = vec![todo("work", "completed", Some("ship"))];
        let mut goal = delivery_goal(Some("ship"), Some(DeliveryState::PartiallyDelivered));
        goal.autonomy = Some(Autonomy::RequestedOnly);
        goal.iteration_maturity = Some(IterationMaturity::PlateauConfirmed);
        goal.stopping_evidence = None;

        let message = build_todo_ownership_continuation_message(&todos, &[goal]);
        assert!(message.contains("Goal \"ship\""));
        assert!(message.contains("deliver the requested outcome"));
        assert!(!message.contains("ownership of the necessary follow-through"));
        assert!(message.contains("evidence about whether the work should stop"));
        assert!(!message.contains("workflow_validated"));
        assert!(!message.contains("necessary_followthrough"));
        assert!(!message.contains("outcome_reached"));
        // PlateauConfirmed is terminal, so it must not also be diagnosed as an
        // iteration_maturity failure. Its missing evidence is the exact defect.
        assert!(!message.contains("remaining hypotheses"));
        assert!(is_auto_poke_message(&message));
    }

    #[test]
    fn ownership_continuation_does_not_invent_work_for_missing_assessments() {
        let todos = vec![todo("work", "completed", Some("ship"))];
        let message = build_todo_ownership_continuation_message(&todos, &[]);
        assert_eq!(message, TODO_OWNERSHIP_CONTINUATION_MESSAGE);
    }

    #[test]
    fn completed_groups_require_sufficient_delivery_at_turn_finish() {
        let incomplete = vec![todo("work", "in_progress", Some("ship"))];
        assert!(completed_groups_have_sufficient_delivery(&incomplete, &[]));

        let completed = vec![todo("work", "completed", Some("ship"))];
        for delivery in [
            Some(DeliveryState::Undelivered),
            Some(DeliveryState::PartiallyDelivered),
        ] {
            assert!(!completed_groups_have_sufficient_delivery(
                &completed,
                &[delivery_goal(Some("ship"), delivery)],
            ));
        }
        assert!(completed_groups_have_sufficient_delivery(
            &completed,
            &[delivery_goal(
                Some("ship"),
                Some(DeliveryState::Delivered)
            )],
        ));
    }

    #[test]
    fn ownership_gate_does_not_turn_assessment_metadata_into_more_work() {
        let todos = [todo("work", "completed", None)];
        assert!(completed_groups_have_sufficient_delivery(&todos, &[]));
        assert!(completed_groups_have_sufficient_delivery(
            &todos,
            &[TodoGoal::default()]
        ));
        let mut goal = delivery_goal(None, Some(DeliveryState::Delivered));
        goal.autonomy = Some(Autonomy::RequestedOnly);
        goal.difficulty = Some(Difficulty::Hard);
        goal.feedback_loop_traceability = Some(FeedbackLoopTraceability::Partial);
        assert!(
            !delivery_state_passes(&goal),
            "strict quality assessment is preserved"
        );
        assert!(completed_groups_have_sufficient_delivery(
            &todos,
            &[goal.clone()]
        ));
        assert_eq!(
            build_todo_ownership_continuation_message(&todos, &[goal]),
            TODO_OWNERSHIP_CONTINUATION_MESSAGE
        );
    }

    #[test]
    fn ownership_gate_respects_documented_stops_but_not_unsupported_ones() {
        let todos = [todo("work", "completed", None)];
        for maturity in [
            IterationMaturity::ConstraintsExhausted,
            IterationMaturity::BudgetExhausted,
            IterationMaturity::PlateauConfirmed,
        ] {
            let mut goal = delivery_goal(None, Some(DeliveryState::PartiallyDelivered));
            goal.iteration_maturity = Some(maturity);
            goal.feedback_loop_relevance = Some(FeedbackLoopRelevance::AcceptanceBlocked);
            for evidence in [None, Some("".into()), Some("  ".into())] {
                goal.stopping_evidence = evidence;
                assert!(!completed_groups_have_sufficient_delivery(
                    &todos,
                    &[goal.clone()]
                ));
                assert!(
                    build_todo_ownership_continuation_message(&todos, &[goal.clone()])
                        .contains("whether the work should stop")
                );
            }
            goal.stopping_evidence =
                Some("Available checks ran, the remaining path is unavailable.".into());
            assert!(completed_groups_have_sufficient_delivery(
                &todos,
                &[goal.clone()]
            ));
            assert_eq!(
                build_todo_ownership_continuation_message(&todos, &[goal]),
                TODO_OWNERSHIP_CONTINUATION_MESSAGE
            );
        }
    }

    #[test]
    fn ownership_gate_still_names_explicit_unfinished_work_only() {
        let todos = [
            todo("work", "completed", Some(" unfinished ")),
            todo("done", "completed", Some("done")),
            todo("open", "in_progress", Some("open")),
        ];
        let mut unfinished = delivery_goal(Some("unfinished"), None);
        unfinished.iteration_maturity = Some(IterationMaturity::Improving);
        let goals = [
            unfinished,
            delivery_goal(Some("done"), Some(DeliveryState::Delivered)),
            delivery_goal(Some("open"), Some(DeliveryState::Undelivered)),
        ];
        assert!(!completed_groups_have_sufficient_delivery(&todos, &goals));
        let message = build_todo_ownership_continuation_message(&todos, &goals);
        assert!(message.contains("Goal \"unfinished\": keep iterating"));
        assert!(!message.contains("Goal \"done\""));
        assert!(!message.contains("Goal \"open\""));
        assert!(!message.contains("deliver the requested outcome"));
    }

    #[test]
    fn ownership_followup_is_stable_across_todo_order_and_evidence_wording() {
        let mut todos = [
            todo("b", "completed", Some("b")),
            todo("a", "completed", Some("a")),
        ];
        let mut goals = [
            delivery_goal(Some("b"), Some(DeliveryState::PartiallyDelivered)),
            delivery_goal(Some("a"), Some(DeliveryState::Undelivered)),
        ];
        let message = build_todo_ownership_continuation_message(&todos, &goals);
        todos.reverse();
        goals.reverse();
        goals[0].stopping_evidence = Some("Rephrased the same assessment".into());
        assert_eq!(
            build_todo_ownership_continuation_message(&todos, &goals),
            message
        );
    }

    #[test]
    fn delivery_gate_grandfathers_preexisting_completed_groups() {
        let completed = vec![todo("legacy", "completed", Some("legacy"))];
        assert!(newly_completed_groups_have_sufficient_delivery(
            &completed,
            &completed,
            &[],
        ));
    }

    #[test]
    fn session_title_prefers_in_progress_todo_group() {
        let todos = vec![
            todo("old task", "pending", Some("Older goal")),
            todo("current task", "in_progress", Some("Fix resume names")),
            todo("later task", "pending", Some("Later goal")),
        ];

        assert_eq!(
            derive_session_title(&todos, &TodoPlan::default()).as_deref(),
            Some("Fix resume names")
        );
    }

    #[test]
    fn session_title_uses_latest_incomplete_group_when_nothing_is_active() {
        let todos = vec![
            todo("finished", "completed", Some("Old goal")),
            todo("next", "pending", Some("Current goal")),
        ];

        assert_eq!(
            derive_session_title(&todos, &TodoPlan::default()).as_deref(),
            Some("Current goal")
        );
    }

    #[test]
    fn ungrouped_session_title_prefers_plan_intention_then_item_content() {
        let todos = vec![todo("Run targeted tests", "in_progress", None)];
        let plan = TodoPlan {
            user_intention: Some("Keep resumed work easy to identify".to_string()),
            understands_user_intent: Some(IntentUnderstanding::Clear),
            ..Default::default()
        };

        assert_eq!(
            derive_session_title(&todos, &plan).as_deref(),
            Some("Keep resumed work easy to identify")
        );
        assert_eq!(
            derive_session_title(&todos, &TodoPlan::default()).as_deref(),
            Some("Run targeted tests")
        );
    }
    #[test]
    fn plan_intent_fields_round_trip_through_storage() {
        let _guard = crate::storage::lock_test_env();
        let previous_home = std::env::var_os("KCODE_HOME");
        let dir = crate::test_temp::tempdir().expect("tempdir");
        crate::env::set_var("KCODE_HOME", dir.path());

        let plan = TodoPlan {
            user_intention: Some("Preserve why the user requested the work".to_string()),
            understands_user_intent: Some(IntentUnderstanding::Clear),
            ..Default::default()
        };
        save_plan("user-intention-round-trip", &plan).expect("save plan");
        let stored =
            std::fs::read_to_string(plan_path("user-intention-round-trip").expect("plan path"))
                .expect("read stored plan");
        assert!(stored.contains("\"understands_user_intent\""));
        assert!(!stored.contains("\"alignment_score\""));
        assert!(!stored.contains("\"user_intention_alignment\""));

        let loaded = load_plan("user-intention-round-trip").expect("load plan");
        assert_eq!(loaded, plan);

        match previous_home {
            Some(value) => crate::env::set_var("KCODE_HOME", value),
            None => crate::env::remove_var("KCODE_HOME"),
        }
    }
}

// ---------------------------------------------------------------------------
// Swarm lane sync
//
// A launched lane is owned by one worker. The worker's own todo list *is* the
// lane: it is seeded from the coordinator's lane todos, and every save on
// either side mirrors into the other (last save wins). Links are stored on
// both sessions so either save can find its counterpart without the swarm
// server's in-memory state.
// ---------------------------------------------------------------------------

fn load_lane_links(session_id: &str) -> Vec<stages::LaneLink> {
    let path = match todo_state_path(session_id, TodoFile::LaneLinks) {
        Ok(path) => path,
        Err(error) => {
            crate::logging::warn(&format!("Cannot locate todo lane links: {error}"));
            return Vec::new();
        }
    };
    match storage::read_json(&path) {
        Ok(links) => links,
        Err(error) => {
            if path.exists() {
                crate::logging::warn(&format!(
                    "Cannot read todo lane links {}: {error}",
                    path.display()
                ));
            }
            Vec::new()
        }
    }
}

fn save_lane_links(session_id: &str, links: &[stages::LaneLink]) -> Result<()> {
    storage::write_json_fast(&todo_state_path(session_id, TodoFile::LaneLinks)?, links)
}

/// Give `worker` ownership of `lane` from `coordinator`'s todo list: seed the
/// worker's todos with the lane and record the link on both sides. Returns the
/// seeded todos (empty when the lane no longer exists).
pub fn link_worker_lane(coordinator: &str, worker: &str, lane: &str) -> Result<Vec<TodoItem>> {
    let seeded = stages::lane_todos_for_worker(&load_todos(coordinator)?, lane);
    if seeded.is_empty() {
        return Ok(seeded);
    }
    let link = stages::LaneLink {
        coordinator: coordinator.to_string(),
        worker: worker.to_string(),
        lane: lane.to_string(),
    };
    for session in [coordinator, worker] {
        let mut links = load_lane_links(session);
        links.retain(|existing| {
            !(existing.lane == link.lane && existing.coordinator == link.coordinator)
                && !(session == worker && existing.worker == worker)
        });
        links.push(link.clone());
        save_lane_links(session, &links)?;
    }
    write_todos(worker, &seeded)?;
    Ok(seeded)
}

/// Mirror a just-saved todo list across its lane links. A worker's save
/// rewrites its lane in the coordinator's list; a coordinator's save reseeds
/// each linked worker whose lane changed. Writes go through [`write_todos`],
/// so mirroring never echoes back.
fn sync_lanes_after_save(session_id: &str, todos: &[TodoItem]) {
    for link in load_lane_links(session_id) {
        let result = if link.worker == session_id {
            load_todos(&link.coordinator).and_then(|coordinator_todos| {
                match stages::merge_worker_lane(&coordinator_todos, &link, todos) {
                    Some(merged) => {
                        write_todos(&link.coordinator, &merged)?;
                        publish_todos(&link.coordinator, merged);
                        Ok(())
                    }
                    None => Ok(()),
                }
            })
        } else if link.coordinator == session_id {
            let mut lane = stages::lane_todos_for_worker(todos, &link.lane);
            load_todos(&link.worker).and_then(|current| {
                for todo in &mut lane {
                    (todo.waiting_on, todo.waiting_reason) = current
                        .iter()
                        .find(|old| old.id == todo.id)
                        .map(|old| (old.waiting_on.clone(), old.waiting_reason.clone()))
                        .unwrap_or_default();
                }
                // A stale link must never clear a worker that has moved to another lane.
                if current == lane
                    || (lane.is_empty()
                        && current
                            .iter()
                            .any(|item| stages::lane_id(item) != link.lane))
                {
                    return Ok(());
                }
                write_todos(&link.worker, &lane)?;
                let summary = lane_change_summary(&current, &lane);
                publish_todos(&link.worker, lane);
                crate::bus::Bus::global().publish(crate::bus::BusEvent::LaneEdited(
                    crate::bus::LaneEdited {
                        coordinator: link.coordinator.clone(),
                        worker: link.worker.clone(),
                        lane: link.lane.clone(),
                        summary,
                    },
                ));
                Ok(())
            })
        } else {
            Ok(())
        };
        if let Err(error) = result {
            crate::logging::warn(&format!(
                "lane sync {} -> {}: {error}",
                session_id, link.lane
            ));
        }
    }
}

/// Let live views (swarm strip, pinned todos, plan resync) see a mirrored
/// rewrite exactly like a direct todo-tool save.
fn publish_todos(session_id: &str, todos: Vec<TodoItem>) {
    crate::bus::Bus::global().publish(crate::bus::BusEvent::TodoUpdated(crate::bus::TodoEvent {
        session_id: session_id.to_string(),
        todos,
    }));
}

/// One-line description of how the coordinator changed a worker's lane.
pub fn lane_change_summary(before: &[TodoItem], after: &[TodoItem]) -> String {
    let mut parts = Vec::new();
    let added: Vec<&str> = after
        .iter()
        .filter(|todo| !before.iter().any(|old| old.id == todo.id))
        .map(|todo| todo.content.as_str())
        .collect();
    let removed: Vec<&str> = before
        .iter()
        .filter(|todo| !after.iter().any(|new| new.id == todo.id))
        .map(|todo| todo.content.as_str())
        .collect();
    let changed: Vec<&str> = after
        .iter()
        .filter(|todo| {
            before
                .iter()
                .find(|old| old.id == todo.id)
                .is_some_and(|old| old != *todo)
        })
        .map(|todo| todo.content.as_str())
        .collect();
    for (label, items) in [("added", added), ("removed", removed), ("changed", changed)] {
        if !items.is_empty() {
            parts.push(format!("{label}: {}", items.join(", ")));
        }
    }
    if parts.is_empty() {
        "reordered".to_string()
    } else {
        parts.join("; ")
    }
}

#[cfg(test)]
mod lane_sync_tests {
    use super::*;

    fn laned(id: &str, stage: u32, group: &str) -> TodoItem {
        TodoItem {
            id: id.into(),
            content: format!("task {id}"),
            status: "pending".into(),
            priority: "high".into(),
            stage: Some(stage),
            group: Some(group.into()),
            ..Default::default()
        }
    }

    #[test]
    fn lane_change_summary_names_added_removed_and_changed() {
        let a = laned("a", 1, "g");
        let mut b = laned("b", 1, "g");
        let c = laned("c", 1, "g");
        let before = vec![a.clone(), b.clone()];
        b.status = "completed".into();
        let after = vec![b, c];
        assert_eq!(
            lane_change_summary(&before, &after),
            "added: task c; removed: task a; changed: task b"
        );
        assert_eq!(lane_change_summary(&before, &before), "reordered");
    }

    #[test]
    fn launched_lane_mirrors_both_ways_through_real_todo_files() {
        let _guard = crate::storage::lock_test_env();
        let previous_home = std::env::var_os("JCODE_HOME");
        let dir = tempfile::tempdir().unwrap();
        crate::env::set_var("JCODE_HOME", dir.path());

        let boss = "session_boss_1";
        let fox = "session_fox_2";
        let mut initial = vec![
            laned("p1", 1, "parser"),
            laned("u1", 1, "ui"),
            laned("p2", 1, "parser"),
        ];
        initial[0].waiting_on = vec!["boss-task".into()];
        save_todos(boss, &initial).unwrap();

        // Seeding: the worker's todo list becomes exactly its lane.
        let seeded = link_worker_lane(boss, fox, "lane:1:parser").unwrap();
        assert_eq!(seeded.len(), 2);
        assert_eq!(load_todos(fox).unwrap(), seeded);
        assert!(seeded.iter().all(|todo| todo.waiting_on.is_empty()));

        // Worker edits flow back to the coordinator, in place, tagged.
        let mut mine = load_todos(fox).unwrap();
        mine[0].status = "completed".into();
        mine[1].status = "in_progress".into();
        mine[0].waiting_on = vec!["fox-task-1".into()];
        mine[1].waiting_on = vec!["fox-task-2".into()];
        mine.push(TodoItem {
            id: "p3".into(),
            content: "add lexer tests".into(),
            status: "pending".into(),
            priority: "high".into(),
            requires_user_auth: None,
            waiting_reason: None,
            waiting_on: vec!["fox-new-task".into()],
            ..Default::default()
        });
        save_todos(fox, &mine).unwrap();
        let boss_view = load_todos(boss).unwrap();
        let ids: Vec<&str> = boss_view.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["p1", "p2", "p3", "u1"]);
        assert_eq!(boss_view[0].status, "completed");
        assert_eq!(boss_view[0].waiting_on, vec!["boss-task"]);
        assert!(
            boss_view[1..3]
                .iter()
                .all(|todo| todo.waiting_on.is_empty())
        );
        assert_eq!(boss_view[2].group.as_deref(), Some("parser"));
        assert!(
            boss_view[..3]
                .iter()
                .all(|t| t.assigned_to.as_deref() == Some(fox))
        );

        // Coordinator edits to the lane reach the worker (last save wins).
        let mut edited = load_todos(boss).unwrap();
        edited[2].content = "add lexer + parser tests".into();
        edited[3].status = "completed".into(); // other lane: worker unaffected
        edited.swap(0, 1); // references must follow IDs, not list positions
        save_todos(boss, &edited).unwrap();
        let worker_view = load_todos(fox).unwrap();
        assert_eq!(worker_view.len(), 3);
        assert_eq!(worker_view[2].content, "add lexer + parser tests");
        assert!(worker_view.iter().all(|t| t.id != "u1"));
        for (id, dependency) in [
            ("p1", "fox-task-1"),
            ("p2", "fox-task-2"),
            ("p3", "fox-new-task"),
        ] {
            assert_eq!(
                worker_view
                    .iter()
                    .find(|todo| todo.id == id)
                    .unwrap()
                    .waiting_on,
                vec![dependency]
            );
        }
        // No echo: the coordinator list is exactly what it saved.
        assert_eq!(load_todos(boss).unwrap(), edited);
        assert_eq!(
            lane_change_summary(&mine, &worker_view),
            "changed: add lexer + parser tests"
        );

        // Withdrawing the entire lane must clear the worker's active plan too.
        let remaining: Vec<_> = edited.into_iter().filter(|todo| todo.id == "u1").collect();
        save_todos(boss, &remaining).unwrap();
        assert!(load_todos(fox).unwrap().is_empty());
        assert_eq!(load_todos(boss).unwrap(), remaining);

        match previous_home {
            Some(value) => crate::env::set_var("JCODE_HOME", value),
            None => crate::env::remove_var("JCODE_HOME"),
        }
    }

    #[test]
    fn worker_replacement_save_persists_assigned_lane_and_phase_on_both_sides() {
        let _guard = crate::storage::lock_test_env();
        let previous_home = std::env::var_os("JCODE_HOME");
        let dir = tempfile::tempdir().unwrap();
        crate::env::set_var("JCODE_HOME", dir.path());

        let root = "session_canonical_root";
        let worker = "session_canonical_worker";
        let assigned = laned("assigned", 2, "automatic assignment reports");
        let unrelated = laned("unrelated", 3, "other lane");
        save_todos(root, &[assigned.clone(), unrelated.clone()]).unwrap();
        link_worker_lane(root, worker, &stages::lane_id(&assigned)).unwrap();

        // A worker-authored full phases replacement changes ids, lane and phase.
        let mut replacement = vec![
            laned("replacement", 9, "server output reports"),
            laned("added", 10, "another worker lane"),
        ];
        replacement[0].content = "updated worker task".into();
        replacement[0].status = "completed".into();
        replacement[0].details = Some("keep worker details".into());
        replacement[0].waiting_on = vec!["worker-local-task".into()];
        replacement[1].status = "in_progress".into();
        save_todos(worker, &replacement).unwrap();

        let worker_saved = load_todos(worker).unwrap();
        let root_saved = load_todos(root).unwrap();
        let expected_worker: Vec<TodoItem> = replacement
            .iter()
            .map(|todo| TodoItem {
                group: assigned.group.clone(),
                stage: assigned.stage,
                ..todo.clone()
            })
            .collect();
        assert_eq!(worker_saved, expected_worker);
        assert_eq!(root_saved.len(), 3);
        assert_eq!(root_saved[2], unrelated);
        for (root_todo, worker_todo) in root_saved[..2].iter().zip(&worker_saved) {
            assert_eq!(root_todo.group, worker_todo.group);
            assert_eq!(root_todo.stage, Some(2));
            assert_eq!(root_todo.content, worker_todo.content);
            assert_eq!(root_todo.status, worker_todo.status);
            assert_eq!(root_todo.details, worker_todo.details);
            assert_eq!(root_todo.assigned_to.as_deref(), Some(worker));
            assert!(root_todo.waiting_on.is_empty());
        }
        assert_eq!(
            jcode_todo_policy::store::load_snapshot(dir.path(), worker).todos,
            worker_saved
        );
        assert_eq!(
            jcode_todo_policy::store::load_snapshot(dir.path(), root).todos,
            root_saved
        );

        save_todos("session_unlinked", &replacement).unwrap();
        assert_eq!(load_todos("session_unlinked").unwrap(), replacement);
        assert_eq!(load_todos(root).unwrap(), root_saved);
        match previous_home {
            Some(value) => crate::env::set_var("JCODE_HOME", value),
            None => crate::env::remove_var("JCODE_HOME"),
        }
    }
}
