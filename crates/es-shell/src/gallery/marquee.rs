use super::selection::Selection;
use super::view::Gallery;
use es_ui::tokens::Tokens;
use gpui::{
    AnyElement, Bounds, Context, DispatchPhase, HitboxBehavior, IntoElement, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Styled, Window,
    canvas, fill, outline, point, px,
};
use std::collections::HashSet;
use uuid::Uuid;

/// How far the pointer moves before a press becomes a drag.
const THRESHOLD: f32 = 4.;
/// The strip at the top and bottom where a drag scrolls, and the most it scrolls per frame.
const EDGE: f32 = 28.;
const EDGE_SPEED: f32 = 14.;

/// A box dragged over the items. `start` is in the scrolled content, so it stays put while the view scrolls.
pub(super) struct Marquee {
    start: Point<Pixels>,
    pointer: Point<Pixels>,
    before: HashSet<Uuid>,
    on_item: bool,
    moved: bool,
}

impl Gallery {
    fn to_content(&self, at: Point<Pixels>) -> Point<Pixels> {
        at - self.area.get().origin + point(px(0.), px(self.grid_scrolled()))
    }

    fn marquee_box(&self) -> Option<Bounds<Pixels>> {
        let marquee = self.marquee.as_ref().filter(|m| m.moved)?;
        let end = self.to_content(marquee.pointer);
        let start = marquee.start;
        let corner = point(start.x.min(end.x), start.y.min(end.y));
        let far = point(start.x.max(end.x), start.y.max(end.y));
        Some(Bounds::from_corners(corner, far))
    }

    fn begin_marquee(&mut self, at: Point<Pixels>, modifiers: Modifiers) {
        let start = self.to_content(at);
        if self.layout.handle_at(start).is_some() {
            return;
        }
        let before = if modifiers.control || modifiers.shift {
            self.selection.picked().clone()
        } else {
            HashSet::new()
        };
        self.marquee = Some(Marquee {
            start,
            pointer: at,
            before,
            on_item: self.layout.item_at(start).is_some(),
            moved: false,
        });
    }

    fn drag_marquee(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let content = self.to_content(at);
        let Some(marquee) = &mut self.marquee else {
            return;
        };
        marquee.pointer = at;
        let by = content - marquee.start;
        marquee.moved |= by.x.abs().max(by.y.abs()) >= px(THRESHOLD);
        self.pick_in_marquee(cx);
    }

    fn pick_in_marquee(&mut self, cx: &mut Context<Self>) {
        let (Some(area), Some(marquee)) = (self.marquee_box(), &self.marquee) else {
            return;
        };
        let hit = self.layout.within(area);
        let mut picked = marquee.before.clone();
        picked.extend(hit.iter().filter_map(|i| Some(self.shown.get(*i)?.id)));
        let cursor = hit.last().and_then(|i| self.shown.get(*i)).map(|i| i.id);
        self.selection.set(picked, cursor);
        cx.notify();
    }

    /// True when a box was drawn, so the release is not also a click.
    fn end_marquee(
        &mut self,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(marquee) = self.marquee.take() else {
            return false;
        };
        cx.notify();
        if !marquee.on_item || marquee.moved {
            self.focus.focus(window, cx);
        }
        if !marquee.moved && !marquee.on_item && !modifiers.control && !modifiers.shift {
            self.selection = Selection::default();
        }
        marquee.moved
    }

    /// Scrolls while the box is held at the top or bottom edge, a step each frame.
    fn scroll_at_edge(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(marquee) = self.marquee.as_ref().filter(|m| m.moved) else {
            return false;
        };
        let area = self.area.get();
        let above = (area.top() + px(EDGE) - marquee.pointer.y).as_f32();
        let below = (marquee.pointer.y - area.bottom() + px(EDGE)).as_f32();
        let speed = |depth: f32| (depth / EDGE).min(1.) * EDGE_SPEED;
        let by = if above > 0. {
            -speed(above)
        } else if below > 0. {
            speed(below)
        } else {
            return false;
        };
        let most = (self.layout.height() - area.size.height.as_f32()).max(0.);
        let from = self.grid_scrolled();
        let to = (from + by).clamp(0., most);
        if to == from {
            return false;
        }
        self.scroll.set_offset(point(px(0.), px(-to)));
        self.pick_in_marquee(cx);
        true
    }

    pub(super) fn marquee_layer(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let (area, view, accent) = (self.area.clone(), cx.entity(), t.accent);
        canvas(
            move |bounds, window, _| {
                area.set(bounds);
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, cx| {
                if view.update(cx, |this, cx| this.scroll_at_edge(cx)) {
                    window.request_animation_frame();
                }
                let drawn = view.read(cx).marquee_box().map(|b| {
                    let scrolled = px(view.read(cx).grid_scrolled());
                    let at = bounds.origin + b.origin - point(px(0.), scrolled);
                    Bounds::new(at, b.size).intersect(&bounds)
                });
                if let Some(drawn) = drawn {
                    window.paint_quad(fill(drawn, accent.opacity(0.15)));
                    window.paint_quad(outline(drawn, accent, gpui::BorderStyle::Solid));
                }
                let pressing = view.clone();
                window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble
                        && e.button == MouseButton::Left
                        && hitbox.is_hovered(window)
                    {
                        pressing.update(cx, |this, _| this.begin_marquee(e.position, e.modifiers));
                    }
                });
                let moving = view.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && moving.read(cx).marquee.is_some() {
                        moving.update(cx, |this, cx| match e.pressed_button {
                            Some(MouseButton::Left) => this.drag_marquee(e.position, cx),
                            _ => {
                                this.marquee = None;
                                cx.notify();
                            }
                        });
                    }
                });
                let ending = view;
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && e.button == MouseButton::Left
                        && ending.update(cx, |this, cx| this.end_marquee(e.modifiers, window, cx))
                    {
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }
}
