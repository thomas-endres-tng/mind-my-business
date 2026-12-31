//! Headless UI smoke tests driving the real AppState through egui_kittest.

use std::fs;

use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use mindmap_app::app::{Action, AppState, ColorTarget, Dialog, SaveOutcome};
use mindmap_fs::SettingsStore;
use mindmap_model::{Color, NodeId, Side};
use tempfile::TempDir;

fn make_state(dir: &TempDir) -> AppState {
    let cfg = dir.path().join("config");
    fs::create_dir_all(&cfg).unwrap();
    AppState::new(SettingsStore::new(cfg.join("settings.json")), cfg)
}

fn make_harness(state: AppState) -> Harness<'static, AppState> {
    Harness::builder()
        .with_size(Vec2::new(1024.0, 768.0))
        .build_ui_state(|ui, state: &mut AppState| state.show(ui), state)
}

fn type_text(harness: &mut Harness<'_, AppState>, text: &str) {
    harness
        .input_mut()
        .events
        .push(Event::Text(text.to_string()));
}

fn pointer_click(harness: &mut Harness<'_, AppState>, pos: Pos2, button: PointerButton) {
    let events = &mut harness.input_mut().events;
    events.push(Event::PointerMoved(pos));
    events.push(Event::PointerButton {
        pos,
        button,
        pressed: true,
        modifiers: Modifiers::default(),
    });
    events.push(Event::PointerButton {
        pos,
        button,
        pressed: false,
        modifiers: Modifiers::default(),
    });
}

#[test]
fn renders_new_map_menus_and_status_bar() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    harness.get_by_label("File");
    harness.get_by_label("Edit");
    harness.get_by_label("View");
    harness.get_by_label("Help");
    harness.get_by_label("100%");
    let state = harness.state();
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "New Mindmap"
    );
    assert!(state.last_canvas_rect.is_some());
}

#[test]
fn keyboard_create_edit_commit_and_undo_redo() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();

    harness.key_press(Key::Tab);
    harness.run();
    assert!(harness.state().editor.is_editing());
    let new_id = harness.state().editor.selected_id();
    assert_eq!(
        new_id,
        harness
            .state()
            .editor
            .doc()
            .children(harness.state().editor.doc().root_id())[0]
    );

    type_text(&mut harness, "Child one");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let state = harness.state();
    assert!(!state.editor.is_editing());
    let root = state.editor.doc().root_id();
    assert_eq!(state.editor.doc().children(root).len(), 1);
    let child = state.editor.doc().children(root)[0];
    assert_eq!(state.editor.doc().expect_node(child).text, "Child one");
    assert!(state.editor.dirty());
    assert!(state.window_title().starts_with('*'));

    // Undo removes the created node in one step.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(harness.state().editor.doc().children(root).len(), 0);
    assert!(!harness.state().editor.dirty());

    // Redo restores it.
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    harness.run();
    assert_eq!(harness.state().editor.doc().children(root).len(), 1);
    assert_eq!(
        harness
            .state()
            .editor
            .doc()
            .expect_node(harness.state().editor.doc().children(root)[0])
            .text,
        "Child one"
    );
}

#[test]
fn f2_edit_replaces_selected_text() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    harness.key_press(Key::F2);
    harness.run();
    assert!(harness.state().editor.is_editing());
    type_text(&mut harness, "Renamed");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let state = harness.state();
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "Renamed"
    );
    assert_eq!(state.editor.undo_len(), 1);
}

#[test]
fn escape_cancels_edit_and_canvas_shortcuts_ignore_editing_keys() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    harness.key_press(Key::F2);
    harness.run();
    type_text(&mut harness, "Changed");
    harness.run();
    // Space should insert into editor, not toggle folding; Arrow keys should edit text.
    harness.key_press(Key::Space);
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.state().editor.is_editing());
    let state = harness.state();
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "New Mindmap"
    );
    assert!(!state.editor.dirty());
}

#[test]
fn color_dialog_palette_apply_and_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    let ctx = harness.ctx.clone();
    harness
        .state_mut()
        .perform_action(Action::ColorDialog(ColorTarget::Text), &ctx);
    harness.run();
    harness.get_by_label("Red").click();
    harness.run();
    harness.get_by_label("Apply").click();
    harness.run();
    let state = harness.state();
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text_color,
        Some(Color::rgb(0xE5, 0x39, 0x35))
    );
    assert!(state.dialog.is_none());
    assert!(state.editor.dirty());

    // Cancel leaves color unchanged even after picking another swatch.
    harness
        .state_mut()
        .perform_action(Action::ColorDialog(ColorTarget::Background), &ctx);
    harness.run();
    harness.get_by_label("Blue").click();
    harness.run();
    harness.get_by_label("Cancel").click();
    harness.run();
    let state = harness.state();
    assert!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .background_color
            .is_none()
    );
    assert!(state.dialog.is_none());
}

#[test]
fn color_dialog_invalid_hex_shows_error_and_disables_apply() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    let ctx = harness.ctx.clone();
    harness
        .state_mut()
        .perform_action(Action::ColorDialog(ColorTarget::Text), &ctx);
    harness.run();
    // Mutate dialog state as if invalid text were typed, then render.
    if let Some(Dialog::Color(c)) = harness.state_mut().dialog.as_mut() {
        c.hex = "#xy".into();
        c.error = Some("Use #rrggbb, for example #1A2B3C".into());
        c.selected = None;
    }
    harness.run();
    harness.get_by_label("Use #rrggbb, for example #1A2B3C");
    let apply = harness.get_by_label("Apply");
    assert!(apply.accesskit_node().is_disabled());
    // Escape closes without applying.
    harness.key_press(Key::Escape);
    harness.run();
    assert!(harness.state().dialog.is_none());
    let state = harness.state();
    assert!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text_color
            .is_none()
    );
}

#[test]
fn fold_toggle_space_and_status_zoom_controls() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    // Root -> Child -> Grandchild
    let child = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Child");
    state.editor.commit_edit(now);
    let grand = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Grandchild");
    state.editor.commit_edit(now);
    state.editor.select_node(child, 0);
    let mut harness = make_harness(state);
    harness.run();
    harness.key_press(Key::Space);
    harness.run();
    assert!(harness.state().editor.doc().expect_node(child).folded);
    // Zoom in shortcut.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Equals);
    harness.run();
    assert_eq!(harness.state().editor.viewport.zoom, 1.25);
    harness.get_by_label("125%");
    // Click status bar zoom to reset to 100%.
    harness.get_by_label("125%").click();
    harness.run();
    assert_eq!(harness.state().editor.viewport.zoom, 1.0);
    // Fit to window shortcut.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    harness.run();
    assert!(harness.state().editor.viewport.zoom <= 1.0);
    let _ = grand;
}

