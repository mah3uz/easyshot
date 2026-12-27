use crate::support::{Film, compositor, draw, layer, plan, whole};
use es_compose::{ComposeError, FrameFormat, Nv12, RING};
use es_geom::Point;
use es_model::shape::{AnnoShape, HighlightProps, RedactionProps, ShapeKind};
use es_model::studio::{AnnotationId, AnnotationLayer, ItemId, Ticks};

const SIZE: (u32, u32) = (32, 32);

#[test]
fn a_mask_as_an_annotation_is_named_instead_of_left_out() {
    let Some(mut c) = compositor("a_mask_as_an_annotation") else {
        return;
    };
    let film = Film::grey(SIZE, |_, _| 90);
    for kind in [
        ShapeKind::Redaction(RedactionProps::default()),
        ShapeKind::Highlight(HighlightProps::default()),
    ] {
        let mut plan = plan(SIZE, vec![layer(1, whole(SIZE))]);
        plan.annotations = vec![AnnotationLayer {
            id: AnnotationId::from_number(1),
            shape: AnnoShape::new(0.0, 0.0, kind),
            page_origin: Point::ZERO,
            page_scale: 1.0,
            opacity: 1.0,
        }];
        let films = [film.picture(1, Ticks::ZERO)];
        match c.submit(&plan, &films, &[], FrameFormat::Bgra) {
            Err(ComposeError::Unsupported(what)) => assert_eq!(what, "a mask as an annotation"),
            other => panic!("{other:?}"),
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
        let got = c.submit(&screen, &[picture], &[], FrameFormat::Bgra);
        assert!(matches!(got, Err(ComposeError::BadPicture(_))), "{got:?}");
    }
    let got = c.submit(
        &screen,
        &[film.picture(1, Ticks::from_millis(40))],
        &[],
        FrameFormat::Bgra,
    );
    assert!(
        matches!(got, Err(ComposeError::MissingPicture { .. })),
        "{got:?}"
    );
    for size in [(0, 9), (9, 0), (u32::MAX, 9), (1 << 15, 1 << 15)] {
        let got = c.submit(&plan(size, Vec::new()), &[], &[], FrameFormat::Bgra);
        assert!(matches!(got, Err(ComposeError::BadSize { .. })), "{got:?}");
    }
    let mut lost = screen.clone();
    lost.screen[0].place.x1 = f64::NAN;
    let got = c.submit(&lost, &[good], &[], FrameFormat::Bgra);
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
        c.submit(&plan, &[], &[], FrameFormat::Bgra).expect("room");
    }
    let got = c.submit(&plan, &[], &[], FrameFormat::Bgra);
    assert!(matches!(got, Err(ComposeError::RingFull(RING))), "{got:?}");
    for _ in 0..RING {
        assert!(c.finish().expect("finished").is_some());
    }
    assert!(c.finish().expect("nothing to do").is_none());
}
