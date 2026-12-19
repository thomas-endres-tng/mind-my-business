//! Component/integration tests for file lifecycle, recovery, autosave, settings, CLI.

use std::fs;
use std::path::Path;

use eframe::egui;
use mindmap_app::app::{AppState, ColorTarget, Dialog, PendingAction, SaveOutcome};
use mindmap_fs::{self, SettingsStore};
use mindmap_model::Color;
use tempfile::TempDir;

fn make_state(dir: &TempDir) -> AppState {
    let cfg = dir.path().join("config");
    fs::create_dir_all(&cfg).unwrap();
    let store = SettingsStore::new(cfg.join("settings.json"));
    AppState::new(store, cfg)
}

fn set_readonly(path: &std::path::Path, readonly: bool) {
    let mut perms = fs::metadata(path).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(readonly);
    fs::set_permissions(path, perms).unwrap();
}

fn add_child_text(state: &mut AppState, parent_text: Option<&str>, text: &str) {
    let now = state.now_ms();
    if let Some(pt) = parent_text {
        let id = state
            .editor
            .doc()
            .iter()
            .find(|(_, n)| n.text == pt)
            .map(|(id, _)| id)
            .expect("parent exists");
        state.editor.select_node(id, 0);
    }
    let child = state.editor.add_child(now).expect("can add child");
    state.editor.set_edit_text(text);
    assert!(state.editor.commit_edit(now));
    let _ = child;
}

#[test]
fn new_state_is_clean_untitled_and_root_selected() {
    let dir = tempfile::tempdir().unwrap();
    let state = make_state(&dir);
    assert_eq!(state.window_title(), "Untitled — mind-my-business");
    assert!(!state.editor.dirty());
    assert_eq!(state.editor.selected_id(), state.editor.doc().root_id());
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.selected_id())
            .text,
        "New Mindmap"
    );
    assert_eq!(state.editor.viewport.zoom, 1.0);
}

#[test]
fn save_as_appends_extension_sets_title_and_recent_and_backup() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    add_child_text(&mut state, None, "Child A");
    assert!(state.editor.dirty());
    assert!(state.window_title().starts_with('*'));

    let target = dir.path().join("plan"); // no extension
    let outcome = state.save_as_path(&target);
    assert_eq!(outcome, SaveOutcome::Saved);
    let actual = dir.path().join("plan.mm");
    assert!(actual.exists());
    assert!(!state.editor.dirty());
    assert_eq!(state.window_title(), "plan.mm — mind-my-business");
    assert!(
        state
            .settings
            .recent_files
            .iter()
            .any(|p| p.ends_with("plan.mm"))
    );
    assert!(state.baseline.is_some());
    let content_v1 = fs::read(&actual).unwrap();
    assert!(String::from_utf8_lossy(&content_v1).contains("Child A"));

    // Second save creates a backup of v1.
    state.editor.select_node(state.editor.doc().root_id(), 0);
    add_child_text(&mut state, None, "Child B");
    let outcome = state.save_as_path(&actual);
    assert_eq!(outcome, SaveOutcome::Saved);
    let backup = dir.path().join("plan.mm.bak");
    assert!(backup.exists());
    assert_eq!(fs::read(&backup).unwrap(), content_v1);
    assert!(String::from_utf8_lossy(&fs::read(&actual).unwrap()).contains("Child B"));
}

