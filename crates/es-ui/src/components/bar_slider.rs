use std::rc::Rc;

use gpui::{
    App, Bounds, CursorStyle, ElementId, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, RenderOnce,
    SharedString, Styled, Window, canvas, div, prelude::FluentBuilder, px, relative,
};

use crate::{
    a11y::{Accessible, Range, Role},
    components::{
        Tip,
        button::{Interaction, focus_halo, keyed_focus, shows_focus},
    },
    theme::tokens,
};

const TRACK: Pixels = px(4.);
const KNOB: Pixels = px(12.);
const STEP: f64 = 0.05;

type ChangeHandler = Rc<dyn Fn(f64, &mut Window, &mut App)>;

#[derive(Default)]
struct Drag {
    track: Bounds<Pixels>,
    is_held: bool,
}

#[derive(IntoElement)]
pub struct BarSlider {
    id: ElementId,
    label: SharedString,
    value: f64,
    disabled: bool,
    on_change: Option<ChangeHandler>,
}

impl BarSlider {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, value: f64) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: value.clamp(0., 1.),
            disabled: false,
            on_change: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(f64, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

fn value_at(track: Bounds<Pixels>, x: Pixels) -> f64 {
    let room = (track.size.width - KNOB).max(px(1.));
    f64::from((x - track.left() - KNOB / 2.) / room).clamp(0., 1.)
}

impl RenderOnce for BarSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(cx).clone();
        let focus = keyed_focus(&self.id, window, cx);
        let ring = !self.disabled && shows_focus(&focus, Interaction::Rest, window);
        let drag = window.use_keyed_state((self.id.clone(), "drag"), cx, |_, _| Drag::default());
        let on_change = self.on_change.filter(|_| !self.disabled);
        let (value, along) = (self.value, self.value as f32);
        let colour = if self.disabled {
            t.text_tertiary
        } else {
            t.text_secondary
        };
        let (measured, moved, released) = (drag.clone(), drag.clone(), drag.clone());
        let on_move = on_change.clone();
        let drags = canvas(
            move |bounds, _, cx| measured.update(cx, |drag, _| drag.track = bounds),
            move |_, (), window, _| {
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    let Drag { track, is_held } = *moved.read(cx);
                    if !phase.bubble() || !is_held {
                        return;
                    }
                    if e.pressed_button != Some(MouseButton::Left) {
                        moved.update(cx, |drag, _| drag.is_held = false);
                    } else if let Some(on_move) = &on_move {
                        on_move(value_at(track, e.position.x), window, cx);
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.bubble() {
                        released.update(cx, |drag, _| drag.is_held = false);
                    }
                });
            },
        );
        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(20.))
            .flex()
            .items_center()
            .accessible(Role::Slider, self.label.clone())
            .range(Range {
                value,
                min: 0.,
                max: 1.,
                step: STEP,
            })
            .tip(self.label)
            .when(!self.disabled, |d| {
                d.track_focus(&focus)
                    .tab_index(0)
                    .cursor(CursorStyle::PointingHand)
            })
            .when_some(on_change, |d, on_change| {
                let on_press = on_change.clone();
                d.on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                    let track = drag.update(cx, |drag, _| {
                        drag.is_held = true;
                        drag.track
                    });
                    on_press(value_at(track, e.position.x), window, cx);
                })
                .on_key_down(move |e: &KeyDownEvent, window, cx| {
                    let next = match e.keystroke.key.as_str() {
                        "left" | "down" => value - STEP,
                        "right" | "up" => value + STEP,
                        "home" => 0.,
                        "end" => 1.,
                        _ => return,
                    };
                    cx.stop_propagation();
                    on_change(next.clamp(0., 1.), window, cx);
                })
            })
            .child(div().w_full().h(TRACK).rounded_full().bg(t.track))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right(KNOB)
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .absolute()
                            .left(relative(along))
                            .size(KNOB)
                            .rounded_full()
                            .bg(colour)
                            .when(ring, |d| d.child(focus_halo(&t, KNOB))),
                    ),
            )
            .child(drags.absolute().size_full())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn the_knob_is_under_the_pointer_at_both_ends() {
        let track = Bounds::new(point(px(100.), px(0.)), size(px(92.), px(20.)));
        for (x, value) in [(100., 0.), (106., 0.), (146., 0.5), (186., 1.), (300., 1.)] {
            assert_eq!(value_at(track, px(x)), value, "at {x}");
        }
    }
}
