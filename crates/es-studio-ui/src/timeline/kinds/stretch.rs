use crate::timeline::piece::bar::{Edge, Grip};
use crate::timeline::points::{Rounded, moment};
use es_model::studio::{SourceSpan, SourceTime, Ticks};
use es_studio::{MappedClip, TimeMap};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    pub frames: Range<i64>,
    pub span: SourceSpan,
}

pub fn stretches(map: &TimeMap, span: SourceSpan) -> Vec<Stretch> {
    let mut all: Vec<Stretch> = Vec::new();
    for frames in map.spans_of(span) {
        let Some((_, clip)) = map.clip_at(frames.start) else {
            continue;
        };
        let part = SourceSpan {
            start: span.start.max(clip.span.start),
            end: span.end.min(clip.span.end),
            ..span
        };
        match all.last_mut() {
            Some(last) if last.frames.end == frames.start && last.span.end <= part.start => {
                last.frames.end = frames.end;
                last.span.end = part.end;
            }
            _ => all.push(Stretch { frames, span: part }),
        }
    }
    all
}

pub fn run(map: &TimeMap, frame: i64) -> Range<i64> {
    let Some((at, _)) = map.clip_at(frame) else {
        return frame..frame;
    };
    let clips = map.clips();
    let goes_on = |a: &MappedClip, b: &MappedClip| {
        a.span.source == b.span.source && a.span.end <= b.span.start
    };
    let before = clips[..=at].windows(2).rev();
    let first = at - before.take_while(|p| goes_on(&p[0], &p[1])).count();
    let after = clips[at..].windows(2);
    let last = at + after.take_while(|p| goes_on(&p[0], &p[1])).count();
    clips[first].first_frame..clips[last].output().end
}

pub fn room(map: &TimeMap, frame: i64, start: Ticks, others: &[SourceSpan]) -> Range<i64> {
    let run = run(map, frame);
    let Some((_, clip)) = map.clip_at(frame) else {
        return run;
    };
    let mut room = run.clone();
    for other in others.iter().filter(|o| o.source == clip.span.source) {
        let is_before = other.start < start;
        let reach = if is_before {
            SourceSpan {
                start: Ticks::ZERO,
                ..*other
            }
        } else {
            SourceSpan {
                end: Ticks::MAX,
                ..*other
            }
        };
        let parts = map.spans_of(reach);
        let parts = parts.filter(|p| run.start <= p.start && p.end <= run.end);
        if is_before {
            room.start = parts.fold(room.start, |start, part| start.max(part.end));
        } else {
            room.end = parts.fold(room.end, |end, part| end.min(part.start));
        }
    }
    room
}

/// A frame of a fast clip has several moments; this is the one it shows, where edits can keep it.
fn nearest(map: &TimeMap, clip: &MappedClip, frame: i64, rounded: Rounded) -> Ticks {
    let shown = map.source_at(frame).filter(|(id, _)| *id == clip.id);
    let shown = shown.filter(|_| frame > clip.first_frame).map(|(_, t)| {
        let fps = map.fps();
        SourceTime {
            at: fps.frame_start(fps.nearest_frame(t.at)),
            ..t
        }
    });
    let kept = shown.filter(|t| {
        let mut frames = map.frames_of(*t);
        frames.any(|f| f == frame)
    });
    kept.unwrap_or_else(|| moment(map, clip, frame, rounded)).at
}

pub fn span_of(map: &TimeMap, frames: &Range<i64>) -> Option<SourceSpan> {
    let (_, first) = map.clip_at(frames.start)?;
    let (_, last) = map.clip_at(frames.end - 1)?;
    Some(SourceSpan {
        source: first.span.source,
        start: nearest(map, first, frames.start, Rounded::Earlier),
        end: nearest(map, last, frames.end, Rounded::Later),
    })
}

/// What was cut away stays only at an end that was not touched, or it would come into view.
pub fn carried(
    map: &TimeMap,
    (span, all): (SourceSpan, &[Stretch]),
    (stretch, grip): (&Stretch, Grip),
    to: &Range<i64>,
) -> Option<SourceSpan> {
    let now = span_of(map, to)?;
    let first = all.iter().map(|s| s.span.start).min()?;
    let last = all.iter().map(|s| s.span.end).max()?;
    let (start, end) = (
        first + (now.start - stretch.span.start),
        last + (now.end - stretch.span.end),
    );
    // Both ends are rounded to the grid of frames, which must not change the length.
    let rounding = map.fps().frame_start(2);
    let is_as_long = ((end - start) - (last - first)).0.abs() <= rounding.0;
    Some(match grip {
        Grip::Edge(Edge::Start) => SourceSpan {
            start: now.start,
            ..span
        },
        Grip::Edge(Edge::End) => SourceSpan {
            end: now.end,
            ..span
        },
        Grip::Body => SourceSpan {
            start,
            end: if is_as_long {
                start + (last - first)
            } else {
                end
            },
            ..span
        },
    })
}

