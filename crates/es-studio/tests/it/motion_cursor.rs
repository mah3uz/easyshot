use crate::motion::{HD, Recorded, bare, close, cursor, frame, motion, moving, plan};
use crate::motion_zoom::*;
use es_geom::Point;
use es_model::streams::{KeyName, Modifier};
use es_model::studio::*;
use es_studio::motion::Motion;

#[test]
fn the_cursor_is_exactly_on_the_spot_at_a_click() {
    let mut recorded = Recorded::default();
    for i in 0..500 {
        let t = i * 16;
        recorded
            .pointer
            .push(point(t, 0.1 + 0.0015 * i as f64, 0.5));
    }
    recorded.clicks = vec![
        press(3000, 0.9, 0.2),
        press(3100, 0.2, 0.8),
        press(6000, 0.6, 0.6),
    ];
    let motion = motion(&bare(8000), &recorded, HD);
    for (at, x, y) in [(3000, 0.9, 0.2), (3100, 0.2, 0.8), (6000, 0.6, 0.6)] {
        let spot = cursor(&motion, frame(at)).hotspot;
        close(spot.x, x * 1920.0, 1e-6);
        close(spot.y, y * 1080.0, 1e-6);
    }
    let path: Vec<Point> = (0..480).map(|f| cursor(&motion, f).hotspot).collect();
    assert!(
        path[150..200]
            .windows(2)
            .all(|w| w[0].distance(w[1]) < 420.0)
    );
}

#[test]
fn the_cursor_keeps_up_with_a_steady_pointer_and_ignores_a_shake() {
    let mut recorded = Recorded::default();
    for i in 0..400 {
        recorded
            .pointer
            .push(point(i * 16, 0.001 * i as f64 + 0.2, 0.5));
    }
    let doc = bare(8000);
    let steady = motion(&doc, &recorded, HD);
    // Without the look-ahead it would trail by 149 ms, which is 18 pixels here.
    let at = cursor(&steady, frame(4000)).hotspot;
    close(at.x, (0.2 + 0.001 * 250.0) * 1920.0, 4.0);
    let still = moving(
        (0..200)
            .map(|i| point(i * 40, if i == 100 { 0.51 } else { 0.5 }, 0.5))
            .collect(),
    );
    let calm = motion(&doc, &still, HD);
    for f in 200..300 {
        close(cursor(&calm, f).hotspot.x, 960.0, 1e-6);
    }
}

#[test]
fn a_smoother_preset_trails_a_sudden_move_longer() {
    let mut doc = bare(8000);
    let recorded = moving(vec![point(0, 0.2, 0.5), point(4000, 0.8, 0.5)]);
    let mut at = |smoothing| {
        doc.style.cursor.smoothing = smoothing;
        cursor(&motion(&doc, &recorded, HD), frame(4100)).hotspot.x
    };
    let (mellow, fast, slow) = (
        at(Smoothing::Mellow),
        at(Smoothing::Fast),
        at(Smoothing::Slow),
    );
    assert!(slow < mellow && mellow != fast, "{slow} {mellow} {fast}");
}

#[test]
fn the_cursor_shrinks_at_a_click_and_is_back_after_its_time() {
    let mut recorded = moving(vec![point(0, 0.5, 0.5)]);
    recorded.clicks = vec![press(3000, 0.5, 0.5)];
    let motion = motion(&bare(8000), &recorded, HD);
    let height = |at| cursor(&motion, frame(at)).height;
    close(height(1000), 60.0, 1e-9);
    close(height(3000), 48.0, 1e-9);
    assert!(height(3067) > 48.0 && height(3067) < 60.0);
    close(height(3134), 60.0, 0.01);
    close(height(2866), 60.0, 0.01);
}

