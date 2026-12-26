use super::layout::Step;
use super::model::ViewMode;
use super::view::Gallery;
use gpui::{Context, KeyDownEvent, Window};
use std::path::PathBuf;
use uuid::Uuid;

fn step_for(key: &str) -> Option<Step> {
    Some(match key {
        "left" => Step::Left,
        "right" => Step::Right,
        "up" => Step::Up,
        "down" => Step::Down,
        "pageup" => Step::PageUp,
        "pagedown" => Step::PageDown,
        "home" => Step::First,
        "end" => Step::Last,
        _ => return None,
    })
}

impl Gallery {
    pub(super) fn on_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.handle_key(event, window, cx) {
            cx.stop_propagation();
        }
    }

    fn handle_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        let held = event.keystroke.modifiers;
        if held.control && self.view == ViewMode::Icons && self.size_key(key, cx) {
            return true;
        }
        if let Some(step) = step_for(key) {
            self.step_with(step, held.shift, held.control, cx);
            return true;
        }
        if held.control {
            match key {
                "a" => self.select_all(cx),
                "c" => self.copy_selected(cx),
                "space" => match self.selection.cursor() {
                    Some(id) => self.toggle(id, cx),
                    None => return false,
                },
                _ => return false,
            }
            return true;
        }
        match key {
            "escape" if self.preview.is_some() => self.close_preview(cx),
            "escape" if !self.selection.is_empty() || self.selection.cursor().is_some() => {
                self.clear_selection(cx)
            }
            "space" => self.toggle_preview(cx),
            "enter" => match self.selection.cursor() {
                Some(id) => self.activate(id, cx),
                None => return false,
            },
            // Held down, the key would delete one item after another.
            "delete" if event.is_held => {}
            "delete" => self.delete_selected(window, cx),
            "f2" => self.ask_rename(window, cx),
            _ => return false,
        }
        true
    }

    fn step_with(&mut self, step: Step, extend: bool, only_move: bool, cx: &mut Context<Self>) {
        let Some(to) = self.stepped(step) else {
            return;
        };
        if self.preview.is_some() {
            self.select(Some(to), cx);
            self.show_preview(to, cx);
        } else if extend {
            self.select_to(to, only_move, cx);
        } else if only_move {
            self.selection.move_cursor(to);
            self.reveal_selection();
            cx.notify();
        } else {
            self.select(Some(to), cx);
        }
    }

    /// The keyboard's place, marked only where the selection does not already show it.
    pub(super) fn shows_cursor(&self, id: Uuid, window: &Window) -> bool {
        self.selection.cursor() == Some(id)
            && self.focus.is_focused(window)
            && !(self.selection.len() == 1 && self.selection.contains(id))
    }

    /// A right-click outside the selection moves it there; inside, the menu acts on all of it.
    pub fn pick_for_menu(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if !self.selection.contains(id) {
            self.selection.only(id);
            cx.notify();
        }
    }

    /// Returns how many items the drag carries.
    pub(super) fn begin_drag(&mut self, id: Uuid, cx: &mut Context<Self>) -> usize {
        self.marquee = None;
        self.pick_for_menu(id, cx);
        self.selection.len()
    }

    pub(super) fn dragged_files(&self) -> Vec<PathBuf> {
        self.picked_items()
            .map(|i| i.file.clone())
            .filter(|f| f.is_file())
            .collect()
    }
}
