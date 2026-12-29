use super::pin::{Held, Holding, How, LINE, Pin};
use super::placed::{Grip, Placed};
use super::shot::Shot;
use crate::keys::PLACED;
use crate::strings::fl;
use es_ui::a11y::{Accessible, Role};
use es_ui::theme::tokens;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, Div, InteractiveElement, IntoElement, Modifiers,
    MouseButton, MouseDownEvent, ParentElement, Pixels, Point, StatefulInteractiveElement, Styled,
    Window, div, point, prelude::FluentBuilder, px, size,
};

const OUTLINE: Pixels = px(1.5);
const CORNER: Pixels = px(10.);
const SIDE: (Pixels, Pixels) = (px(16.), px(6.));
const REACH: Pixels = px(11.);
const ROOM_FOR_SIDES: Pixels = px(48.);
const SNAPPED: Pixels = px(1.);
const FROM_THE_PANE: Pixels = px(6.);
const KEY_STEP: f64 = 2. / 1080.;
const LONG_KEY_STEP: f64 = 10. * KEY_STEP;

fn at(bounds: Bounds<Pixels>) -> Div {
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

    fn top_at(&self, at: Point<Pixels>, cx: &App) -> Option<Placed> {
        let is_there = |p: &Placed| self.seen(p, cx).is_some_and(|(_, b)| b.contains(&at));
        self.placed(cx).into_iter().rev().find(is_there)
    }

    pub(super) fn select_at(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(top) = self.top_at(at, cx) {
            self.session.update(cx, |s, cx| s.select([top.item], cx));
        }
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
        let (placed, shot) = self.framed(cx)?;
        Some(shot.bounds(shot.in_frame(placed.rect)))
    }

    pub fn snapped_to(&self) -> [Option<f64>; 2] {
        self.held.as_ref().map(|h| h.lines).unwrap_or_default()
    }

    fn press_placed(
        &mut self,
        event: &MouseDownEvent,
        grip: Grip,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.focus(&self.focus, cx);
        if let Some(start) = self.selected_placed(cx).map(|p| p.rect) {
            self.hold(Holding::Placed { grip, start }, event.position, cx);
        }
    }

    pub(super) fn drag_placed(&mut self, keys: Modifiers, cx: &mut Context<Self>) {
        let Some(Held {
            from,
            to,
            what: Holding::Placed { grip, start },
            is_moved: true,
            ..
        }) = self.held
        else {
            return;
        };
        let Some(placed) = self.selected_placed(cx) else {
            return;
        };
        let Some(shot) = self.shot(placed.on, cx) else {
            return;
        };
        let (rect, lines) = placed.dragged(&shot, (start, grip), to - from, !keys.alt);
        if let Some(held) = &mut self.held {
            held.lines = lines;
        }
        if rect != placed.rect {
            let name = placed.name.clone();
            let label = match grip {
                Grip::INSIDE => fl!("studio-step-placed-move", name = name),
                _ => fl!("studio-step-placed-size", name = name),
            };
            let op = (placed.set)(rect);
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
        let rect = placed.moved_by(&shot, by.map(|by| by * step));
        if rect != placed.rect {
            let label = fl!("studio-step-placed-move", name = placed.name.clone());
            let op = (placed.set)(rect);
            self.put((placed.item, op), label, How::ByAKey, cx);
        }
    }

    pub(super) fn placed_parts(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.can_edit(cx) {
            return Vec::new();
        }
        let selected = self.selected(cx);
        let others = self.placed(cx);
        let others = others.into_iter().filter(|p| Some(p.item) != selected);
        let mut parts: Vec<AnyElement> = Vec::new();
        for (i, other) in others.enumerate() {
            let Some((_, seen)) = self.seen(&other, cx) else {
                continue;
            };
            let part = at(self.in_view(seen, cx))
                .id(("placed", i))
                .accessible(Role::Button, other.name)
                .cursor(CursorStyle::PointingHand)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, window, cx| {
                        this.select_at(e.position, cx);
                        this.press_placed(e, Grip::INSIDE, window, cx);
                    }),
                );
            parts.push(part.into_any_element());
        }
        if let Some((placed, shot)) = self.framed(cx) {
            parts.extend(self.snap_lines(&shot, cx));
            parts.push(self.frame(&placed, &shot, window, cx));
        }
        if let Some(Held {
            what: Holding::Placed { grip, .. },
            ..
        }) = self.held
        {
            // Over all of it, so that the pointer looks the same for as long as it holds on.
            let all = div().absolute().inset_0().cursor(grip.cursor(true));
            parts.push(all.into_any_element());
        }
        parts
    }

    fn snap_lines(&self, shot: &Shot, cx: &App) -> Vec<AnyElement> {
        let picture = self.in_view(shot.picture, cx);
        let accent = tokens(cx).accent;
        let line = |across: bool, along: f64| {
            let thin = |whole: Pixels, part: f64| (whole - SNAPPED) * part as f32;
            let (offset, size) = if across {
                let x = thin(picture.size.width, along / shot.frame.width);
                (point(x, px(0.)), size(SNAPPED, picture.size.height))
            } else {
                let y = thin(picture.size.height, along / shot.frame.height);
                (point(px(0.), y), size(picture.size.width, SNAPPED))
            };
            let origin = picture.origin + offset;
            at(Bounds { origin, size }).bg(accent).into_any_element()
        };
        let [x, y] = self.snapped_to();
        let lines = [x.map(|x| line(true, x)), y.map(|y| line(false, y))];
        lines.into_iter().flatten().collect()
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
        let sides = Grip::SIDES.into_iter().filter(|grip| {
            let along = match grip {
                Grip(0, _) => bounds.size.width,
                _ => bounds.size.height,
            };
            !placed.keeps_shape && along >= ROOM_FOR_SIDES
        });
        let grips = sides.chain(Grip::CORNERS);
        let handles: Vec<AnyElement> = grips.map(|grip| self.grip(grip, bounds, &t, cx)).collect();
        at(bounds)
            .id("placed-frame")
            .accessible(Role::Slider, placed.name.clone())
            .aria_value(value)
            .aria_description(fl!("studio-placed-keys"))
            .key_context(PLACED)
            .track_focus(&self.focus)
            .cursor(Grip::INSIDE.cursor(false))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e, window, cx| {
                    this.press_placed(e, Grip::INSIDE, window, cx);
                }),
            )
            .on_key_down(cx.listener(|this, e, _, cx| this.on_key(e, cx)))
            .child(outline(px(0.), OUTLINE, &t))
            .when(ring, |d| d.child(outline(-LINE * 4., LINE, &t)))
            .children(handles)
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
        let id = (4 + across + 3 * down) as usize;
        at(Bounds::from_corners(point(x.0, y.0), point(x.1, y.1)))
            .id(("placed-grip", id))
            .cursor(grip.cursor(false))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e, window, cx| this.press_placed(e, grip, window, cx)),
            )
            .child(
                at(Bounds::new(point(left, top), size(w, h)))
                    .rounded(px(3.))
                    .bg(t.on_accent)
                    .border(OUTLINE)
                    .border_color(t.accent)
                    .shadow_sm(),
            )
            .into_any_element()
    }
}

fn outline(inset: Pixels, width: Pixels, t: &Tokens) -> Div {
    div()
        .absolute()
        .inset(inset)
        .border(width)
        .border_color(t.accent)
}
