use crate::support::{Film, compositor, draw, layer, off, plan, rgb, whole};
use es_compose::{ComposeError, FrameFormat, OutputFrame, PictureProblem, check_picture};
use es_geom::Rect;
use es_model::background::{Alignment, BackgroundColor, BackgroundStyle};
use es_model::studio::*;
use es_render::encode::{PngProfile, encode_png};
use std::path::{Path, PathBuf};
use tiny_skia::{Color, Pixmap};

const WIDE: (u32, u32) = (320, 180);
const TALL: (u32, u32) = (180, 320);
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];

fn file(folder: &Path, name: &str, size: (u32, u32), at: impl Fn(u32, u32) -> Color) -> PathBuf {
    let mut image = Pixmap::new(size.0, size.1).expect("a picture");
    let places = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y)));
    for (pixel, (x, y)) in image.pixels_mut().iter_mut().zip(places) {
        *pixel = at(x, y).premultiply().to_color_u8();
    }
    let path = folder.join(name);
    let png = encode_png(&image, PngProfile::Fast).expect("encoded");
    std::fs::write(&path, png).expect("written");
    path
}

fn solid(folder: &Path, name: &str, [r, g, b]: [u8; 3]) -> PathBuf {
    file(folder, name, (40, 40), |_, _| {
        Color::from_rgba8(r, g, b, 255)
    })
}

fn image(path: &Path, place: Rect) -> ImageLayer {
    ImageLayer {
        id: ImageId::from_number(1),
        image: path.to_owned(),
        crop: UnitRect::FULL,
        place,
        corner_radius: 0.0,
        opacity: 1.0,
    }
}

fn drawn(test: &str, size: (u32, u32), images: Vec<ImageLayer>) -> Option<OutputFrame> {
    let mut c = compositor(test)?;
    let mut plan = plan(size, Vec::new());
    plan.background = BackgroundStyle::Solid(BackgroundColor::custom(0.0, 0.0, 1.0));
    plan.images = images;
    Some(draw(&mut c, &plan, &[], FrameFormat::Bgra))
}

#[test]
fn images_lie_over_the_camera_in_their_order_and_under_the_watermark() {
    let Some(mut c) = compositor("images_lie_over_the_camera") else {
        return;
    };
    let folder = tempfile::tempdir().expect("a folder");
    let (red, green) = (
        solid(folder.path(), "red", RED),
        solid(folder.path(), "green", GREEN),
    );
    let film = Film::grey(WIDE, |_, _| 90);
    let mut plan = plan(WIDE, vec![layer(1, whole(WIDE))]);
    plan.camera = vec![layer(1, Rect::new(40.0, 0.0, 320.0, 180.0))];
    plan.images = vec![
        image(&red, Rect::new(80.0, 0.0, 240.0, 160.0)),
        image(&green, Rect::new(160.0, 0.0, 300.0, 140.0)),
    ];
    plan.watermark = Some(WatermarkLayer {
        image: solid(folder.path(), "blue", BLUE),
        anchor: Anchor {
            point: es_geom::Point::new(220.0, 20.0),
            at: Alignment::TopLeading,
        },
        width: 20.0,
        opacity: 1.0,
    });
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    let at = [60, 100, 200, 230].map(|x| rgb(&frame, x, 30));
    assert_eq!(at, [[90; 3], RED, GREEN, BLUE]);
    plan.images.reverse();
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    assert_eq!(rgb(&frame, 200, 30), RED);
}

