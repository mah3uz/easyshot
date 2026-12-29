use super::{icon, name};
use crate::strings::fl;
use crate::timeline::kinds::bars::{self, Facts, GAP, WIDEST_FIGURE};
use crate::timeline::kinds::spanned::Spanned;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::piece::look::{self, Lane};
use crate::timeline::rows::{Kind, Row};
use crate::window::clock;
use es_model::studio::{FrameRate, Mask};
use es_ui::tokens::Tokens;
use gpui::{App, IntoElement, ParentElement, Styled, div, px};
use gpui_component::Icon;

const ICON: f64 = 12.;
const LEAST_NAME: f64 = 20.;

fn words(mask: &Spanned<Mask>, fps: FrameRate) -> String {
    let time = |frame| clock(fps.frame_start(frame));
    let first = &mask.stretches[0].frames;
    let words = fl!(
        "studio-mask-a11y",
        name = name(mask.what.effect),
        start = time(first.start),
        end = time(first.end)
    );
    match mask.stretches.len() - 1 {
        0 => words,
        more => format!("{words}, {}", fl!("studio-more-places-a11y", places = more)),
    }
}

fn facts(mask: &Mask, room: f64, t: &Tokens) -> Facts {
    let name = name(mask.effect);
    let icon = (room >= ICON).then(|| {
        Icon::new(icon(mask.effect))
            .size(px(ICON as f32))
            .flex_none()
            .text_color(t.text_secondary)
            .into_any_element()
    });
    let room = room - ICON - GAP;
    let is_all = room >= name.chars().count() as f64 * WIDEST_FIGURE;
    let name = (room >= LEAST_NAME).then(|| {
        let name = div().max_w(px(room as f32)).truncate().child(name);
        name.into_any_element()
    });
    Facts {
        shown: icon.into_iter().chain(name).collect(),
        is_all,
    }
}

pub fn lane(lanes: &Lanes, view: &View, row: &Row, cx: &App) -> Lane {
    let timeline = view.timeline.read(cx);
    let mine = timeline.masks.iter();
    let mine = mine.filter(|mask| Kind::Masks(mask.level) == row.kind);
    let mut masks: Vec<Spanned<Mask>> = mine.map(|mask| mask.on.clone()).collect();
    let dragging = timeline.dragging();
    if let Some(dragging) = dragging
        && let Some(mask) = masks.iter_mut().find(|m| m.item == dragging.item)
    {
        mask.follow(dragging, &timeline.map, &[]);
    }
    let bars = bars::draw(
        &masks,
        dragging.map(|d| d.item),
        (row, view),
        |mask| words(mask, lanes.map.fps()),
        |mask, room| facts(&mask.what, room, &view.t),
    );
    look::lane(row, format!("masks-{:?}", row.kind), row.name.clone()).children(bars)
}
