use super::Timeline;
use super::layout::{a_frame, same_picture};
use super::scale::Scale;
use crate::strings::fl;
use crate::window::clock;
use es_engine::player::Seek;
use es_model::studio::{ClipId, EditDocument, FrameRate, MIN_CLIP, Ticks};
use es_studio::ops::{Batch, Trim};
use es_studio::{MappedClip, TimeMap};
use gpui::{Context, Modifiers, Pixels};
use std::ops::RangeInclusive;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trimmed {
    pub at: Ticks,
    pub is_stopped: bool,
}

fn allowed(doc: &EditDocument, clip: &MappedClip, edge: Edge) -> RangeInclusive<Ticks> {
    let percent = i64::from(clip.speed.percent()).max(100);
    let least = Ticks(-(-MIN_CLIP.0 * percent).div_euclid(100));
    let source = doc.source(clip.span.source);
    match edge {
        Edge::Start => Ticks::ZERO..=clip.span.end - least,
        Edge::End => clip.span.start + least..=source.map_or(clip.span.end, |s| s.duration),
    }
}

fn end_with(doc: &EditDocument, clip: &MappedClip, end: Ticks) -> Option<i64> {
    let mut clips = doc.clips.clone();
    clips.iter_mut().find(|c| c.id == clip.id)?.span.end = end;
    let map = TimeMap::new(&EditDocument {
        fps: doc.fps,
        clips,
        ..EditDocument::default()
    });
    let clip = map.clips().iter().find(|c| c.id == clip.id)?;
    Some(clip.output().end)
}

fn first_from(fps: FrameRate, at: Ticks) -> i64 {
    let near = fps.nearest_frame(at);
    near + i64::from(fps.frame_start(near) < at)
}

fn last_until(fps: FrameRate, at: Ticks) -> i64 {
    let near = fps.nearest_frame(at);
    near - i64::from(fps.frame_start(near) > at)
}

pub fn trimmed(doc: &EditDocument, clip: &MappedClip, edge: Edge, frame: i64) -> Trimmed {
    let (from, was) = match edge {
        Edge::Start => (clip.first_frame, clip.span.start),
        Edge::End => (clip.output().end, clip.span.end),
    };
    let kept = Trimmed {
        at: was,
        is_stopped: false,
    };
    if frame == from {
        return kept;
    }
    let fps = doc.fps;
    let wanted = was + Ticks(((frame - from) as f64 * a_frame(fps, clip.speed)).round() as i64);
    let allowed = allowed(doc, clip, edge);
    let (least, most) = (*allowed.start(), *allowed.end());
    let is_stopped = !allowed.contains(&wanted);
    let (first, last) = (first_from(fps, least), last_until(fps, most));
    if edge == Edge::End && wanted >= most {
        return Trimmed {
            at: most,
            is_stopped,
        };
    }
    if first > last {
        return kept;
    }
    let near = fps.nearest_frame(wanted).clamp(first, last);
    // The start of a clip can be between two frames, and then the nearest one can miss by one.
    let exact = [near, near - 1, near + 1].into_iter().find(|n| {
        (first..=last).contains(n) && end_with(doc, clip, fps.frame_start(*n)) == Some(frame)
    });
    let near = match edge {
        Edge::Start => near,
        Edge::End => exact.unwrap_or(near),
    };
    Trimmed {
        at: fps.frame_start(near),
        is_stopped,
    }
}

pub fn change(frames: i64, time: impl Fn(i64) -> String) -> String {
    let sign = match frames {
        0 => "",
        1.. => "+",
        _ => "\u{2212}",
    };
    format!("{sign}{}", time(frames.abs()))
}

pub struct Trimming {
    pub clip: MappedClip,
    pub edge: Edge,
    grab: f64,
    document: Arc<EditDocument>,
    before: TimeMap,
    targets: Vec<i64>,
    pub scale: Scale,
    pub playhead: i64,
    pub is_stopped: bool,
    pub label: Option<(String, String)>,
}

impl Trimming {
    fn edge_x(&self) -> f64 {
        self.scale.x(match self.edge {
            Edge::Start => self.clip.first_frame,
            Edge::End => self.clip.output().end,
        } as f64)
    }
}

