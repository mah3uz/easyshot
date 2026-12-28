use super::{Sound, Sounds, is_with_its_clip};
use crate::strings::fl;
use crate::timeline::kinds::Parts;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::layout::{self, Bar, Part};
use crate::timeline::media::later;
use crate::timeline::piece::bar::Grip;
use crate::timeline::piece::look::{
    self, BADGE, Lane, Look, ROOM_FOR_MISSING, drawn, gone, missing_badge,
};
use crate::timeline::rows::Row;
use crate::timeline::scale::Scale;
use crate::window::clock;
use es_media::{Peak, Peaks};
use es_model::studio::{FrameRate, Repeat, SoundMedia, Ticks};
use es_project::Lost;
use es_studio::TimeMap;
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, App, Bounds, Hsla, IntoElement, ParentElement, PathBuilder, Styled, canvas, div,
    fill, point, px, size,
};
use gpui_component::Icon;
use std::ops::Range;

const NARROWEST: f64 = 2.;
const BESIDE_A_HANDLE: f32 = 11.;
const ROOM_FOR_MUTED: f64 = 34.;
const QUIETEST: f64 = 2.;
const NARROWEST_ROUND: f64 = 16.;
const NOTCH: f32 = 5.;

fn bars(lanes: &Lanes, sound: &Sound, scale: &Scale) -> Vec<Bar> {
    let (doc, fps) = (&*lanes.document, lanes.map.fps());
    let Some(peaks) = lanes
        .media
        .peaks(doc, sound.media)
        .filter(|_| !sound.is_muted)
    else {
        return Vec::new();
    };
    let track = match sound.media {
        SoundMedia::Track {
            source,
            audio_index,
        } => doc.audio.track(source, audio_index),
        SoundMedia::File { .. } => None,
    };
    let offset = track.map_or(Default::default(), |track| later(doc, track));
    let read = |level, range| peaks.read(level, range);
    let mut bars = if has_room_for_rounds(sound, scale, fps) {
        let rounds = sound.rounds(fps, &scale.visible()).into_iter();
        rounds
            .flat_map(|round| layout::bars(scale, fps, &round, offset, read))
            .collect()
    } else {
        let coarsest = Peaks::LEVELS - 1;
        let place = |time: Ticks| (time - offset).0.max(0) / Peaks::span(coarsest).0;
        let (from, to) = (place(sound.start), place(sound.end));
        let round = read(coarsest, from as usize..to as usize + 1);
        let whole = Peak {
            low: round.iter().map(|p| p.low).min().unwrap_or_default(),
            high: round.iter().map(|p| p.high).max().unwrap_or_default(),
        };
        let all = Part {
            frames: sound.frames.start as f64..sound.frames.end as f64,
            start: Ticks::ZERO,
            speed: sound.speed,
        };
        let same = |_, range: Range<usize>| vec![whole; range.len()];
        layout::bars(scale, fps, &all, Ticks::ZERO, same)
    };
    let fades = Fades::of(sound, scale, fps);
    for bar in &mut bars {
        let level = sound.volume * fades.level(bar.x);
        bar.loudness = (bar.loudness * level).min(1.);
    }
    bars
}

fn has_room_for_rounds(sound: &Sound, scale: &Scale, fps: FrameRate) -> bool {
    let wide = sound.frames_of_a_round(fps) * scale.per_frame();
    !sound.repeats() || wide >= NARROWEST_ROUND
}

fn begins(sound: &Sound, scale: &Scale, fps: FrameRate) -> Vec<f64> {
    if !has_room_for_rounds(sound, scale, fps) {
        return Vec::new();
    }
    let rounds = sound.rounds(fps, &scale.visible()).into_iter();
    let places = rounds.map(|round| round.frames.start);
    let places = places.filter(|start| *start > sound.frames.start as f64);
    places.map(|start| scale.x(start)).collect()
}

