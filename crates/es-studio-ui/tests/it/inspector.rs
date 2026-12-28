use crate::recording::Recording;
use crate::session::mark;
use crate::studio::{Studio, gpu};
use es_model::BackgroundStyle;
use es_model::studio::{Corner, VideoAspect, VideoFit, VideoStyle};
use es_studio::ops::{Batch, Op, StyleSet, WatermarkSet};
use es_studio_ui::inspector::{Knob, Library, Tab, Wanted};
use es_studio_ui::playback::Playback;
use es_studio_ui::window::Place;
use es_studio_ui::{ReadOnly, State};
use es_ui::tokens::ThemeMode;
use gpui::{
    Focusable, Modifiers, MouseButton, MouseDownEvent, Pixels, PlatformInput, Point, Task, point,
    px,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn tall(recording: &Recording) -> Studio {
    let mut studio = Studio::start(recording, ThemeMode::Dark, 1100., 2000.);
    studio.wait_for_picture();
    studio
}

fn style(studio: &mut Studio) -> VideoStyle {
    studio.session(|s, _| s.document().unwrap().style.clone())
}

pub fn last_step(studio: &mut Studio) -> Option<String> {
    studio.session(|s, _| s.undo_step().and_then(|step| step.label.clone()))
}

pub fn undo_steps(studio: &mut Studio) -> usize {
    studio.session(|s, cx| {
        let selected = s.selection().clone();
        let mut steps = 0;
        while s.undo(cx).is_some() {
            steps += 1;
        }
        for _ in 0..steps {
            s.redo(cx);
        }
        s.select(selected, cx);
        steps
    })
}

pub fn value(studio: &mut Studio, knob: Knob) -> f64 {
    studio.inspector(|i, _, cx| i.slider(knob).read(cx).value())
}

fn at(studio: &mut Studio, knob: Knob, along: f32) -> Point<Pixels> {
    let track = studio.inspector(|i, _, cx| i.slider(knob).read(cx).track());
    point(track.left() + track.size.width * along, track.center().y)
}

pub fn drag(studio: &mut Studio, knob: Knob, stops: &[f32]) {
    let from = at(studio, knob, stops[0]);
    studio.press(from);
    for along in stops {
        let to = at(studio, knob, *along);
        studio.move_to(to, true);
    }
    let to = at(studio, knob, *stops.last().unwrap());
    studio.release(to);
}

pub fn focus(studio: &mut Studio, knob: Knob) {
    studio.inspector(|i, window, cx| {
        let focus = i.slider(knob).focus_handle(cx);
        window.focus(&focus, cx);
    });
}

pub fn is_disabled(studio: &mut Studio, knob: Knob) -> bool {
    studio.inspector(|i, _, cx| i.slider(knob).read(cx).is_disabled())
}

fn watermark(path: &Path) -> Op {
    WatermarkSet {
        image: Some(Some(path.to_path_buf())),
        ..WatermarkSet::default()
    }
    .into()
}

pub fn picture(recording: &Recording, name: &str) -> PathBuf {
    let path = recording.dir.with_file_name(name);
    image::RgbaImage::from_pixel(40, 20, image::Rgba([255, 0, 0, 255]))
        .save(&path)
        .unwrap();
    path.canonicalize().unwrap()
}

pub fn answer_with(studio: &mut Studio, path: &Path) {
    let path = path.to_path_buf();
    studio.inspector(|i, _, _| {
        i.set_chooser(Rc::new(move |_, _| Task::ready(Some(path.clone()))));
    });
}

pub fn until_step(studio: &mut Studio, step: &str) {
    let window = studio.window.clone();
    studio.app.until(step, |cx| {
        let session = window.read(cx).session().read(cx);
        session.undo_step().and_then(|s| s.label.as_deref()) == Some(step)
    });
}

const EACH: [(Tab, Knob, &str); 10] = [
    (Tab::Background, Knob::Padding, "Change Padding"),
    (Tab::Background, Knob::Corners, "Change Corners"),
    (Tab::Background, Knob::Shadow, "Change Shadow"),
    (Tab::Background, Knob::MarkSize, "Change Watermark Size"),
    (
        Tab::Background,
        Knob::MarkOpacity,
        "Change Watermark Opacity",
    ),
    (Tab::Cursor, Knob::CursorSize, "Change Cursor Size"),
    (Tab::Cursor, Knob::Blur, "Change Motion Blur"),
    (Tab::Cursor, Knob::Delay, "Change Hiding Delay"),
    (Tab::Cursor, Knob::Shrink, "Change Click Shrink"),
    (Tab::Cursor, Knob::KeysSize, "Change Keys Size"),
];

#[test]
fn a_drag_of_any_slider_is_one_named_step() {
    needs_gpu!("a_drag_of_any_slider_is_one_named_step");
    let recording = Recording::new().with_input();
    let logo = picture(&recording, "logo.png");
    let mut studio = tall(&recording);
    studio.apply([watermark(&logo)]);
    studio.session(|s, cx| {
        let mut on = s.document().unwrap().style.clone();
        on.cursor.hide_idle = true;
        on.keys.show = true;
        let ops = [(&on.cursor).into(), (&on.keys).into()].map(|set: SetOrKeys| match set {
            SetOrKeys::Cursor(c) => Op::from(c),
            SetOrKeys::Keys(k) => Op::from(k),
        });
        s.apply(&Batch::new(ops), cx).unwrap();
    });
    let steps = undo_steps(&mut studio);
    for (tab, knob, step) in EACH {
        studio.inspector(|i, _, cx| i.show(tab, cx));
        studio.pass(Duration::from_secs(1));
        let before = style(&mut studio);
        let was = value(&mut studio, knob);
        drag(&mut studio, knob, &[0.3, 0.5, 0.95, 0.6]);
        let now = value(&mut studio, knob);
        assert!((now - was).abs() > 1e-3, "{knob:?} stayed at {was}");
        assert_ne!(style(&mut studio), before, "{knob:?}");
        assert_eq!(last_step(&mut studio).as_deref(), Some(step));
        assert_eq!(undo_steps(&mut studio), steps + 1, "{knob:?}");
        studio.key("ctrl-z");
        assert_eq!(style(&mut studio), before, "{knob:?} undone");
        assert!(
            (value(&mut studio, knob) - was).abs() < 1e-9,
            "{knob:?} shown"
        );
    }
    studio.end();
}

enum SetOrKeys {
    Cursor(es_studio::ops::CursorSet),
    Keys(es_studio::ops::KeysSet),
}

impl From<&es_model::studio::CursorStyle> for SetOrKeys {
    fn from(style: &es_model::studio::CursorStyle) -> Self {
        SetOrKeys::Cursor(style.into())
    }
}

impl From<&es_model::studio::KeysStyle> for SetOrKeys {
    fn from(style: &es_model::studio::KeysStyle) -> Self {
        SetOrKeys::Keys(style.into())
    }
}

#[test]
fn a_run_of_arrow_keys_is_one_step_and_leaves_the_playhead() {
    needs_gpu!("a_run_of_arrow_keys_is_one_step_and_leaves_the_playhead");
    let recording = Recording::new();
    let mut studio = tall(&recording);
    drag(&mut studio, Knob::Padding, &[0.2, 0.4]);
    let dragged = value(&mut studio, Knob::Padding);
    for _ in 0..4 {
        studio.key("right");
    }
    studio.key("left");
    let expected = dragged + 0.03;
    assert!((style(&mut studio).padding - expected).abs() < 1e-9);
    assert_eq!(studio.playback(|p, _| p.frame()), 0);
    assert_eq!(undo_steps(&mut studio), 2, "the drag, and the run");

    focus(&mut studio, Knob::Shadow);
    studio.key("right");
    focus(&mut studio, Knob::Padding);
    studio.key("right");
    assert_eq!(undo_steps(&mut studio), 4, "another slider ends the run");
    studio.end();
}

#[test]
fn a_double_click_on_the_label_restores_the_default_in_one_step() {
    needs_gpu!("a_double_click_on_the_label_restores_the_default_in_one_step");
    let recording = Recording::new();
    let mut studio = tall(&recording);
    drag(&mut studio, Knob::Padding, &[0.9, 0.8]);
    let chosen = style(&mut studio);
    let label = at(&mut studio, Knob::Padding, 0.) + point(px(20.), px(0.));
    studio.click(label, Modifiers::default());
    studio.send(PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position: label,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    }));
    studio.release(label);
    let plain = VideoStyle::default().padding;
    assert_eq!(style(&mut studio).padding, plain);
    assert_eq!(value(&mut studio, Knob::Padding), plain);
    assert_eq!(undo_steps(&mut studio), 2);
    studio.key("ctrl-z");
    assert_eq!(style(&mut studio), chosen);
    studio.end();
}

