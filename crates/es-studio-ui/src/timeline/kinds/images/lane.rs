use super::Image;
use crate::strings::fl;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::piece::bar::Grip;
use crate::timeline::piece::fades::{self, Fades};
use crate::timeline::piece::look::{
    self, BESIDE_A_HANDLE, Lane, Look, drawn, gone, missing, past_the_end,
};
use crate::timeline::rows::Row;
use crate::window::clock;
use es_studio::TimeMap;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, App, IntoElement, ObjectFit, ParentElement, RenderImage, Styled, StyledImage, div,
    img, px,
};
use std::ops::RangeInclusive;
use std::sync::Arc;

const NARROWEST: f64 = 4.;
const AROUND_THE_PICTURE: f64 = 5.;
const PICTURE_SHAPES: RangeInclusive<f64> = 0.6..=1.8;
const LEAST_PICTURE: f64 = 8.;
const LEAST_NAME: f64 = 20.;
const GAP: f64 = 7.;

fn words(image: &Image, map: &TimeMap, is_missing: bool) -> String {
    let (frames, piece) = (&image.frames, &image.piece);
    let time = |frame| clock(map.fps().frame_start(frame));
    let words = fl!(
        "studio-image-a11y",
        name = image.name(),
        start = time(frames.start),
        length = time(frames.end - frames.start)
    );
    let words = if is_missing {
        fl!("studio-clip-missing-a11y", clip = words)
    } else {
        words
    };
    let [fade_in, fade_out] = fades::words(piece.fade_in, piece.fade_out);
    let past = (frames.end > map.frames()).then(|| fl!("studio-image-past-a11y"));
    let all = [Some(words), fade_in, fade_out, past];
    all.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn facts(
    image: &Image,
    picture: Option<Arc<RenderImage>>,
    (left, right): (f64, f64),
    row: &Row,
    t: &Tokens,
) -> Option<AnyElement> {
    let out_of_view = (-left).max(0.);
    let room = right - left - out_of_view - 2. * f64::from(BESIDE_A_HANDLE);
    if room < LEAST_PICTURE {
        return None;
    }
    let tall = row.height - 2. * AROUND_THE_PICTURE;
    let shape = image.piece.ratio();
    let wide = tall * shape.clamp(*PICTURE_SHAPES.start(), *PICTURE_SHAPES.end());
    let wide = wide.min(room);
    let room_for_name = room - wide - GAP;
    let name = (room_for_name >= LEAST_NAME).then(|| {
        div()
            .max_w(px(room_for_name as f32))
            .truncate()
            .text_color(t.text)
            .typeset(t.type_scale.value)
            .text_size(px(11.))
            .child(image.name())
    });
    let radius = px(3.);
    let picture = picture.map(|picture| {
        img(picture)
            .size_full()
            .rounded(radius)
            .object_fit(ObjectFit::Cover)
    });
    let facts = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(out_of_view as f32 + BESIDE_A_HANDLE))
        .flex()
        .items_center()
        .gap(px(GAP as f32))
        .child(
            div()
                .flex_none()
                .w(px(wide as f32))
                .h(px(tall as f32))
                .rounded(radius)
                .overflow_hidden()
                .bg(t.hover_fill)
                .children(picture),
        )
        .children(name);
    Some(facts.into_any_element())
}

pub fn lane(lanes: &mut Lanes, view: &View, row: &Row, cx: &App) -> Lane {
    let (timeline, t, scale) = (view.timeline.read(cx), &view.t, &view.scale);
    let (map, end) = (&lanes.map, lanes.map.frames());
    let images = timeline.images_in(row.kind);
    let pieces = images.iter().filter_map(|image| {
        let x = |frame: i64| scale.x(frame as f64);
        let edges = (x(image.frames.start), x(image.frames.end));
        let drawn = drawn(edges, NARROWEST, scale);
        if edges.0 >= scale.width() || drawn.1 <= 0. {
            return None;
        }
        let (item, piece) = (image.item(), &image.piece);
        let is_missing = timeline.is_missing(piece.id);
        let picture = lanes.media.still(&piece.path);
        let facts = facts(image, picture, drawn, row, t).filter(|_| !is_missing);
        let fades = (piece.fade_in, piece.fade_out);
        let fades = Fades::new(&image.frames, fades, piece.length, scale, map.fps());
        let past = (image.frames.end > end).then(|| x(end));
        let past = past.and_then(|end| past_the_end(end, drawn, t));
        let under = [
            Some(fades.draw(drawn.0, t).into_any_element()),
            facts,
            is_missing.then(|| gone(drawn.1 - drawn.0, t).into_any_element()),
            past.map(IntoElement::into_any_element),
        ];
        let dragged = timeline.dragging().filter(|d| d.item == item);
        let look = Look {
            words: Some(words(image, map, is_missing)),
            tip: Some(image.name()),
            is_lifted: dragged.is_some_and(|d| d.held.grip == Grip::Body),
            under: under.into_iter().flatten().collect(),
            above: is_missing.then(|| missing(drawn, t)).flatten(),
            ..Look::new((item, 0), edges, drawn, view)
        };
        Some(look.draw(row, view))
    });
    let pieces: Vec<_> = pieces.collect();
    look::lane(row, format!("image-lane-{:?}", row.kind), row.name.clone()).children(pieces)
}
