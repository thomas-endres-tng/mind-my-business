use std::time::{Duration, Instant};

use eframe::egui::text::CCursorRange;
use eframe::egui::widgets::text_edit::TextEditState;
use eframe::egui::{
    self, Align, CursorIcon, FontId, Key, Layout, Modifiers, PointerButton, Pos2, Rect as EguiRect,
    Sense, TextEdit, Ui, UiBuilder, Vec2 as EguiVec2,
};
use mindmap_editor::{Editor, Viewport};
use mindmap_layout::{FONT_SIZE, NODE_H_PADDING, NODE_V_PADDING};
use mindmap_model::NodeId;

use super::{AppState, CursorPlacement, InitialViewMode, edit_widget_id};
use crate::canvas::{DEFAULT_TEXT_COLOR, PaintParams, paint_map, to_color32, to_screen_rect};

impl AppState {
    pub(super) fn canvas_ui(&mut self, ui: &mut Ui) {
        let available = ui.available_size();
        let (canvas_rect, response) = ui.allocate_exact_size(available, Sense::click_and_drag());
        self.last_canvas_rect = Some(canvas_rect);
        let ctx = ui.ctx().clone();
        self.editor
            .viewport
            .set_size(canvas_rect.width(), canvas_rect.height());
        self.ensure_layout(&ctx);

        if !self.viewport_initialized && canvas_rect.width() > 0.0 {
            match self.initial_view_mode {
                InitialViewMode::New => self.editor.initial_view_new(&self.layout),
                InitialViewMode::Open => self.editor.initial_view_open(&self.layout),
            }
            self.viewport_initialized = true;
        }

        let modal = self.modal_open();
        let edit_active_at_start = self.editor.is_editing();
        let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
        let pointer_in_canvas = pointer_pos
            .map(|p| canvas_rect.contains(p))
            .unwrap_or(false);

        // Scroll and pinch/wheel zoom.
        if !modal && pointer_in_canvas {
            let (scroll, zoom_delta, shift) =
                ctx.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.shift));
            if (zoom_delta - 1.0).abs() > 1e-4 {
                if let Some(p) = pointer_pos {
                    let sx = p.x - canvas_rect.left();
                    let sy = p.y - canvas_rect.top();
                    self.editor.viewport.zoom_about(zoom_delta, sx, sy);
                }
            } else if scroll != EguiVec2::ZERO {
                if shift {
                    self.editor.viewport.pan(scroll.y, 0.0);
                } else {
                    self.editor.viewport.pan(scroll.x, scroll.y);
                }
            }
        }

        // Panning diffs + click handling.
        if !modal {
            self.handle_canvas_pointer(ui, &ctx, &canvas_rect, &response);
        }

        // Hover feedback.
        let hover_indicator = if !modal && pointer_in_canvas && !self.empty_drag_active {
            pointer_pos
                .and_then(|p| {
                    self.editor.hit_test_screen(
                        p.x - canvas_rect.left(),
                        p.y - canvas_rect.top(),
                        &self.layout,
                    )
                })
                .and_then(|(node, is_ind)| if is_ind { Some(node) } else { None })
        } else {
            None
        };
        if hover_indicator.is_some() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        } else if (!modal && pointer_in_canvas && self.empty_drag_active)
            || response.dragged_by(PointerButton::Middle)
            || (response.dragged_by(PointerButton::Primary)
                && ctx.input(|i| i.key_down(Key::Space)))
        {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        }

        // Paint map (offset screen coords into canvas-local coordinates).
        let painter = ui.painter_at(canvas_rect);
        let local_viewport = Viewport {
            camera_x: self.editor.viewport.camera_x,
            camera_y: self.editor.viewport.camera_y,
            zoom: self.editor.viewport.zoom,
            width: self.editor.viewport.width,
            height: self.editor.viewport.height,
        };
        let editing_node = self.editor.edit_session().map(|e| e.node());
        let params = PaintParams {
            doc: self.editor.doc(),
            layout: &self.layout,
            viewport: &local_viewport,
            selected: self.editor.selected_id(),
            editing: editing_node,
            hover_indicator,
        };
        // `paint_map` fills with canvas bg; painting is clipped to canvas rect.
        paint_map(&painter, canvas_rect, canvas_rect.min, &params);

        // Context menu.
        if !modal {
            let target = self.context_menu_target;
            response.context_menu(|ui| {
                if target.is_some() {
                    self.context_menu_ui(ui);
                }
            });
        }

        // In-place text editor overlay. If edit mode starts this frame (double-click),
        // the editor is rendered next frame so focus can be requested reliably.
        if !modal && edit_active_at_start && self.editor.is_editing() {
            self.render_edit_overlay(ui);
        }
    }

    pub(super) fn handle_canvas_pointer(
        &mut self,
        _ui: &mut Ui,
        ctx: &egui::Context,
        canvas_rect: &EguiRect,
        response: &egui::Response,
    ) {
        let now = self.now_ms();
        let canvas_left = canvas_rect.left();
        let canvas_top = canvas_rect.top();

        // Handle panning drag delta.
        let drag_delta = response.drag_delta();
        let space_down = ctx.input(|i| i.key_down(Key::Space));
        let middle_drag = response.dragged_by(PointerButton::Middle);
        let primary_drag = response.dragged_by(PointerButton::Primary);
        if primary_drag && space_down {
            self.space_used_for_drag = true;
        }
        if (middle_drag || (primary_drag && (space_down || self.empty_drag_active)))
            && drag_delta != EguiVec2::ZERO
        {
            self.editor.viewport.pan(drag_delta.x, drag_delta.y);
        }
        let primary_pressed = ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        let primary_released = ctx.input(|i| i.pointer.button_released(PointerButton::Primary));
        if primary_pressed
            && let Some(p) = ctx.input(|i| i.pointer.interact_pos())
            && canvas_rect.contains(p)
            && !space_down
            && !self.editor.is_editing()
        {
            let hit =
                self.editor
                    .hit_test_screen(p.x - canvas_left, p.y - canvas_top, &self.layout);
            self.empty_drag_active = hit.is_none();
        }
        if primary_released || response.drag_stopped_by(PointerButton::Primary) {
            self.empty_drag_active = false;
        }

        let clicked = response.clicked_by(PointerButton::Primary);
        let mut double_clicked = response.double_clicked_by(PointerButton::Primary);
        let secondary_clicked = response.secondary_clicked();
        let pointer = ctx.input(|i| i.pointer.interact_pos());

        if !(double_clicked || clicked || secondary_clicked) {
            return;
        }
        let Some(pos) = pointer else {
            return;
        };

        // Clicking inside the active node editor is handled by the TextEdit widget.
        if self.editor.is_editing() {
            let edited_node = self.editor.edit_session().map(|e| e.node());
            let inside_editor = edited_node
                .and_then(|n| self.layout.rect(n))
                .map(|r| {
                    let s = to_screen_rect(&self.editor.viewport, r);
                    EguiRect::from_min_size(
                        Pos2::new(s.left() + canvas_left, s.top() + canvas_top),
                        EguiVec2::new(s.width(), s.height()),
                    )
                    .contains(pos)
                })
                .unwrap_or(false);
            if inside_editor {
                return;
            }
            // Clicking elsewhere commits the edit first, then the click is processed
            // against the updated layout.
            self.commit_edit_ui();
            self.ensure_layout(ctx);
        }

        if clicked {
            let now = Instant::now();
            if let Some((last_pos, last_time)) = self.last_primary_click {
                if now.duration_since(last_time) <= Duration::from_millis(400)
                    && last_pos.distance(pos) <= 8.0
                {
                    double_clicked = true;
                    self.last_primary_click = None;
                } else {
                    self.last_primary_click = Some((pos, now));
                }
            } else {
                self.last_primary_click = Some((pos, now));
            }
        } else if !double_clicked {
            self.last_primary_click = None;
        }
        let sx = pos.x - canvas_left;
        let sy = pos.y - canvas_top;
        let hit = self.editor.hit_test_screen(sx, sy, &self.layout);

        if secondary_clicked {
            if let Some((node, false)) = hit {
                self.editor.select_node(node, now);
                self.context_menu_target = Some(node);
            } else {
                self.context_menu_target = None;
            }
            return;
        }

        match hit {
            Some((node, true)) => {
                let folded = self
                    .editor
                    .doc()
                    .node(node)
                    .map(|n| n.folded)
                    .unwrap_or(false);
                self.editor.set_folded(node, !folded);
                self.invalidate_layout();
            }
            Some((node, false)) => {
                if double_clicked {
                    self.editor.select_node(node, now);
                    self.start_edit_with_cursor(Some(CursorPlacement::AtPos(pos)));
                } else if clicked {
                    self.editor.select_node(node, now);
                }
            }
            None => {}
        }
    }

    pub(super) fn render_edit_overlay(&mut self, ui: &mut Ui) {
        let Some(session) = self.editor.edit_session() else {
            self.edit_buffer = None;
            return;
        };
        let node_id = session.node();
        if self.edit_buffer.is_none() {
            self.edit_buffer = Some(session.original_text().to_string());
        }
        let Some(world_rect) = self.layout.rect(node_id) else {
            return;
        };
        let ctx = ui.ctx().clone();
        let canvas_rect = ui.max_rect();
        let screen = to_screen_rect(&self.editor.viewport, world_rect);
        let screen = EguiRect::from_min_size(
            Pos2::new(
                screen.left() + canvas_rect.left(),
                screen.top() + canvas_rect.top(),
            ),
            EguiVec2::new(screen.width(), screen.height()),
        );
        let zoom = self.editor.viewport.zoom;

        let ime_this_frame =
            ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))));
        // `consume_key` ignores extra Shift/Alt modifiers, so explicitly ensure
        // Shift+Enter is left for the TextEdit to insert a newline.
        let other_modifiers = ctx.input(|i| {
            i.modifiers.shift || i.modifiers.alt || i.modifiers.command || i.modifiers.ctrl
        });
        let (enter, tab, esc) = ctx.input_mut(|i| {
            let enter =
                !ime_this_frame && !other_modifiers && i.consume_key(Modifiers::NONE, Key::Enter);
            let tab = !other_modifiers && i.consume_key(Modifiers::NONE, Key::Tab);
            let esc = i.consume_key(Modifiers::NONE, Key::Escape);
            (enter, tab, esc)
        });
        if esc {
            self.cancel_edit_ui();
            return;
        }
        if enter || tab {
            self.commit_edit_ui();
            return;
        }

        if self.edit_focus_pending {
            ctx.memory_mut(|m| m.request_focus(edit_widget_id()));
            self.edit_focus_pending = false;
            // Typing replaces the label before the editor is shown, so seed the original text
            // as the state Cmd+Z returns to. Start from a fresh state so undo and cursor
            // history from earlier edit sessions never leaks into this one.
            let mut state = TextEditState::default();
            let mut undoer = state.undoer();
            undoer.add_undo(&(
                CCursorRange::default(),
                self.editor
                    .edit_session()
                    .map(|s| s.original_text().to_owned())
                    .unwrap_or_default(),
            ));
            state.set_undoer(undoer);
            state.store(&ctx, edit_widget_id());
        }

        let inner = EguiRect::from_min_max(
            screen.min + EguiVec2::new(NODE_H_PADDING * zoom, NODE_V_PADDING * zoom),
            screen.max - EguiVec2::new(NODE_H_PADDING * zoom, NODE_V_PADDING * zoom),
        );
        let text_color = self
            .editor
            .doc()
            .node(node_id)
            .and_then(|n| n.text_color)
            .map(to_color32)
            .unwrap_or(DEFAULT_TEXT_COLOR);
        let mut buffer = self.edit_buffer.take().unwrap_or_default();
        let pending_cursor = self.edit_cursor_pending;
        let output = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    TextEdit::multiline(&mut buffer)
                        .id(edit_widget_id())
                        .frame(egui::Frame::NONE)
                        .desired_width(inner.width())
                        .desired_rows(1)
                        .font(FontId::proportional(FONT_SIZE * zoom))
                        .text_color(text_color)
                        .show(ui)
                },
            )
            .inner;
        let mut output = output;
        if let Some(placement) = pending_cursor {
            let range = match placement {
                CursorPlacement::SelectAll => CCursorRange::select_all(&output.galley),
                CursorPlacement::End => CCursorRange::one(output.galley.end()),
                CursorPlacement::AtPos(pos) => {
                    let local =
                        EguiVec2::new(pos.x - output.galley_pos.x, pos.y - output.galley_pos.y);
                    let cursor = output.galley.cursor_from_pos(local);
                    CCursorRange::one(cursor)
                }
            };
            output.state.cursor.set_char_range(Some(range));
            output.state.store(&ctx, edit_widget_id());
            self.edit_cursor_pending = None;
        }
        ctx.accesskit_node_builder(output.response.id, |node| {
            node.set_label("Node text");
        });
        if output.response.changed() {
            self.editor.set_edit_text(&buffer);
            self.invalidate_layout();
        }
        self.edit_buffer = Some(buffer);
        if output.response.lost_focus() && self.editor.is_editing() {
            self.commit_edit_ui();
        }
    }

    pub(super) fn start_edit_with_cursor(&mut self, placement: Option<CursorPlacement>) {
        if self.editor.is_editing() {
            return;
        }
        if self.editor.begin_edit() {
            self.edit_buffer = self.editor.edit_text().map(str::to_owned);
            self.edit_focus_pending = true;
            self.edit_cursor_pending = placement;
            self.invalidate_layout();
        }
    }

    pub(super) fn start_creation_with<F>(&mut self, f: F)
    where
        F: FnOnce(&mut Editor, i64) -> Option<NodeId>,
    {
        let now = self.now_ms();
        if let Some(_id) = f(&mut self.editor, now) {
            self.edit_buffer = Some(String::new());
            self.edit_focus_pending = true;
            self.edit_cursor_pending = None;
            self.invalidate_layout();
        }
    }

    pub(super) fn commit_edit_ui(&mut self) {
        self.editor.commit_edit(self.now_ms());
        self.edit_buffer = None;
        self.edit_cursor_pending = None;
        self.edit_focus_pending = false;
        self.invalidate_layout();
    }

    pub(super) fn cancel_edit_ui(&mut self) {
        self.editor.cancel_edit();
        self.edit_buffer = None;
        self.edit_cursor_pending = None;
        self.edit_focus_pending = false;
        self.invalidate_layout();
    }
}
