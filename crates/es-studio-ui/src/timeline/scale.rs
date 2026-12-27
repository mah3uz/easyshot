use es_model::studio::{FrameRate, Ticks};
use std::ops::Range;

pub const MOST_PER_FRAME: f64 = 16.;
const BEFORE: f64 = 12.;
const AFTER: f64 = 24.;
const SNAP: f64 = 8.;
const LABEL_ROOM: f64 = 76.;
const TICK_ROOM: f64 = 7.;
const PARTS_OF_A_SECOND: [i64; 13] = [1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 30, 60];
const SECONDS: [i64; 17] = [
    1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 18_000, 36_000, 72_000,
];

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Scale {
    width: f64,
    frames: i64,
    /// Pixels a frame; `None` keeps the whole video in view.
    zoom: Option<f64>,
    scroll: f64,
    held: Option<Held>,
}

/// While an edge is dragged the view neither fits itself again nor stops at the ends of the video.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Held {
    per_frame: f64,
    scroll: f64,
}

impl Scale {
    pub fn width(&self) -> f64 {
        self.width
    }

    pub fn set_width(&mut self, width: f64) {
        self.width = width;
    }

    pub fn set_frames(&mut self, frames: i64) {
        self.frames = frames;
    }

    fn least(&self) -> f64 {
        (self.width - BEFORE - AFTER).max(1.) / self.frames.max(1) as f64
    }

    fn most(&self) -> f64 {
        MOST_PER_FRAME.max(self.least())
    }

    pub fn per_frame(&self) -> f64 {
        if let Some(held) = self.held {
            return held.per_frame;
        }
        let least = self.least();
        self.zoom.map_or(least, |z| z.clamp(least, self.most()))
    }

    pub fn is_fitted(&self) -> bool {
        self.zoom.is_none()
    }

    fn furthest(&self) -> f64 {
        if self.is_fitted() {
            return 0.;
        }
        let whole = BEFORE + self.frames as f64 * self.per_frame() + AFTER;
        (whole - self.width).max(0.)
    }

    pub fn scroll(&self) -> f64 {
        if let Some(held) = self.held {
            return held.scroll;
        }
        self.scroll.clamp(0., self.furthest())
    }

    pub fn x(&self, frame: f64) -> f64 {
        BEFORE + frame * self.per_frame() - self.scroll()
    }

    pub fn frame(&self, x: f64) -> f64 {
        (x + self.scroll() - BEFORE) / self.per_frame()
    }

    pub fn nearest_frame(&self, x: f64) -> i64 {
        (self.frame(x).round() as i64).clamp(0, self.frames)
    }

    pub fn visible(&self) -> Range<i64> {
        let first = self.frame(0.).floor().max(0.) as i64;
        let end = self.frame(self.width).ceil().max(0.) as i64;
        first..end.min(self.frames)
    }

    pub fn shows(&self, frame: i64) -> bool {
        (0. ..=self.width).contains(&self.x(frame as f64))
    }

    pub fn shifted(&self, by: f64) -> Scale {
        let held = Held {
            per_frame: self.per_frame(),
            scroll: self.scroll() - by,
        };
        Scale {
            held: Some(held),
            ..*self
        }
    }

    pub fn hold_as(&mut self, other: &Scale) {
        self.held = other.shifted(0.).held;
    }

    pub fn let_go(&mut self) {
        self.held = None;
    }

    pub fn let_go_here(&mut self) {
        if let Some(held) = self.held.take()
            && !self.is_fitted()
        {
            self.scroll = held.scroll;
            self.scroll = self.scroll();
        }
    }

    pub fn pan(&mut self, by: f64) {
        self.scroll = (self.scroll() + by).clamp(0., self.furthest());
    }

    pub fn bring(&mut self, frame: i64) {
        if !self.shows(frame) {
            self.pan(self.x(frame as f64) - self.width / 10.);
        }
    }

    pub fn fit(&mut self) {
        self.zoom = None;
        self.scroll = 0.;
    }

    pub fn zoom_to(&mut self, per_frame: f64, x: f64) {
        let kept = self.frame(x);
        if per_frame <= self.least() {
            self.fit();
            return;
        }
        self.zoom = Some(per_frame.min(self.most()));
        self.scroll = BEFORE + kept * self.per_frame() - x;
        self.scroll = self.scroll();
    }

    pub fn zoom_by(&mut self, factor: f64, x: f64) {
        self.zoom_to(self.per_frame() * factor, x);
    }

    pub fn level(&self) -> f64 {
        let (least, most) = (self.least(), self.most());
        if most <= least {
            return 0.;
        }
        (self.per_frame() / least).ln() / (most / least).ln()
    }

