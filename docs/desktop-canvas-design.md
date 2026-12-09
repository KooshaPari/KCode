# Optional spatial canvas for jcode desktop

Status: design plus narrow implementation slice  
Date: 2026-12-09

## Scope reality check

This repository (`E:\koosh\CodeProjects\jcode`) is the Rust CLI/TUI workspace. Its
`crates/jcode-desktop-open` helper only opens URLs and reveals paths. It has no
GPUI crate, no GPUI dependency, and no desktop window shell in the current
workspace. `docs/IOS_APP.md` says the Rust/GPUI client lives in the separate
`jcode-mobile` repository. Therefore this change implements the portable state
model and journal reader in this repo and documents the GPUI binding that the
desktop client must add. It does not pretend that this repository renders GPUI.

## Research evidence

Primary sources consulted:

- Zed GPUI README: https://raw.githubusercontent.com/zed-industries/zed/main/crates/gpui/README.md
  - GPUI is pre-1.0 and recommends reading Zed source for current API usage.
  - A standalone app creates `Application` with `gpui_platform::application()`,
    starts it with `Application::run()`, and creates windows with
    `App::open_window()`.
  - Entities are the shared state mechanism; views are entities implementing
    `Render`; elements are the low-level building blocks.
- Zed GPUI `div.rs`: https://raw.githubusercontent.com/zed-industries/zed/main/crates/gpui/src/elements/div.rs
  - `Interactivity::on_drag(value, constructor)` starts a typed drag and creates
    the drag preview view.
  - `Interactivity::on_drop(listener)` receives a typed drop.
  - `Interactivity::can_drop(predicate)` filters whether a drop targets an
    element.
  - `Interactivity::on_drag_move(listener)` tracks movement for custom drag UIs.
  - `Interactivity::external_drag_payload(resolver)` resolves a platform payload
    when a drag leaves the window. This is the intended cross-window/cross-app
    seam.
  - The docs explicitly say GPUI does not provide stateful drag as a single
    gesture API; these building blocks compose it.
- Zed workspace `pane.rs`: https://raw.githubusercontent.com/zed-industries/zed/main/crates/workspace/src/pane.rs
  - `Pane` owns `items`, an `active_item_index`, a `drag_split_direction`, and
    drop predicates (`can_drop_predicate`, `can_split_predicate`).
  - `DraggedTab` carries the source pane, item, source index, detail and active
    state.
  - Pane events include `AddItem`, `ActivateItem`, `Split`, `JoinAll` and
    `JoinIntoNext`, which is the vocabulary a canvas adapter can mirror.

These sources establish that a Ghostty/VS Code style canvas should be a
normal GPUI entity tree: one root view per window, `Pane` entities holding tab
items, and typed drag values moving between panes and windows. Multi-window
movement uses `App::open_window()` plus `external_drag_payload()` at the window
boundary.

## Product shape

The canvas is optional and off by default. When enabled:

1. Panes and tabs open on an implicit canvas. Each drop area accepts a move:
   tab strip, empty space beside tabs, a pane splitter zone, or an app window.
2. A drop onto a tab strip inserts at the computed index. A drop onto a pane
   body or empty space creates or reuses a pane and opens the item there.
3. There is no fixed maximum number of areas. Each additional area is another
   pane or window entry in the canvas model.
4. Moving a chat between machines has two modes:
   - `CopySession`: copy the session snapshot and journal, then append a final
     prompt asking the destination agent to continue the work the move needs.
   - `FreshWithHandoff`: start a fresh session seeded with a handoff prompt, then
     append the same final work prompt.
5. Native process rendering replaces screen-scrape TUI for processes herdr
   supports. The renderer reads session journals directly and surfaces major
   asks from the current chat, absorbed chats, large pastes, markdown and
   attached documents.

## Implemented slice in this repository

New crate: `crates/jcode-desktop-canvas`.

The crate is dependency-light and headless so it builds in this CLI/TUI
workspace:

- `CanvasState` owns panes and a boolean `canvas_enabled`. Toggle does not
  destroy state.
- `PaneState` owns an ordered tab list and active tab.
- `CanvasItem` is an opaque item id plus title and kind (`Chat`, `File`,
  `Document`, `Other`).
- `DropTarget` supports `TabStrip { pane, index }`, `PaneBody { pane }`,
  `NewPane`, and `AppWindow { window }`.
- `drop_item` removes the item from its source pane unless the target is a
  `NewPane` copy, inserts at the target, activates it, and succeeds even when
  the number of panes keeps growing. This is the model behind unlimited areas.
- `MoveMode` and `move_prompt` implement the two cross-machine moves and always
  append the final work prompt. No session bytes are copied by the model; the
  transport is an interface point for herdr/t-rex.
- `NativeChatView` reads a `.journal.jsonl` file, tolerates blank/corrupt lines,
  extracts user asks from journal records and snapshot text, and ranks them for
  display. It treats markdown/paste/document attachments as text records until a
  renderer adapter is supplied by the GPUI client.

### GPUI adapter contract (for `jcode-mobile` / desktop client)

Map these model operations onto the GPUI APIs cited above:

| Model | GPUI binding |
|---|---|
| `CanvasState` | `Entity<CanvasState>` owned by the app |
| `PaneState` | `Entity<PaneState>` with `FocusHandle` |
| tab item | `on_drag(item_id, |_, _, window, cx| tab_preview(...))` |
| `DropTarget::TabStrip` | `on_drop` plus `can_drop` on the tab strip element |
| `DropTarget::PaneBody` / `NewPane` | `on_drop` on the pane body and empty-canvas div |
| `AppWindow` | `external_drag_payload` + `App::open_window()` + platform drop payload |
| `NativeChatView::asks` | `Render` implementation over the extracted ask list |

Keep `CanvasState` free of GPUI types so the same logic is testable in this repo
and reusable from the desktop client.

## Interface points for related lanes

### herdr-revive owner chat

The herdr-revive lane owns owner-chat continuity on another machine. The canvas
must not invent a new transport. It emits a `SessionMoveRequest` containing:

- source session id and journal path
- destination machine id
- `MoveMode`
- appended final prompt from `move_prompt`

herdr-revive supplies delivery and acknowledgement. On success it returns the
destination session id; the canvas tab then retargets to that session without a
quit/resume cycle.

### t-rex (`herdr-mods` plugin/state-sync)

t-rex owns plugin lifecycle and state sync. Interface points:

- `canvas.enabled` and pane layout are ordinary synced state. Use opaque layout
  IDs, not GPUI `EntityId`, because entity ids are process-local.
- Drag operations publish a `MoveIntent` with source area, destination area,
  item id and monotonically increasing revision. t-rex resolves conflicts by
  revision.
- Cross-machine `CopySession` passes a content-addressed snapshot reference to
  t-rex state-sync. Secrets never enter canvas state.
- Process capability discovery (which processes can render natively) comes from
  herdr/t-rex; the canvas only receives a `supported: bool` capability flag per
  process.

## Safety and limits

- Canvas state is local and serializable. No live credentials or raw secrets.
- Journal parsing is bounded per line and skips malformed records rather than
  failing the view.
- Attachments are represented by path and extracted text preview; the GPUI
  client owns document rendering.
- This slice does not add GPUI to the workspace, does not implement OS window
  dragging, and does not claim a running desktop UI was exercised.
