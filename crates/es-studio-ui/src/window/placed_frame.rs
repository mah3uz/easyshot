use super::pin::{Held, Holding, How, LINE, Pin};
use super::placed::{Grip, Hold, Lines, Placed};
use super::shot::Shot;
use crate::Item;
use crate::keys::PLACED;
use crate::strings::fl;
use es_anno::Handle;
use es_geom::Size;
use es_ui::a11y::{Accessible, Role};
use es_ui::text_edit::{EditsText, place_caret};
use es_ui::theme::tokens;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, Div, InteractiveElement, IntoElement, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Point,
    StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px, size,
};

const OUTLINE: Pixels = px(1.5);
const CORNER: Pixels = px(10.);
const SIDE: (Pixels, Pixels) = (px(16.), px(6.));
const ROOM_FOR_ONE_SIDE: Pixels = px(32.);
const REACH: Pixels = px(11.);
const ROOM_FOR_SIDES: Pixels = px(48.);
const SNAPPED: Pixels = px(1.);
const FROM_THE_PANE: Pixels = px(6.);
const KEY_STEP: f64 = 2. / 1080.;
const LONG_KEY_STEP: f64 = 10. * KEY_STEP;

pub(super) fn at(bounds: Bounds<Pixels>) -> Div {
    div()
        .absolute()
        .left(bounds.origin.x)
        .top(bounds.origin.y)
        .w(bounds.size.width)
        .h(bounds.size.height)
}

fn is_empty(bounds: &Bounds<Pixels>) -> bool {
    bounds.size.width <= px(0.) || bounds.size.height <= px(0.)
}

impl Pin {
    fn seen(&self, placed: &Placed, cx: &App) -> Option<(Shot, Bounds<Pixels>)> {
        let shot = self.shot(placed.on, cx)?;
        let whole = shot.bounds(shot.in_frame(placed.rect));
        let seen = whole.intersect(&shot.clip()).intersect(&shot.picture);
        (!is_empty(&seen)).then_some((shot, seen))
    }

    pub(super) fn top_at(&self, at: Point<Pixels>, cx: &App) -> Option<Placed> {
        let is_there = |p: &Placed| {
            self.seen(p, cx)
                .is_some_and(|(shot, seen)| seen.contains(&at) && p.is_hit(&shot, at))
        };
        self.placed(cx).into_iter().rev().find(is_there)
    }

    pub(super) fn select_at(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) -> Option<Item> {
        let top = self.top_at(at, cx)?.item;
        self.session.update(cx, |s, cx| s.select([top], cx));
        Some(top)
    }

    pub(super) fn selected_placed(&self, cx: &App) -> Option<Placed> {
        let selected = self.selected(cx)?;
        self.placed(cx).into_iter().find(|p| p.item == selected)
    }

    fn framed(&self, cx: &App) -> Option<(Placed, Shot)> {
        let placed = self.selected_placed(cx).filter(|_| self.can_edit(cx))?;
        let shot = match self.seen(&placed, cx) {
            Some((shot, _)) => shot,
            None if self.held.is_some() => self.shot(placed.on, cx)?,
            None => return None,
        };
        Some((placed, shot))
    }

    pub fn placed_frame(&self, cx: &App) -> Option<Bounds<Pixels>> {
        let is_framed = |p: &Placed| p.has_frame() && self.drawing.is_none();
        let (placed, shot) = self.framed(cx).filter(|(p, _)| is_framed(p))?;
        Some(shot.bounds(shot.in_frame(placed.rect)))
    }

    pub fn placed_ends(&self, cx: &App) -> Vec<Point<Pixels>> {
        let Some((placed, shot)) = self.framed(cx) else {
            return Vec::new();
        };
        placed.ends(&shot).into_iter().map(|(_, at)| at).collect()
    }

    pub fn snapped_to(&self) -> [Option<f64>; 2] {
        self.held.as_ref().map(|h| h.lines).unwrap_or_default()
    }

