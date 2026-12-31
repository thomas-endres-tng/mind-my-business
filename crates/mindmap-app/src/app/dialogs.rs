use std::path::PathBuf;

use eframe::egui::{
    self, Color32, Id, Key, Modifiers, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2 as EguiVec2,
};

use super::{
    APPLICATION_NAME, AppState, ColorDialogState, ColorTarget, ConflictChoice, ConflictState,
    Dialog, ErrorDialogState, PathEntryState, PathMode, PendingAction, RecoveryChoice,
    RecoveryState, SaveOutcome, UnsavedChoice,
};
use crate::canvas::{SELECTION_BLUE, to_color32};
use crate::palette::{SWATCHES, color_to_hex, parse_hex_color, readable_text_color};

use crate::app::files::read_and_parse;

impl AppState {
    pub(super) fn render_dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match dialog {
            Dialog::Unsaved { pending } => self.dialog_unsaved(ctx, pending),
            Dialog::Color(state) => self.dialog_color(ctx, state),
            Dialog::Error(state) => self.dialog_error(ctx, state),
            Dialog::Conflict(state) => self.dialog_conflict(ctx, state),
            Dialog::Recovery(state) => self.dialog_recovery(ctx, state),
            Dialog::Notice { title, message } => self.dialog_notice(ctx, &title, &message),
            Dialog::Shortcuts => self.dialog_shortcuts(ctx),
            Dialog::About => self.dialog_about(ctx),
            Dialog::PathEntry(state) => self.dialog_path_entry(ctx, state),
        }
    }

    pub(super) fn modal_frame<R>(
        &self,
        ctx: &egui::Context,
        id: &str,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let frame = egui::Frame::popup(&ctx.global_style())
            .inner_margin(egui::Margin::same(16))
            .fill(Color32::from_rgb(0xFC, 0xFC, 0xFA))
            .stroke(Stroke::new(1.0, Color32::from_rgb(0xC8, 0xCE, 0xD8)))
            .corner_radius(egui::CornerRadius::same(10));
        egui::Modal::new(Id::unique(id))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_min_width(300.0);
                ui.set_max_width(560.0);
                add(ui)
            })
            .inner
    }

    pub(super) fn dialog_unsaved(&mut self, ctx: &egui::Context, pending: PendingAction) {
        let mut choice: Option<UnsavedChoice> = None;
        self.modal_frame(ctx, "unsaved_dialog", |ui| {
            ui.heading("Save changes?");
            ui.add_space(6.0);
            ui.label(format!(
                "“{}” has unsaved changes.",
                self.window_title().trim_start_matches('*')
            ));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    choice = Some(UnsavedChoice::Save);
                }
                if ui.button("Don't Save").clicked() {
                    choice = Some(UnsavedChoice::DontSave);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(UnsavedChoice::Cancel);
                }
            });
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                choice = Some(UnsavedChoice::Cancel);
            } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                choice = Some(UnsavedChoice::Save);
            }
        });
        match choice {
            Some(UnsavedChoice::Save) => {
                let outcome = self.save_current(ctx);
                if outcome == SaveOutcome::Saved {
                    self.execute_pending(pending, ctx);
                }
                // Cancelled or failed: pending action aborted; error dialog (if any) is shown.
            }
            Some(UnsavedChoice::DontSave) => {
                // The autosave is removed only when the replacement/quit actually happens
                // (e.g. cancelling a native Open dialog afterwards keeps the dirty document
                // and its autosave intact).
                self.autosave_tracker.mark_saved_or_discarded();
                self.execute_pending(pending, ctx);
            }
            Some(UnsavedChoice::Cancel) => {}
            None => {
                self.dialog = Some(Dialog::Unsaved { pending });
            }
        }
    }

    pub(super) fn dialog_color(&mut self, ctx: &egui::Context, mut state: ColorDialogState) {
        let mut apply = false;
        let mut cancel = false;
        let title = match state.target {
            ColorTarget::Text => "Node Text Color",
            ColorTarget::Background => "Node Background Color",
            ColorTarget::Edge => "Edge Color",
        };
        self.modal_frame(ctx, "color_dialog", |ui| {
            ui.heading(title);
            ui.add_space(8.0);
            ui.label("Palette");
            egui::Grid::new("color_swatch_grid")
                .num_columns(4)
                .spacing([6.0, 6.0])
                .show(ui, |ui| {
                    for (idx, (name, color)) in SWATCHES.iter().enumerate() {
                        let selected = state.selected == Some(*color);
                        let text_color = readable_text_color(*color);
                        let mut button =
                            egui::Button::new(egui::RichText::new(*name).color(text_color))
                                .fill(to_color32(*color))
                                .min_size(EguiVec2::new(112.0, 26.0));
                        if selected {
                            button = button.stroke(Stroke::new(2.0, SELECTION_BLUE));
                        }
                        if ui.add(button).clicked() {
                            state.selected = Some(*color);
                            state.hex = color_to_hex(*color);
                            state.error = None;
                        }
                        if (idx + 1) % 4 == 0 {
                            ui.end_row();
                        }
                    }
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label("Hex:");
                let resp = ui.add(
                    TextEdit::singleline(&mut state.hex)
                        .id(Id::unique("color_hex_input"))
                        .desired_width(110.0)
                        .hint_text("#rrggbb"),
                );
                ui.ctx().accesskit_node_builder(resp.id, |node| {
                    node.set_label("Hex color");
                });
                if resp.changed() {
                    if state.hex.trim().is_empty() {
                        state.selected = None;
                        state.error = None;
                    } else {
                        match parse_hex_color(&state.hex) {
                            Ok(c) => {
                                state.selected = Some(c.to_opaque());
                                state.error = None;
                            }
                            Err(e) => {
                                state.selected = None;
                                state.error = Some(e);
                            }
                        }
                    }
                }
                let none_active = state.selected.is_none() && state.error.is_none();
                let mut none_button = egui::Button::new("None (Reset)");
                if none_active {
                    none_button = none_button.stroke(Stroke::new(2.0, SELECTION_BLUE));
                }
                if ui.add(none_button).clicked() {
                    state.selected = None;
                    state.hex.clear();
                    state.error = None;
                }
            });
            if let Some(err) = &state.error {
                ui.colored_label(Color32::from_rgb(0xC6, 0x28, 0x28), err);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label("Preview:");
                let preview_color = state
                    .selected
                    .map(to_color32)
                    .unwrap_or(Color32::from_rgb(0xFA, 0xFA, 0xF8));
                let (rect, _) = ui.allocate_exact_size(EguiVec2::new(60.0, 24.0), Sense::hover());
                ui.painter().rect_filled(rect, 4, preview_color);
                ui.painter().rect_stroke(
                    rect,
                    4,
                    Stroke::new(1.0, Color32::from_rgb(0x80, 0x80, 0x80)),
                    StrokeKind::Inside,
                );
                let label = state
                    .selected
                    .map(color_to_hex)
                    .unwrap_or_else(|| "Default".to_string());
                ui.label(label);
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let can_apply = state.error.is_none();
                if ui
                    .add_enabled(can_apply, egui::Button::new("Apply"))
                    .clicked()
                {
                    apply = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                cancel = true;
            }
            if state.error.is_none() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
            {
                apply = true;
            }
        });
        if apply {
            let now = self.now_ms();
            let target = state.target;
            let color = state.selected;
            match target {
                ColorTarget::Text => {
                    self.editor.set_text_color(color, now);
                }
                ColorTarget::Background => {
                    self.editor.set_background_color(color, now);
                }
                ColorTarget::Edge => {
                    self.editor.set_edge_color(color, now);
                }
            }
            self.invalidate_layout();
        } else if cancel {
            // Dialog closes without changes.
        } else {
            self.dialog = Some(Dialog::Color(state));
        }
    }

    pub(super) fn dialog_error(&mut self, ctx: &egui::Context, state: ErrorDialogState) {
        let mut close = false;
        self.modal_frame(ctx, "error_dialog", |ui| {
            ui.heading("Something went wrong");
            ui.add_space(6.0);
            ui.label(&state.summary);
            ui.add_space(8.0);
            egui::CollapsingHeader::new("Technical details")
                .default_open(false)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(&state.details).monospace())
                            .selectable(true),
                    );
                });
            ui.add_space(12.0);
            if ui.button("OK").clicked() {
                close = true;
            }
            if ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Escape)
                    || i.consume_key(Modifiers::NONE, Key::Enter)
            }) {
                close = true;
            }
        });
        if !close {
            self.dialog = Some(Dialog::Error(state));
        }
    }

    pub(super) fn dialog_conflict(&mut self, ctx: &egui::Context, state: ConflictState) {
        let mut choice: Option<ConflictChoice> = None;
        self.modal_frame(ctx, "conflict_dialog", |ui| {
            ui.heading("File changed on disk");
            ui.add_space(6.0);
            ui.label(format!(
                "{} was modified by another program since it was loaded or last saved.",
                state.path.display()
            ));
            ui.label("Overwriting will replace the external changes.");
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Overwrite").clicked() {
                    choice = Some(ConflictChoice::Overwrite);
                }
                if ui.button("Save As…").clicked() {
                    choice = Some(ConflictChoice::SaveAs);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(ConflictChoice::Cancel);
                }
            });
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
                || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
            {
                choice = Some(ConflictChoice::Cancel);
            }
        });
        match choice {
            Some(ConflictChoice::Overwrite) => {
                self.save_to_path_direct(&state.path);
            }
            Some(ConflictChoice::SaveAs) => {
                self.save_as(ctx);
            }
            Some(ConflictChoice::Cancel) => {}
            None => {
                self.dialog = Some(Dialog::Conflict(state));
            }
        }
    }

    pub(super) fn dialog_recovery(&mut self, ctx: &egui::Context, state: RecoveryState) {
        let mut choice: Option<RecoveryChoice> = None;
        self.modal_frame(ctx, "recovery_dialog", |ui| {
            ui.heading("Recover unsaved changes?");
            ui.add_space(6.0);
            ui.label(format!(
                "An autosave was found at {}.",
                state.autosave_path.display()
            ));
            ui.label(if state.original_path.is_some() {
                "It contains changes that were not saved before the previous session ended."
            } else {
                "It contains an untitled map from a previous session that was not saved."
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Recover").clicked() {
                    choice = Some(RecoveryChoice::Recover);
                }
                if ui.button("Discard").clicked() {
                    choice = Some(RecoveryChoice::Discard);
                }
            });
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                choice = Some(RecoveryChoice::Recover);
            }
        });
        match choice {
            Some(RecoveryChoice::Recover) => match read_and_parse(&state.autosave_path) {
                Ok((doc, warnings)) => match &state.original_path {
                    Some(path) => {
                        let path = path.clone();
                        self.install_open_document(doc, path, true, warnings);
                        self.set_status("Recovered unsaved changes from autosave");
                    }
                    None => {
                        self.install_recovered_untitled(doc, warnings);
                    }
                },
                Err(e) => {
                    self.show_error(
                        format!(
                            "Could not recover autosave {}",
                            state.autosave_path.display()
                        ),
                        e,
                    );
                }
            },
            Some(RecoveryChoice::Discard) => {
                mindmap_fs::remove_autosave(&state.autosave_path);
                self.set_status("Autosave discarded");
            }
            None => {
                self.dialog = Some(Dialog::Recovery(state));
            }
        }
    }

    pub(super) fn dialog_notice(&mut self, ctx: &egui::Context, title: &str, message: &str) {
        let mut close = false;
        self.modal_frame(ctx, "notice_dialog", |ui| {
            ui.heading(title);
            ui.add_space(6.0);
            ui.label(message);
            ui.add_space(12.0);
            if ui.button("OK").clicked() {
                close = true;
            }
            if ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Escape)
                    || i.consume_key(Modifiers::NONE, Key::Enter)
            }) {
                close = true;
            }
        });
        if !close {
            self.dialog = Some(Dialog::Notice {
                title: title.to_string(),
                message: message.to_string(),
            });
        }
    }

    pub(super) fn dialog_shortcuts(&mut self, ctx: &egui::Context) {
        let mut close = false;
        self.modal_frame(ctx, "shortcuts_dialog", |ui| {
            ui.heading("Keyboard Shortcuts");
            ui.add_space(6.0);
            let modifier = if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Ctrl"
            };
            let rows: &[(&str, String)] = &[
                ("New map", format!("{modifier}+N")),
                ("Open", format!("{modifier}+O")),
                ("Save", format!("{modifier}+S")),
                ("Save As", format!("{modifier}+Shift+S")),
                ("Quit", format!("{modifier}+Q")),
                ("Undo / Redo", format!("{modifier}+Z / {modifier}+Shift+Z")),
                ("Add child", "Tab".to_string()),
                ("Add sibling after", "Enter".to_string()),
                ("Add sibling before", "Shift+Enter".to_string()),
                (
                    "Edit text (typing replaces the label; Esc cancels, Cmd/Ctrl+Z restores)",
                    "F2 / double-click / start typing".to_string(),
                ),
                ("Add branch right (root)", "Enter".to_string()),
                ("Add branch left (root context menu)", "none".to_string()),
                ("Commit edit (Shift+Enter for newline)", "Enter".to_string()),
                ("Cancel edit", "Esc".to_string()),
                (
                    "Delete subtree (selects the parent)",
                    "Delete / Backspace".to_string(),
                ),
                (
                    "Move up / down (root branch: wraps, keeps side)",
                    format!("{modifier}+Up / {modifier}+Down"),
                ),
                (
                    "Promote / demote",
                    format!("{modifier}+Left / {modifier}+Right"),
                ),
                ("Toggle fold", "Space".to_string()),
                ("Unfold and select child", "Shift+Space".to_string()),
                ("Select root", "Esc".to_string()),
                ("Directional navigation", "Arrow keys".to_string()),
                (
                    "Zoom in / out",
                    format!("{modifier}+Plus / {modifier}+Minus"),
                ),
                ("Actual size", format!("{modifier}+0")),
                ("Fit to window", format!("{modifier}+1")),
                (
                    "Pan",
                    "Wheel, Shift+wheel, middle-drag, Space+drag, drag empty canvas".to_string(),
                ),
                ("Zoom at pointer", format!("{modifier}+wheel / pinch")),
                (
                    "Text editing (inside node editor)",
                    format!("{modifier}+C/V/X/A/Z"),
                ),
            ];
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    egui::Grid::new("shortcut_grid")
                        .num_columns(2)
                        .spacing([18.0, 4.0])
                        .striped(true)
                        .show(ui, |ui| {
                            for (action, keys) in rows {
                                ui.label(*action);
                                ui.monospace(keys);
                                ui.end_row();
                            }
                        });
                });
            ui.add_space(10.0);
            if ui.button("Close").clicked() {
                close = true;
            }
            if ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Escape)
                    || i.consume_key(Modifiers::NONE, Key::Enter)
            }) {
                close = true;
            }
        });
        if !close {
            self.dialog = Some(Dialog::Shortcuts);
        }
    }

    pub(super) fn dialog_about(&mut self, ctx: &egui::Context) {
        let mut close = false;
        self.modal_frame(ctx, "about_dialog", |ui| {
            ui.heading(APPLICATION_NAME);
            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
            ui.add_space(6.0);
            ui.label("A small, fast desktop mind-map editor for .mm mind map files.");
            ui.label("Unsupported content is preserved when saving.");
            ui.add_space(6.0);
            ui.label("License: GPL-3.0-or-later");
            ui.add_space(12.0);
            if ui.button("OK").clicked() {
                close = true;
            }
            if ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Escape)
                    || i.consume_key(Modifiers::NONE, Key::Enter)
            }) {
                close = true;
            }
        });
        if !close {
            self.dialog = Some(Dialog::About);
        }
    }

    pub(super) fn dialog_path_entry(&mut self, ctx: &egui::Context, mut state: PathEntryState) {
        let mut confirm = false;
        let mut cancel = false;
        let title = match state.mode {
            PathMode::Open => "Open by Path",
            PathMode::Save => "Save to Path",
        };
        self.modal_frame(ctx, "path_entry_dialog", |ui| {
            ui.heading(title);
            if let Some(msg) = &state.message {
                ui.colored_label(Color32::from_rgb(0xB4, 0x53, 0x09), msg);
            }
            ui.add_space(6.0);
            let path_resp = ui.add(
                TextEdit::singleline(&mut state.input)
                    .id(Id::unique("path_entry_input"))
                    .desired_width(420.0)
                    .hint_text("/path/to/map.mm"),
            );
            ui.ctx().accesskit_node_builder(path_resp.id, |node| {
                node.set_label("File path");
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    confirm = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                cancel = true;
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                confirm = true;
            }
        });
        if cancel {
            return;
        }
        if !confirm {
            self.dialog = Some(Dialog::PathEntry(state));
            return;
        }
        let trimmed = state.input.trim();
        if trimmed.is_empty() {
            state.message = Some("Enter a file path.".to_string());
            self.dialog = Some(Dialog::PathEntry(state));
            return;
        }
        let mut path = PathBuf::from(trimmed);
        match state.mode {
            PathMode::Open => {
                if !path.is_file() {
                    state.message = Some(format!("File does not exist: {}", path.display()));
                    self.dialog = Some(Dialog::PathEntry(state));
                    return;
                }
                self.open_file_direct(path);
            }
            PathMode::Save => {
                if path.extension().is_none() {
                    path.set_extension("mm");
                }
                self.save_to_path_direct(&path);
            }
        }
    }
}
