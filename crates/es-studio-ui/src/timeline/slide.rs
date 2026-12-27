use super::Timeline;
use super::gesture::Gesture;
use super::marks::range_op;
use super::points;
use crate::strings::fl;
use crate::window::clock;
use es_engine::player::Seek;
use es_model::studio::{ClipId, EditRange, MarkerId};
use es_studio::ops::{Batch, MarkerSet, Op};
use gpui::{Context, Modifiers, Pixels, Window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Start,
    End,
    Marker(MarkerId, ClipId),
}

/// The clips stay as they are, so places on the timeline mean the same all through the drag.
pub struct Sliding {
    pub mark: Mark,
    from: i64,
    pub frame: i64,
    grab: f64,
    range: Option<EditRange>,
    least: i64,
    most: i64,
    targets: Vec<i64>,
    pub playhead: i64,
}

impl Timeline {
    fn place_of(&self, mark: Mark) -> Option<i64> {
        match mark {
            Mark::Start => self.points.range.as_ref().map(|r| r.start),
            Mark::End => self.points.range.as_ref().map(|r| r.end),
            Mark::Marker(id, clip) => {
                let mut flags = self.points.flags.iter();
                flags
                    .find(|f| (f.id, f.clip) == (id, clip))
                    .map(|f| f.frame)
            }
        }
    }

    pub(super) fn press_mark(
        &mut self,
        mark: Mark,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Mark::Marker(id, clip) = mark {
            self.focus_flag(id, clip, window, cx);
        }
        if self.can_edit(cx) {
            self.gesture = Some(Gesture::MarkPressed { mark, x });
        }
    }

    pub(super) fn start_slide(
        &self,
        mark: Mark,
        pressed: Pixels,
        cx: &Context<Self>,
    ) -> Option<Sliding> {
        let from = self.place_of(mark)?;
        let frames = self.map.frames();
        let range = self.points.range.clone().unwrap_or(0..frames);
        let (least, most) = match mark {
            Mark::Start => (0, range.end - 1),
            Mark::End => (range.start + 1, frames),
            Mark::Marker(..) => (0, frames - 1),
        };
        let playhead = self.playback.read(cx).frame();
        let is_range = !matches!(mark, Mark::Marker(..));
        let ends = self.points.range.iter().flat_map(|r| [r.start, r.end]);
        let others = self.points.flags.iter().filter(|f| match mark {
            Mark::Marker(id, _) => f.id != id,
            _ => true,
        });
        let clips = self.map.clips().iter().map(|c| c.first_frame);
        let targets = clips
            .chain([frames, playhead, from])
            .chain(ends.filter(|_| !is_range))
            .chain(others.map(|f| f.frame))
            .filter(|frame| (least..=most).contains(frame));
        Some(Sliding {
            mark,
            from,
            frame: from,
            grab: self.across(pressed) - self.scale.x(from as f64),
            range: self.range_now(cx),
            least,
            most,
            targets: targets.collect(),
            playhead,
        })
    }

    fn slide_op(&self, sliding: &Sliding, frame: i64) -> Option<(String, Op)> {
        Some(match sliding.mark {
            Mark::Start => {
                let range = points::with_start(&self.map, sliding.range, frame)?;
                (fl!("studio-step-range-start"), range_op(Some(range)))
            }
            Mark::End => {
                let range = points::with_end(&self.map, sliding.range, frame)?;
                (fl!("studio-step-range-end"), range_op(Some(range)))
            }
            Mark::Marker(id, _) => {
                let time = points::marker_time(&self.map, frame)?;
                let set = MarkerSet {
                    time: Some(time.into()),
                    ..MarkerSet::new(id)
                };
                (fl!("studio-step-marker-move"), set.into())
            }
        })
    }

    pub(super) fn slide_to(
        &mut self,
        sliding: &mut Sliding,
        x: Pixels,
        keys: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let x = self.across(x) - sliding.grab;
        let is_snapping = self.is_snapping(keys);
        let targets = sliding.targets.iter().copied().filter(|_| is_snapping);
        let frame = self.scale.snapped(x, targets);
        let frame = frame.clamp(sliding.least, sliding.most);
        let done = if frame == sliding.from {
            self.session.update(cx, |s, cx| s.cancel_drag(cx));
            Ok(())
        } else {
            let Some((label, op)) = self.slide_op(sliding, frame) else {
                return;
            };
            let batch = Batch {
                label: Some(label),
                ..Batch::new([op])
            };
            self.session
                .update(cx, |s, cx| s.drag(&batch, cx))
                .map(drop)
        };
        if let Err(error) = done {
            self.refuse(error.to_string().into(), cx);
            return;
        }
        sliding.frame = frame;
        if let Mark::Marker(id, _) = sliding.mark
            && let Some((_, clip)) = self.map.clip_at(frame)
        {
            self.current_flag = Some((id, clip.id));
        }
        let shown = frame - i64::from(sliding.mark == Mark::End);
        self.playback.update(cx, |p, cx| p.drag_to(shown, cx));
        self.redraw(cx);
    }

    pub(super) fn end_slide(&mut self, sliding: &Sliding, keep: bool, cx: &mut Context<Self>) {
        if keep {
            self.session.update(cx, |s, _| s.end_drag());
        } else {
            self.session.update(cx, |s, cx| s.cancel_drag(cx));
            if let Mark::Marker(id, clip) = sliding.mark {
                self.current_flag = Some((id, clip));
            }
        }
        let to = sliding.playhead;
        self.playback.update(cx, |p, cx| {
            p.end_drag(cx);
            p.seek(to, Seek::Exact, cx);
        });
        self.redraw(cx);
    }

    pub(super) fn sliding(&self) -> Option<&Sliding> {
        match &self.gesture {
            Some(Gesture::Sliding(sliding)) => Some(sliding),
            _ => None,
        }
    }

    pub fn slide_label(&self) -> Option<(String, Option<String>)> {
        let sliding = self.sliding()?;
        let time = |frame| clock(self.map.fps().frame_start(frame));
        let range = self.points.range.as_ref();
        let length = range.filter(|_| !matches!(sliding.mark, Mark::Marker(..)));
        Some((
            time(sliding.frame),
            length.map(|range| time(range.end - range.start)),
        ))
    }
}