#[test]
fn a_ripple_grows_from_the_click_and_fades_over_its_duration() {
    let mut doc = bare(8000);
    let mut recorded = moving(vec![point(0, 0.5, 0.5)]);
    recorded.clicks = vec![press(3000, 0.25, 0.75)];
    assert!(
        cursor(&motion(&doc, &recorded, HD), frame(3300))
            .ripples
            .is_empty()
    );
    doc.style.cursor.ripple.enabled = true;
    let motion = motion(&doc, &recorded, HD);
    let ripples = |at| cursor(&motion, frame(at)).ripples;
    assert!(ripples(2900).is_empty());
    let half = ripples(3300)[0];
    close(half.radius, 60.0 * 0.875, 1e-9);
    close(half.opacity, 0.7 * 0.5_f64.powf(1.5), 1e-9);
    close(half.center.x, 480.0, 1e-6);
    close(half.center.y, 810.0, 1e-6);
    assert!(ripples(3600).is_empty());
}

#[test]
fn an_idle_cursor_fades_out_and_is_back_before_it_moves() {
    let mut doc = bare(20_000);
    let recorded = moving(vec![
        point(0, 0.5, 0.5),
        point(1000, 0.6, 0.5),
        point(2000, 0.6, 0.5),
        point(10_000, 0.7, 0.5),
    ]);
    let shown = |doc: &EditDocument, at| {
        plan(&motion(doc, &recorded, HD), frame(at))
            .cursor
            .map_or(0.0, |c| c.opacity)
    };
    close(shown(&doc, 8000), 1.0, 0.0);
    doc.style.cursor.hide_idle = true;
    close(shown(&doc, 3000), 1.0, 0.0);
    close(shown(&doc, 3200), 0.5, 1e-9);
    close(shown(&doc, 3400), 0.0, 0.0);
    close(shown(&doc, 9700), 0.0, 0.0);
    close(shown(&doc, 9875), 0.5, 0.1);
    close(shown(&doc, 10_000), 1.0, 0.0);
    doc.style.cursor.idle_delay = ms(0);
    close(shown(&doc, 1400), 1.0, 0.0);
}

#[test]
fn the_cursor_is_hidden_while_typing_by_its_clip_and_by_the_style() {
    let mut doc = bare(20_000);
    let mut recorded = moving(vec![point(0, 0.5, 0.5)]);
    recorded.keys = (0..5)
        .map(|i| key(5000 + i * 500, &[], KeyName::Tab))
        .collect();
    let shown = |doc: &EditDocument, at| {
        plan(&motion(doc, &recorded, HD), frame(at))
            .cursor
            .is_some()
    };
    assert!(shown(&doc, 6000));
    doc.style.cursor.hide_typing = true;
    assert!(!shown(&doc, 6000));
    assert!(shown(&doc, 4900) && shown(&doc, 8100));
    doc.style.cursor.hide_typing = false;
    doc.clips[0].hide_cursor = true;
    assert!(!shown(&doc, 6000));
    doc.clips[0].hide_cursor = false;
    doc.style.cursor.show = false;
    assert!(!shown(&doc, 6000));
}

#[test]
fn the_cursor_takes_the_shape_recorded_at_that_moment() {
    let mut recorded = moving(vec![point(0, 0.5, 0.5), point(4000, 0.5, 0.5)]);
    recorded.pointer[1].shape = Some("text".into());
    recorded.pointer[0].shape = Some("pointer".into());
    let motion = motion(&bare(8000), &recorded, HD);
    assert_eq!(cursor(&motion, frame(1000)).shape, "pointer");
    assert_eq!(cursor(&motion, frame(5000)).shape, "text");
}

fn keys_at(motion: &Motion, at: i64) -> Option<(Vec<String>, f64)> {
    plan(motion, frame(at)).keys.map(|k| (k.keys, k.opacity))
}

