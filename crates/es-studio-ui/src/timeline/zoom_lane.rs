use super::Timeline;
use super::gesture::Grip;
use super::layout::{self, grip};
use super::pieces::{handles, over, radius};
use super::rows::Row;
use super::scale::Scale;
use super::trim::Edge;
use super::zooms::Zoomed;
use crate::Item;
use crate::keys::ZOOMS;
use crate::strings::fl;
use crate::window::clock;
use es_model::studio::{FrameRate, ZoomId};
use es_ui::a11y::{Accessible, Role};
use es_ui::components::Tip;
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Div, FocusHandle, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, WeakEntity, div,
    prelude::FluentBuilder, px,
};
use gpui_component::Icon;
use std::collections::BTreeSet;

const OUT_OF_VIEW: f64 = 16.;
const NARROWEST: f64 = 4.;
const WIDEST_FIGURE: f64 = 6.4;
const LOCK: f64 = 10.;
const BESIDE_A_HANDLE: f64 = 10.;

pub struct Shown<'a> {
    pub timeline: &'a WeakEntity<Timeline>,
    pub zooms: &'a [Zoomed],
    pub selection: &'a BTreeSet<Item>,
    pub scale: &'a Scale,
    pub fps: FrameRate,
    pub stop: Option<ZoomId>,
    pub focus: &'a FocusHandle,
    pub has_ring: bool,
    pub has_handles: bool,
}

struct Bar<'a> {
    zoom: &'a Zoomed,
    number: usize,
    index: usize,
    left: f64,
    right: f64,
    edges: (f64, f64),
}

impl Bar<'_> {
    fn width(&self) -> f64 {
        self.right - self.left
    }
}

pub fn amount(scale: f64) -> String {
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
                left: edges.0,
                right: (edges.1 - 1.).max(edges.0 + NARROWEST),
                edges,
            });
        }
    }
    bars.sort_by(|a, b| a.left.total_cmp(&b.left));
    for i in 1..bars.len() {
        let next = bars[i].left;
        let bar = &mut bars[i - 1];
        bar.right = bar.right.min(next - 1.).max(bar.left + 1.);
    }
    bars.retain(|bar| bar.right > 0. && bar.left < scale.width());
    for bar in &mut bars {
        bar.left = bar.left.max(-OUT_OF_VIEW);
        bar.right = bar.right.min(scale.width() + OUT_OF_VIEW);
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
    let out_of_view = (-bar.left).max(0.);
    let mut room = bar.width() - out_of_view - 2. * beside;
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

pub fn lane(lane: Div, row: &Row, shown: &Shown, t: &Tokens) -> Stateful<Div> {
    let is_selected = |zoom: &Zoomed| shown.selection.contains(&Item::Zoom(zoom.cue.id));
    let links = shown.zooms.iter();
    let links = links.filter_map(|zoom| link(zoom, shown.scale, is_selected(zoom), t));
    let bars = bars(shown.zooms, shown.scale);
    let mut before = BTreeSet::new();
    let bars = bars.iter().map(|bar| {
        let id = bar.zoom.cue.id;
        let is_first = before.insert(id);
        let is_stop = is_first && Some(id) == shown.stop;
        let is_selected = is_selected(bar.zoom);
        let stretch = &bar.zoom.stretches[bar.index];
        let edges = [Edge::Start, Edge::End].into_iter();
        let edges = edges.filter(|edge| bar.zoom.has_edge(stretch, *edge));
        let edges: Vec<Edge> = edges.filter(|_| shown.has_handles).collect();
        let real = bar.edges.1 - bar.edges.0;
        let has_edges = !edges.is_empty() && layout::handle(real) > 0.;
        let facts = facts(bar, has_edges);
        let words = words(bar.zoom, shown.fps, row.is_off);
        let [press, menu, click] = [(); 3].map(|()| shown.timeline.clone());
        let (index, places, held) = (bar.index, bar.edges, edges.clone());
        div()
            .id(SharedString::from(format!("{id}-{index}")))
            .group("clip")
            .absolute()
            .left(px(bar.left as f32))
            .w(px(bar.width() as f32))
            .h(px(row.height as f32))
            .rounded(radius(bar.width()))
            .overflow_hidden()
            .bg(t.fill)
            .when(!facts.is_all, |d| d.tip(words.clone()))
            .when(is_first, |d| {
                d.accessible(Role::ListBoxOption, words)
                    .aria_selected(is_selected)
                    .aria_position_in_set(bar.number + 1)
                    .aria_size_of_set(shown.zooms.len())
            })
            .when(is_stop, |d| d.key_context(ZOOMS).track_focus(shown.focus))
            .child(over(bar.width(), is_selected, is_stop && shown.has_ring, t))
            .when(is_first, |d| d.child(shown_facts(facts, t)))
            .children(handles(real, is_selected, &edges, t.hover_fill, t))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let _ = press.update(cx, |timeline, cx| {
                    let x = event.position.x;
                    let edge = grip(places, timeline.across(x));
                    let edge = edge.filter(|edge| held.contains(edge));
                    let grip = edge.map_or(Grip::Body, Grip::Edge);
                    timeline.press_zoom(id, index, grip, x, window, cx);
                });
            })
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                let _ = menu.update(cx, |timeline, cx| {
                    timeline.open_zoom_menu(id, index, Some(event.position), window, cx);
                });
            })
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                let _ = click.update(cx, |timeline, cx| {
                    timeline.click_zoom(id, index, event, window, cx);
                });
            })
    });
    let bars: Vec<_> = bars.collect();
    let (menu, click) = (shown.timeline.clone(), shown.timeline.clone());
    lane.id("zooms")
        .accessible(Role::ListBox, fl!("studio-zooms-a11y"))
        .when(row.is_off, |d| d.opacity(0.4))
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