    fn press_placed(
        &mut self,
        event: &MouseDownEvent,
        hold: Hold,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus, cx);
        if event.click_count > 1 && hold == Hold::By(Grip::INSIDE) && self.start_typing(cx) {
            return place_caret(self, event.position, false, cx);
        }
        if let Some(start) = self.selected_placed(cx).filter(|p| !p.is_card()) {
            let start = Box::new(start);
            self.hold(Holding::Placed { hold, start }, event.position, cx);
        }
    }

    fn press_picture(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_text(cx);
        if self.select_at(event.position, cx).is_some() {
            self.press_placed(event, Hold::By(Grip::INSIDE), window, cx);
        }
    }

    fn hover_picture(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let over = self.top_at(at, cx).map(|top| top.item);
        if self.over != over {
            self.over = over;
            cx.notify();
        }
    }

    pub(super) fn drag_placed(&mut self, keys: Modifiers, cx: &mut Context<Self>) {
        let Some(Held {
            from,
            to,
            what: Holding::Placed { hold, start },
            is_moved: true,
            ..
        }) = &self.held
        else {
            return;
        };
        let Some(shot) = self.shot(start.on, cx) else {
            return;
        };
        let (hold, (place, lines)) = (*hold, start.dragged(&shot, *hold, *to - *from, keys));
        if let Some(held) = &mut self.held {
            held.lines = lines;
        }
        let Some(placed) = self.selected_placed(cx).filter(|p| p.place() != place) else {
            return;
        };
        let name = placed.name.clone();
        let label = match hold {
            Hold::By(Grip::INSIDE) => fl!("studio-step-placed-move", name = name),
            _ => fl!("studio-step-placed-size", name = name),
        };
        if let Some(op) = placed.put(&place) {
            self.put((placed.item, op), label, How::WithTheDrag, cx);
        }
    }

    pub(super) fn nudge_placed(
        &mut self,
        placed: &Placed,
        by: [f64; 2],
        keys: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let Some((shot, _)) = self.seen(placed, cx) else {
            return;
        };
        let step = if keys.shift { LONG_KEY_STEP } else { KEY_STEP };
        let step = step * shot.frame.width.min(shot.frame.height);
        let place = placed.moved_by(&shot, by.map(|by| by * step));
        if place != placed.place()
            && let Some(op) = placed.put(&place)
        {
            let label = fl!("studio-step-placed-move", name = placed.name.clone());
            self.put((placed.item, op), label, How::ByAKey, cx);
        }
    }

    pub(super) fn placed_parts(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.can_edit(cx) {
            return Vec::new();
        }
        let placed = self.placed(cx);
        if placed.is_empty() {
            return Vec::new();
        }
        let selected = self.selected(cx);
        let is_card = placed.iter().any(Placed::is_card);
        let cursor = match self.over {
            None => CursorStyle::Arrow,
            over if over != selected => CursorStyle::PointingHand,
            _ if is_card => CursorStyle::Arrow,
            _ => Grip::INSIDE.cursor(false),
        };
        let picture = div()
            .id("placed")
            .absolute()
            .inset_0()
            .cursor(cursor)
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                this.hover_picture(e.position, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e, window, cx| this.press_picture(e, window, cx)),
            );
        let mut parts = vec![picture.into_any_element()];
        let others = placed.into_iter().filter(|p| Some(p.item) != selected);
        for (i, other) in others.enumerate() {
            if let Some((_, seen)) = self.seen(&other, cx) {
                let part = at(self.in_view(seen, cx))
                    .id(("placed", i))
                    .accessible(Role::Button, other.name);
                parts.push(part.into_any_element());
            }
        }
        parts.extend(self.typed_now(cx));
        if let Some((placed, shot)) = self.framed(cx)
            && self.typing.is_none()
        {
            let t = tokens(cx).clone();
            let picture = self.in_view(shot.picture, cx);
            parts.extend(snap_lines(picture, shot.frame, self.snapped_to(), &t));
            parts.push(self.frame(&placed, &shot, window, cx));
            let ends = placed.ends(&shot).into_iter();
            parts.extend(ends.map(|(end, at)| self.end(end, at, &t, cx)));
        }
        if let Some(Held {
            what: Holding::Placed { hold, .. },
            ..
        }) = &self.held
        {
            // Over all of it, so that the pointer looks the same for as long as it holds on.
            let all = div().absolute().inset_0().cursor(hold.cursor(true));
            parts.push(all.into_any_element());
        }
        parts
    }

    pub(super) fn typed_now(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.typing.as_ref()?;
        let (placed, shot) = self.framed(cx)?;
        Some(self.typed(&placed, &shot, cx))
    }

    fn frame(
        &self,
        placed: &Placed,
        shot: &Shot,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = tokens(cx).clone();
        // A corner outside the pane has its handle at the edge, where it can be reached.
        let pane = self.canvas.read(cx).pane().dilate(-FROM_THE_PANE);
        let bounds = shot.bounds(shot.in_frame(placed.rect)).intersect(&pane);
        let bounds = self.in_view(bounds, cx);
        let ring = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let percent = |v: f64| (v * 100.).round();
        let rect = placed.rect;
        let value = fl!(
            "studio-placed-value",
            across = percent(rect.x + rect.w / 2.),
            down = percent(rect.y + rect.h / 2.),
            wide = percent(rect.w),
            high = percent(rect.h)
        );
        let is_text = placed.words().is_some();
        let grips = placed.grips().into_iter().filter(|grip| match grip {
            // The only way to make a text wider, and one line of it is often low.
            Grip(_, 0) if is_text => true,
            Grip(0, _) => bounds.size.width >= ROOM_FOR_SIDES,
            Grip(_, 0) => bounds.size.height >= ROOM_FOR_SIDES,
            _ => true,
        });
        let handles: Vec<AnyElement> = grips.map(|grip| self.grip(grip, bounds, &t, cx)).collect();
        let frame = at(bounds)
            .id("placed-frame")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e, _, cx| this.on_key(e, cx)))
            .when(ring, |d| d.child(outline(-LINE * 4., LINE, &t)));
        if placed.is_card() {
            let words = placed.words().and_then(|d| d.text()).unwrap_or_default();
            return frame
                .accessible(Role::Button, placed.name.clone())
                .aria_value(words.to_owned())
                .aria_description(fl!("studio-words-keys"))
                .into_any_element();
        }
        let keys = match placed.words() {
            Some(_) => fl!("studio-placed-text-keys"),
            None => fl!("studio-placed-keys"),
        };
        frame
            .accessible(Role::Slider, placed.name.clone())
            .aria_value(value)
            .aria_description(keys)
            .key_context(PLACED)
            .when(placed.has_frame(), |d| {
                d.cursor(Grip::INSIDE.cursor(false))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e, window, cx| {
                            this.press_placed(e, Hold::By(Grip::INSIDE), window, cx);
                        }),
                    )
                    .child(outline(px(0.), OUTLINE, &t))
            })
            .children(handles)
            .into_any_element()
    }

    fn end(
        &self,
        end: Handle,
        on_screen: Point<Pixels>,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hold = Hold::End(end);
        let around = |side: Pixels| point(side / 2., side / 2.);
        let area = Bounds::new(on_screen - around(REACH * 2.), size(REACH * 2., REACH * 2.));
        let dot = Bounds::new(point(REACH, REACH) - around(CORNER), size(CORNER, CORNER));
        at(self.in_view(area, cx))
            .id(("placed-end", end_index(end)))
            .cursor(hold.cursor(false))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e, window, cx| this.press_placed(e, hold, window, cx)),
            )
            .child(knob(dot, t).rounded_full())
            .into_any_element()
    }

    fn grip(
        &self,
        grip: Grip,
        frame: Bounds<Pixels>,
        t: &Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Grip(across, down) = grip;
        let whole = frame.size;
        // A small frame keeps room inside to be moved by.
        let span = |side: i8, length: Pixels| {
            let inside = (length / 4.).min(REACH);
            match side {
                0 => (length / 2. - REACH, length / 2. + REACH),
                1.. => (length - inside, length + REACH),
                _ => (-REACH, inside),
            }
        };
        let middle = |side: i8, length: Pixels| length * (f32::from(side) + 1.) / 2.;
        let (x, y) = (span(across, whole.width), span(down, whole.height));
        let (w, h) = match grip {
            Grip(0, _) => SIDE,
            Grip(_, 0) => (SIDE.1, SIDE.0),
            _ => (CORNER, CORNER),
        };
        let left = middle(across, whole.width) - w / 2. - x.0;
        let top = middle(down, whole.height) - h / 2. - y.0;
        let is_seen = down != 0 || whole.height >= ROOM_FOR_ONE_SIDE;
        let id = (4 + across + 3 * down) as usize;
        at(Bounds::from_corners(point(x.0, y.0), point(x.1, y.1)))
            .id(("placed-grip", id))
            .cursor(grip.cursor(false))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e, window, cx| {
                    this.press_placed(e, Hold::By(grip), window, cx)
                }),
            )
            .when(is_seen, |d| {
                d.child(knob(Bounds::new(point(left, top), size(w, h)), t).rounded(px(3.)))
            })
            .into_any_element()
    }
}