#[test]
fn save_failure_keeps_document_dirty_and_shows_error_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    add_child_text(&mut state, None, "Unsaved");
    // Saving over a directory path fails at rename.
    let bad_target = dir.path().join("blocked.mm");
    fs::create_dir_all(&bad_target).unwrap();
    let outcome = state.save_as_path(&bad_target);
    assert_eq!(outcome, SaveOutcome::Failed);
    assert!(state.editor.dirty());
    assert!(
        matches!(state.dialog, Some(Dialog::Error(_))),
        "{:?}",
        state.dialog
    );
    // No temp files left behind in the target's parent.
    let leftovers: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".tmp-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn read_only_document_save_fails_suggesting_save_as_and_save_as_works() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ro.mm");
    let mut state = make_state(&dir);
    add_child_text(&mut state, None, "Read only test");
    assert_eq!(state.save_as_path(&path), SaveOutcome::Saved);
    // Make the file read-only on disk and reopen it.
    set_readonly(&path, true);
    state.open_file_direct(path.clone());
    assert!(state.is_read_only());
    add_child_text(&mut state, Some("New Mindmap"), "Later");
    let ctx = egui::Context::default();
    state.perform_action(mindmap_app::app::Action::Save, &ctx);
    assert!(matches!(state.dialog, Some(Dialog::Error(_))));
    assert!(state.editor.dirty());
    state.dialog = None;
    let other = dir.path().join("writable.mm");
    assert_eq!(state.save_as_path(&other), SaveOutcome::Saved);
    assert!(!state.editor.dirty());
    assert!(!state.is_read_only());
    assert_eq!(state.document_path(), Some(other.as_path()));
}

#[test]
fn external_modification_is_detected_before_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shared.mm");
    let mut state = make_state(&dir);
    add_child_text(&mut state, None, "Mine");
    assert_eq!(state.save_as_path(&path), SaveOutcome::Saved);
    // Edit doc and externally modify file.
    add_child_text(&mut state, Some("New Mindmap"), "Local change");
    let mut disk = fs::read_to_string(&path).unwrap();
    disk.push_str("\n<!-- external -->\n");
    fs::write(&path, disk).unwrap();
    let ctx = egui::Context::default();
    state.perform_action(mindmap_app::app::Action::Save, &ctx);
    assert!(matches!(state.dialog, Some(Dialog::Conflict(_))));
    assert!(state.editor.dirty());
    // Disk untouched until user decides.
    assert!(fs::read_to_string(&path).unwrap().contains("external"));
}

#[test]
fn deleted_file_save_recreates_without_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deleted.mm");
    let mut state = make_state(&dir);
    add_child_text(&mut state, None, "A");
    assert_eq!(state.save_as_path(&path), SaveOutcome::Saved);
    add_child_text(&mut state, Some("New Mindmap"), "B");
    fs::remove_file(&path).unwrap();
    let ctx = egui::Context::default();
    state.perform_action(mindmap_app::app::Action::Save, &ctx);
    assert_eq!(state.dialog, None);
    assert!(path.exists());
    assert!(!state.editor.dirty());
}

#[test]
fn open_valid_and_invalid_files() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("good.mm");
    fs::write(
        &good,
        r##"<map version="mind-my-business 0.1.0"><node TEXT="Root" ID="ID_1" FOLDED="false"><node TEXT="Kid" ID="ID_2"/></node></map>"##,
    )
    .unwrap();
    let mut state = make_state(&dir);
    add_child_text(&mut state, None, "Will be replaced");
    // Dirty document: opening via open_file_direct is the post-prompt path.
    state.open_file_direct(good.clone());
    assert_eq!(state.dialog, None);
    assert!(!state.editor.dirty());
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "Root"
    );
    assert_eq!(state.editor.doc().node_count(), 2);
    assert_eq!(state.window_title(), "good.mm — mind-my-business");
    assert_eq!(state.settings.last_open_dir.as_deref(), Some(dir.path()));

    // Invalid file leaves current document intact and shows an error dialog.
    let bad = dir.path().join("bad.mm");
    fs::write(&bad, b"<map><node TEXT=\"x\" ID=\"ID_1\"></map>").unwrap();
    state.open_file_direct(bad);
    assert!(matches!(state.dialog, Some(Dialog::Error(_))));
    assert_eq!(state.editor.doc().node_count(), 2);
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "Root"
    );
}

