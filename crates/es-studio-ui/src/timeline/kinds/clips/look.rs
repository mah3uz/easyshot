use super::lane::Shown;
use crate::strings::fl;
use crate::timeline::layout::Cut;
use crate::timeline::media::Picture;
use crate::timeline::piece::look::{RADIUS, radius};
use crate::timeline::rows::Row;
use crate::timeline::scale::Scale;
use crate::window::clock;
use es_model::studio::Speed;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::Tip;
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Bounds, Corners, Div, InteractiveElement, IntoElement, ParentElement, Styled,
    canvas, div, pattern_slash, point, prelude::FluentBuilder, px, size,
};
use gpui_component::Icon;

const BADGE: f64 = 16.;
const BESIDE_A_HANDLE: f64 = 11.;
const ROOM_FOR_A_SPEED: f64 = 34.;
const ROOM_FOR_MISSING: f64 = 60.;
const MARK: f64 = 16.;

pub struct Placed {
    pub left: f64,
    pub right: f64,
    pub whole: f64,
    pub picture: Picture,
}

pub fn speed_label(speed: Speed) -> String {
    let times = f64::from(speed.percent()) / 100.;
    fl!("studio-speed", times = times.to_string())
}

pub fn strip(shown: &Shown, placed: Vec<Placed>) -> impl IntoElement {
    let (left, right) = shown.drawn;
    canvas(
        |_, _, _| {},
        move |room, (), window, _| {
            let radius = RADIUS.min(room.size.width / 3.);
            for tile in placed {
                let corner = room.origin + point(px((tile.left - left) as f32), px(0.));
                let whole = Bounds::new(corner, size(px(tile.whole as f32), room.size.height));
                let end = tile.right.min(right);
                let seen = size(px((end - tile.left) as f32), room.size.height);
                let (first, last) = (tile.left <= left, end >= right);
                let round = |is_edge| if is_edge { radius } else { px(0.) };
                let corners = Corners {
                    top_left: round(first),
                    bottom_left: round(first),
                    top_right: round(last),
                    bottom_right: round(last),
                };
                let seen = Bounds::new(corner, seen);
                let _ = window.paint_image(seen, whole, corners, tile.picture.image, 0, false);
            }
        },
    )
    .absolute()
    .size_full()
}

pub fn gone(width: f64, t: &Tokens) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .rounded(radius(width))
        .bg(t.window.opacity(0.6))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius(width))
                .bg(pattern_slash(t.destructive.opacity(0.45), 2., 7.)),
        )
}

fn badge(t: &Tokens) -> Div {
    div()
        .h(px(BADGE as f32))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .bg(t.window.opacity(0.85))
        .text_color(t.text)
        .typeset(t.type_scale.value)
        .text_size(px(10.))
}

pub fn badges(shown: &Shown, t: &Tokens) -> impl IntoElement {
    let clip = shown.clip;
    let mut room = shown.drawn.1 - shown.drawn.0.max(0.) - 2. * BESIDE_A_HANDLE;
    let mut fits = |width: f64| {
        let has_room = room >= width;
        room -= if has_room { width + 4. } else { 0. };
        has_room
    };
    let is_missing = shown.is_missing && fits(BADGE);
    let is_named = is_missing && fits(ROOM_FOR_MISSING);
    let has_speed = clip.speed_percent != Speed::NORMAL && fits(ROOM_FOR_A_SPEED);
    let has_no_cursor = clip.hide_cursor && fits(BADGE);
    div()
        .absolute()
        .top(px(5.))
        .left(px((-shown.drawn.0).max(0.) as f32 + BESIDE_A_HANDLE as f32))
        .flex()
        .gap(px(4.))
        .when(is_missing, |d| {
            let words = fl!("studio-clip-missing");
            d.child(
                badge(t)
                    .id("clip-missing")
                    .min_w(px(BADGE as f32))
                    .gap(px(3.))
                    .when(is_named, |d| d.px(px(5.)))
                    .tip(words.clone())
                    .child(
                        Icon::new(IconName::TriangleAlert)
                            .size(px(10.))
                            .text_color(t.destructive),
                    )
                    .when(is_named, |d| d.child(words)),
            )
        })
        .when(has_speed, |d| {
            d.child(badge(t).px(px(5.)).child(speed_label(clip.speed_percent)))
        })
        .when(has_no_cursor, |d| {
            let words = fl!("studio-cursor-hidden");
            d.child(
                badge(t)
                    .id("cursor-hidden")
                    .accessible(Role::Label, words.clone())
                    .w(px(BADGE as f32))
                    .tip(words)
                    .child(Icon::new(IconName::MousePointer2Off).size(px(10.))),
            )
        })
}

pub fn marks(cuts: Vec<Cut>, scale: &Scale, row: &Row, end: i64, t: &Tokens) -> Vec<AnyElement> {
    let mut before = f64::NEG_INFINITY;
    let mut marks = Vec::new();
    for cut in cuts {
        let x = scale.x(cut.frame as f64);
        let left = match cut.frame {
            0 => x + 4.,
            frame if frame == end => x - MARK - 5.,
            _ => x - MARK / 2.,
        };
        if left < before + MARK + 4. || left < -MARK || left > scale.width() {
            continue;
        }
        before = left;
        let words = fl!("studio-cut-out", length = clock(cut.removed));
        let mark = div()
            .id(("cut", cut.frame as u64))
            .accessible(Role::Label, words.clone())
            .absolute()
            .left(px(left as f32))
            .top(px((row.top + row.height - MARK - 5.) as f32))
            .size(px(MARK as f32))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(t.window.opacity(0.85))
            .text_color(t.text)
            .tip(words)
            .child(Icon::new(IconName::Scissors).size(px(10.)));
        marks.push(mark.into_any_element());
    }
    marks
}