fn marks(begins: Vec<f64>, left: f64, t: &Tokens) -> impl IntoElement + use<> {
    let (line, notch) = (t.text.opacity(0.3), t.text_secondary);
    canvas(
        |_, _, _| {},
        move |room, (), window, _| {
            let at = |x: f64, y: f32| room.origin + point(px((x - left) as f32), px(y));
            let foot = f32::from(room.size.height);
            for x in begins {
                let along = Bounds::new(at(x - 0.5, 0.), size(px(1.), px(foot)));
                window.paint_quad(fill(along, line));
                let half = f64::from(NOTCH);
                for (edge, tip) in [(0., NOTCH), (foot, foot - NOTCH)] {
                    let mut path = PathBuilder::fill();
                    path.add_polygon(&[at(x - half, edge), at(x + half, edge), at(x, tip)], true);
                    if let Ok(path) = path.build() {
                        window.paint_path(path, notch);
                    }
                }
            }
        },
    )
    .absolute()
    .size_full()
}

#[derive(Clone, Copy)]
struct Fades {
    edges: (f64, f64),
    full: (f64, f64),
}

impl Fades {
    fn of(sound: &Sound, scale: &Scale, fps: FrameRate) -> Fades {
        let edges = (
            scale.x(sound.frames.start as f64),
            scale.x(sound.frames.end as f64),
        );
        // While an edge is dragged the piece can be shorter than its fades.
        let fade_in = sound.fade_in.min(sound.length);
        let fade_out = sound.fade_out.min(sound.length - fade_in);
        let wide = |time: Ticks| time.to_seconds() * fps.as_f64() * scale.per_frame();
        Fades {
            edges,
            full: (edges.0 + wide(fade_in), edges.1 - wide(fade_out)),
        }
    }

