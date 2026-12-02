All 22 contexts at the exact head are now resolved: **19 success, 1 neutral, 3 skipped, 0 failure, 0 pending**. `Build & Test (linux)` passed; step 24 `Enforce warning budget (Linux, macOS)` passed after the full TUI/provider-matrix/e2e set. `mergeStateStatus` moved `BLOCKED` -> `CLEAN`.

The only thing still open is a review submitted at this SHA. Your last review (`CHANGES_REQUESTED`, `e0efe2299`, 01:40:48Z) has one finding, and it is addressed in source. I am recording the disposition here so a re-review can verify rather than re-derive it.

**Finding (e0efe2299, `crates/jcode-app-core/src/server/comm_session.rs:61`)**
> Preserve snapshot presence end to end by updating the `terminal_env` wire representation and the connection field stored by the `Subscribe` handler together... Keep an explicitly empty snapshot distinct from an omitted one, and update the connection selector to skip absent snapshots while allowing explicitly empty ones to remain authoritative; do not fix only the selector.

**Disposition: addressed, and not selector-only.** Three surfaces changed together:

1. Wire representation, `crates/jcode-protocol/src/wire.rs:155-157`
   `terminal_env: Option<Vec<(String, String)>>` with `#[serde(default, skip_serializing_if = "Option::is_none")]` and a doc comment stating `None` = no snapshot / server fallback, `Some([])` = explicit empty snapshot.
2. Connection selector, `crates/jcode-app-core/src/server/comm_session.rs:54-64`
   `filter(|info| info.session_id == session_id && info.terminal_env.is_some())` then `max_by_key(last_seen)` then `and_then(clone)`: absent snapshots are skipped, an explicit empty snapshot is selected and stays authoritative.
3. Producers send presence: `src/cli/acp.rs:788` and `:843` set `terminal_env: Some(snapshot_client_terminal_env())`.

Downstream, the tri-state survives into spawning: `TerminalCommand.client_terminal_env_attached` gates `apply_client_terminal_env_for_spawn` (`crates/jcode-terminal-launch/src/spawn_metadata.rs:111-124`), and `crates/jcode-base/src/hooks.rs` now takes `Option<Vec<..>>` so `None` runs outside the task-local scope (no client scope, no removals) while `Some(vec![])` is authoritative. The `None` branch is safe because `build_hook_process` applies the snapshot only inside `CLIENT_TERMINAL_ENV.try_with(..)` (`hooks.rs:332`), so an absent scope applies nothing and removes nothing.

**One thing to be aware of in this PR's metadata.** The review-comments endpoint reports `commit_id=3c43f1231` on comments created on 2026-11-28, while their `original_commit_id` is `f1964747b`. Those anchors were re-mapped to the new head; they are not reviews of it. I am treating the reviews endpoint as authoritative, which still shows your last review at `e0efe2299`.

@coderabbitai please submit a review at `3c43f1231e39b62a93c55cb255f42b974402c409`. New since `e0efe2299`: the wire-presence change above, plus `fix(hooks): pass client terminal env tri-state without collapsing` (`3c43f1231`), which removed the 8 `unwrap_or_default()` collapses on the client-terminal-env path that the swallowed-error ratchet flagged (7 `clone().unwrap_or_default()` calls plus 1 bare `unwrap_or_default()`, all on `active_terminal_env`; the one occurrence left in that file is unrelated, `active_skill.as_deref().unwrap_or_default()` at line 3467). That ratchet is now green on CI.