#[test]
fn unsaved_prompt_cancel_and_dont_save_buttons() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let _ = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Dirty node");
    state.editor.commit_edit(now);
    state.autosave_now().unwrap();
    let recovery_path = mindmap_fs::untitled_autosave_path(&state.config_dir);
    assert!(recovery_path.exists());
    let mut harness = make_harness(state);
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().perform_action(Action::New, &ctx);
    harness.run();
    harness.get_by_label("Save changes?");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.state().dialog.is_none());
    assert_eq!(harness.state().editor.doc().node_count(), 2);
    assert!(harness.state().editor.dirty());

    harness.state_mut().perform_action(Action::New, &ctx);
    harness.run();
    harness.get_by_label("Don't Save").click();
    harness.run();
    let state = harness.state();
    assert!(state.dialog.is_none());
    assert_eq!(state.editor.doc().node_count(), 1);
    assert!(!state.editor.dirty());
    assert_eq!(state.window_title(), "Untitled — mind-my-business");
    assert!(
        !recovery_path.exists(),
        "Don't Save + New must remove the old autosave"
    );
}

#[test]
fn error_dialog_dismiss_and_shortcuts_about_dialogs() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    state.dialog = Some(Dialog::Error(mindmap_app::app::ErrorDialogState {
        summary: "Could not open bad.mm".into(),
        details: "malformed XML at line 1".into(),
    }));
    let mut harness = make_harness(state);
    harness.run();
    harness.get_by_label("Something went wrong");
    harness.get_by_label("Could not open bad.mm");
    harness.get_by_label("OK").click();
    harness.run();
    assert!(harness.state().dialog.is_none());

    let ctx = harness.ctx.clone();
    harness
        .state_mut()
        .perform_action(Action::ShowShortcuts, &ctx);
    harness.run();
    harness.get_by_label("Keyboard Shortcuts");
    harness.get_by_label("Close").click();
    harness.run();
    assert!(harness.state().dialog.is_none());

    harness.state_mut().perform_action(Action::ShowAbout, &ctx);
    harness.run();
    harness.get_by_label("mind-my-business");
    harness.get_by_label("OK").click();
    harness.run();
    assert!(harness.state().dialog.is_none());
}

#[test]
fn recovery_dialog_recover_and_discard() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map.mm");
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let _ = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Original");
    state.editor.commit_edit(now);
    assert_eq!(state.save_as_path(&path), SaveOutcome::Saved);
    let mut recovered = state.editor.doc().clone();
    let root = recovered.root_id();
    let child = recovered.children(root)[0];
    recovered.expect_node_mut(child).text = "Recovered".into();
    let autosave = mindmap_fs::autosave_path_for(&path);
    mindmap_fs::write_autosave(&autosave, &recovered).unwrap();
    state.open_file_direct(path.clone());
    let mut harness = make_harness(state);
    harness.run();
    harness.get_by_label("Recover unsaved changes?");
    harness.get_by_label("Recover").click();
    harness.run();
    let state = harness.state();
    assert!(state.editor.dirty());
    let root = state.editor.doc().root_id();
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().children(root)[0])
            .text,
        "Recovered"
    );
    assert!(autosave.exists());

    // Discard scenario.
    let mut state2 = make_state(&dir);
    state2.open_file_direct(path.clone());
    let mut harness2 = make_harness(state2);
    harness2.run();
    harness2.get_by_label("Discard").click();
    harness2.run();
    assert!(!autosave.exists());
    let state = harness2.state();
    assert!(!state.editor.dirty());
    let root = state.editor.doc().root_id();
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().children(root)[0])
            .text,
        "Original"
    );
}

#[test]
fn conflict_dialog_cancel_preserves_file_and_overwrite_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("conflict.mm");
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let _ = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("v1");
    state.editor.commit_edit(now);
    assert_eq!(state.save_as_path(&path), SaveOutcome::Saved);
    let _ = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("local");
    state.editor.commit_edit(now);
    let mut disk = fs::read_to_string(&path).unwrap();
    disk.push_str("\n<!-- external -->\n");
    fs::write(&path, &disk).unwrap();

    let mut harness = make_harness(state);
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().perform_action(Action::Save, &ctx);
    harness.run();
    harness.get_by_label("File changed on disk");
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.state().editor.dirty());
    assert!(fs::read_to_string(&path).unwrap().contains("external"));

    harness.state_mut().perform_action(Action::Save, &ctx);
    harness.run();
    harness.get_by_label("Overwrite").click();
    harness.run();
    assert!(!harness.state().editor.dirty());
    assert!(fs::read_to_string(&path).unwrap().contains("local"));
}

#[test]
fn canvas_click_selects_node_and_click_fold_indicator_toggles() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let root = state.editor.doc().root_id();
    let a = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("A");
    state.editor.commit_edit(now);
    let _a1 = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("A1");
    state.editor.commit_edit(now);
    state.editor.select_node(root, 0);
    let mut harness = make_harness(state);
    harness.run();
    let canvas = harness.state().last_canvas_rect.expect("canvas rect");
    let layout = harness.state().layout.clone();
    let rect_a = layout.rect(a).unwrap();
    let viewport = harness.state().editor.viewport.clone();
    let (sx, sy) = viewport.world_to_screen(rect_a.center_x() as f64, rect_a.center_y() as f64);
    let click = Pos2::new(canvas.left() + sx as f32, canvas.top() + sy as f32);
    pointer_click(&mut harness, click, PointerButton::Primary);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), a);

    // Click fold indicator of A (it has a child).
    let (icx, icy) = harness
        .state()
        .editor
        .fold_indicator_center(a, &harness.state().layout)
        .unwrap();
    let (isx, isy) = harness
        .state()
        .editor
        .viewport
        .world_to_screen(icx as f64, icy as f64);
    let indicator_pos = Pos2::new(canvas.left() + isx as f32, canvas.top() + isy as f32);
    pointer_click(&mut harness, indicator_pos, PointerButton::Primary);
    harness.run();
    assert!(harness.state().editor.doc().expect_node(a).folded);
    // Selection remains on A.
    assert_eq!(harness.state().editor.selected_id(), a);
}

#[test]
fn delete_and_undo_through_keyboard() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    type_text(&mut harness, "To delete");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let state = harness.state();
    let root = state.editor.doc().root_id();
    assert_eq!(state.editor.doc().children(root).len(), 1);
    // Selection is on the new child after commit.
    harness.key_press(Key::Delete);
    harness.run();
    let state = harness.state();
    assert_eq!(state.editor.doc().children(root).len(), 0);
    assert_eq!(state.editor.selected_id(), root);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(harness.state().editor.doc().children(root).len(), 1);
}

#[test]
fn color_dialog_hex_typing_validation_and_apply() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    let ctx = harness.ctx.clone();
    harness
        .state_mut()
        .perform_action(Action::ColorDialog(ColorTarget::Text), &ctx);
    harness.run();
    let input = harness.get_by_label("Hex color");
    input.focus();
    harness.run();
    type_text(&mut harness, "#12zz00");
    harness.run();
    harness.get_by_label("Use #rrggbb, for example #1A2B3C");
    let apply = harness.get_by_label("Apply");
    assert!(apply.accesskit_node().is_disabled());
    // Select valid hex through accesskit value replacement.
    harness
        .get_by_label("Hex color")
        .set_text_value_accesskit("#1a2b3c");
    harness.run();
    let apply = harness.get_by_label("Apply");
    assert!(!apply.accesskit_node().is_disabled());
    apply.click();
    harness.run();
    let state = harness.state();
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text_color,
        Some(Color::rgb(0x1a, 0x2b, 0x3c))
    );
    assert!(state.dialog.is_none());
}

