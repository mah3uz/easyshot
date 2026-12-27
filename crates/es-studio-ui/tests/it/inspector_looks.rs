use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_model::studio::VideoAspect;
use es_model::{BackgroundColor, BackgroundStyle};
use es_studio::ops::{Batch, CursorSet, KeysSet, Op, RippleChange, StyleSet};
use es_studio_ui::inspector::{Knob, Library, Tab, Wanted};
use es_ui::motion::set_reduce_motion;
use es_ui::tokens::ThemeMode;
use gpui::{Focusable, Task, point, px};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

pub const MODES: [(&str, ThemeMode); 2] = [("dark", ThemeMode::Dark), ("light", ThemeMode::Light)];

fn recording() -> Recording {
    let video = "gradients=s=1280x720:r=30:d=4:speed=0.02:nb_colors=5:seed=3";
    Recording::made_of(
        "Recording 2026-02-03 of the settings window.easyshotrec",
        &["-f", "lavfi", "-i", video],
    )
}

pub fn open(recording: &Recording, mode: ThemeMode, width: f32, height: f32) -> Studio {
    let mut studio = Studio::start(recording, mode, width, height);
    studio.app.cx.update(|cx| set_reduce_motion(true, cx));
    studio.wait_for_picture();
    studio.wait_for_lanes();
    studio
}

fn look(studio: &mut Studio, ops: impl IntoIterator<Item = Op>) {
    studio
        .session(|s, cx| s.apply(&Batch::new(ops), cx))
        .unwrap();
}

fn background(background: BackgroundStyle) -> Op {
    StyleSet {
        background: Some(background),
        ..StyleSet::default()
    }
    .into()
}

pub fn take(studio: &mut Studio, name: &str) {
    studio.wait_for_picture();
    std::thread::sleep(Duration::from_millis(400));
    studio.pass(Duration::from_secs(1));
    studio.app.screenshot(name);
}

pub fn scroll_down(studio: &mut Studio) {
    studio.inspector(|i, _, cx| {
        let most = i.scroll().max_offset();
        i.scroll().set_offset(point(px(0.), -most.y));
        cx.notify();
    });
}

fn logo(recording: &Recording) -> PathBuf {
    let path = recording
        .dir
        .with_file_name("Company logo, white, for dark backgrounds.png");
    let ring = |x: u32, y: u32| {
        let away = (f64::from(x) - 80.).hypot(f64::from(y) - 40.);
        match away < 36. || (x > 90 && (20..60).contains(&y)) {
            true => image::Rgba([255, 255, 255, 255]),
            false => image::Rgba([0, 0, 0, 0]),
        }
    };
    image::RgbaImage::from_fn(240, 80, ring)
        .save(&path)
        .unwrap();
    path
}

fn choose(studio: &mut Studio, wanted: Wanted, path: PathBuf) {
    studio.inspector(|i, _, cx| {
        i.set_chooser(Rc::new(move |_, _| Task::ready(Some(path.clone()))));
        i.choose(wanted, cx);
    });
    std::thread::sleep(Duration::from_millis(300));
    studio.pass(Duration::from_secs(1));
}

#[test]
#[ignore = "makes pictures to look at"]
fn inspector_backgrounds() {
    if gpu("inspector_backgrounds").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording().with_input();
        let logo = logo(&recording);
        let mut studio = open(&recording, mode, 1440., 900.);
        take(&mut studio, &format!("inspector-1-gradient-{name}"));
        scroll_down(&mut studio);
        take(
            &mut studio,
            &format!("inspector-2-background-scrolled-{name}"),
        );
        choose(&mut studio, Wanted::Watermark, logo.clone());
        scroll_down(&mut studio);
        take(&mut studio, &format!("inspector-3-watermark-{name}"));

        look(
            &mut studio,
            [background(BackgroundStyle::Solid(BackgroundColor::custom(
                0.1, 0.35, 0.4,
            )))],
        );
        studio.inspector(|i, _, cx| {
            i.scroll().set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        take(&mut studio, &format!("inspector-4-color-{name}"));

        let ours = recording.paths();
        let built_in = es_store::wallpapers::BUILT_IN[2].install(&ours).unwrap();
        look(
            &mut studio,
            [background(BackgroundStyle::Wallpaper { path: built_in })],
        );
        take(&mut studio, &format!("inspector-5-wallpaper-{name}"));

        choose(&mut studio, Wanted::Wallpaper, logo);
        let text = recording.dir.with_file_name("Notes.txt");
        std::fs::write(&text, "not a picture").unwrap();
        choose(&mut studio, Wanted::Wallpaper, text);
        take(
            &mut studio,
            &format!("inspector-6-own-image-refused-{name}"),
        );

        look(&mut studio, [background(BackgroundStyle::None)]);
        take(&mut studio, &format!("inspector-7-none-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn inspector_cursor() {
    if gpu("inspector_cursor").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording().with_input();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.inspector(|i, _, cx| i.show(Tab::Cursor, cx));
        take(&mut studio, &format!("inspector-8-cursor-{name}"));
        let cursor = CursorSet {
            scale: Some(2.5),
            hide_idle: Some(true),
            ripple: Some(RippleChange {
                enabled: Some(true),
                ..RippleChange::default()
            }),
            ..CursorSet::default()
        };
        let keys = KeysSet {
            show: Some(true),
            scale: Some(1.5),
            ..KeysSet::default()
        };
        look(&mut studio, [cursor.into(), keys.into()]);
        for _ in 0..14 {
            studio.key("right");
        }
        scroll_down(&mut studio);
        take(&mut studio, &format!("inspector-9-cursor-and-keys-{name}"));
        studio.end();

        let recording = self::recording();
        recording.set("cursor_in_video", true.into());
        let mut studio = open(&recording, mode, 1100., 720.);
        studio.inspector(|i, _, cx| i.show(Tab::Cursor, cx));
        take(&mut studio, &format!("inspector-10-cursor-in-video-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn inspector_small_and_live() {
    if gpu("inspector_small_and_live").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording().with_input();
        let agent = recording.agent();
        let mut studio = open(&recording, mode, 1100., 720.);
        take(
            &mut studio,
            &format!("inspector-11-read-only-smallest-{name}"),
        );
        studio.end();
        drop(agent);

        let mut studio = open(&recording, mode, 1100., 720.);
        take(&mut studio, &format!("inspector-12-smallest-{name}"));
        let track = studio.inspector(|i, _, cx| i.slider(Knob::Padding).read(cx).track());
        let at = |along: f32| point(track.left() + track.size.width * along, track.center().y);
        studio.press(at(0.2));
        studio.move_to(at(0.6), true);
        take(
            &mut studio,
            &format!("inspector-13-dragging-padding-{name}"),
        );
        studio.release(at(0.6));
        let shape = StyleSet {
            aspect: Some(VideoAspect::Square),
            ..StyleSet::default()
        };
        look(&mut studio, [shape.into()]);
        studio.inspector(|i, _, cx| i.show_library(Library::Color, cx));
        studio
            .inspector(|i, window, cx| window.focus(&i.slider(Knob::Padding).focus_handle(cx), cx));
        for _ in 0..3 {
            studio.key("tab");
        }
        take(&mut studio, &format!("inspector-14-square-keyboard-{name}"));
        studio.end();
    }
}
