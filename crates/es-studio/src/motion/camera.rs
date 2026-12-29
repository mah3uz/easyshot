use super::spring::{Saved, Spring, SpringStep};
use crate::TimeMap;
use es_model::studio::{SourceId, Ticks, Zoom, ZoomCue, ZoomEase, ZoomFocus, ZoomSpeed};

const SPRING: Spring = Spring {
    k: 200.0,
    c: 40.0,
    m: 2.25,
};
const STEP: Ticks = Ticks::from_millis(8);
const DEAD_ZONE: (f64, f64) = (0.5, 0.7);
const EDGE_SNAP: f64 = 0.25;
const INSTANT: Ticks = Ticks::from_millis(100);
const AT_REST: f64 = 1.0005;
const LINEAR_SECONDS: f64 = 0.6;

pub(crate) type Path = Vec<(Ticks, [f64; 2])>;

pub(crate) fn last_at<T>(path: &[(Ticks, T)], t: Ticks) -> Option<usize> {
    path.partition_point(|p| p.0 <= t).checked_sub(1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoCue {
    Hold,
    Centre,
    Follow,
}

#[derive(Debug, Clone)]
pub(crate) struct CameraSource {
    pub id: SourceId,
    pub base: (f64, f64),
    pub path: Path,
    pub crop: [f64; 4],
}

struct Cue {
    source: usize,
    reach: Ticks,
    cue: ZoomCue,
    clusters: Path,
}

/// The zoom, and where the view sits along its travel on each axis, so it can never leave the picture.
#[derive(Debug, Clone, Copy)]
struct State {
    pos: [f64; 3],
    vel: [f64; 3],
    held: [f64; 2],
    cue: Option<usize>,
    last: Option<usize>,
    changed: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct View {
    pub zoom: f64,
    pub travel: [f64; 2],
}

struct World {
    map: TimeMap,
    sources: Vec<CameraSource>,
    follow: Vec<Path>,
    cues: Vec<Cue>,
    no_cue: NoCue,
    spring: SpringStep,
    linear: f64,
}

pub(crate) struct Camera {
    world: World,
    saved: Option<Saved<State>>,
}

fn clusters(path: &Path, from: Ticks, to: Ticks, limit: (f64, f64)) -> Path {
    let first = last_at(path, from).unwrap_or(0);
    let mut found: Path = Vec::new();
    let mut bounds: Option<[f64; 4]> = None;
    for &(t, [x, y]) in path.iter().skip(first).take_while(|p| p.0 < to) {
        let grown = bounds.map(|[x0, y0, x1, y1]| [x0.min(x), y0.min(y), x1.max(x), y1.max(y)]);
        let next = match grown {
            Some(b) if b[2] - b[0] <= limit.0 && b[3] - b[1] <= limit.1 => b,
            _ => {
                found.push((t, [x, y]));
                [x, y, x, y]
            }
        };
        bounds = Some(next);
        if let Some(cluster) = found.last_mut() {
            cluster.1 = [(next[0] + next[2]) / 2.0, (next[1] + next[3]) / 2.0];
        }
    }
    found
}

fn target_in(path: &Path, t: Ticks) -> [f64; 2] {
    path.get(last_at(path, t).unwrap_or(0))
        .map_or([0.5, 0.5], |p| p.1)
}

/// A view narrowed by another shape needs a smaller edge margin, or `f` would fall outside it.
fn snap(f: f64, base: f64, zoom: f64) -> f64 {
    let edge = match base < 1.0 {
        true => EDGE_SNAP.min(base / zoom / 2.0),
        false => EDGE_SNAP,
    };
    ((f - edge) / (1.0 - 2.0 * edge)).clamp(0.0, 1.0)
}

fn travel(centre: f64, size: f64) -> f64 {
    if 1.0 - size < 1e-9 {
        0.5
    } else {
        ((centre - size / 2.0) / (1.0 - size)).clamp(0.0, 1.0)
    }
}

fn toward(x: &mut f64, target: f64, by: f64) {
    *x += (target - *x).clamp(-by, by);
}

impl World {
    fn moment(&self, out: Ticks) -> Option<(usize, Ticks)> {
        let fps = self.map.fps();
        let clips = self.map.clips();
        let index = clips
            .partition_point(|c| fps.frame_start(c.first_frame) <= out)
            .saturating_sub(1);
        let clip = clips.get(index)?;
        let into = i128::from((out - fps.frame_start(clip.first_frame)).0)
            * i128::from(clip.speed.percent())
            / 100;
        let at = (clip.span.start + Ticks(into as i64)).min(clip.span.end - Ticks(1));
        let source = self.sources.iter().position(|s| s.id == clip.span.source)?;
        Some((source, at))
    }

    fn cue_at(&self, source: usize, at: Ticks) -> Option<usize> {
        let started = self
            .cues
            .partition_point(|c| (c.source, c.cue.span.start) <= (source, at));
        self.cues[..started]
            .iter()
            .enumerate()
            .rev()
            .take_while(|(_, c)| c.source == source && at < c.reach)
            .find(|(_, c)| at < c.cue.span.end)
            .map(|(i, _)| i)
    }

    fn target(&self, source: usize, at: Ticks, cue: Option<usize>, held: [f64; 2]) -> [f64; 2] {
        let s = &self.sources[source];
        let zoom = cue.map_or(1.0, |i| self.cues[i].cue.scale);
        let snapped = |p: [f64; 2]| [snap(p[0], s.base.0, zoom), snap(p[1], s.base.1, zoom)];
        let Some(cue) = cue.map(|i| &self.cues[i]) else {
            return match self.no_cue {
                NoCue::Hold => held,
                NoCue::Centre => [0.5, 0.5],
                NoCue::Follow => snapped(target_in(&self.follow[source], at)),
            };
        };
        match cue.cue.focus {
            ZoomFocus::Pinned { x, y } => {
                let [left, top, width, height] = s.crop;
                [
                    travel((x - left) / width, s.base.0 / cue.cue.scale),
                    travel((y - top) / height, s.base.1 / cue.cue.scale),
                ]
            }
            ZoomFocus::Pointer => snapped(target_in(&s.path, at)),
            ZoomFocus::Smart => snapped(target_in(&cue.clusters, at)),
        }
    }

    fn start(&self) -> State {
        let mut held = [0.5, 0.5];
        if let Some((source, at)) = self.moment(Ticks::ZERO) {
            held = self.target(source, at, self.cue_at(source, at), held);
        }
        State {
            pos: [1.0, held[0], held[1]],
            vel: [0.0; 3],
            held,
            cue: None,
            last: None,
            changed: 0,
        }
    }

    fn advance(&self, mut state: State, k: i64) -> State {
        let Some((source, at)) = self.moment(Ticks(k * STEP.0)) else {
            return state;
        };
        let cue = self.cue_at(source, at);
        let instant =
            |i: Option<usize>| i.is_some_and(|i| self.cues[i].cue.ease == ZoomEase::Instant);
        let mut snapping = false;
        if cue != state.cue {
            snapping = instant(cue) || instant(state.cue);
            state.cue = cue;
            state.changed = if snapping { k } else { -1 };
        }
        snapping |= state.changed >= 0
            && (k - state.changed) * STEP.0 < INSTANT.0
            && (instant(state.cue) || instant(state.last));
        if cue.is_some() {
            state.last = cue;
        }
        state.held = self.target(source, at, cue, state.held);
        let target = [
            cue.map_or(1.0, |i| self.cues[i].cue.scale),
            state.held[0],
            state.held[1],
        ];
        let whole = self.sources[source].base == (1.0, 1.0);
        let ease = state
            .last
            .map_or(ZoomEase::Spring, |i| self.cues[i].cue.ease);
        if snapping {
            state.pos = target;
            state.vel = [0.0; 3];
        } else if ease == ZoomEase::Linear {
            let by = STEP.0 as f64 / Ticks::PER_SECOND as f64 / self.linear;
            let scale = state.last.map_or(1.0, |i| self.cues[i].cue.scale);
            toward(&mut state.pos[0], target[0], (scale - 1.0) * by);
            toward(&mut state.pos[1], target[1], by);
            toward(&mut state.pos[2], target[2], by);
            state.vel = [0.0; 3];
        } else {
            // Unzoomed, the whole picture shows, so the next aim is taken without a sideways swing.
            let aim = whole && state.pos[0] <= AT_REST;
            let channels = state.pos.iter_mut().zip(&mut state.vel).zip(target);
            for (i, ((pos, vel), to)) in channels.enumerate() {
                if aim && i > 0 {
                    (*pos, *vel) = (to, 0.0);
                } else {
                    self.spring.apply(pos, vel, to);
                }
            }
        }
        state
    }
}

impl Camera {
    pub fn new(map: &TimeMap, zoom: &Zoom, sources: Vec<CameraSource>, no_cue: NoCue) -> Camera {
        let follow = sources
            .iter()
            .map(|s| {
                let limit = (DEAD_ZONE.0 * s.base.0, DEAD_ZONE.1 * s.base.1);
                clusters(&s.path, Ticks::ZERO, Ticks::MAX, limit)
            })
            .collect();
        let mut cues: Vec<Cue> = zoom
            .cues
            .iter()
            .filter(|_| zoom.enabled)
            .filter_map(|cue| {
                let source = sources.iter().position(|s| s.id == cue.span.source)?;
                let s = &sources[source];
                let limit = (
                    DEAD_ZONE.0 * s.base.0 / cue.scale,
                    DEAD_ZONE.1 * s.base.1 / cue.scale,
                );
                Some(Cue {
                    source,
                    reach: cue.span.end,
                    clusters: clusters(&s.path, cue.span.start, cue.span.end, limit),
                    cue: cue.clone(),
                })
            })
            .collect();
        cues.sort_by_key(|c| (c.source, c.cue.span.start));
        for i in 1..cues.len() {
            if cues[i].source == cues[i - 1].source {
                cues[i].reach = cues[i].reach.max(cues[i - 1].reach);
            }
        }
        let pace = match zoom.speed {
            ZoomSpeed::Slow => 0.6,
            ZoomSpeed::Normal => 1.0,
            ZoomSpeed::Fast => 1.5,
        };
        let world = World {
            map: map.clone(),
            sources,
            follow,
            cues,
            no_cue,
            spring: SPRING.step(STEP.0 as f64 / Ticks::PER_SECOND as f64 * pace),
            linear: LINEAR_SECONDS / pace,
        };
        let end = map.fps().frame_start(map.frames());
        let saved = (map.frames() > 0).then(|| {
            Saved::new(world.start(), end.0 / STEP.0 + 1, |s, k| {
                world.advance(s, k)
            })
        });
        Camera { world, saved }
    }

    pub fn at(&self, out: Ticks) -> View {
        let Some(saved) = &self.saved else {
            return View {
                zoom: 1.0,
                travel: [0.5, 0.5],
            };
        };
        let position = out.0 as f64 / STEP.0 as f64;
        let (a, b, f) = saved.around(position, |s, k| self.world.advance(s, k));
        let mix = |i: usize| a.pos[i] + (b.pos[i] - a.pos[i]) * f;
        View {
            zoom: mix(0).max(1.0),
            travel: [mix(1).clamp(0.0, 1.0), mix(2).clamp(0.0, 1.0)],
        }
    }
}