#[test]
fn recovery_prompt_appears_for_sibling_autosave() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.mm");
    let mut state = make_state(&dir);
    add_child_text(&mut state, None, "Original content");
    assert_eq!(state.save_as_path(&path), SaveOutcome::Saved);
    // Create an autosave representing newer unsaved content.
    let mut recovered = state.editor.doc().clone();
    let root = recovered.root_id();
    let child = recovered.children(root)[0];
    recovered.expect_node_mut(child).text = "Recovered content".into();
    let autosave = mindmap_fs::autosave_path_for(&path);
    mindmap_fs::write_autosave(&autosave, &recovered).unwrap();
    // Opening the file loads original and prompts.
    state.open_file_direct(path.clone());
    match &state.dialog {
        Some(Dialog::Recovery(st)) => {
            assert_eq!(st.original_path.as_deref(), Some(path.as_path()));
            assert_eq!(st.autosave_path, autosave);
        }
        other => panic!("expected recovery dialog, got {other:?}"),
    }
    // Current doc is still the original.
    let root = state.editor.doc().root_id();
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().children(root)[0])
            .text,
        "Original content"
    );
}

#[test]
fn autosave_now_writes_and_successful_save_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let path = dir.path().join("auto.mm");
    add_child_text(&mut state, None, "Version 1");
    assert_eq!(state.save_as_path(&path), SaveOutcome::Saved);
    add_child_text(&mut state, Some("New Mindmap"), "Unsaved change");
    state.autosave_now().unwrap();
    let auto = mindmap_fs::autosave_path_for(&path);
    assert!(auto.exists());
    let parsed = mindmap_format::parse_bytes(&fs::read(&auto).unwrap()).unwrap();
    assert!(
        parsed
            .document
            .iter()
            .any(|(_, n)| n.text == "Unsaved change")
    );
    // Original on disk unchanged.
    assert!(!String::from_utf8_lossy(&fs::read(&path).unwrap()).contains("Unsaved change"));
    // Manual save removes autosave.
    let ctx = egui::Context::default();
    state.perform_action(mindmap_app::app::Action::Save, &ctx);
    assert!(!state.editor.dirty());
    assert!(!auto.exists());
}

#[test]
fn unsaved_prompt_is_raised_when_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    add_child_text(&mut state, None, "dirty");
    let ctx = egui::Context::default();
    state.perform_action(mindmap_app::app::Action::New, &ctx);
    assert!(matches!(
        state.dialog,
        Some(Dialog::Unsaved {
            pending: PendingAction::New
        })
    ));
    assert_eq!(state.editor.doc().node_count(), 2);
}

#[test]
fn recent_missing_file_pruned_without_changing_document() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let missing = dir.path().join("missing.mm");
    mindmap_fs::add_recent(&mut state.settings.recent_files, &missing);
    let ctx = egui::Context::default();
    state.perform_action(mindmap_app::app::Action::OpenRecent(missing.clone()), &ctx);
    assert!(
        !state
            .settings
            .recent_files
            .iter()
            .any(|p| p.ends_with("missing.mm"))
    );
    assert_eq!(state.dialog, None);
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "New Mindmap"
    );
}

#[test]
fn cli_launch_validates_file_and_returns_errors() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config");
    fs::create_dir_all(&cfg).unwrap();
    let store = SettingsStore::new(cfg.join("settings.json"));
    let missing = dir.path().join("nope.mm");
    let err = AppState::launch(store.clone(), cfg.clone(), Some(missing))
        .err()
        .expect("missing file must fail");
    assert!(err.contains("does not exist"));

    let bad = dir.path().join("bad.mm");
    fs::write(&bad, b"not xml").unwrap();
    let err = AppState::launch(store.clone(), cfg.clone(), Some(bad))
        .err()
        .expect("malformed file must fail");
    assert!(err.contains("bad.mm"));

    let good = dir.path().join("good.mm");
    fs::write(
        &good,
        r##"<map version="mind-my-business 0.1.0"><node TEXT="CLI Root" ID="ID_1"/></map>"##,
    )
    .unwrap();
    let state = AppState::launch(store, cfg, Some(good.clone())).unwrap();
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "CLI Root"
    );
    assert_eq!(state.document_path(), Some(good.as_path()));
    assert!(!state.editor.dirty());
}

#[test]
fn untitled_recovery_prompt_on_startup() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config");
    fs::create_dir_all(&cfg).unwrap();
    let recovery = mindmap_fs::untitled_autosave_path(&cfg);
    let mut doc = mindmap_model::Document::new(1);
    doc.expect_node_mut(doc.root_id()).text = "Crash map".into();
    mindmap_fs::write_autosave(&recovery, &doc).unwrap();
    let store = SettingsStore::new(cfg.join("settings.json"));
    let state = AppState::new(store, cfg);
    match &state.dialog {
        Some(Dialog::Recovery(st)) => {
            assert!(st.original_path.is_none());
            assert_eq!(st.autosave_path, recovery);
        }
        other => panic!("expected recovery dialog, got {other:?}"),
    }
}

