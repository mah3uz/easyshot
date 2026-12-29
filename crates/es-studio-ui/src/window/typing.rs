use super::pin::{How, Pin};
use super::placed::{Place, Placed};
use super::placed_frame::at;
use super::shot::Shot;
use crate::Item;
use crate::keys::{Command, Run};
use crate::strings::fl;
use crate::timeline::TypingWanted;
use crate::timeline::kinds::drawings::Draft;
use es_geom::{Affine, Point, Rect};
use es_text::TextLayout;
use es_ui::a11y::{Accessible, Role};
use es_ui::convert::px_point;
use es_ui::text_edit::{EditsText, TextEdit, place_caret, restart_blink, select_range};
use es_ui::theme::tokens;
use gpui::{
    AnyElement, App, Context, CursorStyle, ElementInputHandler, Hsla, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, ParentElement, PathBuilder, Pixels,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, px,
};
use std::ops::Range;
use std::sync::Arc;

/// The keys of the window stay away from a text field, and this is one to them.
const TYPING: &str = "StudioChoice StudioPlaced Input";
const ROOM_TO_PRESS: Pixels = px(4.);

type Before = (String, Range<usize>);

pub(super) struct Typing {
    pub item: Item,
    /// Not there before, so that it and its words are one step.
    draft: Option<Box<Draft>>,
    text: String,
    first: String,
    edit: TextEdit,
    undo: Vec<Before>,
    redo: Vec<Before>,
}

impl Typing {
    fn now(&self) -> Before {
        (self.text.clone(), self.edit.selection().clone())
    }
}

impl Pin {
    pub(super) fn start_typing(&mut self, cx: &mut Context<Self>) -> bool {
        self.type_in(None, cx)
    }

    pub(super) fn type_in(&mut self, draft: Option<Box<Draft>>, cx: &mut Context<Self>) -> bool {
        let Some(placed) = self.selected_placed(cx).filter(|_| self.can_edit(cx)) else {
            return false;
        };
        let Some(text) = placed.words().and_then(|drawing| drawing.text()) else {
            return false;
        };
        if draft.is_none() {
            self.session.update(cx, |session, _| session.end_drag());
        }
        self.typing = Some(Typing {
            item: placed.item,
            draft,
            text: text.to_owned(),
            first: text.to_owned(),
            edit: TextEdit::at_the_end_of(text),
            undo: Vec::new(),
            redo: Vec::new(),
        });
        restart_blink(self, cx);
        cx.notify();
        true
    }

    pub(super) fn type_soon(&mut self, wanted: &TypingWanted, cx: &mut Context<Self>) {
        self.typing_soon = Some((wanted.item, wanted.selects_all));
        cx.notify();
    }

