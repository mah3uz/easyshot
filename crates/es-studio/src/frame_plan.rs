use crate::TimeMap;
use crate::captions::Captions;
use crate::motion::{Motion, REFERENCE_SHORT_SIDE, SourceRecords, ramp};
use es_geom::{Point, Rect};
use es_model::background::Alignment;
use es_model::studio::{
    Anchor, Annotation, AnnotationLayer, EditDocument, FramePlan, FrameRate, HighlightLayer,
    ImageLayer, ImagePiece, ImagePlace, Mask, MaskEffect, MaskLayer, MaskPaint, SourceSpan, Ticks,
    TitleCard, TitleLayer, Transcript, UnitRect, VideoLayer, Watermark, WatermarkLayer,
};
use es_render::effects::effective_sigma;
use std::collections::HashSet;
use std::ops::Range;
use std::path::Path;

const LONG_SIDE_CAP: f64 = 4096.0;
pub(crate) const EDGE_MARGIN: f64 = 40.0;

pub(crate) fn frame_ratio(doc: &EditDocument) -> f64 {
    let crop = doc.crop.unwrap_or(UnitRect::FULL);
    let first = doc.sources.first();
    doc.style
        .aspect
        .value()
        .or_else(|| first.map(|s| f64::from(s.width) * crop.w / (f64::from(s.height) * crop.h)))
        .unwrap_or(16.0 / 9.0)
}

/// The rectangle an image takes in a frame of this size, and the part of the image that fills it.
pub fn image_rect(image: &ImagePiece, frame: (u32, u32)) -> (Rect, UnitRect) {
    let (width, height) = (f64::from(frame.0), f64::from(frame.1));
    let whole = Rect::new(0.0, 0.0, width, height);
    let ratio = image.ratio();
    let to_frame = ratio * height / width;
    let around = |x: f64, y: f64, w: f64, h: f64| {
        Rect::new(x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0)
    };
    match image.place {
        ImagePlace::Free { x, y, width: part } => {
            let w = part * width;
            (around(x * width, y * height, w, w / ratio), UnitRect::FULL)
        }
        ImagePlace::Fit => {
            let w = width * to_frame.min(1.0);
            let place = around(width / 2.0, height / 2.0, w, w / ratio);
            (place, UnitRect::FULL)
        }
        ImagePlace::Fill => {
            let (w, h) = ((1.0 / to_frame).min(1.0), to_frame.min(1.0));
            let (x, y) = ((1.0 - w) / 2.0, (1.0 - h) / 2.0);
            (whole, UnitRect { x, y, w, h })
        }
    }
}

pub fn set_image_file(images: &mut [ImagePiece], lost: &Path, path: &Path, size: (u32, u32)) {
    for image in images.iter_mut().filter(|i| i.path == lost) {
        image.path = path.to_path_buf();
        (image.width, image.height) = size;
    }
}

pub fn frame_size(doc: &EditDocument, short_side: u32) -> (u32, u32) {
    let ratio = frame_ratio(doc);
    let stretch = ratio.max(1.0 / ratio);
    let short = f64::from(short_side).min(LONG_SIDE_CAP / stretch);
    let even = |v: f64| ((v / 2.0).round() as u32 * 2).max(2);
    let (short, long) = (even(short), even(short * stretch));
    if ratio >= 1.0 {
        (long, short)
    } else {
        (short, long)
    }
}

struct Timed<T> {
    item: T,
    stretches: Vec<Range<i64>>,
}

fn timed<T: Clone>(map: &TimeMap, items: &[T], span: impl Fn(&T) -> SourceSpan) -> Vec<Timed<T>> {
    items
        .iter()
        .map(|item| {
            let mut stretches: Vec<Range<i64>> = Vec::new();
            for frames in map.spans_of(span(item)) {
                match stretches.last_mut() {
                    Some(last) if last.end == frames.start => last.end = frames.end,
                    _ => stretches.push(frames),
                }
            }
            Timed {
                item: item.clone(),
                stretches,
            }
        })
        .collect()
}

/// Halves that meet inside a frame share it out: the frame is in one of them, never in both.
pub fn image_frames(fps: FrameRate, image: &ImagePiece) -> Range<i64> {
    fps.nearest_frame(image.at)..fps.nearest_frame(image.at + image.length)
}

fn images(fps: FrameRate, doc: &EditDocument, folder: &Path) -> Vec<Timed<ImagePiece>> {
    let images = doc.images.iter().cloned().map(|mut item| {
        item.path = folder.join(&item.path);
        let frames = image_frames(fps, &item);
        Timed {
            item,
            stretches: vec![frames],
        }
    });
    images.collect()
}