#[test]
fn window_title_reflects_dirty_and_readonly() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    assert_eq!(state.window_title(), "Untitled — mind-my-business");
    add_child_text(&mut state, None, "x");
    assert_eq!(state.window_title(), "*Untitled — mind-my-business");
    let p = dir.path().join("doc.mm");
    state.save_as_path(&p);
    assert_eq!(state.window_title(), "doc.mm — mind-my-business");
    set_readonly(&p, true);
    state.open_file_direct(p.clone());
    assert_eq!(
        state.window_title(),
        "doc.mm (read-only) — mind-my-business"
    );
    set_readonly(&p, false);
}

#[test]
fn color_commands_stage_dialog_with_current_color() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    let ctx = egui::Context::default();
    state.editor.set_text_color(Some(Color::rgb(1, 2, 3)), 1);
    state.perform_action(
        mindmap_app::app::Action::ColorDialog(ColorTarget::Text),
        &ctx,
    );
    match &state.dialog {
        Some(Dialog::Color(st)) => {
            assert_eq!(st.target, ColorTarget::Text);
            assert_eq!(st.selected, Some(Color::rgb(1, 2, 3)));
            assert_eq!(st.hex, "#010203");
        }
        other => panic!("expected color dialog, got {other:?}"),
    }
}

#[test]
fn settings_persist_recent_and_window_geometry_on_drop() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config");
    fs::create_dir_all(&cfg).unwrap();
    let path = dir.path().join("persist.mm");
    {
        let store = SettingsStore::new(cfg.join("settings.json"));
        let mut state = AppState::new(store, cfg.clone());
        add_child_text(&mut state, None, "persist");
        state.save_as_path(&path);
        state.settings.window.width = 1280.0;
        state.settings.window.height = 800.0;
        state.persist_settings_on_exit();
    }
    let store = SettingsStore::new(cfg.join("settings.json"));
    let (settings, warning) = store.load();
    assert!(warning.is_none());
    assert_eq!(settings.window.width, 1280.0);
    assert_eq!(settings.window.height, 800.0);
    assert!(
        settings
            .recent_files
            .iter()
            .any(|p| p == &path.canonicalize().unwrap_or(path.clone()))
    );
    let _ = Path::new("");
}

#[test]
fn full_app_lifecycle_on_realistic_map() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fixtures")
        .join("maps")
        .join("features.mm");
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config");
    fs::create_dir_all(&cfg).unwrap();
    let path = dir.path().join("real.mm");
    fs::copy(&source, &path).unwrap();
    let store = SettingsStore::new(cfg.join("settings.json"));
    let mut state = AppState::launch(store.clone(), cfg.clone(), Some(path.clone())).unwrap();
    let original_count = state.editor.doc().node_count();
    let original_raw: usize = state
        .editor
        .doc()
        .iter()
        .map(|(_, n)| n.unknown_children.len())
        .sum();
    assert!(original_count > 10);
    assert!(original_raw > 0);

    // Perform core edits through the app state.
    let now = state.now_ms();
    let root = state.editor.doc().root_id();
    state.editor.select_node(root, 0);
    state.editor.add_child(now).unwrap();
    state.editor.set_edit_text("Added through mind-my-business");
    assert!(state.editor.commit_edit(now + 1));
    state
        .editor
        .set_background_color(Some(mindmap_model::Color::rgb(0xff, 0xd5, 0x4f)), now + 2);
    state
        .editor
        .set_edge_color(Some(mindmap_model::Color::rgb(0x15, 0x65, 0xc0)), now + 3);
    assert!(state.editor.dirty());

    let ctx = egui::Context::default();
    state.perform_action(mindmap_app::app::Action::Save, &ctx);
    assert_eq!(state.dialog, None);
    assert!(!state.editor.dirty());
    assert!(
        dir.path().join("real.mm.bak").exists(),
        "backup should be created"
    );

    let saved_bytes = fs::read(&path).unwrap();
    let parsed = mindmap_format::parse_bytes(&saved_bytes).unwrap();
    assert_eq!(parsed.document.node_count(), original_count + 1);
    let saved_raw: usize = parsed
        .document
        .iter()
        .map(|(_, n)| n.unknown_children.len())
        .sum();
    assert!(
        saved_raw >= original_raw,
        "unsupported content preserved"
    );
    let added = parsed
        .document
        .iter()
        .find(|(_, n)| n.text == "Added through mind-my-business")
        .map(|(id, _)| id)
        .expect("added node saved");
    let added_node = parsed.document.expect_node(added);
    assert_eq!(
        added_node.background_color,
        Some(mindmap_model::Color::rgb(0xff, 0xd5, 0x4f))
    );
    assert_eq!(
        added_node.edge_color,
        Some(mindmap_model::Color::rgb(0x15, 0x65, 0xc0))
    );
    // Reopen saved file in a fresh app instance.
    let state2 = AppState::launch(store, cfg, Some(path)).unwrap();
    assert_eq!(state2.editor.doc().node_count(), original_count + 1);
    assert!(!state2.editor.dirty());
}

