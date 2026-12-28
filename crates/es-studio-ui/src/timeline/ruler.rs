use super::Timeline;
use super::flags;
use super::rows::{RULER, TICKS};
use super::scale::{Ruler, Tick};
use crate::keys::TRACKS;
use crate::strings::fl;
use crate::window::clock;
use es_ui::a11y::{Accessible, Role};
use es_ui::components::focus_ring;
use es_ui::tokens::{Tokens, Typeset};
use gpui::{
    AnyElement, Bounds, CursorStyle, FocusHandle, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Styled, WeakEntity, canvas, div,
    fill, point, prelude::FluentBuilder, px, size,
};

fn labels(marks: &Ruler, width: f64, handles: [Option<f64>; 2], t: &Tokens) -> Vec<AnyElement> {
    let room = if marks.in_seconds { 47. } else { 61. };
    let is_covered = |x: f64| {
        let mut handles = handles.iter().flatten();
        handles.any(|handle| flags::covers(*handle, x + 7., x + room - 10.))
    };
    let fits = |mark: &&Tick| mark.is_labelled && mark.x + room <= width && !is_covered(mark.x);
    let labelled = marks.ticks.iter().filter(fits);
    labelled
        .map(|mark| {
            let mut words = clock(mark.time);
            if marks.in_seconds {
                words.truncate(words.len() - 3);
            }
            div()
                .absolute()
                .left(px(mark.x as f32 + 7.))
                .top(px(5.))
                .typeset(t.type_scale.value)
                .text_size(px(10.))
                .text_color(t.text_secondary)
                .child(words)
                .into_any_element()
        })
        .collect()
}

pub fn bar(
    timeline: &WeakEntity<Timeline>,
    marks: Ruler,
    width: f64,
    handles: [Option<f64>; 2],
    (focus, has_ring): (&FocusHandle, bool),
    t: &Tokens,
) -> impl IntoElement {
    let labels = labels(&marks, width, handles, t);
    let (strong, weak) = (t.text_tertiary, t.separator);
    let [press, drag, menu] = [(); 3].map(|()| timeline.clone());
    let ticks = canvas(
        |_, _, _| {},
        move |room, (), window, _| {
            for tick in marks.ticks {
                let (tall, colour) = if tick.is_labelled {
                    (px(20.), strong)
                } else {
                    (px(5.), weak)
                };
                let foot = room.bottom_left() + point(px(tick.x as f32), -tall);
                window.paint_quad(fill(Bounds::new(foot, size(px(1.), tall)), colour));
            }
            let end = drag.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if !phase.bubble() {
                    return;
                }
                let _ = drag.update(cx, |timeline, cx| {
                    if !timeline.is_seeking() {
                    } else if e.pressed_button == Some(MouseButton::Left) {
                        timeline.seek_to(e.position.x, e.modifiers, cx);
                    } else {
                        timeline.end_seek(cx);
                    }
                });
            });
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                if !phase.bubble() || e.button != MouseButton::Left {
                    return;
                }
                let _ = end.update(cx, |timeline, cx| {
                    if timeline.is_seeking() {
                        timeline.seek_to(e.position.x, e.modifiers, cx);
                        timeline.end_seek(cx);
                    }
                });
            });
        },
    );
    div()
        .id("ruler")
        .accessible(Role::Group, fl!("studio-ruler-a11y"))
        .key_context(TRACKS)
        .track_focus(focus)
        .relative()
        .flex_none()
        .w_full()
        .h(px(RULER as f32))
        .overflow_hidden()
        .border_b(t.metrics.hairline)
        .border_color(t.border)
        .cursor(CursorStyle::PointingHand)
        .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, _, cx| {
            let _ = press.update(cx, |timeline, cx| {
                if timeline.has_clips() {
                    timeline.seek_to(e.position.x, e.modifiers, cx);
                }
            });
        })
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            cx.stop_propagation();
            let pointer = (event.position, event.modifiers);
            let _ = menu.update(cx, |timeline, cx| {
                timeline.open_ruler_menu(Some(pointer), window, cx);
            });
        })
        .child(
            ticks
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(TICKS as f32)),
        )
        .children(labels)
        .when(has_ring, |d| d.child(focus_ring(t, px(4.))))
}
