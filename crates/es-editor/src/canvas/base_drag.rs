use super::EditorCanvas;
use es_geom::{Point, Rect, Size};
use es_model::{ShapeKind, Tool};
use gpui::Context;
use kurbo::Vec2;

pub(super) struct BaseDrag {
    start: Point,
    revision: u64,
    area: Rect,
    page: Size,
    offset: Vec2,
    protected: bool,
}

impl BaseDrag {
    fn at(&self, point: Point) -> Vec2 {
        let delta = point - self.start;
        Vec2::new(
            delta.x.clamp(-self.area.x0, self.page.width - self.area.x1),
            delta
                .y
                .clamp(-self.area.y0, self.page.height - self.area.y1),
        )
    }

    pub(super) fn preview(&self) -> Vec2 {
        // Keep the screenshot covered while the redaction patches are still at their old location.
        if self.protected {
            Vec2::ZERO
        } else {
            self.offset
        }
    }
}

impl EditorCanvas {
    pub(super) fn begin_base_drag(&mut self, point: Point, cx: &mut Context<Self>) -> bool {
        let doc = self.doc.read(cx);
        let editor = doc.editor();
        if editor.tool() != Tool::Select
            || editor.hit_shape(point).is_some()
            || !editor
                .doc()
                .shapes()
                .iter()
                .any(|s| matches!(s.kind, ShapeKind::Image(_)))
        {
            return false;
        }
        let base = doc.base();
        if point.x < 0.0
            || point.y < 0.0
            || point.x >= f64::from(base.width())
            || point.y >= f64::from(base.height())
            || base.get_pixel(point.x as u32, point.y as u32).0[3] == 0
        {
            return false;
        }
        let page = doc.image_size();
        let revision = doc.base_revision();
        let area = match self.base_bounds {
            Some((cached, area)) if cached == revision => area,
            _ => {
                let area = es_render::image_ops::opaque_bounds(base);
                self.base_bounds = Some((revision, area));
                area
            }
        };
        if area.size() == page {
            return false;
        }
        self.base_selected = true;
        self.base_drag = Some(BaseDrag {
            start: point,
            revision,
            area,
            page,
            offset: Vec2::ZERO,
            protected: editor.doc().shapes().iter().any(|s| s.is_redaction()),
        });
        self.doc.update(cx, |d, cx| d.apply(cx, |e| e.select([])));
        true
    }

    pub(super) fn move_base_drag(&mut self, point: Point, cx: &mut Context<Self>) -> bool {
        let Some(drag) = &mut self.base_drag else {
            return false;
        };
        let next = drag.at(point);
        if drag.offset != next {
            drag.offset = next;
            cx.notify();
        }
        true
    }

    pub(super) fn finish_base_drag(&mut self, point: Point, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.base_drag.take() else {
            return false;
        };
        let offset = drag.at(point);
        let delta = Vec2::new(offset.x.round(), offset.y.round());
        if delta != Vec2::ZERO && self.doc.read(cx).base_revision() == drag.revision {
            self.crop
                .update(cx, |crop, cx| crop.move_base(drag.area, delta, cx));
            self.base_bounds = Some((self.doc.read(cx).base_revision(), drag.area + delta));
        }
        cx.notify();
        true
    }
}
