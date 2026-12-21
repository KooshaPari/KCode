//! Portable state model for an optional spatial desktop canvas.
//!
//! This crate intentionally has no GPUI dependency. A GPUI client can own an
//! `Entity<CanvasState>` and bind the model operations to `on_drag`/`on_drop`
//! as described in `docs/desktop-canvas-design.md`.

use serde::{Deserialize, Serialize};

/// Stable identifier for an item. GPUI entity ids are process-local and must
/// not be used here if layout state is synchronized between processes.
pub type ItemId = u64;
pub type PaneId = u64;
pub type WindowId = u64;

const FINAL_MOVE_PROMPT: &str =
    "Continue by completing the work this move needs before doing anything else.";

/// Kind of item shown in a canvas tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Chat,
    File,
    Document,
    Other,
}

/// An opaque item plus presentation metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasItem {
    pub id: ItemId,
    pub title: String,
    pub kind: ItemKind,
}

impl CanvasItem {
    pub fn new(id: ItemId, title: impl Into<String>, kind: ItemKind) -> Self {
        Self {
            id,
            title: title.into(),
            kind,
        }
    }
}

/// A tab strip or pane body can be a drop target. `NewPane` and `AppWindow`
/// create a new area instead of reusing an existing pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DropTarget {
    TabStrip { pane: PaneId, index: usize },
    PaneBody { pane: PaneId },
    NewPane,
    AppWindow { window: WindowId },
}

/// One pane owns an ordered tab list and an active tab.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneState {
    pub id: PaneId,
    pub tabs: Vec<CanvasItem>,
    pub active_index: Option<usize>,
}

impl PaneState {
    pub fn new(id: PaneId) -> Self {
        Self {
            id,
            tabs: Vec::new(),
            active_index: None,
        }
    }

    pub fn active(&self) -> Option<&CanvasItem> {
        self.active_index.and_then(|i| self.tabs.get(i))
    }

    pub fn position(&self, item_id: ItemId) -> Option<usize> {
        self.tabs.iter().position(|item| item.id == item_id)
    }

    fn insert(&mut self, index: usize, item: CanvasItem) {
        let index = index.min(self.tabs.len());
        self.tabs.insert(index, item);
        self.active_index = Some(index);
    }

    fn remove(&mut self, item_id: ItemId) -> Option<(usize, CanvasItem)> {
        let index = self.position(item_id)?;
        let item = self.tabs.remove(index);
        self.active_index = match self.active_index {
            Some(active) if active == index && !self.tabs.is_empty() => {
                Some(active.min(self.tabs.len() - 1))
            }
            Some(active) if active > index => Some(active - 1),
            other => other.filter(|_| !self.tabs.is_empty()),
        };
        Some((index, item))
    }
}

/// Canvas layout state. The toggle never destroys panes or tabs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasState {
    pub enabled: bool,
    pub panes: Vec<PaneState>,
    pub next_pane_id: PaneId,
    pub next_item_id: ItemId,
}

impl CanvasState {
    pub fn new() -> Self {
        Self {
            enabled: false,
            panes: Vec::new(),
            next_pane_id: 1,
            next_item_id: 1,
        }
    }

    pub fn toggle(&mut self) -> bool {
        self.enabled = !self.enabled;
        self.enabled
    }

    pub fn new_pane(&mut self) -> PaneId {
        let id = self.next_pane_id;
        self.next_pane_id += 1;
        self.panes.push(PaneState::new(id));
        id
    }

    pub fn ensure_pane(&mut self) -> PaneId {
        if self.panes.is_empty() {
            self.new_pane()
        } else {
            self.panes[0].id
        }
    }

    pub fn pane(&self, id: PaneId) -> Option<&PaneState> {
        self.panes.iter().find(|pane| pane.id == id)
    }