#[test]
fn keys_group_within_half_a_second_and_linger_then_fade() {
    let mut doc = bare(20_000);
    let recorded = Recorded {
        keys: vec![
            key(1000, &[], KeyName::Tab),
            key(1500, &[Modifier::Shift], KeyName::Tab),
            key(2001, &[], KeyName::Enter),
            key(5000, &[Modifier::Ctrl, Modifier::Shift], KeyName::Digit1),
            key(5100, &[], KeyName::Esc),
        ],
        ..Recorded::default()
    };
    assert_eq!(keys_at(&motion(&doc, &recorded, HD), 1600), None);
    doc.style.keys.show = true;
    let motion = motion(&doc, &recorded, HD);
    let names = |at| keys_at(&motion, at).map(|k| k.0.join(" "));
    assert_eq!(names(1600).as_deref(), Some("Tab Shift+Tab"));
    assert_eq!(names(1400).as_deref(), Some("Tab"));
    assert_eq!(names(2100).as_deref(), Some("Enter"));
    close(keys_at(&motion, 2500).unwrap().1, 1.0, 0.0);
    // 51 ms of the 150 ms fade are left.
    close(keys_at(&motion, 2750).unwrap().1, 0.268_192, 1e-9);
    assert_eq!(names(2820), None);
    assert_eq!(names(5050).as_deref(), Some("Ctrl Shift 1"));
    assert_eq!(names(5200).as_deref(), Some("Esc"));
}

#[test]
fn a_key_chip_sits_low_in_the_middle_and_slides_in_from_above() {
    let mut doc = bare(20_000);
    doc.style.keys.show = true;
    let recorded = Recorded {
        keys: vec![key(1000, &[Modifier::Ctrl], KeyName::S)],
        ..Recorded::default()
    };
    let motion = motion(&doc, &recorded, HD);
    let chip = |at| plan(&motion, frame(at)).keys.unwrap();
    assert_eq!(chip(1500).anchor.point, Point::new(960.0, 0.85 * 1080.0));
    // A third into the fade in, so most of the 6 pixels are still to go.
    close(
        chip(1050).anchor.point.y,
        0.85 * 1080.0 - 6.0 * (1.0 - 7.0 / 27.0),
        1e-9,
    );
    assert!(chip(1750).anchor.point.y > 0.85 * 1080.0);
}

#[test]
fn the_cursor_heads_for_a_click_half_a_second_before_it() {
    let mut recorded = moving(vec![point(0, 0.2, 0.5)]);
    recorded.clicks = vec![press(3000, 0.8, 0.5)];
    let motion = motion(&bare(8000), &recorded, HD);
    let x = |at| cursor(&motion, frame(at)).hotspot.x / 1920.0;
    close(x(2483), 0.2, 1e-9);
    assert!(x(2700) > 0.6, "{}", x(2700));
}

#[test]
fn a_drag_is_followed_more_tightly_than_a_free_move() {
    let mut recorded = moving(vec![point(0, 0.2, 0.5), point(4000, 0.8, 0.5)]);
    recorded.clicks = vec![press(1000, 0.2, 0.5), release(6000, 0.8, 0.5)];
    // The drag spring overshoots a sudden move by 8 %; the preset by under 1 %.
    let furthest = |recorded: &Recorded| {
        let motion = motion(&bare(8000), recorded, HD);
        (230..280)
            .map(|f| cursor(&motion, f).hotspot.x / 1920.0)
            .fold(0.0, f64::max)
    };
    assert!(furthest(&recorded) > 0.83, "{}", furthest(&recorded));
    recorded.clicks[1] = release(1100, 0.2, 0.5);
    assert!(furthest(&recorded) < 0.81, "{}", furthest(&recorded));
}

#[test]
fn blur_is_as_long_in_time_at_any_frame_rate() {
    let mut doc = bare(8000);
    doc.fps = FrameRate::FPS_30;
    let recorded = moving(vec![point(0, 0.2, 0.5), point(4000, 0.8, 0.5)]);
    let motion = motion(&doc, &recorded, HD);
    let (before, now) = (cursor(&motion, 120), cursor(&motion, 121));
    close(now.blur.x, (now.hotspot.x - before.hotspot.x) / 2.0, 1e-9);
}