impl Timeline {
    pub(super) fn start_trim(
        &self,
        clip: ClipId,
        edge: Edge,
        pressed: Pixels,
        cx: &Context<Self>,
    ) -> Option<Trimming> {
        let mapped = self.map.clips().iter().find(|c| c.id == clip)?;
        let playhead = self.playback.read(cx).frame();
        let edges = self.map.clips().iter().map(|c| c.first_frame);
        let edges = edges.chain([self.map.frames(), playhead]);
        let mut trimming = Trimming {
            clip: mapped.clone(),
            edge,
            grab: 0.,
            document: self.session.read(cx).document()?.clone(),
            before: self.map.clone(),
            targets: edges.chain(self.points.frames()).collect(),
            scale: self.scale.shifted(0.),
            playhead,
            is_stopped: false,
            label: None,
        };
        trimming.grab = self.across(pressed) - trimming.edge_x();
        Some(trimming)
    }

    pub(super) fn trim_to(
        &mut self,
        trimming: &mut Trimming,
        x: Pixels,
        keys: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let x = self.across(x) - trimming.grab;
        let Trimming {
            clip, edge, scale, ..
        } = &*trimming;
        let is_snapping = self.is_snapping(keys);
        let targets = trimming.targets.iter().copied();
        let caught = scale.caught(x, targets.filter(|_| is_snapping));
        let frame = caught.unwrap_or_else(|| scale.frame(x).round() as i64);
        let Trimmed { at, is_stopped } = trimmed(&trimming.document, clip, *edge, frame);

        let was = match edge {
            Edge::Start => clip.span.start,
            Edge::End => clip.span.end,
        };
        let done = self.session.update(cx, |session, cx| {
            if at == was {
                session.cancel_drag(cx);
                return Ok(());
            }
            let op = Trim {
                id: clip.id.into(),
                start: (*edge == Edge::Start).then_some(at),
                end: (*edge == Edge::End).then_some(at),
            };
            let batch = Batch {
                label: Some(fl!("studio-step-trim")),
                ..Batch::new([op.into()])
            };
            session.drag(&batch, cx).map(drop)
        });
        if let Err(error) = done {
            self.refuse(error.to_string().into(), cx);
            return;
        }
        let after = self.document_map(cx);
        let Some(now) = after.clips().iter().find(|c| c.id == clip.id) else {
            return;
        };
        let (shown, moved) = match edge {
            Edge::Start => {
                let frames = (at - was).0 as f64 / a_frame(after.fps(), clip.speed);
                (now.first_frame, frames * scale.per_frame())
            }
            Edge::End => (now.output().end - 1, 0.),
        };
        self.scale.hold_as(&scale.shifted(moved));
        let time = |frames: i64| clock(after.fps().frame_start(frames));
        trimming.label = Some((change(now.frames - clip.frames, time), time(now.frames)));
        trimming.is_stopped = is_stopped;
        let playback = self.playback.clone();
        // After the player has been told of the new end.
        cx.defer(move |cx| playback.update(cx, |p, cx| p.drag_to(shown, cx)));
        self.redraw(cx);
    }

    pub(super) fn end_trim(&mut self, trimming: &Trimming, keep: bool, cx: &mut Context<Self>) {
        if keep {
            self.session.update(cx, |s, _| s.end_drag());
            self.scale.let_go_here();
        } else {
            self.session.update(cx, |s, cx| s.cancel_drag(cx));
            self.scale.let_go();
        }
        let after = self.document_map(cx);
        let to = same_picture(&trimming.before, &after, trimming.playhead);
        let playback = self.playback.clone();
        cx.defer(move |cx| {
            playback.update(cx, |p, cx| {
                p.end_drag(cx);
                p.seek(to, Seek::Exact, cx);
            });
        });
        self.redraw(cx);
    }

    pub fn trim_label(&self) -> Option<&(String, String)> {
        self.trimming()?.label.as_ref()
    }