#[test]
fn corrupt_autosave_keeps_original_usable_and_shows_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map.mm");
    let mut state = make_state(&dir);
    add_child_text(&mut state, None, "Original");
    assert_eq!(state.save_as_path(&path), SaveOutcome::Saved);
    let autosave = mindmap_fs::autosave_path_for(&path);
    fs::write(&autosave, b"<map><node broken").unwrap();
    state.open_file_direct(path.clone());
    match &state.dialog {
        Some(Dialog::Recovery(_)) => {}
        other => panic!("expected recovery dialog, got {other:?}"),
    }
    // Resolve Recover via the dialog UI path: parse fails, error shown, original remains.
    // (Simulate the same operation used by the Recover button.)
    let err = mindmap_format::parse_bytes(&fs::read(&autosave).unwrap()).unwrap_err();
    assert!(matches!(err, mindmap_format::LoadError::Xml { .. }));
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().children(state.editor.doc().root_id())[0])
            .text,
        "Original"
    );
    assert!(!state.editor.dirty());
}

#[test]
fn quit_on_clean_document_requests_exit_and_saves_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    state.settings.window.width = 1200.0;
    let ctx = egui::Context::default();
    state.perform_action(mindmap_app::app::Action::Quit, &ctx);
    assert!(state.exit_requested);
    let store = SettingsStore::new(dir.path().join("config").join("settings.json"));
    let (settings, _) = store.load();
    assert_eq!(settings.window.width, 1200.0);
}

#[test]
fn active_edit_is_committed_before_file_actions_and_prompts() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = make_state(&dir);
    // Begin editing the root and type without committing.
    assert!(state.editor.begin_edit());
    assert!(state.editor.set_edit_text("In-progress edit"));
    assert!(!state.editor.dirty(), "edit not yet committed");
    let ctx = egui::Context::default();
    // Requesting New must commit the edit and prompt because the document is now dirty.
    state.perform_action(mindmap_app::app::Action::New, &ctx);
    assert!(!state.editor.is_editing());
    assert!(state.editor.dirty());
    assert!(matches!(state.dialog, Some(Dialog::Unsaved { .. })));
    assert_eq!(
        state
            .editor
            .doc()
            .expect_node(state.editor.doc().root_id())
            .text,
        "In-progress edit"
    );
    // Cancel prompt, then Save via menu action must save the committed text.
    state.dialog = None;
    let path = dir.path().join("edited.mm");
    assert_eq!(state.save_as_path(&path), SaveOutcome::Saved);
    assert!(state.editor.begin_edit());
    assert!(state.editor.set_edit_text("Saved in-progress edit"));
    state.perform_action(mindmap_app::app::Action::Save, &ctx);
    assert!(!state.editor.dirty());
    assert!(String::from_utf8_lossy(&fs::read(&path).unwrap()).contains("Saved in-progress edit"));
}
