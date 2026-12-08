use super::EditorWindow;
use crate::strings::fl;
use es_geom::{Point, Size};
use es_model::{AnnoShape, ShapeKind, shape::ImageProps};
use futures::{FutureExt, future::Shared};
use gpui::{AppContext, ClipboardEntry, ClipboardItem, Context, ExternalPaths, Task, Window};
use image::{ImageEncoder, ImageReader, codecs::png::PngEncoder};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::Cursor,
    path::PathBuf,
    sync::Arc,
};

pub(super) type ClipboardSnapshot = Shared<Task<u64>>;

fn fingerprint(item: Option<&ClipboardItem>) -> u64 {
    let mut hash = DefaultHasher::new();
    if let Some(item) = item {
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(image) => image.id().hash(&mut hash),
                ClipboardEntry::ExternalPaths(paths) => paths.paths().hash(&mut hash),
                ClipboardEntry::String(_) => {}
            }
        }
    }
    hash.finish()
}

enum Input {
    File(PathBuf),
    Clipboard(Vec<u8>),
}

struct Imported {
    size: Size,
    png: Arc<Vec<u8>>,
}

impl Input {
    fn read(self) -> Option<Imported> {
        let reader = match self {
            Self::File(path) => ImageReader::open(path).ok()?.with_guessed_format().ok()?,
            Self::Clipboard(bytes) => {
                return decode(
                    ImageReader::new(Cursor::new(bytes))
                        .with_guessed_format()
                        .ok()?,
                );
            }
        };
        decode(reader)
    }
}

