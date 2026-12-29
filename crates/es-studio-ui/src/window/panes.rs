use super::{MIN_SIZE, StudioWindow, TITLE_BAR_HEIGHT, TRANSPORT_HEIGHT};
use crate::keys::CHOICE;
use crate::strings::fl;
use es_ui::a11y::{Accessible, Range, Role};
use es_ui::theme::tokens;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, AnyView, Context, CursorStyle, DispatchPhase, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    StyleRefinement, Styled, Window, canvas, div, prelude::FluentBuilder, px,
};

const INSPECTOR_WIDTH: Pixels = px(300.);
const TIMELINE_SHARE: f32 = 0.3;
const LEAST_TIMELINE: Pixels = px(120.);
const LEAST_STAGE: Pixels = px(240.);
const GRIP: Pixels = px(8.);
const KEY_STEP: Pixels = px(16.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Inspector,
    Timeline,
}

pub(super) struct Pane {
    open: bool,
    focus: FocusHandle,
    view: Option<AnyView>,
    /// Drawing a cached view again draws every view inside it again.
    holds_views: bool,
}

impl Pane {
    pub fn new(holds_views: bool, cx: &mut Context<StudioWindow>) -> Self {
        Pane {
            open: true,
            focus: cx.focus_handle().tab_stop(true),
            view: None,
            holds_views,
        }
    }

    fn content(&self, t: &Tokens, window: &Window) -> impl IntoElement {
        let ring = self.focus.is_focused(window) && window.last_input_was_keyboard();
        let view = self.view.clone().map(|view| {
            if self.holds_views {
                view.into_any_element()
            } else {
                let style = StyleRefinement::default().size_full();
                view.cached(style).into_any_element()
            }
        });
        div().relative().size_full().children(view).when(ring, |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .border(t.metrics.focus_ring)
                    .border_color(t.accent),
            )
        })
    }
}

fn clamped(height: Pixels, window: Pixels) -> Pixels {
    let rest = TITLE_BAR_HEIGHT + LEAST_STAGE + TRANSPORT_HEIGHT;
    height.min(window - rest).max(LEAST_TIMELINE)
}

impl StudioWindow {
    fn pane(&mut self, place: Place) -> &mut Pane {
        match place {
            Place::Inspector => &mut self.inspector,
            Place::Timeline => &mut self.timeline,
        }
    }

    pub fn fill(&mut self, place: Place, view: impl Into<AnyView>, cx: &mut Context<Self>) {
        let pane = self.pane(place);
        pane.view = Some(view.into());
        // What fills it has tab stops of its own.
        pane.focus = pane.focus.clone().tab_stop(false);
        cx.notify();
    }

    pub fn is_open(&self, place: Place) -> bool {
        match place {
            Place::Inspector => self.inspector.open,
            Place::Timeline => self.timeline.open,
        }
    }

    pub fn toggle(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.pane(place);
        pane.open = !pane.open;
        let open = pane.open;
        if !open && pane.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        match place {
            Place::Inspector => {
                self.inspector_view.update(cx, |i, cx| i.end_run(cx));
                self.toolbar
                    .update(cx, |bar, cx| bar.set_inspector_open(open, cx));
            }
            Place::Timeline => self
                .transport
                .update(cx, |row, cx| row.set_timeline_open(open, cx)),
        }
        cx.notify();
    }

    pub fn timeline_height(&self, window: &Window) -> Pixels {
        let whole = window.viewport_size().height;
        let height = self.timeline_height.unwrap_or(whole * TIMELINE_SHARE);
        clamped(height.round(), whole)
    }

    fn resize_timeline(&mut self, height: Pixels, window: &Window, cx: &mut Context<Self>) {
        self.timeline_height = Some(clamped(height, window.viewport_size().height));
        cx.notify();
    }

    pub(super) fn inspector_pane(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let t = tokens(cx).clone();
        self.inspector.open.then(|| {
            div()
                .id("inspector")
                .accessible(Role::Pane, fl!("studio-inspector-a11y"))
                .track_focus(&self.inspector.focus)
                .flex_none()
                .w(INSPECTOR_WIDTH)
                .h_full()
                .bg(t.inspector)
                .border_r(t.metrics.hairline)
                .border_color(t.border)
                .child(self.inspector.content(&t, window))
                .into_any_element()
        })
    }

    pub(super) fn timeline_pane(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let t = tokens(cx).clone();
        self.timeline.open.then(|| {
            let height = self.timeline_height(window);
            div()
                .id("timeline")
                .accessible(Role::Pane, fl!("studio-timeline-a11y"))
                .track_focus(&self.timeline.focus)
                .relative()
                .flex_none()
                .w_full()
                .h(height)
                .bg(t.window)
                .border_t(t.metrics.hairline)
                .border_color(t.border)
                .child(self.timeline.content(&t, window))
                .child(self.edge(height, window, cx))
                .into_any_element()
        })
    }

    /// Lies over the transport's top line, which is the edge that is seen to move.
    fn edge(&self, height: Pixels, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx).clone();
        let resizing = self.resizing;
        let this = cx.entity();
        let drags = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                if !resizing {
                    return;
                }
                let moving = this.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let below = window.viewport_size().height - e.position.y;
                        moving.update(cx, |this, cx| {
                            this.resize_timeline(below - TRANSPORT_HEIGHT, window, cx);
                        });
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
                        this.update(cx, |this, cx| {
                            this.resizing = false;
                            cx.notify();
                        });
                    }
                });
            },
        );
        let line = t.accent;
        let range = Range {
            value: f64::from(height),
            min: f64::from(LEAST_TIMELINE),
            max: f64::from(clamped(
                MIN_SIZE.height * 100.,
                window.viewport_size().height,
            )),
            step: f64::from(KEY_STEP),
        };
        div()
            .id("timeline-edge")
            .accessible(Role::Splitter, fl!("studio-timeline-edge-a11y"))
            .range(range)
            .tab_index(0)
            .key_context(CHOICE)
            .absolute()
            .top(-TRANSPORT_HEIGHT - t.metrics.hairline - GRIP / 2.)
            .left_0()
            .right_0()
            .h(GRIP)
            .flex()
            .items_center()
            .cursor(CursorStyle::ResizeRow)
            .group("edge")
            .focus_visible(move |s| s.bg(line.opacity(0.5)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.resizing = true;
                    cx.notify();
                    cx.stop_propagation();
                }),
            )
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let step = match e.keystroke.key.as_str() {
                    "up" => KEY_STEP,
                    "down" => -KEY_STEP,
                    _ => return,
                };
                let height = this.timeline_height(window) + step;
                this.resize_timeline(height, window, cx);
                cx.stop_propagation();
            }))
            .child(
                div()
                    .w_full()
                    .h(px(2.))
                    .when(resizing, |d| d.bg(line))
                    .group_hover("edge", move |s| s.bg(line)),
            )
            .child(drags.absolute().size_full())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_edge_leaves_room_for_the_picture_and_the_lanes() {
        let window = MIN_SIZE.height;
        assert_eq!(clamped(px(10.), window), LEAST_TIMELINE);
        let tallest = clamped(px(5000.), window);
        assert_eq!(
            window - tallest - TITLE_BAR_HEIGHT - TRANSPORT_HEIGHT,
            LEAST_STAGE
        );
        assert_eq!(clamped(px(216.), window), px(216.));
    }
}
