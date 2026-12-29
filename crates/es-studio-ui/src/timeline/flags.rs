use super::Timeline;
use super::points::{Flag, Points};
use super::rows::{RULER, TICKS};
use super::scale::Scale;
use super::slide::Mark;
use crate::keys::{MARKERS, MARKERS_ALONG};
use crate::strings::fl;
use crate::window::clock;
use es_model::studio::FrameRate;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::Tip;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Bounds, CursorStyle, FocusHandle, Hsla, InteractiveElement, IntoElement,
    MouseButton, ParentElement, PathBuilder, StatefulInteractiveElement, Styled, WeakEntity,
    canvas, div, fill, point, prelude::FluentBuilder, px, size,
};

const HANDLE: f64 = 9.;
const POLE: f64 = 1.5;
const CLOTH: f64 = 9.;
const NAME_FROM: f64 = 14.;
const NARROWEST_NAME: f64 = 22.;
const WIDEST_NAME: f64 = 160.;
const APART: f64 = 3.;
const NARROWEST: f64 = 3.;

pub fn covers(handle: f64, from: f64, to: f64) -> bool {
    handle < to && handle + HANDLE > from
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    x: f64,
    width: f64,
    has_name: bool,
}

fn place(x: f64, next: Option<f64>, end: f64, is_named: bool) -> Place {
    let room = next.map_or(end, |next| next - APART).min(end) - x;
    let has_name = is_named && room >= NAME_FROM + NARROWEST_NAME;
    let width = if has_name {
        room.min(NAME_FROM + WIDEST_NAME)
    } else {
        next.map_or(NAME_FROM, |next| next - x)
            .clamp(NARROWEST, NAME_FROM)
    };
    Place { x, width, has_name }
}

fn places(flags: &[Flag], scale: &Scale) -> Vec<Place> {
    let x = |flag: &Flag| scale.x(flag.frame as f64);
    let nexts = flags.iter().skip(1).map(|f| Some(x(f))).chain([None]);
    let ends = flags.iter().zip(nexts);
    ends.map(|(flag, next)| place(x(flag), next, scale.width(), !flag.name.is_empty()))
        .collect()
}

fn cloth(colour: Hsla) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| {},
        move |room, (), window, _| {
            let at = |x: f64, y: f64| room.origin + point(px(x as f32), px(y as f32));
            let pole = Bounds::new(at(0., 0.), size(px(POLE as f32), room.size.height));
            window.paint_quad(fill(pole, colour));
            let mut path = PathBuilder::fill();
            path.move_to(at(POLE, 1.));
            path.line_to(at(POLE + CLOTH, 1.));
            path.line_to(at(POLE + CLOTH - 3., 5.));
            path.line_to(at(POLE + CLOTH, 9.));
            path.line_to(at(POLE, 9.));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
}

pub struct Shown<'a> {
    pub timeline: &'a WeakEntity<Timeline>,
    pub points: &'a Points,
    pub scale: &'a Scale,
    pub fps: FrameRate,
    pub stop: Option<&'a Flag>,
    pub focus: &'a FocusHandle,
    pub is_focused: bool,
    pub has_ring: bool,
    pub arrows_go_along: bool,
    pub can_edit: bool,
}

/// The chosen one comes last and apart, so that it can stay bright outside the part to export.
pub fn flags(shown: &Shown, t: &Tokens) -> (Vec<AnyElement>, Vec<AnyElement>) {
    let all = &shown.points.flags;
    let placed = all.iter().zip(places(all, shown.scale)).enumerate();
    let in_view =
        |place: &Place| place.x > -NAME_FROM - WIDEST_NAME && place.x < shown.scale.width();
    let is_chosen = |flag: &Flag| Some(flag) == shown.stop && shown.is_focused;
    let (chosen, others): (Vec<_>, Vec<_>) = placed
        .filter(|(_, (_, place))| in_view(place))
        .partition(|(_, (flag, _))| is_chosen(flag));
    let draw = |all: Vec<(usize, (&Flag, Place))>| {
        all.into_iter()
            .map(|(i, (flag, place))| {
                let at = clock(shown.fps.frame_start(flag.frame));
                let words = if flag.name.is_empty() {
                    fl!("studio-marker-unnamed", at = at)
                } else {
                    fl!("studio-marker-a11y", name = flag.name.clone(), at = at)
                };
                let is_stop = Some(flag) == shown.stop;
                let is_chosen = is_chosen(flag);
                let colour = if is_chosen { t.accent } else { t.text };
                let hover = t.hover_fill;
                let mark = Mark::Marker(flag.id, flag.clip);
                let [press, menu, click] = [(); 3].map(|()| shown.timeline.clone());
                let (right_clicked, clicked) = (flag.clone(), flag.clone());
                div()
                    .id(("flag", i))
                    .accessible(Role::Button, words.clone())
                    .absolute()
                    .left(px((place.x - POLE / 2.) as f32))
                    .top(px(TICKS as f32 + 1.))
                    .flex()
                    .items_center()
                    .map(|d| {
                        let width = px(place.width as f32);
                        if place.has_name {
                            d.max_w(width)
                        } else {
                            d.w(width)
                        }
                    })
                    .h(px((RULER - TICKS) as f32 - 2.))
                    .rounded_r(px(3.))
                    .overflow_hidden()
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |s| s.bg(hover))
                    .when(is_stop, |d| {
                        let context = match shown.arrows_go_along {
                            true => MARKERS_ALONG,
                            false => MARKERS,
                        };
                        d.key_context(context).track_focus(shown.focus)
                    })
                    .when(is_chosen, |d| d.bg(t.accent_tint))
                    .when(is_chosen && shown.has_ring, |d| {
                        d.border(px(1.)).border_color(t.text)
                    })
                    .tip(words)
                    .child(cloth(colour).absolute().inset_0().size_full())
                    .when(place.has_name, |d| {
                        d.child(
                            div()
                                .flex()
                                .min_w_0()
                                .pl(px(NAME_FROM as f32))
                                .pr(px(4.))
                                .typeset(t.type_scale.label)
                                .text_size(px(10.))
                                .text_color(t.text)
                                .child(div().min_w_0().truncate().child(flag.name.clone())),
                        )
                    })
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        cx.stop_propagation();
                        let _ = press.update(cx, |timeline, cx| {
                            timeline.press_mark(mark, event.position.x, window, cx);
                        });
                    })
                    .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                        cx.stop_propagation();
                        let _ = menu.update(cx, |timeline, cx| {
                            timeline.open_flag_menu(
                                &right_clicked,
                                Some(event.position),
                                window,
                                cx,
                            );
                        });
                    })
                    .on_click(move |event, window, cx| {
                        cx.stop_propagation();
                        let _ = click.update(cx, |timeline, cx| {
                            timeline.click_flag(&clicked, event, window, cx);
                        });
                    })
                    .into_any_element()
            })
            .collect()
    };
    (draw(others), draw(chosen))
}

