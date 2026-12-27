use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_engine::player::Seek;
use es_model::studio::Speed;
use es_studio::TimeMap;
use es_studio::ops::{ClipSet, DeleteClip, Op};
use es_studio_ui::{FrameEvent, Frames};
use gpui::Context;
use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

type Events = Rc<RefCell<Vec<FrameEvent>>>;

/// A second of red, then a second of blue.
fn colours() -> Recording {
    let colour = |c| format!("color=c={c}:s=320x180:r=30:d=1");
    let (red, blue) = (colour("red"), colour("blue"));
    let video = [
        "-f",
        "lavfi",
        "-i",
        &red,
        "-f",
        "lavfi",
        "-i",
        &blue,
        "-filter_complex",
        "concat=n=2:v=1:a=0",
    ];
    Recording::made_of("demo.easyshot", &video)
}

fn open(recording: &Recording) -> (Studio, Events) {
    let mut studio = Studio::open(recording);
    let events = Events::default();
    let got = events.clone();
    studio.update(|this, _, cx| {
        let frames = this.frames().clone();
        cx.subscribe(&frames, move |_, _, event: &FrameEvent, _| {
            got.borrow_mut().push(event.clone());
        })
        .detach();
    });
    (studio, events)
}

fn frames<R>(studio: &mut Studio, f: impl FnOnce(&mut Frames, &mut Context<Frames>) -> R) -> R {
    studio.update(|this, _, cx| this.frames().clone().update(cx, f))
}

fn seek(studio: &mut Studio, frame: i64) {
    studio.update(|this, _, cx| {
        let playback = this.playback().clone();
        playback.update(cx, |p, cx| p.seek(frame, Seek::Exact, cx));
    });
}

fn centre(png: &[u8]) -> ((u32, u32), [u8; 3]) {
    let picture = image::load_from_memory(png).unwrap().to_rgba8();
    let size = picture.dimensions();
    let [r, g, b, _] = picture.get_pixel(size.0 / 2, size.1 / 2).0;
    (size, [r, g, b])
}

#[test]
fn the_key_copies_the_frame_shown_at_the_recordings_size() {
    needs_gpu!("the_key_copies_the_frame_shown_at_the_recordings_size");
    let recording = colours();
    let (mut studio, events) = open(&recording);
    for (frame, red) in [(0, true), (45, false)] {
        seek(&mut studio, frame);
        studio.key("ctrl-shift-c");
        studio
            .app
            .until("a picture to copy", |_| !events.borrow().is_empty());
        let Some(FrameEvent::Copy(png)) = events.borrow_mut().pop() else {
            panic!("not a copy");
        };
        let (size, [r, _, b]) = centre(&png);
        assert_eq!(size, (320, 180));
        assert_eq!((r > 200, b > 200), (red, !red), "{r} {b} at {frame}");
    }
    frames(&mut studio, |f, cx| f.copied(true, cx));
    let said = frames(&mut studio, |f, _| f.said().cloned());
    assert_eq!(said.as_deref(), Some("Frame copied"));
    studio.pass(std::time::Duration::from_secs(5));
    assert_eq!(frames(&mut studio, |f, _| f.said().cloned()), None);
    studio.end();
}

#[test]
fn the_frame_key_is_left_to_a_field_being_typed_in() {
    needs_gpu!("the_frame_key_is_left_to_a_field_being_typed_in");
    let recording = colours();
    let (mut studio, events) = open(&recording);
    studio.wait_for_lanes();
    studio.key("m");
    studio.key("m");
    studio.type_key("ctrl-shift-c");
    studio.pass(std::time::Duration::from_secs(1));
    assert!(events.borrow().is_empty());
    studio.key("escape");
    studio.key("ctrl-shift-c");
    studio
        .app
        .until("a picture to copy", |_| !events.borrow().is_empty());
    studio.end();
}

#[test]
fn a_frame_for_the_editor_is_named_and_a_waiting_request_is_replaced() {
    needs_gpu!("a_frame_for_the_editor_is_named_and_a_waiting_request_is_replaced");
    let recording = colours();
    let (mut studio, events) = open(&recording);
    frames(&mut studio, |f, cx| {
        f.copy(cx);
        f.copy(cx);
        f.open_in_editor(cx);
    });
    studio
        .app
        .until("both pictures", |_| events.borrow().len() >= 2);
    studio.pass(std::time::Duration::from_secs(1));
    let events = events.borrow();
    assert!(
        matches!(&events[..], [FrameEvent::Copy(_), FrameEvent::Edit { name, .. }]
            if name == "demo 00.00.00.png"),
        "{}",
        events.len()
    );
    studio.end();
}

