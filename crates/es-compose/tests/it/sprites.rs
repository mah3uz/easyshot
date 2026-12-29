use crate::captions::caption;
use crate::support::{Film, compositor, draw, layer, off, plan, rgb, whole};
use es_anno::{BuildContext, BundledText, Document, TextMeasure, build_draw_list};
use es_compose::{ComposeError, Compositor, FrameFormat, OutputFrame, PictureProblem};
use es_geom::{Affine, PVec, Point, Rect, Rgba, Size};
use es_model::background::{Alignment, BackgroundColor, BackgroundStyle};
use es_model::shape::{
    AnnoShape, ArrowProps, Arrowhead, DashStyle, DrawProps, FillStyle, GeoKind, GeoProps,
    HighlighterProps, NumberedProps, ShapeKind, TextBorder, TextProps,
};
use es_model::studio::{
    Anchor, AnnotationId, AnnotationLayer, CaptionStyle, ItemId, TitleLayer, UnitRect,
    WatermarkLayer,
};
use es_model::{AnnotationDocument, Swatch};
use es_render::encode::{PngProfile, encode_png};
use es_render::paint::{ClipShape, paint_draw_list};
use std::path::{Path, PathBuf};
use tiny_skia::{Color, Pixmap, PremultipliedColorU8};

const SIZE: (u32, u32) = (320, 200);

struct Measure(BundledText);

impl TextMeasure for Measure {
    fn measure(&self, props: &TextProps) -> Size {
        self.0.measure(props)
    }
}

pub fn swatch(red: f64, green: f64, blue: f64) -> Swatch {
    Swatch {
        red,
        green,
        blue,
        alpha: 1.0,
        ..Swatch::default()
    }
}

fn block(x: f64, y: f64, w: f64, h: f64, swatch: Swatch) -> AnnoShape {
    let props = GeoProps {
        w,
        h,
        swatch,
        fill: FillStyle::Solid,
        ..GeoProps::default()
    };
    AnnoShape::new(x, y, ShapeKind::Geo(props))
}

fn on_page(shapes: Vec<AnnoShape>, at: Point, page_scale: f64) -> Vec<AnnotationLayer> {
    (1..)
        .zip(shapes)
        .map(|(id, shape)| AnnotationLayer {
            id: AnnotationId::from_number(id),
            shape,
            page_origin: at,
            page_scale,
            opacity: 1.0,
        })
        .collect()
}

fn kinds() -> Vec<(&'static str, AnnoShape)> {
    let green = swatch(0.1, 0.7, 0.3);
    let geo = GeoProps {
        w: 150.0,
        h: 80.0,
        swatch: green.clone(),
        corner_radius: 12.0,
        ..GeoProps::default()
    };
    let arrow = ArrowProps {
        end: PVec::new(170.0, 60.0),
        bend: 25.0,
        ..ArrowProps::default()
    };
    let text = TextProps {
        text: "Click here".into(),
        font_size: 30.0,
        is_underline: true,
        ..TextProps::default()
    };
    let wave = |step: f64| {
        (0..40)
            .map(|i| f64::from(i) * step)
            .map(|x| PVec::new(x, 20.0 * (x / 12.0).sin()))
            .collect()
    };
    let at = |kind| AnnoShape::new(60.0, 50.0, kind);
    let boxed = TextProps {
        fill: Some(green.clone()),
        border: Some(TextBorder::default()),
        ..text.clone()
    };
    vec![
        ("rectangle", at(ShapeKind::Geo(geo.clone()))),
        (
            "dashed ellipse",
            at(ShapeKind::Geo(GeoProps {
                geo: GeoKind::Ellipse,
                dash: DashStyle::Dashed,
                ..geo.clone()
            })),
        ),
        (
            "turned rectangle",
            AnnoShape {
                rotation: 0.4,
                mirrored: true,
                x: 200.0,
                opacity: 0.5,
                ..at(ShapeKind::Geo(GeoProps {
                    fill: FillStyle::Solid,
                    ..geo
                }))
            },
        ),
        ("arrow", at(ShapeKind::Arrow(arrow.clone()))),
        (
            "line",
            at(ShapeKind::Arrow(ArrowProps {
                arrowhead_end: Arrowhead::None,
                dash: DashStyle::Draw,
                ..arrow
            })),
        ),
        ("text", at(ShapeKind::Text(text))),
        ("text in a box", at(ShapeKind::Text(boxed))),
        ("number", at(ShapeKind::Numbered(NumberedProps::default()))),
        (
            "freehand",
            at(ShapeKind::Draw(DrawProps {
                points: wave(4.0),
                is_complete: true,
                ..DrawProps::default()
            })),
        ),
        (
            "highlighter",
            at(ShapeKind::Highlighter(HighlighterProps {
                points: wave(5.0),
                swatch: swatch(1.0, 0.8, 0.1),
                ..HighlighterProps::default()
            })),
        ),
    ]
}