pub fn outside(shown: &Shown, t: &Tokens) -> Option<AnyElement> {
    let range = shown.points.range.clone()?;
    let x = |frame: i64| px(shown.scale.x(frame as f64) as f32);
    let (start, end) = (x(range.start), x(range.end));
    let (veil, line) = (t.window.opacity(0.68), t.text);
    let layer = canvas(
        |_, _, _| {},
        move |room, (), window, _| {
            let across = |from: gpui::Pixels, to: gpui::Pixels, tall: gpui::Pixels| {
                let from = from.clamp(px(0.), room.size.width);
                let to = to.clamp(from, room.size.width);
                let corner = room.origin + point(from, px(0.));
                Bounds::new(corner, size(to - from, tall))
            };
            let tall = room.size.height;
            window.paint_quad(fill(across(px(0.), start, tall), veil));
            window.paint_quad(fill(across(end, room.size.width, tall), veil));
            window.paint_quad(fill(across(start, end, px(2.)), line));
        },
    );
    Some(layer.absolute().inset_0().size_full().into_any_element())
}

pub fn handle_places(shown: &Shown) -> [Option<f64>; 2] {
    let x = |frame: i64| shown.scale.x(frame as f64);
    let range = shown.points.range.as_ref();
    [range.map(|r| x(r.start) - HANDLE), range.map(|r| x(r.end))]
}

pub fn handles(shown: &Shown, t: &Tokens) -> Vec<AnyElement> {
    let (Some(range), [Some(left), Some(right)]) = (&shown.points.range, handle_places(shown))
    else {
        return Vec::new();
    };
    let ends = [
        ("range-start", Mark::Start, range.start, left),
        ("range-end", Mark::End, range.end, right),
    ];
    ends.map(|(id, mark, frame, x)| {
        let is_start = mark == Mark::Start;
        let at = clock(shown.fps.frame_start(frame));
        let words = if is_start {
            fl!("studio-range-start", at = at)
        } else {
            fl!("studio-range-end", at = at)
        };
        let press = shown.timeline.clone();
        div()
            .id(id)
            .accessible(Role::Label, words.clone())
            .absolute()
            .left(px(x as f32))
            .top_0()
            .w(px(HANDLE as f32))
            .h(px(TICKS as f32))
            .flex()
            .items_center()
            .justify_center()
            .bg(t.text)
            .map(|d| {
                if is_start {
                    d.rounded_l(px(4.))
                } else {
                    d.rounded_r(px(4.))
                }
            })
            .tip(words)
            .when(shown.can_edit, |d| {
                d.cursor(CursorStyle::ResizeLeftRight).on_mouse_down(
                    MouseButton::Left,
                    move |event, window, cx| {
                        cx.stop_propagation();
                        let _ = press.update(cx, |timeline, cx| {
                            timeline.press_mark(mark, event.position.x, window, cx);
                        });
                    },
                )
            })
            .child(div().w(px(1.5)).h(px(10.)).rounded_full().bg(t.window))
            .into_any_element()
    })
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_shown_only_where_it_does_not_reach_the_next_flag() {
        let wide = place(100., None, 900., true);
        assert!(wide.has_name && wide.width == NAME_FROM + WIDEST_NAME);
        let short = place(100., Some(150.), 900., true);
        assert!(short.has_name && short.x + short.width <= 150.);
        assert!(!place(100., Some(130.), 900., true).has_name);
        assert!(
            !place(880., None, 900., true).has_name,
            "no room at the end"
        );
        assert!(!place(100., None, 900., false).has_name);
    }

    #[test]
    fn crowded_flags_do_not_cover_each_other_and_can_be_clicked() {
        for apart in [0., 1., 4., 9., 14., 20.] {
            let crowded = place(100., Some(100. + apart), 900., true);
            assert!(crowded.width >= NARROWEST);
            assert!(crowded.width <= apart.max(NARROWEST));
        }
    }
}
