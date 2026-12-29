use super::Captioned;
use crate::Item;
use crate::strings::fl;
use crate::timeline::kinds::PieceKind;
use crate::timeline::kinds::bars::{inside, name, room};
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::piece::look::{self, Lane, Look, in_view};
use crate::timeline::rows::Row;
use crate::timeline::scale::Scale;
use crate::window::clock;
use es_model::studio::FrameRate;
use gpui::{App, IntoElement, ParentElement};
use std::ops::Range;

const NARROWEST: f64 = 6.;
const AROUND_THE_WORDS: f64 = 6.;

struct Bar {
    of: Range<usize>,
    edges: (f64, f64),
}

/// Those too close to each other to be told apart share a bar, so that an hour is not a bar a pixel.
fn bars(captions: &[Captioned], scale: &Scale) -> Vec<Bar> {
    let view = scale.visible();
    let first = captions.partition_point(|c| c.frames.end <= view.start);
    let end = captions.partition_point(|c| c.frames.start < view.end);
    let mut bars: Vec<Bar> = Vec::new();
    for (i, caption) in captions.iter().enumerate().take(end).skip(first) {
        let left = scale.x(caption.frames.start as f64);
        let right = |from: f64| scale.x(caption.frames.end as f64).max(from + NARROWEST);
        match bars.last_mut() {
            Some(bar) if left < bar.edges.0 + NARROWEST => {
                bar.of.end = i + 1;
                bar.edges.1 = right(bar.edges.0);
            }
            _ => bars.push(Bar {
                of: i..i + 1,
                edges: (left, right(left)),
            }),
        }
    }
    bars
}

fn words(caption: &Captioned, fps: FrameRate) -> String {
    let time = |frame| clock(fps.frame_start(frame));
    fl!(
        "studio-caption-a11y",
        said = caption.said.to_string(),
        start = time(caption.frames.start),
        end = time(caption.frames.end)
    )
}

pub fn lane(lanes: &mut Lanes, view: &View, row: &Row, cx: &App) -> Lane {
    let (fps, t) = (lanes.map.fps(), &view.t);
    let timeline = view.timeline.read(cx);
    let (captions, typed) = (timeline.captions(), timeline.typed_caption());
    let stop = view.stops[PieceKind::Captions as usize].item;
    let is_selected = |item: Item| view.selection.contains(&item);
    let bars = bars(captions, &view.scale);
    lanes.drawn.captions = bars.len();
    let bars = bars.into_iter().map(|bar| {
        let shared = &captions[bar.of.clone()];
        // The keyboard stays on a piece only while that piece is drawn.
        let at = shared.iter().position(|c| Some(c.item) == stop);
        let at = at.or_else(|| shared.iter().position(|c| is_selected(c.item)));
        let at = at.unwrap_or(0);
        let caption = &shared[at];
        let drawn = in_view((bar.edges.0, bar.edges.1 - 1.), &view.scale);
        let name = name(caption.said.clone(), room(drawn, AROUND_THE_WORDS));
        let look = Look {
            words: Some(words(caption, fps)),
            in_set: Some((bar.of.start + at + 1, captions.len())),
            tip: (typed != Some(caption.item)).then(|| caption.said.to_string()),
            is_with_a_selected: shared.iter().any(|c| is_selected(c.item)),
            handles: Vec::new(),
            above: name.map(|name| {
                let words = inside(drawn, AROUND_THE_WORDS, t).child(name);
                words.into_any_element()
            }),
            ..Look::new((caption.item, 0), bar.edges, drawn, view)
        };
        look.draw(row, view)
    });
    let bars: Vec<_> = bars.collect();
    look::lane(row, "captions", row.name.clone()).children(bars)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inspector::WordRun;
    use es_model::studio::{IdCounter, Ticks};

    fn hour() -> Vec<Captioned> {
        let id = IdCounter::default().mint();
        let captions = (0..1500).map(|i| Captioned {
            item: Item::Caption(id, i as usize),
            frames: i * 72..i * 72 + 66,
            said: "words".into(),
            run: WordRun {
                first: (id, Ticks::ZERO),
                last: (id, Ticks::ZERO),
            },
        });
        captions.collect()
    }

    #[test]
    fn of_an_hour_only_what_is_in_view_has_a_bar_and_none_is_left_out() {
        let captions = hour();
        let mut scale = Scale::default();
        scale.set_width(1000.);
        scale.set_frames(1500 * 72);
        let all = bars(&captions, &scale);
        assert!(all.len() <= 1000 / NARROWEST as usize, "{}", all.len());
        assert_eq!((all[0].of.start, all[all.len() - 1].of.end), (0, 1500));
        let is_next = |two: &[Bar]| {
            two[0].of.end == two[1].of.start && two[0].edges.1 <= two[1].edges.0 + 0.001
        };
        assert!(all.windows(2).all(is_next));

        scale.zoom_to(2., 0.);
        scale.pan(72. * 2. * 700.);
        let near = bars(&captions, &scale);
        assert!((6..=9).contains(&near.len()), "{}", near.len());
        assert!(near.iter().all(|bar| bar.of.len() == 1));
        assert!((695..=700).contains(&near[0].of.start));
    }
}
