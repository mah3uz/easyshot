use crate::studio::{Studio, gpu};
use crate::timeline::{ids, split};
use crate::timeline_looks::{MODES, add_second_source, cut_up, keys, recording};
use crate::timeline_zooms::{on_zoom, zoom_over};
use es_studio::ops::{ClipMove, Op, ZoomApplyAll, ZoomSet};
use gpui::{point, px};

fn lock(studio: &mut Studio, index: usize, scale: Option<f64>) -> Op {
    let zooms = studio.session(|s, _| s.document().unwrap().zoom.cues.clone());
    ZoomSet {
        scale,
        ..ZoomSet::new(zooms[index].id)
    }
    .into()
}

#[test]
#[ignore = "makes pictures to look at"]
fn timeline_zooms() {
    if gpu("timeline_zooms").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = Studio::start(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        cut_up(&mut studio);
        add_second_source(&recording, &mut studio);
        studio.apply([
            zoom_over(30..120),
            zoom_over(160..230),
            zoom_over(300..600),
            zoom_over(930..950),
            zoom_over(955..975),
            zoom_over(1100..1230),
            zoom_over(1350..1440),
            zoom_over(1440..1700),
        ]);
        let locked = [
            lock(&mut studio, 1, Some(2.25)),
            lock(&mut studio, 5, Some(4.)),
        ];
        studio.apply(locked);
        studio.wait_for_lanes();
        let away = |s: &mut Studio| s.move_to(point(px(700.), px(300.)), false);
        let at = on_zoom(&mut studio, 400);
        studio.click(at, keys(false));
        studio.wait_for_picture();
        away(&mut studio);
        studio
            .app
            .screenshot(&format!("1-zooms-one-selected-{name}"));

        let locked = on_zoom(&mut studio, 200);
        studio.click(locked, keys(false));
        studio.key("tab");
        studio.key("shift-tab");
        studio.wait_for_picture();
        studio
            .app
            .screenshot(&format!("2-locked-with-keyboard-focus-{name}"));

        let first = on_zoom(&mut studio, 75);
        studio.press(first);
        studio.move_to(first + point(px(24.), px(0.)), true);
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("3-moving-{name}"));
        studio.key("escape");
        studio.release(first);
        let edge = on_zoom(&mut studio, 120) - point(px(4.), px(0.));
        studio.press(edge);
        studio.move_to(edge + point(px(16.), px(0.)), true);
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("4-changing-length-{name}"));
        studio.key("escape");
        studio.release(edge);

        studio.right_click(locked);
        studio.key("down");
        studio.app.screenshot(&format!("5-menu-{name}"));
        studio.key("escape");
        let there = on_zoom(&mut studio, 60);
        studio.move_to(there, false);
        studio.pass(std::time::Duration::from_secs(2));
        studio
            .app
            .screenshot(&format!("9-under-the-pointer-{name}"));
        let at = on_zoom(&mut studio, 130);
        studio.click(at, keys(false));
        let taken = studio.timeline(|t, _| t.place(60));
        studio.click(taken, keys(false));
        studio.key("z");
        let hide = ZoomApplyAll {
            scale: None,
            enabled: Some(false),
            speed: None,
        };
        studio.apply([hide.into()]);
        away(&mut studio);
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("6-off-and-refused-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn small_timeline_zooms() {
    if gpu("small_timeline_zooms").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = Studio::start(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        let many = (0..58).map(|i| zoom_over(i * 30 + 5..i * 30 + 14 + i % 3 * 5));
        studio.apply(many);
        studio.wait_for_lanes();
        let at = on_zoom(&mut studio, 640);
        studio.click(at, keys(false));
        studio.wait_for_picture();
        studio
            .app
            .screenshot(&format!("7-very-short-smallest-{name}"));
        studio.key("ctrl-z");
        studio.apply([zoom_over(60..150), zoom_over(900..1100)]);
        let locked = lock(&mut studio, 0, None);
        studio.apply([locked]);
        studio.wait_for_lanes();
        studio.key("home");
        studio.wait_for_picture();
        studio
            .app
            .screenshot(&format!("8-two-sounds-smallest-{name}"));
        studio.apply([split(1000, 30), split(1300, 30)]);
        let last = ids(&mut studio)[1].into();
        studio.apply([ClipMove { id: last, index: 2 }.into()]);
        studio.wait_for_lanes();
        let at = on_zoom(&mut studio, 950);
        studio.click(at, keys(false));
        studio.wait_for_picture();
        studio
            .app
            .screenshot(&format!("10-one-zoom-in-two-places-{name}"));
        studio.end();
    }
}