/// Red, green and blue thirds from left to right, and the same in a tall picture from top to bottom.
#[test]
fn an_image_that_fills_the_frame_shows_its_middle() {
    let folder = tempfile::tempdir().expect("a folder");
    let third = |i: u32| {
        let [r, g, b] = [RED, GREEN, BLUE][i as usize / 100];
        Color::from_rgba8(r, g, b, 255)
    };
    let wide = file(folder.path(), "wide", (300, 100), |x, _| third(x));
    let tall = file(folder.path(), "tall", (100, 300), |_, y| third(y));
    let part = |x, y, w, h| UnitRect { x, y, w, h };
    // A 3 by 1 picture over 16:9 keeps 0.593 of its width; over 9:16 only 0.1875 of it.
    let (most, least) = (16.0 / 27.0, 9.0 / 48.0);
    let across = |w: f64| part((1.0 - w) / 2.0, 0.0, w, 1.0);
    let down = |h: f64| part(0.0, (1.0 - h) / 2.0, 1.0, h);
    for (size, path, crop, edges, colours) in [
        (WIDE, &wide, across(most), [(2, 90), (317, 90)], [RED, BLUE]),
        (
            TALL,
            &wide,
            across(least),
            [(2, 160), (177, 160)],
            [GREEN; 2],
        ),
        (WIDE, &tall, down(least), [(160, 2), (160, 177)], [GREEN; 2]),
        (TALL, &tall, down(most), [(90, 2), (90, 317)], [RED, BLUE]),
    ] {
        let filling = ImageLayer {
            crop,
            ..image(path, whole(size))
        };
        let Some(frame) = drawn("an_image_that_fills", size, vec![filling]) else {
            return;
        };
        assert_eq!(rgb(&frame, size.0 / 2, size.1 / 2), GREEN, "{size:?}");
        let seen = edges.map(|(x, y)| rgb(&frame, x, y));
        assert_eq!(seen, colours, "{size:?} {crop:?}");
    }
}

#[test]
fn corners_are_round_with_smooth_edges_and_sides_are_sharp() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut round = image(
        &solid(folder.path(), "red", RED),
        Rect::new(100.0, 40.0, 200.0, 140.0),
    );
    round.corner_radius = 30.0;
    let Some(frame) = drawn("corners_are_round", WIDE, vec![round]) else {
        return;
    };
    for (x, y) in [(100, 40), (199, 40), (100, 139), (199, 139), (106, 46)] {
        assert_eq!(rgb(&frame, x, y), BLUE, "{x},{y}");
    }
    for (x, y) in [(100, 90), (199, 90), (150, 40), (150, 139), (112, 52)] {
        assert_eq!(rgb(&frame, x, y), RED, "{x},{y}");
    }
    assert_eq!([99, 200].map(|x| rgb(&frame, x, 90)), [BLUE; 2]);
    let diagonal: Vec<_> = (0..30).map(|i| rgb(&frame, 100 + i, 40 + i)[0]).collect();
    assert!(diagonal.is_sorted(), "{diagonal:?}");
    let partly = diagonal.iter().filter(|r| (1..255).contains(*r)).count();
    assert!((1..=2).contains(&partly), "{diagonal:?}");
}

#[test]
fn half_opacity_is_half_of_both_colours() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut half = image(&solid(folder.path(), "red", RED), whole(WIDE));
    half.opacity = 0.5;
    let Some(frame) = drawn("half_opacity", WIDE, vec![half]) else {
        return;
    };
    assert!(off(rgb(&frame, 160, 90), [128, 0, 128]) <= 1);
}

/// What is see-through has a colour of its own in the file, which must never show.
#[test]
fn a_see_through_edge_has_no_fringe_when_much_smaller() {
    let folder = tempfile::tempdir().expect("a folder");
    let [r, g, b] = RED;
    for (name, hidden) in [("dark", 0), ("light", 255)] {
        let path = folder.path().join(name);
        let edge = image::RgbaImage::from_fn(1600, 1600, |x, y| {
            let is_in = (x as f32 - 800.0).hypot(y as f32 - 800.0) < 700.0;
            image::Rgba(if is_in {
                [r, g, b, 255]
            } else {
                [hidden, hidden, hidden, 0]
            })
        });
        edge.save_with_format(&path, image::ImageFormat::Png)
            .expect("written");
        let small = image(&path, Rect::new(100.0, 40.0, 200.0, 140.0));
        let Some(frame) = drawn("a_see_through_edge", WIDE, vec![small]) else {
            return;
        };
        let mut between = 0;
        for (x, y) in (40..140).flat_map(|y| (100..200).map(move |x| (x, y))) {
            let [red, green, blue] = rgb(&frame, x, y);
            assert!(green <= 1, "{name} {x},{y}: green {green}");
            let sum = u16::from(red) + u16::from(blue);
            assert!(sum.abs_diff(255) <= 2, "{name} {x},{y}: {red} {blue}");
            between += u32::from((20..235).contains(&red));
        }
        assert!(between > 100, "{name}: the edge is smooth, {between}");
        assert_eq!(rgb(&frame, 150, 90), RED);
        assert_eq!(rgb(&frame, 101, 41), BLUE);
    }
}

