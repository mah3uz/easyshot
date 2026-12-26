use crate::motion_zoom::*;
use es_geom::{Point, Rect};
use es_model::streams::{ClickRecord, KeyName, KeyRecord, Modifier, PointerRecord};
use es_model::studio::*;
use es_studio::TimeMap;
use es_studio::motion::{Motion, SourceRecords};
use std::time::Instant;

pub const HD: (u32, u32) = (1920, 1080);

#[derive(Default, Clone)]
pub struct Recorded {
    pub pointer: Vec<PointerRecord>,
    pub clicks: Vec<ClickRecord>,
    pub keys: Vec<KeyRecord>,
}

pub fn moving(pointer: Vec<PointerRecord>) -> Recorded {
    Recorded {
        pointer,
        ..Recorded::default()
    }
}

pub fn motion(doc: &EditDocument, recorded: &Recorded, size: (u32, u32)) -> Motion {
    let records = SourceRecords {
        source: source(),
        pointer: &recorded.pointer,
        clicks: &recorded.clicks,
        keys: &recorded.keys,
    };
    Motion::new(doc, &TimeMap::new(doc), &[records], size)
}

pub fn bare(duration: i64) -> EditDocument {
    let mut doc = document(duration);
    doc.style.padding = 0.0;
    doc
}

pub fn cue(doc: &mut EditDocument, start: i64, end: i64, focus: ZoomFocus) -> &mut ZoomCue {
    let id = doc.next_id.mint();
    let mut cue = ZoomCue::new(id, span(start, end), CueOrigin::Manual);
    cue.focus = focus;
    doc.zoom.cues.push(cue);
    doc.zoom.cues.last_mut().expect("just added")
}

pub fn plan(motion: &Motion, frame: i64) -> FramePlan {
    let mut plan = FramePlan::default();
    motion.fill(frame, &mut plan);
    plan
}

fn view(motion: &Motion, frame: i64) -> UnitRect {
    plan(motion, frame).screen[0].crop
}

pub fn cursor(motion: &Motion, frame: i64) -> CursorLayer {
    plan(motion, frame).cursor.expect("a cursor")
}

pub fn frame(at_ms: i64) -> i64 {
    at_ms * 60 / 1000
}