fn grey(x: u32, y: u32) -> u8 {
    (90 + (x + 2 * y) % 150) as u8
}

fn image_editors_picture(shapes: Vec<AnnoShape>) -> Pixmap {
    let mut page = Pixmap::new(SIZE.0, SIZE.1).expect("a page");
    for (i, p) in (0u32..).zip(page.pixels_mut()) {
        let v = grey(i % SIZE.0, i / SIZE.0);
        *p = PremultipliedColorU8::from_rgba(v, v, v, 255).expect("opaque");
    }
    let model = AnnotationDocument {
        shapes,
        ..AnnotationDocument::default()
    };
    let doc = Document::new(model, Box::new(Measure(BundledText::bundled())));
    let list = build_draw_list(&doc, &BuildContext::new(&BundledText::bundled()));
    let snapshot = page.clone();
    let clip = ClipShape::page(f64::from(SIZE.0), f64::from(SIZE.1));
    paint_draw_list(&list, &mut page, Affine::IDENTITY, clip, &snapshot);
    page
}

// An edge pixel's cover depends a little on where in its picture the painter draws the edge.
fn apart(frame: &OutputFrame, page: &Pixmap) -> (u8, usize) {
    let differences: Vec<u8> = (0..frame.height)
        .flat_map(|y| (0..frame.width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let p = page.pixel(x, y).expect("inside");
            off(rgb(frame, x, y), [p.red(), p.green(), p.blue()])
        })
        .collect();
    let strays = differences.iter().filter(|d| **d > 2).count();
    (differences.into_iter().max().unwrap_or(0), strays)
}

#[test]
fn annotations_at_their_own_size_equal_the_image_editors_export() {
    let Some(mut c) = compositor("annotations_at_their_own_size") else {
        return;
    };
    let film = Film::grey(SIZE, grey);
    let bare = image_editors_picture(Vec::new());
    let mut cases: Vec<(&str, Vec<AnnoShape>)> = kinds()
        .into_iter()
        .map(|(name, shape)| (name, vec![shape]))
        .collect();
    cases.push((
        "all at once",
        kinds().into_iter().map(|(_, shape)| shape).collect(),
    ));
    for (name, shapes) in cases {
        let mut plan = plan(SIZE, vec![layer(1, whole(SIZE))]);
        plan.annotations = on_page(shapes.clone(), Point::ZERO, 1.0);
        let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
        let expected = image_editors_picture(shapes);
        let (furthest, strays) = apart(&frame, &expected);
        assert!(
            furthest <= 16 && strays <= 20,
            "{name}: {strays} by {furthest}"
        );
        assert!(apart(&frame, &bare).0 > 40, "{name} is not there");
    }
}

