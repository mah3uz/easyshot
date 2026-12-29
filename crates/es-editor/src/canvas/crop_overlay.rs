use super::EditorCanvas;
use super::paths::{self, Bucket, Painted};
use es_anno::Viewport;
use es_anno::crop::{CropState, CropTarget};
use es_geom::{Affine, FillRule, Point, Rect};
use es_ui::components::crop_frame;
use gpui::{
    App, Bounds, Context, CursorStyle, DispatchPhase, Entity, Hitbox, KeyDownEvent, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Window,
};

fn on_screen(rect: Rect, vp: &Viewport) -> Rect {
    Rect::from_points(
        vp.page_to_screen(Point::new(rect.x0, rect.y0)),
        vp.page_to_screen(Point::new(rect.x1, rect.y1)),
    )
}

/// `rect` is the crop as drawn, in image pixels, which differs from the state's while it moves.
fn overlay(
    state: &CropState,
    rect: Rect,
    alpha: f32,
    vp: &Viewport,
    bounds: Bounds<Pixels>,
    scale_factor: f32,
) -> Vec<Painted> {
    let to_window = Affine::translate((f64::from(bounds.origin.x), f64::from(bounds.origin.y)));
    let bucket = Bucket {
        index: 0,
        scale_factor,
    };
    let image = on_screen(state.image_size().to_rect(), vp);
    let mut out = Vec::new();
    for (path, color) in crop_frame::shapes(image, on_screen(rect, vp), state.aspect()) {
        let color = color.opacity(alpha);
        let rule = FillRule::NonZero;
        paths::fill(&path, to_window, rule, color, bucket, &mut out);
    }
    out
}

impl EditorCanvas {
    pub(super) fn crop_overlay(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Painted> {
        let vp = self.viewport.read(cx).viewport();
        self.crop_shown(window, cx)
            .map(|s| {
                overlay(
                    &s.state,
                    s.rect,
                    s.alpha,
                    &vp,
                    bounds,
                    window.scale_factor(),
                )
            })
            .unwrap_or_default()
    }

    pub(super) fn is_cropping(&self, cx: &App) -> bool {
        self.crop.read(cx).is_cropping()
    }

    fn crop_target(&self, position: gpui::Point<Pixels>, cx: &App) -> Option<CropTarget> {
        let vp = self.viewport.read(cx).viewport();
        let crop = self.crop.read(cx);
        crop.dragging().or_else(|| {
            let state = crop.state()?;
            let rect = on_screen(state.rect(), &vp);
            crop_frame::hit(rect, state.aspect(), self.local(position))
        })
    }

    fn crop_cursor(&self, position: gpui::Point<Pixels>, cx: &App) -> CursorStyle {
        let dragging = self.crop.read(cx).dragging().is_some();
        crop_frame::cursor(self.crop_target(position, cx), dragging)
    }

    fn page_at(&self, position: gpui::Point<Pixels>, cx: &App) -> Point {
        self.viewport
            .read(cx)
            .viewport()
            .screen_to_page(self.local(position))
    }

    fn crop_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_panning() {
            return;
        }
        window.focus(&self.focus, cx);
        if let Some(target) = self.crop_target(e.position, cx) {
            let at = self.page_at(e.position, cx);
            self.crop.update(cx, |c, _| c.press(target, at));
            cx.notify();
        }
    }

    fn crop_move(
        &mut self,
        position: gpui::Point<Pixels>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let at = self.page_at(position, cx);
        let from_center = modifiers.alt || (modifiers.control && modifiers.shift);
        self.crop.update(cx, |c, cx| c.drag_to(at, from_center, cx));
    }

    /// Enter applies and Escape or C cancels; every other key is swallowed while cropping.
    pub(super) fn crop_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if !self.is_cropping(cx) {
            return false;
        }
        let k = &e.keystroke;
        let plain = !(k.modifiers.control || k.modifiers.alt || k.modifiers.platform);
        if !e.is_held {
            match k.key.as_str() {
                "enter" => {
                    self.crop.update(cx, |c, cx| c.apply(cx));
                }
                "escape" => self.crop.update(cx, |c, cx| c.cancel(cx)),
                "c" if plain => self.crop.update(cx, |c, cx| c.cancel(cx)),
                _ => {}
            }
        }
        true
    }
}

/// Crop mode's pointer routing: the engine sees nothing while cropping.
pub(super) fn register(
    view: &Entity<EditorCanvas>,
    hitbox: &Hitbox,
    window: &mut Window,
    cx: &mut App,
) {
    let position = window.mouse_position();
    let style = view.update(cx, |c, cx| {
        c.cursor = c.crop_cursor(position, cx);
        c.cursor
    });
    window.set_cursor_style(style, hitbox);

    let (v, hb) = (view.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && e.button == MouseButton::Left && hb.is_hovered(window)
        {
            v.update(cx, |c, cx| c.crop_down(e, window, cx));
        }
    });
    let (v, hb) = (view.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        let dragging = v.read(cx).crop.read(cx).dragging().is_some();
        if dragging && phase == DispatchPhase::Capture {
            v.update(cx, |c, cx| c.crop_move(e.position, e.modifiers, cx));
        } else if !dragging && phase == DispatchPhase::Bubble && hb.is_hovered(window) {
            v.update(cx, |c, cx| {
                if c.crop_cursor(e.position, cx) != c.cursor {
                    cx.notify();
                }
            });
        }
    });
    let v = view.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
            v.update(cx, |c, cx| {
                c.crop.update(cx, |crop, cx| crop.release(cx));
            });
        }
    });
}
