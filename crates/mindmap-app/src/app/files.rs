use std::path::{Path, PathBuf};
use std::time::Instant;

use eframe::egui::{self, ViewportCommand};
use mindmap_editor::Editor;
use mindmap_fs::SaveReport;
use mindmap_model::Document;

use super::{
    AppState, ConflictState, Dialog, InitialViewMode, PathEntryState, PathMode, RecoveryState,
    SaveOutcome,
};

impl AppState {
    pub(super) fn install_new_document(&mut self) {
        if self.editor.dirty() {
            self.discard_autosave_for_current();
        }
        let (w, h) = (self.editor.viewport.width, self.editor.viewport.height);
        self.editor = Editor::new(self.now_ms());
        self.editor.viewport.set_size(w, h);
        self.path = None;
        self.read_only = false;
        self.initial_view_mode = InitialViewMode::New;
        self.viewport_initialized = false;
        self.layout_valid = false;
        self.baseline = None;
        self.external_notice_baseline = None;
        self.edit_buffer = None;
        self.context_menu_target = None;
        self.dialog = None;
        self.autosave_tracker.reset(Instant::now());
        self.autosave_tracker.mark_saved_or_discarded();
    }

    pub(super) fn discard_autosave_for_current(&mut self) {
        let path = if let Some(file) = &self.path {
            mindmap_fs::autosave_path_for(file)
        } else {
            mindmap_fs::untitled_autosave_path(&self.config_dir)
        };
        mindmap_fs::remove_autosave(&path);
    }

    pub fn open_file_direct(&mut self, path: PathBuf) {
        crate::logging::debug(format!("opening map {}", path.display()));
        let (doc, warnings) = match read_and_parse(&path) {
            Ok(r) => r,
            Err(e) => {
                self.show_error(format!("Could not open {}", path.display()), e);
                return;
            }
        };
        let original_path = path.clone();
        self.install_open_document(doc, path, false, warnings);
        // If a sibling autosave exists, offer recovery over the loaded original.
        let autosave = mindmap_fs::autosave_path_for(&original_path);
        if autosave.exists() {
            self.dialog = Some(Dialog::Recovery(RecoveryState {
                autosave_path: autosave,
                original_path: Some(original_path),
            }));
        }
    }

    pub(super) fn install_open_document(
        &mut self,
        doc: Document,
        path: PathBuf,
        dirty: bool,
        warnings: Vec<String>,
    ) {
        if self.editor.dirty() {
            self.discard_autosave_for_current();
        }
        let (w, h) = (self.editor.viewport.width, self.editor.viewport.height);
        let mut editor = Editor::from_document(doc, dirty);
        editor.viewport.set_size(w, h);
        self.editor = editor;
        self.read_only = mindmap_fs::is_file_read_only(&path);
        self.path = Some(path.clone());
        self.initial_view_mode = InitialViewMode::Open;
        self.viewport_initialized = false;
        self.layout_valid = false;
        self.baseline = mindmap_fs::capture_baseline(&path).ok().flatten();
        self.external_notice_baseline = None;
        self.edit_buffer = None;
        self.context_menu_target = None;
        self.dialog = None;
        self.autosave_tracker.reset(Instant::now());
        if !dirty {
            self.settings.last_open_dir = path.parent().map(Path::to_path_buf);
            mindmap_fs::add_recent(&mut self.settings.recent_files, &path);
            self.persist_settings();
        }
        if dirty {
            self.set_status("Recovered unsaved changes from autosave");
        } else if warnings.is_empty() {
            self.set_status(format!("Opened {}", path.display()));
        } else {
            self.set_status(format!(
                "Opened with {} warning(s): {}",
                warnings.len(),
                warnings.join("; ")
            ));
        }
    }

