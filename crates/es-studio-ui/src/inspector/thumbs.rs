use super::Inspector;
use es_store::wallpapers::{self, BUILT_IN};
use gpui::{AppContext, Context, RenderImage};
use image::Frame;
use image::imageops::FilterType;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Twice a tile of three in a row, so that it stays sharp on a 2× display.
const THUMB: (u32, u32) = (172, 128);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Source {
    BuiltIn(usize),
    File(PathBuf),
}

#[derive(Clone)]
pub(super) enum Thumb {
    Loading,
    Ready(Arc<RenderImage>),
    Missing,
}

#[derive(Default)]
pub(super) struct Thumbs(HashMap<Source, Thumb>);

impl Thumbs {
    pub fn get(&self, source: &Source) -> Thumb {
        self.0.get(source).cloned().unwrap_or(Thumb::Loading)
    }

    pub fn forget(&mut self, source: &Source) {
        self.0.remove(source);
    }
}

impl Inspector {
    pub(super) fn load_thumbs(&mut self, sources: Vec<Source>, cx: &mut Context<Self>) {
        for source in sources {
            if self.thumbs.0.contains_key(&source) {
                continue;
            }
            self.thumbs.0.insert(source.clone(), Thumb::Loading);
            let made = source.clone();
            let making = cx.background_spawn(async move { thumb(&made) });
            cx.spawn(async move |this, cx| {
                let thumb = making.await.map_or(Thumb::Missing, Thumb::Ready);
                let _ = this.update(cx, |this, cx| {
                    this.thumbs.0.insert(source, thumb);
                    cx.notify();
                });
            })
            .detach();
        }
    }
}

fn thumb(source: &Source) -> Option<Arc<RenderImage>> {
    let image = match source {
        Source::BuiltIn(i) => image::load_from_memory(BUILT_IN.get(*i)?.bytes()).ok()?,
        Source::File(path) => es_store::decode::image_from_memory(&wallpapers::read(path)?).ok()?,
    };
    let filled = image.resize_to_fill(THUMB.0, THUMB.1, FilterType::Triangle);
    let mut pixels = filled.into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([Frame::new(pixels)])))
}