#[test]
fn a_drag_joins_no_other_drag_and_survives_an_undo() {
    needs_gpu!("a_drag_joins_no_other_drag_and_survives_an_undo");
    let recording = Recording::new();
    let mut studio = tall(&recording);
    studio.session(|s, cx| s.drag(&mark("held"), cx)).unwrap();
    drag(&mut studio, Knob::Shadow, &[0.6, 0.9]);
    let markers = studio.session(|s, _| s.document().unwrap().markers.len());
    assert_eq!((markers, undo_steps(&mut studio)), (1, 2));

    let from = at(&mut studio, Knob::Padding, 0.5);
    studio.press(from);
    studio.key("ctrl-z");
    assert_eq!(style(&mut studio).padding, VideoStyle::default().padding);
    let to = at(&mut studio, Knob::Padding, 0.8);
    studio.move_to(to, true);
    studio.release(to);
    assert!((style(&mut studio).padding - 0.36).abs() < 0.01);
    assert_eq!(undo_steps(&mut studio), 3);

    studio.key("right");
    let on_the_picture = point(px(700.), px(300.));
    studio.click(on_the_picture, Modifiers::default());
    studio.session(|s, cx| s.drag(&mark("next"), cx)).unwrap();
    assert_eq!(undo_steps(&mut studio), 5, "the next drag has its own step");
    studio.end();
}