impl<T> Timed<T> {
    fn stretch(&self, frame: i64) -> Option<&Range<i64>> {
        self.stretches.iter().find(|s| s.contains(&frame))
    }
}

fn faded(fps: FrameRate, stretch: &Range<i64>, frame: i64, fade_in: Ticks, fade_out: Ticks) -> f64 {
    let at = |frame| fps.frame_start(frame);
    let length = at(stretch.end) - at(stretch.start);
    let (mut fade_in, mut fade_out) = (fade_in, fade_out);
    let both = i128::from(fade_in.0) + i128::from(fade_out.0);
    if both > i128::from(length.0) {
        fade_in = Ticks((i128::from(length.0) * i128::from(fade_in.0) / both) as i64);
        fade_out = length - fade_in;
    }
    ramp(at(frame) - at(stretch.start), fade_in).min(ramp(at(stretch.end) - at(frame), fade_out))
}

pub struct Planner {
    map: TimeMap,
    motion: Motion,
    size: (u32, u32),
    background: es_model::background::BackgroundStyle,
    watermark: Option<Watermark>,
    pictures: Vec<(es_model::studio::SourceId, f64, f64)>,
    masks: Vec<Timed<Mask>>,
    annotations: Vec<Timed<Annotation>>,
    titles: Vec<Timed<TitleCard>>,
    images: Vec<Timed<ImagePiece>>,
    captions: Option<Captions>,
}

