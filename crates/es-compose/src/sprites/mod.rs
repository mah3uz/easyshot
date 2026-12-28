mod cache;
mod paint;
mod pictures;
#[cfg(test)]
mod tests;

use crate::captions;
use crate::clip::Clip;
use crate::cursor::{BuiltIn, CursorPicture, GRID};
use crate::error::ComposeError;
use crate::gpu::Gpu;
use crate::keys::Keys;
use crate::smear::Smear;
use cache::{Cache, Content, Sprite};
use es_anno::{
    BuildContext, BundledText, Document, DrawList, GlyphOutline, GlyphOutliner, TextMeasure,
    build_draw_list,
};
use es_geom::{Point, Rect, Size};
use es_model::AnnotationDocument;
use es_model::shape::{AnnoShape, ShapeKind, TextProps};
use es_model::studio::{
    Anchor, AnnotationLayer, CaptionLayer, CursorLayer, ImageLayer, KeysLayer, TitleLayer,
    UnitRect, WatermarkLayer,
};
use es_render::image_ops::resize_premultiplied;
use paint::{Painted, paint};
pub use pictures::check_picture;
pub(crate) use pictures::image_scale;
use pictures::{Cut, Pictures, part_of, seen};
use std::sync::{Arc, LazyLock};
use tiny_skia::{IntSize, Pixmap};

pub(crate) const SPRITE_BYTES: usize = 5 * 16;
const STEPS_PER_DOUBLING: f64 = 8.0;

#[derive(Clone)]
struct Text(Arc<LazyLock<BundledText>>);

impl Default for Text {
    fn default() -> Self {
        Self(Arc::new(LazyLock::new(BundledText::installed)))
    }
}

impl TextMeasure for Text {
    fn measure(&self, props: &TextProps) -> Size {
        self.0.measure(props)
    }
}

impl GlyphOutliner for Text {
    fn outline(&self, props: &TextProps) -> GlyphOutline {
        self.0.outline(props)
    }
}

pub(crate) struct Placed {
    pub texture: wgpu::Texture,
    pub multiply: bool,
    from: [f64; 2],
    texels: f64,
    opacity: f64,
    solid: bool,
    clip: Option<Clip>,
    smear: Smear,
}

impl Placed {
    fn new(sprite: Sprite, at: Point, scale: f64, opacity: f64) -> Self {
        let texels = sprite.scale / scale;
        Self {
            texture: sprite.texture,
            multiply: false,
            from: [
                at.x + sprite.origin[0] / texels,
                at.y + sprite.origin[1] / texels,
            ],
            texels,
            opacity,
            solid: false,
            clip: None,
            smear: Smear::NONE,
        }
    }

    fn bounds(&self) -> Rect {
        let side = |length: u32| f64::from(length) / self.texels;
        let size = Size::new(side(self.texture.width()), side(self.texture.height()));
        Rect::from_origin_size((self.from[0], self.from[1]), size)
    }

    pub fn cover(page: &wgpu::Texture, opacity: f64) -> Self {
        Self {
            texture: page.clone(),
            multiply: false,
            from: [0.0; 2],
            texels: 1.0,
            opacity,
            solid: true,
            clip: None,
            smear: Smear::NONE,
        }
    }

    pub fn uniforms(&self, canvas: (u32, u32)) -> [u8; SPRITE_BYTES] {
        let ([x, y, half_width, half_height], radius) = Clip::uniform(self.clip);
        let values = [
            f64::from(canvas.0),
            f64::from(canvas.1),
            self.opacity.clamp(0.0, 1.0),
            f64::from(u8::from(self.solid)),
            self.from[0],
            self.from[1],
            self.texels,
            radius,
            x,
            y,
            half_width,
            half_height,
        ];
        let smear = self.smear.rows();
        let values = values.iter().chain(smear.as_flattened());
        let mut bytes = [0; SPRITE_BYTES];
        for (out, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(values) {
            *out = (*value as f32).to_ne_bytes();
        }
        bytes
    }
}

#[derive(Default)]
pub(crate) struct Sprites {
    text: Text,
    cache: Cache,
    pictures: Pictures,
}

impl Sprites {
    pub fn forget(&mut self) {
        self.cache.clear();
    }

