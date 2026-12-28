use super::Timeline;
use super::gesture::Grip;
use super::layout::{self, Bar, grip};
use super::pieces::{handles, over, radius, wave};
use super::rows::{Kind, Row};
use super::scale::Scale;
use super::sounds::Sound;
use super::trim::Edge;
use crate::Item;
use crate::keys::SOUNDS;
use crate::strings::fl;
use crate::window::clock;
use es_model::studio::{EditDocument, FrameRate, SoundMedia, SourceId};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::Tip;
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    Div, FocusHandle, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, WeakEntity, div,
    prelude::FluentBuilder, px,
};
use gpui_component::Icon;
use std::collections::{BTreeSet, HashMap};

const OUT_OF_VIEW: f64 = 16.;
const NARROWEST: f64 = 2.;
const BESIDE_A_HANDLE: f32 = 11.;
const ROOM_FOR_MUTED: f64 = 34.;

pub struct Shown<'a> {
    pub timeline: &'a WeakEntity<Timeline>,
    pub selection: &'a BTreeSet<Item>,
    pub colours: &'a HashMap<SourceId, Hsla>,
    pub fps: FrameRate,
    pub video_end: i64,
    pub stop: Option<Item>,
    pub focus: &'a FocusHandle,
    pub has_ring: bool,
    pub has_handles: bool,
    pub dragged: Option<(Item, Grip)>,
}

pub struct Piece<'a> {
    pub sound: &'a Sound,
    scale: &'a Scale,
    is_lifted: bool,
    left: f64,
    right: f64,
    pub bars: Vec<Bar>,
}

impl<'a> Piece<'a> {
    pub fn in_view(sound: &'a Sound, scale: &'a Scale, is_lifted: bool) -> Option<Piece<'a>> {
        let (left, right) = edges(sound, scale);
        let gap = if right - left > 4. { 1. } else { 0.5 };
        let right = (right - gap).max(left + NARROWEST);
        (right > 0. && left < scale.width()).then(|| {
            let left = left.max(-OUT_OF_VIEW);
            Piece {
                sound,
                scale,
                is_lifted,
                left,
                right: right.min(scale.width() + OUT_OF_VIEW).max(left + 1.),
                bars: Vec::new(),
            }
        })
    }

    fn width(&self) -> f64 {
        self.right - self.left
    }
}

fn edges(sound: &Sound, scale: &Scale) -> (f64, f64) {
    let x = |frame: i64| scale.x(frame as f64);
    (x(sound.frames.start), x(sound.frames.end))
}

pub fn bars(
    doc: &EditDocument,
    media: &super::media::Media,
    piece: &Piece,
    fps: FrameRate,
) -> Vec<Bar> {
    let sound = piece.sound;
    let Some(peaks) = media.peaks(doc, sound.media).filter(|_| !sound.is_muted) else {
        return Vec::new();
    };
    let later = match sound.media {
        SoundMedia::Track {
            source,
            audio_index,
        } => doc.audio.track(source, audio_index),
        SoundMedia::File { .. } => None,
    };
    let later = later.map_or(Default::default(), |track| super::later(doc, track));
    let read = |level, range| peaks.read(level, range);
    let mut bars = layout::bars(piece.scale, fps, &sound.part(), later, read);
    for bar in &mut bars {
        bar.loudness = (bar.loudness * sound.volume).min(1.);
    }
    bars
}

fn words(sound: &Sound, row: &Row, shown: &Shown) -> String {
    let time = |frame| clock(shown.fps.frame_start(frame));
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
        (sound.frames.end > shown.video_end).then(|| fl!("studio-sound-past-a11y")),
    ];
    let all = [Some(words)].into_iter().chain(notes).flatten();
    all.collect::<Vec<_>>().join(", ")
}

fn muted(piece: &Piece, t: &Tokens) -> impl IntoElement + use<> {
    div()
        .absolute()
        .left(px((-piece.left).max(0.) as f32 + BESIDE_A_HANDLE))
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .text_color(t.text_tertiary)
        .child(Icon::new(IconName::VolumeOff).size(px(12.)))
}