    pub(super) fn install_recovered_untitled(&mut self, doc: Document, warnings: Vec<String>) {
        let (w, h) = (self.editor.viewport.width, self.editor.viewport.height);
        let mut editor = Editor::from_document(doc, true);
        editor.viewport.set_size(w, h);
        self.editor = editor;
        self.path = None;
        self.read_only = false;
        self.initial_view_mode = InitialViewMode::Open;
        self.viewport_initialized = false;
        self.layout_valid = false;
        self.baseline = None;
        self.edit_buffer = None;
        self.autosave_tracker.reset(Instant::now());
        self.set_status(if warnings.is_empty() {
            "Recovered untitled map from autosave".to_string()
        } else {
            format!(
                "Recovered with {} warning(s): {}",
                warnings.len(),
                warnings.join("; ")
            )
        });
    }

    pub(super) fn save_current(&mut self, ctx: &egui::Context) -> SaveOutcome {
        let Some(path) = self.path.clone() else {
            return self.save_as(ctx);
        };
        if self.read_only {
            self.show_error(
                format!("{} is read-only", path.display()),
                "The file cannot be written. Use File > Save As… to save to a writable location.",
            );
            return SaveOutcome::Failed;
        }
        if let Some(baseline) = &self.baseline
            && mindmap_fs::is_externally_modified(&path, baseline)
        {
            self.dialog = Some(Dialog::Conflict(ConflictState { path }));
            return SaveOutcome::Cancelled;
        }
        self.save_to_path_direct(&path)
    }

    pub fn save_to_path_direct(&mut self, path: &Path) -> SaveOutcome {
        crate::logging::debug(format!("saving map to {}", path.display()));
        let previous_path = self.path.clone();
        match mindmap_fs::save_document(path, self.editor.doc()) {
            Ok(report) => {
                // Remove autosaves for both old and new paths.
                if let Some(old) = &previous_path {
                    mindmap_fs::remove_autosave(&mindmap_fs::autosave_path_for(old));
                }
                mindmap_fs::remove_autosave(&mindmap_fs::autosave_path_for(path));
                mindmap_fs::remove_autosave(&mindmap_fs::untitled_autosave_path(&self.config_dir));
                self.path = Some(path.to_path_buf());
                self.editor.mark_saved();
                self.read_only = false;
                self.baseline = mindmap_fs::capture_baseline(path).ok().flatten();
                self.external_notice_baseline = None;
                self.autosave_tracker.mark_saved_or_discarded();
                self.settings.last_save_dir = path.parent().map(Path::to_path_buf);
                mindmap_fs::add_recent(&mut self.settings.recent_files, path);
                self.persist_settings();
                self.report_save_success(&report);
                self.dialog = None;
                SaveOutcome::Saved
            }
            Err(e) => {
                crate::logging::warn(format!("save failed for {}: {e}", path.display()));
                self.show_error(
                    format!(
                        "Could not save {}. The original file was not changed.",
                        path.display()
                    ),
                    e.to_string(),
                );
                SaveOutcome::Failed
            }
        }
    }

    pub(super) fn report_save_success(&mut self, report: &SaveReport) {
        if report.warnings.is_empty() {
            self.set_status("Saved");
        } else {
            self.set_status(format!(
                "Saved with warnings: {}",
                report.warnings.join("; ")
            ));
        }
    }

    /// Saves to an explicit path (as chosen by Save As), appending `.mm` if needed.
    pub fn save_as_path(&mut self, path: &Path) -> SaveOutcome {
        let mut path = path.to_path_buf();
        if path.extension().is_none() {
            path.set_extension("mm");
        }
        self.save_to_path_direct(&path)
    }

    pub(super) fn save_as(&mut self, _ctx: &egui::Context) -> SaveOutcome {
        let default_name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled.mm".to_string());
        let dir = self
            .settings
            .last_save_dir
            .clone()
            .or_else(|| self.settings.last_open_dir.clone());
        match safe_save_file(dir.as_deref(), &default_name) {
            Ok(Some(mut path)) => {
                if path.extension().is_none() {
                    path.set_extension("mm");
                }
                self.save_to_path_direct(&path)
            }
            Ok(None) => SaveOutcome::Cancelled,
            Err(()) => {
                self.dialog = Some(Dialog::PathEntry(PathEntryState {
                    mode: PathMode::Save,
                    input: default_dir_string(dir.as_deref()),
                    message: Some(
                        "The native file dialog is unavailable. Enter a path to save to."
                            .to_string(),
                    ),
                }));
                SaveOutcome::Cancelled
            }
        }
    }