pub(super) fn snap_lines(
    picture: Bounds<Pixels>,
    frame: Size,
    [x, y]: Lines,
    t: &Tokens,
) -> impl Iterator<Item = AnyElement> + use<> {
    let accent = t.accent;
    let line = |across: bool, along: f64| {
        let thin = |whole: Pixels, part: f64| (whole - SNAPPED) * part as f32;
        let (offset, size) = if across {
            let x = thin(picture.size.width, along / frame.width);
            (point(x, px(0.)), size(SNAPPED, picture.size.height))
        } else {
            let y = thin(picture.size.height, along / frame.height);
            (point(px(0.), y), size(picture.size.width, SNAPPED))
        };
        let origin = picture.origin + offset;
        at(Bounds { origin, size }).bg(accent).into_any_element()
    };
    let lines = [x.map(|x| line(true, x)), y.map(|y| line(false, y))];
    lines.into_iter().flatten()
}

pub(super) fn outline(inset: Pixels, width: Pixels, t: &Tokens) -> Div {
    div()
        .absolute()
        .inset(inset)
        .border(width)
        .border_color(t.accent)
}

fn knob(bounds: Bounds<Pixels>, t: &Tokens) -> Div {
    at(bounds)
        .bg(t.on_accent)
        .border(OUTLINE)
        .border_color(t.accent)
        .shadow_sm()
}

fn end_index(end: Handle) -> usize {
    match end {
        Handle::ArrowStart => 0,
        Handle::ArrowMiddle => 1,
        _ => 2,
    }
}
