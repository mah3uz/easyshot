use super::paint::{MAX_SIDE, Painted};
use crate::error::ComposeError;
use es_geom::Rect;
use es_model::studio::{FramePlan, ImageLayer, UnitRect};
use es_render::beautify::wallpaper_cache::WallpaperCache;
use es_render::image_ops::resize_premultiplied;
use es_render::picture::{PictureFile, PictureProblem};
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_skia::Pixmap;

/// For the images of one frame together, so that they never push each other out of the cache.
const MAX_IMAGE_BYTES: f64 = 192.0 * 1024.0 * 1024.0;

/// Time and length; the time is that of any change, so that new permissions count too.
type Stamp = Option<(i64, i64, u64)>;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cut {
    pub path: PathBuf,
    pub part: UnitRect,
    pub width: f64,
    /// As the shape of the picture gives it when there is none.
    pub height: Option<f64>,
    pub scale: f64,
}

#[derive(Default)]
pub(super) struct Pictures {
    read: WallpaperCache,
    unusable: HashMap<PathBuf, (Stamp, PictureProblem)>,
}

impl Pictures {
    pub fn paint(&mut self, cut: &Cut) -> Result<Painted, ComposeError> {
        let problem = |why| ComposeError::Picture {
            path: cut.path.clone(),
            why,
        };
        let part = cut.part;
        let whole = |length: f64, part: f64| (length * cut.scale / part).ceil() as u32;
        let cover = (
            whole(cut.width, part.w),
            cut.height.map_or(1, |height| whole(height, part.h)),
        );
        let image = self.get(&cut.path, cover).map_err(problem)?;
        let (w, h) = (f64::from(image.width()), f64::from(image.height()));
        let height = cut.height;
        let height = height.unwrap_or(cut.width * (part.h * h) / (part.w * w));
        let scale = cut.scale.min(MAX_SIDE / cut.width.max(height));
        let side = |length: f64| ((length * scale).round() as u32).max(1);
        let (x, y) = (part.x * w, part.y * h);
        let crop = (x, y, (part.w * w).min(w - x), (part.h * h).min(h - y));
        let pixels = Pixmap::new(side(cut.width), side(height)).and_then(|mut pixels| {
            resize_premultiplied(&image, &mut pixels, Some(crop))?;
            Some(pixels)
        });
        Ok(Painted {
            pixels: pixels.ok_or(problem(PictureProblem::Damaged))?,
            origin: [0.0; 2],
            scale,
        })
    }

    fn get(&mut self, path: &Path, cover: (u32, u32)) -> Result<Arc<Pixmap>, PictureProblem> {
        let stamp = stamp(path);
        let known = self.unusable.get(path).filter(|(at, _)| *at == stamp);
        if let Some((_, why)) = known {
            return Err(*why);
        }
        let mut why = PictureProblem::Damaged;
        let load = || read(path).inspect_err(|e| why = *e).ok();
        if let Some(image) = self.read.get(path, cover, load) {
            self.unusable.remove(path);
            return Ok(image);
        }
        tracing::warn!(path = %path.display(), %why, "a picture cannot be used");
        self.unusable.insert(path.to_owned(), (stamp, why));
        Err(why)
    }
}

fn stamp(path: &Path) -> Stamp {
    let file = std::fs::metadata(path).ok()?;
    Some((file.ctime(), file.ctime_nsec(), file.len()))
}

fn read(path: &Path) -> Result<Pixmap, PictureProblem> {
    PictureFile::open(path)?.read()
}

pub fn check_picture(path: &Path) -> Result<(), ComposeError> {
    read(path).map(drop).map_err(|why| ComposeError::Picture {
        path: path.to_owned(),
        why,
    })
}

/// The place on whole pixels, which keeps the edges sharp, and the part of it inside the frame.
pub(super) fn seen(place: Rect, (width, height): (u32, u32)) -> Option<(Rect, Rect)> {
    let (x, y) = (place.x0.round(), place.y0.round());
    let (right, bottom) = (place.x1.round(), place.y1.round());
    let place = Rect::new(x, y, right.max(x + 1.0), bottom.max(y + 1.0));
    let seen = place.intersect(Rect::new(0.0, 0.0, width.into(), height.into()));
    (seen.width() > 0.0 && seen.height() > 0.0).then_some((place, seen))
}

pub(super) fn part_of(layer: &ImageLayer, place: Rect, seen: Rect) -> UnitRect {
    let crop = layer.crop;
    let (across, down) = (crop.w / place.width(), crop.h / place.height());
    UnitRect {
        x: crop.x + (seen.x0 - place.x0) * across,
        y: crop.y + (seen.y0 - place.y0) * down,
        w: seen.width() * across,
        h: seen.height() * down,
    }
}

/// Below 1 only when the images of the frame would take too much graphics memory at full size.
pub(crate) fn image_scale(plan: &FramePlan) -> f64 {
    let shown = plan.images.iter().filter(|i| i.opacity > 0.0);
    let areas = shown.filter_map(|i| Some(seen(i.place, (plan.width, plan.height))?.1.area()));
    (MAX_IMAGE_BYTES / (4.0 * areas.sum::<f64>()))
        .sqrt()
        .min(1.0)
}
