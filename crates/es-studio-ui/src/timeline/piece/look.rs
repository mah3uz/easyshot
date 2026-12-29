use super::bar::{Edge, Grip};
use crate::keys::{PIECES, PIECES_ALONG};
use crate::strings::fl;
use crate::timeline::kinds::{At, PieceKind};
use crate::timeline::lanes::View;
use crate::timeline::layout::{self, grip};
use crate::timeline::rows::Row;
use crate::timeline::scale::Scale;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::Tip;
use es_ui::icons::IconName;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, CursorStyle, Div, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled, div,
    pattern_slash, prelude::FluentBuilder, px, relative,
};
use gpui_component::Icon;

pub const RADIUS: Pixels = px(6.);
pub const BADGE: f64 = 16.;
pub const BESIDE_A_HANDLE: f32 = 11.;
pub const ROOM_FOR_MISSING: f64 = 60.;
/// How far a piece is laid out past the edge of the view, so that its own edge is not seen there.
pub const OUT_OF_VIEW: f64 = 16.;

pub type Lane = Stateful<Div>;

/// One piece in one of its places. Its kind draws inside the outline, `under` it or `above` it.
pub struct Look {
    pub at: At,
    pub edges: (f64, f64),
    pub drawn: (f64, f64),
    /// Only the first place of a piece has words, and the keyboard goes there.
    pub words: Option<String>,
    pub in_set: Option<(usize, usize)>,
    pub tip: Option<String>,
    pub is_with_a_selected: bool,
    pub is_lifted: bool,
    pub fill: Hsla,
    pub handles: Vec<Edge>,
    pub handle_fill: Hsla,
    pub under: Vec<AnyElement>,
    pub above: Option<AnyElement>,
}

pub fn radius(width: f64) -> Pixels {
    RADIUS.min(px(width as f32 / 3.))
}

