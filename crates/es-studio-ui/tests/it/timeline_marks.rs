use crate::recording::Recording;
use crate::studio::{Studio, gpu, marker_at};
use crate::timeline::{ALT, CTRL, NONE, beside, frame, ids, long, on_clip, seek, selected, split};
use es_model::studio::{EditRange, FrameRate, Speed, Ticks};
use es_studio::TimeMap;
use es_studio::ops::{ClipAdd, ClipSet, DeleteClip, Op, Span};
use es_studio_ui::State;
use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, Pixels, PlatformInput, Point};
use std::ops::Range;
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn range(studio: &mut Studio) -> Option<Range<i64>> {
    studio.timeline(|t, _| t.points().range.clone())
}

pub fn stored(studio: &mut Studio) -> Option<EditRange> {
    studio.session(|s, _| s.document().unwrap().range)
}

fn flags(studio: &mut Studio) -> Vec<(i64, String)> {
    studio.timeline(|t, _| {
        let flags = t.points().flags.iter();
        flags.map(|f| (f.frame, f.name.clone())).collect()
    })
}

fn flag(frame: i64, name: &str) -> (i64, String) {
    (frame, name.to_owned())
}

fn markers(studio: &mut Studio) -> usize {
    studio.session(|s, _| s.document().unwrap().markers.len())
}

pub fn undo_label(studio: &mut Studio) -> Option<String> {
    studio.session(|s, _| s.undo_step().and_then(|step| step.label.clone()))
}

pub fn refused(studio: &mut Studio) -> Option<String> {
    studio.timeline(|t, _| t.refused().map(ToString::to_string))
}

fn is_naming(studio: &mut Studio) -> bool {
    studio.timeline(|t, _| t.naming().is_some())
}

pub fn on_ruler(studio: &mut Studio, frame: i64) -> Point<Pixels> {
    studio.timeline(|t, _| t.place(frame))
}

fn on_flag(studio: &mut Studio, frame: i64) -> Point<Pixels> {
    beside(studio.timeline(|t, _| t.flag_place(frame)), 1.)
}

fn focused(studio: &mut Studio) -> Option<i64> {
    studio.update(|this, window, cx| {
        let timeline = this.timeline().read(cx);
        timeline.focused_flag(window).map(|f| f.frame)
    })
}

pub fn double_click(studio: &mut Studio, position: Point<Pixels>) {
    let (button, modifiers) = (MouseButton::Left, NONE);
    for click_count in [1, 2] {
        studio.send(PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count,
            first_mouse: false,
        }));
        studio.send(PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers,
            click_count,
        }));
    }
}

