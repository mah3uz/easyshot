use crate::gpu::Gpu;
use es_model::background::BackgroundStyle;
use es_render::beautify::gradients::draw_background_with;
use es_render::beautify::wallpaper::decode_wallpaper;
use es_render::beautify::wallpaper_cache::WallpaperCache;
use std::path::Path;
use std::sync::Arc;
use tiny_skia::Pixmap;

struct Painted {
    style: BackgroundStyle,
    size: (u32, u32),
    texture: wgpu::Texture,
}

#[derive(Default)]
pub(crate) struct Background {
    painted: Option<Painted>,
    wallpapers: WallpaperCache,
}

impl Background {
    pub fn forget(&mut self) {
        self.painted = None;
    }

    pub fn texture(
        &mut self,
        gpu: &Gpu,
        style: &BackgroundStyle,
        size: (u32, u32),
    ) -> Option<&wgpu::Texture> {
        if *style == BackgroundStyle::None {
            return None;
        }
        let fresh = |p: &Painted| p.size == size && p.style == *style;
        if !self.painted.as_ref().is_some_and(fresh) {
            let mut pixels = Pixmap::new(size.0, size.1)?;
            let wallpaper = match style {
                BackgroundStyle::Wallpaper { path } => self.wallpaper(path, size),
                _ => None,
            };
            draw_background_with(&mut pixels, style, wallpaper.as_deref());
            let texture = gpu.sampled(size, wgpu::TextureFormat::Rgba8Unorm);
            gpu.upload(&texture, pixels.data(), size.0 * 4);
            self.painted = Some(Painted {
                style: style.clone(),
                size,
                texture,
            });
        }
        self.painted.as_ref().map(|p| &p.texture)
    }

    fn wallpaper(&self, path: &Path, size: (u32, u32)) -> Option<Arc<Pixmap>> {
        let image = self.wallpapers.get(path, size, || {
            std::fs::read(path)
                .ok()
                .and_then(|bytes| decode_wallpaper(&bytes))
        });
        if image.is_none() {
            tracing::warn!(path = %path.display(), "the wallpaper could not be read");
        }
        image
    }
}
