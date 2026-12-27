use crate::support::{Film, compositor, draw, layer, off, plan, rgb, whole};
use es_compose::{FrameFormat, Picture};
use es_geom::Rect;
use es_model::background::{BackgroundColor, BackgroundStyle};
use es_model::studio::{ItemId, SourceId, Ticks, UnitRect};

fn marked(x: u32, y: u32) -> u8 {
    (x * 7 + y * 31) as u8
}

#[test]
fn a_picture_at_its_own_size_is_unchanged_at_any_size() {
    let Some(mut c) = compositor("own_size") else {
        return;
    };
    for size in [
        (64, 36),
        (101, 57),
        (90, 160),
        (99, 99),
        (1, 1),
        (3, 2),
        (1081, 7),
    ] {
        let film = Film::grey(size, marked);
        let plan = plan(size, vec![layer(1, whole(size))]);
        let bgra = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
        let expected: Vec<u8> = film.luma.iter().flat_map(|&v| [v, v, v, 255]).collect();
        assert!(bgra.data == expected, "{size:?}");

        let nv12 = draw(&mut c, &plan, &[&film], FrameFormat::Nv12);
        let (luma, chroma) = nv12.data.split_at(film.luma.len());
        assert_eq!(
            chroma.len() as u32,
            size.0.div_ceil(2) * 2 * size.1.div_ceil(2),
            "{size:?}"
        );
        for (got, full) in luma.iter().zip(&film.luma) {
            let limited = (16.0 + 219.0 * f64::from(*full) / 255.0).round() as u8;
            assert!(got.abs_diff(limited) <= 1, "{size:?}");
        }
        assert!(chroma.iter().all(|c| c.abs_diff(128) <= 1), "{size:?}");
    }
}

#[test]
fn a_crop_shows_exactly_the_pixels_it_names() {
    let Some(mut c) = compositor("a_crop") else {
        return;
    };
    let film = Film::grey((80, 40), marked);
    let mut card = layer(1, Rect::new(10.0, 5.0, 50.0, 25.0));
    card.crop = UnitRect {
        x: 20.0 / 80.0,
        y: 10.0 / 40.0,
        w: 40.0 / 80.0,
        h: 20.0 / 40.0,
    };
    for mirror in [false, true] {
        card.mirror = mirror;
        let frame = draw(
            &mut c,
            &plan((60, 30), vec![card.clone()]),
            &[&film],
            FrameFormat::Bgra,
        );
        for y in 0..30 {
            for x in 0..60 {
                let inside = (10..50).contains(&x) && (5..25).contains(&y);
                let want = if inside {
                    let across = if mirror { 49 - x } else { x - 10 };
                    marked(20 + across, 10 + (y - 5))
                } else {
                    0
                };
                assert_eq!(rgb(&frame, x, y), [want; 3], "mirror {mirror}, {x},{y}");
            }
        }
    }
}

#[test]
fn a_zoom_keeps_each_source_pixel_in_its_place_and_nothing_cut_away_bleeds_in() {
    let Some(mut c) = compositor("a_zoom") else {
        return;
    };
    let kept = |x: u32, y: u32| (8..24).contains(&x) && (4..12).contains(&y);
    let film = Film::grey((32, 16), |x, y| {
        if kept(x, y) {
            60 + ((x / 4 + y / 4) % 2 * 60) as u8
        } else {
            255
        }
    });
    let mut card = layer(1, whole((160, 80)));
    card.crop = UnitRect {
        x: 0.25,
        y: 0.25,
        w: 0.5,
        h: 0.5,
    };
    let zoomed = draw(
        &mut c,
        &plan((160, 80), vec![card.clone()]),
        &[&film],
        FrameFormat::Bgra,
    );
    for y in 0..80 {
        for x in 0..160 {
            let got = rgb(&zoomed, x, y)[0];
            assert!(got <= 121, "{x},{y} shows what was cut away: {got}");
            let square_middle = (x % 40).abs_diff(20) < 12 && (y % 40).abs_diff(20) < 12;
            if square_middle {
                let want = film.luma[((4 + y / 10) * 32 + 8 + x / 10) as usize];
                assert_eq!(got, want, "{x},{y}");
            }
        }
    }

    card.place = whole((5, 3));
    let shrunk = draw(
        &mut c,
        &plan((5, 3), vec![card]),
        &[&film],
        FrameFormat::Bgra,
    );
    for (x, y) in (0..3).flat_map(|y| (0..5).map(move |x| (x, y))) {
        assert!(rgb(&shrunk, x, y)[0] <= 121, "{x},{y} when shrunk");
    }
}

#[test]
fn a_shrunk_picture_is_averaged_not_skipped() {
    let Some(mut c) = compositor("a_shrunk_picture") else {
        return;
    };
    let film = Film::grey((480, 480), |x, y| if (x + y) % 2 == 0 { 0 } else { 200 });
    for side in [240, 120, 60, 40] {
        let size = (side, side);
        let plan = plan(size, vec![layer(1, whole(size))]);
        let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
        for (x, y) in [(0, 0), (side / 2, side / 3), (side - 1, side - 1)] {
            assert!(off(rgb(&frame, x, y), [100; 3]) <= 2, "{side}: {x},{y}");
        }
    }
}

#[test]
fn two_moments_of_one_source_blend_by_opacity_in_their_order() {
    let Some(mut c) = compositor("two_moments") else {
        return;
    };
    let (size, later) = ((16, 16), Ticks::from_millis(40));
    let (first, second) = (Film::grey(size, |_, _| 200), Film::grey(size, |_, _| 100));
    let mut screen = vec![
        layer(1, whole(size)),
        layer(1, Rect::new(8.0, 0.0, 16.0, 16.0)),
    ];
    screen[0].opacity = 0.5;
    screen[1].opacity = 0.25;
    screen[1].at = later;
    let mut plan = plan(size, screen);
    plan.background = BackgroundStyle::Solid(BackgroundColor::custom(0.0, 1.0, 0.0));
    let source = SourceId::from_number(1);
    let pictures: [Picture<'_>; 2] = [second.picture(1, later), first.picture(1, Ticks::ZERO)];
    assert!(pictures.iter().all(|p| p.source == source));
    c.submit(&plan, &pictures, &[], FrameFormat::Bgra)
        .expect("submitted");
    let frame = c.finish().expect("finished").expect("a frame");
    assert!(off(rgb(&frame, 2, 8), [100, 228, 100]) <= 1);
    assert!(off(rgb(&frame, 12, 8), [100, 196, 100]) <= 1);
}

#[test]
fn a_card_between_two_pixels_covers_both_in_part() {
    let Some(mut c) = compositor("between_two_pixels") else {
        return;
    };
    let film = Film::grey((8, 8), |_, _| 200);
    let plan = plan((16, 16), vec![layer(1, Rect::new(4.25, 4.0, 12.25, 12.0))]);
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    for (x, want) in [(3, 0), (4, 150), (5, 200), (11, 200), (12, 50), (13, 0)] {
        assert!(off(rgb(&frame, x, 8), [want; 3]) <= 1, "column {x}");
    }
}