fn write(studio: &mut Studio, keys: &[&'static str]) {
    for key in keys {
        studio.type_key(key);
    }
}

pub fn at_speed(studio: &mut Studio, index: usize, percent: u32) -> Op {
    ClipSet {
        speed_percent: Speed::from_percent(percent).ok(),
        ..ClipSet::new(ids(studio)[index])
    }
    .into()
}

pub fn without(studio: &mut Studio, index: usize) -> Op {
    let id = ids(studio)[index].into();
    DeleteClip { id }.into()
}

pub fn frames(count: i64) -> Ticks {
    FrameRate::FPS_30.frame_start(count)
}

#[test]
fn m_adds_a_marker_and_then_names_it() {
    needs_gpu!("m_adds_a_marker_and_then_names_it");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    seek(&mut studio, 60);
    studio.key("m");
    assert_eq!(flags(&mut studio), [flag(60, "")]);
    assert!(!is_naming(&mut studio));
    let steps = undo_label(&mut studio);
    studio.key("m");
    assert!(is_naming(&mut studio));
    write(
        &mut studio,
        &["m", "i", "o", "space", "s", "up", "down", "n", "left"],
    );
    assert_eq!(frame(&mut studio), 60, "arrows stay in the name");
    assert_eq!(markers(&mut studio), 1);
    assert_eq!(range(&mut studio), None);
    assert!(!studio.playback(|p, _| p.is_playing()));
    studio.type_key("enter");
    assert!(!is_naming(&mut studio));
    let name = flags(&mut studio)[0].1.clone();
    assert!(name.starts_with("mio s"), "{name}");
    assert_eq!(focused(&mut studio), Some(60));
    studio.key("ctrl-z");
    assert_eq!(undo_label(&mut studio), steps, "one step for a name");

    studio.key("m");
    write(&mut studio, &["x", "escape"]);
    assert!(!is_naming(&mut studio));
    assert_eq!(flags(&mut studio), [flag(60, "")], "Esc keeps the old name");
    studio.key("m");
    write(&mut studio, &["x"]);
    studio.update(|_, window, _| window.activate_window());
    let elsewhere = on_clip(&mut studio, 100);
    studio.click(elsewhere, NONE);
    assert_eq!(flags(&mut studio), [flag(60, "x")], "a click keeps the new");
    studio.key("m");
    write(&mut studio, &["backspace", "enter"]);
    assert_eq!(flags(&mut studio), [flag(60, "")], "a name can be empty");
    studio.key("ctrl-z");
    studio.key("ctrl-z");
    studio.key("ctrl-z");
    assert_eq!(markers(&mut studio), 0);
    studio.end();
}

#[test]
fn a_marker_in_a_slow_clip_is_found_again_where_it_was_put() {
    needs_gpu!("a_marker_in_a_slow_clip_is_found_again_where_it_was_put");
    let recording = long(4);
    let mut studio = Studio::open(&recording);
    let slow = at_speed(&mut studio, 0, 50);
    studio.apply([slow]);
    for place in [80, 121] {
        seek(&mut studio, place);
        studio.key("m");
        studio.key("m");
        assert!(is_naming(&mut studio), "at {place}");
        studio.key("escape");
    }
    assert_eq!(markers(&mut studio), 2);
    studio.end();
}

#[test]
fn a_flag_is_clicked_dragged_and_deleted() {
    needs_gpu!("a_flag_is_clicked_dragged_and_deleted");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(120, 30), marker_at(2., "two"), marker_at(5., "five")]);
    let steps = undo_label(&mut studio);
    let clip = on_clip(&mut studio, 30);
    studio.click(clip, NONE);
    let at = on_flag(&mut studio, 60);
    studio.click(at, NONE);
    assert_eq!(frame(&mut studio), 60);
    assert_eq!(focused(&mut studio), Some(60));
    assert!(selected(&mut studio).is_empty(), "Delete is for the marker");
    assert_eq!(undo_label(&mut studio), steps);

    studio.press(at);
    let near = beside(on_flag(&mut studio, 120), -5.);
    studio.hold(near, NONE);
    assert_eq!(flags(&mut studio)[0], flag(120, "two"), "it snaps");
    let to = on_flag(&mut studio, 180);
    studio.hold(to, ALT);
    assert_eq!(flags(&mut studio), [flag(150, "five"), flag(180, "two")]);
    studio.release(to);
    assert_eq!(focused(&mut studio), Some(180));
    assert_eq!(frame(&mut studio), 60, "a drag is not a click");
    studio.key("ctrl-z");
    assert_eq!(flags(&mut studio), [flag(60, "two"), flag(150, "five")]);
    assert_eq!(undo_label(&mut studio), steps);

    studio.press(at);
    studio.hold(to, ALT);
    studio.key("escape");
    studio.release(to);
    assert_eq!(flags(&mut studio), [flag(60, "two"), flag(150, "five")]);

    studio.click(at, NONE);
    studio.key("delete");
    assert_eq!(flags(&mut studio), [flag(150, "five")]);
    assert_eq!(ids(&mut studio).len(), 2, "no clip is deleted");
    studio.key("ctrl-z");
    assert_eq!(markers(&mut studio), 2);
    let at = on_flag(&mut studio, 150);
    double_click(&mut studio, at);
    assert!(is_naming(&mut studio));
    write(&mut studio, &["6", "enter"]);
    assert_eq!(
        flags(&mut studio)[1],
        flag(150, "6"),
        "it types over the old"
    );
    studio.end();
}

