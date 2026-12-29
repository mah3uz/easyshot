mod svg;

use crate::beautify::wallpaper::shrink;
use image::codecs::{jpeg::JpegDecoder, png::PngDecoder, webp::WebPDecoder};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, Limits, RgbaImage};
use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Seek};
use std::path::Path;
use tiny_skia::{ColorU8, IntSize, Pixmap};

pub const MAX_SIDE: u32 = 8192;
/// Enough for 16384 by 16384 pixels with 8 bits a channel.
pub const MAX_MEMORY: u64 = 1 << 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PictureProblem {
    #[error("it cannot be read: {0}")]
    File(ErrorKind),
    #[error("it is not a file")]
    NotAFile,
    #[error("it is a GIF; use a PNG, JPEG, WebP or SVG picture")]
    Gif,
    #[error("it is a moving picture; use a still one")]
    Moving,
    #[error("it is not a PNG, JPEG, WebP or SVG picture")]
    OtherKind,
    #[error("it would take too much memory to open")]
    TooLarge,
    #[error("it is damaged")]
    Damaged,
}

type Result<T> = std::result::Result<T, PictureProblem>;

pub struct PictureFile(Kind);

enum Kind {
    Pixels {
        decoder: Box<dyn ImageDecoder>,
        turn: Orientation,
    },
    Drawing(Box<svg::Drawing>),
}

impl PictureFile {
    pub fn open(path: &Path) -> Result<PictureFile> {
        let failed = |e: std::io::Error| PictureProblem::File(e.kind());
        // Opening a pipe would wait for its other end.
        if !std::fs::metadata(path).map_err(failed)?.is_file() {
            return Err(PictureProblem::NotAFile);
        }
        let file = File::open(path).map_err(failed)?;
        let length = file.metadata().map_err(failed)?.len();
        let mut file = BufReader::new(file);
        let start = file.fill_buf().map_err(failed)?;
        let Ok(format) = image::guess_format(start) else {
            if !svg::is_svg(start) {
                return Err(PictureProblem::OtherKind);
            }
            return svg::Drawing::read(file)
                .map(|drawing| PictureFile(Kind::Drawing(Box::new(drawing))));
        };
        let mut decoder = decoder(file, format)?;
        if length > MAX_MEMORY {
            return Err(PictureProblem::TooLarge);
        }
        let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
        Ok(PictureFile(Kind::Pixels { decoder, turn }))
    }

    /// The size it is shown in at first. A drawing is read with more pixels than this.
    pub fn size(&self) -> (u32, u32) {
        let (decoder, turn) = match &self.0 {
            Kind::Pixels { decoder, turn } => (decoder, turn),
            Kind::Drawing(drawing) => return drawing.size(),
        };
        let (width, height) = decoder.dimensions();
        let factor = factor(width, height).unwrap_or(1.0);
        let side = |length: u32| ((f64::from(length) * factor).round() as u32).max(1);
        let is_on_its_side = matches!(
            turn,
            Orientation::Rotate90
                | Orientation::Rotate270
                | Orientation::Rotate90FlipH
                | Orientation::Rotate270FlipH
        );
        if is_on_its_side {
            (side(height), side(width))
        } else {
            (side(width), side(height))
        }
    }

    pub fn read(self) -> Result<Pixmap> {
        let (decoder, turn) = match self.0 {
            Kind::Pixels { decoder, turn } => (decoder, turn),
            Kind::Drawing(drawing) => return drawing.draw(),
        };
        let image = DynamicImage::from_decoder(decoder).map_err(problem)?;
        let mut pixels = pixmap(image.into_rgba8())?;
        for pixel in pixels.pixels_mut() {
            let [r, g, b, a] = [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()];
            *pixel = ColorU8::from_rgba(r, g, b, a).premultiply();
        }
        if let Some(factor) = factor(pixels.width(), pixels.height()) {
            pixels = shrink(&pixels, factor).ok_or(PictureProblem::Damaged)?;
        }
        if turn == Orientation::NoTransforms {
            return Ok(pixels);
        }
        let (width, height) = (pixels.width(), pixels.height());
        let image = RgbaImage::from_raw(width, height, pixels.take());
        let mut image = DynamicImage::from(image.ok_or(PictureProblem::Damaged)?);
        image.apply_orientation(turn);
        pixmap(image.into_rgba8())
    }
}

fn decoder<'a>(
    file: impl BufRead + Seek + 'a,
    format: ImageFormat,
) -> Result<Box<dyn ImageDecoder + 'a>> {
    let mut limits = Limits::no_limits();
    limits.max_alloc = Some(MAX_MEMORY);
    let decoder: Box<dyn ImageDecoder> = match format {
        ImageFormat::Png => {
            let png = PngDecoder::with_limits(file, limits).map_err(problem)?;
            still(png.is_apng().map_err(problem)?)?;
            Box::new(png)
        }
        ImageFormat::WebP => {
            let webp = WebPDecoder::new(file).map_err(problem)?;
            still(webp.has_animation())?;
            Box::new(webp)
        }
        ImageFormat::Jpeg => Box::new(JpegDecoder::new(file).map_err(problem)?),
        ImageFormat::Gif => return Err(PictureProblem::Gif),
        _ => return Err(PictureProblem::OtherKind),
    };
    let (width, height) = decoder.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 {
        return Err(PictureProblem::Damaged);
    }
    if pixels.saturating_mul(4).max(decoder.total_bytes()) > MAX_MEMORY {
        return Err(PictureProblem::TooLarge);
    }
    Ok(decoder)
}

fn pixmap(image: RgbaImage) -> Result<Pixmap> {
    let size = IntSize::from_wh(image.width(), image.height());
    size.and_then(|size| Pixmap::from_vec(image.into_raw(), size))
        .ok_or(PictureProblem::Damaged)
}

fn factor(width: u32, height: u32) -> Option<f64> {
    let longest = width.max(height);
    (longest > MAX_SIDE).then(|| f64::from(MAX_SIDE) / f64::from(longest))
}

fn still(moves: bool) -> Result<()> {
    if moves {
        Err(PictureProblem::Moving)
    } else {
        Ok(())
    }
}

fn problem(error: ImageError) -> PictureProblem {
    match error {
        ImageError::Limits(_) => PictureProblem::TooLarge,
        ImageError::IoError(e) if e.kind() != ErrorKind::UnexpectedEof => {
            PictureProblem::File(e.kind())
        }
        _ => PictureProblem::Damaged,
    }
}