fn decode(reader: ImageReader<impl std::io::BufRead + std::io::Seek>) -> Option<Imported> {
    let mut reader = reader;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let rgba = reader.decode().ok()?.into_rgba8();
    let (w, h) = rgba.dimensions();
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(rgba.as_raw(), w, h, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(Imported {
        size: Size::new(f64::from(w), f64::from(h)),
        png: Arc::new(png),
    })
}

impl EditorWindow {
    pub(super) fn drop_images(
        &mut self,
        paths: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(canvas) = self.canvas() else { return };
        let at = canvas
            .read(cx)
            .image_import_point(window.mouse_position(), cx);
        let sources = paths.paths().iter().cloned().map(Input::File).collect();
        self.import_images(sources, Some(at), cx);
    }

    pub(crate) fn copy_shapes(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        let doc = session.doc.clone();
        if doc.read(cx).editor().selected_ids().is_empty() {
            return;
        }
        doc.update(cx, |d, cx| d.apply(cx, |e| e.copy_shapes()));
        let clipboard = cx.read_from_clipboard_async();
        self.copied_shape_clipboard = Some(
            cx.spawn(async move |_, _| fingerprint(clipboard.await.ok().flatten().as_ref()))
                .shared(),
        );
    }

    pub(crate) fn paste_images(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        let doc = session.doc.clone();
        let clipboard = cx.read_from_clipboard_async();
        let last_shape_copy = self.copied_shape_clipboard.clone();
        cx.spawn(async move |this, cx| {
            let item = clipboard.await.ok().flatten();
            let use_shape_clipboard = match last_shape_copy {
                Some(copied) => copied.await == fingerprint(item.as_ref()),
                None => false,
            };
            let mut images = Vec::new();
            let mut files = Vec::new();
            if let Some(item) = item.filter(|_| !use_shape_clipboard) {
                for entry in item.into_entries() {
                    match entry {
                        ClipboardEntry::Image(image) => images.push(Input::Clipboard(image.bytes)),
                        ClipboardEntry::ExternalPaths(paths) => {
                            files.extend(paths.0.into_iter().map(Input::File));
                        }
                        ClipboardEntry::String(_) => {}
                    }
                }
            }
            // Some clipboard providers offer a raster and a file for the same image.
            let sources = if images.is_empty() { files } else { images };
            let _ = this.update(cx, |editor, cx| {
                let Some(session) = editor.session() else {
                    return;
                };
                if session.doc != doc
                    || session.io.read(cx).prompt_open()
                    || session.crop.read(cx).is_cropping()
                {
                    return;
                }
                if sources.is_empty() {
                    doc.update(cx, |d, cx| d.apply(cx, |e| e.paste_shapes(None)));
                } else {
                    editor.import_images(sources, None, cx);
                }
            });
        })
        .detach();
    }

    fn import_images(&mut self, sources: Vec<Input>, at: Option<Point>, cx: &mut Context<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        if session.io.read(cx).prompt_open()
            || session.crop.read(cx).is_cropping()
            || sources.is_empty()
        {
            return;
        }
        let doc = session.doc.clone();
        let read = cx.background_spawn(async move {
            sources
                .into_iter()
                .filter_map(Input::read)
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let images = read.await;
            let _ = this.update(cx, |editor, cx| {
                let Some(session) = editor.session() else {
                    return;
                };
                if session.doc != doc
                    || session.io.read(cx).prompt_open()
                    || session.crop.read(cx).is_cropping()
                {
                    return;
                }
                if images.is_empty() {
                    editor.error = Some(fl!("editor-error-import-image").into());
                    cx.notify();
                    return;
                }
                let crop = session.crop.clone();
                editor.error = None;
                let model = doc.read(cx);
                let size = model.image_size();
                let first = !model
                    .editor()
                    .doc()
                    .shapes()
                    .iter()
                    .any(|shape| matches!(shape.kind, ShapeKind::Image(_)));
                let at = at
                    .filter(|p| es_geom::Rect::from_origin_size(Point::ORIGIN, size).contains(*p));
                if first {
                    doc.update(cx, |d, cx| {
                        d.apply(cx, |e| {
                            e.set_collage_stroke_edge(size.width.max(size.height));
                            es_anno::Changes::default()
                        });
                    });
                }
                if (first || at.is_none() || images.len() > 1)
                    && let Some((expanded, panel, origin, offset)) = expansion(size, &images, first)
                {
                    let (region, position, translation) = if images.len() == 1 && at.is_some() {
                        (size, at, offset)
                    } else {
                        (panel, None, origin)
                    };
                    let mut shapes = place(images, region, position);
                    for shape in &mut shapes {
                        shape.x += translation.x;
                        shape.y += translation.y;
                    }
                    crop.update(cx, |crop, cx| {
                        crop.add_on_expanded_canvas(expanded, offset, shapes, cx);
                    });
                } else {
                    let shapes = place(images, size, at);
                    doc.update(cx, |d, cx| d.apply(cx, |e| e.add_shapes(shapes)));
                }
            });
        })
        .detach();
    }
}

/// Append a panel along the shorter axis to keep the document practical to zoom and export.
fn expansion(
    size: Size,
    images: &[Imported],
    first: bool,
) -> Option<((u32, u32), Size, Point, Point)> {
    let columns = (images.len() as f64).sqrt().ceil() as usize;
    let rows = images.len().div_ceil(columns);
    let (w, h) = images.iter().fold((0.0_f64, 0.0_f64), |(w, h), image| {
        (w.max(image.size.width), h.max(image.size.height))
    });
    let side = size.width <= size.height;
    // Small images get a small panel. Limit large panels to the existing short edge.
    let needed = if side {
        w * columns as f64
    } else {
        h * rows as f64
    };
    let edge = (needed / 0.75).ceil().min(size.width.min(size.height));
    let (panel, origin) = if side {
        (Size::new(edge, size.height), Point::new(size.width, 0.0))
    } else {
        (Size::new(size.width, edge), Point::new(0.0, size.height))
    };
    let width = origin.x + panel.width;
    let height = origin.y + panel.height;
    const MAX_CANVAS_PIXELS: f64 = (64 * 1024 * 1024) as f64;
    let mut offset = Point::ORIGIN;
    if first {
        let side_room = (size.width * 0.8).ceil();
        let top_room = (size.height * 0.75).ceil();
        if (width + 2.0 * side_room) * (height + 2.0 * top_room) <= MAX_CANVAS_PIXELS {
            offset = Point::new(side_room, top_room);
        }
    }
    let expanded_width = width + 2.0 * offset.x;
    let expanded_height = height + 2.0 * offset.y;
    (expanded_width * expanded_height <= MAX_CANVAS_PIXELS).then_some((
        (expanded_width as u32, expanded_height as u32),
        panel,
        origin + offset.to_vec2(),
        offset,
    ))
}

/// Fit a batch into a grid, then translate that grid as close to the drop point as fits.
fn place(images: Vec<Imported>, page: Size, at: Option<Point>) -> Vec<AnnoShape> {
    let n = images.len();
    if n == 0 {
        return Vec::new();
    }
    let columns = (n as f64).sqrt().ceil() as usize;
    let rows = n.div_ceil(columns);
    let span = Size::new(page.width * 0.86, page.height * 0.86);
    let cell = Size::new(span.width / columns as f64, span.height / rows as f64);
    let center = at.unwrap_or(Point::new(page.width / 2.0, page.height / 2.0));
    let grid = Point::new(
        (center.x - span.width / 2.0).clamp(0.0, page.width - span.width),
        (center.y - span.height / 2.0).clamp(0.0, page.height - span.height),
    );
    images
        .into_iter()
        .enumerate()
        .map(|(index, image)| {
            let scale = (cell.width * 0.9 / image.size.width)
                .min(cell.height * 0.9 / image.size.height)
                .min(if n == 1 && at.is_some() { 0.5 } else { 1.0 });
            let (w, h) = (image.size.width * scale, image.size.height * scale);
            let x = if n == 1 {
                (center.x - w / 2.0).clamp(0.0, page.width - w)
            } else {
                grid.x + (index % columns) as f64 * cell.width + (cell.width - w) / 2.0
            };
            let y = if n == 1 {
                (center.y - h / 2.0).clamp(0.0, page.height - h)
            } else {
                grid.y + (index / columns) as f64 * cell.height + (cell.height - h) / 2.0
            };
            AnnoShape::new(
                x,
                y,
                ShapeKind::Image(ImageProps {
                    w,
                    h,
                    png: image.png,
                }),
            )
        })
        .collect()
}
