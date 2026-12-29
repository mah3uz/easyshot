use super::Script;
use crate::keys::{Command, Run};
use crate::strings::fl;
use es_ui::components::{Menu, MenuEntry, OpenMenu};
use es_ui::icons::IconName;
use gpui::{Bounds, Context, KeyDownEvent, MouseDownEvent, Pixels, Point, Window, px};
use std::cmp::Ordering;

const EDGE_STEP: Pixels = px(24.);

pub(super) struct Press {
    is_click: bool,
}

fn away(from: Pixels, to: Pixels, at: Pixels) -> Pixels {
    (from - at).max(at - to).max(px(0.))
}

fn nearer(a: (Pixels, Pixels), b: (Pixels, Pixels)) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

impl Script {
    fn nearest(&self, at: Point<Pixels>) -> Option<usize> {
        let places = self.places.borrow();
        let distance = |place: &Bounds<Pixels>| {
            let down = away(place.top(), place.bottom(), at.y);
            (down, away(place.left(), place.right(), at.x))
        };
        let nearest = places
            .iter()
            .min_by(|(_, a), (_, b)| nearer(distance(a), distance(b)));
        nearest.map(|(word, _)| *word)
    }

    pub(super) fn pressed(
        &mut self,
        word: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let extends = event.modifiers.shift;
        let is_double = event.click_count == 2;
        self.head = word;
        if !extends {
            self.anchor = word;
        }
        self.has_chosen = extends || is_double;
        self.press = Some(Press {
            is_click: !self.has_chosen,
        });
        cx.notify();
    }

    pub(super) fn dragged(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.press.is_none() {
            return;
        }
        let view = self.list.viewport_bounds();
        self.list.scroll_by(match at.y {
            y if y < view.top() => -EDGE_STEP,
            y if y > view.bottom() => EDGE_STEP,
            _ => px(0.),
        });
        let Some(word) = self.nearest(at) else {
            return;
        };
        if word != self.head {
            self.head = word;
            self.has_chosen = true;
            if let Some(press) = &mut self.press {
                press.is_click = false;
            }
        }
        cx.notify();
    }

    pub(super) fn released(&mut self, cx: &mut Context<Self>) {
        if self.press.take().is_some_and(|press| press.is_click) {
            self.go_to(self.head, cx);
        }
    }

    pub fn choose_all(&mut self, cx: &mut Context<Self>) {
        self.anchor = 0;
        self.head = self.text.words.len().saturating_sub(1);
        self.has_chosen = !self.text.words.is_empty();
        cx.notify();
    }

    pub(super) fn step_back(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.has_chosen) {
            cx.notify();
        } else {
            cx.propagate();
        }
    }

    fn line_away(&self, is_down: bool) -> usize {
        let last = self.text.words.len().saturating_sub(1);
        let next_to = |word: usize| match is_down {
            true => (word + 1).min(last),
            false => word.saturating_sub(1),
        };
        let places = self.places.borrow();
        let Some(from) = places.get(&self.head) else {
            return next_to(self.head);
        };
        let middle = from.center();
        let is_past = |place: &Bounds<Pixels>| match is_down {
            true => place.top() >= from.bottom(),
            false => place.bottom() <= from.top(),
        };
        let past = places.iter().filter(|(_, place)| is_past(place));
        let distance = |place: &Bounds<Pixels>| {
            let down = (place.center().y - middle.y).abs();
            (down, away(place.left(), place.right(), middle.x))
        };
        let nearest = past.min_by(|(_, a), (_, b)| nearer(distance(a), distance(b)));
        nearest.map_or_else(|| next_to(self.head), |(word, _)| *word)
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.focus.is_focused(window) || self.text.words.is_empty() {
            return;
        }
        let keys = event.keystroke.modifiers;
        if keys.control || keys.alt || keys.platform {
            return;
        }
        let last = self.text.words.len() - 1;
        let back = match self.text.paragraphs[self.text.paragraph_of(self.head)].is_right_to_left {
            true => "right",
            false => "left",
        };
        let chosen = self.chosen().filter(|_| !keys.shift);
        let to = match event.keystroke.key.as_str() {
            "enter" => {
                cx.stop_propagation();
                return self.start_typing(window, cx);
            }
            "up" => self.line_away(false),
            "down" => self.line_away(true),
            key @ ("left" | "right") => match (key == back, chosen) {
                (true, Some(chosen)) => chosen.start,
                (false, Some(chosen)) => chosen.end - 1,
                (true, None) => self.head.saturating_sub(1),
                (false, None) => (self.head + 1).min(last),
            },
            _ => return,
        };
        cx.stop_propagation();
        self.head = to;
        self.has_chosen = keys.shift;
        self.to_show = Some(to);
        if keys.shift {
            self.follows = false;
        } else {
            self.anchor = to;
            self.go_to(to, cx);
        }
        cx.notify();
    }

    pub(super) fn open_menu(
        &mut self,
        word: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.chosen().is_some_and(|chosen| chosen.contains(&word)) {
            (self.anchor, self.head) = (word, word);
            self.has_chosen = true;
        }
        let correct = MenuEntry::new(fl!("studio-script-correct"))
            .icon(IconName::Pencil)
            .disabled(!self.can_correct(cx))
            .on_click(cx.listener(|this, _, window, cx| this.start_typing(window, cx)));
        let delete = MenuEntry::removing(fl!("studio-script-delete"))
            .key(Run(Command::DeleteClips))
            .disabled(!self.can_edit(cx))
            .on_click(cx.listener(|this, _, _, cx| this.cut_chosen(cx)));
        let menu = Menu::new().item(correct).separator().item(delete);
        let choices = menu.choices();
        let closed = |this: &mut Self| this.menu = None;
        let menu = OpenMenu::new(menu, at, self.focus.clone(), closed, window, cx);
        self.menu = Some((menu, choices));
        cx.notify();
    }
}
