use eframe::egui::{self, Key, Modifiers};
use mindmap_editor::Direction;

use super::{Action, AppState, CursorPlacement};

impl AppState {
    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.modal_open() || self.editor.is_editing() || ctx.any_popup_open() {
            if ctx.input(|i| !i.key_down(Key::Space)) {
                self.space_used_for_drag = false;
            }
            return;
        }
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let cmd = Modifiers::COMMAND;

        let consume_non_repeat_key = |modifiers: Modifiers, key: Key| {
            ctx.input_mut(|i| {
                let mut non_repeat = false;
                i.events.retain(|e| match e {
                    egui::Event::Key {
                        key: event_key,
                        modifiers: event_modifiers,
                        pressed: true,
                        repeat,
                        ..
                    } if *event_key == key && event_modifiers.matches_logically(modifiers) => {
                        non_repeat |= !*repeat;
                        false
                    }
                    _ => true,
                });
                non_repeat
            })
        };

        // Text-focused widgets (e.g. path entry) are modal-gated; no other text widgets exist.
        let mut action: Option<Action> = None;
        // Arrow keys and Escape move the selection without producing an action.
        let mut navigated = false;

        if ctx.input_mut(|i| i.consume_key(cmd, Key::N)) {
            action = Some(Action::New);
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::O)) {
            action = Some(Action::OpenDialog);
        } else if ctx.input_mut(|i| i.consume_key(cmd_shift, Key::S)) {
            action = Some(Action::SaveAs);
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::S)) {
            action = Some(Action::Save);
        } else if cfg!(target_os = "macos") && ctx.input_mut(|i| i.consume_key(cmd, Key::Q)) {
            action = Some(Action::Quit);
        } else if ctx.input_mut(|i| i.consume_key(cmd_shift, Key::Z)) {
            action = Some(Action::Redo);
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::Z)) {
            action = Some(Action::Undo);
        } else if !cfg!(target_os = "macos") && ctx.input_mut(|i| i.consume_key(cmd, Key::Y)) {
            action = Some(Action::Redo);
        } else if consume_non_repeat_key(cmd, Key::ArrowUp) {
            action = Some(Action::MoveUp);
        } else if consume_non_repeat_key(cmd, Key::ArrowDown) {
            action = Some(Action::MoveDown);
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::ArrowLeft)) {
            action = Some(Action::Promote);
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::ArrowRight)) {
            action = Some(Action::Demote);
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::Num0)) {
            action = Some(Action::ActualSize);
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::Num1)) {
            action = Some(Action::FitToWindow);
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::Plus))
            || ctx.input_mut(|i| i.consume_key(cmd, Key::Equals))
        {
            action = Some(Action::ZoomIn);
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::Minus)) {
            action = Some(Action::ZoomOut);
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
            action = Some(Action::AddChild);
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Enter)) {
            action = Some(Action::AddSiblingBefore);
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            action = Some(Action::AddSiblingAfter);
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete))
            || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace))
        {
            action = Some(Action::DeleteNode);
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2)) {
            action = Some(Action::EditText);
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Space)) {
            action = Some(Action::UnfoldFirstChild);
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            let layout = self.layout.clone();
            self.editor.select_root(&layout);
            navigated = true;
        } else {
            let directions = [
                (Key::ArrowUp, Direction::Up),
                (Key::ArrowDown, Direction::Down),
                (Key::ArrowLeft, Direction::Left),
                (Key::ArrowRight, Direction::Right),
            ];
            for (key, dir) in directions {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                    self.ensure_layout(ctx);
                    self.editor.navigate(dir, &self.layout);
                    self.invalidate_layout();
                    navigated = true;
                    break;
                }
            }
        }

        // Plain Space toggles folding on key release unless it was used for Space+drag panning.
        if action.is_none() {
            let space_released = ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: Key::Space,
                            pressed: false,
                            modifiers,
                            ..
                        } if !modifiers.shift && !modifiers.command && !modifiers.alt
                    )
                })
            });
            if space_released {
                if self.space_used_for_drag {
                    self.space_used_for_drag = false;
                } else {
                    action = Some(Action::ToggleFold);
                }
            }
        }

        // Typing a printable character edits the selected node and replaces its text.
        if action.is_none() && !navigated {
            let typed = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Text(t)
                            if !t.trim().is_empty()
                                && !i.modifiers.command
                                && !i.modifiers.ctrl
                                && !i.modifiers.alt =>
                        {
                            Some(t.as_str())
                        }
                        _ => None,
                    })
                    .collect::<String>()
            });
            if !typed.is_empty() {
                self.start_edit_with_cursor(Some(CursorPlacement::End));
                self.editor.set_edit_text(&typed);
                self.edit_buffer = Some(typed);
            }
        }

        if let Some(a) = action {
            self.perform_action(a, ctx);
        }
    }
}
