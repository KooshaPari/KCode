//! Optional spatial canvas model and native chat view data layer.
//!
//! GPUI bindings live in the desktop client repository; this crate holds the
//! portable logic and tests. See `docs/desktop-canvas-design.md`.

mod model;
mod native_chat;

pub use model::{
    CanvasItem, CanvasState, DropTarget, ItemId, ItemKind, MoveMode, PaneId, PaneState,
    SessionMoveRequest, WindowId, move_prompt,
};
pub use native_chat::{AskSource, MajorAsk, NativeChatView};

#[cfg(test)]
mod tests;
