use super::{Sound, Sounds, is_with_its_clip};
use crate::strings::fl;
use crate::timeline::kinds::Parts;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::layout::{self, Bar};
use crate::timeline::media::later;
use crate::timeline::piece::bar::Grip;
use crate::timeline::piece::look::{self, Lane, Look, drawn};
use crate::timeline::rows::Row;
use crate::timeline::scale::Scale;
use crate::window::clock;
use es_model::studio::SoundMedia;
use es_studio::TimeMap;
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    App, Bounds, Hsla, IntoElement, ParentElement, Styled, canvas, div, fill, point, px, size,
};
use gpui_component::Icon;

const NARROWEST: f64 = 2.;
const BESIDE_A_HANDLE: f32 = 11.;
const ROOM_FOR_MUTED: f64 = 34.;
const QUIETEST: f64 = 2.;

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
    let mut bars = layout::bars(scale, fps, &sound.part(), offset, read);
    for bar in &mut bars {
        bar.loudness = (bar.loudness * sound.volume).min(1.);
    }
    bars
}

fn words(sound: &Sound, row: &Row, map: &TimeMap) -> String {
    let time = |frame| clock(map.fps().frame_start(frame));
    let name = sound.file.as_ref().unwrap_or(&row.name).clone();
    let words = fl!(
        "studio-sound-a11y",
        name = name,
        start = time(sound.frames.start),
        length = time(sound.frames.end - sound.frames.start)
    );
    let notes = [
        (!sound.is_tied()).then(|| fl!("studio-sound-free-a11y")),
        (sound.is_muted || row.is_off).then(|| fl!("studio-sound-muted-a11y")),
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
        let is_muted = sound.is_muted && drawn.1 - drawn.0 > ROOM_FOR_MUTED;
        let end = lanes.map.frames();
        let past = (sound.frames.end > end).then(|| x(end));
        let under = [
            Some(wave(bars, drawn.0, colour(sound, view)).into_any_element()),
            is_muted.then(|| muted(drawn.0, t).into_any_element()),
            past.and_then(|end| not_heard(end, drawn, t))
                .map(IntoElement::into_any_element),
        ];
        let look = Look {
            words: Some(words(sound, row, &lanes.map)),
            tip: sound.file.clone(),
            is_with_a_selected: Sounds.goes_along(item, &view.selection),
            is_lifted: goes_with_its_clip || dragged.is_some_and(|d| d.held.grip == Grip::Body),
            fill: if sound.is_tied() && dragged.is_none() {
                t.bordered_fill
            } else {
                t.fill
            },
            under: under.into_iter().flatten().collect(),
            ..Look::new((item, 0), edges, drawn, view)
        };
        Some(look.draw(row, view))
    });
    let pieces: Vec<_> = pieces.collect();
    look::lane(row, format!("sound-lane-{:?}", row.kind), row.name.clone()).children(pieces)
}
