use super::Timeline;
use super::edit::Tool;
use super::piece::bar::Grip;
use super::rows::{self, RULER, TICKS};
use super::slide::Mark;
use crate::strings::fl;
use es_ui::a11y::{Accessible, Role};
use es_ui::theme::tokens;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    Bounds, Context, CursorStyle, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent,
    MouseUpEvent, ParentElement, PathBuilder, Pixels, Point, Render, Styled, WeakEntity, Window,
    canvas, div, fill, point, px, size,
};

const LINE: Pixels = px(2.);
const KNOB: Pixels = px(11.);
const KNOB_HEIGHT: Pixels = px(13.);
const LABEL: f64 = 132.;
const SHORT_LABEL: f64 = 76.;
const BESIDE: f64 = 14.;

pub struct Playhead {
    timeline: WeakEntity<Timeline>,
}

impl Playhead {
    pub fn new(timeline: WeakEntity<Timeline>) -> Self {
        Playhead { timeline }
    }
}

fn knob(tip: Point<Pixels>) -> Option<gpui::Path<Pixels>> {
    let half = KNOB / 2.;
    let (top, waist) = (tip.y - KNOB_HEIGHT, tip.y - half);
    let mut path = PathBuilder::fill();
    path.move_to(point(tip.x - half, top));
    path.line_to(point(tip.x + half, top));
    path.line_to(point(tip.x + half, waist));
    path.line_to(tip);
    path.line_to(point(tip.x - half, waist));
    path.close();
    path.build().ok()
}

#[derive(Default)]
struct Shown {
    head: Option<Pixels>,
    split: Option<Pixels>,
    landing: Option<(Pixels, Pixels)>,
    cursor: Option<CursorStyle>,
    label: Option<Label>,
}

struct Label {
    first: String,
    second: Option<String>,
    words: String,
    left: f64,
    width: f64,
}

fn over(x: f64, width: f64, room: f64) -> f64 {
    (x - width / 2.).min(room - width - 4.).max(4.)
}

fn beside(x: f64, width: f64, room: f64) -> f64 {
    if x + BESIDE + width + 4. <= room {
        (x + BESIDE).max(4.)
    } else {
        (x - BESIDE - width).min(room - width - 4.)
    }
}

fn label_of(timeline: &Timeline) -> Option<Label> {
    let room = timeline.scale.width();
    if let Some((change, length)) = timeline.trim_label().cloned() {
        return Some(Label {
            words: fl!(
                "studio-trimmed-a11y",
                change = change.clone(),
                length = length.clone()
            ),
            first: change,
            second: Some(length),
            left: over(timeline.moving_edge()?, LABEL, room),
            width: LABEL,
        });
    }
    if let Some((first, length)) = timeline.bar_label() {
        let x = timeline.scale.x(timeline.dragging()?.edge() as f64);
        return Some(Label {
            words: if timeline.dragging()?.held.grip == Grip::Body {
                fl!(
                    "studio-moved-a11y",
                    at = first.clone(),
                    length = length.clone()
                )
            } else {
                fl!(
                    "studio-trimmed-a11y",
                    change = first.clone(),
                    length = length.clone()
                )
            },
            first,
            second: Some(length),
            left: over(x, LABEL, room),
            width: LABEL,
        });
    }
    let (at, length) = timeline.slide_label()?;
    let x = timeline.scale.x(timeline.sliding()?.frame as f64);
    let width = if length.is_some() { LABEL } else { SHORT_LABEL };
    Some(Label {
        words: match &length {
            Some(length) => fl!(
                "studio-range-a11y",
                at = at.clone(),
                length = length.clone()
            ),
            None => at.clone(),
        },
        first: at,
        second: length,
        left: beside(x, width, room),
        width,
    })
}

