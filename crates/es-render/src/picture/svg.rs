use super::{MAX_SIDE, PictureProblem, Result, decoder};
use image::ImageFormat;
use resvg::tiny_skia::{Pixmap as Canvas, Transform};
use resvg::usvg::{
    FontResolver, ImageHrefResolver, ImageKind, Options, Tree,
    fontdb::{Database, Family, Query},
    roxmltree::{Document, Error, ParsingOptions},
};
use std::io::{Cursor, Read};
use std::sync::{Arc, OnceLock};
use std::thread;
use tiny_skia::{IntSize, Pixmap};

const MAX_BYTES: u64 = 32 << 20;
const MAX_NODES: u32 = 200_000;
const MAX_DRAWINGS_INSIDE: usize = 3;
/// The reader and the renderer recurse into every group.
const STACK: usize = 256 << 20;
/// The long side of a 4K export, with some room to enlarge.
const DRAWN_SIDE: u32 = 4096;
/// How far the shape of the picture may be off by its sides being whole numbers.
const MAX_STRETCH: f64 = 0.001;

type Fonts = OnceLock<Arc<Database>>;

pub(super) struct Drawing(Tree);

pub(super) fn is_svg(start: &[u8]) -> bool {
    let text = String::from_utf8_lossy(start);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let signs = ["<svg", ":svg", "<!DOCTYPE svg"];
    text.starts_with('<') && signs.iter().any(|sign| text.contains(sign))
}

impl Drawing {
    pub fn read(file: impl Read) -> Result<Drawing> {
        let mut bytes = Vec::new();
        let read = file.take(MAX_BYTES + 1).read_to_end(&mut bytes);
        read.map_err(|e| PictureProblem::File(e.kind()))?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(PictureProblem::TooLarge);
        }
        apart(|| tree(&bytes, &Fonts::new(), MAX_DRAWINGS_INSIDE).map(Drawing))
    }

    fn sides(&self) -> (f64, f64) {
        let size = self.0.size();
        (size.width().into(), size.height().into())
    }

    pub fn size(&self) -> (u32, u32) {
        let (width, height) = self.sides();
        let largest = f64::from(MAX_SIDE) / width.max(height);
        let mut factor = largest.min(1.0);
        loop {
            let size = whole((width, height), factor);
            let shape = f64::from(size.0) / f64::from(size.1);
            let is_like_it = (shape * height / width - 1.0).abs() < MAX_STRETCH;
            if is_like_it || factor >= largest {
                return size;
            }
            factor = (factor * 2.0).min(largest);
        }
    }

    pub fn draw(self) -> Result<Pixmap> {
        apart(|| {
            let sides = self.sides();
            let (width, height) = whole(sides, f64::from(DRAWN_SIDE) / sides.0.max(sides.1));
            let onto = Transform::from_scale(
                (f64::from(width) / sides.0) as f32,
                (f64::from(height) / sides.1) as f32,
            );
            let mut canvas = Canvas::new(width, height).ok_or(PictureProblem::TooLarge)?;
            resvg::render(&self.0, onto, &mut canvas.as_mut());
            let size = IntSize::from_wh(width, height);
            size.and_then(|size| Pixmap::from_vec(canvas.take(), size))
                .ok_or(PictureProblem::Damaged)
        })
    }
}

fn whole((width, height): (f64, f64), factor: f64) -> (u32, u32) {
    let side = |length: f64| ((length * factor).round() as u32).clamp(1, MAX_SIDE);
    (side(width), side(height))
}

/// On a stack of its own; a panic of the reader is an error here.
fn apart<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    thread::scope(|scope| {
        let worker = thread::Builder::new().name("svg".into()).stack_size(STACK);
        let worker = worker.spawn_scoped(scope, work);
        let worker = worker.map_err(|e| PictureProblem::File(e.kind()))?;
        worker.join().unwrap_or(Err(PictureProblem::Damaged))
    })
}

fn tree(bytes: &[u8], fonts: &Fonts, may_hold: usize) -> Result<Tree> {
    let text = std::str::from_utf8(bytes).map_err(|_| PictureProblem::Damaged)?;
    let limits = ParsingOptions {
        allow_dtd: true,
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    let xml = Document::parse_with_options(text.trim_start_matches('\u{feff}'), limits);
    let xml = xml.map_err(|e| match e {
        Error::NodesLimitReached => PictureProblem::TooLarge,
        _ => PictureProblem::Damaged,
    })?;
    if xml.root_element().tag_name().name() != "svg" {
        return Err(PictureProblem::OtherKind);
    }
    let options = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(move |_, data, _| inside(data, fonts, may_hold).ok()),
            resolve_string: Box::new(|_, _| None),
        },
        font_resolver: font_resolver(fonts),
        ..Options::default()
    };
    Tree::from_xmltree(&xml, &options).map_err(|_| PictureProblem::Damaged)
}

fn inside(data: Arc<Vec<u8>>, fonts: &Fonts, may_hold: usize) -> Result<ImageKind> {
    let Ok(format) = image::guess_format(&data) else {
        let may_hold = may_hold.checked_sub(1).filter(|_| is_svg(&data));
        let may_hold = may_hold.ok_or(PictureProblem::OtherKind)?;
        return tree(&data, fonts, may_hold).map(ImageKind::SVG);
    };
    decoder(Cursor::new(&data[..]), format)?;
    match format {
        ImageFormat::Png => Ok(ImageKind::PNG(data)),
        ImageFormat::Jpeg => Ok(ImageKind::JPEG(data)),
        ImageFormat::WebP => Ok(ImageKind::WEBP(data)),
        _ => Err(PictureProblem::OtherKind),
    }
}

/// Finding the fonts of the system takes a while, so it waits for the first text.
fn font_resolver(known: &Fonts) -> FontResolver<'_> {
    let select = FontResolver::default_font_selector();
    FontResolver {
        select_font: Box::new(move |font, fonts| {
            if fonts.is_empty() {
                let installed = known.get_or_init(|| {
                    let mut fonts = Database::new();
                    fonts.load_system_fonts();
                    Arc::new(fonts)
                });
                *fonts = installed.clone();
            }
            let any = Query {
                families: &[Family::SansSerif],
                ..Query::default()
            };
            let found = select(font, fonts).or_else(|| fonts.query(&any));
            found.or_else(|| fonts.faces().next().map(|face| face.id))
        }),
        select_fallback: FontResolver::default_fallback_selector(),
    }
}