pub fn in_view((left, right): (f64, f64), scale: &Scale) -> (f64, f64) {
    let left = left.max(-OUT_OF_VIEW);
    let right = right.min(scale.width() + OUT_OF_VIEW);
    (left, right.max(left + 1.))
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

pub fn badge(t: &Tokens) -> Div {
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

pub fn missing_badge(is_named: bool, t: &Tokens) -> impl IntoElement {
    let words = fl!("studio-clip-missing");
    badge(t)
        .id("missing")
        .min_w(px(BADGE as f32))
        .gap(px(3.))
        .when(is_named, |d| d.px(px(5.)))
        .tip(words.clone())
        .child(
            Icon::new(IconName::TriangleAlert)
                .size(px(10.))
                .text_color(t.destructive),
        )
        .when(is_named, |d| d.child(words))
}

pub fn missing((left, right): (f64, f64), t: &Tokens) -> Option<AnyElement> {
    let room = right - left.max(0.) - 2. * f64::from(BESIDE_A_HANDLE);
    (room >= BADGE).then(|| {
        div()
            .absolute()
            .left(px((-left).max(0.) as f32 + BESIDE_A_HANDLE))
            .top(px(5.))
            .child(missing_badge(room >= BADGE + ROOM_FOR_MISSING, t))
            .into_any_element()
    })
}

/// Over what comes after the end of the video.
pub fn past_the_end(
    end: f64,
    (left, right): (f64, f64),
    t: &Tokens,
) -> Option<impl IntoElement + use<>> {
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

/// What is drawn of a piece that touches the next one, with a gap between them.
pub fn drawn((left, right): (f64, f64), narrowest: f64, scale: &Scale) -> (f64, f64) {
    let gap = if right - left > 4. { 1. } else { 0.5 };
    in_view((left, (right - gap).max(left + narrowest)), scale)
}

pub fn lane(row: &Row, id: impl Into<SharedString>, words: String) -> Lane {
    div()
        .id(id.into())
        .accessible(Role::ListBox, words)
        .absolute()
        .left_0()
        .right_0()
        .top(px(row.top as f32))
        .h(px(row.height as f32))
        .when(row.is_off, |d| d.opacity(0.4))
}

fn over(width: f64, is_selected: bool, is_focused: bool, t: &Tokens) -> Div {
    let hover = t.hover_fill;
    let edge = if width > 6. { px(2.) } else { px(1.) };
    div()
        .absolute()
        .inset_0()
        .rounded(radius(width))
        .group_hover("clip", move |s| s.bg(hover))
        .when(is_selected, |d| {
            d.border(edge)
                .border_color(t.accent)
                .bg(t.accent.opacity(0.22))
        })
        .when(is_focused, |d| {
            d.child(
                div()
                    .absolute()
                    .inset(if is_selected { px(2.) } else { px(0.) })
                    .rounded(RADIUS - px(2.))
                    .border(t.metrics.focus_ring)
                    .border_color(t.text),
            )
        })
}

fn handles(
    width: f64,
    is_selected: bool,
    edges: &[Edge],
    at_rest: Hsla,
    t: &Tokens,
) -> Vec<impl IntoElement + use<>> {
    let wide = layout::handle(width);
    if wide == 0. {
        return Vec::new();
    }
    let (fill, mark) = if is_selected {
        (t.accent, t.on_accent)
    } else {
        (at_rest, t.text)
    };
    let radius = radius(width);
    edges
        .iter()
        .map(|edge| {
            let is_start = *edge == Edge::Start;
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(wide as f32))
                .map(|d| if is_start { d.left_0() } else { d.right_0() })
                .flex()
                .items_center()
                .justify_center()
                .cursor(CursorStyle::ResizeLeftRight)
                .when(!is_selected, |d| {
                    d.opacity(0.).group_hover("clip", |s| s.opacity(1.))
                })
                .bg(fill)
                .map(|d| {
                    if is_start {
                        d.rounded_l(radius)
                    } else {
                        d.rounded_r(radius)
                    }
                })
                .child(
                    div()
                        .w(px(2.))
                        .h(px(16.))
                        .max_h(relative(0.5))
                        .rounded_full()
                        .bg(mark),
                )
        })
        .collect()
}

impl Look {
    pub fn new(at: At, edges: (f64, f64), drawn: (f64, f64), view: &View) -> Look {
        Look {
            at,
            edges,
            drawn,
            words: None,
            in_set: None,
            tip: None,
            is_with_a_selected: false,
            is_lifted: false,
            fill: view.t.fill,
            handles: view.handles(),
            handle_fill: view.t.hover_fill,
            under: Vec::new(),
            above: None,
        }
    }

    pub fn draw(self, row: &Row, view: &View) -> Stateful<Div> {
        let (t, at, edges) = (&view.t, self.at, self.edges);
        let ((item, place), held) = (at, self.handles.clone());
        let width = self.drawn.1 - self.drawn.0;
        let is_chosen = view.selection.contains(&item);
        let is_selected = is_chosen || self.is_with_a_selected;
        let kind = PieceKind::of(item);
        let stop = kind.map(|kind| &view.stops[kind as usize]);
        let stop = stop.filter(|s| s.item == Some(item) && self.words.is_some());
        let has_ring = stop.is_some_and(|stop| stop.has_ring);
        let [press, menu, click] = [(); 3].map(|()| view.timeline.downgrade());
        div()
            .id(SharedString::from(format!("{:?}-{}", item, place)))
            .group("clip")
            .absolute()
            .left(px(self.drawn.0 as f32))
            .w(px(width as f32))
            .h(px(row.height as f32))
            .rounded(radius(width))
            .overflow_hidden()
            .bg(self.fill)
            .when(self.is_lifted, |d| d.top(px(-4.)).opacity(0.95).shadow_lg())
            .when_some(self.words, |d, words| {
                d.accessible(Role::ListBoxOption, words)
                    .aria_selected(is_selected)
            })
            .when_some(self.in_set, |d, (number, all)| {
                d.aria_position_in_set(number).aria_size_of_set(all)
            })
            .when_some(self.tip, |d, tip| d.tip(tip))
            .when_some(stop, |d, stop| {
                let context = match view.arrows_go_along {
                    true => PIECES_ALONG,
                    false => PIECES,
                };
                d.key_context(context).track_focus(&stop.focus)
            })
            .children(self.under)
            .child(over(width, is_selected, has_ring, t))
            .children(self.above)
            .children(handles(
                edges.1 - edges.0,
                is_chosen,
                &self.handles,
                self.handle_fill,
                t,
            ))
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let _ = press.update(cx, |timeline, cx| {
                    let x = event.position.x;
                    let edge = grip(edges, timeline.across(x));
                    let edge = edge.filter(|edge| held.contains(edge));
                    let grip = edge.map_or(Grip::Body, Grip::Edge);
                    timeline.press_piece(at, grip, x, window, cx);
                });
            })
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                let pointer = (event.position, event.modifiers);
                let _ = menu.update(cx, |timeline, cx| {
                    timeline.open_piece_menu(at, Some(pointer), window, cx);
                });
            })
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                let _ = click.update(cx, |timeline, cx| {
                    timeline.click_piece(at, event, window, cx);
                });
            })
    }
}
