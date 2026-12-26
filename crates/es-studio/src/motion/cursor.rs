use super::camera::{Path, last_at};
use super::spring::{Saved, Spring, SpringStep};
use super::zoom::typing_stretches;
use super::{ramp, smooth};
use es_model::recording::PressPhase;
use es_model::streams::{ClickRecord, KeyRecord, PointerRecord};
use es_model::studio::{CursorStyle, Smoothing, Ticks};

const STEP: Ticks = Ticks(Ticks::PER_SECOND / 60);
const SNAP_TO_CLICK: Ticks = Ticks::from_millis(500);
const STIFFEN: Ticks = Ticks::from_millis(175);
const SHAKE_DISTANCE: f64 = 0.015;
const SHAKE_TIME: Ticks = Ticks::from_millis(100);
const MIN_IDLE_DELAY: Ticks = Ticks::from_millis(500);
const AFTER_TYPING: Ticks = Ticks::from_millis(1000);
const CLICKING: Spring = Spring {
    k: 530.0,
    c: 40.0,
    m: 1.0,
};
const DRAGGING: Spring = Spring {
    k: 1000.0,
    c: 40.0,
    m: 1.0,
};
const DEFAULT_SHAPE: &str = "default";

fn preset(smoothing: Smoothing) -> Spring {
    let (k, m, c) = match smoothing {
        Smoothing::Slow => (200.0, 2.25, 40.0),
        Smoothing::Smooth => (80.0, 2.5, 28.0),
        Smoothing::Mellow => (470.0, 3.0, 70.0),
        Smoothing::Fast => (380.0, 1.0, 30.0),
    };
    Spring { k, c, m }
}

fn steady(path: &[(Ticks, [f64; 2])]) -> Path {
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < SHAKE_DISTANCE;
    let mut kept: Path = Vec::with_capacity(path.len());
    for (i, &(t, p)) in path.iter().enumerate() {
        if let (Some(&(before, a)), Some(&(after, b))) = (kept.last(), path.get(i + 1)) {
            let back = (p[0] - a[0]) * (b[0] - p[0]) + (p[1] - a[1]) * (b[1] - p[1]) < 0.0;
            if back && after - before <= SHAKE_TIME && near(a, p) && near(p, b) {
                continue;
            }
        }
        kept.push((t, p));
    }
    kept
}

#[derive(Debug, Clone, Copy)]
struct State {
    pos: [f64; 2],
    vel: [f64; 2],
}

struct Motion {
    target: Path,
    clicks: Path,
    held: Vec<(Ticks, Ticks)>,
    springs: [(SpringStep, Ticks); 3],
}

impl Motion {
    fn advance(&self, mut state: State, k: i64) -> State {
        let t = Ticks(k * STEP.0);
        let next = self.clicks.get(self.clicks.partition_point(|c| c.0 < t));
        let held = last_at(&self.held, t).is_some_and(|i| t < self.held[i].1);
        let profile = if held {
            2
        } else if next.is_some_and(|c| c.0 - t <= STIFFEN) {
            1
        } else {
            0
        };
        let (spring, lag) = self.springs[profile];
        let target = match next {
            Some(&(at, pos)) if at - t <= SNAP_TO_CLICK => pos,
            _ => self.target[last_at(&self.target, t + lag).unwrap_or(0)].1,
        };
        for ((x, v), to) in state.pos.iter_mut().zip(&mut state.vel).zip(target) {
            spring.apply(x, v, to);
        }
        state
    }
}

pub(crate) struct CursorTrack {
    motion: Motion,
    saved: Saved<State>,
    /// What to add at each click so that the smoothed cursor is on the spot.
    misses: Vec<[f64; 2]>,
    shapes: Vec<(Ticks, String)>,
    moves: Vec<Ticks>,
    typing: Vec<(Ticks, Ticks)>,
}

