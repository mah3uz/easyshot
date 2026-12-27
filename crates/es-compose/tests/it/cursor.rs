use crate::support::{Film, compositor, draw, draw_with, layer, off, plan, rgb, whole};
use es_compose::{ComposeError, CursorPicture, FrameFormat, OutputFrame};
use es_geom::{Point, Rect, Rgba};
use es_model::background::Alignment;
use es_model::studio::{
    Anchor, CursorLayer, FramePlan, ItemId, KeysLayer, MotionBlur, RippleLayer, SourceId, Ticks,
};

const SIZE: (u32, u32) = (320, 200);

pub fn cursor(shape: &str, x: f64, y: f64, height: f64) -> CursorLayer {
    CursorLayer {
        source: SourceId::from_number(1),
        shape: shape.into(),
        hotspot: Point::new(x, y),
        height,
        opacity: 1.0,
        ripples: Vec::new(),
        blur: MotionBlur::default(),
    }
}

fn squares(side: usize) -> Vec<u8> {
    let colors = [[255, 0, 0, 255], [0, 255, 0, 255]];
    let below = [[0, 0, 255, 255], [255; 4]];
    (0..100 * side * side)
        .flat_map(|i| {
            let (x, y) = (i % (10 * side) / side, i / (10 * side) / side);
            if x % 9 == 0 || y % 9 == 0 {
                [0; 4]
            } else {
                [colors, below][y / 5][x / 5]
            }
        })
        .collect()
}

fn picture<'a>(shape: &'a str, pixels: &'a [u8]) -> CursorPicture<'a> {
    CursorPicture {
        source: SourceId::from_number(1),
        shape,
        width: 10,
        height: 10,
        hotspot: Point::new(5.0, 5.0),
        pixels,
    }
}

fn on_grey(cursor: CursorLayer) -> (FramePlan, Film) {
    let mut plan = plan(SIZE, vec![layer(1, whole(SIZE))]);
    plan.cursor = Some(cursor);
    (plan, Film::grey(SIZE, |_, _| 128))
}

fn changed(frame: &OutputFrame, bare: [u8; 3], least: u8) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = (frame.width, frame.height);
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| off(rgb(frame, x, y), bare) >= least)
        .map(|(x, y)| (x, y, x, y))
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
}

#[test]
fn a_given_picture_has_its_hotspot_on_the_point_at_every_size() {
    let Some(mut c) = compositor("a_given_picture") else {
        return;
    };
    let (small, large) = (squares(1), squares(16));
    let small = picture("text", &small);
    let large = CursorPicture {
        width: 160,
        height: 160,
        hotspot: Point::new(80.0, 80.0),
        ..picture("text", &large)
    };
    for (given, height) in [
        (small, 10.0),
        (small, 24.0),
        (small, 150.0),
        (large, 24.0),
        (large, 60.0),
        (large, 170.0),
    ] {
        let given = [given];
        let (plan, film) = on_grey(cursor("text", 160.0, 100.0, height));
        let frame = draw_with(&mut c, &plan, &[&film], &given, FrameFormat::Bgra);
        let quarter = (height / 5.0) as u32;
        let at = |right: bool, down: bool| {
            let side = |middle: u32, on: bool| {
                if on {
                    middle + quarter
                } else {
                    middle - quarter
                }
            };
            rgb(&frame, side(160, right), side(100, down))
        };
        let got = [
            at(false, false),
            at(true, false),
            at(false, true),
            at(true, true),
        ];
        for (got, color) in got
            .into_iter()
            .zip([[255, 0, 0], [0, 255, 0], [0, 0, 255], [255; 3]])
        {
            assert!(off(got, color) <= 40, "{height}: {got:?}, not {color:?}");
        }
        let (left, top, right, bottom) = changed(&frame, [128; 3], 40).expect("a cursor");
        let half = (height / 2.0).ceil() as u32 + 1;
        assert!(
            left >= 160 - half && top >= 100 - half && right < 160 + half && bottom < 100 + half
        );
    }
}