fn not_heard(piece: &Piece, shown: &Shown, t: &Tokens) -> Option<impl IntoElement + use<>> {
    let end = piece.scale.x(shown.video_end as f64).max(piece.left);
    (piece.sound.frames.end > shown.video_end && end < piece.right).then(|| {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .left(px((end - piece.left) as f32))
            .bg(t.window.opacity(0.65))
    })
}

fn colour(sound: &Sound, shown: &Shown, t: &Tokens) -> Hsla {
    let source = match sound.media {
        SoundMedia::Track { source, .. } => shown.colours.get(&source),
        SoundMedia::File { .. } => None,
    };
    source.copied().unwrap_or(t.text_secondary)
}

pub fn lane(lane: Div, row: &Row, pieces: Vec<Piece>, shown: &Shown, t: &Tokens) -> Stateful<Div> {
    let pieces = pieces.into_iter().map(|mut piece| {
        let (sound, width) = (piece.sound, piece.width());
        let item = sound.item;
        let is_with_its_clip = match item {
            Item::TiedSound(clip, _) => shown.selection.contains(&Item::Clip(clip)),
            _ => false,
        };
        let is_chosen = shown.selection.contains(&item);
        let is_selected = is_with_its_clip || is_chosen;
        let is_stop = shown.stop == Some(item);
        let dragged = shown.dragged.filter(|(dragged, _)| *dragged == item);
        let is_lifted = piece.is_lifted || dragged.is_some_and(|(_, grip)| grip == Grip::Body);
        let places = edges(sound, piece.scale);
        let is_free = !sound.is_tied() || dragged.is_some();
        let bars = std::mem::take(&mut piece.bars);
        let [press, menu, click] = [(); 3].map(|()| shown.timeline.clone());
        let has_handles = shown.has_handles;
        div()
            .id(SharedString::from(match item {
                Item::TiedSound(clip, track) => format!("{clip}-{track}"),
                item => format!("{item:?}"),
            }))
            .group("clip")
            .absolute()
            .left(px(piece.left as f32))
            .w(px(width as f32))
            .h(px(row.height as f32))
            .rounded(radius(width))
            .overflow_hidden()
            .bg(if is_free { t.fill } else { t.bordered_fill })
            .when(is_lifted, |d| d.top(px(-4.)).opacity(0.95).shadow_lg())
            .accessible(Role::ListBoxOption, words(sound, row, shown))
            .aria_selected(is_selected)
            .when_some(sound.file.clone(), |d, name| d.tip(name))
            .when(is_stop, |d| d.key_context(SOUNDS).track_focus(shown.focus))
            .child(wave(bars, piece.left, colour(sound, shown, t)))
            .when(sound.is_muted && width > ROOM_FOR_MUTED, |d| {
                d.child(muted(&piece, t))
            })
            .children(not_heard(&piece, shown, t))
            .child(over(width, is_selected, is_stop && shown.has_ring, t))
            .when(has_handles, |d| {
                let edges = [Edge::Start, Edge::End];
                let wide = places.1 - places.0;
                d.children(handles(wide, is_chosen, &edges, t.hover_fill, t))
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let _ = press.update(cx, |timeline, cx| {
                    let x = event.position.x;
                    let edge = grip(places, timeline.across(x)).filter(|_| has_handles);
                    let grip = edge.map_or(Grip::Body, Grip::Edge);
                    timeline.press_sound(item, grip, x, window, cx);
                });
            })
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                let at = Some((event.position, event.modifiers));
                let _ = menu.update(cx, |timeline, cx| {
                    timeline.open_sound_menu(item, at, window, cx);
                });
            })
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                let _ = click.update(cx, |timeline, cx| {
                    timeline.click_sound(item, event, window, cx);
                });
            })
    });
    let id = match row.kind {
        Kind::Sound(track) => format!("sound-lane-{track}"),
        kind => format!("sound-lane-{kind:?}"),
    };
    let pieces: Vec<_> = pieces.collect();
    lane.id(SharedString::from(id))
        .accessible(Role::ListBox, row.name.clone())
        .when(row.is_off, |d| d.opacity(0.4))
        .children(pieces)
}