#[test]
fn root_enter_shift_enter_and_tab_add_right_branches_in_order() {
    let press_and_type =
        |harness: &mut Harness<'_, AppState>, modifiers: Modifiers, key: Key, text: &str| {
            let root = harness.state().editor.doc().root_id();
            let now = harness.state().now_ms();
            harness.state_mut().editor.select_node(root, now);
            harness.run();
            harness.key_press_modifiers(modifiers, key);
            harness.run();
            assert!(harness.state().editor.is_editing());
            let selected = harness.state().editor.selected_id();
            assert_eq!(
                selected,
                *harness.state().editor.doc().children(root).last().unwrap()
            );
            assert_eq!(
                harness.state().editor.doc().expect_node(selected).side,
                Side::Inherit
            );
            type_text(harness, text);
            harness.run();
            harness.key_press(Key::Enter);
            harness.run();
            assert!(!harness.state().editor.is_editing());
        };
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    press_and_type(&mut harness, Modifiers::NONE, Key::Enter, "A");
    press_and_type(&mut harness, Modifiers::SHIFT, Key::Enter, "B");
    press_and_type(&mut harness, Modifiers::NONE, Key::Tab, "C");
    let state = harness.state();
    let root = state.editor.doc().root_id();
    let children = state.editor.doc().children(root);
    assert_eq!(children.len(), 3);
    for (child, expected) in children.iter().zip(["A", "B", "C"]) {
        let node = state.editor.doc().expect_node(*child);
        assert_eq!(node.text, expected);
        assert_eq!(node.side, Side::Inherit);
    }
}

#[test]
fn right_click_context_menu_adds_child() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    click_root_with(&mut harness, PointerButton::Secondary);
    harness.get_by_label("Add Child Tab").click();
    harness.run();
    assert!(harness.state().editor.is_editing());
    let root = harness.state().editor.doc().root_id();
    assert_eq!(harness.state().editor.doc().children(root).len(), 1);
}

fn click_root_with(harness: &mut Harness<'_, AppState>, button: PointerButton) {
    let canvas = harness.state().last_canvas_rect.unwrap();
    let root = harness.state().editor.doc().root_id();
    let rect = harness.state().layout.rect(root).unwrap();
    let viewport = harness.state().editor.viewport.clone();
    let (sx, sy) = viewport.world_to_screen(rect.center_x() as f64, rect.center_y() as f64);
    pointer_click(
        harness,
        Pos2::new(canvas.left() + sx as f32, canvas.top() + sy as f32),
        button,
    );
    harness.run();
}

#[test]
fn right_click_root_adds_branch_on_chosen_side() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    click_root_with(&mut harness, PointerButton::Secondary);
    harness.get_by_label("Add Branch Left").click();
    harness.run();
    assert!(harness.state().editor.is_editing());
    let root = harness.state().editor.doc().root_id();
    let left = harness.state().editor.doc().children(root)[0];
    assert_eq!(harness.state().editor.selected_id(), left);
    assert_eq!(
        harness.state().editor.doc().expect_node(left).side,
        Side::Left
    );

    click_root_with(&mut harness, PointerButton::Secondary);
    harness.get_by_label("Add Branch Right Enter").click();
    harness.run();
    assert!(harness.state().editor.is_editing());
    let right = harness.state().editor.doc().children(root)[1];
    assert_eq!(harness.state().editor.selected_id(), right);
    assert_eq!(
        harness.state().editor.doc().expect_node(right).side,
        Side::Inherit
    );
}

#[test]
fn typing_on_selected_node_replaces_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let child = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Old");
    state.editor.commit_edit(now);
    state.editor.select_node(child, now);
    let mut harness = make_harness(state);
    harness.run();
    type_text(&mut harness, "N");
    harness.run();
    assert!(harness.state().editor.is_editing());
    assert_eq!(harness.state().editor.edit_text(), Some("N"));
    type_text(&mut harness, "ew");
    harness.run();
    assert_eq!(harness.state().editor.edit_text(), Some("New"));
    harness.key_press(Key::Enter);
    harness.run();
    assert!(!harness.state().editor.is_editing());
    assert_eq!(harness.state().editor.doc().expect_node(child).text, "New");
}

#[test]
fn whitespace_and_modified_characters_do_not_start_editing() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let child = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Old");
    state.editor.commit_edit(now);
    state.editor.select_node(child, now);
    let mut harness = make_harness(state);
    harness.run();

    type_text(&mut harness, " ");
    harness.run();
    assert!(!harness.state().editor.is_editing());
    type_text(&mut harness, "\t");
    harness.run();
    assert!(!harness.state().editor.is_editing());

    let type_with_modifiers =
        |harness: &mut Harness<'_, AppState>, modifiers: Modifiers, text: &str| {
            let events = &mut harness.input_mut().events;
            events.push(Event::ModifiersChanged(modifiers));
            events.push(Event::Text(text.to_string()));
        };
    for modifiers in [Modifiers::COMMAND, Modifiers::CTRL, Modifiers::ALT] {
        type_with_modifiers(&mut harness, modifiers, "x");
        harness.run();
        assert!(
            !harness.state().editor.is_editing(),
            "text with {modifiers:?} must not start editing"
        );
        harness
            .input_mut()
            .events
            .push(Event::ModifiersChanged(Modifiers::NONE));
        harness.run();
    }
    assert_eq!(harness.state().editor.doc().expect_node(child).text, "Old");
}

#[test]
fn typing_then_escape_cancels_edit_without_dirtying_or_history() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    let before_undo = harness.state().editor.undo_len();
    type_text(&mut harness, "x");
    harness.run();
    assert!(harness.state().editor.is_editing());
    harness.key_press(Key::Escape);
    harness.run();
    let state = harness.state();
    assert!(!state.editor.is_editing());
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "New Mindmap"
    );
    assert!(!state.editor.dirty());
    assert_eq!(state.editor.undo_len(), before_undo);
}

#[test]
fn escape_and_text_in_the_same_frame_do_not_start_editing() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let root = state.editor.doc().root_id();
    let child = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Child");
    state.editor.commit_edit(now);
    state.editor.select_node(child, 0);
    let mut harness = make_harness(state);
    harness.run();
    let events = &mut harness.input_mut().events;
    events.push(Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        modifiers: Modifiers::NONE,
        repeat: false,
    });
    type_text(&mut harness, "x");
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(editor.selected_id(), root);
    assert!(!editor.is_editing());
    assert_eq!(editor.doc().expect_node(child).text, "Child");
}

#[test]
fn text_typed_in_the_frame_of_an_arrow_key_only_navigates() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let root = state.editor.doc().root_id();
    let child = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Child");
    state.editor.commit_edit(now);
    state.editor.select_node(root, 0);
    let mut harness = make_harness(state);
    harness.run();
    let events = &mut harness.input_mut().events;
    events.push(Event::Key {
        key: Key::ArrowRight,
        physical_key: None,
        pressed: true,
        modifiers: Modifiers::NONE,
        repeat: false,
    });
    type_text(&mut harness, "x");
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(editor.selected_id(), child);
    assert!(!editor.is_editing());
    assert_eq!(editor.doc().expect_node(root).text, "New Mindmap");
}

