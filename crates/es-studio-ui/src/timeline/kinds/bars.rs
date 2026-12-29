use super::spanned::Spanned;
use crate::Item;
use crate::timeline::lanes::View;
use crate::timeline::layout::handle;
use crate::timeline::piece::look::{Look, OUT_OF_VIEW, in_view};
use crate::timeline::rows::Row;
use crate::timeline::scale::Scale;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{AnyElement, Div, IntoElement, ParentElement, SharedString, Styled, div, px};
use std::collections::BTreeSet;

pub const WIDEST_FIGURE: f64 = 6.4;
pub const GAP: f64 = 4.;
const NARROWEST: f64 = 4.;
const BESIDE_A_HANDLE: f64 = 10.;
const LEAST_NAME: f64 = 20.;

struct Bar<'a, T> {
    of: &'a Spanned<T>,
    number: usize,
    index: usize,
    edges: (f64, f64),
    drawn: (f64, f64),
}

pub struct Facts {
    pub shown: Vec<AnyElement>,
    pub is_all: bool,
}

fn bars<'a, T>(all: &'a [Spanned<T>], dragged: Option<Item>, scale: &Scale) -> Vec<Bar<'a, T>> {
    let mut bars: Vec<Bar<T>> = Vec::new();
    for (number, of) in all.iter().enumerate() {
        for (index, stretch) in of.stretches.iter().enumerate() {
            let x = |frame: i64| scale.x(frame as f64);
            let edges = (x(stretch.frames.start), x(stretch.frames.end));
            bars.push(Bar {
                of,
                number,
                index,
                edges,
                drawn: (edges.0, (edges.1 - 1.).max(edges.0 + NARROWEST)),
            });
        }
    }
    // The dragged one comes last, so that it lies over any that it crosses.
    bars.sort_by(|a, b| {
        let is_dragged = |bar: &Bar<T>| Some(bar.of.item) == dragged;
        let by_place = a.edges.0.total_cmp(&b.edges.0);
        is_dragged(a).cmp(&is_dragged(b)).then(by_place)
    });
    for i in 1..bars.len() {
        let next = bars[i].edges.0;
        let bar = &mut bars[i - 1];
        if bar.edges.1 <= next {
            bar.drawn.1 = bar.drawn.1.min(next - 1.).max(bar.drawn.0 + 1.);
        }
    }
    bars.retain(|bar| bar.drawn.1 > 0. && bar.drawn.0 < scale.width());
    for bar in &mut bars {
        bar.drawn = in_view(bar.drawn, scale);
    }
    bars
}

fn link<T>(of: &Spanned<T>, scale: &Scale, is_selected: bool, t: &Tokens) -> Option<AnyElement> {
    let (first, last) = (of.stretches.first()?, of.stretches.last()?);
    let left = scale.x(first.frames.end as f64).max(-OUT_OF_VIEW);
    let right = scale.x(last.frames.start as f64);
    let right = right.min(scale.width() + OUT_OF_VIEW);
    let colour = if is_selected {
        t.accent
    } else {
        t.text_tertiary
    };
    (of.stretches.len() > 1 && right > left).then(|| {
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

pub fn room((left, right): (f64, f64), beside: f64) -> f64 {
    right - left.max(0.) - 2. * beside
}

pub fn name(name: impl Into<SharedString>, room: f64) -> Option<AnyElement> {
    (room >= LEAST_NAME).then(|| {
        let name = div().max_w(px(room as f32)).truncate().child(name.into());
        name.into_any_element()
    })
}

pub fn inside((left, _): (f64, f64), beside: f64, t: &Tokens) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(((-left).max(0.) + beside) as f32))
        .flex()
        .items_center()
        .gap(px(GAP as f32))
        .text_color(t.text)
        .typeset(t.type_scale.value)
        .text_size(px(11.))
}

pub fn draw<T>(
    all: &[Spanned<T>],
    dragged: Option<Item>,
    (row, view): (&Row, &View),
    words: impl Fn(&Spanned<T>) -> String,
    facts: impl Fn(&Spanned<T>, f64) -> Facts,
) -> Vec<AnyElement> {
    let t = &view.t;
    let is_selected = |of: &Spanned<T>| view.selection.contains(&of.item);
    let links = all
        .iter()
        .filter_map(|of| link(of, &view.scale, is_selected(of), t));
    let mut before = BTreeSet::new();
    let bars = bars(all, dragged, &view.scale).into_iter().map(|bar| {
        let is_first = before.insert(bar.of.item);
        let stretch = &bar.of.stretches[bar.index];
        let mut handles = view.handles();
        handles.retain(|edge| bar.of.has_edge(stretch, *edge));
        let has_handles = !handles.is_empty() && handle(bar.edges.1 - bar.edges.0) > 0.;
        let beside = if has_handles { BESIDE_A_HANDLE } else { 6. };
        let facts = facts(bar.of, room(bar.drawn, beside));
        let shown = inside(bar.drawn, beside, t).children(facts.shown);
        let words = words(bar.of);
        let look = Look {
            tip: (!facts.is_all).then(|| words.clone()),
            words: is_first.then_some(words),
            in_set: is_first.then_some((bar.number + 1, all.len())),
            handles,
            above: is_first.then(|| shown.into_any_element()),
            ..Look::new((bar.of.item, bar.index), bar.edges, bar.drawn, view)
        };
        look.draw(row, view).into_any_element()
    });
    links.chain(bars).collect()
}
