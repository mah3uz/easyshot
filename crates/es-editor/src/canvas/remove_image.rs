use super::EditorCanvas;
use es_anno::Viewport;
use es_geom::{Point, Rect};
use es_model::{AnnoShapeId, ShapeKind, Tool};
use gpui::{
    App, Bounds, Context, DispatchPhase, Entity, Hitbox, MouseButton, MouseDownEvent, MouseUpEvent,
    PathBuilder, Pixels, Window, fill, point, px, rgba, size,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Base(u64),
    Layer(AnnoShapeId),
}

impl EditorCanvas {
    pub(crate) fn clear_image_selection(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.base_selected) {
            cx.notify();
        }
    }

    pub(super) fn base_contains(&self, point: Point, cx: &App) -> bool {
        let base = self.doc.read(cx).base();
        point.x >= 0.0
            && point.y >= 0.0
            && point.x < f64::from(base.width())
            && point.y < f64::from(base.height())
            && base.get_pixel(point.x as u32, point.y as u32).0[3] != 0
    }

    fn remove_buttons(&mut self, viewport: Viewport, cx: &App) -> Vec<(Target, Bounds<Pixels>)> {
        let doc = self.doc.read(cx);
        let editor = doc.editor();
        if editor.tool() != Tool::Select
            || !editor.is_idle()
            || self.base_drag.is_some()
            || self.crop.read(cx).is_cropping()
        {
            return Vec::new();
        }
        let mut targets = Vec::new();
        if self.base_selected && editor.selected_ids().is_empty() {
            let revision = doc.base_revision();
            let area = match self.base_bounds {
                Some((known, area)) if known == revision => area,
                _ => {
                    let area = es_render::image_ops::opaque_bounds(doc.base());
                    self.base_bounds = Some((revision, area));
                    area
                }
            };
            if area.x1 > area.x0 && area.y1 > area.y0 {
                targets.push((Target::Base(revision), area));
            }
        }
        for shape in editor.doc().shapes() {
            if matches!(shape.kind, ShapeKind::Image(_))
                && editor.selected_ids().contains(&shape.id)
                && let Some(b) = editor.doc().page_bounds(shape.id)
            {
                targets.push((
                    Target::Layer(shape.id),
                    Rect::new(b.min_x(), b.min_y(), b.max_x(), b.max_y()),
                ));
            }
        }
        targets
            .into_iter()
            .filter_map(|(target, area)| {
                let corner = viewport.page_to_screen(Point::new(area.x1, area.y0));
                let anchor = self.bounds.origin + point(px(corner.x as f32), px(corner.y as f32));
                let icon_size = size(px(18.), px(18.));
                let right = Bounds::new(anchor + point(px(4.), px(0.)), icon_size);
                let above = Bounds::new(anchor + point(px(-18.), px(-22.)), icon_size);
                [right, above]
                    .into_iter()
                    .find(|button| button.intersect(&self.bounds) == *button)
                    .map(|button| (target, button))
            })
            .collect()
    }

    fn remove_image(&mut self, target: Target, cx: &mut Context<Self>) {
        match target {
            Target::Base(revision) if self.doc.read(cx).base_revision() == revision => {
                self.base_selected = false;
                self.crop.update(cx, |crop, cx| crop.remove_base(cx));
            }
            Target::Layer(id) => {
                self.doc.update(cx, |d, cx| {
                    d.apply(cx, |editor| editor.delete_shapes(&[id]))
                });
            }
            Target::Base(_) => {}
        }
        cx.notify();
    }
}

pub(super) fn paint(
    view: &Entity<EditorCanvas>,
    canvas: &Hitbox,
    viewport: Viewport,
    window: &mut Window,
    cx: &mut App,
) {
    let buttons = view.update(cx, |v, cx| v.remove_buttons(viewport, cx));
    let bounds = canvas.bounds;
    if buttons.is_empty() && view.read(cx).image_remove_pressed.is_none() {
        return;
    }
    for &(_, button) in &buttons {
        window.paint_quad(fill(button.intersect(&bounds), rgba(0x19212cec)));
        let c = button.center();
        let mut cross = PathBuilder::stroke(px(1.6));
        for direction in [-1.0, 1.0] {
            cross.move_to(c + point(px(-3.5), px(-3.5 * direction)));
            cross.line_to(c + point(px(3.5), px(3.5 * direction)));
        }
        if let Ok(path) = cross.build() {
            window.paint_path(path, rgba(0xffffffff));
        }
    }
    let pressed_view = view.clone();
    let pressed_buttons = buttons.clone();
    window.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture
            && e.button == MouseButton::Left
            && let Some(&(target, _)) = pressed_buttons
                .iter()
                .rev()
                .find(|(_, b)| b.contains(&e.position))
            && bounds.contains(&e.position)
        {
            pressed_view.update(cx, |v, _| v.image_remove_pressed = Some(target));
            cx.stop_propagation();
        }
    });
    let released_view = view.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
        if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
            return;
        }
        let target = released_view.update(cx, |v, _| v.image_remove_pressed.take());
        if let Some(target) = target {
            if bounds.contains(&e.position)
                && buttons
                    .iter()
                    .any(|(id, b)| *id == target && b.contains(&e.position))
            {
                released_view.update(cx, |v, cx| v.remove_image(target, cx));
            }
            cx.stop_propagation();
        }
    });
}
