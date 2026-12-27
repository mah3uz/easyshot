use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::budget::Lease;
pub use es_store::wallpapers::{BUILT_IN, built_in_or_file as wallpaper_bytes};
use gpui::{Context, RenderImage};
use image::{DynamicImage, Frame, imageops::FilterType};

/// Twice a built-in tile, so the thumbnail stays sharp on a 2× display.
const THUMB: (u32, u32) = (216, 160);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    BuiltIn(usize),
    File(PathBuf),
}

#[derive(Clone)]
pub enum Thumb {
    Loading,
    Ready(Arc<RenderImage>),
    Missing,
    Unreadable,
}

/// Wallpaper thumbnails, decoded off the main thread and kept for the life of the inspector.
#[derive(Default)]
pub struct WallpaperCache {
    thumbs: HashMap<Source, Thumb>,
}

impl WallpaperCache {
    pub fn get(&self, source: &Source) -> Thumb {
        self.thumbs.get(source).cloned().unwrap_or(Thumb::Loading)
    }

    pub fn is_ready(&self, source: &Source) -> bool {
        !matches!(self.get(source), Thumb::Loading)
    }

    /// Starts decoding the sources not seen yet; observers hear when each one lands.
    pub fn request(&mut self, sources: impl IntoIterator<Item = Source>, cx: &mut Context<Self>) {
        let lease = Lease::new(cx.entity_id().as_u64());
        for name in lease.evicted(cx, "thumb/") {
            self.thumbs.retain(|source, _| thumb_name(source) != name);
        }
        for source in sources {
            if self.thumbs.contains_key(&source) {
                continue;
            }
            self.thumbs.insert(source.clone(), Thumb::Loading);
            let job = source.clone();
            let decoding = cx
                .background_executor()
                .spawn(async move { thumbnail(&job) });
            cx.spawn(async move |this, cx| {
                let thumb = decoding.await;
                let _ = this.update(cx, |cache, cx| {
                    if let Thumb::Ready(image) = &thumb {
                        Lease::new(cx.entity_id().as_u64()).hold(cx, &thumb_name(&source), image);
                    }
                    cache.thumbs.insert(source, thumb);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// A file chosen again after it went missing is decoded afresh.
    pub fn forget(&mut self, path: &Path) {
        self.thumbs.remove(&Source::File(path.to_path_buf()));
    }
}

fn thumb_name(source: &Source) -> String {
    format!("thumb/{source:?}")
}

fn thumbnail(source: &Source) -> Thumb {
    let decoded = match source {
        Source::BuiltIn(i) => BUILT_IN
            .get(*i)
            .and_then(|b| image::load_from_memory(b.bytes()).ok()),
        Source::File(path) if !path.exists() => return Thumb::Missing,
        Source::File(path) => es_store::wallpapers::read(path)
            .and_then(|bytes| es_store::decode::image_from_memory(&bytes).ok()),
    };
    decoded
        .and_then(|image| render_image(&image))
        .map_or(Thumb::Unreadable, Thumb::Ready)
}

/// Cropped to the tile's shape so it fills the tile like the wallpaper fills the canvas.
fn render_image(image: &DynamicImage) -> Option<Arc<RenderImage>> {
    let mut bgra = image
        .resize_to_fill(THUMB.0, THUMB.1, FilterType::Triangle)
        .into_rgba8();
    for px in bgra.pixels_mut() {
        px.0.swap(0, 2);
    }
    (bgra.width() > 0).then(|| Arc::new(RenderImage::new([Frame::new(bgra)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_or_a_missing_file_gives_no_wallpaper() {
        assert!(wallpaper_bytes(Path::new("/dev/zero")).is_none());
        assert!(wallpaper_bytes(Path::new("/nonexistent/private.png")).is_none());
        assert!(matches!(
            thumbnail(&Source::File("/dev/zero".into())),
            Thumb::Unreadable
        ));
    }
}
