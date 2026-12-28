use es_model::studio::{
    Clip, ClipId, EditDocument, EditRange, FrameRate, SourceSpan, SourceTime, Speed, Ticks,
};
use std::collections::HashMap;
use std::ops::Range;

pub const SAMPLE_RATE: u32 = 48_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RangeError {
    #[error("the start of the range is not in any clip")]
    StartCutAway,
    #[error("the end of the range is not in any clip")]
    EndCutAway,
    #[error("the end of the range plays before its start")]
    EndNotAfterStart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipSound {
    pub clip: ClipId,
    pub span: SourceSpan,
    pub speed: Speed,
    pub first_sample: i64,
    pub samples: i64,
}

/// Source ticks per output frame, as a fraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Step {
    num: i128,
    den: i128,
}

impl Step {
    fn new(fps: FrameRate, speed: Speed) -> Step {
        Step {
            num: i128::from(Ticks::PER_SECOND)
                * i128::from(fps.den())
                * i128::from(speed.percent()),
            den: i128::from(fps.num()) * 100,
        }
    }

    fn ticks(self, frames: i64) -> Ticks {
        Ticks((i128::from(frames) * self.num).div_euclid(self.den) as i64)
    }

    fn frames_before(self, length: Ticks) -> i64 {
        -(-i128::from(length.0) * self.den).div_euclid(self.num) as i64
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedClip {
    pub id: ClipId,
    pub span: SourceSpan,
    pub speed: Speed,
    pub first_frame: i64,
    pub frames: i64,
    step: Step,
    exact_start: Fine,
}

impl MappedClip {
    pub fn output(&self) -> Range<i64> {
        self.first_frame..self.first_frame + self.frames
    }

    pub(crate) fn moment(&self, frame: i64) -> Ticks {
        self.span.start + self.step.ticks(frame - self.first_frame)
    }

    pub(crate) fn exact_at(&self, at: Ticks) -> Fine {
        Fine(self.exact_start.0 + Fine::of_source((at - self.span.start).0, self.speed).0)
    }

    pub(crate) fn moment_at(&self, exact: Fine) -> Ticks {
        let output = (exact.0 - self.exact_start.0) * i128::from(self.speed.percent());
        self.span.start + Ticks(output.div_euclid(100 << Fine::BITS) as i64)
    }

    pub(crate) fn first_frame_from(&self, at: Ticks) -> i64 {
        let frames = self.step.frames_before(at - self.span.start);
        self.first_frame + frames.clamp(0, self.frames)
    }

    /// For a moment read from the clips before an edit, whose edges can be off by this rounding.
    pub(crate) fn frame_showing(&self, at: Ticks) -> Option<i64> {
        const ROUNDING: i128 = 3;
        let into = i128::from((at - self.span.start).0);
        let Step { num, den } = self.step;
        let is_shown = into >= -ROUNDING
            && at < self.span.end
            && (into + ROUNDING) * den < i128::from(self.frames) * num;
        let nearest = (2 * into * den + num).div_euclid(2 * num) as i64;
        is_shown.then(|| self.first_frame + nearest.clamp(0, self.frames - 1))
    }
}

/// Output time in 2^-32 ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fine(i128);

impl Fine {
    const BITS: u32 = 32;

    fn of_source(length: i64, speed: Speed) -> Fine {
        Fine(((i128::from(length) * 100) << Self::BITS) / i128::from(speed.percent()))
    }

    fn frame_start(fps: FrameRate, frame: i64) -> Fine {
        let ticks = i128::from(frame) * i128::from(Ticks::PER_SECOND) * i128::from(fps.den());
        Fine((ticks << Self::BITS).div_euclid(fps.num().into()))
    }

    fn nearest_frame(self, fps: FrameRate) -> i64 {
        let frame = (i128::from(Ticks::PER_SECOND) * i128::from(fps.den())) << Self::BITS;
        (2 * self.0 * i128::from(fps.num()) + frame).div_euclid(2 * frame) as i64
    }
}

/// Lengths are summed per speed before dividing, so splitting a clip cannot move a later edge.
#[derive(Default)]
struct ExactLength {
    source: HashMap<Speed, i64>,
    total: i128,
}

impl ExactLength {
    fn add(&mut self, clip: &Clip) {
        let speed = clip.speed_percent;
        let source = self.source.entry(speed).or_default();
        self.total -= Fine::of_source(*source, speed).0;
        *source += clip.span.length().0;
        self.total += Fine::of_source(*source, speed).0;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeMap {
    fps: FrameRate,
    clips: Vec<MappedClip>,
    exact_end: Fine,
}

impl TimeMap {
    /// The document must have passed its own `check`.
    pub fn new(doc: &EditDocument) -> TimeMap {
        TimeMap::of(doc.fps, &doc.clips)
    }

    pub(crate) fn of(fps: FrameRate, clips: &[Clip]) -> TimeMap {
        let mut exact = ExactLength::default();
        let mut frame = 0;
        let clips = clips
            .iter()
            .map(|clip| {
                let step = Step::new(fps, clip.speed_percent);
                let first_frame = frame;
                let exact_start = Fine(exact.total);
                exact.add(clip);
                let nearest = Fine(exact.total).nearest_frame(fps);
                let inside = step.frames_before(clip.span.length()).max(1);
                let frames = (nearest - first_frame).clamp(1, inside);
                frame += frames;
                MappedClip {
                    id: clip.id,
                    span: clip.span,
                    speed: clip.speed_percent,
                    first_frame,
                    frames,
                    step,
                    exact_start,
                }
            })
            .collect();
        TimeMap {
            fps,
            clips,
            exact_end: Fine(exact.total),
        }
    }

    pub fn fps(&self) -> FrameRate {
        self.fps
    }

    pub fn clips(&self) -> &[MappedClip] {
        &self.clips
    }

    pub fn frames(&self) -> i64 {
        self.clips.last().map_or(0, |c| c.output().end)
    }

    pub fn length(&self) -> Ticks {
        self.fps.frame_start(self.frames())
    }

    pub(crate) fn exact_end_of(&self, index: usize) -> Fine {
        self.clips
            .get(index + 1)
            .map_or(self.exact_end, |next| next.exact_start)
    }

    pub(crate) fn moved(&self, exact: Fine, from: i64, to: i64) -> Fine {
        Fine(exact.0 - Fine::frame_start(self.fps, from).0 + Fine::frame_start(self.fps, to).0)
    }

    pub fn clip_at(&self, frame: i64) -> Option<(usize, &MappedClip)> {
        let index = self
            .clips
            .partition_point(|c| c.first_frame <= frame)
            .checked_sub(1)?;
        let clip = &self.clips[index];
        clip.output().contains(&frame).then_some((index, clip))
    }

    pub fn source_at(&self, frame: i64) -> Option<(ClipId, SourceTime)> {
        let (_, clip) = self.clip_at(frame)?;
        let time = SourceTime {
            source: clip.span.source,
            at: clip.moment(frame),
        };
        Some((clip.id, time))
    }

    pub fn frames_of(&self, t: SourceTime) -> impl Iterator<Item = i64> {
        self.clips
            .iter()
            .filter(move |c| c.span.contains(t))
            .map(move |c| c.first_frame_from(t.at).min(c.output().end - 1))
    }

    pub fn spans_of(&self, span: SourceSpan) -> impl Iterator<Item = Range<i64>> {
        self.clips
            .iter()
            .filter(move |c| c.span.source == span.source)
            .map(move |c| c.first_frame_from(span.start)..c.first_frame_from(span.end))
            .filter(|frames| !frames.is_empty())
    }

    pub fn range_of(&self, range: EditRange) -> Result<Range<i64>, RangeError> {
        let EditRange { start, end } = range;
        let first = self
            .clips
            .iter()
            .find(|c| c.span.contains(start))
            .ok_or(RangeError::StartCutAway)?
            .first_frame_from(start.at);
        let mut ends = self
            .clips
            .iter()
            .filter(|c| {
                c.span.source == end.source && (c.span.start..=c.span.end).contains(&end.at)
            })
            .map(|c| c.first_frame_from(end.at))
            .peekable();
        if ends.peek().is_none() {
            return Err(RangeError::EndCutAway);
        }
        ends.find(|&end| end > first)
            .map(|end| first..end)
            .ok_or(RangeError::EndNotAfterStart)
    }

    /// A frame's start gives the same sample as the clip that starts there.
    pub(crate) fn sample_of(&self, at: Ticks) -> i64 {
        let frame = self.fps.frame_at(at);
        self.sample_past(frame, at - self.fps.frame_start(frame))
    }

    pub(crate) fn samples(&self) -> i64 {
        self.sample_at(self.frames())
    }

    pub fn sounds(&self) -> impl Iterator<Item = ClipSound> {
        self.clips.iter().map(|c| {
            let first_sample = self.sample_at(c.first_frame);
            ClipSound {
                clip: c.id,
                span: c.span,
                speed: c.speed,
                first_sample,
                samples: self.sample_at(c.output().end) - first_sample,
            }
        })
    }

    fn sample_at(&self, frame: i64) -> i64 {
        self.sample_past(frame, Ticks::ZERO)
    }

    fn sample_past(&self, frame: i64, past: Ticks) -> i64 {
        let second = i128::from(Ticks::PER_SECOND);
        let ticks = i128::from(frame) * second * i128::from(self.fps.den())
            + i128::from(past.0) * i128::from(self.fps.num());
        let n = ticks * i128::from(SAMPLE_RATE);
        let d = second * i128::from(self.fps.num());
        (2 * n + d).div_euclid(2 * d) as i64
    }
}
