//! End-to-end user acceptance test driven through the real UI state machine
//! using a real-world map as the starting document.

use std::fs;
use std::path::Path;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mindmap_app::app::{Action, AppState, ColorTarget};
use mindmap_fs::SettingsStore;
use mindmap_model::Color;
use tempfile::TempDir;

fn reference_map() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("reference")
        .join("maps")
        .join("sample.mm")
}

fn type_text(harness: &mut Harness<'_, AppState>, text: &str) {
    harness
        .input_mut()
        .events
        .push(eframe::egui::Event::Text(text.to_string()));
}

fn make_harness(state: AppState) -> Harness<'static, AppState> {
    Harness::builder()
        .with_size(Vec2::new(1280.0, 800.0))
        .build_ui_state(|ui, state: &mut AppState| state.show(ui), state)
}

#[test]
fn user_acceptance_journey_on_realistic_map() {
    let source_map = reference_map();
    if !source_map.exists() {
        return;
    }
    let dir: TempDir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    fs::create_dir_all(&config).unwrap();
    let map_path = dir.path().join("accepted.mm");
    fs::copy(&source_map, &map_path).unwrap();

    // 1. Launch with an existing realistic .mm file.
    let store = SettingsStore::new(config.join("settings.json"));
    let state = AppState::launch(store.clone(), config.clone(), Some(map_path.clone())).unwrap();
    assert_eq!(state.window_title(), "accepted.mm — mind-my-business");
    assert!(!state.editor.dirty());
    assert_eq!(state.editor.selection, state.editor.doc.root_id());
    let mut harness = make_harness(state);
    harness.run();
    harness.get_by_label("File");
    harness.get_by_label("100%");
    let original_nodes = harness.state().editor.doc.node_count();
    let original_unknown: usize = harness
        .state()
        .editor
        .doc
        .iter()
        .map(|(_, n)| n.unknown_children.len())
        .sum();
    assert!(
        original_unknown > 0,
        "style definitions must be preserved on load"
    );

    // 2. Add a child and type multi-line text.
    harness.key_press(Key::Tab);
    harness.run();
    type_text(&mut harness, "Milestone 1");
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    harness.run();
    type_text(&mut harness, "Details line");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let root = harness.state().editor.doc.root_id();
    let milestone = harness.state().editor.doc.children(root)[0];
    assert_eq!(
        harness.state().editor.doc.expect_node(milestone).text,
        "Milestone 1\nDetails line"
    );
    assert!(harness.state().editor.dirty());
    assert!(harness.state().window_title().starts_with('*'));

    // 3. Color background through palette and edge color through hex.
    let ctx = harness.ctx.clone();
    harness
        .state_mut()
        .perform_action(Action::ColorDialog(ColorTarget::Background), &ctx);
    harness.run();
    harness.get_by_label("Yellow").click();
    harness.run();
    harness.get_by_label("Apply").click();
    harness.run();
    assert_eq!(
        harness
            .state()
            .editor
            .doc
            .expect_node(milestone)
            .background_color,
        Some(Color::rgb(0xFD, 0xD8, 0x35))
    );
    harness
        .state_mut()
        .perform_action(Action::ColorDialog(ColorTarget::Edge), &ctx);
    harness.run();
    harness.get_by_label("Hex color").focus();
    harness.run();
    harness
        .get_by_label("Hex color")
        .set_text_value_accesskit("#1565c0");
    harness.run();
    harness.get_by_label("Apply").click();
    harness.run();
    assert_eq!(
        harness.state().editor.doc.expect_node(milestone).edge_color,
        Some(Color::rgb(0x15, 0x65, 0xC0))
    );

    // 4. Add a second branch and reorder via keyboard shortcut.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(root, now);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    type_text(&mut harness, "Second branch");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let second = harness.state().editor.doc.children(root)[1];
    assert_eq!(
        harness.state().editor.doc.expect_node(second).text,
        "Second branch"
    );
    harness.key_press_modifiers(Modifiers::COMMAND, Key::ArrowUp);
    harness.run();
    assert_eq!(
        harness.state().editor.doc.children(root),
        &[second, milestone]
    );
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(
        harness.state().editor.doc.children(root),
        &[milestone, second]
    );

    // 5. Add a grandchild, navigate to parent, fold and unfold.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(milestone, now);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    type_text(&mut harness, "Subtask");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let subtask = harness.state().editor.selection;
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().editor.selection, milestone);
    harness.key_press(Key::Space);
    harness.run();
    assert!(harness.state().editor.doc.expect_node(milestone).folded);
    harness.key_press(Key::Space);
    harness.run();
    assert!(!harness.state().editor.doc.expect_node(milestone).folded);
    assert!(harness.state().editor.doc.contains(subtask));

    // 6. Zoom controls.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Equals);
    harness.run();
    assert_eq!(harness.state().editor.viewport.zoom, 1.25);
    harness.get_by_label("125%");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num0);
    harness.run();
    assert_eq!(harness.state().editor.viewport.zoom_percent(), 100);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    harness.run();
    assert!(harness.state().editor.viewport.zoom <= 1.0);

    // 7. Save through the shortcut and verify file content, backup, and reopen.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::S);
    harness.run();
    let state = harness.state();
    assert!(!state.editor.dirty());
    assert_eq!(state.dialog, None);
    assert_eq!(state.window_title(), "accepted.mm — mind-my-business");
    assert!(dir.path().join("accepted.mm.bak").exists());
    let saved = fs::read_to_string(&map_path).unwrap();
    assert!(saved.contains("Milestone 1"));
    assert!(saved.contains("Second branch"));
    assert!(saved.contains("Subtask"));
    assert!(saved.contains("#1565c0"));
    let reparsed = mindmap_format::parse_bytes(saved.as_bytes()).unwrap();
    assert!(reparsed.document.node_count() >= original_nodes + 3);
    let saved_unknown: usize = reparsed
        .document
        .iter()
        .map(|(_, n)| n.unknown_children.len())
        .sum();
    assert!(
        saved_unknown >= original_unknown,
        "unsupported content preserved"
    );
    let reopened = AppState::launch(store, config, Some(map_path.clone())).unwrap();
    assert_eq!(
        reopened.editor.doc.node_count(),
        reparsed.document.node_count()
    );
    assert!(!reopened.editor.dirty());
    let reopened_root = reopened.editor.doc.root_id();
    assert!(
        reopened
            .editor
            .doc
            .children(reopened_root)
            .iter()
            .any(|id| reopened.editor.doc.expect_node(*id).text == "Milestone 1\nDetails line")
    );

    // 8. Quit cleanly from the reopened document.
    let mut harness2 = make_harness(reopened);
    harness2.run();
    let ctx2 = harness2.ctx.clone();
    harness2.state_mut().perform_action(Action::Quit, &ctx2);
    assert!(harness2.state().exit_requested);
}