    pub(super) fn check_external_on_focus(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let Some(baseline) = self.baseline.clone() else {
            return;
        };
        if mindmap_fs::is_externally_modified(&path, &baseline)
            && self.external_notice_baseline.as_ref() != Some(&baseline)
        {
            self.external_notice_baseline = Some(baseline);
            self.dialog = Some(Dialog::Notice {
                title: "File changed on disk".to_string(),
                message: format!(
                    "{} was modified by another program. Saving will ask before overwriting it.",
                    path.display()
                ),
            });
        }
    }

    pub(super) fn finish_quit(&mut self, ctx: &egui::Context) {
        self.discard_autosave_for_current();
        self.persist_settings();
        self.allow_close = true;
        self.exit_requested = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    pub(super) fn tick_autosave(&mut self) {
        let now = Instant::now();
        let revision = self.editor.doc().revision();
        if !self
            .autosave_tracker
            .tick(now, self.editor.dirty(), revision)
        {
            return;
        }
        // A failure is already shown in the status bar and logged by `autosave_now`.
        let _ = self.autosave_now();
    }

    /// Writes an autosave snapshot immediately (also used by tests).
    pub fn autosave_now(&mut self) -> Result<(), mindmap_fs::FsError> {
        let revision = self.editor.doc().revision();
        let path = if let Some(file) = &self.path {
            mindmap_fs::autosave_path_for(file)
        } else {
            mindmap_fs::untitled_autosave_path(&self.config_dir)
        };
        match mindmap_fs::write_autosave(&path, self.editor.doc()) {
            Ok(()) => {
                crate::logging::debug(format!("autosaved to {}", path.display()));
                self.autosave_tracker.record_autosaved(revision);
                Ok(())
            }
            Err(e) => {
                crate::logging::warn(format!("autosave failed: {e}"));
                self.set_status(format!("Autosave failed: {e}"));
                Err(e)
            }
        }
    }

    pub fn persist_settings_on_exit(&mut self) {
        self.persist_settings();
    }
}

pub(super) fn read_and_parse(path: &Path) -> Result<(Document, Vec<String>), String> {
    let bytes = mindmap_fs::read_bytes(path).map_err(|e| e.to_string())?;
    let result =
        mindmap_format::parse_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((result.document, result.warnings))
}

pub(super) fn default_dir_string(dir: Option<&Path>) -> String {
    dir.map(|d| d.to_string_lossy().into_owned() + "/")
        .unwrap_or_default()
}

#[cfg(target_os = "linux")]
pub(super) fn native_dialog_backend_available() -> bool {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() {
        return true;
    }
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        return Path::new(&runtime).join("bus").exists();
    }
    false
}

#[cfg(not(target_os = "linux"))]
pub(super) fn native_dialog_backend_available() -> bool {
    true
}

pub(super) fn safe_pick_file(dir: Option<&Path>) -> Result<Option<PathBuf>, ()> {
    if !native_dialog_backend_available() {
        return Err(());
    }
    let mut dialog = rfd::FileDialog::new().add_filter("Mind Maps", &["mm"]);
    if let Some(d) = dir {
        dialog = dialog.set_directory(d);
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| dialog.pick_file())) {
        Ok(path) => Ok(path),
        Err(_) => Err(()),
    }
}

pub(super) fn safe_save_file(
    dir: Option<&Path>,
    default_name: &str,
) -> Result<Option<PathBuf>, ()> {
    if !native_dialog_backend_available() {
        return Err(());
    }
    let mut dialog = rfd::FileDialog::new()
        .add_filter("Mind Maps", &["mm"])
        .set_file_name(default_name);
    if let Some(d) = dir {
        dialog = dialog.set_directory(d);
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| dialog.save_file())) {
        Ok(path) => Ok(path),
        Err(_) => Err(()),
    }
}