impl Planner {
    pub fn new(
        doc: &EditDocument,
        records: &[SourceRecords<'_>],
        size: (u32, u32),
        folder: &Path,
    ) -> Planner {
        let map = TimeMap::new(doc);
        let watermark = doc.style.watermark.clone().map(|mut w| {
            w.image = folder.join(&w.image);
            w
        });
        Planner {
            motion: Motion::new(doc, &map, records, size),
            size,
            background: doc.style.background.clone(),
            watermark,
            pictures: doc
                .sources
                .iter()
                .map(|s| (s.id, f64::from(s.width), f64::from(s.height)))
                .collect(),
            masks: timed(&map, &doc.masks, |m| m.span),
            annotations: timed(&map, &doc.annotations, |a| a.span),
            titles: timed(&map, &doc.title_cards, |t| t.span),
            images: images(map.fps(), doc, folder),
            captions: None,
            map,
        }
    }

    pub fn with_captions(mut self, doc: &EditDocument, transcript: &Transcript) -> Planner {
        let is_shown = doc.captions.enabled;
        self.captions = is_shown.then(|| Captions::new(doc, &self.map, transcript));
        self
    }

    pub fn plan(&self, frame: i64) -> FramePlan {
        let mut plan = FramePlan::default();
        self.motion.fill(frame, &mut plan);
        plan.background = self.background.clone();
        if let Some(screen) = plan.screen.first().cloned() {
            self.masks(frame, &screen, &mut plan);
            self.annotations(frame, &screen, &mut plan);
        }
        plan.images = self.images(frame);
        let now = self.map.fps().frame_start(frame);
        let captions = self.captions.as_ref();
        plan.captions = captions.and_then(|c| c.layer(now, self.size, self.unit()));
        plan.title = self.title(frame);
        plan.watermark = self.watermark();
        plan
    }

    /// Every image and watermark file seen in these frames, with the first frame that shows it.
    pub fn pictures(&self, frames: Range<i64>) -> Vec<(i64, &Path)> {
        let watermark = self.watermark.iter().filter(|w| w.opacity > 0.0);
        let mut seen: Vec<(i64, &Path)> = watermark
            .map(|w| (frames.start, w.image.as_path()))
            .collect();
        for image in self.images.iter().filter(|i| i.item.opacity > 0.0) {
            let starts = image.stretches.iter().filter_map(|s| {
                let first = s.start.max(frames.start);
                (first < s.end.min(frames.end)).then_some(first)
            });
            seen.extend(starts.map(|first| (first, image.item.path.as_path())));
        }
        seen.sort_by_key(|(first, _)| *first);
        let mut known = HashSet::new();
        seen.retain(|(_, path)| known.insert(*path));
        seen
    }

    fn unit(&self) -> f64 {
        f64::from(self.size.0.min(self.size.1)) / REFERENCE_SHORT_SIDE
    }

    fn masks(&self, frame: i64, screen: &VideoLayer, plan: &mut FramePlan) {
        let (place, view) = (screen.place, screen.crop);
        let zoom = self.motion.magnification(screen);
        let short = f64::from(self.size.0.min(self.size.1));
        let mut lit = Vec::new();
        let mut strongest: f64 = 0.0;
        for timed in &self.masks {
            if timed.stretch(frame).is_none() {
                continue;
            }
            let r = timed.item.rect;
            let x = |x: f64| place.x0 + (x - view.x) / view.w * place.width();
            let y = |y: f64| place.y0 + (y - view.y) / view.h * place.height();
            let whole = Rect::new(x(r.x), y(r.y), x(r.x + r.w), y(r.y + r.h));
            let rect = whole.intersect(place);
            if rect.width() <= 0.0 || rect.height() <= 0.0 {
                continue;
            }
            let paint = match timed.item.effect {
                MaskEffect::Blur { amount } => MaskPaint::Blur {
                    radius: effective_sigma(
                        amount,
                        whole.width().min(whole.height()),
                        self.unit() * zoom,
                    ),
                },
                MaskEffect::Pixelate { block } => MaskPaint::Pixelate {
                    block: block * short * zoom,
                },
                MaskEffect::Highlight { dim } => {
                    lit.push(rect);
                    strongest = strongest.max(dim);
                    continue;
                }
            };
            plan.masks.push(MaskLayer { rect: whole, paint });
        }
        plan.highlight = (!lit.is_empty()).then_some(HighlightLayer {
            rects: lit,
            dim: strongest,
        });
    }

    fn annotations(&self, frame: i64, screen: &VideoLayer, plan: &mut FramePlan) {
        let Some(&(_, width, height)) = self.pictures.iter().find(|p| p.0 == screen.source) else {
            return;
        };
        let (place, view) = (screen.place, screen.crop);
        let scale = place.width() / (view.w * width);
        let origin = Point::new(
            place.x0 - view.x * width * scale,
            place.y0 - view.y * height * scale,
        );
        let fps = self.map.fps();
        plan.annotations = self
            .annotations
            .iter()
            .filter_map(|timed| {
                let stretch = timed.stretch(frame)?;
                let item = &timed.item;
                Some(AnnotationLayer {
                    id: item.id,
                    shape: item.shape.clone(),
                    page_origin: origin,
                    page_scale: scale,
                    opacity: faded(fps, stretch, frame, item.fade_in, item.fade_out),
                })
            })
            .collect();
    }

    fn images(&self, frame: i64) -> Vec<ImageLayer> {
        let short = f64::from(self.size.0.min(self.size.1));
        let shown = self.images.iter().filter_map(|timed| {
            let stretch = timed.stretch(frame)?;
            let item = &timed.item;
            let (place, crop) = image_rect(item, self.size);
            let roundest = place.width().min(place.height()) / 2.0;
            let fade = faded(self.map.fps(), stretch, frame, item.fade_in, item.fade_out);
            Some(ImageLayer {
                id: item.id,
                image: item.path.clone(),
                crop,
                place,
                corner_radius: (item.corners * short).min(roundest),
                opacity: item.opacity * fade,
            })
        });
        shown.collect()
    }

    fn title(&self, frame: i64) -> Option<TitleLayer> {
        let (card, stretch) = self
            .titles
            .iter()
            .rev()
            .find_map(|t| Some((&t.item, t.stretch(frame)?)))?;
        let (width, height) = (f64::from(self.size.0), f64::from(self.size.1));
        Some(TitleLayer {
            text: card.text.clone(),
            anchor: Anchor {
                point: Point::new(width / 2.0, height / 2.0),
                at: Alignment::Center,
            },
            text_scale: self.unit(),
            opacity: faded(self.map.fps(), stretch, frame, card.fade_in, card.fade_out),
        })
    }

    fn watermark(&self) -> Option<WatermarkLayer> {
        let mark = self.watermark.as_ref()?;
        let (width, height) = (f64::from(self.size.0), f64::from(self.size.1));
        let margin = EDGE_MARGIN * self.unit();
        let at = Alignment::from(mark.corner);
        Some(WatermarkLayer {
            image: mark.image.clone(),
            anchor: Anchor {
                point: Point::new(
                    margin + at.x_factor() * (width - 2.0 * margin),
                    margin + at.y_factor() * (height - 2.0 * margin),
                ),
                at,
            },
            width: mark.size * width.min(height),
            opacity: mark.opacity,
        })
    }
}