    pub fn annotation(
        &mut self,
        gpu: &Gpu,
        layer: &AnnotationLayer,
        clip: Option<Clip>,
    ) -> Result<Option<Placed>, ComposeError> {
        let (at, scale) = (layer.page_origin, layer.page_scale);
        if !shown(&[at.x, at.y], scale, layer.opacity)? {
            return Ok(None);
        }
        let size = step(scale);
        let content = Content::Shape(layer.shape.clone());
        let sprite = self.cache.get(gpu, content, size, || {
            paint(&draw_list(&self.text, layer.shape.clone()), size)
        })?;
        Ok(sprite.map(|sprite| Placed {
            multiply: layer.shape.is_highlighter(),
            clip,
            ..Placed::new(sprite, at, scale, layer.opacity)
        }))
    }

    pub fn cursor(
        &mut self,
        gpu: &Gpu,
        layer: &CursorLayer,
        pictures: &[CursorPicture<'_>],
    ) -> Result<Option<Placed>, ComposeError> {
        let at = layer.hotspot;
        if !shown(&[at.x, at.y], layer.height, layer.opacity)? {
            return Ok(None);
        }
        let smeared = |placed: Option<Placed>| {
            let smear = |p: Placed| {
                Ok(Placed {
                    smear: Smear::new(layer.blur, p.bounds())?,
                    ..p
                })
            };
            placed.map(smear).transpose()
        };
        let given = pictures
            .iter()
            .find(|p| p.source == layer.source && p.shape == layer.shape);
        let Some(picture) = given else {
            let scale = layer.height / GRID;
            let (cursor, size) = (BuiltIn::named(&layer.shape), step(scale));
            let content = Content::BuiltInCursor(cursor);
            let sprite = self
                .cache
                .get(gpu, content, size, || paint(&cursor.draw_list(), size))?;
            return smeared(sprite.map(|sprite| Placed::new(sprite, at, scale, layer.opacity)));
        };
        picture.check(gpu.limits.max_texture_dimension_2d)?;
        let bad = || ComposeError::BadPicture("the cursor has the wrong length");
        let image = IntSize::from_wh(picture.width, picture.height)
            .and_then(|size| Pixmap::from_vec(picture.pixels.to_vec(), size))
            .ok_or_else(bad)?;
        let scale = layer.height / f64::from(picture.height);
        let size = step(scale).min(1.0);
        let content = Content::Cursor(image.clone());
        let sprite = self.cache.get(gpu, content, size, || {
            let side = |length: u32| ((f64::from(length) * size).round() as u32).max(1);
            let mut pixels =
                Pixmap::new(side(picture.width), side(picture.height)).ok_or_else(bad)?;
            resize_premultiplied(&image, &mut pixels, None).ok_or_else(bad)?;
            Ok(Some(Painted {
                pixels,
                origin: [-picture.hotspot.x * size, -picture.hotspot.y * size],
                scale: size,
            }))
        })?;
        smeared(sprite.map(|sprite| Placed::new(sprite, at, scale, layer.opacity)))
    }

    pub fn title(&mut self, gpu: &Gpu, layer: &TitleLayer) -> Result<Option<Placed>, ComposeError> {
        let (at, scale) = (layer.anchor.point, layer.text_scale);
        if !shown(&[at.x, at.y], scale, layer.opacity)? {
            return Ok(None);
        }
        let props = &layer.text;
        let content = Content::Text(props.clone());
        let sprite = self.cache.get(gpu, content, scale, || {
            let shape = AnnoShape::new(0.0, 0.0, ShapeKind::Text(props.clone()));
            paint(&draw_list(&self.text, shape), scale)
        })?;
        let pad = props.box_padding();
        let at = zero_point(layer.anchor, self.text.measure(props), (pad, pad), scale);
        Ok(sprite.map(|sprite| Placed::new(sprite, at, scale, layer.opacity)))
    }

    pub fn keys(
        &mut self,
        gpu: &Gpu,
        layer: &KeysLayer,
        canvas_width: u32,
    ) -> Result<Option<Placed>, ComposeError> {
        let at = layer.anchor.point;
        if !shown(&[at.x, at.y], layer.height, layer.opacity)? || layer.keys.is_empty() {
            return Ok(None);
        }
        let keys = Keys::new(&layer.keys, layer.height, canvas_width, &self.text.0);
        let scale = keys.fit(canvas_width);
        let content = Content::Keys(keys.shown.clone());
        let sprite = self.cache.get(gpu, content, layer.height * scale, || {
            paint(&keys.draw_list(), scale)
        })?;
        let at = zero_point(layer.anchor, keys.size, (0.0, 0.0), scale);
        Ok(sprite.map(|sprite| Placed::new(sprite, at, scale, layer.opacity)))
    }

    pub fn caption(
        &mut self,
        gpu: &Gpu,
        layer: &CaptionLayer,
        canvas_width: u32,
    ) -> Result<Option<Placed>, ComposeError> {
        let at = layer.anchor.point;
        if !shown(&[at.x, at.y], layer.font_size, layer.opacity)? {
            return Ok(None);
        }
        let caption = captions::Caption::new(layer, &self.text.0);
        let scale = caption.fit(canvas_width);
        let sprite = self
            .cache
            .get(gpu, Content::Caption(caption.content()), scale, || {
                paint(&caption.draw_list(&self.text.0), scale)
            })?;
        let at = zero_point(layer.anchor, caption.size(), caption.padding(), scale);
        Ok(sprite.map(|sprite| Placed::new(sprite, at, scale, layer.opacity)))
    }

    pub fn watermark(
        &mut self,
        gpu: &Gpu,
        layer: &WatermarkLayer,
    ) -> Result<Option<Placed>, ComposeError> {
        let at = layer.anchor.point;
        if !shown(&[at.x, at.y], layer.width, layer.opacity)? {
            return Ok(None);
        }
        let width = layer.width.round().max(1.0);
        let cut = Cut {
            path: layer.image.clone(),
            part: UnitRect::FULL,
            width,
            height: None,
            scale: 1.0,
        };
        Ok(self.picture(gpu, &cut)?.map(|sprite| {
            let size = Size::new(width, f64::from(sprite.texture.height()) / sprite.scale);
            let at = zero_point(layer.anchor, size, (0.0, 0.0), 1.0);
            Placed::new(sprite, at, 1.0, layer.opacity)
        }))
    }

    pub fn image(
        &mut self,
        gpu: &Gpu,
        layer: &ImageLayer,
        scale: f64,
        canvas: (u32, u32),
    ) -> Result<Option<Placed>, ComposeError> {
        let (place, crop) = (layer.place, layer.crop);
        let numbers = [
            place.x0,
            place.y0,
            place.x1,
            place.y1,
            crop.x,
            crop.y,
            crop.w,
            crop.h,
            layer.corner_radius,
        ];
        let smallest = place.width().min(place.height()).min(crop.w).min(crop.h);
        if !shown(&numbers, smallest, layer.opacity)? {
            return Ok(None);
        }
        let Some((place, seen)) = seen(place, canvas) else {
            return Ok(None);
        };
        let cut = Cut {
            path: layer.image.clone(),
            part: part_of(layer, place, seen),
            width: seen.width(),
            height: Some(seen.height()),
            scale,
        };
        let sprite = self.picture(gpu, &cut)?;
        Ok(sprite.map(|sprite| Placed {
            clip: Some(Clip::new(place, layer.corner_radius)),
            ..Placed::new(sprite, seen.origin(), 1.0, layer.opacity)
        }))
    }

    fn picture(&mut self, gpu: &Gpu, cut: &Cut) -> Result<Option<Sprite>, ComposeError> {
        let pictures = &mut self.pictures;
        let content = Content::Picture(cut.clone());
        self.cache
            .get(gpu, content, 1.0, || pictures.paint(cut).map(Some))
    }
}

fn shown(place: &[f64], size: f64, opacity: f64) -> Result<bool, ComposeError> {
    if !place.iter().chain([&size, &opacity]).all(|v| v.is_finite()) {
        return Err(ComposeError::NotFinite);
    }
    Ok(size > 0.0 && opacity > 0.0)
}

fn step(scale: f64) -> f64 {
    ((scale.log2() * STEPS_PER_DOUBLING).ceil() / STEPS_PER_DOUBLING).exp2()
}

// On a whole pixel, so that still text stays sharp.
fn zero_point(anchor: Anchor, size: Size, padding: (f64, f64), scale: f64) -> Point {
    let start = |at: f64, factor: f64, length: f64, padding: f64| {
        (at - factor * (length + 2.0 * padding) * scale + padding * scale).round()
    };
    Point::new(
        start(anchor.point.x, anchor.at.x_factor(), size.width, padding.0),
        start(anchor.point.y, anchor.at.y_factor(), size.height, padding.1),
    )
}

fn draw_list(text: &Text, shape: AnnoShape) -> DrawList {
    let model = AnnotationDocument {
        shapes: vec![shape],
        ..AnnotationDocument::default()
    };
    let doc = Document::new(model, Box::new(text.clone()));
    build_draw_list(&doc, &BuildContext::new(text))
}