#[test]
fn flags_have_a_menu_and_the_keyboard() {
    needs_gpu!("flags_have_a_menu_and_the_keyboard");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([marker_at(2., "a"), marker_at(5., "b")]);
    let at = on_flag(&mut studio, 60);
    studio.right_click(at);
    assert!(studio.timeline(|t, _| t.has_menu()));
    for key in ["down", "enter"] {
        studio.key(key);
    }
    assert!(!studio.timeline(|t, _| t.has_menu()));
    assert!(is_naming(&mut studio), "Rename");
    write(&mut studio, &["c", "enter"]);
    assert_eq!(flags(&mut studio)[0], flag(60, "c"));

    assert_eq!(focused(&mut studio), Some(60));
    studio.key("shift-tab");
    studio.key("tab");
    assert_eq!(focused(&mut studio), Some(60), "the one last used");
    studio.key("right");
    assert_eq!(focused(&mut studio), Some(150));
    studio.key("enter");
    assert!(is_naming(&mut studio), "Enter");
    studio.key("escape");
    assert_eq!(focused(&mut studio), Some(150));
    studio.key("tab");
    assert_eq!(focused(&mut studio), None, "all flags are one stop");
    studio.key("shift-tab");
    assert_eq!(focused(&mut studio), Some(150));
    studio.key("left");
    assert_eq!(focused(&mut studio), Some(60));
    studio.key("shift-f10");
    for key in ["down", "down", "enter"] {
        studio.key(key);
    }
    assert_eq!(flags(&mut studio), [flag(150, "b")]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Delete Marker"));
    studio.end();
}

#[test]
fn a_cut_marker_comes_back_and_one_shown_twice_is_two_flags() {
    needs_gpu!("a_cut_marker_comes_back_and_one_shown_twice_is_two_flags");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(60, 30), split(120, 30), marker_at(3., "cut")]);
    let cut = without(&mut studio, 1);
    studio.apply([cut]);
    assert!(flags(&mut studio).is_empty());
    assert_eq!(markers(&mut studio), 1);
    studio.key("ctrl-z");
    assert_eq!(flags(&mut studio), [flag(90, "cut")]);

    let source = studio.session(|s, _| s.document().unwrap().sources[0].id);
    let again = ClipAdd {
        range: Span {
            source: source.into(),
            start: frames(75),
            end: frames(105),
        },
        index: None,
        r#as: None,
    };
    studio.apply([again.into()]);
    assert_eq!(flags(&mut studio), [flag(90, "cut"), flag(255, "cut")]);
    for place in [255, 90] {
        let at = on_flag(&mut studio, place);
        studio.click(at, NONE);
        assert_eq!(frame(&mut studio), place);
        assert_eq!(focused(&mut studio), Some(place));
    }
    seek(&mut studio, 250);
    studio.key("i");
    assert!(refused(&mut studio).is_some(), "it can't be told apart");
    assert_eq!(stored(&mut studio), None);
    studio.end();
}

#[test]
fn up_and_down_go_to_every_edit_point_in_order() {
    needs_gpu!("up_and_down_go_to_every_edit_point_in_order");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(120, 30), marker_at(2., ""), marker_at(7., "")]);
    seek(&mut studio, 30);
    studio.key("i");
    seek(&mut studio, 179);
    studio.key("o");
    studio.key("home");
    let edits = [0, 30, 60, 120, 179, 210, 239];
    for place in &edits[1..] {
        studio.key("down");
        assert_eq!(frame(&mut studio), *place);
    }
    studio.key("down");
    assert_eq!(frame(&mut studio), 239);
    for place in edits.iter().rev().skip(1) {
        studio.key("up");
        assert_eq!(frame(&mut studio), *place);
    }

    studio.key("tab");
    let mut presses = 0;
    while studio.playback(|p, _| p.speed()) == 1 {
        studio.key("tab");
        studio.key("down");
        presses += 1;
        assert!(presses < 50, "Tab never reaches the speeds");
        if studio.playback(|p, _| p.speed()) == 1 {
            studio.key("home");
        }
    }
    assert_eq!(frame(&mut studio), 0, "the arrows are the control's");
    studio.end();
}

#[test]
fn the_playhead_trims_and_the_split_tool_snap_to_markers_and_ends() {
    needs_gpu!("the_playhead_trims_and_the_split_tool_snap_to_markers_and_ends");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(120, 30), marker_at(2., "")]);
    seek(&mut studio, 90);
    studio.key("i");
    for (place, by) in [(60, 5.), (90, 5.)] {
        let near = beside(on_ruler(&mut studio, place), by);
        studio.click(near, NONE);
        assert_eq!(frame(&mut studio), place);
        studio.click(near, ALT);
        assert_ne!(frame(&mut studio), place);
    }
    seek(&mut studio, 10);
    let starts = |studio: &mut Studio| {
        let document = studio.session(|s, _| s.document().unwrap().clone());
        let map = TimeMap::new(&document);
        map.clips()
            .iter()
            .map(|c| c.first_frame)
            .collect::<Vec<_>>()
    };
    studio.key("s");
    let near = beside(on_clip(&mut studio, 60), 5.);
    studio.click(near, NONE);
    assert_eq!(starts(&mut studio), [0, 60, 120]);
    studio.key("ctrl-z");
    studio.key("escape");

    let from = beside(on_clip(&mut studio, 120), -3.);
    let near = beside(on_clip(&mut studio, 90), -3. + 5.);
    studio.press(from);
    studio.hold(near, NONE);
    assert_eq!(starts(&mut studio), [0, 90]);
    studio.key("escape");
    studio.release(near);
    studio.end();
}