#[test]
fn a_shape_without_a_picture_gets_the_built_in_arrow_or_hand() {
    let Some(mut c) = compositor("a_shape_without") else {
        return;
    };
    let pixels = squares(1);
    let other = CursorPicture {
        source: SourceId::from_number(2),
        ..picture("default", &pixels)
    };
    let mut show = |shape| {
        let (plan, film) = on_grey(cursor(shape, 160.0, 60.0, 90.0));
        draw_with(&mut c, &plan, &[&film], &[other], FrameFormat::Bgra)
    };
    let (arrow, hand) = (show("default"), show("pointer"));
    assert_eq!(show("a-shape-nobody-knows").data, arrow.data);
    assert_ne!(arrow.data, hand.data);
    for (name, frame) in [("arrow", arrow), ("hand", hand)] {
        assert_eq!(rgb(&frame, 163, 70), [0; 3], "{name} is black at its tip");
        let (_, top, _, bottom) = changed(&frame, [128; 3], 40).expect("a cursor");
        let rim = (55..=61).contains(&top);
        assert!(rim && bottom < 60 + 90, "{name}: {top} to {bottom}");
        assert!(bottom > 60 + 60, "{name} is about as high as asked");
    }
}

#[test]
fn the_built_in_arrow_is_sharp_at_the_largest_size() {
    let Some(mut c) = compositor("the_built_in_arrow") else {
        return;
    };
    let size = (1000, 1000);
    let film = Film::grey(size, |_, _| 128);
    for height in [77.0, 150.0, 333.0, 900.0] {
        let mut plan = plan(size, vec![layer(1, whole(size))]);
        plan.cursor = Some(cursor("default", 200.0, 50.0, height));
        let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
        let row = 50 + (height * 0.45) as u32;
        let between = (150..260)
            .map(|x| rgb(&frame, x, row)[0])
            .skip_while(|v| *v < 250)
            .take_while(|v| *v > 5)
            .filter(|v| *v < 250)
            .count();
        assert!(
            between <= 2,
            "{height}: {between} pixels from white to black"
        );
    }
}

#[test]
fn ripples_lie_under_the_cursor_and_stay_on_the_card() {
    let Some(mut c) = compositor("ripples_lie_under") else {
        return;
    };
    let film = Film::grey(SIZE, |_, _| 0);
    let mut plan = plan(SIZE, vec![layer(1, Rect::new(40.0, 40.0, 280.0, 160.0))]);
    let mut arrow = cursor("default", 60.0, 80.0, 60.0);
    arrow.ripples = vec![RippleLayer {
        center: Point::new(60.0, 80.0),
        radius: 50.0,
        color: Rgba::new(1.0, 0.0, 0.0, 1.0),
        opacity: 1.0,
    }];
    plan.cursor = Some(arrow.clone());
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    assert_eq!(rgb(&frame, 63, 90), [0; 3], "the arrow is on top");
    let (ring, inside) = (rgb(&frame, 107, 80)[0], rgb(&frame, 60, 50)[0]);
    assert!(ring > 240 && (60..100).contains(&inside), "{ring} {inside}");
    assert_eq!(rgb(&frame, 112, 80), [0; 3], "outside its radius");
    assert_eq!(rgb(&frame, 38, 80), [0; 3], "outside the card");
    assert!(rgb(&frame, 42, 80)[0] > 60, "up to the card's edge");

    arrow.opacity = 0.0;
    plan.cursor = Some(arrow);
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    assert!(
        rgb(&frame, 63, 90)[0] > 60,
        "a hidden cursor keeps its ripple"
    );
}

#[test]
fn the_camera_lies_over_the_cursor_and_under_the_keys() {
    let Some(mut c) = compositor("the_camera_lies") else {
        return;
    };
    let (screen, face) = (Film::grey(SIZE, |_, _| 90), Film::grey(SIZE, |_, _| 200));
    let mut plan = plan(SIZE, vec![layer(1, whole(SIZE))]);
    plan.cursor = Some(cursor("default", 200.0, 90.0, 60.0));
    let mut camera = layer(2, Rect::new(180.0, 60.0, 300.0, 180.0));
    camera.corner_radius = 60.0;
    plan.camera = vec![camera];
    plan.keys = Some(keys(&["A"], 240.0, 170.0, 40.0));
    let frame = draw(&mut c, &plan, &[&screen, &face], FrameFormat::Bgra);
    assert_eq!(rgb(&frame, 203, 100), [200; 3], "over the cursor");
    assert_eq!(rgb(&frame, 183, 63), [90; 3], "a round camera");
    assert!(rgb(&frame, 225, 150)[0] < 60, "under the keys");
}

