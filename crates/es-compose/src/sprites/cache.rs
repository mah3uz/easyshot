use super::paint::Painted;
use super::pictures::Cut;
use crate::cursor::BuiltIn;
use crate::error::ComposeError;
use crate::gpu::Gpu;
use es_model::shape::{AnnoShape, TextProps};
use es_model::studio::CaptionLayer;
use tiny_skia::Pixmap;

const MAX_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Content {
    Shape(AnnoShape),
    Text(TextProps),
    Caption(CaptionLayer),
    Picture(Cut),
    Keys(Vec<String>),
    Cursor(Pixmap),
    BuiltInCursor(BuiltIn),
}

#[derive(Debug, Clone)]
pub(super) struct Sprite {
    pub texture: wgpu::Texture,
    pub origin: [f64; 2],
    pub scale: f64,
}

impl Sprite {
    fn bytes(&self) -> u64 {
        u64::from(self.texture.width()) * u64::from(self.texture.height()) * 4
    }
}

struct Entry {
    content: Content,
    size: f64,
    sprite: Sprite,
}

pub(super) struct Cache {
    entries: Vec<Entry>,
    max_bytes: u64,
}

impl Default for Cache {
    fn default() -> Self {
        Self::with_limit(MAX_BYTES)
    }
}

impl Cache {
    pub fn with_limit(max_bytes: u64) -> Self {
        Self {
            entries: Vec::new(),
            max_bytes,
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn get(
        &mut self,
        gpu: &Gpu,
        content: Content,
        size: f64,
        paint: impl FnOnce() -> Result<Option<Painted>, ComposeError>,
    ) -> Result<Option<Sprite>, ComposeError> {
        let known = |e: &Entry| e.size == size && e.content == content;
        if let Some(at) = self.entries.iter().position(known) {
            self.entries[at..].rotate_left(1);
            return Ok(self.entries.last().map(|e| e.sprite.clone()));
        }
        let Some(Painted {
            pixels,
            origin,
            scale,
        }) = paint()?
        else {
            return Ok(None);
        };
        let (width, height) = (pixels.width(), pixels.height());
        let texture = gpu.sampled((width, height), wgpu::TextureFormat::Rgba8Unorm);
        gpu.upload(&texture, pixels.data(), width * 4);
        let sprite = Sprite {
            texture,
            origin,
            scale,
        };
        self.entries.push(Entry {
            content,
            size,
            sprite: sprite.clone(),
        });
        while self.entries.len() > 1 && self.bytes() > self.max_bytes {
            self.entries.remove(0);
        }
        Ok(Some(sprite))
    }

    pub fn bytes(&self) -> u64 {
        self.entries.iter().map(|e| e.sprite.bytes()).sum()
    }
}
