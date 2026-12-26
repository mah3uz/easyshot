use crate::support::{Film, compositor, draw, layer, plan, whole};
use es_compose::{ComposeError, FrameFormat, Nv12, RING};
use es_geom::{Point, Rect, Rgba};
use es_model::background::Alignment;
use es_model::shape::{AnnoShape, FontFamily, TextProps};
use es_model::studio::{
    Anchor, AnnotationId, AnnotationLayer, CaptionLayer, CursorLayer, FramePlan, HighlightLayer,
    ItemId, KeysLayer, MaskLayer, MaskPaint, MotionBlur, SourceId, Ticks, TitleLayer,
    WatermarkLayer,
};

const SIZE: (u32, u32) = (32, 32);

#[test]
fn a_layer_that_cannot_be_drawn_is_named_instead_of_left_out() {
    let Some(mut c) = compositor("a_layer_that_cannot_be_drawn") else {
        return;
    };
    let film = Film::grey(SIZE, |_, _| 90);
    let anchor = Anchor {
        point: Point::ZERO,
        at: Alignment::Center,
    };
    type Change = fn(&mut FramePlan, Anchor);
    let changes: [(&str, Change); 10] = [
        ("motion blur", |p, _| {
            p.screen[0].blur = MotionBlur {
                radial: 0.1,
                ..MotionBlur::default()
            }
        }),
        ("masks", |p, _| {
            p.masks.push(MaskLayer {
                rect: Rect::new(0.0, 0.0, 4.0, 4.0),
                paint: MaskPaint::Blur { radius: 2.0 },
            })
        }),
        ("a highlight", |p, _| {
            p.highlight = Some(HighlightLayer {
                rects: Vec::new(),
                dim: 0.5,
            })
        }),
        ("annotations", |p, _| {
            p.annotations.push(AnnotationLayer {
                id: AnnotationId::from_number(1),
                shape: AnnoShape::default(),
                page_origin: Point::ZERO,
                page_scale: 1.0,
                opacity: 1.0,
            })
        }),
        ("the cursor", |p, _| {
            p.cursor = Some(CursorLayer {
                source: SourceId::from_number(1),
                shape: "default".into(),
                hotspot: Point::ZERO,
                height: 24.0,
                opacity: 1.0,
                ripples: Vec::new(),
                blur: MotionBlur::default(),
            })
        }),
        ("the camera", |p, _| p.camera = p.screen.clone()),
        ("shown keys", |p, anchor| {
            p.keys = Some(KeysLayer {
                keys: vec!["Ctrl".into()],
                anchor,
                height: 20.0,
                opacity: 1.0,
            })
        }),
        ("captions", |p, anchor| {
            p.captions = Some(CaptionLayer {
                lines: Vec::new(),
                anchor,
                font_family: FontFamily::default(),
                font_size: 20.0,
                color: Rgba::new(1.0, 1.0, 1.0, 1.0),
                spoken_color: Rgba::new(1.0, 1.0, 1.0, 1.0),
                background: Rgba::new(0.0, 0.0, 0.0, 1.0),
                opacity: 1.0,
            })
        }),
        ("a title", |p, anchor| {
            p.title = Some(TitleLayer {
                text: TextProps::default(),
                anchor,
                text_scale: 1.0,
                opacity: 1.0,
            })
        }),
        ("a watermark", |p, anchor| {
            p.watermark = Some(WatermarkLayer {
                image: "/logo.png".into(),
                anchor,
                width: 10.0,
                opacity: 1.0,
            })
        }),
    ];
    for (name, change) in changes {
        let mut plan = plan(SIZE, vec![layer(1, whole(SIZE))]);
        change(&mut plan, anchor);
        let got = c.submit(&plan, &[film.picture(1, Ticks::ZERO)], FrameFormat::Bgra);
        match got {
            Err(ComposeError::Unsupported(what)) => assert_eq!(what, name),
            other => panic!("{name}: {other:?}"),
        }
    }
    assert_eq!(c.in_flight(), 0);
}

#[test]
fn bad_input_is_refused_and_the_next_frame_still_draws() {
    let Some(mut c) = compositor("bad_input") else {
        return;
    };
    let film = Film::grey((33, 17), |_, _| 90);
    let good = film.picture(1, Ticks::ZERO);
    let with = |change: fn(&mut Nv12<'_>)| {
        let mut picture = good;
        change(&mut picture.image);
        picture
    };
    let screen = plan(SIZE, vec![layer(1, whole(SIZE))]);
    for picture in [
        with(|i| i.width = 0),
        with(|i| i.width = 1 << 20),
        with(|i| i.luma = &i.luma[1..]),
        with(|i| i.chroma = &i.chroma[1..]),
        with(|i| i.luma_stride = 32),
        with(|i| i.chroma_stride = 33),
        with(|i| i.luma_stride = u32::MAX),
    ] {
        let got = c.submit(&screen, &[picture], FrameFormat::Bgra);
        assert!(matches!(got, Err(ComposeError::BadPicture(_))), "{got:?}");
    }
    let got = c.submit(
        &screen,
        &[film.picture(1, Ticks::from_millis(40))],
        FrameFormat::Bgra,
    );
    assert!(
        matches!(got, Err(ComposeError::MissingPicture { .. })),
        "{got:?}"
    );
    for size in [(0, 9), (9, 0), (u32::MAX, 9), (1 << 15, 1 << 15)] {
        let got = c.submit(&plan(size, Vec::new()), &[], FrameFormat::Bgra);
        assert!(matches!(got, Err(ComposeError::BadSize { .. })), "{got:?}");
    }
    let mut lost = screen.clone();
    lost.screen[0].place.x1 = f64::NAN;
    let got = c.submit(&lost, &[good], FrameFormat::Bgra);
    assert!(matches!(got, Err(ComposeError::NotFinite)), "{got:?}");

    let frame = draw(&mut c, &screen, &[&film], FrameFormat::Bgra);
    assert_eq!(frame.data, [90, 90, 90, 255].repeat(32 * 32));
}

#[test]
fn a_full_ring_refuses_another_frame_and_an_empty_one_has_none() {
    let Some(mut c) = compositor("a_full_ring") else {
        return;
    };
    let plan = plan(SIZE, Vec::new());
    for _ in 0..RING {
        c.submit(&plan, &[], FrameFormat::Bgra).expect("room");
    }
    let got = c.submit(&plan, &[], FrameFormat::Bgra);
    assert!(matches!(got, Err(ComposeError::RingFull(RING))), "{got:?}");
    for _ in 0..RING {
        assert!(c.finish().expect("finished").is_some());
    }
    assert!(c.finish().expect("nothing to do").is_none());
}