#[test]
fn undo_in_the_editor_restores_the_label_replaced_by_typing() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let child = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Old");
    state.editor.commit_edit(now);
    state.editor.select_node(child, now);
    let mut harness = make_harness(state);
    harness.run();
    type_text(&mut harness, "x");
    harness.run();
    assert_eq!(harness.state().editor.edit_text(), Some("x"));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(harness.state().editor.edit_text(), Some("Old"));
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().editor.doc().expect_node(child).text, "Old");
}

#[test]
fn undo_in_a_later_edit_session_does_not_restore_previous_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let root = state.editor.doc().root_id();
    let a = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Old");
    state.editor.commit_edit(now);
    state.editor.select_node(root, 0);
    let b = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Other");
    state.editor.commit_edit(now);
    state.editor.select_node(root, 0);
    let mut harness = make_harness(state);
    harness.run();

    // Session A: type to replace "Old" and commit "New".
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(a, now);
    harness.run();
    type_text(&mut harness, "New");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().editor.doc().expect_node(a).text, "New");

    // Session B: Cmd+Z must not bring back anything from session A.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(b, now);
    harness.run();
    harness.key_press(Key::F2);
    harness.run();
    assert_eq!(harness.state().editor.edit_text(), Some("Other"));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(harness.state().editor.edit_text(), Some("Other"));
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().editor.doc().expect_node(b).text, "Other");
}

#[test]
fn move_actions_reorder_root_branches_in_freeplane_order() {
    let add = |state: &mut AppState, text: &str| -> NodeId {
        let now = state.now_ms();
        let id = state.editor.add_child(now).unwrap();
        state.editor.set_edit_text(text);
        state.editor.commit_edit(now);
        state.editor.select_node(state.editor.doc().root_id(), now);
        id
    };
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let a = add(&mut state, "A");
    let b = add(&mut state, "B");
    let c = add(&mut state, "C");
    state.editor.select_node(a, state.now_ms());
    let mut harness = make_harness(state);
    harness.run();
    let ctx = harness.ctx.clone();
    let root = harness.state().editor.doc().root_id();
    // Up from the first branch wraps to the end without changing its side.
    harness.state_mut().perform_action(Action::MoveUp, &ctx);
    assert_eq!(harness.state().editor.doc().children(root), &[b, c, a]);
    assert_eq!(harness.state().editor.selected_id(), a);
    assert_eq!(
        harness.state().editor.doc().expect_node(a).side,
        Side::Inherit
    );
    // Restore [a, b, c]; Down from the last branch wraps to the front.
    harness.state_mut().perform_action(Action::Undo, &ctx);
    assert_eq!(harness.state().editor.doc().children(root), &[a, b, c]);
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(c, now);
    harness.state_mut().perform_action(Action::MoveDown, &ctx);
    assert_eq!(harness.state().editor.doc().children(root), &[c, a, b]);
    assert_eq!(harness.state().editor.selected_id(), c);
    assert_eq!(
        harness.state().editor.doc().expect_node(c).side,
        Side::Inherit
    );
    // Moving a down swaps it with b; its side stays Inherit.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(a, now);
    harness.state_mut().perform_action(Action::MoveDown, &ctx);
    assert_eq!(harness.state().editor.doc().children(root), &[c, b, a]);
    assert_eq!(harness.state().editor.selected_id(), a);
    assert_eq!(
        harness.state().editor.doc().expect_node(a).side,
        Side::Inherit
    );
}

#[test]
fn modified_up_arrow_key_repeat_does_not_move_root_branch() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let root = state.editor.doc().root_id();
    let add = |state: &mut AppState, text: &str| -> NodeId {
        let now = state.now_ms();
        state.editor.select_node(root, 0);
        let id = state.editor.add_child(now).unwrap();
        state.editor.set_edit_text(text);
        state.editor.commit_edit(now);
        id
    };
    let a = add(&mut state, "A");
    let b = add(&mut state, "B");
    let c = add(&mut state, "C");
    state.editor.select_node(a, state.now_ms());
    let mut harness = make_harness(state);
    harness.run();

    harness.input_mut().events.push(Event::Key {
        key: Key::ArrowUp,
        physical_key: None,
        pressed: true,
        modifiers: Modifiers::COMMAND,
        repeat: false,
    });
    harness.run();
    assert_eq!(
        harness.state().editor.doc().children(root),
        &[b, c, a],
        "first Cmd+Up press must move the branch"
    );
    assert_eq!(harness.state().editor.selected_id(), a);
    let order = harness.state().editor.doc().children(root).to_vec();
    let undo_len = harness.state().editor.undo_len();

    harness.input_mut().events.push(Event::Key {
        key: Key::ArrowUp,
        physical_key: None,
        pressed: true,
        modifiers: Modifiers::COMMAND,
        repeat: true,
    });
    harness.run();
    assert_eq!(harness.state().editor.doc().children(root), order);
    assert_eq!(harness.state().editor.undo_len(), undo_len);
    assert_eq!(harness.state().editor.selected_id(), a);
}

#[test]
fn modified_up_arrow_keyboard_shortcut_moves_root_branch() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let root = state.editor.doc().root_id();
    let add = |state: &mut AppState, text: &str| -> NodeId {
        let now = state.now_ms();
        state.editor.select_node(root, 0);
        let id = state.editor.add_child(now).unwrap();
        state.editor.set_edit_text(text);
        state.editor.commit_edit(now);
        id
    };
    let a = add(&mut state, "A");
    let b = add(&mut state, "B");
    let c = add(&mut state, "C");
    state.editor.select_node(a, state.now_ms());
    let mut harness = make_harness(state);
    harness.run();

    harness.key_press_modifiers(Modifiers::COMMAND, Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().editor.doc().children(root), &[b, c, a]);
    assert_eq!(harness.state().editor.selected_id(), a);
}

#[test]
fn menu_file_new_works_for_clean_document() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    harness.get_by_label("File").click();
    harness.run();
    harness.get_by_label_contains("New").click();
    harness.run();
    assert_eq!(
        harness
            .state()
            .editor
            .doc()
            .expect_node(harness.state().editor.doc().root_id())
            .text,
        "New Mindmap"
    );
}

#[test]
fn unsaved_prompt_save_succeeds_for_path_backed_document() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("save_me.mm");
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let _ = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("v1");
    state.editor.commit_edit(now);
    assert_eq!(state.save_as_path(&path), SaveOutcome::Saved);
    let _ = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("v2");
    state.editor.commit_edit(now);
    let mut harness = make_harness(state);
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().perform_action(Action::New, &ctx);
    harness.run();
    harness.get_by_label("Save").click();
    harness.run();
    let state = harness.state();
    assert!(!state.editor.dirty());
    assert_eq!(state.editor.doc().node_count(), 1);
    // File on disk contains both v1 and v2.
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("v1"));
    assert!(saved.contains("v2"));
}