    pub fn set_level(&mut self, level: f64, x: f64) {
        let (least, most) = (self.least(), self.most());
        self.zoom_to(least * (most / least).powf(level.clamp(0., 1.)), x);
    }

    pub fn snapped(&self, x: f64, to: impl IntoIterator<Item = i64>) -> i64 {
        self.caught(x, to).unwrap_or_else(|| self.nearest_frame(x))
    }

    pub fn caught(&self, x: f64, to: impl IntoIterator<Item = i64>) -> Option<i64> {
        let away = |frame: &i64| (self.x(*frame as f64) - x).abs();
        to.into_iter()
            .filter(|frame| away(frame) <= SNAP)
            .min_by(|a, b| away(a).total_cmp(&away(b)))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    pub x: f64,
    pub time: Ticks,
    pub is_labelled: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ruler {
    pub ticks: Vec<Tick>,
    pub in_seconds: bool,
}

fn steps(fps: FrameRate) -> impl Iterator<Item = (f64, bool)> {
    let whole = fps.as_f64().round() as i64;
    let parts = PARTS_OF_A_SECOND
        .into_iter()
        .filter(move |n| *n < whole && whole % n == 0)
        .map(|n| (n as f64, false));
    parts.chain(
        SECONDS
            .into_iter()
            .map(move |s| (s as f64 * fps.as_f64(), true)),
    )
}

pub fn ruler(scale: &Scale, fps: FrameRate) -> Ruler {
    if scale.frames == 0 || scale.width <= 0. {
        return Ruler::default();
    }
    let per_frame = scale.per_frame();
    let all: Vec<(f64, bool)> = steps(fps).collect();
    let labelled = all.iter().find(|(step, _)| step * per_frame >= LABEL_ROOM);
    let Some(&(labelled, in_seconds)) = labelled.or(all.last()) else {
        return Ruler::default();
    };
    let parts = |step: f64| (labelled / step).round();
    let divides = |step: f64| (labelled / step - parts(step)).abs() < 0.01;
    let small = all
        .iter()
        .map(|(step, _)| *step)
        .find(|step| step * per_frame >= TICK_ROOM && divides(*step))
        .unwrap_or(labelled);
    let every = parts(small) as i64;
    let small = labelled / every as f64;
    let shown = scale.visible();
    let first = (shown.start as f64 / small).floor() as i64;
    let last = (shown.end as f64 / small + 1e-6).floor() as i64;
    let a_frame = Ticks::PER_SECOND as f64 / fps.as_f64();
    let ticks = (first..=last)
        .map(|i| {
            let frame = i as f64 * small;
            Tick {
                x: scale.x(frame),
                time: Ticks((frame * a_frame - 1e-3).ceil() as i64),
                is_labelled: i % every == 0,
            }
        })
        .collect();
    Ruler { ticks, in_seconds }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(width: f64, frames: i64) -> Scale {
        Scale {
            width,
            frames,
            ..Scale::default()
        }
    }

    #[test]
    fn a_fitted_view_shows_the_whole_video_and_stays_fitted() {
        let mut view = scale(1000., 3000);
        for frames in [3000, 40, 108_000, 0] {
            view.set_frames(frames);
            assert!(view.is_fitted());
            assert!(view.x(0.) >= 0. && view.x(frames as f64) <= 1000.);
            assert_eq!(view.furthest(), 0.);
        }
    }

    #[test]
    fn frames_and_places_agree_both_ways() {
        let mut view = scale(900., 108_000);
        view.zoom_to(3.7, 500.);
        view.pan(12_345.6);
        for frame in [0, 1, 777, 54_321, 108_000] {
            assert_eq!(view.nearest_frame(view.x(frame as f64)), frame);
        }
        assert_eq!(view.nearest_frame(-1e9), 0);
        assert_eq!(view.nearest_frame(1e9), 108_000);
    }

    #[test]
    fn zooming_keeps_what_is_under_the_pointer() {
        let mut view = scale(1000., 108_000);
        view.zoom_to(1., 600.);
        view.pan(5000.);
        for (x, factor) in [(600., 2.), (100., 1.3), (999., 4.), (350., 0.4)] {
            let under = view.frame(x);
            view.zoom_by(factor, x);
            assert!((view.frame(x) - under).abs() < 1e-6, "{factor} at {x}");
        }
    }

    #[test]
    fn zooming_ends_at_sixteen_pixels_a_frame_and_at_the_whole_video() {
        let mut view = scale(1000., 108_000);
        view.zoom_by(1e9, 300.);
        assert_eq!(view.per_frame(), MOST_PER_FRAME);
        assert_eq!(view.level(), 1.);
        view.zoom_by(1e-9, 300.);
        assert!(view.is_fitted());
        assert_eq!(view.level(), 0.);
        view.set_level(0.5, 300.);
        assert!((view.level() - 0.5).abs() < 1e-9);
        let short = scale(1000., 10);
        assert!(short.per_frame() > MOST_PER_FRAME);
        assert_eq!(short.level(), 0.);
    }

    #[test]
    fn panning_stops_at_both_ends() {
        let mut view = scale(1000., 10_000);
        view.zoom_to(2., 0.);
        view.pan(-50.);
        assert_eq!(view.x(0.), BEFORE);
        view.pan(1e9);
        assert_eq!(view.x(10_000.), 1000. - AFTER);
    }

    #[test]
    fn an_edit_keeps_the_zoom_and_undoing_it_brings_the_view_back() {
        let mut view = scale(1000., 10_000);
        view.zoom_to(2., 0.);
        view.pan(8000.);
        let before = view;
        view.set_frames(9000);
        assert_eq!((view.per_frame(), view.scroll()), (2., 8000.));
        view.set_frames(100);
        assert!(view.x(100.) <= 1000.);
        view.set_frames(10_000);
        assert_eq!(view, before);
    }

    #[test]
    fn a_held_view_keeps_its_scale_and_goes_past_the_ends() {
        let mut view = scale(1000., 3000);
        let fitted = view;
        view.hold_as(&fitted.shifted(50.));
        view.set_frames(1500);
        assert_eq!(view.x(0.), fitted.x(0.) + 50.);
        assert_eq!(view.per_frame(), fitted.per_frame());
        view.let_go_here();
        assert!(view.is_fitted());
        assert!((view.x(1500.) - fitted.x(3000.)).abs() < 1e-6);

        let mut view = scale(1000., 10_000);
        view.zoom_to(2., 0.);
        view.pan(300.);
        let before = view;
        view.hold_as(&before.shifted(-40.));
        let held = view.x(500.);
        let mut cancelled = view;
        cancelled.let_go();
        assert_eq!(cancelled, before);
        view.let_go_here();
        assert_eq!(view.x(500.), held, "it stays where it was left");
    }

    #[test]
    fn only_a_target_within_reach_attracts() {
        let mut view = scale(1000., 10_000);
        view.zoom_to(1., 0.);
        let x = view.x(200.);
        assert_eq!(view.snapped(x + 7.9, [100, 200, 220]), 200);
        assert_eq!(view.snapped(x + 8.4, [100, 200, 220]), 208);
        assert_eq!(view.snapped(x + 7., [200, 212]), 212, "the nearer one");
        assert_eq!(view.snapped(x + 3., []), 203);
    }

    #[test]
    fn ruler_labels_have_room_at_every_zoom_and_rate() {
        for (num, den) in [(30, 1), (60, 1), (24, 1), (25, 1), (30_000, 1001), (144, 1)] {
            let fps = FrameRate::new(num, den).unwrap_or_default();
            let mut view = scale(1000., (fps.as_f64() * 3600.) as i64);
            for level in 0..=40 {
                view.set_level(f64::from(level) / 40., 500.);
                let marks = ruler(&view, fps).ticks;
                assert!(marks.len() < 160, "{} ticks", marks.len());
                let gaps = marks.windows(2).map(|m| m[1].x - m[0].x);
                assert!(gaps.clone().all(|gap| gap >= TICK_ROOM - 1e-6));
                let labels: Vec<f64> = marks
                    .iter()
                    .filter(|m| m.is_labelled)
                    .map(|m| m.x)
                    .collect();
                assert!(!labels.is_empty(), "{num}/{den} at {level}");
                assert!(labels.windows(2).all(|m| m[1] - m[0] >= LABEL_ROOM - 1e-6));
            }
        }
    }

    #[test]
    fn a_tick_of_a_part_of_a_second_is_on_a_frame() {
        let fps = FrameRate::new(30_000, 1001).unwrap_or_default();
        let mut view = scale(1000., 3000);
        view.zoom_to(MOST_PER_FRAME, 0.);
        let marks = ruler(&view, fps);
        assert!(!marks.in_seconds);
        for tick in marks.ticks {
            let frame = view.nearest_frame(tick.x);
            assert!((view.x(frame as f64) - tick.x).abs() < 1e-6);
            assert_eq!(tick.time, fps.frame_start(frame));
        }
    }
}
