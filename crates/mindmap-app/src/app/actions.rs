use super::{
    Action, AppState, ColorDialogState, ColorTarget, CursorPlacement, Dialog, PathEntryState,
    PathMode, PendingAction,
};
use eframe::egui;
use mindmap_model::Side;

use crate::app::files::{default_dir_string, safe_pick_file};

impl AppState {
    pub fn perform_action(&mut self, action: Action, ctx: &egui::Context) {
        let now = self.now_ms();
        match action {
            Action::New => self.request_pending(PendingAction::New, ctx),
            Action::OpenDialog => self.request_pending(PendingAction::OpenDialog, ctx),
            Action::OpenRecent(path) => {
                if !path.exists() {
                    mindmap_fs::remove_recent(&mut self.settings.recent_files, &path);
                    self.persist_settings();
                    self.set_status(format!("File no longer exists: {}", path.display()));
                } else {
                    self.request_pending(PendingAction::OpenFile(path), ctx);
                }
            }
            Action::ClearRecent => {
                self.settings.recent_files.clear();
                self.persist_settings();
                self.set_status("Recent files cleared");
            }
            Action::Save => {
                if self.editor.is_editing() {
                    self.commit_edit_ui();
                }
                self.save_current(ctx);
            }
            Action::SaveAs => {
                if self.editor.is_editing() {
                    self.commit_edit_ui();
                }
                self.save_as(ctx);
            }
            Action::Quit => self.request_pending(PendingAction::Quit, ctx),
            Action::Undo => {
                if self.editor.undo() {
                    self.edit_buffer = None;
                    self.relayout_and_reveal_selection(ctx);
                }
            }
            Action::Redo => {
                if self.editor.redo() {
                    self.edit_buffer = None;
                    self.relayout_and_reveal_selection(ctx);
                }
            }
            Action::AddChild => {
                self.start_creation_with(|e, now| e.add_child(now));
                self.relayout_and_reveal_selection(ctx);
            }
            Action::AddBranchLeft => {
                self.start_creation_with(|e, now| e.add_root_branch(Side::Left, now));
                self.relayout_and_reveal_selection(ctx);
            }
            Action::AddSiblingAfter => {
                self.start_creation_with(|e, now| e.add_sibling_after(now));
                self.relayout_and_reveal_selection(ctx);
            }
            Action::AddSiblingBefore => {
                self.start_creation_with(|e, now| e.add_sibling_before(now));
                self.relayout_and_reveal_selection(ctx);
            }
            Action::EditText => self.start_edit_with_cursor(Some(CursorPlacement::SelectAll)),
            Action::DeleteNode => {
                if self.editor.delete_selected() {
                    self.relayout_and_reveal_selection(ctx);
                }
            }
            Action::MoveUp => {
                if self.editor.move_selected_up() {
                    self.relayout_and_reveal_selection(ctx);
                }
            }
            Action::MoveDown => {
                if self.editor.move_selected_down() {
                    self.relayout_and_reveal_selection(ctx);
                }
            }
            Action::Promote => {
                self.ensure_layout(ctx);
                if self.editor.promote_selected(&self.layout) {
                    self.relayout_and_reveal_selection(ctx);
                }
            }
            Action::Demote => {
                if self.editor.demote_selected() {
                    self.relayout_and_reveal_selection(ctx);
                }
            }
            Action::ColorDialog(target) => {
                let Some(node) = self.editor.doc().node(self.editor.selected_id()) else {
                    return;
                };
                let current = match target {
                    ColorTarget::Text => node.text_color,
                    ColorTarget::Background => node.background_color,
                    ColorTarget::Edge => node.edge_color,
                };
                self.dialog = Some(Dialog::Color(ColorDialogState::open(target, current)));
            }
            Action::ResetColors => {
                if self.editor.reset_colors(now) {
                    self.invalidate_layout();
                }
            }
            Action::ZoomIn => {
                self.ensure_layout(ctx);
                self.editor.zoom_in(&self.layout);
            }
            Action::ZoomOut => {
                self.ensure_layout(ctx);
                self.editor.zoom_out(&self.layout);
            }
            Action::ActualSize => {
                self.ensure_layout(ctx);
                self.editor.actual_size(&self.layout);
            }
            Action::FitToWindow => {
                self.ensure_layout(ctx);
                self.editor.fit_to_window(&self.layout);
            }
            Action::ToggleFold => {
                if self.editor.toggle_fold_selected() {
                    self.relayout_and_reveal_selection(ctx);
                }
            }
            Action::UnfoldFirstChild => {
                self.ensure_layout(ctx);
                if self.editor.unfold_and_select_first_child(&self.layout) {
                    self.relayout_and_reveal_selection(ctx);
                }
            }
            Action::FoldAll => {
                if self.editor.fold_all() {
                    self.relayout_and_reveal_selection(ctx);
                }
            }
            Action::UnfoldAll => {
                if self.editor.unfold_all() {
                    self.invalidate_layout();
                }
            }
            Action::CenterOnSelection => {
                self.ensure_layout(ctx);
                self.editor.reveal_selected(&self.layout);
            }
            Action::ShowShortcuts => {
                self.dialog = Some(Dialog::Shortcuts);
            }
            Action::ShowAbout => {
                self.dialog = Some(Dialog::About);
            }
        }
    }

    pub(super) fn request_pending(&mut self, pending: PendingAction, ctx: &egui::Context) {
        if self.editor.is_editing() {
            self.commit_edit_ui();
        }
        if self.editor.dirty() {
            self.dialog = Some(Dialog::Unsaved { pending });
        } else {
            self.execute_pending(pending, ctx);
        }
    }

    pub(super) fn execute_pending(&mut self, pending: PendingAction, ctx: &egui::Context) {
        match pending {
            PendingAction::New => self.install_new_document(),
            PendingAction::OpenDialog => {
                let dir = self
                    .settings
                    .last_open_dir
                    .clone()
                    .or_else(|| self.settings.last_save_dir.clone());
                match safe_pick_file(dir.as_deref()) {
                    Ok(Some(path)) => self.open_file_direct(path),
                    Ok(None) => {}
                    Err(()) => {
                        self.dialog = Some(Dialog::PathEntry(PathEntryState {
                            mode: PathMode::Open,
                            input: default_dir_string(dir.as_deref()),
                            message: Some(
                                "The native file dialog is unavailable. Enter a path to open."
                                    .to_string(),
                            ),
                        }));
                    }
                }
            }
            PendingAction::OpenFile(path) => self.open_file_direct(path),
            PendingAction::Quit => self.finish_quit(ctx),
        }
    }
}