fn label(shown: Label, t: &Tokens) -> impl IntoElement + use<> {
    div()
        .id("trim-label")
        .accessible(Role::Status, shown.words)
        .absolute()
        .left(px(shown.left as f32))
        .top(px(2.))
        .w(px(shown.width as f32))
        .h(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .rounded(px(6.))
        .bg(t.dropdown)
        .border(t.metrics.hairline)
        .border_color(t.border)
        .typeset(t.type_scale.value)
        .text_size(px(11.))
        .child(div().text_color(t.text).child(shown.first))
        .children(
            shown
                .second
                .map(|second| div().text_color(t.text_secondary).child(second)),
        )
}

impl Render for Playhead {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let timeline = self.timeline.upgrade();
        let places = timeline.map(|timeline| {
            let timeline = timeline.read(cx);
            let x = |frame: i64| px(timeline.scale.x(frame as f64) as f32);
            let frame = timeline.playback.read(cx).frame();
            let head = match timeline.trimming() {
                Some(trimming) => Some(px(trimming.scale.x(trimming.playhead as f64) as f32)),
                None => {
                    let sliding = timeline.sliding().map(|sliding| sliding.playhead);
                    let kept = sliding.or(timeline.dragging().map(|bar| bar.playhead));
                    timeline.has_clips().then(|| x(kept.unwrap_or(frame)))
                }
            };
            let split = timeline
                .pointer
                .filter(|_| timeline.has_clips() && timeline.tool(cx) == Tool::Split)
                .map(|(at, keys)| x(timeline.split_place(at, keys)));
            let is_held = timeline.moving().is_some()
                || (timeline.sliding()).is_some_and(|s| matches!(s.mark, Mark::Marker(..)))
                || (timeline.dragging()).is_some_and(|bar| bar.held.grip == Grip::Body);
            let cursor = if is_held {
                Some(CursorStyle::ClosedHand)
            } else {
                (timeline.is_dragging()).then_some(CursorStyle::ResizeLeftRight)
            };
            let rows = timeline.rows(cx);
            let bottom = px((rows::bottom(&rows) - timeline.down(&rows)) as f32);
            let landing = timeline.landing().or_else(|| timeline.arriving(cx));
            let landing = landing.map(|frame| (x(frame), bottom));
            Shown {
                head,
                split,
                landing,
                cursor,
                label: label_of(timeline),
            }
        });
        let Shown {
            head,
            split,
            landing,
            cursor,
            label: shown,
        } = places.unwrap_or_default();
        let (moved, released) = (self.timeline.clone(), self.timeline.clone());
        let label = shown.map(|shown| label(shown, &t));
        let lines = canvas(
            |_, _, _| {},
            move |room, (), window, _| {
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase.bubble() {
                        let _ = moved.update(cx, |timeline, cx| timeline.pointer_moved(e, cx));
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if !phase.bubble() || e.button != MouseButton::Left {
                        return;
                    }
                    let was_drag = released.update(cx, |timeline, cx| timeline.release(cx));
                    if was_drag.unwrap_or(false) {
                        cx.stop_propagation();
                    }
                });
                if let Some(cursor) = cursor {
                    window.set_window_cursor_style(cursor);
                }
                let line = |x: Pixels, top: Pixels, width: Pixels| {
                    let corner = room.origin + point(x - width / 2., top);
                    Bounds::new(corner, size(width, room.size.height - top))
                };
                let (ticks, below) = (px(TICKS as f32), px(RULER as f32));
                if let Some(x) = head.filter(|x| *x > -KNOB && *x < room.size.width + KNOB) {
                    let edge = t.window.opacity(0.55);
                    window.paint_quad(fill(line(x, ticks, LINE + px(2.)), edge));
                    window.paint_quad(fill(line(x, ticks - px(4.), LINE), t.accent));
                    if let Some(knob) = knob(room.origin + point(x, ticks - px(1.))) {
                        window.paint_path(knob, t.accent);
                    }
                }
                if let Some((x, bottom)) = landing {
                    let top = below + px(3.);
                    let tall = px(RULER as f32) + bottom + px(5.) - top;
                    let mark = |width: Pixels| {
                        let corner = room.origin + point(x - width / 2., top);
                        Bounds::new(corner, size(width, tall))
                    };
                    window.paint_quad(fill(mark(px(7.)), t.window).corner_radii(px(3.5)));
                    window.paint_quad(fill(mark(px(3.)), t.text).corner_radii(px(1.5)));
                }
                if let Some(x) = split {
                    window.paint_quad(fill(line(x, below, px(3.)), t.window.opacity(0.55)));
                    window.paint_quad(fill(line(x, below, px(1.)), t.text));
                }
            },
        )
        .size_full();
        div().size_full().child(lines).children(label)
    }
}