fn red_block_at(c: &mut Compositor, crop: UnitRect) -> OutputFrame {
    let film = Film::grey(SIZE, |_, _| 0);
    let mut card = layer(1, Rect::new(40.0, 40.0, 280.0, 160.0));
    card.crop = crop;
    let mut plan = plan(SIZE, vec![card]);
    let shapes = vec![block(0.0, 0.0, 60.0, 30.0, swatch(1.0, 0.0, 0.0))];
    plan.annotations = on_page(shapes, Point::new(10.0, 60.0), 2.0);
    draw(c, &plan, &[&film], FrameFormat::Bgra)
}

#[test]
fn an_annotation_leaves_the_picture_only_while_all_of_it_is_shown() {
    let Some(mut c) = compositor("an_annotation_leaves") else {
        return;
    };
    let red = [255, 0, 0];
    let frame = red_block_at(&mut c, UnitRect::FULL);
    assert_eq!([rgb(&frame, 20, 90), rgb(&frame, 60, 90)], [red, red]);
    let half = UnitRect {
        x: 0.5,
        w: 0.5,
        ..UnitRect::FULL
    };
    let frame = red_block_at(&mut c, half);
    assert_eq!([rgb(&frame, 20, 90), rgb(&frame, 60, 90)], [[0; 3], red]);
}

fn anchored(x: f64, y: f64, at: Alignment) -> Anchor {
    Anchor {
        point: Point::new(x, y),
        at,
    }
}

fn logo(folder: &Path, color: Color, size: (u32, u32)) -> PathBuf {
    let mut image = Pixmap::new(size.0, size.1).expect("a logo");
    image.fill(color);
    let path = folder.join("logo.png");
    std::fs::write(&path, encode_png(&image, PngProfile::Fast).expect("a PNG")).expect("written");
    path
}

#[test]
fn a_watermark_keeps_its_shape_at_its_corner() {
    let Some(mut c) = compositor("a_watermark_keeps") else {
        return;
    };
    let folder = tempfile::tempdir().expect("a folder");
    let drawing = folder.path().join("logo.svg");
    let white = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 10'><path d='M0 0h20v10H0z' fill='#fff'/></svg>";
    std::fs::write(&drawing, white).expect("written");
    for image in [logo(folder.path(), Color::WHITE, (200, 100)), drawing] {
        let mut plan = plan(SIZE, Vec::new());
        plan.watermark = Some(WatermarkLayer {
            image: image.clone(),
            anchor: anchored(310.0, 190.0, Alignment::BottomTrailing),
            width: 80.0,
            opacity: 0.5,
        });
        let frame = draw(&mut c, &plan, &[], FrameFormat::Bgra);
        for (x, y) in (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y))) {
            let inside = (230..310).contains(&x) && (150..190).contains(&y);
            let expected = if inside { [128; 3] } else { [0; 3] };
            assert!(off(rgb(&frame, x, y), expected) <= 1, "{image:?} {x},{y}");
        }
    }
}

#[test]
fn a_watermark_that_cannot_be_read_is_an_error_with_its_path() {
    let Some(mut c) = compositor("a_watermark_that_cannot") else {
        return;
    };
    let folder = tempfile::tempdir().expect("a folder");
    let missing = folder.path().join("gone.png");
    let words = folder.path().join("words.png");
    std::fs::write(&words, "not a picture").expect("written");
    let mut submit = |image: &PathBuf| {
        let mut plan = plan(SIZE, Vec::new());
        plan.watermark = Some(WatermarkLayer {
            image: image.clone(),
            anchor: anchored(0.0, 0.0, Alignment::TopLeading),
            width: 80.0,
            opacity: 1.0,
        });
        c.submit(&plan, &[], &[], FrameFormat::Bgra)
    };
    let got = submit(&missing);
    assert!(
        matches!(&got, Err(ComposeError::Picture { path, why: PictureProblem::File(_) }) if *path == missing),
        "{got:?}"
    );
    let got = submit(&words);
    assert!(
        matches!(&got, Err(ComposeError::Picture { path, why: PictureProblem::OtherKind }) if *path == words),
        "{got:?}"
    );
    assert_eq!(c.in_flight(), 0);
}

