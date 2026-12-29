use crate::strings::fl;
use crate::timeline::scale::Scale;
use es_model::studio::{FrameRate, Ticks};
use es_ui::tokens::Tokens;
use gpui::{IntoElement, PathBuilder, Styled, canvas, point, px};
use std::ops::Range;

pub fn words(fade_in: Ticks, fade_out: Ticks) -> [Option<String>; 2] {
    let fade = |time: Ticks| (time > Ticks::ZERO).then(|| format!("{:.1}", time.to_seconds()));
    [
        fade(fade_in).map(|seconds| fl!("studio-fade-in-a11y", seconds = seconds)),
        fade(fade_out).map(|seconds| fl!("studio-fade-out-a11y", seconds = seconds)),
    ]
}

#[derive(Clone, Copy)]
pub struct Fades {
    edges: (f64, f64),
    full: (f64, f64),
}

impl Fades {
    pub fn new(
        frames: &Range<i64>,
        (fade_in, fade_out): (Ticks, Ticks),
        length: Ticks,
        scale: &Scale,
        fps: FrameRate,
    ) -> Fades {
        let edges = (scale.x(frames.start as f64), scale.x(frames.end as f64));
        // While an edge is dragged the piece can be shorter than its fades.
        let fade_in = fade_in.min(length);
        let fade_out = fade_out.min(length - fade_in);
        let wide = |time: Ticks| time.to_seconds() * fps.as_f64() * scale.per_frame();
        Fades {
            edges,
            full: (edges.0 + wide(fade_in), edges.1 - wide(fade_out)),
        }
    }

    pub fn level(&self, x: f64) -> f64 {
        let ((left, right), (from, to)) = (self.edges, self.full);
        let rising = if x < from {
            (x - left) / (from - left)
        } else {
            1.
        };
        let falling = if x > to {
            (right - x) / (right - to)
        } else {
            1.
        };
        rising.min(falling).clamp(0., 1.)
    }

    pub fn draw(self, left: f64, t: &Tokens) -> impl IntoElement + use<> {
        let (shade, line) = (t.window.opacity(0.55), t.text_secondary);
        let ((start, end), (from, to)) = (self.edges, self.full);
        canvas(
            |_, _, _| {},
            move |room, (), window, _| {
                let at = |x: f64, y: f32| room.origin + point(px((x - left) as f32), px(y));
                let foot = f32::from(room.size.height);
                for (edge, full) in [(start, from), (end, to)] {
                    if (full - edge).abs() < 1. {
                        continue;
                    }
                    let mut above = PathBuilder::fill();
                    above.add_polygon(&[at(edge, 0.), at(full, 0.), at(edge, foot)], true);
                    let mut ramp = PathBuilder::stroke(px(1.5));
                    // Not into the corner, which is round.
                    ramp.move_to(at(edge + (full - edge) * 0.1, foot * 0.9));
                    ramp.line_to(at(full, 0.));
                    for (path, colour) in [(above, shade), (ramp, line)] {
                        if let Ok(path) = path.build() {
                            window.paint_path(path, colour);
                        }
                    }
                }
            },
        )
        .absolute()
        .size_full()
    }
}
