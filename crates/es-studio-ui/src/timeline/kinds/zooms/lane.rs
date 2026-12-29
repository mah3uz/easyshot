use super::Zoomed;
use crate::strings::fl;
use crate::timeline::kinds::bars::{self, Facts, GAP, WIDEST_FIGURE};
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::piece::look::{self, Lane};
use crate::timeline::rows::Row;
use crate::window::clock;
use es_model::studio::FrameRate;
use es_ui::components::Tip;
use es_ui::icons::IconName;
use es_ui::tokens::Tokens;
use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div,
    px,
};
use gpui_component::Icon;

const LOCK: f64 = 10.;

fn amount(scale: f64) -> String {
    format!("{}", (scale * 100.).round() / 100.)
}

fn words(zoom: &Zoomed, fps: FrameRate, is_off: bool) -> String {
    let time = |frame| clock(fps.frame_start(frame));
    let first = &zoom.stretches[0].frames;
    let words = fl!(
        "studio-zoom-a11y",
        times = amount(zoom.what.scale),
        start = time(first.start),
        end = time(first.end)
    );
    let more = zoom.stretches.len() - 1;
    let notes = [
        (more > 0).then(|| fl!("studio-more-places-a11y", places = more)),
        zoom.what.locked.then(|| fl!("studio-zoom-locked-a11y")),
        is_off.then(|| fl!("studio-zoom-off-a11y")),
    ];
    let all = [Some(words)].into_iter().chain(notes).flatten();
    all.collect::<Vec<_>>().join(", ")
}

fn facts(zoom: &Zoomed, mut room: f64, t: &Tokens) -> Facts {
    let mut fits = |width: f64| {
        let has_room = room >= width;
        room -= if has_room { width + GAP } else { 0. };
        has_room
    };
    let cue = &zoom.what;
    let has_lock = cue.locked && fits(LOCK);
    let amount = fl!("studio-speed", times = amount(cue.scale));
    let amount = Some(amount).filter(|a| fits(a.chars().count() as f64 * WIDEST_FIGURE));
    let is_all = amount.is_some() && has_lock == cue.locked;
    let lock = has_lock.then(|| {
        div()
            .id("zoom-locked")
            .tip(fl!("studio-zoom-locked"))
            .text_color(t.text_secondary)
            .child(Icon::new(IconName::Lock).size(px(LOCK as f32)))
            .into_any_element()
    });
    let amount = amount.map(IntoElement::into_any_element);
    Facts {
        shown: amount.into_iter().chain(lock).collect(),
        is_all,
    }
}

pub fn lane(lanes: &Lanes, view: &View, row: &Row, cx: &App) -> Lane {
    let (fps, t) = (lanes.map.fps(), &view.t);
    let timeline = view.timeline.read(cx);
    let zooms = timeline.zooms_now();
    let dragged = timeline.dragging().map(|d| d.item);
    let bars = bars::draw(
        &zooms,
        dragged,
        (row, view),
        |zoom| words(zoom, fps, row.is_off),
        |zoom, room| facts(zoom, room, t),
    );
    let click = view.timeline.downgrade();
    look::lane(row, "zooms", fl!("studio-zooms-a11y"))
        .on_click(move |event, window, cx| {
            if event.click_count() != 2 {
                return;
            }
            cx.stop_propagation();
            let _ = click.update(cx, |timeline, cx| {
                timeline.add_zoom_at(event, window, cx);
            });
        })
        .children(bars)
}
