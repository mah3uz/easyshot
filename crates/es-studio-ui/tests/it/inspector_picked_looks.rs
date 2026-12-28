use crate::inspector_looks::{MODES, open, scroll_down};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{CTRL, NONE, seek};
use crate::timeline_zooms::{on_zoom, zoom_over};
use es_model::studio::{VideoAspect, VideoFit, ZoomEase, ZoomFocus};
use es_studio::ops::{Op, StyleSet, ZoomApplyAll, ZoomSet};
use gpui::{point, px};
use std::time::Duration;

const COLOURFUL: &str = "mandelbrot=s=1280x720:r=30:end_scale=0.3:maxiter=600";
const WHITE: &str = "color=white:s=1280x720:r=30,drawgrid=w=160:h=90:t=2:c=gray@0.4";

fn recording(shapes: &str) -> Recording {
    Recording::made_of(
        "Recording 2026-02-03 of the settings window.easyshotrec",
        &["-f", "lavfi", "-i", shapes, "-t", "12"],
    )
    .with_input()
}

fn set(studio: &mut Studio, index: usize, change: impl Fn(&mut ZoomSet)) {
    let id = studio.session(|s, _| s.document().unwrap().zoom.cues[index].id);
    let mut set = ZoomSet::new(id);
    change(&mut set);
    studio.apply([Op::from(set)]);
}

fn at(studio: &mut Studio, frame: i64) {
    seek(studio, frame);
    studio.until_shown(frame);
    studio.move_to(point(px(320.), px(60.)), false);
}

/// A switch glides to its place, and here nothing but a change draws the next frame.
fn take(studio: &mut Studio, name: &str) {
    crate::inspector_looks::take(studio, name);
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(20));
        studio.inspector(|_, _, cx| cx.notify());
    }
    studio.app.screenshot(name);
}

#[test]
#[ignore = "makes pictures to look at"]
fn picked_zooms() {
    if gpu("picked_zooms").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording(COLOURFUL);
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.apply([zoom_over(30..110), zoom_over(130..210), zoom_over(230..330)]);
        set(&mut studio, 1, |set| {
            set.focus = Some(ZoomFocus::Pointer);
            set.ease = Some(ZoomEase::Linear);
            set.scale = Some(2.6);
        });
        set(&mut studio, 2, |set| {
            set.focus = Some(ZoomFocus::Pinned { x: 0.3, y: 0.35 });
            set.ease = Some(ZoomEase::Instant);
        });
        for (i, (kind, frame)) in [("smart", 70), ("pointer", 170), ("a-place", 280)]
            .into_iter()
            .enumerate()
        {
            let zoom = on_zoom(&mut studio, frame);
            studio.click(zoom, NONE);
            at(&mut studio, frame);
            take(&mut studio, &format!("{}-{kind}-{name}", i + 1));
        }
        let handle = studio
            .update(|this, _, cx| this.pin().read(cx).handle(cx))
            .unwrap();
        studio.move_to(handle, false);
        take(&mut studio, &format!("4-handle-under-the-pointer-{name}"));
        studio.press(handle);
        studio.move_to(handle + point(px(120.), px(60.)), true);
        take(&mut studio, &format!("5-handle-dragged-whole-frame-{name}"));
        studio.key("escape");
        studio.release(handle);
        studio.key("right");
        take(&mut studio, &format!("6-handle-with-the-keyboard-{name}"));
        studio.key("escape");

        let fill = StyleSet {
            aspect: Some(VideoAspect::Square),
            fit: Some(VideoFit::Fill),
            padding: Some(0.),
            ..StyleSet::default()
        };
        studio.apply([Op::from(fill)]);
        set(&mut studio, 2, |set| {
            set.focus = Some(ZoomFocus::Pinned { x: 0.1, y: 0.35 });
        });
        at(&mut studio, 10);
        take(&mut studio, &format!("7-fill-place-out-of-view-{name}"));
        studio.key("ctrl-z");
        studio.key("ctrl-z");

        for (frame, keys) in [(70, NONE), (170, CTRL), (280, CTRL)] {
            let zoom = on_zoom(&mut studio, frame);
            studio.click(zoom, keys);
        }
        at(&mut studio, 280);
        take(&mut studio, &format!("8-several-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn picked_zooms_small() {
    if gpu("picked_zooms_small").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording(WHITE);
        let mut studio = open(&recording, mode, 1100., 720.);
        studio.apply([zoom_over(30..200)]);
        set(&mut studio, 0, |set| {
            set.focus = Some(ZoomFocus::Pinned { x: 0.7, y: 0.4 });
        });
        let zoom = on_zoom(&mut studio, 100);
        studio.click(zoom, NONE);
        at(&mut studio, 100);
        take(&mut studio, &format!("9-smallest-{name}"));
        scroll_down(&mut studio);
        take(&mut studio, &format!("10-smallest-scrolled-{name}"));
        studio.apply([Op::from(ZoomApplyAll {
            scale: None,
            enabled: Some(false),
            speed: None,
        })]);
        studio.inspector(|i, _, cx| {
            i.scroll().set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        take(&mut studio, &format!("11-zooms-hidden-{name}"));
        studio.key("ctrl-z");
        studio.pass(es_studio_ui::AUTOSAVE_DELAY);
        studio.end();

        let agent = recording.agent();
        let mut studio = open(&recording, mode, 1100., 720.);
        let zoom = on_zoom(&mut studio, 100);
        studio.click(zoom, NONE);
        at(&mut studio, 100);
        take(&mut studio, &format!("12-read-only-{name}"));
        studio.end();
        drop(agent);
    }
}