#[test]
fn double_click_node_enters_edit_mode_and_types() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    let canvas = harness.state().last_canvas_rect.unwrap();
    let root = harness.state().editor.doc().root_id();
    let rect = harness.state().layout.rect(root).unwrap();
    let viewport = harness.state().editor.viewport.clone();
    let (sx, sy) = viewport.world_to_screen(rect.center_x() as f64, rect.center_y() as f64);
    let pos = Pos2::new(canvas.left() + sx as f32, canvas.top() + sy as f32);
    pointer_click(&mut harness, pos, PointerButton::Primary);
    harness.run();
    pointer_click(&mut harness, pos, PointerButton::Primary);
    harness.run();
    assert!(harness.state().editor.is_editing());
    type_text(&mut harness, "Edited");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let state = harness.state();
    let text = &state
        .editor
        .doc()
        .expect_node(state.editor.doc().root_id())
        .text;
    assert_ne!(text, "New Mindmap");
    assert!(
        text.contains("Edited"),
        "typed text should be inserted at click position: {text:?}"
    );
    assert!(text.contains("New Mindmap") || text.contains("New") || text.contains("Mindmap"));
}

#[test]
fn high_dpi_scale_still_hits_nodes() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = Harness::builder()
        .with_size(Vec2::new(1024.0, 768.0))
        .with_pixels_per_point(2.0)
        .build_ui_state(|ui, state: &mut AppState| state.show(ui), state);
    harness.run();
    let canvas = harness.state().last_canvas_rect.unwrap();
    let root = harness.state().editor.doc().root_id();
    let rect = harness.state().layout.rect(root).unwrap();
    let viewport = harness.state().editor.viewport.clone();
    let (sx, sy) = viewport.world_to_screen(rect.center_x() as f64, rect.center_y() as f64);
    let pos = Pos2::new(canvas.left() + sx as f32, canvas.top() + sy as f32);
    let now = harness.state().now_ms();
    let child = harness.state_mut().editor.add_child(now).unwrap();
    harness.state_mut().editor.set_edit_text("Child");
    harness.state_mut().editor.commit_edit(now);
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(root, now);
    harness.run();
    let rect_child = harness.state().layout.rect(child).unwrap();
    let viewport2 = harness.state().editor.viewport.clone();
    let (sx2, sy2) =
        viewport2.world_to_screen(rect_child.center_x() as f64, rect_child.center_y() as f64);
    let canvas2 = harness.state().last_canvas_rect.unwrap();
    let pos2 = Pos2::new(canvas2.left() + sx2 as f32, canvas2.top() + sy2 as f32);
    pointer_click(&mut harness, pos2, PointerButton::Primary);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), child);
    let _ = pos;
}

#[test]
fn shift_enter_inserts_newline_and_plain_enter_commits() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    harness.key_press(Key::F2);
    harness.run();
    type_text(&mut harness, "Line 1");
    harness.run();
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    harness.run();
    assert!(
        harness.state().editor.is_editing(),
        "Shift+Enter must not commit"
    );
    type_text(&mut harness, "Line 2");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let state = harness.state();
    assert!(!state.editor.is_editing());
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "Line 1\nLine 2"
    );
    assert_eq!(state.editor.undo_len(), 1);
}

#[test]
fn tab_commits_edit_without_creating_child() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    harness.key_press(Key::F2);
    harness.run();
    type_text(&mut harness, "Committed by tab");
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    let state = harness.state();
    assert!(!state.editor.is_editing());
    assert_eq!(state.editor.doc().node_count(), 1);
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "Committed by tab"
    );
}

#[test]
fn canvas_escape_selects_root_and_arrows_navigate() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let root = state.editor.doc().root_id();
    let child = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Child");
    state.editor.commit_edit(now);
    state.editor.select_node(root, 0);
    let mut harness = make_harness(state);
    harness.run();
    // Right arrow moves from root to its right-side child.
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), child);
    // Escape returns to root.
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), root);
    // Left from a left-side node moves toward parent; left from root with no left node stays.
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), root);
}

#[test]
fn undo_shortcut_inside_editor_does_not_undo_document() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    type_text(&mut harness, "abc");
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    let state = harness.state();
    assert!(state.editor.is_editing(), "edit session should stay active");
    assert_eq!(
        state.editor.doc().node_count(),
        2,
        "new node must not be undone"
    );
    assert_eq!(state.editor.undo_len(), 0);
}

#[test]
fn window_close_request_prompts_when_dirty_and_clean_exits() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let _ = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Dirty");
    state.editor.commit_edit(now);
    let mut harness = make_harness(state);
    harness.run();
    harness
        .input_mut()
        .viewports
        .entry(eframe::egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(eframe::egui::ViewportEvent::Close);
    harness.run();
    assert!(matches!(
        harness.state().dialog,
        Some(Dialog::Unsaved { .. })
    ));
    assert!(!harness.state().exit_requested);
    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.state().dialog.is_none());
    assert!(!harness.state().exit_requested);
    // Close again and choose Don't Save -> quit requested.
    harness
        .input_mut()
        .viewports
        .entry(eframe::egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(eframe::egui::ViewportEvent::Close);
    harness.run();
    harness.get_by_label("Don't Save").click();
    harness.run();
    assert!(harness.state().exit_requested);

    // Clean document closes directly.
    let dir2 = tempfile::tempdir().unwrap();
    let state2 = make_state(&dir2);
    let mut harness2 = make_harness(state2);
    harness2.run();
    harness2
        .input_mut()
        .viewports
        .entry(eframe::egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(eframe::egui::ViewportEvent::Close);
    harness2.run();
    assert!(harness2.state().exit_requested);
}

#[test]
fn wheel_scroll_pans_canvas() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    let canvas = harness.state().last_canvas_rect.unwrap();
    let center = canvas.center();
    harness.hover_at(center);
    harness.run();
    let before = (
        harness.state().editor.viewport.camera_x,
        harness.state().editor.viewport.camera_y,
    );
    harness.input_mut().events.push(Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: eframe::egui::vec2(20.0, 40.0),
        source: eframe::egui::MouseWheelSource::Wheel,
        phase: eframe::egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    let after = (
        harness.state().editor.viewport.camera_x,
        harness.state().editor.viewport.camera_y,
    );
    assert!(after != before, "wheel scroll should pan the viewport");
}

#[test]
fn canvas_drag_empty_space_pans_viewport() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    let canvas = harness.state().last_canvas_rect.unwrap();
    let start = Pos2::new(canvas.left() + 40.0, canvas.top() + 40.0);
    let end = Pos2::new(start.x + 80.0, start.y + 50.0);
    harness.drag_at(start);
    harness.run();
    harness.hover_at(end);
    harness.run();
    harness.drop_at(end);
    harness.run();
    let vp = &harness.state().editor.viewport;
    assert!(
        vp.camera_x < -10.0 || vp.camera_y < -10.0,
        "camera should pan: {:?}",
        (vp.camera_x, vp.camera_y)
    );
}

