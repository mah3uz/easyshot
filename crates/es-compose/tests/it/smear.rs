use crate::cursor::cursor;
use crate::support::{Film, compositor, draw, layer, off, plan, rgb, whole};
use es_compose::{FrameFormat, OutputFrame};
use es_geom::{Point, Rect};
use es_model::studio::{MaskLayer, MaskPaint, MotionBlur, UnitRect};

const SIZE: (u32, u32) = (320, 200);

fn blur(x: f64, y: f64, radial: f64) -> MotionBlur {
    MotionBlur {
        x,
        y,
        radial,
        center: Point::new(160.0, 100.0),
    }
}

fn edge_at(column: u32) -> Film {
    Film::grey(SIZE, move |x, _| if x < column { 0 } else { 255 })
}

fn between(frame: &OutputFrame, y: u32) -> Vec<u32> {
    (0..frame.width)
        .filter(|&x| (3..253).contains(&rgb(frame, x, y)[0]))
        .collect()
}

#[test]
fn a_pan_smears_an_edge_evenly_to_both_sides_and_only_along_its_way() {
    let Some(mut c) = compositor("a_pan_smears") else {
        return;
    };
    let film = edge_at(160);
    let mut show = |blur| {
        let mut card = layer(1, whole(SIZE));
        card.blur = blur;
        let plan = plan(SIZE, vec![card]);
        draw(&mut c, &plan, &[&film], FrameFormat::Bgra)
    };
    let still = show(MotionBlur::default());
    assert_eq!(show(blur(0.0, 0.0, 0.0)).data, still.data);
    assert_eq!(
        show(blur(0.0, 40.0, 0.0)).data,
        still.data,
        "along the edge"
    );
    for length in [3.0, 40.0, -90.0] {
        let frame = show(blur(length, 0.0, 0.0));
        let smeared = between(&frame, 100);
        let (first, last) = (smeared[0], smeared[smeared.len() - 1]);
        assert!((first + last).abs_diff(319) <= 1, "{first} to {last}");
        let wide = f64::from(last - first);
        assert!((wide - length.abs()).abs() <= 3.0, "{length}: {wide}");
        for x in first..last {
            assert!(rgb(&frame, x, 100)[0] <= rgb(&frame, x + 1, 100)[0]);
        }
    }
}

#[test]
fn a_zoom_smears_more_the_further_from_its_centre() {
    let Some(mut c) = compositor("a_zoom_smears") else {
        return;
    };
    for (column, wide) in [(160, 0), (220, 12), (280, 24), (100, 12)] {
        let mut card = layer(1, whole(SIZE));
        card.blur = blur(0.0, 0.0, 0.2);
        let plan = plan(SIZE, vec![card]);
        let frame = draw(&mut c, &plan, &[&edge_at(column)], FrameFormat::Bgra);
        let smeared = between(&frame, 100).len();
        assert!(smeared.abs_diff(wide) <= 3, "{column}: {smeared}");
    }
}

#[test]
fn a_smear_brings_in_nothing_cut_away_and_leaves_the_card_sharp() {
    let Some(mut c) = compositor("a_smear_brings_in") else {
        return;
    };
    let mut card = layer(1, Rect::new(40.0, 40.0, 280.0, 160.0));
    card.crop = UnitRect {
        w: 0.5,
        ..UnitRect::FULL
    };
    let film = Film::grey(SIZE, |x, _| if x < 160 { 200 } else { 0 });
    let mut plan = plan(SIZE, vec![card]);
    let still = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    plan.screen[0].blur = blur(60.0, 25.0, 0.1);
    let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
    assert_eq!(frame.data, still.data);
}

#[test]
fn a_smeared_cursor_keeps_its_middle_and_its_weight() {
    let Some(mut c) = compositor("a_smeared_cursor") else {
        return;
    };
    let film = Film::grey(SIZE, |_, _| 0);
    let mut weigh = |blur| {
        let mut plan = plan(SIZE, vec![layer(1, whole(SIZE))]);
        let mut hand = cursor("default", 150.0, 80.0, 30.0);
        hand.blur = blur;
        plan.cursor = Some(hand);
        let frame = draw(&mut c, &plan, &[&film], FrameFormat::Bgra);
        let mut sum = [0.0; 3];
        let mut reach = (SIZE.0, 0);
        for (x, y) in (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y))) {
            let ink = off(rgb(&frame, x, y), [0; 3]);
            let light = f64::from(rgb(&frame, x, y)[0]);
            sum = [
                sum[0] + light,
                sum[1] + light * f64::from(x),
                sum[2] + light * f64::from(y),
            ];
            if ink > 1 {
                reach = (reach.0.min(x), reach.1.max(x));
            }
        }
        (sum[0], [sum[1] / sum[0], sum[2] / sum[0]], reach)
    };
    let (weight, middle, (left, right)) = weigh(MotionBlur::default());
    let (smeared, moved, (far_left, far_right)) = weigh(blur(80.0, 30.0, 0.0));
    let lost = (smeared / weight - 1.0).abs();
    assert!(lost < 0.12, "{weight} became {smeared}");
    for i in 0..2 {
        assert!((middle[i] - moved[i]).abs() < 4.0, "{middle:?} {moved:?}");
    }
    let grown = (left - far_left, far_right - right);
    assert!((30..=42).contains(&grown.0) && (30..=42).contains(&grown.1));
}

#[test]
fn a_smear_carries_nothing_out_from_under_a_mask() {
    let Some(mut c) = compositor("a_smear_carries_nothing") else {
        return;
    };
    let hidden = Rect::new(100.0, 60.0, 200.0, 120.0);
    let films = [0, 1].map(|text| {
        Film::grey(SIZE, move |x, y| {
            let inside = hidden.contains((f64::from(x) + 0.5, f64::from(y) + 0.5));
            let ink = (x / 3 + y / 5 * (3 + text)) % 2 == text;
            if inside && ink { 0 } else { 255 }
        })
    });
    for paint in [
        MaskPaint::Blur { radius: 20.0 },
        MaskPaint::Pixelate { block: 25.0 },
    ] {
        for motion in [blur(0.0, 0.0, 0.0), blur(40.0, -10.0, 0.1)] {
            let frames = films.each_ref().map(|film| {
                let mut card = layer(1, whole(SIZE));
                card.blur = motion;
                let mut plan = plan(SIZE, vec![card]);
                plan.masks = vec![MaskLayer {
                    rect: hidden,
                    paint,
                }];
                draw(&mut c, &plan, &[film], FrameFormat::Bgra)
            });
            let worst = (0..SIZE.1)
                .flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
                .map(|(x, y)| off(rgb(&frames[0], x, y), rgb(&frames[1], x, y)))
                .max();
            assert!(worst <= Some(14), "{paint:?} {motion:?}: {worst:?}");
        }
    }
}
