use eframe::egui::{self, Key, Modifiers};
use mindmap_editor::Direction;

use super::{Action, AppState};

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

        // Text-focused widgets (e.g. path entry) are modal-gated; no other text widgets exist.
        let mut action: Option<Action> = None;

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
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::ArrowUp)) {
            action = Some(Action::MoveUp);
        } else if ctx.input_mut(|i| i.consume_key(cmd, Key::ArrowDown)) {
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

        if let Some(a) = action {
            self.perform_action(a, ctx);
        }
    }
}
