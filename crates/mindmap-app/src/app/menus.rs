use eframe::egui::{self, Ui};

use super::{Action, AppState, ColorTarget, STATUS_DURATION, icons};

impl AppState {
    pub(super) fn shortcut_label(short: &str) -> String {
        if cfg!(target_os = "macos") {
            match short {
                "Primary" => "Cmd".into(),
                "Primary+Shift" => "Cmd+Shift".into(),
                _ => short.to_string(),
            }
        } else {
            match short {
                "Primary" => "Ctrl".into(),
                "Primary+Shift" => "Ctrl+Shift".into(),
                _ => short.to_string(),
            }
        }
    }

    pub(super) fn shortcut_text(short: &str, key: &str) -> String {
        if short.is_empty() {
            key.to_string()
        } else {
            format!("{}+{}", Self::shortcut_label(short), key)
        }
    }

    pub(super) fn menu_button_item(
        ui: &mut Ui,
        label: &str,
        shortcut: Option<String>,
        enabled: bool,
    ) -> bool {
        let mut button = egui::Button::new(label);
        if let Some(s) = shortcut {
            button = button.shortcut_text(s);
        }
        let clicked = ui.add_enabled(enabled, button).clicked();
        if clicked {
            ui.close();
        }
        clicked
    }

    pub(super) fn toolbar_ui(&mut self, ui: &mut Ui) {
        let edit_disabled = self.editor.is_editing();
        ui.horizontal(|ui| {
            let add_child = ui
                .add_enabled(
                    !edit_disabled,
                    egui::Button::new((
                        icons::toolbar_icon(icons::ToolbarIcon::AddChild),
                        "Add Child",
                    )),
                )
                .on_hover_text("Add a child node to the selected node (Tab; on the root: a branch on the right)");
            if add_child.clicked() {
                add_child.surrender_focus();
                self.queue(Action::AddChild);
            }
            let add_sibling = ui
                .add_enabled(
                    !edit_disabled,
                    egui::Button::new((
                        icons::toolbar_icon(icons::ToolbarIcon::AddSibling),
                        "Add Sibling",
                    )),
                )
                .on_hover_text("Add a sibling node after the selected node (Enter; on the root: a branch on the right)");
            if add_sibling.clicked() {
                add_sibling.surrender_focus();
                self.queue(Action::AddSiblingAfter);
            }
            let edit_node = ui
                .add_enabled(
                    !edit_disabled,
                    egui::Button::new((
                        icons::toolbar_icon(icons::ToolbarIcon::EditNode),
                        "Edit Node",
                    )),
                )
                .on_hover_text("Edit the selected node's text (F2, double-click or start typing; typing replaces the label)");
            if edit_node.clicked() {
                edit_node.surrender_focus();
                self.queue(Action::EditText);
            }
            let delete_node = ui
                .add_enabled(
                    self.editor.can_delete(),
                    egui::Button::new((
                        icons::toolbar_icon(icons::ToolbarIcon::DeleteNode),
                        "Delete Node",
                    )),
                )
                .on_hover_text("Delete the selected node and its subtree (Delete)");
            if delete_node.clicked() {
                delete_node.surrender_focus();
                self.queue(Action::DeleteNode);
            }
        });
    }