impl CursorTrack {
    pub fn new(
        style: &CursorStyle,
        duration: Ticks,
        pointer: &[PointerRecord],
        clicks: &[ClickRecord],
        keys: &[KeyRecord],
        local: impl Fn(f64, f64) -> [f64; 2],
    ) -> Option<CursorTrack> {
        let path: Path = pointer.iter().map(|p| (p.t, local(p.x, p.y))).collect();
        let first = path.first()?.1;
        let mut moves: Vec<Ticks> = Vec::new();
        let mut was = None;
        for &(t, p) in &path {
            if was.replace(p) != Some(p) {
                moves.push(t);
            }
        }
        let mut held: Vec<(Ticks, Ticks)> = Vec::new();
        let mut down: Option<(u32, Ticks)> = None;
        for c in clicks {
            match (c.phase, down) {
                (PressPhase::Down, None) => down = Some((c.button, c.t)),
                (PressPhase::Up, Some((button, from))) if button == c.button => {
                    held.push((from, c.t));
                    down = None;
                }
                _ => {}
            }
        }
        let presets = [preset(style.smoothing), CLICKING, DRAGGING];
        let seconds = STEP.0 as f64 / Ticks::PER_SECOND as f64;
        let motion = Motion {
            target: steady(&path),
            clicks: clicks
                .iter()
                .filter(|c| c.phase == PressPhase::Down)
                .filter_map(|c| Some((c.t, local(c.x?, c.y?))))
                .collect(),
            held,
            springs: presets.map(|s| (s.step(seconds), s.lag())),
        };
        let start = State {
            pos: first,
            vel: [0.0; 2],
        };
        let saved = Saved::new(start, duration.0 / STEP.0 + 1, |s, k| motion.advance(s, k));
        let mut shapes: Vec<(Ticks, String)> = Vec::new();
        for p in pointer {
            if let Some(shape) = &p.shape
                && shapes.last().is_none_or(|last| last.1 != *shape)
            {
                shapes.push((p.t, shape.clone()));
            }
        }
        let mut track = CursorTrack {
            motion,
            saved,
            misses: Vec::new(),
            shapes,
            moves,
            typing: typing_stretches(keys),
        };
        track.misses = track
            .motion
            .clicks
            .iter()
            .map(|&(t, spot)| {
                let at = track.sprung(t);
                [spot[0] - at[0], spot[1] - at[1]]
            })
            .collect();
        Some(track)
    }

    fn sprung(&self, at: Ticks) -> [f64; 2] {
        let position = at.0 as f64 / STEP.0 as f64;
        let (a, b, f) = self
            .saved
            .around(position, |s, k| self.motion.advance(s, k));
        [0, 1].map(|i| a.pos[i] + (b.pos[i] - a.pos[i]) * f)
    }

    fn correction(&self, at: Ticks) -> [f64; 2] {
        let clicks = &self.motion.clicks;
        let i = clicks.partition_point(|c| c.0 <= at);
        let before = i.checked_sub(1).map(|p| (at - clicks[p].0, self.misses[p]));
        let after = clicks.get(i).map(|c| (c.0 - at, self.misses[i]));
        let near = |(away, miss): (Ticks, [f64; 2])| {
            let w = smooth(1.0 - away.0 as f64 / STIFFEN.0 as f64);
            miss.map(|m| m * w)
        };
        match (before, after) {
            (Some((since, a)), Some((until, b))) if since + until <= STIFFEN + STIFFEN => {
                let w = ramp(since, since + until);
                [0, 1].map(|i| a[i] + (b[i] - a[i]) * w)
            }
            _ => {
                let [a, b] = [before, after].map(|c| c.map_or([0.0; 2], near));
                [a[0] + b[0], a[1] + b[1]]
            }
        }
    }

    pub fn position(&self, at: Ticks) -> [f64; 2] {
        let sprung = self.sprung(at);
        let add = self.correction(at);
        [0, 1].map(|i| (sprung[i] + add[i]).clamp(0.0, 1.0))
    }

    pub fn shape(&self, at: Ticks) -> &str {
        last_at(&self.shapes, at)
            .or((!self.shapes.is_empty()).then_some(0))
            .map_or(DEFAULT_SHAPE, |i| &self.shapes[i].1)
    }

    pub fn opacity(&self, style: &CursorStyle, at: Ticks) -> f64 {
        let mut opacity = 1.0;
        if style.hide_idle {
            let i = self.moves.partition_point(|&m| m <= at);
            let moved = i.checked_sub(1).map_or(Ticks::ZERO, |i| self.moves[i]);
            let idle = at - moved - style.idle_delay.max(MIN_IDLE_DELAY);
            if idle > Ticks::ZERO {
                opacity = 1.0 - ramp(idle, style.idle_fade_out);
            }
            if let Some(&next) = self.moves.get(i)
                && next - at < style.idle_fade_in
            {
                opacity = f64::max(
                    opacity,
                    ramp(style.idle_fade_in - (next - at), style.idle_fade_in),
                );
            }
        }
        if style.hide_typing {
            let i = self.typing.partition_point(|s| s.0 <= at);
            if let Some(&(first, last)) = i.checked_sub(1).map(|i| &self.typing[i]) {
                let back = last + AFTER_TYPING;
                if at < back {
                    let gone = ramp(at - first, style.idle_fade_out)
                        .min(1.0 - ramp(at - (back - style.idle_fade_in), style.idle_fade_in));
                    opacity *= 1.0 - gone;
                }
            }
        }
        opacity
    }
}