#[test]
fn a_drag_is_a_step_of_its_own_after_the_export_settings() {
    needs_gpu!("a_drag_is_a_step_of_its_own_after_the_export_settings");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(120, 30), marker_at(2., "")]);
    studio.key("ctrl-e");
    let from = on_flag(&mut studio, 60);
    let to = on_flag(&mut studio, 90);
    let edge = beside(on_clip(&mut studio, 120), -3.);
    let shorter = beside(on_clip(&mut studio, 100), -3.);
    for (from, to) in [(from, to), (edge, shorter)] {
        let fps = studio.export(|e, _, cx| {
            let mut settings = e.settings(cx).unwrap();
            settings.chapters = !settings.chapters;
            e.set(settings.clone(), cx);
            settings.chapters
        });
        studio.press(from);
        studio.hold(to, ALT);
        studio.release(to);
        studio.key("ctrl-z");
        let kept = studio.session(|s, _| s.document().unwrap().export.chapters);
        assert_eq!(kept, fps, "undoing the drag keeps the setting");
    }
    studio.end();
}

#[test]
fn a_read_only_video_shows_its_marks_and_keeps_them() {
    needs_gpu!("a_read_only_video_shows_its_marks_and_keeps_them");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([marker_at(2., "a")]);
    seek(&mut studio, 30);
    studio.key("i");
    studio.key("ctrl-s");
    studio.end();
    let agent = recording.agent();
    let mut studio = Studio::open(&recording);
    assert!(matches!(studio.state(), State::ReadOnly(_)));
    let shown = |studio: &mut Studio| (range(studio), flags(studio));
    let before = (Some(30..240), vec![flag(60, "a")]);
    assert_eq!(shown(&mut studio), before);
    let at = on_flag(&mut studio, 60);
    studio.click(at, NONE);
    assert_eq!(frame(&mut studio), 60, "it can be gone to");
    for key in ["m", "enter", "delete", "o", "alt-x"] {
        studio.key(key);
        assert!(!is_naming(&mut studio));
    }
    let handle = beside(on_ruler(&mut studio, 30), -4.);
    let to = on_flag(&mut studio, 100);
    for from in [at, handle] {
        studio.press(from);
        studio.hold(to, ALT);
        studio.release(to);
    }
    studio.right_click(at);
    for key in ["down", "enter", "escape"] {
        studio.key(key);
    }
    assert_eq!(shown(&mut studio), before);
    assert_eq!(refused(&mut studio), None);
    drop(agent);
    studio.end();
}

#[test]
fn playing_past_marks_leaves_the_lanes_as_they_are() {
    needs_gpu!("playing_past_marks_leaves_the_lanes_as_they_are");
    let recording = long(10);
    let mut studio = Studio::open(&recording);
    studio.apply([marker_at(0.5, "a"), marker_at(1., "b")]);
    seek(&mut studio, 5);
    studio.key("i");
    seek(&mut studio, 200);
    studio.key("o");
    studio.key("home");
    studio.wait_for_lanes();
    studio.key("space");
    studio.until("playing", |p| p.is_playing() && p.frame() > 3);
    let before = studio.timeline(|t, cx| t.drawn(cx));
    studio.until("a second", |p| p.frame() > 40);
    assert_eq!(studio.timeline(|t, cx| t.drawn(cx)), before);
    studio.key("k");
    studio.end();
}

#[test]
fn a_mark_dragged_to_the_edge_of_a_zoomed_view_scrolls_it() {
    needs_gpu!("a_mark_dragged_to_the_edge_of_a_zoomed_view_scrolls_it");
    let recording: Recording = long(20);
    let mut studio = Studio::open(&recording);
    studio.apply([marker_at(0.5, "a")]);
    let start = on_ruler(&mut studio, 0);
    for _ in 0..6 {
        studio.wheel(start, 3., CTRL);
    }
    let from = on_flag(&mut studio, 15);
    studio.press(from);
    let edge = Point::new(gpui::px(1098.), from.y);
    studio.hold(edge, NONE);
    let before = flags(&mut studio)[0].0;
    for _ in 0..60 {
        studio.pass(Duration::from_millis(16));
    }
    studio.release(edge);
    assert!(flags(&mut studio)[0].0 > before + 20);
    studio.end();
}
