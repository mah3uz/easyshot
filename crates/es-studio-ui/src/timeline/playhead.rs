use super::Timeline;
use super::edit::Tool;
use super::rows::RULER;
use es_ui::theme::tokens;
use gpui::{
    Bounds, Context, IntoElement, PathBuilder, Pixels, Point, Render, Styled, WeakEntity, Window,
    canvas, fill, point, px, size,
};

const LINE: Pixels = px(2.);
const KNOB: Pixels = px(11.);
const KNOB_HEIGHT: Pixels = px(13.);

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

impl Render for Playhead {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let timeline = self.timeline.upgrade();
        let places = timeline.map(|timeline| {
            let timeline = timeline.read(cx);
            let x = |frame: i64| px(timeline.scale.x(frame as f64) as f32);
            let frame = timeline.playback.read(cx).frame();
            let head = timeline.has_clips().then(|| x(frame));
            let split = timeline
                .pointer
                .filter(|_| timeline.has_clips() && timeline.tool(cx) == Tool::Split)
                .map(|(at, keys)| x(timeline.split_place(at, keys)));
            (head, split)
        });
        let (head, split) = places.unwrap_or_default();
        canvas(
            |_, _, _| {},
            move |room, (), window, _| {
                let line = |x: Pixels, top: Pixels, width: Pixels| {
                    let corner = room.origin + point(x - width / 2., top);
                    Bounds::new(corner, size(width, room.size.height - top))
                };
                let below = px(RULER as f32);
                if let Some(x) = head.filter(|x| *x > -KNOB && *x < room.size.width + KNOB) {
                    let edge = t.window.opacity(0.55);
                    window.paint_quad(fill(line(x, below, LINE + px(2.)), edge));
                    window.paint_quad(fill(line(x, below - px(4.), LINE), t.accent));
                    if let Some(knob) = knob(room.origin + point(x, below - px(1.))) {
                        window.paint_path(knob, t.accent);
                    }
                }
                if let Some(x) = split {
                    window.paint_quad(fill(line(x, below, px(3.)), t.window.opacity(0.55)));
                    window.paint_quad(fill(line(x, below, px(1.)), t.text));
                }
            },
        )
        .size_full()
    }
}