#[test]
fn every_choice_can_be_made_with_the_keyboard_and_is_one_step() {
    needs_gpu!("every_choice_can_be_made_with_the_keyboard_and_is_one_step");
    let recording = Recording::new().with_input();
    let logo = picture(&recording, "logo.png");
    let mut studio = tall(&recording);
    answer_with(&mut studio, &logo);
    let tab = |studio: &mut Studio, times: usize| (0..times).for_each(|_| studio.key("tab"));

    focus(&mut studio, Knob::Shadow);
    tab(&mut studio, 2);
    studio.key("right");
    assert_eq!(style(&mut studio).aspect, VideoAspect::SixteenNine);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Change Shape"));
    tab(&mut studio, 1);
    studio.key("right");
    assert_eq!(style(&mut studio).fit, VideoFit::Fill);
    tab(&mut studio, 1);
    studio.key("enter");
    until_step(&mut studio, "Set Watermark");
    assert_eq!(style(&mut studio).watermark.unwrap().image, logo);
    focus(&mut studio, Knob::MarkSize);
    studio.key("shift-tab");
    studio.key("left");
    let corner = style(&mut studio).watermark.unwrap().corner;
    assert_eq!(corner, Corner::BottomLeft);
    studio.key("shift-tab");
    studio.key("enter");
    assert_eq!(style(&mut studio).watermark, None);

    focus(&mut studio, Knob::Padding);
    studio.key("shift-tab");
    studio.key("right");
    let BackgroundStyle::Gradient(jade) = style(&mut studio).background else {
        panic!("not a gradient");
    };
    assert_eq!(jade.id, "jade");
    tab(&mut studio, 1);
    for _ in 0..3 {
        studio.key("shift-tab");
    }
    studio.key("enter");
    assert_eq!(style(&mut studio).background, BackgroundStyle::None);
    studio.key("shift-tab");
    assert!(studio.inspector(|i, window, _| i.looks_button().is_focused(window)));
    studio.key("shift-tab");
    studio.key("left");
    studio.key("right");
    assert_eq!(studio.inspector(|i, _, _| i.tab()), Tab::Cursor);
    assert_eq!(undo_steps(&mut studio), 7);

    focus(&mut studio, Knob::CursorSize);
    tab(&mut studio, 2);
    studio.key("right");
    assert_eq!(last_step(&mut studio).as_deref(), Some("Change Smoothing"));
    focus(&mut studio, Knob::Blur);
    tab(&mut studio, 2);
    studio.key("enter");
    assert!(style(&mut studio).cursor.hide_idle);
    focus(&mut studio, Knob::Shrink);
    tab(&mut studio, 2);
    studio.key("enter");
    assert!(style(&mut studio).cursor.ripple.enabled);
    tab(&mut studio, 1);
    studio.key("right");
    let red = style(&mut studio).cursor.ripple.color;
    assert!(red.r > 0.9 && red.b < 0.3, "{red:?}");
    focus(&mut studio, Knob::CursorSize);
    studio.key("shift-tab");
    studio.key("enter");
    assert!(!style(&mut studio).cursor.show);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Hide Cursor"));
    assert!(is_disabled(&mut studio, Knob::CursorSize));
    assert!(!style(&mut studio).keys.show);
    assert_eq!(undo_steps(&mut studio), 12);
    studio.end();
}