    pub(super) fn moving_edge(&self) -> Option<f64> {
        let trimming = self.trimming()?;
        let clip = trimming.clip.id;
        let clip = self.map.clips().iter().find(|c| c.id == clip)?;
        Some(self.scale.x(match trimming.edge {
            Edge::Start => clip.first_frame,
            Edge::End => clip.output().end,
        } as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::document;
    use super::*;

    const SECOND: i64 = Ticks::PER_SECOND;

    fn at(doc: &EditDocument, index: usize, edge: Edge, frame: i64) -> Trimmed {
        let map = TimeMap::new(doc);
        trimmed(doc, &map.clips()[index], edge, frame)
    }

    fn free(at: Ticks) -> Trimmed {
        Trimmed {
            at,
            is_stopped: false,
        }
    }

    #[test]
    fn an_edge_goes_to_the_moment_that_was_at_the_frame() {
        let doc = document(&[(0, 10, 100), (20, 40, 200)]);
        assert_eq!(at(&doc, 0, Edge::End, 240), free(Ticks(8 * SECOND)));
        assert_eq!(at(&doc, 0, Edge::End, 330), free(Ticks(11 * SECOND)));
        assert_eq!(at(&doc, 0, Edge::Start, 60), free(Ticks(2 * SECOND)));
        assert_eq!(at(&doc, 1, Edge::Start, 330), free(Ticks(22 * SECOND)));
        assert_eq!(at(&doc, 1, Edge::Start, 270), free(Ticks(18 * SECOND)));
        assert_eq!(at(&doc, 1, Edge::End, 630), free(Ticks(42 * SECOND)));
    }

    #[test]
    fn an_edge_stops_at_the_ends_of_the_source() {
        let doc = document(&[(5, 995, 100)]);
        let start = at(&doc, 0, Edge::Start, -10_000);
        assert_eq!((start.at, start.is_stopped), (Ticks::ZERO, true));
        let end = at(&doc, 0, Edge::End, 1_000_000);
        assert_eq!((end.at, end.is_stopped), (Ticks(1000 * SECOND), true));
    }

    #[test]
    fn a_clip_is_never_trimmed_to_less_than_the_shortest() {
        for percent in [25, 50, 100, 150, 400, 800] {
            let doc = document(&[(5, 20, 100), (30, 60, percent)]);
            for (edge, frame) in [(Edge::Start, 100_000), (Edge::End, -100_000)] {
                let stopped = at(&doc, 1, edge, frame);
                assert!(stopped.is_stopped);
                let mut doc = doc.clone();
                let id = doc.clips[1].id;
                let tried = match edge {
                    Edge::Start => es_studio::trim_start(&mut doc, id, stopped.at),
                    Edge::End => es_studio::trim_end(&mut doc, id, stopped.at),
                };
                assert_eq!(tried, Ok(()), "{edge:?} at {percent} %");
                let left = doc.clips[1].shorter_length();
                assert!(left < MIN_CLIP + Ticks(SECOND / 25), "{left} left");
            }
        }
    }

    #[test]
    fn an_edge_at_its_own_place_is_left_as_it_is() {
        let mut doc = document(&[(0, 10, 100)]);
        doc.clips[0].span.start = Ticks(SECOND / 7);
        doc.clips[0].span.end = Ticks(9 * SECOND + 1234);
        let clip = TimeMap::new(&doc).clips()[0].clone();
        let end = clip.output().end;
        assert_eq!(at(&doc, 0, Edge::Start, 0), free(clip.span.start));
        assert_eq!(at(&doc, 0, Edge::End, end), free(clip.span.end));
    }

    #[test]
    fn the_end_is_at_the_frame_also_when_the_start_is_between_frames() {
        for third in 0..12 {
            for percent in [100, 150, 200, 400] {
                let mut doc = document(&[(0, 10, 150), (20, 60, percent)]);
                doc.clips[0].span.end = Ticks(10 * SECOND + third * SECOND / 90);
                doc.clips[1].span.start = Ticks(20 * SECOND + third * SECOND / 70);
                for frame in [260, 291, 293] {
                    let end = at(&doc, 1, Edge::End, frame).at;
                    let clip = TimeMap::new(&doc).clips()[1].clone();
                    assert_eq!(end_with(&doc, &clip, end), Some(frame));
                }
            }
        }
    }
}