/// In a fast clip a frame shows several moments, so the nearest one can lie in a neighbour.
pub fn apart(
    mut span: SourceSpan,
    was: Ticks,
    others: &[SourceSpan],
    duration: Ticks,
) -> Option<SourceSpan> {
    let (mut first, mut last) = (Ticks::ZERO, duration);
    for other in others.iter().filter(|o| o.source == span.source) {
        if other.start < was {
            first = first.max(other.end);
        } else {
            last = last.min(other.start);
        }
    }
    span.start = span.start.max(first);
    span.end = span.end.min(last);
    (span.start < span.end).then_some(span)
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;
    use crate::timeline::layout::tests::document;
    use es_model::studio::EditDocument;

    const SECOND: i64 = Ticks::PER_SECOND;

    fn part(doc: &EditDocument, start: i64, end: i64) -> SourceSpan {
        SourceSpan {
            source: doc.sources[0].id,
            start: Ticks(start * SECOND),
            end: Ticks(end * SECOND),
        }
    }

    fn frames(map: &TimeMap, span: SourceSpan) -> Vec<Range<i64>> {
        let all = stretches(map, span);
        all.into_iter().map(|s| s.frames).collect()
    }

    #[test]
    fn a_cut_or_a_split_does_not_break_a_stretch_and_another_order_does() {
        let doc = document(&[(0, 10, 100), (10, 20, 100), (25, 40, 100)]);
        let map = TimeMap::new(&doc);
        assert_eq!(frames(&map, part(&doc, 8, 27)), [240..660]);
        assert_eq!(frames(&map, part(&doc, 21, 24)), []);
        let doc = document(&[(10, 20, 100), (0, 10, 100)]);
        let map = TimeMap::new(&doc);
        assert_eq!(frames(&map, part(&doc, 0, 20)), [0..300, 300..600]);
    }

    #[test]
    fn there_is_room_up_to_the_neighbours_also_when_they_lie_in_a_cut() {
        let doc = document(&[(0, 10, 100), (20, 30, 100), (5, 8, 100)]);
        let map = TimeMap::new(&doc);
        assert_eq!(run(&map, 100), 0..600, "over the cut, not over the third");
        let start = Ticks(9 * SECOND);
        let room = |others: &[SourceSpan]| room(&map, 270, start, others);
        assert_eq!(room(&[]), 0..600);
        let around = [part(&doc, 1, 2), part(&doc, 25, 26)];
        assert_eq!(room(&around), 60..450);
        let in_the_cut = [part(&doc, 12, 14)];
        assert_eq!(room(&in_the_cut), 0..300);
    }

    #[test]
    fn a_bar_keeps_its_look_when_it_leaves_a_cut_or_reaches_a_faster_clip() {
        let doc = document(&[(0, 10, 100), (20, 30, 100), (30, 50, 200)]);
        let map = TimeMap::new(&doc);
        let go = |span: SourceSpan, to: Range<i64>| {
            let all = stretches(&map, span);
            carried(&map, (span, &all), (&all[0], Grip::Body), &to)
        };
        let over_the_cut = part(&doc, 9, 21);
        assert_eq!(go(over_the_cut, 30..90), Some(part(&doc, 1, 3)));
        assert_eq!(go(part(&doc, 1, 3), 270..330), Some(over_the_cut));
        assert_eq!(go(part(&doc, 1, 3), 660..720), Some(part(&doc, 34, 38)));
        let half_hidden = part(&doc, 8, 15);
        assert_eq!(go(half_hidden, 0..60), Some(part(&doc, 0, 2)));
    }

    #[test]
    fn a_part_in_two_clips_apart_goes_along_as_one() {
        let doc = document(&[(10, 20, 100), (0, 10, 100)]);
        let map = TimeMap::new(&doc);
        let span = part(&doc, 8, 12);
        let all = stretches(&map, span);
        assert_eq!(all[1].frames, 540..600);
        let to = 480..540;
        let moved = carried(&map, (span, &all), (&all[1], Grip::Body), &to);
        assert_eq!(moved, Some(part(&doc, 6, 10)));
        let kept = apart(
            part(&doc, 6, 10),
            span.start,
            &[part(&doc, 5, 7)],
            Ticks::MAX,
        );
        assert_eq!(kept, Some(part(&doc, 7, 10)));
    }
}