    pub(super) fn menu_bar_ui(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| self.file_menu_ui(ui));
            ui.menu_button("Edit", |ui| self.edit_menu_ui(ui));
            ui.menu_button("View", |ui| self.view_menu_ui(ui));
            ui.menu_button("Help", |ui| {
                if Self::menu_button_item(ui, "Keyboard Shortcuts", None, true) {
                    self.queue(Action::ShowShortcuts);
                }
                if Self::menu_button_item(ui, "About", None, true) {
                    self.queue(Action::ShowAbout);
                }
            });
        });
    }

    pub(super) fn file_menu_ui(&mut self, ui: &mut Ui) {
        let n = Self::shortcut_text("Primary", "N");
        if Self::menu_button_item(ui, "New", Some(n), true) {
            self.queue(Action::New);
        }
        let o = Self::shortcut_text("Primary", "O");
        if Self::menu_button_item(ui, "Open…", Some(o), true) {
            self.queue(Action::OpenDialog);
        }
        ui.menu_button("Open Recent", |ui| {
            if self.settings.recent_files.is_empty() {
                ui.add_enabled(false, egui::Button::new("No recent files"));
            } else {
                let recent = self.settings.recent_files.clone();
                for path in recent {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    let resp = ui.button(name).on_hover_text(path.display().to_string());
                    if resp.clicked() {
                        ui.close();
                        self.queue(Action::OpenRecent(path));
                    }
                }
                ui.separator();
                if Self::menu_button_item(ui, "Clear Recent", None, true) {
                    self.queue(Action::ClearRecent);
                }
            }
        });
        ui.separator();
        let s = Self::shortcut_text("Primary", "S");
        if Self::menu_button_item(ui, "Save", Some(s), true) {
            self.queue(Action::Save);
        }
        let sa = Self::shortcut_text("Primary+Shift", "S");
        if Self::menu_button_item(ui, "Save As…", Some(sa), true) {
            self.queue(Action::SaveAs);
        }
        ui.separator();
        let q = if cfg!(target_os = "macos") {
            Self::shortcut_text("Primary", "Q")
        } else {
            "".to_string()
        };
        if Self::menu_button_item(ui, "Quit", (!q.is_empty()).then_some(q), true) {
            self.queue(Action::Quit);
        }
    }

    pub(super) fn edit_menu_ui(&mut self, ui: &mut Ui) {
        let can_undo = self.editor.can_undo();
        let can_redo = self.editor.can_redo();
        if Self::menu_button_item(
            ui,
            "Undo",
            Some(Self::shortcut_text("Primary", "Z")),
            can_undo,
        ) {
            self.queue(Action::Undo);
        }
        if Self::menu_button_item(
            ui,
            "Redo",
            Some(Self::shortcut_text("Primary+Shift", "Z")),
            can_redo,
        ) {
            self.queue(Action::Redo);
        }
        ui.separator();
        let edit_disabled = self.editor.is_editing();
        if Self::menu_button_item(ui, "Add Child", Some("Tab".into()), !edit_disabled) {
            self.queue(Action::AddChild);
        }
        if Self::menu_button_item(
            ui,
            "Add Sibling After",
            Some("Enter".into()),
            !edit_disabled,
        ) {
            self.queue(Action::AddSiblingAfter);
        }
        if Self::menu_button_item(
            ui,
            "Add Sibling Before",
            Some("Shift+Enter".into()),
            !edit_disabled,
        ) {
            self.queue(Action::AddSiblingBefore);
        }
        if Self::menu_button_item(ui, "Edit Text", Some("F2".into()), !edit_disabled) {
            self.queue(Action::EditText);
        }
        if Self::menu_button_item(
            ui,
            "Delete Node",
            Some("Del".into()),
            self.editor.can_delete(),
        ) {
            self.queue(Action::DeleteNode);
        }
        ui.separator();
        if Self::menu_button_item(
            ui,
            "Move Up",
            Some(Self::shortcut_text("Primary", "Up")),
            self.editor.can_move_up(),
        ) {
            self.queue(Action::MoveUp);
        }
        if Self::menu_button_item(
            ui,
            "Move Down",
            Some(Self::shortcut_text("Primary", "Down")),
            self.editor.can_move_down(),
        ) {
            self.queue(Action::MoveDown);
        }
        if Self::menu_button_item(
            ui,
            "Promote",
            Some(Self::shortcut_text("Primary", "Left")),
            self.editor.can_promote(),
        ) {
            self.queue(Action::Promote);
        }
        if Self::menu_button_item(
            ui,
            "Demote",
            Some(Self::shortcut_text("Primary", "Right")),
            self.editor.can_demote(),
        ) {
            self.queue(Action::Demote);
        }
        ui.separator();
        let root_selected = self.editor.selected_id() == self.editor.doc().root_id();
        if Self::menu_button_item(ui, "Node Text Color…", None, !edit_disabled) {
            self.queue(Action::ColorDialog(ColorTarget::Text));
        }
        if Self::menu_button_item(ui, "Node Background Color…", None, !edit_disabled) {
            self.queue(Action::ColorDialog(ColorTarget::Background));
        }
        if Self::menu_button_item(ui, "Edge Color…", None, !root_selected && !edit_disabled) {
            self.queue(Action::ColorDialog(ColorTarget::Edge));
        }
        if Self::menu_button_item(ui, "Reset Colors", None, !edit_disabled) {
            self.queue(Action::ResetColors);
        }
    }

    pub(super) fn view_menu_ui(&mut self, ui: &mut Ui) {
        if Self::menu_button_item(
            ui,
            "Zoom In",
            Some(Self::shortcut_text("Primary", "+")),
            true,
        ) {
            self.queue(Action::ZoomIn);
        }
        if Self::menu_button_item(
            ui,
            "Zoom Out",
            Some(Self::shortcut_text("Primary", "-")),
            true,
        ) {
            self.queue(Action::ZoomOut);
        }
        if Self::menu_button_item(
            ui,
            "Actual Size",
            Some(Self::shortcut_text("Primary", "0")),
            true,
        ) {
            self.queue(Action::ActualSize);
        }
        if Self::menu_button_item(
            ui,
            "Fit to Window",
            Some(Self::shortcut_text("Primary", "1")),
            true,
        ) {
            self.queue(Action::FitToWindow);
        }
        ui.separator();
        if Self::menu_button_item(
            ui,
            "Toggle Folded",
            Some("Space".into()),
            self.editor.can_toggle_fold(),
        ) {
            self.queue(Action::ToggleFold);
        }
        if Self::menu_button_item(
            ui,
            "Unfold and Select First Child",
            Some("Shift+Space".into()),
            !self.editor.is_editing(),
        ) {
            self.queue(Action::UnfoldFirstChild);
        }
        if Self::menu_button_item(ui, "Fold All", None, !self.editor.is_editing()) {
            self.queue(Action::FoldAll);
        }
        if Self::menu_button_item(ui, "Unfold All", None, !self.editor.is_editing()) {
            self.queue(Action::UnfoldAll);
        }
        ui.separator();
        if Self::menu_button_item(ui, "Center on Selection", None, true) {
            self.queue(Action::CenterOnSelection);
        }
    }

    pub(super) fn context_menu_ui(&mut self, ui: &mut Ui) {
        let edit_disabled = self.editor.is_editing();
        let root_selected = self.editor.selected_id() == self.editor.doc().root_id();
        if Self::menu_button_item(ui, "Add Child", Some("Tab".into()), !edit_disabled) {
            self.queue(Action::AddChild);
        }
        if root_selected {
            if Self::menu_button_item(ui, "Add Branch Right", Some("Enter".into()), !edit_disabled)
            {
                self.queue(Action::AddSiblingAfter);
            }
            if Self::menu_button_item(ui, "Add Branch Left", None, !edit_disabled) {
                self.queue(Action::AddBranchLeft);
            }
        } else {
            if Self::menu_button_item(
                ui,
                "Add Sibling After",
                Some("Enter".into()),
                !edit_disabled,
            ) {
                self.queue(Action::AddSiblingAfter);
            }
            if Self::menu_button_item(
                ui,
                "Add Sibling Before",
                Some("Shift+Enter".into()),
                !edit_disabled,
            ) {
                self.queue(Action::AddSiblingBefore);
            }
        }
        if Self::menu_button_item(ui, "Edit Text", Some("F2".into()), !edit_disabled) {
            self.queue(Action::EditText);
        }
        if Self::menu_button_item(
            ui,
            "Delete Node",
            Some("Del".into()),
            self.editor.can_delete(),
        ) {
            self.queue(Action::DeleteNode);
        }
        ui.separator();
        if Self::menu_button_item(ui, "Move Up", None, self.editor.can_move_up()) {
            self.queue(Action::MoveUp);
        }
        if Self::menu_button_item(ui, "Move Down", None, self.editor.can_move_down()) {
            self.queue(Action::MoveDown);
        }
        if Self::menu_button_item(ui, "Promote", None, self.editor.can_promote()) {
            self.queue(Action::Promote);
        }
        if Self::menu_button_item(ui, "Demote", None, self.editor.can_demote()) {
            self.queue(Action::Demote);
        }
        ui.separator();
        if Self::menu_button_item(ui, "Node Text Color…", None, !edit_disabled) {
            self.queue(Action::ColorDialog(ColorTarget::Text));
        }
        if Self::menu_button_item(ui, "Node Background Color…", None, !edit_disabled) {
            self.queue(Action::ColorDialog(ColorTarget::Background));
        }
        if Self::menu_button_item(ui, "Edge Color…", None, !root_selected && !edit_disabled) {
            self.queue(Action::ColorDialog(ColorTarget::Edge));
        }
        if Self::menu_button_item(ui, "Reset Colors", None, !edit_disabled) {
            self.queue(Action::ResetColors);
        }
        ui.separator();
        if Self::menu_button_item(
            ui,
            "Toggle Folded",
            Some("Space".into()),
            self.editor.can_toggle_fold(),
        ) {
            self.queue(Action::ToggleFold);
        }
    }

    pub(super) fn status_bar_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let zoom_text = format!("{}%", self.editor.viewport.zoom_percent());
            let zoom_button = ui.button(zoom_text).on_hover_text("Reset zoom to 100%");
            if zoom_button.clicked() {
                zoom_button.surrender_focus();
                self.queue(Action::ActualSize);
            }
            if self.read_only {
                ui.separator();
                ui.label("Read-only");
            }
            if let Some(status) = &self.status
                && status.at.elapsed() < STATUS_DURATION
            {
                ui.separator();
                ui.label(&status.text);
            }
        });
    }
}