fn title(text: &str, opacity: f64) -> TitleLayer {
    TitleLayer {
        text: TextProps {
            text: text.into(),
            font_size: 40.0,
            swatch: swatch(1.0, 1.0, 1.0),
            ..TextProps::default()
        },
        anchor: anchored(160.0, 100.0, Alignment::Center),
        text_scale: 1.0,
        opacity,
    }
}

#[test]
fn a_title_hides_the_video_as_far_as_it_is_faded_in() {
    let Some(mut c) = compositor("a_title_hides") else {
        return;
    };
    let film = Film::grey(SIZE, |_, _| 200);
    let half_clear = BackgroundColor {
        alpha: 0.5,
        ..BackgroundColor::custom(0.0, 0.0, 1.0)
    };
    for (background, blue) in [
        (
            BackgroundStyle::Solid(BackgroundColor::custom(0.0, 0.0, 1.0)),
            255,
        ),
        (BackgroundStyle::Solid(half_clear), 128),
        (BackgroundStyle::None, 0),
    ] {
        for (opacity, corner) in [
            (0.0, [200; 3]),
            (0.5, [100, 100, 100 + blue / 2]),
            (1.0, [0, 0, blue]),
        ] {
            let mut plan = plan(SIZE, vec![layer(1, whole(SIZE))]);
            plan.background = background.clone();
            plan.title = Some(title("Hi", opacity));
            let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
            let got = rgb(&frame, 5, 5);
            assert!(off(got, corner) <= 1, "{background:?} {opacity}: {got:?}");
            let text = (0..SIZE.0)
                .flat_map(|x| (0..SIZE.1).map(move |y| (x, y)))
                .filter(|&(x, y)| rgb(&frame, x, y) == [255; 3])
                .fold((SIZE.0, 0), |(l, r), (x, _)| (l.min(x), r.max(x)));
            if opacity == 1.0 {
                assert!((text.0 + text.1).abs_diff(320) <= 4, "centred: {text:?}");
            }
        }
    }
}

#[test]
fn layers_lie_in_the_order_of_the_plan() {
    let Some(mut c) = compositor("layers_lie_in_order") else {
        return;
    };
    let folder = tempfile::tempdir().expect("a folder");
    let film = Film::grey(SIZE, |_, _| 90);
    let mut plan = plan(SIZE, vec![layer(1, Rect::new(20.0, 0.0, 320.0, 200.0))]);
    plan.background = BackgroundStyle::Solid(BackgroundColor::custom(0.0, 0.0, 1.0));
    let (red, green) = (swatch(1.0, 0.0, 0.0), swatch(0.0, 1.0, 0.0));
    let shapes = vec![
        block(40.0, 0.0, 280.0, 200.0, red),
        block(60.0, 0.0, 260.0, 200.0, green),
    ];
    plan.annotations = on_page(shapes, Point::ZERO, 1.0);
    let at = |frame: &OutputFrame| [10, 30, 50, 300].map(|x| rgb(frame, x, 100));
    let (blue, grey, red, green) = ([0, 0, 255], [90; 3], [255, 0, 0], [0, 255, 0]);
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    assert_eq!(at(&frame), [blue, grey, red, green]);

    let yellow = [255, 255, 0];
    let style = CaptionStyle {
        background: Rgba::new(1.0, 1.0, 0.0, 1.0),
        ..CaptionStyle::subtitle()
    };
    let mut words = caption(&[&["i"], &["i"]], None, &style);
    words.anchor = anchored(50.0, 100.0, Alignment::Center);
    plan.captions = Some(words);
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    assert_eq!(at(&frame), [blue, yellow, yellow, green]);

    plan.title = Some(title("i", 1.0));
    plan.watermark = Some(WatermarkLayer {
        image: logo(folder.path(), Color::WHITE, (10, 100)),
        anchor: anchored(295.0, 50.0, Alignment::TopLeading),
        width: 10.0,
        opacity: 1.0,
    });
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    assert_eq!(at(&frame), [blue, blue, blue, [255; 3]]);
}