fn keys(names: &[&str], x: f64, y: f64, height: f64) -> KeysLayer {
    KeysLayer {
        keys: names.iter().map(|k| (*k).into()).collect(),
        anchor: Anchor {
            point: Point::new(x, y),
            at: Alignment::Bottom,
        },
        height,
        opacity: 1.0,
    }
}

#[test]
fn key_chips_stand_in_one_row_and_read_on_black_and_white() {
    let Some(mut c) = compositor("key_chips_stand") else {
        return;
    };
    for paper in [0, 255] {
        let film = Film::grey(SIZE, move |_, _| paper);
        let mut show = |names: &[&str], height| {
            let mut plan = plan(SIZE, vec![layer(1, whole(SIZE))]);
            plan.keys = Some(keys(names, 160.0, 180.0, height));
            draw(&mut c, &plan, &[&film], FrameFormat::Bgra)
        };
        let frame = show(&["Ctrl", "Shift", "T"], 40.0);
        let (left, top, right, bottom) = changed(&frame, [paper; 3], 2).expect("chips");
        assert_eq!((top, bottom), (140, 179));
        assert!((left + right).abs_diff(319) <= 1, "{left} to {right}");
        let gaps = (left..=right)
            .filter(|&x| (140..180).all(|y| off(rgb(&frame, x, y), [paper; 3]) <= 1))
            .count();
        assert!((6..=10).contains(&gaps), "two gaps, {gaps} pixels");
        let ink = (left..=right).flat_map(|x| (145..175).map(move |y| (x, y)));
        let light = ink.filter(|&(x, y)| rgb(&frame, x, y)[0] > 220).count();
        assert!(light > 100, "white names: {light}");
        let panel = rgb(&frame, right - 5, 160)[0];
        assert!(panel < 45, "on a dark chip: {panel}");

        assert_eq!(changed(&show(&[], 40.0), [paper; 3], 2), None);
        let many: Vec<_> = "a long sentence typed in one go"
            .split("")
            .filter(|k| !k.trim().is_empty())
            .collect();
        let frame = show(&many, 40.0);
        let (left, top, right, bottom) = changed(&frame, [paper; 3], 2).expect("chips");
        assert!(left >= 9 && right <= 310, "{left} to {right}");
        assert_eq!((top, bottom), (140, 179), "the chips keep their size");
        assert_eq!(
            frame.data,
            show(&many[8..], 40.0).data,
            "the last ones stay"
        );
        let (left, _, right, _) =
            changed(&show(&["Supercalifragilistic"], 60.0), [paper; 3], 2).expect("a chip");
        assert!(left >= 9 && right <= 310, "one wide name fits");
    }
}

#[test]
fn a_cursor_that_cannot_be_drawn_is_refused() {
    let Some(mut c) = compositor("a_cursor_that_cannot") else {
        return;
    };
    let pixels = squares(1);
    let good = picture("default", &pixels);
    let mut submit = |layer, picture| {
        let (plan, film) = on_grey(layer);
        let films = [film.picture(1, Ticks::ZERO)];
        c.submit(&plan, &films, &[picture], FrameFormat::Bgra)
    };
    let arrow = cursor("default", 9.0, 9.0, 20.0);
    for bad in [
        CursorPicture { width: 0, ..good },
        CursorPicture { height: 9, ..good },
        CursorPicture {
            width: 1 << 20,
            ..good
        },
    ] {
        let got = submit(arrow.clone(), bad);
        assert!(matches!(got, Err(ComposeError::BadPicture(_))), "{got:?}");
    }
    let hotspot = Point::new(f64::NAN, 0.0);
    let got = submit(arrow.clone(), CursorPicture { hotspot, ..good });
    assert!(matches!(got, Err(ComposeError::NotFinite)), "{got:?}");
    let changes: [fn(&mut CursorLayer); 3] = [
        |l| l.height = f64::INFINITY,
        |l| l.blur.radial = f64::NAN,
        |l| {
            l.ripples = vec![RippleLayer {
                center: Point::ZERO,
                radius: f64::NAN,
                color: Rgba::new(1.0, 1.0, 1.0, 1.0),
                opacity: 1.0,
            }]
        },
    ];
    for change in changes {
        let mut layer = arrow.clone();
        change(&mut layer);
        let got = submit(layer, good);
        assert!(matches!(got, Err(ComposeError::NotFinite)), "{got:?}");
    }
}