    fn level(&self, x: f64) -> f64 {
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

    fn draw(self, left: f64, t: &Tokens) -> impl IntoElement + use<> {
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

fn words(sound: &Sound, row: &Row, map: &TimeMap, is_missing: bool) -> String {
    let time = |frame| clock(map.fps().frame_start(frame));
    let name = sound.file.as_ref().unwrap_or(&row.name).clone();
    let words = fl!(
        "studio-sound-a11y",
        name = name,
        start = time(sound.frames.start),
        length = time(sound.frames.end - sound.frames.start)
    );
    let fade = |time: Ticks| (time > Ticks::ZERO).then(|| format!("{:.1}", time.to_seconds()));
    let words = if is_missing {
        fl!("studio-clip-missing-a11y", clip = words)
    } else {
        words
    };
    let notes = [
        (!sound.is_tied()).then(|| fl!("studio-sound-free-a11y")),
        (sound.is_muted || row.is_off).then(|| fl!("studio-sound-muted-a11y")),
        fade(sound.fade_in).map(|seconds| fl!("studio-sound-fade-in-a11y", seconds = seconds)),
        fade(sound.fade_out).map(|seconds| fl!("studio-sound-fade-out-a11y", seconds = seconds)),
        match sound.repeat {
            Repeat::No => None,
            Repeat::ToEnd => Some(fl!("studio-sound-to-end-a11y")),
            Repeat::For(_) => Some(fl!("studio-sound-repeats-a11y")),
        },
        sound.is_quieter().then(|| fl!("studio-sound-quieter-a11y")),
        (sound.frames.end > map.frames()).then(|| fl!("studio-sound-past-a11y")),
    ];
    let all = [Some(words)].into_iter().chain(notes).flatten();
    all.collect::<Vec<_>>().join(", ")
}

fn muted(left: f64, t: &Tokens) -> impl IntoElement + use<> {
    div()
        .absolute()
        .left(px((-left).max(0.) as f32 + BESIDE_A_HANDLE))
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .text_color(t.text_tertiary)
        .child(Icon::new(IconName::VolumeOff).size(px(12.)))
}

fn missing((left, right): (f64, f64), t: &Tokens) -> Option<AnyElement> {
    let room = right - left.max(0.) - 2. * f64::from(BESIDE_A_HANDLE);
    (room >= BADGE).then(|| {
        div()
            .absolute()
            .left(px((-left).max(0.) as f32 + BESIDE_A_HANDLE))
            .top(px(5.))
            .child(missing_badge(room >= BADGE + ROOM_FOR_MISSING, t))
            .into_any_element()
    })
}

/// Over what plays after the end of the video.
fn not_heard(end: f64, (left, right): (f64, f64), t: &Tokens) -> Option<impl IntoElement + use<>> {
    let end = end.max(left);
    (end < right).then(|| {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .left(px((end - left) as f32))
            .bg(t.window.opacity(0.65))
    })
}

fn file_of(media: SoundMedia) -> Lost {
    match media {
        SoundMedia::Track { source, .. } => source.into(),
        SoundMedia::File { file } => file.into(),
    }
}

fn colour(sound: &Sound, view: &View) -> Hsla {
    let source = match sound.media {
        SoundMedia::Track { source, .. } => view.colours.get(&source),
        SoundMedia::File { .. } => None,
    };
    source.copied().unwrap_or(view.t.text_secondary)
}

fn wave(bars: Vec<Bar>, left: f64, colour: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |room, (), window, _| {
            let most = f64::from(room.size.height) - 10.;
            for bar in bars {
                let tall = px((bar.loudness.sqrt() * most).max(QUIETEST) as f32);
                let across = px((bar.x - left) as f32);
                let corner = room.origin + point(across, (room.size.height - tall) / 2.);
                let quad = fill(Bounds::new(corner, size(px(2.), tall)), colour);
                window.paint_quad(quad.corner_radii(px(1.)));
            }
        },
    )
    .absolute()
    .size_full()
}

pub fn lane(lanes: &mut Lanes, view: &View, row: &Row, cx: &App) -> Lane {
    let (timeline, t) = (view.timeline.read(cx), &view.t);
    let sounds = timeline.sounds_in(row.kind);
    let pieces = sounds.iter().filter_map(|sound| {
        let item = sound.item;
        let goes_with_its_clip = is_with_its_clip(item, |clip| view.lifted.contains(&clip));
        let scale = if goes_with_its_clip {
            &view.lifted_scale
        } else {
            &view.scale
        };
        let x = |frame: i64| scale.x(frame as f64);
        let edges = (x(sound.frames.start), x(sound.frames.end));
        let drawn = drawn(edges, NARROWEST, scale);
        if edges.0 >= scale.width() || drawn.1 <= 0. {
            return None;
        }
        let bars = bars(lanes, sound, scale);
        lanes.drawn.bars += bars.len();
        let dragged = timeline.dragging().filter(|dragging| dragging.item == item);
        let width = drawn.1 - drawn.0;
        let is_missing = timeline.is_missing(file_of(sound.media));
        let is_muted = sound.is_muted && !is_missing && width > ROOM_FOR_MUTED;
        let end = lanes.map.frames();
        let past = (sound.frames.end > end).then(|| x(end));
        let begins = begins(sound, scale, lanes.map.fps());
        let under = [
            Some(wave(bars, drawn.0, colour(sound, view)).into_any_element()),
            Some(
                Fades::of(sound, scale, lanes.map.fps())
                    .draw(drawn.0, t)
                    .into_any_element(),
            ),
            (!begins.is_empty()).then(|| marks(begins, drawn.0, t).into_any_element()),
            is_missing.then(|| gone(width, t).into_any_element()),
            is_muted.then(|| muted(drawn.0, t).into_any_element()),
            past.and_then(|end| not_heard(end, drawn, t))
                .map(IntoElement::into_any_element),
        ];
        let look = Look {
            words: Some(words(sound, row, &lanes.map, is_missing)),
            tip: sound.file.clone(),
            is_with_a_selected: Sounds.goes_along(item, &view.selection),
            is_lifted: goes_with_its_clip || dragged.is_some_and(|d| d.held.grip == Grip::Body),
            fill: if sound.is_tied() && dragged.is_none() {
                t.bordered_fill
            } else {
                t.fill
            },
            under: under.into_iter().flatten().collect(),
            above: is_missing.then(|| missing(drawn, t)).flatten(),
            ..Look::new((item, 0), edges, drawn, view)
        };
        Some(look.draw(row, view))
    });
    let pieces: Vec<_> = pieces.collect();
    look::lane(row, format!("sound-lane-{:?}", row.kind), row.name.clone()).children(pieces)
}
