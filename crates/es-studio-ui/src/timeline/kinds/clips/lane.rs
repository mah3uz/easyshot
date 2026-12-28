use super::look::{Placed, badges, speed_label, strip};
use crate::Item;
use crate::strings::fl;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::layout;
use crate::timeline::piece::look::{self, Lane, Look, RADIUS, drawn, gone, radius};
use crate::timeline::rows::Row;
use crate::timeline::scale::Scale;
use crate::window::clock;
use es_model::studio::{Clip, ClipId, SourceId, Ticks};
use es_studio::{MappedClip, TimeMap};
use gpui::{Context, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder, px};
use std::collections::{HashMap, HashSet};

const PICTURE_HEIGHT: f32 = 72.;
const NARROWEST_TILE: f64 = 24.;

pub struct Shown<'a> {
    pub scale: &'a Scale,
    pub number: usize,
    pub clip: &'a Clip,
    pub mapped: &'a MappedClip,
    pub drawn: (f64, f64),
    pub is_lifted: bool,
    pub is_missing: bool,
}

fn clip_label(map: &TimeMap, shown: &Shown) -> String {
    let time = |frame| clock(map.fps().frame_start(frame));
    let (number, clip) = (shown.number + 1, shown.mapped);
    let label = fl!(
        "studio-clip-a11y",
        number = number,
        clips = map.clips().len(),
        start = time(clip.first_frame),
        length = time(clip.frames),
        speed = speed_label(clip.speed)
    );
    if shown.is_missing {
        fl!("studio-clip-missing-a11y", clip = label)
    } else {
        label
    }
}

fn shown<'a>(
    clips: &'a [Clip],
    map: &'a TimeMap,
    view: &'a View,
    cx: &gpui::App,
) -> Vec<Shown<'a>> {
    let timeline = view.timeline.read(cx);
    let numbered = |scale: &Scale| {
        let visible = layout::visible(map, scale);
        let first = visible.first().map(|c| c.id);
        let first = map.clips().iter().position(|c| Some(c.id) == first);
        (first.unwrap_or_default()..).zip(visible)
    };
    let still = numbered(&view.scale).map(|clip| (clip, &view.scale, false));
    let moving = numbered(&view.lifted_scale).map(|clip| (clip, &view.lifted_scale, true));
    still
        .chain(moving)
        .filter(|((_, mapped), _, is_lifted)| view.lifted.contains(&mapped.id) == *is_lifted)
        .map(|((number, mapped), scale, is_lifted)| Shown {
            scale,
            number,
            is_lifted,
            clip: &clips[number],
            mapped,
            drawn: drawn(layout::edges(scale, mapped), 1., scale),
            is_missing: timeline.is_missing(clips[number].span.source),
        })
        .collect()
}

pub fn lane(lanes: &mut Lanes, view: &View, row: &Row, cx: &mut Context<Lanes>) -> Lane {
    let (document, map, t) = (lanes.document.clone(), lanes.map.clone(), &view.t);
    let clips = shown(&document.clips, &map, view, cx);
    lanes.drawn.clips = clips.len();
    let mut placed = lanes.placed(&clips, row, view, cx);
    let pieces = clips.iter().map(|shown| {
        let id = shown.clip.id;
        let width = shown.drawn.1 - shown.drawn.0;
        let pictures = placed.remove(&id).unwrap_or_default();
        let colour = view.colours.get(&shown.clip.span.source).map(|colour| {
            div()
                .absolute()
                .inset_0()
                .rounded(radius(width))
                .border_b(px(4.))
                .border_color(*colour)
        });
        let under = [
            Some(strip(shown, pictures).into_any_element()),
            (shown.is_missing).then(|| gone(width, t).into_any_element()),
            colour.map(IntoElement::into_any_element),
        ];
        let edges = layout::edges(shown.scale, shown.mapped);
        let look = Look {
            words: Some(clip_label(&map, shown)),
            in_set: Some((shown.number + 1, map.clips().len())),
            is_lifted: shown.is_lifted,
            handle_fill: t.window.opacity(0.85),
            under: under.into_iter().flatten().collect(),
            above: Some(badges(shown, t).into_any_element()),
            ..Look::new((Item::Clip(id), 0), edges, shown.drawn, view)
        };
        look.draw(row, view)
    });
    look::lane(row, "clips", fl!("studio-clips-a11y"))
        .children(pieces.collect::<Vec<_>>())
        .when(clips.is_empty(), |d| {
            d.child(
                div()
                    .size_full()
                    .mx(px(12.))
                    .rounded(RADIUS)
                    .bg(t.bordered_fill),
            )
        })
}

impl Lanes {
    fn placed(
        &mut self,
        clips: &[Shown],
        row: &Row,
        view: &View,
        cx: &mut Context<Self>,
    ) -> HashMap<ClipId, Vec<Placed>> {
        let mut wanted: HashMap<SourceId, Vec<(ClipId, layout::Tile, f64)>> = HashMap::new();
        for shown in clips {
            let id = shown.clip.span.source;
            let Some(source) = self.document.source(id) else {
                continue;
            };
            let shape = f64::from(source.width) / f64::from(source.height.max(1));
            let whole = (row.height * shape).max(NARROWEST_TILE);
            let tiles = layout::tiles(shown.scale, self.map.fps(), shown.mapped, whole);
            let tiles = tiles.into_iter().map(|tile| (shown.clip.id, tile, whole));
            wanted.entry(id).or_default().extend(tiles);
        }
        let head = view.scale.x(view.timeline.read(cx).frame as f64);
        let height = (PICTURE_HEIGHT * view.density).ceil() as u32;
        let mut placed: HashMap<ClipId, Vec<Placed>> = HashMap::new();
        let mut kept = HashSet::new();
        for (source, mut tiles) in wanted {
            let away = |tile: &layout::Tile| (tile.left.max(head) - tile.right.min(head)).max(0.);
            tiles.sort_by(|a, b| away(&a.1).total_cmp(&away(&b.1)));
            let times: Vec<Ticks> = tiles.iter().map(|(_, tile, _)| tile.at).collect();
            let document = self.document.clone();
            let pictures = self.media.pictures(&document, source, &times, height);
            for ((clip, tile, whole), picture) in tiles.into_iter().zip(pictures) {
                self.drawn.pictures += 1;
                self.drawn.is_waiting |= picture.as_ref().is_none_or(|p| !p.is_settled);
                let Some(picture) = picture else {
                    continue;
                };
                kept.insert(picture.image.id);
                placed.entry(clip).or_default().push(Placed {
                    left: tile.left,
                    right: tile.right,
                    whole,
                    picture,
                });
            }
        }
        self.media.keep_only(&kept, cx);
        placed
    }
}