#[test]
fn a_fine_pattern_made_much_smaller_is_an_even_grey() {
    let folder = tempfile::tempdir().expect("a folder");
    let board = file(folder.path(), "board", (3000, 3000), |x, y| {
        if (x + y) % 2 == 0 {
            Color::WHITE
        } else {
            Color::BLACK
        }
    });
    let small = image(&board, Rect::new(100.0, 40.0, 197.0, 137.0));
    let Some(frame) = drawn("a_fine_pattern", WIDE, vec![small]) else {
        return;
    };
    for (x, y) in (45..132).flat_map(|y| (105..192).map(move |x| (x, y))) {
        let got = rgb(&frame, x, y);
        assert!(off(got, [128; 3]) <= 3, "{x},{y}: {got:?}");
    }
}

#[test]
fn an_image_partly_outside_the_frame_keeps_its_place_and_size() {
    let folder = tempfile::tempdir().expect("a folder");
    let quarters = file(folder.path(), "quarters", (400, 400), |x, y| {
        let [r, g, b] = match (x < 200, y < 200) {
            (true, true) => RED,
            (false, false) => GREEN,
            _ => [255; 3],
        };
        Color::from_rgba8(r, g, b, 255)
    });
    let gone = Rect::new(400.0, 0.0, 500.0, 100.0);
    let over = Rect::new(-60.0, -60.0, 140.0, 140.0);
    let images = vec![image(&quarters, over), image(&quarters, gone)];
    let Some(frame) = drawn("an_image_partly_outside", WIDE, images) else {
        return;
    };
    for (x, y, colour) in [
        (36, 36, RED),
        (44, 36, [255; 3]),
        (36, 44, [255; 3]),
        (44, 44, GREEN),
        (139, 139, GREEN),
        (140, 139, BLUE),
        (139, 140, BLUE),
    ] {
        assert_eq!(rgb(&frame, x, y), colour, "{x},{y}");
    }
}

#[test]
fn a_picture_that_cannot_be_used_is_an_error_or_is_left_out_as_asked() {
    let Some(mut strict) = compositor("a_picture_that_cannot_be_used") else {
        return;
    };
    let mut lenient = compositor("a_picture_that_cannot_be_used")
        .expect("a second one")
        .leaving_out_pictures();
    let folder = tempfile::tempdir().expect("a folder");
    let words = folder.path().join("words.png");
    std::fs::write(&words, "not a picture").expect("written");
    let mut plan = plan(WIDE, Vec::new());
    plan.images = vec![
        image(&words, whole(WIDE)),
        image(
            &solid(folder.path(), "red", RED),
            Rect::new(0.0, 0.0, 9.0, 9.0),
        ),
    ];
    let refused = strict.submit(&plan, &[], &[], FrameFormat::Bgra);
    let is_named = |e: &ComposeError| matches!(e, ComposeError::Picture { path, why: PictureProblem::OtherKind } if *path == words);
    assert!(refused.is_err_and(|e| is_named(&e)));
    assert_eq!(strict.in_flight(), 0);
    assert!(check_picture(&words).is_err_and(|e| is_named(&e)));

    for _ in 0..2 {
        let frame = draw(&mut lenient, &plan, &[], FrameFormat::Bgra);
        assert_eq!((rgb(&frame, 5, 5), rgb(&frame, 50, 50)), (RED, [0; 3]));
        let left_out = [(words.clone(), PictureProblem::OtherKind)];
        assert_eq!(lenient.left_out(), left_out);
    }
    std::fs::rename(solid(folder.path(), "green", GREEN), &words).expect("replaced");
    let frame = draw(&mut lenient, &plan, &[], FrameFormat::Bgra);
    assert_eq!(
        rgb(&frame, 50, 50),
        GREEN,
        "it is read again once it changed"
    );
    assert_eq!(lenient.left_out(), []);
}
