use crate::{AskSource, CanvasState, DropTarget, ItemKind, MoveMode, NativeChatView, move_prompt};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static TEST_ID: AtomicU64 = AtomicU64::new(0);

fn temp_path(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let unique = TEST_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "jcode-desktop-canvas-{name}-{nanos}-{unique}.jsonl"
    ))
}

#[test]
fn canvas_toggle_preserves_layout() {
    let mut canvas = CanvasState::new();
    assert!(!canvas.enabled);
    let (pane, item) = canvas.open_item("chat", ItemKind::Chat);
    assert!(canvas.toggle());
    assert!(!canvas.toggle());
    assert_eq!(canvas.pane(pane).unwrap().active().unwrap().id, item);
}

#[test]
fn tab_strip_drop_moves_item_and_activates_it() {
    let mut canvas = CanvasState::new();
    let (source_pane, item) = canvas.open_item("chat", ItemKind::Chat);
    canvas.open_item("notes", ItemKind::Document);
    let target_pane = canvas.new_pane();
    canvas.open_item("other", ItemKind::Other);

    assert!(canvas.drop_item(
        item,
        DropTarget::TabStrip {
            pane: target_pane,
            index: 0,
        }
    ));

    assert!(canvas.pane(source_pane).unwrap().position(item).is_none());
    assert_eq!(canvas.pane(target_pane).unwrap().active().unwrap().id, item);
}

#[test]
fn drop_to_new_area_has_no_fixed_limit() {
    let mut canvas = CanvasState::new();
    let (_, first) = canvas.open_item("first", ItemKind::Chat);
    assert!(canvas.drop_item(first, DropTarget::NewPane));

    for _ in 0..16 {
        let (pane, item) = canvas.open_item("next", ItemKind::Chat);
        assert_eq!(pane, 1);
        assert!(canvas.drop_item(
            item,
            DropTarget::AppWindow {
                window: canvas.panes.len() as u64
            }
        ));
    }

    assert_eq!(canvas.panes.len(), 18);
    assert!(canvas.panes.iter().skip(1).all(|pane| pane.tabs.len() == 1));
}

#[test]
fn unknown_drop_target_does_not_remove_item() {
    let mut canvas = CanvasState::new();
    let (_, item) = canvas.open_item("chat", ItemKind::Chat);
    assert!(!canvas.drop_item(item, DropTarget::PaneBody { pane: 999 }));
    assert_eq!(canvas.panes[0].tabs.len(), 1);
}

#[test]
fn unknown_drop_target_restores_original_position() {
    let mut canvas = CanvasState::new();
    canvas.open_item("first", ItemKind::Chat);
    let (_, item) = canvas.open_item("second", ItemKind::Chat);

    assert!(!canvas.drop_item(
        item,
        DropTarget::TabStrip {
            pane: 999,
            index: 0
        }
    ));
    let pane = canvas.pane(1).unwrap();
    assert_eq!(pane.tabs.len(), 2);
    assert_eq!(pane.position(item), Some(1));
    assert_eq!(pane.active().unwrap().id, item);
}

#[test]
fn move_prompt_always_ends_with_work_instruction() {
    for mode in [MoveMode::CopySession, MoveMode::FreshWithHandoff] {
        let prompt = move_prompt(mode, "handoff body");
        assert!(prompt.contains("handoff body"));
        assert!(prompt.ends_with(
            "Continue by completing the work this move needs before doing anything else."
        ));
    }
}

#[test]
fn native_chat_extracts_and_ranks_major_asks() {
    let path = temp_path("journal");
    fs::write(
        &path,
        concat!(
            "{}\n",
            "{\"text\":\"Please implement the canvas toggle\"}\n",
            "{ bad json }\n",
            "{\"text\":\"minor note\"}\n",
            "{\"content\":\"fix the native chat view\"}\n"
        ),
    )
    .unwrap();

    let view = NativeChatView::load("session-1", &path).unwrap();
    assert_eq!(view.session_id(), "session-1");
    assert_eq!(view.records_read(), 4);
    assert_eq!(view.records_skipped(), 1);
    let asks = view.asks();
    assert_eq!(asks.len(), 2);
    assert_eq!(asks[0].text, "Please implement the canvas toggle");
    assert_eq!(asks[1].text, "fix the native chat view");
    assert!(asks.iter().any(|ask| ask.source == AskSource::Journal));

    fs::remove_file(path).ok();
}

#[test]
fn attached_document_asks_join_the_same_native_view() {
    let path = temp_path("empty");
    let mut view = NativeChatView::load("session-2", &path).unwrap();
    view.add_text(
        "Please review the attached markdown design",
        AskSource::Attachment,
    );
    assert_eq!(view.asks().len(), 1);
    assert_eq!(view.asks()[0].source, AskSource::Attachment);
}