#[test]
fn enter_during_ime_event_does_not_commit_node_edit() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    harness.key_press(Key::F2);
    harness.run();
    assert!(harness.state().editor.is_editing());
    harness
        .input_mut()
        .events
        .push(Event::Ime(eframe::egui::ImeEvent::Preedit {
            text: "ka".to_string(),
            active_range_chars: None,
        }));
    harness.key_press(Key::Enter);
    harness.run();
    assert!(
        harness.state().editor.is_editing(),
        "Enter with an IME event in the frame must not commit the node edit"
    );
}

#[test]
fn toolbar_buttons_create_edit_and_delete_nodes() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    // Delete is disabled on the root.
    assert!(
        harness
            .get_by_label("Delete Node")
            .accesskit_node()
            .is_disabled()
    );
    // Add Child button creates and edits a new child.
    harness.get_by_label("Add Child").click();
    harness.run();
    assert!(harness.state().editor.is_editing());
    type_text(&mut harness, "Child from toolbar");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let root = harness.state().editor.doc().root_id();
    assert_eq!(harness.state().editor.doc().children(root).len(), 1);
    let child = harness.state().editor.doc().children(root)[0];
    assert_eq!(
        harness.state().editor.doc().expect_node(child).text,
        "Child from toolbar"
    );
    // Add Sibling button adds another node after the selected child.
    harness.get_by_label("Add Sibling").click();
    harness.run();
    assert!(harness.state().editor.is_editing());
    type_text(&mut harness, "Sibling from toolbar");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().editor.doc().children(root).len(), 2);
    let sibling = harness.state().editor.doc().children(root)[1];
    assert_eq!(
        harness.state().editor.doc().expect_node(sibling).text,
        "Sibling from toolbar"
    );
    // Edit Node button edits the selected node (select all is active, so typing replaces).
    harness.get_by_label("Edit Node").click();
    harness.run();
    assert!(harness.state().editor.is_editing());
    type_text(&mut harness, "Edited via toolbar");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(
        harness.state().editor.doc().expect_node(sibling).text,
        "Edited via toolbar"
    );
    // Delete Node removes the selected subtree and selects the parent.
    harness.get_by_label("Delete Node").click();
    harness.run();
    assert_eq!(harness.state().editor.doc().children(root).len(), 1);
    assert_eq!(harness.state().editor.selected_id(), root);
    assert!(
        harness
            .get_by_label("Delete Node")
            .accesskit_node()
            .is_disabled()
    );
    // Undo restores the deleted node.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(harness.state().editor.doc().children(root).len(), 2);
}

#[test]
fn up_and_down_arrows_move_to_visually_above_and_below_nodes() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let root = state.editor.doc().root_id();
    let mut children = Vec::new();
    for name in ["Top", "Middle", "Bottom"] {
        let id = state.editor.add_child(now).unwrap();
        state.editor.set_edit_text(name);
        state.editor.commit_edit(now);
        assert!(state.editor.set_branch_side(id, Side::Right));
        children.push(id);
        state.editor.select_node(root, 0);
    }
    let (top, middle, bottom) = (children[0], children[1], children[2]);
    state.editor.select_node(middle, 0);
    let mut harness = make_harness(state);
    harness.run();
    let y_of = |harness: &Harness<'_, AppState>, id: mindmap_model::NodeId| -> f32 {
        let r = harness.state().layout.rect(id).unwrap();
        harness
            .state()
            .editor
            .viewport
            .world_to_screen(r.center_x() as f64, r.center_y() as f64)
            .1 as f32
    };
    let y_middle = y_of(&harness, middle);
    let y_top = y_of(&harness, top);
    let y_bottom = y_of(&harness, bottom);
    assert!(
        y_top < y_middle && y_middle < y_bottom,
        "layout order must be top, middle, bottom on screen"
    );

    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), top);
    assert!(y_of(&harness, top) < y_middle, "Up must decrease screen y");

    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), middle);
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), bottom);
    assert!(
        y_of(&harness, bottom) > y_middle,
        "Down must increase screen y"
    );

    // At the topmost node there is nothing above, so Up stays put.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(top, now);
    harness.run();
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), top);

    // At the bottommost node there is nothing below, so Down stays put.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(bottom, now);
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), bottom);
}

#[test]
fn up_arrow_from_child_goes_to_sibling_above_and_child_above_at_all_zooms() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let branch = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Branch");
    state.editor.commit_edit(now);
    assert!(state.editor.set_branch_side(branch, Side::Right));
    state.editor.select_node(branch, 0);
    let mut kids = Vec::new();
    for name in ["Kid 1", "Kid 2", "Kid 3"] {
        let id = state.editor.add_child(now).unwrap();
        state.editor.set_edit_text(name);
        state.editor.commit_edit(now);
        kids.push(id);
        state.editor.select_node(branch, 0);
    }
    state.editor.select_node(kids[2], 0);
    let mut harness = make_harness(state);
    harness.run();
    // Kid 3 -> Up -> Kid 2 -> Up -> Kid 1.
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), kids[1]);
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), kids[0]);
    // Zoom out and verify Up still moves to a smaller screen y.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Minus);
    harness.run();
    harness.state_mut().editor.select_node(kids[2], 0);
    harness.run();
    let before = {
        let r = harness.state().layout.rect(kids[2]).unwrap();
        harness
            .state()
            .editor
            .viewport
            .world_to_screen(r.center_x() as f64, r.center_y() as f64)
            .1
    };
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), kids[1]);
    let after = {
        let r = harness.state().layout.rect(kids[1]).unwrap();
        harness
            .state()
            .editor
            .viewport
            .world_to_screen(r.center_x() as f64, r.center_y() as f64)
            .1
    };
    assert!(after < before, "zoomed Up must still move upward on screen");
}

#[test]
fn toolbar_click_does_not_leave_focus_to_block_canvas_shortcuts() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    let mut harness = make_harness(state);
    harness.run();
    // Add two levels via the toolbar.
    harness.get_by_label("Add Child").click();
    harness.run();
    type_text(&mut harness, "Parent");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_label("Add Child").click();
    harness.run();
    type_text(&mut harness, "Child");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let root = harness.state().editor.doc().root_id();
    let parent = harness.state().editor.doc().children(root)[0];
    // Select the parent and use Space: it must fold, not re-trigger a toolbar button.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(parent, now);
    harness.run();
    harness.key_press(Key::Space);
    harness.run();
    assert!(harness.state().editor.doc().expect_node(parent).folded);
    assert_eq!(harness.state().editor.doc().children(root).len(), 1);
    assert_eq!(harness.state().editor.doc().children(parent).len(), 1);
    // Undo/Redo shortcuts still work immediately after clicking toolbar buttons.
    harness.get_by_label("Delete Node").click();
    harness.run();
    assert!(harness.state().editor.doc().children(root).is_empty());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run();
    assert_eq!(harness.state().editor.doc().children(root).len(), 1);
}

