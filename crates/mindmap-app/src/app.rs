//! Application state and egui UI for mind-my-business.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Align, Color32, CursorIcon, FontId, Id, Key, Layout, Modifiers, PointerButton, Pos2,
    Rect as EguiRect, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2 as EguiVec2,
    ViewportCommand, text::CCursorRange,
};
use mindmap_editor::{Direction, Editor, Viewport};
use mindmap_fs::{
    self, AUTOSAVE_INTERVAL, AutosaveTracker, FileBaseline, SaveReport, Settings, SettingsStore,
};
use mindmap_layout::{FONT_SIZE, LayoutResult, NODE_H_PADDING, NODE_V_PADDING, compute_layout};
use mindmap_model::{Color, Document, NodeId};

use crate::canvas::{
    DEFAULT_TEXT_COLOR, EguiMeasurer, PaintParams, SELECTION_BLUE, paint_map, to_color32,
    to_screen_rect,
};
use crate::palette::{SWATCHES, color_to_hex, parse_hex_color, readable_text_color};

mod actions;
mod canvas_ui;
mod dialogs;
mod files;
mod icons;
mod menus;
mod shortcuts;

const STATUS_DURATION: Duration = Duration::from_secs(5);
fn edit_widget_id() -> Id {
    Id::unique("mindmap_node_editor")
}
const APPLICATION_NAME: &str = "mind-my-business";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorTarget {
    Text,
    Background,
    Edge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingAction {
    New,
    OpenDialog,
    OpenFile(PathBuf),
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    New,
    OpenDialog,
    OpenRecent(PathBuf),
    ClearRecent,
    Save,
    SaveAs,
    Quit,
    Undo,
    Redo,
    AddChild,
    AddSiblingAfter,
    AddSiblingBefore,
    EditText,
    DeleteNode,
    MoveUp,
    MoveDown,
    Promote,
    Demote,
    ColorDialog(ColorTarget),
    ResetColors,
    ZoomIn,
    ZoomOut,
    ActualSize,
    FitToWindow,
    ToggleFold,
    UnfoldFirstChild,
    FoldAll,
    UnfoldAll,
    CenterOnSelection,
    ShowShortcuts,
    ShowAbout,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorDialogState {
    pub summary: String,
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictState {
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryState {
    pub autosave_path: PathBuf,
    pub original_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathMode {
    Open,
    Save,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathEntryState {
    pub mode: PathMode,
    pub input: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorDialogState {
    pub target: ColorTarget,
    pub selected: Option<Color>,
    pub hex: String,
    pub error: Option<String>,
}

impl ColorDialogState {
    fn open(target: ColorTarget, current: Option<Color>) -> Self {
        Self {
            target,
            selected: current,
            hex: current.map(color_to_hex).unwrap_or_default(),
            error: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    Unsaved { pending: PendingAction },
    Color(ColorDialogState),
    Error(ErrorDialogState),
    Conflict(ConflictState),
    Recovery(RecoveryState),
    Notice { title: String, message: String },
    Shortcuts,
    About,
    PathEntry(PathEntryState),
}

#[derive(Debug, Clone)]
pub struct StatusMessage {
    pub text: String,
    pub at: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CursorPlacement {
    SelectAll,
    AtPos(Pos2),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InitialViewMode {
    New,
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConflictChoice {
    Overwrite,
    SaveAs,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecoveryChoice {
    Recover,
    Discard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnsavedChoice {
    Save,
    DontSave,
    Cancel,
}

pub struct AppState {
    pub editor: Editor,
    pub layout: LayoutResult,
    pub layout_revision: u64,
    pub layout_valid: bool,
    pub viewport_initialized: bool,
    initial_view_mode: InitialViewMode,
    pub settings_store: SettingsStore,
    pub settings: Settings,
    pub config_dir: PathBuf,
    pub dialog: Option<Dialog>,
    pub baseline: Option<FileBaseline>,
    pub autosave_tracker: AutosaveTracker,
    pub status: Option<StatusMessage>,
    pub edit_buffer: Option<String>,
    edit_cursor_pending: Option<CursorPlacement>,
    edit_focus_pending: bool,
    context_menu_target: Option<NodeId>,
    empty_drag_active: bool,
    was_focused: bool,
    external_notice_key: Option<PackageBaselineKey>,
    allow_close: bool,
    pub exit_requested: bool,
    pending_actions: Vec<Action>,
    pub last_canvas_rect: Option<EguiRect>,
    last_title: String,
    space_used_for_drag: bool,
    last_primary_click: Option<(Pos2, Instant)>,
}

type PackageBaselineKey = FileBaseline;

impl AppState {
    /// Creates a new app state using the given settings store and config directory.
    pub fn new(settings_store: SettingsStore, config_dir: PathBuf) -> Self {
        let (settings, warning) = settings_store.load();
        let now_ms = current_time_ms();
        let editor = Editor::new(now_ms);
        let mut measurer = mindmap_layout::FixedMeasurer::default();
        let layout = compute_layout(&editor.doc, &mut measurer);
        let mut status = None;
        if let Some(w) = warning {
            status = Some(StatusMessage {
                text: w,
                at: Instant::now(),
            });
        }
        let mut state = Self {
            editor,
            layout,
            layout_revision: u64::MAX,
            layout_valid: false,
            viewport_initialized: false,
            initial_view_mode: InitialViewMode::New,
            settings_store,
            settings,
            config_dir,
            dialog: None,
            baseline: None,
            autosave_tracker: AutosaveTracker::new(AUTOSAVE_INTERVAL),
            status,
            edit_buffer: None,
            edit_cursor_pending: None,
            edit_focus_pending: false,
            context_menu_target: None,
            empty_drag_active: false,
            was_focused: true,
            external_notice_key: None,
            allow_close: false,
            exit_requested: false,
            pending_actions: Vec::new(),
            last_canvas_rect: None,
            last_title: String::new(),
            space_used_for_drag: false,
            last_primary_click: None,
        };
        // Handle crash recovery from a previous untitled session.
        let recovery = mindmap_fs::untitled_autosave_path(&state.config_dir);
        if recovery.exists() {
            state.dialog = Some(Dialog::Recovery(RecoveryState {
                autosave_path: recovery,
                original_path: None,
            }));
        }
        state
    }

    /// Launches app state and optionally validates/opens a CLI file.
    /// Returns Err only for CLI file failures that should exit non-zero before showing UI.
    pub fn launch(
        settings_store: SettingsStore,
        config_dir: PathBuf,
        file: Option<PathBuf>,
    ) -> Result<Self, String> {
        let mut state = Self::new(settings_store, config_dir);
        if let Some(path) = file {
            if !path.exists() {
                return Err(format!("file does not exist: {}", path.display()));
            }
            if !path.is_file() {
                return Err(format!("not a regular file: {}", path.display()));
            }
            // Validate load before showing the window (CLI error => exit 1).
            let (doc, warnings) = files::read_and_parse(&path)?;
            state.install_open_document(doc, path.clone(), false, warnings);
            let autosave = mindmap_fs::autosave_path_for(&path);
            if autosave.exists() {
                state.dialog = Some(Dialog::Recovery(RecoveryState {
                    autosave_path: autosave,
                    original_path: Some(path),
                }));
            }
        }
        Ok(state)
    }

    pub fn now_ms(&self) -> i64 {
        current_time_ms()
    }

    pub fn window_title(&self) -> String {
        let name = self
            .editor
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_string());
        let dirty = if self.editor.dirty() { "*" } else { "" };
        let ro = if self.editor.read_only {
            " (read-only)"
        } else {
            ""
        };
        format!("{dirty}{name}{ro} — {APPLICATION_NAME}")
    }

    fn modal_open(&self) -> bool {
        self.dialog.is_some()
    }

    fn set_status(&mut self, text: impl Into<String>) {
        self.status = Some(StatusMessage {
            text: text.into(),
            at: Instant::now(),
        });
    }

    fn show_error(&mut self, summary: impl Into<String>, details: impl Into<String>) {
        self.dialog = Some(Dialog::Error(ErrorDialogState {
            summary: summary.into(),
            details: details.into(),
        }));
    }

    fn persist_settings(&mut self) {
        if let Err(e) = self.settings_store.save(&self.settings) {
            crate::logging::warn(format!("{e}"));
        }
    }

    pub fn ensure_layout(&mut self, ctx: &egui::Context) {
        if self.layout_valid && self.layout_revision == self.editor.doc.revision {
            return;
        }
        let mut measurer = EguiMeasurer { ctx };
        self.layout = compute_layout(&self.editor.doc, &mut measurer);
        self.layout_revision = self.editor.doc.revision;
        self.layout_valid = true;
    }

    fn invalidate_layout(&mut self) {
        self.layout_valid = false;
    }

    fn relayout_and_reveal_selection(&mut self, ctx: &egui::Context) {
        self.invalidate_layout();
        self.ensure_layout(ctx);
        self.editor.reveal_selected(&self.layout);
    }

    // -----------------------------------------------------------------------
    // Root UI
    // -----------------------------------------------------------------------

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let modal_at_start = self.modal_open();

        // Focus-change external modification notice.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if !self.was_focused && focused && !modal_at_start {
            self.check_external_on_focus();
        }
        self.was_focused = focused;

        // Close request interception.
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.dialog.is_none() {
                if self.editor.edit.is_some() {
                    self.commit_edit_ui();
                }
                if self.editor.dirty() {
                    self.dialog = Some(Dialog::Unsaved {
                        pending: PendingAction::Quit,
                    });
                } else {
                    self.finish_quit(&ctx);
                }
            }
        }

        // Drag-and-drop file open.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() && !modal_at_start {
            if dropped.len() > 1 {
                self.set_status("Only the first dropped file was opened");
            }
            if let Some(first) = dropped.into_iter().next() {
                self.request_pending(PendingAction::OpenFile(first), &ctx);
            }
        }

        let title = self.window_title();
        if title != self.last_title {
            self.last_title = title.clone();
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
        self.update_window_geometry(&ctx);

        self.ensure_layout(&ctx);

        // Top menu bar.
        egui::Panel::top("menu_bar").show(ui, |ui| {
            if self.modal_open() {
                ui.disable();
            }
            self.menu_bar_ui(ui);
            ui.separator();
            self.toolbar_ui(ui);
        });

        // Bottom status bar.
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            self.status_bar_ui(ui);
        });

        // Central canvas.
        egui::CentralPanel::default().show(ui, |ui| {
            self.canvas_ui(ui);
        });

        // Queue actions from menu/canvas get applied now.
        let actions = std::mem::take(&mut self.pending_actions);
        for action in actions {
            self.perform_action(action, &ctx);
        }

        self.ensure_layout(&ctx);
        self.handle_shortcuts(&ctx);

        self.render_dialogs(&ctx);

        if self.dialog.is_none() && self.editor.edit.is_none() && !self.modal_open() {
            self.tick_autosave();
        }

        self.schedule_repaint(&ctx);
    }

    fn update_window_geometry(&mut self, ctx: &egui::Context) {
        let size = ctx.content_rect().size();
        if size.x >= 640.0 && size.y >= 480.0 {
            self.settings.window.width = size.x;
            self.settings.window.height = size.y;
        }
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        self.settings.window.maximized = maximized;
    }

    fn schedule_repaint(&self, ctx: &egui::Context) {
        if let Some(status) = &self.status {
            let elapsed = status.at.elapsed();
            if elapsed < STATUS_DURATION {
                ctx.request_repaint_after(STATUS_DURATION - elapsed);
            }
        }
        if self.editor.dirty() && self.editor.edit.is_none() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn queue(&mut self, action: Action) {
        self.pending_actions.push(action);
    }

    // -----------------------------------------------------------------------
    // Menu bar, context menu, status bar
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Canvas
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Shortcuts
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Actions and persistence
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Dialogs
    // -----------------------------------------------------------------------
}

impl Drop for AppState {
    fn drop(&mut self) {
        // Best-effort persistence on normal shutdown.
        let _ = self.settings_store.save(&self.settings);
    }
}

fn current_time_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