    pub(super) fn type_if_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((item, selects_all)) = self.typing_soon else {
            return;
        };
        let placed = self.selected_placed(cx).filter(|p| p.item == item);
        if placed.and_then(|p| self.shot(p.on, cx)).is_none() {
            return;
        }
        self.typing_soon = None;
        cx.defer_in(window, move |this, window, cx| {
            window.focus(&this.focus, cx);
            if this.start_typing(cx) && selects_all {
                let words = this.edited_text(cx).unwrap_or_default().len();
                select_range(this, 0..words, cx);
            }
        });
    }

    fn show_words(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(placed) = self.selected_placed(cx) else {
            return;
        };
        let Some(drawing) = placed.words() else {
            return;
        };
        let place = Place::Shape(Box::new(drawing.with_text(text)));
        let is_in_a_drag = self.session.read(cx).is_in_a_drag();
        if let Some(typing) = &mut self.typing {
            typing.text = text.to_owned();
            if let Some(draft) = typing.draft.as_mut().filter(|_| is_in_a_drag) {
                draft.write(text);
                let (op, label) = (draft.op(false), draft.label());
                self.show_draft(op, label, cx);
                return self.type_on_in_the_drawn(cx);
            }
            typing.draft = None;
        }
        if let Some(op) = placed.put(&place) {
            let label = fl!("studio-step-words", name = placed.name.clone());
            self.put((placed.item, op), label, How::WithTheDrag, cx);
        }
    }

    fn undo_typing(&mut self, is_undo: bool, cx: &mut Context<Self>) {
        let Some(typing) = &mut self.typing else {
            return;
        };
        let now = typing.now();
        let (from, to) = match is_undo {
            true => (&mut typing.undo, &mut typing.redo),
            false => (&mut typing.redo, &mut typing.undo),
        };
        if let Some((text, selection)) = from.pop() {
            to.push(now);
            self.show_words(&text, cx);
            select_range(self, selection, cx);
        }
    }

    /// Undone from elsewhere or changed by someone else, the caret would be in a text that is gone.
    pub(super) fn keep_typing_only_in_its_own_text(&mut self, cx: &App) {
        let Some(typing) = &self.typing else {
            return;
        };
        let session = self.session.read(cx);
        let is_its_own = session
            .document()
            .and_then(|doc| super::placed::text_of(doc, typing.item))
            .is_some_and(|text| text == typing.text);
        if !is_its_own {
            self.typing = None;
        }
    }

    pub(super) fn typed(&self, placed: &Placed, shot: &Shot, cx: &mut Context<Self>) -> AnyElement {
        let t = tokens(cx).clone();
        let words = placed.words();
        let rect = words.map_or(placed.rect, |drawing| drawing.rect());
        let bounds = shot.bounds(shot.in_frame(rect)).dilate(ROOM_TO_PRESS);
        let marks = self.typing.as_ref().zip(self.edited_layout(cx));
        let marks = marks.map(|(typing, (layout, to_window))| {
            (typing.edit.marks(&layout, to_window, t.accent), to_window)
        });
        let text = self.edited_text(cx).unwrap_or_default();
        let (this, focus) = (cx.entity(), self.focus.clone());
        let over = canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, this), cx);
                for (rect, color) in marks.iter().flat_map(|(marks, _)| marks) {
                    if let Some((_, to_window)) = &marks {
                        paint(*rect, *to_window, *color, window);
                    }
                }
            },
        );
        at(self.in_view(bounds, cx))
            .id("placed-words")
            .accessible(Role::MultilineTextInput, placed.name.clone())
            .aria_value(text)
            .key_context(TYPING)
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(|this, run: &Run, _, cx| match run.0 {
                Command::Undo => this.undo_typing(true, cx),
                Command::Redo => this.undo_typing(false, cx),
                _ => cx.propagate(),
            }))
            .on_key_down(cx.listener(|this, e, _, cx| this.on_key(e, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    place_caret(this, e.position, e.modifiers.shift, cx);
                }),
            )
            .when(!placed.is_card(), |d| {
                let line = div().absolute().inset(ROOM_TO_PRESS);
                d.child(line.border_1().border_dashed().border_color(t.accent))
            })
            .child(over.absolute().inset_0())
            .into_any_element()
    }
}

fn paint(rect: Rect, to_window: Affine, color: Hsla, window: &mut Window) {
    let corner = |x, y| px_point(to_window * Point::new(x, y));
    let mut path = PathBuilder::fill();
    path.move_to(corner(rect.x0, rect.y0));
    path.line_to(corner(rect.x1, rect.y0));
    path.line_to(corner(rect.x1, rect.y1));
    path.line_to(corner(rect.x0, rect.y1));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

impl EditsText for Pin {
    fn text_edit(&self) -> Option<&TextEdit> {
        self.typing.as_ref().map(|typing| &typing.edit)
    }

    fn text_edit_mut(&mut self) -> Option<&mut TextEdit> {
        self.typing.as_mut().map(|typing| &mut typing.edit)
    }

    fn edited_text(&self, _: &App) -> Option<String> {
        self.typing.as_ref().map(|typing| typing.text.clone())
    }

    fn edited_layout(&self, cx: &App) -> Option<(Arc<TextLayout>, Affine)> {
        let placed = self.selected_placed(cx)?;
        let shot = self.shot(placed.on, cx)?;
        placed.words()?.layout(&shot)
    }

    fn set_edited_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(typing) = &mut self.typing
            && typing.edit.marked().is_none()
        {
            typing.undo.push(typing.now());
            typing.redo.clear();
        }
        self.show_words(text, cx);
    }

    /// Text left empty is put back as it was.
    fn end_text(&mut self, cx: &mut Context<Self>) {
        let Some(typing) = self.typing.take() else {
            return;
        };
        let is_undone = typing.text == typing.first || typing.text.trim().is_empty();
        let is_in_a_drag = self.session.read(cx).is_in_a_drag();
        if let Some(draft) = typing.draft.filter(|_| is_in_a_drag && !is_undone) {
            self.keep_draft(&draft, cx);
            return cx.notify();
        }
        self.session.update(cx, |session, cx| match is_undone {
            true => session.cancel_drag(cx),
            false => session.end_drag(),
        });
        cx.notify();
    }
}

es_ui::takes_text_input!(Pin);