#[test]
fn navigation_up_down_selects_closest_visible_node() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let root = state.editor.doc().root_id();
    let add = |state: &mut AppState,
               parent: mindmap_model::NodeId,
               text: &str|
     -> mindmap_model::NodeId {
        let n = state.now_ms();
        state.editor.select_node(parent, 0);
        let id = state.editor.add_child(n).unwrap();
        state.editor.set_edit_text(text);
        state.editor.commit_edit(n);
        id
    };
    let a = add(&mut state, root, "A");
    assert!(state.editor.set_branch_side(a, Side::Right));
    let a1 = add(&mut state, a, "A1");
    let a2 = add(&mut state, a, "A2");
    let b = add(&mut state, root, "B");
    assert!(state.editor.set_branch_side(b, Side::Left));
    let b1 = add(&mut state, b, "B1");
    state.editor.select_node(root, 0);
    let mut harness = make_harness(state);
    harness.run();

    let screen_y = |harness: &Harness<'_, AppState>, id: mindmap_model::NodeId| -> f32 {
        let r = harness.state().layout.rect(id).unwrap();
        harness
            .state()
            .editor
            .viewport
            .world_to_screen(r.center_x() as f64, r.center_y() as f64)
            .1 as f32
    };

    // Up from root picks the closest node above it (A1), never a node below.
    let y_root = screen_y(&harness, root);
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), a1);
    assert!(screen_y(&harness, a1) < y_root);

    // Down from root picks the closest node below it (A2).
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(root, now);
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), a2);
    assert!(screen_y(&harness, a2) > y_root);

    // From any node, Up/Down pick the geometrically closest node in that direction.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(a2, now);
    harness.run();
    let y_a2 = screen_y(&harness, a2);
    harness.key_press(Key::ArrowUp);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), a1);
    assert!(screen_y(&harness, a1) < y_a2);

    // Horizontal navigation remains tree-aware and side-aware.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(root, now);
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), a);
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), a1);
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), a);
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), root);
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), b);
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), b1);
}

#[test]
fn folded_state_from_file_is_respected_on_open_and_preserved_on_save() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    fs::create_dir_all(&config).unwrap();
    let map_path = dir.path().join("folded.mm");
    fs::write(
        &map_path,
        r##"<map version="mind-my-business 0.1.0">
  <node TEXT="Root" ID="ID_1" FOLDED="false">
    <node TEXT="Closed branch" ID="ID_2" FOLDED="true">
      <node TEXT="Hidden A" ID="ID_3"/>
      <node TEXT="Hidden B" ID="ID_4" FOLDED="false">
        <node TEXT="Hidden C" ID="ID_5"/>
      </node>
    </node>
    <node TEXT="Open branch" ID="ID_6" FOLDED="false">
      <node TEXT="Visible child" ID="ID_7"/>
    </node>
  </node>
</map>
"##,
    )
    .unwrap();
    let store = SettingsStore::new(config.join("settings.json"));
    let state = AppState::launch(store, config, Some(map_path.clone())).unwrap();
    let mut harness = make_harness(state);
    harness.run();
    let state = harness.state();
    let by_text = |text: &str| -> mindmap_model::NodeId {
        state
            .editor
            .doc()
            .iter()
            .find(|(_, n)| n.text == text)
            .map(|(id, _)| id)
            .unwrap()
    };
    let closed = by_text("Closed branch");
    let hidden_a = by_text("Hidden A");
    let hidden_b = by_text("Hidden B");
    let hidden_c = by_text("Hidden C");
    let open_branch = by_text("Open branch");
    let visible_child = by_text("Visible child");
    assert!(state.editor.doc().expect_node(closed).folded);
    assert!(!state.editor.doc().expect_node(open_branch).folded);
    let visible = &state.layout.visible;
    assert!(visible.contains(&closed));
    assert!(visible.contains(&open_branch));
    assert!(visible.contains(&visible_child));
    assert!(!visible.contains(&hidden_a));
    assert!(!visible.contains(&hidden_b));
    assert!(!visible.contains(&hidden_c));

    // Save and reopen: fold states must be preserved in the file and on reload.
    let ctx = harness.ctx.clone();
    harness.state_mut().perform_action(Action::Save, &ctx);
    harness.run();
    let saved = fs::read_to_string(&map_path).unwrap();
    let reparsed = mindmap_format::parse_bytes(saved.as_bytes())
        .unwrap()
        .document;
    let saved_closed = reparsed
        .iter()
        .find(|(_, n)| n.text == "Closed branch")
        .map(|(id, _)| id)
        .unwrap();
    assert!(reparsed.expect_node(saved_closed).folded);
    let reopened = AppState::launch(
        SettingsStore::new(dir.path().join("config").join("settings.json")),
        dir.path().join("config"),
        Some(map_path),
    )
    .unwrap();
    let mut harness2 = make_harness(reopened);
    harness2.run();
    let state2 = harness2.state();
    let by_text2 = |text: &str| -> mindmap_model::NodeId {
        state2
            .editor
            .doc()
            .iter()
            .find(|(_, n)| n.text == text)
            .map(|(id, _)| id)
            .unwrap()
    };
    let closed2 = by_text2("Closed branch");
    let open2 = by_text2("Open branch");
    let child2 = by_text2("Visible child");
    assert!(state2.editor.doc().expect_node(closed2).folded);
    assert!(!state2.editor.doc().expect_node(open2).folded);
    let visible2 = &state2.layout.visible;
    assert!(visible2.contains(&closed2));
    assert!(visible2.contains(&open2));
    assert!(visible2.contains(&child2));
    for hidden_text in ["Hidden A", "Hidden B", "Hidden C"] {
        assert!(
            !visible2.contains(&by_text2(hidden_text)),
            "{hidden_text} must stay hidden after reopen"
        );
    }
    let _ = (hidden_a, hidden_b, hidden_c);
}

#[test]
fn vertical_navigation_never_selects_ancestor_branch() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let now = state.now_ms();
    let root = state.editor.doc().root_id();
    state.editor.select_node(root, now);
    assert!(state.editor.begin_edit());
    state.editor.set_edit_text("Root");
    state.editor.commit_edit(now);
    state.editor.select_node(root, 0);
    let top = state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Short");
    state.editor.commit_edit(now);
    assert!(state.editor.set_branch_side(top, Side::Right));
    state.editor.select_node(root, 0);
    let wide = state.editor.add_child(now).unwrap();
    state
        .editor
        .set_edit_text("A very wide lower branch label with text");
    state.editor.commit_edit(now);
    assert!(state.editor.set_branch_side(wide, Side::Right));
    let mut kids = Vec::new();
    for name in ["Wide child 1", "Wide child 2", "Wide child 3"] {
        state.editor.select_node(wide, 0);
        let id = state.editor.add_child(now).unwrap();
        state.editor.set_edit_text(name);
        state.editor.commit_edit(now);
        kids.push(id);
    }
    state.editor.select_node(top, 0);
    let mut harness = make_harness(state);
    harness.run();

    let y_of = |harness: &Harness<'_, AppState>, id: mindmap_model::NodeId| -> f32 {
        let r = harness.state().layout.rect(id).unwrap();
        harness
            .state()
            .editor
            .viewport
            .world_to_screen(r.center_x() as f64, r.center_y() as f64)
            .1 as f32
    };
    // The root lies below the top branch geometrically and is its ancestor.
    assert!(y_of(&harness, root) > y_of(&harness, top));
    // Down from the top branch must go to a node in the lower branch, never root/ancestor.
    harness.key_press(Key::ArrowDown);
    harness.run();
    let selected = harness.state().editor.selected_id();
    assert_ne!(selected, root);
    assert_ne!(selected, top);
    assert!(
        selected == wide || kids.contains(&selected),
        "Down must land in the lower branch"
    );
    assert!(y_of(&harness, selected) > y_of(&harness, top));

    // Up from any node in the lower branch must never select the root ancestor.
    for start in std::iter::once(wide).chain(kids.iter().copied()) {
        let now = harness.state().now_ms();
        harness.state_mut().editor.select_node(start, now);
        harness.run();
        harness.key_press(Key::ArrowUp);
        harness.run();
        let up = harness.state().editor.selected_id();
        assert_ne!(
            up, root,
            "Up from {start:?} must never select the root/ancestor"
        );
        assert!(y_of(&harness, up) < y_of(&harness, start) || up == start);
    }
}

