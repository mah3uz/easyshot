use super::Zoomed;
use crate::Item;
use crate::strings::fl;
use crate::timeline::lanes::{Lanes, View};
use crate::timeline::layout::handle;
use crate::timeline::piece::look::{self, Lane, Look, OUT_OF_VIEW, in_view};
use crate::timeline::rows::Row;
use crate::timeline::scale::Scale;
use crate::window::clock;
use es_model::studio::FrameRate;
use es_ui::components::Tip;
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::Icon;
use std::collections::BTreeSet;

const NARROWEST: f64 = 4.;
const WIDEST_FIGURE: f64 = 6.4;
const LOCK: f64 = 10.;
const BESIDE_A_HANDLE: f64 = 10.;

struct Bar<'a> {
    zoom: &'a Zoomed,
    number: usize,
    index: usize,
    edges: (f64, f64),
    drawn: (f64, f64),
}

fn amount(scale: f64) -> String {
    format!("{}", (scale * 100.).round() / 100.)
}

fn words(zoom: &Zoomed, fps: FrameRate, is_off: bool) -> String {
    let time = |frame| clock(fps.frame_start(frame));
    let first = &zoom.stretches[0].frames;
    let words = fl!(
        "studio-zoom-a11y",
        times = amount(zoom.cue.scale),
        start = time(first.start),
        end = time(first.end)
    );
    let more = zoom.stretches.len() - 1;
    let notes = [
        (more > 0).then(|| fl!("studio-zoom-more-a11y", places = more)),
        zoom.cue.locked.then(|| fl!("studio-zoom-locked-a11y")),
        is_off.then(|| fl!("studio-zoom-off-a11y")),
    ];
    let all = [Some(words)].into_iter().chain(notes).flatten();
    all.collect::<Vec<_>>().join(", ")
}

fn bars<'a>(zooms: &'a [Zoomed], scale: &Scale) -> Vec<Bar<'a>> {
    let mut bars: Vec<Bar> = Vec::new();
    for (number, zoom) in zooms.iter().enumerate() {
        for (index, stretch) in zoom.stretches.iter().enumerate() {
            let x = |frame: i64| scale.x(frame as f64);
            let edges = (x(stretch.frames.start), x(stretch.frames.end));
            bars.push(Bar {
                zoom,
                number,
                index,
                edges,
                drawn: (edges.0, (edges.1 - 1.).max(edges.0 + NARROWEST)),
            });
        }
    }
    bars.sort_by(|a, b| a.edges.0.total_cmp(&b.edges.0));
    for i in 1..bars.len() {
        let next = bars[i].edges.0;
        let (left, right) = &mut bars[i - 1].drawn;
        *right = right.min(next - 1.).max(*left + 1.);
    }
    bars.retain(|bar| bar.drawn.1 > 0. && bar.drawn.0 < scale.width());
    for bar in &mut bars {
        bar.drawn = in_view(bar.drawn, scale);
    }
    bars
}

fn link(zoom: &Zoomed, scale: &Scale, is_selected: bool, t: &Tokens) -> Option<AnyElement> {
    let (first, last) = (zoom.stretches.first()?, zoom.stretches.last()?);
    let left = scale.x(first.frames.end as f64).max(-OUT_OF_VIEW);
    let right = scale.x(last.frames.start as f64);
    let right = right.min(scale.width() + OUT_OF_VIEW);
    let colour = if is_selected {
        t.accent
    } else {
        t.text_tertiary
    };
    (zoom.stretches.len() > 1 && right > left).then(|| {
        div()
            .absolute()
            .left(px(left as f32))
            .w(px((right - left) as f32))
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .child(div().w_full().h(px(1.)).bg(colour))
            .into_any_element()
    })
}

struct Facts {
    amount: Option<String>,
    has_lock: bool,
    is_all: bool,
    left: f64,
}

fn facts(bar: &Bar, has_edges: bool) -> Facts {
    let beside = if has_edges { BESIDE_A_HANDLE } else { 6. };
    let (left, right) = bar.drawn;
    let out_of_view = (-left).max(0.);
    let mut room = right - left - out_of_view - 2. * beside;
    let mut fits = |width: f64| {
        let has_room = room >= width;
        room -= if has_room { width + 4. } else { 0. };
        has_room
    };
    let cue = &bar.zoom.cue;
    let has_lock = cue.locked && fits(LOCK);
    let amount = fl!("studio-speed", times = amount(cue.scale));
    let amount = Some(amount).filter(|a| fits(a.chars().count() as f64 * WIDEST_FIGURE));
    Facts {
        is_all: amount.is_some() && has_lock == cue.locked,
        amount,
        has_lock,
        left: out_of_view + beside,
    }
}

fn shown_facts(facts: Facts, t: &Tokens) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(facts.left as f32))
        .flex()
        .items_center()
        .gap(px(4.))
        .text_color(t.text)
        .typeset(t.type_scale.value)
        .text_size(px(11.))
        .children(facts.amount)
        .when(facts.has_lock, |d| {
            d.child(
                div()
                    .id("zoom-locked")
                    .tip(fl!("studio-zoom-locked"))
                    .text_color(t.text_secondary)
                    .child(Icon::new(IconName::Lock).size(px(LOCK as f32))),
            )
        })
}

pub fn lane(lanes: &Lanes, view: &View, row: &Row, cx: &App) -> Lane {
    let (fps, t) = (lanes.map.fps(), &view.t);
    let zooms = view.timeline.read(cx).zooms_now();
    let is_selected = |zoom: &Zoomed| view.selection.contains(&Item::Zoom(zoom.cue.id));
    let links = zooms.iter();
    let links = links.filter_map(|zoom| link(zoom, &view.scale, is_selected(zoom), t));
    let mut before = BTreeSet::new();
    let bars = bars(&zooms, &view.scale).into_iter().map(|bar| {
        let is_first = before.insert(bar.zoom.cue.id);
        let stretch = &bar.zoom.stretches[bar.index];
        let mut handles = view.handles();
        handles.retain(|edge| bar.zoom.has_edge(stretch, *edge));
        let has_handles = !handles.is_empty() && handle(bar.edges.1 - bar.edges.0) > 0.;
        let facts = facts(&bar, has_handles);
        let words = words(bar.zoom, fps, row.is_off);
        let at = (Item::Zoom(bar.zoom.cue.id), bar.index);
        let look = Look {
            tip: (!facts.is_all).then(|| words.clone()),
            words: is_first.then_some(words),
            in_set: is_first.then_some((bar.number + 1, zooms.len())),
            handles,
            above: is_first.then(|| shown_facts(facts, t).into_any_element()),
            ..Look::new(at, bar.edges, bar.drawn, view)
        };
        look.draw(row, view)
    });
    let bars: Vec<_> = bars.collect();
    let [menu, click] = [(); 2].map(|()| view.timeline.downgrade());
    look::lane(row, "zooms", fl!("studio-zooms-a11y"))
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            cx.stop_propagation();
            let _ = menu.update(cx, |timeline, cx| {
                timeline.open_zoom_lane_menu(event, window, cx);
            });
        })
        .on_click(move |event, window, cx| {
            if event.click_count() != 2 {
                return;
            }
            cx.stop_propagation();
            let _ = click.update(cx, |timeline, cx| {
                timeline.add_zoom_at(event, window, cx);
            });
        })
        .children(links)
        .children(bars)
}
