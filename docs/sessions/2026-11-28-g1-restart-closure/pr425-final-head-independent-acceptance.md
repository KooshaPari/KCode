STATUS: blocked

# PR #425 exact-final-head independent acceptance checklist

Acceptance status: `REVOKED` for interim head `047a20e39d93c878dca7fd6c1d546049e4722fa3` at 2026-11-28T13:44Z [mac]. Acceptance for correction `150b64830bae50588d6cddf664e4fe6082dc40fc` is `NOT_RUN`. Current pushed head `af08165d92ac87a464c6fddd5c2d775e06ab3b30` is also `NOT_RUN` and is not merge-eligible.

## Required next-head correction

- Current exact pushed SHA: `af08165d92ac87a464c6fddd5c2d775e06ab3b30` (Bug's ratchet repair).
- Correction parent: `150b64830bae50588d6cddf664e4fe6082dc40fc`.
- Correction scope: `crates/jcode-terminal-launch/src/lib.rs` plus new sibling `crates/jcode-terminal-launch/src/spawn_metadata.rs`. The move preserves public re-exports, platform configuration, executable metadata, and argv-prefix behavior by source inspection; runtime proof remains absent.
- Bug's lane is complete and closed. Ratchet RED rc=1 before and GREEN rc=0 after; `lib.rs` is 1590 LOC against the unchanged 1681 baseline. Cargo fmt, fmt-check, and diff-check passed locally. One bounded nixos probe timed out rc=255, so tests and Windows-target compilation remain `NOT_RUN`.
- Native Windows probe completed blocked on 2026-11-28 [mac control surface]: the desk was offline on Tailscale and both Tailscale SSH and LAN SSH were unreachable. No Windows command executed, so checkout presence, HEAD, toolchain, source hashes, and runtime remain `UNKNOWN`/`NOT_RUN`. See `pr425-native-windows-runtime.md`.
- Rose's `150b6483` non-Unix gate is historical parent evidence, not current-head proof. Cow's exact-head source review addresses both Kilo findings; Windows-target Clippy and runtime proof remain `NOT_RUN`.

Prepared: 2026-11-28T13:31Z [mac]
Repo: `KooshaPari/KCode`
Branch: `fix/restore-store-root-forward`
Old head requiring replacement: `0716fe3bccf856b439008c11fd7030c690a6ca83`
Corrected final head: `af08165d92ac87a464c6fddd5c2d775e06ab3b30`

Exact-head coordinator verification 2026-11-28T14:05Z [mac]: GitHub `headRefOid`, local HEAD, and `origin/fix/restore-store-root-forward` agree on `af08165d9`; the worktree is clean. The latest correction moves the cohesive spawn-metadata/client-environment cluster into `spawn_metadata.rs`, reducing `lib.rs` from 1732 to 1590 LOC. Ratchet, formatting, and diff hygiene pass locally; focused tests and Windows-target compilation are `NOT_RUN` after one nixos transport timeout. At that time GitHub reported `mergeStateStatus=BLOCKED`; the live 23:27Z state supersedes it: 13/13 contexts success, `mergeable=MERGEABLE`, `mergeStateStatus=CLEAN`, `CHANGES_REQUESTED` still anchored to prior head `0716fe3b`. Native Windows runtime remains `NOT_RUN`.

## Head-history reconciliation

Owl's read-only reconciliation, `pr425-head-discrepancy-reconciliation.md`, has 122 lines, starts with `STATUS: in progress`, and ends with `STATUS: complete`. It resolves the todo conflict without reviving the interim acceptance claim.

`af08165d92ac87a464c6fddd5c2d775e06ab3b30` is authoritative. Five independent surfaces agreed at 2026-11-28T18:39:50Z [mac]: the local branch ref, the checked-out worktree HEAD, the `origin/` tracking ref, live `git ls-remote`, and GitHub `headRefOid`.

The ancestry is fast-forward only: `0716fe3bc -> 047a20e3 -> 150b6483 -> af08165d9`. `047a20e3` is a strictly earlier ancestor, two commits behind and zero ahead. `af08165d9` is not an ancestor of `047a20e3`. Reflog shows three plain `commit:` entries with no divergence or rewrite. The todo statement was true at 05:34:33 local when `047a20e3` was the tip, but it cannot support current-head status, finalized state, or acceptance. `af08165d9` carries `tx-validated: manual`, and no CI or test result was read by the reconciliation.

The two-file label describes each endpoint, not the aggregate. `047a20e3` changed two files, 7 additions and 5 deletions; `150b6483` changed one file with 5 additions; `af08165d9` changed two files in a pure extraction, 170 additions and 148 deletions across the pair. Owl's serving route is `NOT_OBSERVED`, not inferred.

## Exact-head runtime proof retry

Owl's retry artifact, `pr425-af08165d-nixos-retry-20261128T1940Z.md`, is 94 lines and starts with `STATUS: in progress`. It records `STATUS: blocked` at line 90, but its final line is the next-step instruction, so the closing marker is not the last line as required. The substantive verdict is still blocked.

Local exact-head preflight `PASSED` [mac]: worktree HEAD is `af08165d92ac87a464c6fddd5c2d775e06ab3b30`, branch `fix/restore-store-root-forward`, and `status --porcelain` has zero entries.

No nixos command ran. The worker's tool dispatches returned `Invalid tool call ... got null` before it issued the bounded reachability probe, and it correctly refused to fabricate one. All eight required rows are `NOT_RUN`: fmt check, `git diff --check`, the four `session_launch::tests`, the fully qualified terminal-launch metadata test, the terminal-environment selection and fallback cases, the launch-hook positive, the no-argv-prefix negative control, and the Windows-target compile/Clippy. No `[nixos] test result:` line exists for this head. The older `[nixos]` results belong to `047a20e3` and are identification only.

The coordinator's one-line probe at 2026-11-28T21:41Z [mac] failed: `ssh: connect to host 100.112.143.99 port 22: Operation timed out`, rc 255. That result is superseded by the 23:24:30Z probe, which returned rc 0 and started Buffalo's lane. `Windows Cross-Target Check` remains CI-reported `PASS` at the exact head, not an independent native Windows runtime. Acceptance remains blocked.

Historical exact-head coordinator verification 2026-11-28T13:57:51Z [mac] for `150b6483`: local HEAD, remote branch head, and GitHub `headRefOid` matched; the correction worktree was clean. The correction commit changed only `crates/jcode-app-core/src/session_launch.rs`, 5 insertions. GitHub reports `MERGEABLE`/`BLOCKED`. Nixos Windows-target RED/GREEN, focused tests, and negative control remained `NOT_RUN`; native Windows runtime remained `NOT_RUN`.

Historical exact-head coordinator verification 2026-11-28T13:36Z [mac] for interim `047a20e3`: local and remote branch heads matched; the correction worktree was clean. The correction commit changed only the two assigned files, 7 insertions and 5 deletions, with clean diff checks. The full PR diff also included the pre-existing `crates/jcode-base/src/terminal_launch.rs` change and was confined to three launch files. GitHub reported `MERGEABLE`/`BLOCKED`.

## Required input

- Exact pushed SHA and clean worktree status from the correction worker.
- Complete final PR diff limited to `crates/jcode-app-core/src/session_launch.rs`, `crates/jcode-terminal-launch/src/lib.rs`, new `crates/jcode-terminal-launch/src/spawn_metadata.rs`, and the pre-existing `crates/jcode-base/src/terminal_launch.rs` change.
- Independent reviewer identity, assigned route, and actual serving route. A lifecycle event is not review evidence.

## Source acceptance

1. The `Some(EXE)` assertion exists only in the Unix branch, and the non-Unix branch asserts `metadata_program.is_none()`.
2. Client-owned `JCODE_HOME` is selected explicitly and forwarded to the server-owned comm-session spawn.
   This criterion was narrowed at 2026-11-28T23:31Z after a source read, because the previous wording claimed jade relay and restart snapshot too and that is not what `af08165d9` does. Measured on the exact head:
   - comm-session: `crates/jcode-terminal-launch/src/spawn_metadata.rs:30` adds `JCODE_HOME` to `CLIENT_TERMINAL_ENV_VARS`; the client snapshot therefore carries it, and `crates/jcode-app-core/src/server/comm_session.rs:624,678` forwards that snapshot into `SessionSpawnContext` for the visible swarm spawn. Source path present.
   - jade relay: `crates/jcode-app-core/src/server/jade_relay.rs:1037` `LaunchRequest` has no terminal-env field, and `:1146` builds `SessionSpawnContext::kind("jade-relay")` with no client snapshot. It falls back to the server process value.
   - restart snapshot: `crates/jcode-app-core/src/restart_snapshot.rs:223` builds `SessionSpawnContext::kind("restart")` with no client snapshot. It falls back to the server process value.
   Therefore `DNIJ` as originally worded (all three paths) is NOT satisfied in source. The PR's defensible scope is comm-session only, on the basis that jade relay carries no client environment and restart restore has no connected client. That scope narrowing needs explicit reviewer acceptance; it cannot be presented as "all three forwarded". A runtime helper test does not close this gap because it does not exercise either call site.
3. Process `JCODE_HOME` is only the client-absent/no-client-value fallback.
4. The original executable remains in `JCODE_SPAWN_PROGRAM` when child argv is prefixed with `env JCODE_HOME=...`.
5. The helper chain has production callers on every compiled target or is correctly platform-gated. Parent `150b6483` added `#[cfg(any(unix, test))]` to the Unix-only helper chain. Cow verified on `af08165d9` that non-test callers are Unix-only and non-Unix constructors use `TerminalCommand::new` directly, so Kilo `PRRT_kwDOUWlMzs69DSec` is `ADDRESSED` in source. Exact-head non-test non-Unix Windows-target and Clippy proof remains `NOT_RUN` and is required before closure.
6. The rustfmt-only iterator delta at the recorded terminal-launch closure is the only unrelated formatting change.

## Required runtime evidence on the corrected source

- Correct exact metadata test, with a fully qualified name and `-- --exact`.
- Terminal environment tests.
- Production launch-hook forwarding test.
- Complete `jcode-app-core session_launch::tests` suite.
- No-argv-prefix negative control proving the child value comes from the argv prefix, not inherited hook environment.
- Formatting and final nixos validation after the last source delta.
- Native Windows child execution remains `NOT_RUN` unless actually performed on native Windows. Nixos and cross-target checks are not substitutes.

Every result must quote the exact `test result:` line and host. Zero matched tests is `NOT_RUN`.

Historical worker evidence from interim head `047a20e3`: `pr425-review-fixes.md:105-117`. [nixos] Final formatting RC 0; exact metadata `1 passed`; production hook forwarding `1 passed`, including the `<unset>` no-prefix control; app-core session launch `4 passed`. Those results do not prove the current `af08165d9` tree. Current-head runtime evidence is `NOT_RUN`: one bounded nixos probe timed out rc 255, and one bounded native-Windows probe timed out rc 255 with the desk offline. Windows checkout identity, toolchain, source hashes, and execution are `UNKNOWN`/`NOT_RUN`; see `pr425-exact-head-nixos-runtime-proof.md` and `pr425-native-windows-runtime.md`.

## 23:36Z exact-head nixos runtime result

Buffalo's finished lane, `pr425-af08165d-nixos-runtime-20261128T2325Z.md`, executed on the exact head `af08165d9` with the remote source hashes matching the local worktree. The earlier `APPCORE_RC=101` in that lane was an environment defect: `nix shell` leaves `PKG_CONFIG_PATH` empty, so `openssl-sys` could not build. Re-run under `nix-shell -p cargo rustc gcc rustfmt pkg-config openssl` produced:

```
test session_launch::tests::client_kcode_home_is_selected_explicitly_without_mutating_process_env ... ok
test session_launch::tests::client_kcode_home_is_forwarded_and_metadata_keeps_original_executable ... ok
test session_launch::tests::forward_kcode_home_for_spawn_matches_the_platform_contract ... ok
test session_launch::tests::process_kcode_home_is_preserved_when_client_does_not_supply_one ... ok
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 1557 filtered out
```

The terminal-launch env/metadata suite also passed on [nixos]:

```
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 31 filtered out
```

`cargo fmt --all -- --check` returned rc 0 [nixos]. The remote `git diff --check` returned rc 2, but every hit is pre-existing repository whitespace in `README.md`, `crates/jcode-app-core/src/tool/testdata/*.html`, `scripts/test_soft_interrupt.py`, and `telemetry-worker/migrations/0001_expand_events.sql`; the rsynced copy presents those files as whole-file additions. None touches the PR's three launch files. The authoritative whitespace check was re-run locally at the exact head: `git diff --check` rc 0, worktree clean [mac].

`DNIJ` is therefore `RUNTIME_PASS_SCOPE_ACCEPTANCE_REQUIRED`: the four `session_launch` tests and the five terminal-launch tests pass at the exact head, but they exercise the helper chain, not the jade-relay or restart-snapshot fallback call sites. `DSec` moved from `NOT_RUN_HOST_CAPABILITY` to `ADDRESSED_IN_SCOPE_RESIDUAL_BASELINE_FAIL` on a Windows-GNU target `[mac]`; details in the next section.

## 23:41Z Windows-target Clippy result for DSec [mac]

`DSec` names three helpers (`forward_kcode_home_for_spawn`, `forward_kcode_home_for_spawn_with`, `kcode_home_env_value`) and claims they are dead on a non-unix build without `cfg(test)`. Native Windows and msvc remain unavailable, so the target was `x86_64-pc-windows-gnu` on Rust 1.99.1 with `clippy` and `x86_64-w64-mingw32-gcc`.

Command: `cargo clippy -p jcode-app-core --lib --no-deps --target x86_64-pc-windows-gnu -- -D warnings`. Result rc 101, 6 errors, log `dsec-clippy-win-gnu-20261128T2341Z.log` (8044 B).

The three named helpers do not appear anywhere in the error list. The dead-code errors are `drain_session_saves_before_exit` at `crates/jcode-app-core/src/server/lifecycle.rs:17`, `host_profile` at `crates/jcode-app-core/src/tool/desktop_selfdev.rs:360`, and field `0` never read at `desktop_selfdev.rs:437`. The other three are `unused_mut` at `tool/bash_destructive_gate.rs:18`, `collapsible_if` at `session_launch.rs:443`, and `needless_return` at `tool/open.rs:441`.

None of those residual sites is introduced by the branch. `git diff origin/master...HEAD` touches no line in `lifecycle.rs`, `desktop_selfdev.rs`, `bash_destructive_gate.rs`, or `open.rs`; `git blame` dates `session_launch.rs:443-450` to `c074494f92` (2026-05-28), older than branch base `fd01a4afa`.

Disposition: `ADDRESSED_IN_SCOPE_RESIDUAL_BASELINE_FAIL`. The DSec dead-code finding is resolved under a real non-unix target, which is exactly the configuration the finding describes. The overall Windows Clippy gate is still not green because five pre-existing lint errors remain in untouched code. This is GNU-target proxy evidence for the `cfg(not(unix))` configuration, not a native Windows or msvc run; msvc remains `NOT_RUN` because `ring 0.17.14` cannot execute its `cc --target=x86_64-pc-windows-msvc` build step on macOS.

Independent interim verdict: Duckling wrote `ACCEPT` in `pr425-final-head-independent-verdict.md`, but the coordinator revoked it at 13:44Z after tracing the non-Unix caller gap. The written report remains historical evidence only. Duckling is closed. Cow's `af08165d9` finding-disposition report is complete and source-only; independent exact-head acceptance remains `NOT_RUN`.

## Current review-thread dispositions

- `PRRT_kwDOUWlMzs69D5Fl`: already resolved and outdated. Its resolution names fix commit `047a20e3`; Duckling's historical exact-head review revalidated the platform-specific metadata assertion. Current exact-head test execution remains `NOT_RUN`.
- `PRRT_kwDOUWlMzs69DNIK`: already resolved and outdated. Its resolution names fix commits `7377a14` through `0716fe3`; Duckling's historical exact-head review revalidated the original-executable fix. Current exact-head test execution remains `NOT_RUN`.
- `PRRT_kwDOUWlMzs69DNIJ`: current CodeRabbit server-owned client-root finding. The 2026-11-28T23:22Z live review-state audit classifies it `CURRENT-RUNTIME-REQUIRED`: server-owned spawns use the server's `JCODE_HOME` rather than the client's. A 23:31Z exact-head source read then narrowed what `af08165d9` actually implements: comm-session forwards the client snapshot, but jade relay and restart snapshot have no client snapshot and fall back to the server process value. Disposition: `RUNTIME_PASS_SCOPE_ACCEPTANCE_REQUIRED`; the exact-head nixos run closes the helper-mechanism runtime cell, but not either fallback call site, so the reviewer must explicitly accept the comm-session-only scope (or the code must change) before resolution.
- `PRRT_kwDOUWlMzs69DSec`: current Kilo non-test non-Unix dead-code finding. The 23:41Z `x86_64-pc-windows-gnu` Clippy run at exact head returns no error for any of the three named helpers; the six errors it does return are all pre-existing lints in code the branch does not touch. Disposition: `ADDRESSED_IN_SCOPE_RESIDUAL_BASELINE_FAIL`; the finding is closed, while the full Windows Clippy gate remains red on baseline lint debt and msvc remains `NOT_RUN`. Reviewer resolution still needed.
- `PRRT_kwDOUWlMzs69C--n`: `PRIOR-HEAD-OUTDATED`. The 23:22Z audit corrects the memo: this is a `JCODE_SPAWN_PROGRAM=env` issue, not a test gap; it is outdated on `af08165d9`. No current disposition is needed.
- `PRRT_kwDOUWlMzs69DDWj`: `PRIOR-HEAD-OUTDATED`. The memo's "source ADDRESSED" is corrected; the thread is outdated on `af08165d9`. No current disposition is needed.

Complete inventory re-read at 2026-11-28T14:16Z [mac]: all six #425 review threads were returned with `hasNextPage=false`. Current `DNIJ` and `DSec` remain unresolved and not outdated; outdated `C--n` and `DDWj` remain unresolved; `DNIK` and `D5Fl` are resolved. A 23:22Z live re-read confirmed the six-thread inventory and these counts: reviews 6, threads 6, unresolved 4, outdated 4, current-open 2, resolved 2, prior-head-outdated 2, current-runtime-required 2, current-addressed-source 0. No review-thread resolution, review dismissal, or review mutation was performed. The only 23:29Z GitHub mutation was the body-only correction below. Source disposition alone is not acceptance, and every required runtime cell remains `NOT_RUN` until an actual exact-head result exists.

## Coordinator merge gate

The coordinator must independently read all 13 required contexts on the exact final SHA, review decisions, `mergeable`, and `mergeStateStatus`. All 13 must be green, mergeability must be `MERGEABLE`, merge state must be `CLEAN`, and this independent acceptance must be complete before merge. Live snapshot at 2026-11-28T23:27Z [mac]: 13 of 13 required contexts are successful at `af08165d9`; `Aggregate gate` is present (db `141009947689`); `mergeable=MERGEABLE` and `mergeStateStatus=CLEAN`. `reviewDecision=CHANGES_REQUESTED` remains a stop condition even though its review is anchored to prior head `0716fe3b`. Evidence: `pr425-pr427-checks-20261128T1822Z.md` and `pr425-af08165d-ci-job-log-audit-20261128T2324Z.md`.

Live snapshot at 2026-11-28T23:34Z [mac] supersedes the 23:27Z merge-state cell only, not the context results: `mergeStateStatus=UNSTABLE` because the `CodeRabbit` check was `IN_PROGRESS` after the 23:32Z re-review request. All 13 required contexts remained `COMPLETED`/`SUCCESS` at `af08165d9`, and `mergeable` remained `MERGEABLE`. At 23:38Z that reviewer check completed and `mergeStateStatus` returned to `CLEAN`, so the current merge-state cell is `CLEAN`; the 23:34Z `UNSTABLE` reading is a recorded transient, not a product failure and not a green context while it lasted. The merge gate remains closed by `reviewDecision=CHANGES_REQUESTED`, anchored to prior head `0716fe3b`. A finished re-review check is not acceptance.

Stop before merge if any context is absent, queued, cancelled, failed, or attached to another SHA; if any current finding lacks an evidence-backed disposition; or if native Windows evidence is falsely inferred.

## Historical revocation evidence

Coordinator source trace at 2026-11-28T13:43:54Z [mac]: `resume_command_with_context` had production callers only at `session_launch.rs:333` and `:377`, both under `#[cfg(unix)]`; the non-Unix implementation at `:635` used `TerminalCommand::new` directly. That trace is why Duckling's interim `ACCEPT` was revoked. It does not prove the current head.

## 23:22Z review-state reconciliation

Buffalo's read-only audit is `pr425-review-state-disposition-20261128T2322Z.md`, raw API output `pr425-review-threads-20261128T2322Z.json`. The standing `CHANGES_REQUESTED` is coderabbitai review `PRR_...a3Xuew` at 12:51:01Z, anchored to prior head `0716fe3b`, not `af08165d9`; it is reviewer-owned, and only a coderabbit re-review or a maintainer dismissal clears it. The previously recorded CodeRabbit issue-comment ids `6097467214` and `6097858171` do not exist on #425; the real prior-head inline findings are REST `4726768555` (`f1964747`) and `4727057659` (`0716fe3b`), both outdated.

## 23:24Z exact-head CI job-log audit

Owl's audit is `pr425-af08165d-ci-job-log-audit-20261128T2324Z.md`. At `af08165d9` there are 2 workflow runs, 15 jobs, 8 log fetches, 7 downloadable logs, and 1 `HTTP 404` for the skipped `Build & Test (windows-latest)` job; that 404 is recorded as its own result, not PASS or FAIL. The six required contexts plus `Format` are all `success`; `Aggregate gate` says `all 9 gated jobs succeeded`. The logs contain 17 exact `test result:` lines, all `0 failed` (12 in Build & Test, 5 in Cargo Check & Parity).

No log contains `session_launch::tests`, `spawn_metadata_*`, `launch_hook_forwards_client_kcode_home_to_child_argv`, `apply_startup_home`, `product_paths`, or `store-root`. The 2556-passed line is an app-core-scale aggregate, not a named per-test result. Therefore DNIJ's forwarding proof and the four `session_launch` tests remain `NOT_RUN` from CI. `jcode-terminal-launch` is never executed, so requirements 4-7 remain `NOT_RUN`. Windows is `cargo xwin check --locked --target x86_64-pc-windows-msvc` cross-compile from Linux only; it is not native Windows runtime and not Windows-target Clippy.

## 23:25Z nixos reachability and runtime lane

`ssh nixos` (100.112.143.99) returned rc 0 at 2026-11-28T23:24:30Z; `desk` (100.96.135.160) still timed out rc 255. Buffalo is assigned one bounded exact-head nixos lane for DNIJ and DSec, reporting to `pr425-af08165d-nixos-runtime-20261128T2325Z.md`. No `[nixos] test result:` or Windows-target Clippy result exists yet; both remain `NOT_RUN`.

## 23:29Z body correction

The live body at `af08165d9` claimed the full suite and Windows cross-target check were "both CI jobs" not run. That was stale. The body now names the exact head, 13/13 contexts, `Aggregate gate` db `141009947689`, and the fact that `Windows Cross-Target Check (Linux)` is `cargo xwin check` cross-compile rather than native Windows execution. It retains `Native Windows runtime remains NOT_RUN` and states that CI logs do not name `session_launch::tests` or `jcode-terminal-launch`, so green Linux CI is not per-test proof. Republished at 23:29Z [mac]; verified head `af08165d9`, `MERGEABLE`/`CLEAN`, `CHANGES_REQUESTED`, and the old "Not run here: the full suite" token absent. Live evidence: `pr425-body-live-20261128T2330Z.json`.

## 23:50Z CodeRabbit comm-session case fixed at 72ffb19f8

CodeRabbit accepted the comm-session-only scope but named one remaining comm-session defect: when the client snapshot is present and does not carry `JCODE_HOME` while the server process has one, `resume_command_with_context` fell through to `forward_kcode_home_for_spawn`, forwarding the server's store root to the child. The client had used its default store, so the child would have used the server's.

Changed `crates/jcode-app-core/src/session_launch.rs` so the selection keys on whether a client snapshot exists, not on whether that snapshot contains a home value:

- empty `client_terminal_env` (no client snapshot): a server-owned spawn may use the server process root;
- non-empty `client_terminal_env` (client snapshot): the snapshot is authoritative, and a missing `JCODE_HOME` means the client default store, so the server value is not substituted.

Added `client_snapshot_without_home_does_not_inherit_server_home`, which sets server `JCODE_HOME=/tmp/server-store`, attaches a client snapshot containing only `TMUX_PANE=%1`, and asserts the command stays `kcode --resume ses-1` with no `env JCODE_HOME=...` prefix and no `metadata_program`.

Evidence `[mac]` (the only reachable host; `nixos` returned `ssh: connect to host 100.112.143.99 port 22: Operation timed out` at 23:48Z and `desk` was already offline):

```
cargo test -p jcode-app-core session_launch::tests -- --test-threads=1
running 5 tests ... test result: ok. 5 passed; 0 failed; 1597 filtered out
cargo fmt --all -- --check
FMT_RC=0
```

Negative control: temporarily restoring the pre-fix condition (`client_kcode_home_for_spawn(context).is_none()`) made exactly the new test fail with `left: "env"`, `right: "/usr/local/bin/kcode"`, `NEGATIVE_CONTROL_RC=101`; restoring the fix returned 5/5. An `--exact` run with an unqualified name selected 0 tests and was discarded as `NOT_RUN`, not counted as a control.

Commit `72ffb19f8b9dc70bcab5e7c447932fe83d57fee7`, parent `af08165d92ac87a464c6fddd5c2d775e06ab3b30`, one file, `+31/-3`; trailers `tx-task: #425`, `tx-intent`, `tx-parent`, `tx-agent: jcode`, `tx-validated: test`, `tx-scope: session-launch`. Remote branch `fix/restore-store-root-forward` now points at `72ffb19f8`.

Exact-head snapshot at 23:50Z `[mac]`: 19 check runs, 2 `success` (Socket Security), 3 `skipped` (Windows build, PowerShell Syntax, Macroscope), 0 failed, 14 `in_progress` including `Build & Test (linux)`, `Cargo Check & Parity`, `Clippy`, `Format`, `Windows Cross-Target Check (Linux)`, and `Kilo Code Review`. In-progress is `NOT_RUN`/pending, never green. `reviewDecision=CHANGES_REQUESTED` is unchanged and still anchored to prior head `0716fe3b`; `mergeable=MERGEABLE`, `mergeStateStatus=BLOCKED`.

DNIJ disposition supersedes `RUNTIME_PASS_SCOPE_ACCEPTANCE_REQUIRED` with `CODE_CHANGED_AWAITING_EXACT_HEAD_CI_AND_REVIEW`: the narrowed scope is no longer the question, but the new head has neither complete required contexts nor reviewer acceptance. No review thread was resolved or dismissed, and no review was mutated.

## 23:55Z body updated, DNIJ reply posted, fresh review requested

Body republished `[mac]` for head `72ffb19f8`. The "What" paragraph now says a client snapshot without `JCODE_HOME` stays unprefixed even when the server process has one, and the server root is used only for spawns with no client snapshot. The tests list adds `client_snapshot_without_home_does_not_inherit_server_home`. A second negative control records the pre-fix selection failing exactly that test with `left: "env"`, `right: "/usr/local/bin/kcode"`, rc 101. Validation names `72ffb19f8` as in-progress at 23:50Z with 0 failures and keeps `af08165d9`'s 13/13 as prior-head evidence. Live check after publish: head `72ffb19f8`, `MERGEABLE`/`BLOCKED`, `CHANGES_REQUESTED`.

Reply posted in the DNIJ thread via `addPullRequestReviewThreadReply` (`discussion_r4729304043`) with the fix, the new test, the negative control, and the exact-head CI state. Thread remains unresolved and not outdated; no review was dismissed or mutated.

Fresh review requested at 23:55:05Z with issue comment `7247748671`, body exactly `@coderabbitai full review`. CodeRabbit replied at 23:55:10Z (id `7247749694`): "Review rate limited ... Your next included review will be available in 35 minutes." That is `RATE_LIMITED`, not acceptance, and no review was submitted. The scheduled 00:34Z reminder `sched_9a6cb8789485824bac0122727af4c600` was cancelled because it asserted the stale head `af08165d9` and would have posted a duplicate request. Re-armed as `sched_858984ffe0d7c70dc9d5bdd712414491` for 2026-11-29T00:33:00Z, with an explicit `headRefOid=72ffb19f8` check before any repost.

## 23:55Z #427 post-merge CI snapshot

Watcher `656373kz2p` exited 1 at 23:52:48Z on a GitHub API read timeout (`dial tcp 172.182.252.137:443: i/o timeout`), not on a CI conclusion. Direct read at 23:55Z on merge commit `3796baa7cc249b7d6f4bcbc91302868f7076859a`: 33 check runs, 32 completed, 0 failed, 1 `in_progress` (`Build & Test (linux) (ubuntu-latest)`); every other context is `success` or `skipped`. This is a snapshot, not a verdict on the pending job.

## 00:12Z #427 post-merge CI complete and green

Final read `[mac]` at 2026-11-29T00:12Z on merge commit `3796baa7cc249b7d6f4bcbc91302868f7076859a`: **35 check runs, 35 completed, 0 failed, 0 pending**. `Build & Test (linux) (ubuntu-latest)` completed `success` at 00:06:41Z after 20m07s; `Build & Test (windows-latest)` is `skipped` by design. Machine-readable record with every check run and every workflow run bound to the SHA: `temp/closure/pr427-postmerge-ci-3796baa.json`.

Consequence: master at `3796baa` has no post-merge failure, so no fix-forward item is open for #427. The earlier API-timeout watcher exit remains an infrastructure read failure, not a CI verdict.

`72ffb19f8` (#425) at the same read: 23 check runs, 22 completed, **0 failed**, 1 `in_progress` (`Build & Test (linux)`, job `141160837001`, step 13/24 `Run embedding numeric-stability cohort`). Pending is `NOT_RUN`, never green; no required-context claim is made for this head yet.

## 00:25Z #425 exact-head CI fully green

Job `141160837001` completed `success` at 00:24:20Z (33m49s). Final check-run read `[mac]` at 00:25Z on `72ffb19f8b9dc70bcab5e7c447932fe83d57fee7`: **24 check runs, 24 completed, 0 failed, 0 pending, 0 null conclusions**. Breakdown: 20 `success`, 1 `neutral` (`CodeRabbit`), 3 `skipped` (`Build & Test (windows-latest)`, `PowerShell Syntax`, `Macroscope - Correctness Check`). PR live state: `MERGEABLE`, `mergeStateStatus=CLEAN`, `reviewDecision=CHANGES_REQUESTED`.

Important distinction: `CLEAN` means every **required** context passes on this head. It does **not** mean acceptance. `reviewDecision` is still `CHANGES_REQUESTED` from the reviewer-owned review anchored to `0716fe3b`.

Evidence: `temp/closure/pr425-exact-head-ci-72ffb19f8.json` (raw check-run payload, 94,666 bytes).

## 00:58Z exact-head review verdict: finding NOT addressed

**Correction to the earlier framing.** The exact-head review is not merely stale. `coderabbitai[bot]` submitted review `6100614319` (`COMMENTED`) on `72ffb19f8` at 23:53:25Z, in reply to our 23:52:05Z fixed-in-72ffb19f8 comment (`discussion_r4729304043`). Its body (`pulls/comments/4729307617`, saved at `temp/closure/cr-425-72ffb19f8-reply.md`, 5,625 bytes) states verbatim:

> `@KooshaPari` I rechecked `72ffb19f8`. The new branch avoids the server-home prefix for a non-empty snapshot without `JCODE_HOME`, but the child can still receive the server value.
> ... I did not run the tests in the inspection sandbox. **I’m not marking this finding addressed.**

Two claims, both verified in source at the exact head `[mac]`:

1. **Hook path leaks the server root.** `spawn_metadata_env` (`crates/jcode-terminal-launch/src/spawn_metadata.rs:123-162`) only *adds* `client_terminal_env` entries (native + `JCODE_CLIENT_<KEY>` alias); it never removes an inherited `JCODE_HOME`. `spawn_via_hook` (`crates/jcode-base/src/terminal_launch.rs:68-100`) builds the hook process through `build_hook_spawn_command`, so an `exec`-style hook passes the **server** `JCODE_HOME` to the child when the client snapshot omits it. The added test asserts on the argv/command, not on the child environment.
2. **Empty snapshot is indistinguishable from no snapshot.** `session_launch.rs:124` gates on `context.client_terminal_env.is_empty()`, and `client_terminal_env_for_session` (`comm_session.rs:54`) filters empty snapshots out, so a client whose snapshot is present-but-empty still selects the server prefix. `SessionSpawnContext.client_terminal_env` is a bare `Vec`, which cannot express the difference.

Reviewer-requested remedy: preserve the empty-vs-absent snapshot distinction, propagate an **explicit unset** to the child through the hook/terminal path, and cover it with a child-environment test plus an empty-snapshot test. Reviewer explicitly accepted that jade relay and restart restore stay server-owned.

Consequence: `mergeStateStatus=CLEAN` + 24/24 green are necessary but not sufficient. #425 has two live source findings on its exact head. **No merge.**

### 01:02Z blast radius is every spawn path, not just the hook

Follow-up source read `[mac]` sharpens finding 1. `apply_client_terminal_env` has exactly two references tree-wide: `crates/jcode-terminal-launch/src/lib.rs:808`, which is **inside `mod tests`** (a state-assembly assertion, not production), and `crates/jcode-base/src/hooks.rs:324`, which is the hook-**event** path and not a spawn. So no spawn path removes anything: `build_hook_spawn_command` (`lib.rs:506-531`) and the built-in fallback `build_spawn_command` / `spawn_command_in_new_terminal_with` alike only *add* `spawn_metadata_env` entries and leave an inherited server `JCODE_HOME` in place when an attached snapshot omits it. The fix must cover both spawn paths; hook-event semantics at `hooks.rs:324` must not change. Correction sent to the fix lane at 01:03Z.

## 01:16Z fix landed at `286ca6826` and independently verified

Bounded lane `pr425-client-env-72ffb19f8` produced two commits on `fix/restore-store-root-forward`: `dad707b3a` (fix, 5 files, `tx-validated: test`) and `286ca6826` (rustfmt ordering follow-up, `tx-validated: manual`). Report: `pr425-client-env-fix-72ffb19f8.md`, `STATUS: complete`.

| Check | Result | Evidence |
|---|---|---|
| SHA parity local = remote = `headRefOid` | PASS | `286ca68264962a33e3c6d033f97f1a03fb974f4d` on all three `[mac]` |
| Worktree clean | PASS | `git status --porcelain` empty `[mac]` |
| Scope limited to 5 assigned paths | PASS | `git diff --numstat 72ffb19f8..HEAD`: `comm_session.rs` 2/3, `session_launch.rs` 51/9, new `client_env_unset_tests.rs` 107/0, `lib.rs` 16/7, `spawn_metadata.rs` 21/0 `[mac]` |
| Hook spawn path removes inherited keys | PASS | `lib.rs:536` now calls shared `apply_spawn_metadata`; `spawn_metadata.rs:120-125` gates on `client_terminal_env_attached` `[mac]` |
| Built-in fallback removes inherited keys | PASS | `lib.rs:694` same shared helper in the tail every fallback returns through `[mac]` |
| HC early return removes inherited keys | PASS | `lib.rs:556` `apply_client_terminal_env_for_spawn` on the `hc_run_command` result `[mac]` |
| Hook-event path unchanged | PASS | `crates/jcode-base/src/hooks.rs` absent from the diff; semantics intentionally untouched `[mac]` |
| Empty-vs-absent distinguishable | PASS | `SessionSpawnContext.client_terminal_env: Option<Vec>`; `comm_session.rs:54` returns `Option` and stops filtering empty snapshots; builder takes `impl Into<Option<Vec>>` `[mac]` |
| Child-environment test (hook) | PASS | `client_env_unset_tests::hook_spawn_removes_server_home_when_attached_snapshot_omits_it`, real `/bin/sh` child asserts `<unset>`; coordinator re-ran 2/2 ok `[mac]` |
| Child-environment test (attached-empty) | PASS | `client_env_unset_tests::builtin_spawn_removes_server_home_when_attached_snapshot_is_empty` ok `[mac]` |
| Tri-state helper test | PASS | `session_launch::tests::empty_attached_snapshot_is_authoritative_and_suppresses_server_prefix`; coordinator suite 6/6 ok `[mac]` |
| RED negative control | PASS | Coordinator neutralized the gate (`if false && ...`, line 112), both new tests FAILED rc 101, file restored, tree clean `[mac]` |
| fmt / size ratchets | PASS | own runs: `cargo fmt -- --check` rc 0, `check_code_size_budget.py` rc 0, `check_test_size_budget.py` rc 0 `[mac]` |
| CI at `286ca6826` | NOT_RUN | run `46210210954` in flight at verification time; CodeRabbit context reported `skipping` |
| Review at `286ca6826` | NOT_RUN | `reviewDecision` still `CHANGES_REQUESTED`; the standing verdict is anchored to `72ffb19f8` |

Unchanged residual from the 00:58Z verdict: reviewer sign-off is the only thing that can clear `CHANGES_REQUESTED`, and a green `mergeStateStatus` is not acceptance. Native Windows runtime execution remains `NOT_RUN`. The macOS `open`/`osascript` GUI-app inheritance caveat is pre-existing and documented in the source comment, not a regression.

Coordinator actions at `286ca6826` [mac]: re-review requested in `issuecomment-7248680829` (states the new head, both findings, the child-environment tests, the negative control, and that no resolution is claimed); PR body republished at 01:17Z to describe the unset propagation, list the three added tests, and carry the `286ca6826` focused numbers (`pr425-body-live-20261129T0117Z.md`). Post-state: `headRefOid` unchanged, `MERGEABLE`, `mergeStateStatus=BLOCKED`, `reviewDecision=CHANGES_REQUESTED`. No review was dismissed and no thread was resolved.

## 01:33Z CI rejected 286ca6826 on SonarCloud; e0efe2299 is the new head

Reading the settled contexts at `286ca6826` found a real failure that no earlier report had: `SonarCloud Code Analysis` = FAILURE. The quality gate's only failing condition was `new_security_rating 3` (required 1), from exactly one issue — `rust:S2612` "Make sure this permission is safe" at `crates/jcode-terminal-launch/src/client_env_unset_tests.rs:38`, i.e. `set_permissions(..., from_mode(0o755))` on the recording child script. Every other condition was OK, including `new_duplicated_lines_density 0.0` and `new_maintainability_rating 1`, so the tri-state refactor did not add duplication or complexity debt.

Fix (test-only, commit `e0efe2299`): stop needing the execute bit. The hook-path test now relies on `build_hook_spawn_command` appending `command.program` to the `/bin/sh` hook (`lib.rs:525-528`, so the child runs as `/bin/sh <script>`); the built-in-path test spawns `Command::new("/bin/sh").arg(&script)`. First attempt (`TerminalCommand::new("/bin/sh", vec![script])` on the hook path) was wrong and was caught by reading the function: that would have produced `/bin/sh /bin/sh <script>` and run the ELF as a script.

| Gate at `e0efe2299` | Result | Evidence |
|---|---|---|
| `cargo test -p jcode-terminal-launch client_env_unset_tests` | PASS | 2 passed, 0 failed, rc 0 |
| Negative control (gate neutralized) | PASS as a control | rc 101, both tests failed, `left: "/tmp/server-store"` vs `right: "<unset>"`; gate restored, `spawn_metadata.rs` md5 `cc9df948ee00e0b3405a33576bdfa81d` identical before/after |
| `cargo fmt -- --check` | PASS | rc 0 |
| `check_code_size_budget.py` / `check_test_size_budget.py` | PASS | rc 0 / rc 0 |
| Pre-existing crate failures | NOT_A_REGRESSION | `detected_resume_terminal_recognizes_ghostty_env`, `missing_tmux_binary_falls_back_to_detected_emulator`, `snapshot_client_terminal_env_captures_set_vars_only` fail with `--test-threads=1` and with `--skip client_env_unset_tests` [mac] |
| CI at `e0efe2299` | NOT_RUN | run started 01:34Z, poller `127211n6h1` open |
| Review at `e0efe2299` | NOT_RUN | `reviewDecision=CHANGES_REQUESTED`, still anchored to `72ffb19f8` |

Posted `issuecomment-7248879120` (why this head exists, the S2612 issue, both invocation changes, the negative control, the pre-existing-failures evidence, and `@coderabbitai please review e0efe2299`); PR body moved to `e0efe2299` at 01:35Z. `headRefOid=e0efe2299`, `MERGEABLE`, `BLOCKED`.

## 01:02Z poller closed: no review was ever produced

24-iteration poller (60 s interval, `00:37:37Z` -> `01:02:34Z`, exit 0) returned `decision=CHANGES_REQUESTED new_reviews=[]` on every single iteration. The `00:34:27Z` `@coderabbitai full review` trigger never produced a submitted review. Combined with the occurrence of review `6100614319` at 23:53:25Z, the record is: the bot already gave its exact-head verdict (NOT ADDRESSED) *before* we asked again, and the re-request changed nothing.

## 00:34Z fresh full review requested and accepted

The 35-minute window from the 23:55:05Z rate-limit notice expired around 00:30Z. Comment scan found no review and no new bot comment between 23:55:00Z and 00:34Z. Posted `@coderabbitai full review` at 00:34:27Z (`issuecomment-7248206194`). The bot answered at 00:34:33Z (`issuecomment-7248207352`) with **"Action performed — Full review triggered."**, not a rate-limit notice. A triggered review is a queued action, not a verdict; acceptance still requires a posted review that clears `CHANGES_REQUESTED`.

STATUS: blocked

## 02:00Z exact-head read at `e0efe2299`: CI green, one new MAJOR review finding

Read (control surface, `gh` from the Mac):

| Cell | Verdict | Evidence |
|---|---|---|
| check-runs at `e0efe2299` | **PASS** | `commits/e0efe2299/check-runs` -> 24 runs: 21 `success`, 3 `skipped`, **0 non-success** (`cr-e0-nonsuccess.tsv` is empty). `SonarCloud Code Analysis` is among the successes, so the `rust:S2612` blocker is cleared at this head |
| reviews at `e0efe2299` | **CHANGES_REQUESTED** | review `6100937802`, `coderabbitai[bot]`, submitted `2026-11-29T01:40:48Z`, anchored to `e0efe2299` |
| inline findings at `e0efe2299` | **1 new MAJOR, valid** | comment `4729599878` on `crates/jcode-app-core/src/server/comm_session.rs:61` |
| older thread (`session_launch.rs:101`) | **the bot accepted the scope** | comment `4729288706`: "I accept the comm-session-only scope. I withdraw my request to forward a client root for jade relay and restart restore." |
| inherited `CHANGES_REQUESTED` from `72ffb19f8` | **NOT cleared** | the 01:40:48Z review is a new negative verdict at the new head, not a carry-over |
| native Windows runtime | **NOT_RUN** | unchanged |

### What the new finding actually says, and why it is correct

`crates/jcode-protocol/src/wire.rs:151-155` declares
`#[serde(default, skip_serializing_if = "Vec::is_empty")] terminal_env: Vec<(String, String)>`.
So an omitted field and an explicitly empty snapshot are the **same wire value**. `initial_subscribe_terminal_env` and `ClientConnectionInfo.terminal_env` both hold a bare `Vec`, and the selector added in `e0efe2299` returns `Some(info.terminal_env.clone())` for every matching connection. The spawn path therefore reads "this client never reported a snapshot" as "this client reported an authoritative empty snapshot" and clears the server `JCODE_HOME`.

That is a real regression against pre-PR behaviour, and the TUI proves the case is not hypothetical: `crates/jcode-tui/src/tui/backend.rs:369-373` deliberately sends an empty `Vec` on the SSH-remote path, and any client predating the field omits it entirely. The comment at `client_lifecycle.rs` that claimed "Every Subscribe carries an authoritative snapshot" encoded the wrong assumption; it is corrected by this fix.

Verdict: the bot's "empty snapshot must stay authoritative" requirement is right, and so is its new requirement that omission stay distinct. Both are satisfied only by carrying presence, which means the wire type must become `Option<Vec<..>>`; patching the selector alone cannot express the difference.

### Dispatched

Lane `pr425-wire-presence` (one worker, route picked by `agent-routes --pick` -> `ocgo-pool:free`), scope: `wire.rs` `Option<Vec>` presence + `initial_subscribe_terminal_env` + `ClientConnectionInfo` + presence-aware selector + producers (`jcode-tui`, `src/cli/acp.rs`, `client_api.rs`) + three new tests (wire presence round-trip, selector presence selection, child-environment absent-vs-empty) with a mandatory negative control. Verify on `nixos` (reachable at 02:00Z, 16 cores / 31 GB / 107 GB free). Report: `pr425-wire-presence-report.md`.

STATUS: blocked

---

## Addendum 2026-11-29T05:50Z — head moved twice; the standing gate did NOT clear

The acceptance this file recorded is superseded. `e0efe2299` is no longer the head.

| Head | What it added | Outcome |
|---|---|---|
| `e0efe2299` | test-only SonarCloud S2612 fix | superseded |
| `438116792` | wire presence `Vec` -> `Option<Vec>` in `wire.rs`, presence-aware selector, 3 new tests, 34 files +242/-66 | **pushed clean, CI FAILED at step 15** |

Checks at `438116792`: 12 pass, 1 fail, 4 pending, 4 skipping at the time of this measurement.

### The failure is real, deterministic and PR-introduced

Run 46230236729, job 141244195783, step 15 `Enforce swallowed-error usage ratchet`:

    Swallowed-error budget exceeded:
      - swallowed-error-like usage grew: crates/jcode-app-core/src/server/client_lifecycle.rs (48 -> 56)

Not a dead runner: the failing step has `completed/failure` (not null), every Post step resolved,
`Complete job: success`, and the log blob is fully downloadable (69,840 bytes).

### Review state

The only posted review is still CodeRabbit `CHANGES_REQUESTED` anchored to `e0efe2299`
(2026-11-29T01:40:48Z). A re-review was requested at 05:44:20Z; the bot acknowledged but has not
posted a review at `438116792`. `reviewDecision` remains `CHANGES_REQUESTED`.

### Consequence

Nothing here is accepted. The gate stands: a posted review at the exact head clearing
`CHANGES_REQUESTED`, plus every required context green at that same SHA. Both PR #425 blockers are
now source-level, not process-level.

---

## Addendum 2 - ratchet repair at 3c43f1231 (2026-11-29T06:03Z)

Supersedes the 438116792 row. **Head is now `3c43f1231e39b62a93c55cb255f42b974402c409`.**

| Item | 438116792 | 3c43f1231 |
|---|---|---|
| Quality Guardrails | **failure** (step 15 swallowed-error ratchet, client_lifecycle.rs 48->56) | **success** |
| Files in delta | 34 files +242/-66 (whole PR) | 2 files +27/-19 (this fix) |
| unwrap_or_default in client_lifecycle.rs | 9 | 1 (pre-existing line 3468) |
| rATCHet script | rc 1 | rc 0 (totals 3847 -> 3813) |
| reviewDecision | CHANGES_REQUESTED (review anchored e0efe2299) | CHANGES_REQUESTED, **no posted review at this SHA yet** |

Coordinator-verified at this head [mac]: ratchet rc 0; code_size rc 0; test_size rc 0; fmt --all --check rc 0; git diff --check rc 0 (tree and vs parent); `cargo test -p jcode-terminal-launch` **37 passed / 0 failed** under a neutral environment. Worker-verified: `cargo check -p jcode-app-core -p jcode-base` rc 0; `session_launch::tests` 6 passed.

**Test-isolation finding (pre-existing, not this diff).** `jcode-terminal-launch` reports 34/37 inside a herdr-hosted shell and 37/37 under `env -u HERDR_ENV -u HERDR_PANE_ID -u TERM_PROGRAM ... TMPDIR=/tmp`. The three affected tests leak ambient `HERDR_*`/`TERM_PROGRAM`; `jcode-terminal-launch` has no dependency on the changed crates, so the diff cannot cause it. Deserves a separate test-isolation issue.

Re-review requested at `3c43f1231` in https://github.com/KooshaPari/KCode/pull/425#issuecomment-7251615432 . A request is not acceptance.

**Standing gate unchanged:** a posted review at `3c43f1231` clearing CHANGES_REQUESTED **and** all required contexts green at that same SHA. No dismissal, no --admin, no force.

## Addendum 3 - CI settled green at 3c43f1231; the `commit_id` re-mapping trap (2026-11-29T06:35Z)

**CI is complete at `3c43f1231e39b62a93c55cb255f42b974402c409`** [mac, `gh api .../commits/<sha>/check-runs`]:

```
failed=0  pending=[]
success=19  neutral=1  skipped=3
Build & Test (linux) = completed / success   (step 24 Enforce warning budget passed)
mergeStateStatus: BLOCKED -> CLEAN
```

So CI is no longer a gate. The single remaining gate is a review **submitted** at this SHA.

### Trap: `commit_id` on review comments is re-mapped to the new head

`gh api .../pulls/425/comments` reports `commit_id=3c43f1231` on comments created **2026-11-28T11:25Z, 23:46Z and 23:53Z**, i.e. before the commit existed (`3c43f1231` is `2026-11-28 21:58:41 -0800` = `2026-11-29T05:58:41Z`). Their `original_commit_id` is `f1964747b`, which is the truth.

**Do not use the review-comments endpoint to decide whether a review exists at a head.** GitHub re-anchors `commit_id` forward, so a stale comment will masquerade as coverage of the newest commit. The authoritative source is `gh api .../pulls/425/reviews`, whose `commit_id` is the commit the review was submitted against:

```
2026-11-28T11:25:14Z coderabbitai[bot] CHANGES_REQUESTED f1964747b
2026-11-28T12:51:01Z coderabbitai[bot] CHANGES_REQUESTED 0716fe3bc
2026-11-28T23:46:40Z coderabbitai[bot] COMMENTED          af08165d9
2026-11-28T23:53:25Z coderabbitai[bot] COMMENTED          72ffb19f8
2026-11-29T01:40:48Z coderabbitai[bot] CHANGES_REQUESTED e0efe2299
```

No review is submitted at `3c43f1231`. `reviewDecision=CHANGES_REQUESTED` is driven by `e0efe2299`.

### Finding disposition recorded for the re-review

`e0efe2299`'s single finding (make snapshot presence survive the wire, not just the selector) is addressed across three surfaces, verified by reading source, not by trusting a worker report:

| Surface | Location | Evidence |
|---|---|---|
| Wire | `crates/jcode-protocol/src/wire.rs:155-157` | `terminal_env: Option<Vec<(String,String)>>`, `#[serde(default, skip_serializing_if = "Option::is_none")]`, doc states `None` = absent / `Some([])` = explicit empty |
| Selector | `crates/jcode-app-core/src/server/comm_session.rs:61` | `filter(|info| info.session_id == session_id && info.terminal_env.is_some())` then `max_by_key(last_seen)` then `and_then(clone)` |
| Producers | `src/cli/acp.rs:788`, `:843` | `terminal_env: Some(snapshot_client_terminal_env())` |
| Spawn gate | `crates/jcode-terminal-launch/src/spawn_metadata.rs:112` | `if command.client_terminal_env_attached { apply_client_terminal_env(cmd, ..) }` |
| Hook scope | `crates/jcode-base/src/hooks.rs:332` | snapshot applied only inside `CLIENT_TERMINAL_ENV.try_with(..)`, so an absent scope removes nothing |

### Correction to the Addendum 2 table

The Addendum 2 row says the remaining `unwrap_or_default` in `client_lifecycle.rs` is at line 3468. Measured at this head it is **line 3467** (`let skill_name = active_skill.as_deref().unwrap_or_default();`), unrelated to terminal env. The fix commit removed exactly **8** occurrences (7 `clone().unwrap_or_default()` plus 1 bare, all on `active_terminal_env`), leaving that one.

Request posted with this disposition: https://github.com/KooshaPari/KCode/pull/425#issuecomment-7251932307 . Still a request, not acceptance.

---

## Addendum 4 — a real finding arrives at the exact head (2026-11-29T06:42:12Z)

### The review that finally landed is a CHANGES_REQUESTED, not a clearance

At T=06:44:37Z the bounded wait resolved:

```
-- reviews submitted at head --
2026-11-29T06:42:12Z coderabbitai[bot] CHANGES_REQUESTED
-- latest review overall --
2026-11-29T06:42:12Z coderabbitai[bot] CHANGES_REQUESTED commit=3c43f1231
decision=CHANGES_REQUESTED merge=CLEAN head=3c43f1231
```

So the exact-head review did arrive, review id `6101785335`, submitted against `3c43f1231` (the reviewed range is `e0efe2299..3c43f1231`). It carries **1 actionable comment**, and it is not a restatement of the earlier points.

### The finding, verbatim intent

> Update environment synchronization in `client_env_unset_tests` and the other terminal-launch tests, including `snapshot_client_terminal_env_captures_set_vars_only`, so all process-environment access shares **one crate-wide lock**; alternatively, isolate the tests in separate processes. Keep the existing restoration guard, but do not rely on it to prevent concurrent access.

Cited location: `crates/jcode-terminal-launch/src/client_env_unset_tests.rs:118`.

### It is correct, and it is worse than "a test forgot a lock"

Verified in source at this head, not taken from the review:

| Fact | Location |
|---|---|
| First `static ENV_LOCK: Mutex<()>` | `crates/jcode-terminal-launch/src/lib.rs:810`, inside `mod tests` |
| Second `static ENV_LOCK: Mutex<()>` | `crates/jcode-terminal-launch/src/client_env_unset_tests.rs:8` |
| Env readers that can race | `lib.rs:368`, `:375`, `:396` (`JCODE_TERMINAL`), `spawn_metadata.rs:80` (`JCODE_HOME`) |
| Env writers under the split locks | `lib.rs:891`, `:911`, `:1041`; `client_env_unset_tests.rs:56`, `:84`, `:114` |

Two statics in one test binary are **two different mutexes**. They serialize nothing across modules, so `builtin_spawn_keeps_server_home_when_no_snapshot_attached` can set `JCODE_HOME=/tmp/server-store` while a `lib.rs` test reads or mutates the same process environment. Each module's lock looks correct in isolation, which is exactly why review-by-reading-one-file missed it.

### This retro-explains the earlier 34/37 measurement

An earlier lane reported `cargo test -p jcode-terminal-launch` as **34/37** in a herdr-hosted shell but **37/37** under `env -u ...`. That was recorded as ambient contamination and worked around at the call site. The split lock is the actual defect: the failures were a race whose window happened to be wide in a shell that exported `HERDR_*`. A suite that only passes under a neutralised environment is reporting a test defect, not an environment excuse. The fix is therefore required, not cosmetic, and the acceptance bar is that it passes in the ambient shell with no `env -u` prefix.

### What was dispatched

One bounded worker, lane `pr425-env-lock-3c43f1231`, route picked immediately before dispatch (`ocgo-pool:free`, actual serving route to be recorded by the worker or reported `UNKNOWN`). Scope is three files: `lib.rs`, `client_env_unset_tests.rs`, and at most one new small `#[cfg(test)]` test-support module. The required shape: exactly one crate-wide lock with a poisoning-safe `acquire()`, every env-touching test holding it for its whole body, the existing `KcodeHomeGuard` restoration kept, and each env-sensitive test establishing its own deterministic baseline for the ambient keys it depends on. Budgets unchanged: `lib.rs` is 1599 lines against a 1681 cap; no suppression, no ratchet, no `#[ignore]`, no assertion weakening.

Negative control is mechanical rather than theatrical: `grep -c 'static ENV_LOCK' crates/jcode-terminal-launch/src/*.rs` must show exactly one declaration, with the specific two-lock interleaving stated in prose. A deterministic RED for a race is not claimed unless one is actually produced; if it cannot be forced, the ledger says `NOT_ACHIEVABLE` rather than inventing a failure.

### State of the gate, restated plainly

- `main` has **no** classic branch protection (`/branches/main/protection` -> 404 "Branch not found") and no rulesets matched.
- `mergeStateStatus` is `CLEAN` with `failed=0`, `pending=[]`, `success=19`.
- Therefore GitHub itself is not what blocks this merge. The block is the standing rule that we do not merge over an outstanding `CHANGES_REQUESTED` and never dismiss a review.

That distinction matters for honesty: this gate is **policy**, not platform enforcement. It is not evidence-limited any more; it is self-imposed, and it is being respected deliberately. The only paths forward are a review that clears the state at the head, or an operator decision to waive — not `--admin`, not dismissal.

### The same class exists repo-wide, and it is filed

A sweep for the split-lock pattern at this head found 25 files containing `std::env::set_var`/`remove_var` and only 9 declaring any `ENV_LOCK` at all. Most crates are correct by accident of having a single env-touching module; a `Mutex` per crate is the right granularity because each crate is its own test binary and separate binaries cannot race.

Exactly two crates have more than one env-mutating module in the same test binary:

| Crate | State | Handling |
|---|---|---|
| `jcode-terminal-launch` | two statics (`lib.rs:810`, `client_env_unset_tests.rs:8`) | **not yet fixed**: the first attempt `fc01401f8` was rejected by the reviewer and left 12 env-observing tests unlocked; a superseding fix is in flight on #425, durable class tracked in #434 |
| `jcode-harness-api-server` | **no lock at all**; `lib.rs:558`, `:579` and `translate_tests.rs:87`, `:99-100`, `:2518` all mutate `JCODE_HOME`/`JCODE_RUNTIME_DIR` | filed as KooshaPari/KCode#431 |

Issue #431 states the defect, cites the same class from review `6101785335`, and sets the acceptance bar at one crate-wide lock plus repeated ambient-shell passes. It deliberately stays out of #425 so that PR remains a terminal-env change rather than a repo-wide test-hygiene sweep. The `translate.rs:20` `Mutex` was checked and guards translation state, not the process environment, so it is not a counter-example.

## Addendum 5 — the `CHANGES_REQUESTED` finding: the `fc01401f8` fix was REJECTED (2026-11-29T06:53Z, corrected 2026-11-29T07:06Z)

> **SUPERSEDED / CORRECTION (2026-11-29T07:06Z, [mac]).** The claim that this finding was "fixed at
> `fc01401f8`" is **not true** and is retained below only as the historical record. The `fc01401f8`
> change routed only the 6 direct env **mutators** through the lock. On re-verification at that exact
> head, CodeRabbit did **not** mark the finding addressed (review comment `4730394217`, review
> `6101817062`, state `COMMENTED`):
>
> > In `crates/jcode-terminal-launch/src/lib.rs`, Line 1419, `no_terminal_available_returns_ok_false`
> > does not acquire the lock. Its call to `spawn_command_in_new_terminal_with` reads `JCODE_TERMINAL`
> > and other ambient variables while `EnvBaseline` can modify them in another test... I could not
> > mark the finding as addressed yet.
>
> Coordinator measurement at `fc01401f8` found **6 tests hold the lock and 12 do not** but still
> call env-observing entry points, including `no_terminal_available_returns_ok_false` at `lib.rs:1419`.
> The real defect class is that a test which **observes** process env through production code races a
> mutator exactly as badly as a second mutator; the rule is that every test which mutates **or
> observes** process env must hold the one crate-wide lock. A superseding fix is in flight on PR #425;
> the durable class is tracked in issue #434. This addendum now records the **rejection**, not a
> resolution, and **no SHA here resolves the finding**.

### The finding, verbatim (comment `4730365135`, review `6101785335`)

> **Minor** · **Stability & Availability** · **Quick win** — "Share environment synchronization with
> the other terminal-launch tests." This test uses `client_env_unset_tests::ENV_LOCK`. Existing tests
> such as `snapshot_client_terminal_env_captures_set_vars_only` use a separate `tests::ENV_LOCK`.
> Parallel execution can therefore overlap this mutation with environment access in those tests.
> "Use one crate-wide lock covering environment access, or isolate these tests in separate processes.
> The restoration guard does not prevent concurrent access."

The finding is **valid** and was verified in source before any code changed: two `static ENV_LOCK`
declarations in one test binary are two different mutexes and serialize nothing. It also retro-explains
a prior lane's "34/37 in an ambient herdr shell, 37/37 under `env -u`" measurement, which had been
recorded as ambient contamination. It was not contamination; it was this defect.

### The fix — option 1, one crate-wide lock (commit `fc01401f8`) — SUPERSEDED (routed mutators only)

3 files, **+110/−45**, single commit, scoped staging verified with `git diff --cached --name-only`:

| File | Change |
|---|---|
| `crates/jcode-terminal-launch/src/test_env_lock.rs` (new, 93 LOC) | the single `static ENV_LOCK: Mutex<()>`, poisoning-safe `acquire()`, `TERMINAL_DETECTION_KEYS` (26 ambient vars), and `EnvBaseline` (saves + restores prior values on drop) |
| `crates/jcode-terminal-launch/src/lib.rs` (1579 LOC, cap 1681) | adds `#[cfg(all(test, unix))] pub(crate) mod test_env_lock;`; deletes its `static ENV_LOCK`; routes 3 env tests through `acquire()` + `EnvBaseline` |
| `crates/jcode-terminal-launch/src/client_env_unset_tests.rs` (131 LOC) | deletes its `static ENV_LOCK`; 3 tests take `acquire()`; `KcodeHomeGuard` kept unchanged |

Constraints honoured, all measured on the change: no `#[serial]`, no new dependency, no `#[ignore]`,
no assertion weakened (the ghostty test still asserts exactly `Some("ghostty")`), and no ratchet or
baseline file touched — `unwrap_or_default` in `lib.rs` is `1` at the parent `3c43f1231` and `1` here.

### Independent verification by the coordinator (not the worker's report)

The worker's claims were re-measured rather than accepted:

| Claim | Independent measurement | Verdict |
|---|---|---|
| head is `fc01401f8` | `git rev-parse HEAD` = `origin/…` = `git ls-remote` = GitHub `headRefOid` | PASS, 4-way identity |
| one lock only | `grep -c 'static ENV_LOCK' src/*.rs` → `test_env_lock.rs:1`, all five others `0` | PASS |
| suite green **without** `env -u` | this shell is genuinely herdr-hosted (`HERDR_ENV`, `HERDR_PANE_ID`, `TERM_PROGRAM` all set); `cargo test -p jcode-terminal-launch` ×2 → `37 passed; 0 failed` each | PASS |
| gates | code-size / test-size / swallowed-error / `cargo fmt --check` / `git diff --check` all rc 0 | PASS |
| budget | `lib.rs` 1579 LOC vs cap 1681 | PASS |

### The one claim that is NOT met, stated plainly

A **forced two-lock interleaving RED is `NOT_ACHIEVABLE`** for this change. No scheduler harness was
built that provably forces thread A in one module to mutate process env while thread B in the other
reads it, so no red-then-green pair exists for the interleaving itself. What exists instead:

1. the mechanical single-declaration invariant (`grep -c` == 1), which is exactly the property whose
   absence was the defect; and
2. the ambient-shell suite going from a **deterministic 34/37** to a **stable 37/37** across 7 runs,
   which is the observable failure the reviewer's separate-process alternative would also have to fix.

This is recorded as a gap, not papered over. The review reply states it in the same terms.

### The thread disposition

Reply posted to the finding thread: `discussion_r4730391160` on comment `4730365135`
(`https://github.com/KooshaPari/KCode/pull/425#discussion_r4730391160`). It states the fix, the
mechanical invariant, the ambient-shell evidence, the `NOT_ACHIEVABLE` gap, and asks for re-review at
`fc01401f8`.

### Gate state after this commit

`CHANGES_REQUESTED` from review `6101785335` is still the latest review verdict (it is pinned to
`3c43f1231`). A new head does not clear it: a **fresh review at `fc01401f8`** is required, which is why
the reply explicitly requests one. `mergeStateStatus` moved `CLEAN` → `BLOCKED` purely because the new
head's CI had not finished (4 jobs pending at the time of writing). CI is not the gate; the review is.