#[test]
fn a_file_that_is_no_picture_is_refused_and_changes_nothing() {
    needs_gpu!("a_file_that_is_no_picture_is_refused_and_changes_nothing");
    let recording = Recording::new();
    let mut studio = tall(&recording);
    let text = recording.dir.with_file_name("notes.txt");
    fs::write(&text, "words").unwrap();
    for wanted in [Wanted::Wallpaper, Wanted::Watermark] {
        answer_with(&mut studio, &text);
        studio.inspector(|i, _, cx| i.choose(wanted, cx));
        let window = studio.window.clone();
        studio.app.until("a refusal", |cx| {
            let inspector = window.read(cx).inspector().read(cx);
            inspector.refused(wanted).is_some()
        });
        assert_eq!(style(&mut studio), VideoStyle::default());
    }

    let real = picture(&recording, "beach.png");
    let link = recording.dir.with_file_name("link.png");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    answer_with(&mut studio, &link);
    studio.inspector(|i, _, cx| i.choose(Wanted::Wallpaper, cx));
    until_step(&mut studio, "Change Background");
    let expected = BackgroundStyle::Wallpaper { path: real.clone() };
    assert_eq!(style(&mut studio).background, expected);
    assert_eq!(studio.inspector(|i, _, _| i.library()), Library::Wallpaper);
    let state = es_store::state::open(&recording.paths()).unwrap();
    assert_eq!(state.value.recent_wallpapers, [real]);
    assert!(studio.inspector(|i, _, _| i.refused(Wanted::Wallpaper).is_none()));
    studio.end();
}

fn stays(studio: &mut Studio, knobs: &[Knob]) {
    let before = style(studio);
    for knob in knobs {
        assert!(is_disabled(studio, *knob), "{knob:?}");
        drag(studio, *knob, &[0.2, 0.7]);
        assert_eq!(style(studio), before, "{knob:?}");
    }
}

const ON_THE_CURSOR_TAB: [Knob; 5] = [
    Knob::CursorSize,
    Knob::Blur,
    Knob::Delay,
    Knob::Shrink,
    Knob::KeysSize,
];

#[test]
fn what_was_not_recorded_cannot_be_changed_and_the_reason_is_given() {
    needs_gpu!("what_was_not_recorded_cannot_be_changed_and_the_reason_is_given");
    let baked = Recording::new().with_input();
    baked.set("cursor_in_video", true.into());
    let silent = Recording::new();
    silent.keep_cursor_apart();
    for (recording, words) in [(baked, "part of this video"), (silent, "not recorded")] {
        let mut studio = tall(&recording);
        assert_eq!(studio.inspector(|i, _, cx| i.why_not(cx)), None);
        studio.inspector(|i, _, cx| i.show(Tab::Cursor, cx));
        let why = studio.inspector(|i, _, cx| i.why_not(cx)).unwrap();
        assert!(why.contains(words), "{why}");
        stays(&mut studio, &ON_THE_CURSOR_TAB);
        studio.end();
    }

    let no_keys = Recording::new().with_input();
    fs::remove_file(no_keys.dir.join("keys.jsonl")).unwrap();
    let mut studio = tall(&no_keys);
    studio.inspector(|i, _, cx| i.show(Tab::Cursor, cx));
    assert_eq!(studio.inspector(|i, _, cx| i.why_not(cx)), None);
    assert!(!studio.session(|s, _| s.has_keys()));
    assert!(!is_disabled(&mut studio, Knob::CursorSize));
    stays(&mut studio, &[Knob::KeysSize]);
    studio.end();
}