#[test]
fn a_frame_whose_source_is_gone_names_the_file() {
    needs_gpu!("a_frame_whose_source_is_gone_names_the_file");
    let recording = colours();
    let (mut studio, events) = open(&recording);
    fs::remove_file(recording.dir.join("screen.mkv")).unwrap();
    frames(&mut studio, |f, cx| f.copy(cx));
    let window = studio.window.clone();
    studio.app.until("the error", |cx| {
        window.read(cx).frames().read(cx).said().is_some()
    });
    let said = frames(&mut studio, |f, _| f.said().cloned()).unwrap();
    assert!(said.contains("screen.mkv"), "{said}");
    assert!(events.borrow().is_empty());
    studio.end();
}

#[test]
fn closing_the_window_drops_the_frame_being_drawn() {
    needs_gpu!("closing_the_window_drops_the_frame_being_drawn");
    let recording = colours();
    let (mut studio, events) = open(&recording);
    studio.update(|this, window, cx| {
        this.frames().clone().update(cx, |f, cx| f.copy(cx));
        this.close(window, cx);
    });
    studio.pass(std::time::Duration::from_secs(2));
    assert!(!studio.is_open());
    assert!(events.borrow().is_empty());
}

#[test]
fn the_cover_is_marked_gone_to_undone_and_left_when_cut_away() {
    needs_gpu!("the_cover_is_marked_gone_to_undone_and_left_when_cut_away");
    let recording = colours();
    let (mut studio, _) = open(&recording);
    let clip = studio.session(|s, _| s.document().unwrap().clips[0].id);
    // At one and a half speed most frames fall between the source's.
    studio.apply([Op::from(ClipSet {
        speed_percent: Some(Speed::from_percent(150).unwrap()),
        ..ClipSet::new(clip)
    })]);
    seek(&mut studio, 7);
    frames(&mut studio, |f, cx| f.use_as_cover(cx));
    let exported = studio.session(|s, _| {
        let doc = s.document().unwrap();
        TimeMap::new(doc).frames_of(doc.cover_frame.unwrap()).next()
    });
    assert_eq!(exported, Some(7));
    assert!(frames(&mut studio, |f, cx| f.on_cover(cx)));
    let label = studio.session(|s, _| s.undo_step().unwrap().label.clone());
    assert_eq!(label.as_deref(), Some("Set Cover"));

    seek(&mut studio, 20);
    assert!(!frames(&mut studio, |f, cx| f.on_cover(cx)));
    frames(&mut studio, |f, cx| f.go_to_cover(cx));
    assert_eq!(studio.playback(|p, _| p.frame()), 7);

    let cover = |studio: &mut Studio| studio.session(|s, _| s.document().unwrap().cover_frame);
    let chosen = cover(&mut studio);
    studio.key("ctrl-z");
    assert_eq!(cover(&mut studio), None);
    studio.key("ctrl-shift-z");
    assert_eq!(cover(&mut studio), chosen);

    seek(&mut studio, 15);
    studio.key("ctrl-b");
    studio.apply([Op::from(DeleteClip { id: clip.into() })]);
    assert_eq!(cover(&mut studio), chosen);
    seek(&mut studio, 0);
    assert!(!frames(&mut studio, |f, cx| f.on_cover(cx)));
    frames(&mut studio, |f, cx| f.go_to_cover(cx));
    assert_eq!(studio.playback(|p, _| p.frame()), 0);
    frames(&mut studio, |f, cx| f.remove_cover(cx));
    assert_eq!(cover(&mut studio), None);
    studio.end();
}

#[test]
fn the_frame_menu_opens_and_closes() {
    needs_gpu!("the_frame_menu_opens_and_closes");
    let recording = colours();
    let (mut studio, _) = open(&recording);
    studio.update(|this, window, cx| {
        let frames = this.frames().clone();
        frames.update(cx, |f, cx| {
            f.open_menu(gpui::point(gpui::px(900.), gpui::px(500.)), window, cx)
        });
    });
    assert!(frames(&mut studio, |f, _| f.has_menu()));
    studio.key("escape");
    assert!(!frames(&mut studio, |f, _| f.has_menu()));
    studio.end();
}