#[test]
fn vertical_navigation_prefers_next_branch_over_own_children() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let root = state.editor.doc().root_id();
    let add = |state: &mut AppState,
               parent: mindmap_model::NodeId,
               text: &str|
     -> mindmap_model::NodeId {
        let n = state.now_ms();
        state.editor.select_node(parent, 0);
        let id = state.editor.add_child(n).unwrap();
        state.editor.set_edit_text(text);
        state.editor.commit_edit(n);
        id
    };
    let a = add(&mut state, root, "Branch A");
    assert!(state.editor.set_branch_side(a, Side::Right));
    let a1 = add(&mut state, a, "A1");
    let a2 = add(&mut state, a, "A2");
    let b = add(&mut state, root, "Branch B");
    assert!(state.editor.set_branch_side(b, Side::Right));
    let b1 = add(&mut state, b, "B1");
    let b2 = add(&mut state, b, "B2");
    state.editor.select_node(a, 0);
    let mut harness = make_harness(state);
    harness.run();

    // Down from branch A must enter branch B, not descend into A2 or select root.
    harness.key_press(Key::ArrowDown);
    harness.run();
    let down = harness.state().editor.selected_id();
    assert!(
        down == b || down == b1 || down == b2,
        "Down from A must land in branch B, got {down:?}"
    );
    assert_ne!(down, a1);
    assert_ne!(down, a2);
    assert_ne!(down, root);

    // Up from branch B must enter branch A, not ascend to root.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(b, now);
    harness.run();
    harness.key_press(Key::ArrowUp);
    harness.run();
    let up = harness.state().editor.selected_id();
    assert!(
        up == a || up == a1 || up == a2,
        "Up from B must land in branch A, got {up:?}"
    );
    assert_ne!(up, root);
    assert_ne!(up, b1);
    assert_ne!(up, b2);

    // With no next branch, Down from a branch root may descend into its own children.
    let now = harness.state().now_ms();
    harness.state_mut().editor.select_node(b, now);
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    let fallback = harness.state().editor.selected_id();
    assert!(
        fallback == b1 || fallback == b2,
        "Without a next branch, Down may descend into B's children, got {fallback:?}"
    );
}

#[test]
fn left_left_right_right_returns_to_starting_position() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let root = state.editor.doc().root_id();
    let add = |state: &mut AppState,
               parent: mindmap_model::NodeId,
               text: &str|
     -> mindmap_model::NodeId {
        let n = state.now_ms();
        state.editor.select_node(parent, 0);
        let id = state.editor.add_child(n).unwrap();
        state.editor.set_edit_text(text);
        state.editor.commit_edit(n);
        id
    };
    let a = add(&mut state, root, "A");
    assert!(state.editor.set_branch_side(a, Side::Right));
    let a1 = add(&mut state, a, "A1");
    let a2 = add(&mut state, a, "A2");
    state.editor.select_node(a2, 0);
    let mut harness = make_harness(state);
    harness.run();

    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), a);
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), root);
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), a);
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), a2);
    assert_ne!(harness.state().editor.selected_id(), a1);
}

#[test]
fn flow_over_main_node_returns_to_same_left_node() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let root = state.editor.doc().root_id();
    let add = |state: &mut AppState,
               parent: mindmap_model::NodeId,
               text: &str|
     -> mindmap_model::NodeId {
        let n = state.now_ms();
        state.editor.select_node(parent, 0);
        let id = state.editor.add_child(n).unwrap();
        state.editor.set_edit_text(text);
        state.editor.commit_edit(n);
        id
    };
    let l1 = add(&mut state, root, "L1");
    assert!(state.editor.set_branch_side(l1, Side::Left));
    let l2 = add(&mut state, root, "L2");
    assert!(state.editor.set_branch_side(l2, Side::Left));
    let r = add(&mut state, root, "R");
    assert!(state.editor.set_branch_side(r, Side::Right));
    state.editor.select_node(l2, 0);
    let mut harness = make_harness(state);
    harness.run();

    // From left node L2: to parent (root), then to the right side, then left
    // to parent, then left again -> back at L2 (not L1).
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), root);
    harness.key_press(Key::ArrowRight);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), r);
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), root);
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().editor.selected_id(), l2);
    assert_ne!(harness.state().editor.selected_id(), l1);
}

#[test]
fn arrow_navigation_respects_indentation_level_constraints() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let root = state.editor.doc().root_id();
    let add_child = |state: &mut AppState, parent, text: &str| {
        state.editor.select_node(parent, 0);
        let id = state.editor.add_child(0).unwrap();
        state.editor.set_edit_text(text);
        state.editor.commit_edit(0);
        id
    };
    let l1 = add_child(&mut state, root, "L1");
    assert!(state.editor.set_branch_side(l1, Side::Left));
    let l2 = add_child(&mut state, l1, "L2");
    let l3 = add_child(&mut state, l2, "L3");
    state.editor.select_node(l3, 0);
    let mut harness = make_harness(state);
    harness.run();

    for expected in [l2, l1, root] {
        let before = harness
            .state()
            .editor
            .doc()
            .depth(harness.state().editor.selected_id());
        harness.key_press(Key::ArrowRight);
        harness.run();
        let after = harness
            .state()
            .editor
            .doc()
            .depth(harness.state().editor.selected_id());
        assert_eq!(harness.state().editor.selected_id(), expected);
        assert_eq!(
            (after as i32 - before as i32).abs(),
            1,
            "Right must change at most one level"
        );
    }
    for expected in [l1, l2, l3] {
        let before = harness
            .state()
            .editor
            .doc()
            .depth(harness.state().editor.selected_id());
        harness.key_press(Key::ArrowLeft);
        harness.run();
        let after = harness
            .state()
            .editor
            .doc()
            .depth(harness.state().editor.selected_id());
        assert_eq!(harness.state().editor.selected_id(), expected);
        assert_eq!(
            (after as i32 - before as i32).abs(),
            1,
            "Left must change at most one level"
        );
    }
    let _ = l3;
}