#[test]
fn a_video_an_agent_edits_shows_its_look_and_keeps_it() {
    needs_gpu!("a_video_an_agent_edits_shows_its_look_and_keeps_it");
    let recording = Recording::new().with_input();
    let agent = recording.agent();
    let mut studio = tall(&recording);
    let State::ReadOnly(why) = studio.state() else {
        panic!("not read only");
    };
    assert!(matches!(why, ReadOnly::Held(_)));
    assert_eq!(
        studio.inspector(|i, _, cx| i.why_not(cx)),
        Some(why.message())
    );
    stays(&mut studio, &[Knob::Padding, Knob::Corners, Knob::Shadow]);
    studio.key("tab");
    studio.key("enter");
    studio.key("right");
    assert_eq!(style(&mut studio), VideoStyle::default());
    studio.inspector(|i, _, cx| i.show(Tab::Cursor, cx));
    stays(&mut studio, &ON_THE_CURSOR_TAB);
    drop(agent);
    studio.end();
}

#[test]
fn a_change_from_elsewhere_shows_and_playing_redraws_nothing() {
    needs_gpu!("a_change_from_elsewhere_shows_and_playing_redraws_nothing");
    let recording = Recording::made_of(
        "demo.easyshot",
        &["-f", "lavfi", "-i", "testsrc2=s=320x180:r=60:d=4"],
    );
    let mut studio = Studio::open(&recording);
    let draws = |studio: &mut Studio| studio.inspector(|i, _, _| i.draws());
    let before = draws(&mut studio);
    let op = StyleSet {
        shadow: Some(0.9),
        ..StyleSet::default()
    };
    studio.apply([op.into()]);
    assert_eq!(value(&mut studio, Knob::Shadow), 0.9);
    assert!(draws(&mut studio) > before, "the new value was not drawn");
    studio.key("ctrl-z");
    assert_eq!(
        value(&mut studio, Knob::Shadow),
        VideoStyle::default().shadow
    );

    studio.pass(Duration::from_secs(1));
    let still = draws(&mut studio);
    studio.key("space");
    studio.until("playing", Playback::is_playing);
    studio.until("two seconds", |p| p.frame() > 120);
    studio.key("k");
    studio.until("a pause", |p| !p.is_playing());
    for _ in 0..10 {
        studio.key("left");
    }
    let drawn = draws(&mut studio) - still;
    assert!(drawn <= 2, "drawn {drawn} times while the video moved");
    studio.end();
}

#[test]
fn typing_a_value_is_no_shortcut_and_ctrl_i_still_hides_the_pane() {
    needs_gpu!("typing_a_value_is_no_shortcut_and_ctrl_i_still_hides_the_pane");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    studio.update(|_, window, _| window.activate_window());
    focus(&mut studio, Knob::Padding);
    studio.key("tab");
    for key in ["1", "2", "space", "c", "backspace", "backspace"] {
        studio.type_key(key);
    }
    let clips = studio.session(|s, _| s.document().unwrap().clips.len());
    assert_eq!(clips, 1);
    assert!(!studio.playback(|p, _| p.is_playing()));
    studio.type_key("enter");
    assert_eq!(style(&mut studio).padding, 0.12);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Change Padding"));

    focus(&mut studio, Knob::Padding);
    studio.key("tab");
    studio.key("ctrl-i");
    assert!(!studio.update(|this, _, _| this.is_open(Place::Inspector)));
    studio.key("ctrl-i");
    assert!(studio.update(|this, _, _| this.is_open(Place::Inspector)));
    studio.end();
}

#[test]
fn the_focus_is_scrolled_into_view() {
    needs_gpu!("the_focus_is_scrolled_into_view");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    focus(&mut studio, Knob::Shadow);
    for _ in 0..4 {
        studio.key("tab");
    }
    let scrolled = studio.inspector(|i, _, _| i.scroll().offset().y);
    assert!(scrolled < px(-50.), "{scrolled:?}");
    studio.end();
}