    pub fn open_item(&mut self, title: impl Into<String>, kind: ItemKind) -> (PaneId, ItemId) {
        let pane_id = self.ensure_pane();
        let item_id = self.next_item_id;
        self.next_item_id += 1;
        let Some(pane) = self.panes.iter_mut().find(|pane| pane.id == pane_id) else {
            return (pane_id, item_id);
        };
        let index = pane.tabs.len();
        pane.insert(index, CanvasItem::new(item_id, title, kind));
        (pane_id, item_id)
    }

    /// Move an item to a drop target. Returns false when the item or target
    /// does not exist. A `NewPane` or `AppWindow` target creates a new area,
    /// so there is no fixed limit on drop areas.
    pub fn drop_item(&mut self, item_id: ItemId, target: DropTarget) -> bool {
        if !self.item_exists(item_id) {
            return false;
        }

        match target {
            DropTarget::TabStrip { pane, index } => {
                let Some((source_pane, source_index, item)) = self.remove_item(item_id) else {
                    return false;
                };
                let Some(pane_state) = self.panes.iter_mut().find(|p| p.id == pane) else {
                    self.restore_item(source_pane, source_index, item);
                    return false;
                };
                pane_state.insert(index, item);
                true
            }
            DropTarget::PaneBody { pane } => {
                if !self.panes.iter().any(|p| p.id == pane) {
                    return false;
                }
                let Some((_, _, item)) = self.remove_item(item_id) else {
                    return false;
                };
                if let Some(pane_state) = self.panes.iter_mut().find(|p| p.id == pane) {
                    let index = pane_state.tabs.len();
                    pane_state.insert(index, item);
                    true
                } else {
                    false
                }
            }
            DropTarget::NewPane | DropTarget::AppWindow { .. } => {
                let Some((source_pane, source_index, item)) = self.remove_item(item_id) else {
                    return false;
                };
                self.new_pane();
                let Some(pane_state) = self.panes.last_mut() else {
                    self.restore_item(source_pane, source_index, item);
                    return false;
                };
                pane_state.insert(0, item);
                true
            }
        }
    }

    fn item_exists(&self, item_id: ItemId) -> bool {
        self.panes
            .iter()
            .any(|pane| pane.position(item_id).is_some())
    }

    fn remove_item(&mut self, item_id: ItemId) -> Option<(PaneId, usize, CanvasItem)> {
        for pane in &mut self.panes {
            if let Some((index, item)) = pane.remove(item_id) {
                return Some((pane.id, index, item));
            }
        }
        None
    }

    /// Put an item back where it came from after a failed drop. The original
    /// pane and tab index are authoritative; the item id is not a position.
    fn restore_item(&mut self, pane_id: PaneId, index: usize, item: CanvasItem) {
        if let Some(pane) = self.panes.iter_mut().find(|pane| pane.id == pane_id) {
            pane.insert(index, item);
            return;
        }
        let pane_id = self.new_pane();
        let Some(pane) = self.panes.last_mut() else {
            self.panes.push(PaneState::new(pane_id));
            if let Some(pane) = self.panes.last_mut() {
                pane.insert(0, item);
            }
            return;
        };
        pane.insert(0, item);
    }
}

/// Cross-machine move mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveMode {
    CopySession,
    FreshWithHandoff,
}

impl MoveMode {
    pub fn handoff_prefix(self) -> &'static str {
        match self {
            Self::CopySession => "Continue this copied session on the destination machine.",
            Self::FreshWithHandoff => "Start a fresh session using this handoff summary.",
        }
    }
}

/// Request emitted for herdr-revive to deliver. It contains no secrets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionMoveRequest {
    pub source_session_id: String,
    pub destination_machine: String,
    pub mode: MoveMode,
    pub handoff_prompt: String,
}

/// Always appends the final work prompt so a move never ends at handoff only.
pub fn move_prompt(mode: MoveMode, handoff: impl Into<String>) -> String {
    format!(
        "{}\n{}\n{}",
        mode.handoff_prefix(),
        handoff.into(),
        FINAL_MOVE_PROMPT
    )
}