pub fn close(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

fn wander(duration: i64) -> Recorded {
    let mut recorded = Recorded::default();
    for i in 0..duration / 20 {
        let t = i * 20;
        let s = t as f64 / 1000.0;
        let (x, y) = (0.5 + 0.5 * (s * 0.7).sin(), 0.5 + 0.5 * (s * 1.1).cos());
        recorded.pointer.push(point(t, x, y));
        if i % 130 == 65 {
            recorded.clicks.push(press(t + 7, x, y));
            recorded.clicks.push(release(t + 90, x, y));
        }
        if i % 90 == 0 {
            recorded.keys.push(key(t, &[Modifier::Ctrl], KeyName::S));
        }
    }
    recorded
}

fn busy(duration: i64) -> (EditDocument, Recorded) {
    let mut doc = document(duration);
    doc.style.keys.show = true;
    doc.style.cursor.ripple.enabled = true;
    let mut at = 1000;
    let mut focus = [
        ZoomFocus::Smart,
        ZoomFocus::Pointer,
        ZoomFocus::Pinned { x: 0.9, y: 0.1 },
    ]
    .into_iter()
    .cycle();
    while at + 3000 < duration {
        cue(&mut doc, at, at + 3000, focus.next().expect("endless"));
        at += 5000;
    }
    (doc, wander(duration))
}

#[test]
fn a_frame_is_the_same_in_order_at_random_and_after_a_seek() {
    let (doc, recorded) = busy(40_000);
    let in_order = motion(&doc, &recorded, HD);
    let all: Vec<FramePlan> = (0..2400).map(|f| plan(&in_order, f)).collect();
    let jumping = motion(&doc, &recorded, HD);
    for i in 0..600 {
        let f = (i * 1009 + 2399) % 2400;
        assert_eq!(plan(&jumping, f), all[f as usize], "frame {f}");
    }
    assert_eq!(plan(&motion(&doc, &recorded, HD), 1700), all[1700]);
}

#[test]
fn the_view_never_leaves_the_picture() {
    let (mut doc, recorded) = busy(30_000);
    for fit in [VideoFit::Fit, VideoFit::Fill, VideoFit::FollowPointer] {
        doc.style.fit = fit;
        for (i, cue) in doc.zoom.cues.iter_mut().enumerate() {
            cue.scale = 4.0;
            cue.ease = [ZoomEase::Spring, ZoomEase::Linear, ZoomEase::Instant][i % 3];
        }
        let motion = motion(&doc, &recorded, (1080, 1920));
        for f in 0..1800 {
            let v = view(&motion, f);
            assert!(
                v.x >= 0.0 && v.y >= 0.0 && v.x + v.w <= 1.0 + 1e-9 && v.y + v.h <= 1.0 + 1e-9,
                "{v:?} at {f}"
            );
        }
    }
}

#[test]
fn a_zoom_springs_in_to_its_scale_and_out_again() {
    let mut doc = bare(20_000);
    cue(&mut doc, 2000, 8000, ZoomFocus::Pinned { x: 0.5, y: 0.5 });
    let motion = motion(&doc, &Recorded::default(), HD);
    close(view(&motion, frame(1900)).w, 1.0, 0.0);
    let scale = |at| 1.0 / view(&motion, frame(at)).w;
    // zeta 0.94 at 9.4 rad/s: over nine tenths of the way after 0.4 s, not before 0.2 s.
    assert!(scale(2200) < 1.6, "{}", scale(2200));
    assert!(scale(2500) > 1.72, "{}", scale(2500));
    close(scale(4000), 1.8, 1e-3);
    close(view(&motion, frame(4000)).x, (1.0 - 1.0 / 1.8) / 2.0, 1e-3);
    close(scale(10_000), 1.0, 1e-3);
}

#[test]
fn zoom_speeds_and_eases_change_how_the_scale_gets_there() {
    let mut doc = bare(20_000);
    cue(&mut doc, 2000, 8000, ZoomFocus::Pinned { x: 0.5, y: 0.5 });
    let scale =
        |doc: &EditDocument, at| 1.0 / view(&motion(doc, &Recorded::default(), HD), frame(at)).w;
    let normal = scale(&doc, 2200);
    doc.zoom.speed = ZoomSpeed::Slow;
    assert!(scale(&doc, 2200) < normal - 0.1);
    doc.zoom.speed = ZoomSpeed::Fast;
    assert!(scale(&doc, 2200) > normal + 0.1);
    doc.zoom.speed = ZoomSpeed::Normal;
    doc.zoom.cues[0].ease = ZoomEase::Linear;
    close(scale(&doc, 2300), 1.4, 0.02);
    close(scale(&doc, 2600), 1.8, 1e-9);
    close(scale(&doc, 8300), 1.4, 0.02);
    doc.zoom.cues[0].ease = ZoomEase::Instant;
    close(scale(&doc, 2050), 1.8, 1e-9);
    close(scale(&doc, 8050), 1.0, 1e-9);
    doc.zoom.enabled = false;
    close(scale(&doc, 4000), 1.0, 0.0);
}

#[test]
fn an_instant_cue_snaps_only_within_a_tenth_of_a_second_of_its_ends() {
    let mut doc = bare(20_000);
    cue(&mut doc, 2000, 8000, ZoomFocus::Pointer).ease = ZoomEase::Instant;
    let recorded = moving(vec![
        point(0, 0.4, 0.5),
        point(2050, 0.6, 0.5),
        point(4000, 0.4, 0.5),
    ]);
    let motion = motion(&doc, &recorded, HD);
    let x = |at| view(&motion, frame(at)).x;
    assert!(
        x(2083) > x(2033),
        "a move in the first tenth is taken at once"
    );
    close(x(2083), x(3900), 1e-9);
    assert!((x(4033) - x(7000)).abs() > 0.02, "later moves are sprung");
}

#[test]
fn smart_focus_waits_for_the_pointer_to_leave_the_middle_and_pointer_focus_does_not() {
    let mut doc = bare(20_000);
    cue(&mut doc, 1000, 15_000, ZoomFocus::Smart).scale = 2.0;
    // Smart allows a box of a quarter of the width and 0.35 of the height.
    let recorded = moving(vec![
        point(0, 0.40, 0.4),
        point(4000, 0.64, 0.4),
        point(8000, 0.66, 0.4),
    ]);
    let x = |doc: &EditDocument, at| view(&motion(doc, &recorded, HD), frame(at)).x;
    close(x(&doc, 3900), x(&doc, 7900), 1e-3);
    // The edge snap maps 0.25..0.75 onto the travel, here half the width.
    close(x(&doc, 7900), (0.52 - 0.25) * 2.0 * 0.5, 1e-3);
    close(x(&doc, 12_000), (0.66 - 0.25) * 2.0 * 0.5, 1e-3);
    doc.zoom.cues[0].focus = ZoomFocus::Pointer;
    close(x(&doc, 3900), 0.15, 1e-3);
    close(x(&doc, 7900), 0.39, 1e-3);
}

#[test]
fn a_dead_zone_is_taller_than_it_is_wide() {
    let mut doc = bare(20_000);
    cue(&mut doc, 1000, 15_000, ZoomFocus::Smart).scale = 2.0;
    let recorded = moving(vec![point(0, 0.5, 0.30), point(5000, 0.5, 0.64)]);
    let motion = motion(&doc, &recorded, HD);
    close(
        view(&motion, frame(4000)).y,
        view(&motion, frame(9000)).y,
        1e-9,
    );
}

#[test]
fn without_pointer_data_there_is_no_cursor_and_the_camera_follows_the_clicks() {
    let mut doc = bare(20_000);
    let recorded = Recorded {
        clicks: vec![press(3000, 0.7, 0.7), press(9000, 0.3, 0.3)],
        ..Recorded::default()
    };
    for focus in [ZoomFocus::Smart, ZoomFocus::Pointer] {
        doc.zoom.cues.clear();
        cue(&mut doc, 2700, 12_000, focus);
        let motion = motion(&doc, &recorded, HD);
        assert_eq!(plan(&motion, frame(3000)).cursor, None);
        assert!(view(&motion, frame(8000)).x > 0.3);
        assert!(view(&motion, frame(11_000)).x < 0.15);
    }
}

#[test]
fn a_pinned_point_stays_inside_the_cropped_picture() {
    let mut doc = bare(20_000);
    doc.crop = Some(UnitRect {
        x: 0.5,
        y: 0.0,
        w: 0.5,
        h: 0.5,
    });
    cue(
        &mut doc,
        1000,
        15_000,
        ZoomFocus::Pinned { x: 0.75, y: 0.25 },
    )
    .scale = 2.0;
    let motion = motion(&doc, &Recorded::default(), HD);
    let v = view(&motion, frame(5000));
    close(v.x + v.w / 2.0, 0.75, 1e-3);
    close(v.w, 0.25, 1e-3);
}

#[test]
fn a_tall_frame_follows_the_pointer_without_a_cue() {
    let mut doc = bare(20_000);
    doc.style.fit = VideoFit::FollowPointer;
    let recorded = moving(vec![point(0, 0.3, 0.5), point(5000, 0.7, 0.5)]);
    let following = motion(&doc, &recorded, (1080, 1920));
    let width = (9.0 / 16.0) / (16.0 / 9.0);
    let before = view(&following, frame(4000));
    close(before.w, width, 1e-9);
    close(before.h, 1.0, 0.0);
    assert!(before.x <= 0.3 && 0.3 <= before.x + before.w);
    let after = view(&following, frame(9000));
    assert!(after.x <= 0.7 && 0.7 <= after.x + after.w && after.x > before.x + 0.2);
    doc.style.fit = VideoFit::Fill;
    let filled = view(&motion(&doc, &recorded, (1080, 1920)), frame(9000));
    close(filled.x, (1.0 - width) / 2.0, 1e-9);
}

#[test]
fn the_camera_neither_jumps_at_a_cut_nor_lags_behind_a_speed_change() {
    let mut doc = bare(30_000);
    cue(&mut doc, 1000, 28_000, ZoomFocus::Pointer).scale = 2.0;
    let recorded = moving(vec![point(0, 0.3, 0.5), point(12_000, 0.7, 0.5)]);
    let second = doc.next_id.mint();
    doc.clips[0].span = span(0, 5000);
    doc.clips.push(Clip::new(second, span(15_000, 30_000)));
    let cut = motion(&doc, &recorded, HD);
    let xs: Vec<f64> = (0..600).map(|f| view(&cut, f).x).collect();
    assert!((xs[299] - 0.05).abs() < 1e-3 && xs[500] > 0.44);
    assert!(xs[300..].windows(2).all(|w| (w[1] - w[0]).abs() < 0.03));
    // The same source moment twice as fast: the spring takes as long on screen as before.
    let mut fast = doc.clone();
    fast.clips[1].speed_percent = Speed::from_percent(200).unwrap();
    let fast = motion(&fast, &recorded, HD);
    for f in 300..360 {
        close(view(&fast, f).x, xs[f as usize], 1e-9);
    }
}

#[test]
fn motion_blur_follows_the_speed_of_the_camera_and_the_cursor() {
    let mut doc = bare(20_000);
    cue(&mut doc, 2000, 9000, ZoomFocus::Pinned { x: 0.9, y: 0.5 });
    let recorded = moving(vec![point(0, 0.1, 0.5), point(12_000, 0.9, 0.5)]);
    let still = motion(&doc, &recorded, HD);
    let at = |f| plan(&still, f);
    let quiet = at(frame(1000));
    assert_eq!(quiet.screen[0].blur, MotionBlur::default());
    assert_eq!(quiet.cursor.unwrap().blur, MotionBlur::default());
    let zooming = at(frame(2150)).screen[0].blur;
    assert!(zooming.x < -1.0 && zooming.radial > 0.001, "{zooming:?}");
    let moving = at(frame(12_100));
    let before = at(frame(12_100) - 1).cursor.unwrap().hotspot;
    let layer = moving.cursor.unwrap();
    close(layer.blur.x, layer.hotspot.x - before.x, 1e-9);
    doc.style.motion_blur = 0.0;
    doc.style.cursor.motion_blur = 100.0;
    let capped = motion(&doc, &recorded, HD);
    let layer = cursor(&capped, frame(12_100));
    close(layer.blur.x.hypot(layer.blur.y), 480.0, 1e-9);
    assert_eq!(plan(&capped, frame(2150)).screen[0].blur.radial, 0.0);
}

#[test]
fn a_small_and_a_large_plan_are_the_same_picture_scaled() {
    let (mut doc, recorded) = busy(20_000);
    doc.style.fit = VideoFit::FollowPointer;
    let small = motion(&doc, &recorded, (1280, 720));
    let large = motion(&doc, &recorded, (3840, 2160));
    let scaled = |a: Point, b: Point| {
        close(a.x * 3.0, b.x, 1e-6);
        close(a.y * 3.0, b.y, 1e-6);
    };
    let rect = |a: Rect, b: Rect| {
        scaled(a.origin(), b.origin());
        scaled(Point::new(a.x1, a.y1), Point::new(b.x1, b.y1));
    };
    for f in (0..1200).step_by(7) {
        let (a, b) = (plan(&small, f), plan(&large, f));
        let (screen, big) = (&a.screen[0], &b.screen[0]);
        rect(screen.place, big.place);
        close(screen.crop.x, big.crop.x, 1e-9);
        close(screen.crop.w, big.crop.w, 1e-9);
        close(screen.corner_radius * 3.0, big.corner_radius, 1e-9);
        close(
            screen.shadow.unwrap().radius * 3.0,
            big.shadow.unwrap().radius,
            1e-9,
        );
        close(screen.blur.x * 3.0, big.blur.x, 1e-6);
        match (a.cursor, b.cursor) {
            (Some(c), Some(d)) => {
                scaled(c.hotspot, d.hotspot);
                close(c.height * 3.0, d.height, 1e-9);
                close(c.blur.x * 3.0, d.blur.x, 1e-6);
                assert_eq!(c.ripples.len(), d.ripples.len());
            }
            (c, d) => assert_eq!(c.is_some(), d.is_some()),
        }
        assert_eq!(a.keys.is_some(), b.keys.is_some());
        if let (Some(k), Some(l)) = (a.keys, b.keys) {
            scaled(k.anchor.point, l.anchor.point);
            close(k.height * 3.0, l.height, 1e-9);
        }
    }
}

#[test]
#[ignore = "timing"]
#[allow(clippy::print_stdout)]
fn a_frame_of_an_hour_takes_under_a_millisecond() {
    let (doc, recorded) = busy(3_600_000);
    let start = Instant::now();
    let motion = motion(&doc, &recorded, HD);
    println!("built in {:?}", start.elapsed());
    let start = Instant::now();
    let mut out = FramePlan::default();
    for i in 0..2000 {
        motion.fill((i * 104_729) % 216_000, &mut out);
    }
    let each = start.elapsed() / 2000;
    println!("{each:?} a frame at random");
    assert!(each.as_micros() < 1000);
}
