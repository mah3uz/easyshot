use es_anno::document::page_transform;
use es_geom::{Affine, Rect};
use es_model::{AnnoShape, AnnoShapeId, shape::ImageProps};
use es_render::paint::paint_raster;
use gpui::RenderImage;
use kurbo::Vec2;
use std::{collections::HashMap, sync::Arc};
use tiny_skia::{Pixmap, Transform};

#[derive(Default)]
pub(super) struct Cache(HashMap<AnnoShapeId, Entry>);

struct Entry {
    props: ImageProps,
    linear: Affine,
    opacity: f64,
    bounds: Rect,
    image: Arc<RenderImage>,
}

impl Cache {
    pub(super) fn preview(
        &mut self,
        shape: &AnnoShape,
        props: &ImageProps,
        retired: &mut Vec<Arc<RenderImage>>,
    ) -> Option<(Rect, Arc<RenderImage>)> {
        let m = page_transform(shape);
        let linear = Affine::new([m.a, m.b, m.c, m.d, 0.0, 0.0]);
        if self.0.get(&shape.id).is_none_or(|entry| {
            entry.linear != linear
                || entry.opacity != shape.opacity
                || entry.props.w != props.w
                || entry.props.h != props.h
                || !Arc::ptr_eq(&entry.props.png, &props.png)
        }) {
            let entry = Entry::new(props, linear, shape.opacity)?;
            if let Some(old) = self.0.insert(shape.id, entry) {
                retired.push(old.image);
            }
        }
        let entry = self.0.get(&shape.id)?;
        let bounds = entry.bounds + Vec2::new(m.e, m.f);
        Some((bounds, entry.image.clone()))
    }

    pub(super) fn retain(
        &mut self,
        keep: impl Fn(AnnoShapeId) -> bool,
        retired: &mut Vec<Arc<RenderImage>>,
    ) {
        self.0.retain(|id, entry| {
            let keep = keep(*id);
            if !keep {
                retired.push(entry.image.clone());
            }
            keep
        });
    }
}

impl Entry {
    fn new(props: &ImageProps, linear: Affine, opacity: f64) -> Option<Self> {
        let bounds = linear.transform_rect_bbox(Rect::new(0.0, 0.0, props.w, props.h));
        let scale = (2048.0 / bounds.width().max(bounds.height())).min(1.0);
        let w = (bounds.width() * scale).ceil() as u32;
        let h = (bounds.height() * scale).ceil() as u32;
        let mut pixels = Pixmap::new(w, h)?;
        let source = Pixmap::decode_png(&props.png).ok()?;
        let to_pixels = Affine::scale_non_uniform(
            f64::from(w) / bounds.width(),
            f64::from(h) / bounds.height(),
        ) * Affine::translate((-bounds.x0, -bounds.y0))
            * linear;
        let [a, b, c, d, e, f] = to_pixels.as_coeffs().map(|value| value as f32);
        let transform = Transform::from_row(a, b, c, d, e, f);
        paint_raster(
            &mut pixels,
            &source,
            props.w,
            props.h,
            transform,
            opacity,
            None,
        );
        Some(Self {
            props: props.clone(),
            linear,
            opacity,
            bounds,
            image: es_ui::convert::render_image(&pixels)?,
        })
    }
}
