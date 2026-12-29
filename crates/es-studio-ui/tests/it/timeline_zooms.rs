#![allow(clippy::single_range_in_vec_init)]

use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, CTRL, NONE, beside, frame, ids, long, on_clip, seek, selected, split};
use crate::timeline_marks::{at_speed, double_click, on_ruler, refused, undo_label, without};
use es_model::studio::{SourceId, ZoomCue};
use es_studio::ops::{ClipMove, Cut, Op, OutputSpan, Span, ZoomAdd, ZoomApplyAll};
use es_studio_ui::{Item, State};
use gpui::{Pixels, Point, point, px};
use std::ops::Range;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

fn source() -> SourceId {
    "src_1".parse().unwrap()
}

pub fn zoom_over(frames: Range<i64>) -> Op {
    let at = crate::timeline_marks::frames;
    ZoomAdd {
        range: Span {
            source: source().into(),
            start: at(frames.start),
            end: at(frames.end),
        },
        scale: None,
        focus: None,
        ease: None,
        r#as: None,
    }
    .into()
}

pub fn cut(frames: Range<i64>) -> Op {
    let at = crate::timeline_marks::frames;
    let output_range = Some(OutputSpan {
        start: at(frames.start),
        end: at(frames.end),
    });
    Cut {
        output_range,
        ..Cut::default()
    }
    .into()
}

fn cues(studio: &mut Studio) -> Vec<ZoomCue> {
    studio.session(|s, _| s.document().unwrap().zoom.cues.clone())
}

fn spans(studio: &mut Studio) -> Vec<Range<i64>> {
    let cues = cues(studio);
    let frame = |t: es_model::studio::Ticks| es_model::studio::FrameRate::FPS_30.nearest_frame(t);
    let spans = cues.iter().map(|c| frame(c.span.start)..frame(c.span.end));
    spans.collect()
}

fn shown(studio: &mut Studio) -> Vec<Vec<Range<i64>>> {
    studio.timeline(|t, _| {
        let zooms = t.zooms().iter();
        let parts = zooms.map(|z| z.stretches.iter().map(|s| s.frames.clone()).collect());
        parts.collect()
    })
}

pub fn on_zoom(studio: &mut Studio, frame: i64) -> Point<Pixels> {
    studio.timeline(|t, _| t.zoom_place(frame)) + point(px(0.), px(12.))
}

fn chosen(studio: &mut Studio) -> Vec<usize> {
    let cues = cues(studio);
    let selected = selected(studio);
    let is_chosen = |c: &ZoomCue| selected.contains(&Item::Zoom(c.id));
    let places = cues.iter().enumerate().filter(|(_, c)| is_chosen(c));
    places.map(|(i, _)| i).collect()
}

fn two_zooms() -> (Recording, Studio) {
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([zoom_over(60..90), zoom_over(150..180)]);
    (recording, studio)
}

fn pull(studio: &mut Studio, from: i64, inside: f32, to: i64) -> Point<Pixels> {
    let from = beside(on_zoom(studio, from), inside);
    let to = beside(on_zoom(studio, to), inside);
    studio.press(from);
    studio.hold(to, ALT);
    to
}

#[test]
fn a_video_without_zooms_has_no_lane_for_them() {
    needs_gpu!("a_video_without_zooms_has_no_lane_for_them");
    let recording = long(4);
    let mut studio = Studio::open(&recording);
    let place = |s: &mut Studio| on_clip(s, 10).y;
    let before = place(&mut studio);
    studio.apply([zoom_over(30..60)]);
    assert!(place(&mut studio) > before, "the video makes room");
    let clip = on_clip(&mut studio, 10);
    studio.click(clip, NONE);
    let first = ids(&mut studio)[0];
    assert_eq!(selected(&mut studio), [Item::Clip(first)]);
    studio.key("ctrl-z");
    assert_eq!(place(&mut studio), before);
    studio.end();
}

#[test]
fn dragging_a_zoom_moves_it_in_one_step_at_the_end() {
    needs_gpu!("dragging_a_zoom_moves_it_in_one_step_at_the_end");
    let (_recording, mut studio) = two_zooms();
    seek(&mut studio, 200);
    let from = on_zoom(&mut studio, 75);
    studio.press(from);
    for by in [10, 40, 20] {
        let to = on_zoom(&mut studio, 75 + by);
        studio.hold(to, ALT);
        assert_eq!(frame(&mut studio), 60 + by, "the picture at its start");
        let label = studio.timeline(|t, _| t.bar_label()).unwrap();
        assert_eq!(label.1, "00:01.00", "it is as long as before");
        assert_eq!(spans(&mut studio), [60..90, 150..180], "not written yet");
    }
    let to = on_zoom(&mut studio, 95);
    studio.release(to);
    assert_eq!(spans(&mut studio), [80..110, 150..180]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Move Zoom"));
    assert_eq!(chosen(&mut studio), [0]);
    assert_eq!(frame(&mut studio), 80, "it goes to the zoom it selected");
    studio.key("ctrl-z");
    assert_eq!(spans(&mut studio), [60..90, 150..180]);
    assert_eq!(undo_label(&mut studio), None, "one step");
    studio.end();
}

#[test]
fn a_zoom_stops_at_its_neighbour_and_at_the_ends_of_the_video() {
    needs_gpu!("a_zoom_stops_at_its_neighbour_and_at_the_ends_of_the_video");
    let (_recording, mut studio) = two_zooms();
    let at = pull(&mut studio, 75, 0., 230);
    studio.release(at);
    assert_eq!(spans(&mut studio), [120..150, 150..180]);
    let at = pull(&mut studio, 135, 0., 2);
    studio.release(at);
    assert_eq!(spans(&mut studio)[0], 0..30);
    let at = pull(&mut studio, 165, 0., 239);
    studio.release(at);
    assert_eq!(spans(&mut studio)[1], 210..240);
    let at = pull(&mut studio, 30, -3., 239);
    studio.release(at);
    assert_eq!(spans(&mut studio)[0], 0..210, "its end too");
    assert_eq!(refused(&mut studio), None);
    studio.end();
}

#[test]
fn an_edge_changes_the_length_down_to_the_shortest() {
    needs_gpu!("an_edge_changes_the_length_down_to_the_shortest");
    let (_recording, mut studio) = two_zooms();
    let at = pull(&mut studio, 90, -3., 120);
    let label = studio.timeline(|t, _| t.bar_label());
    assert_eq!(label, Some(("+00:01.00".into(), "00:02.00".into())));
    assert_eq!(frame(&mut studio), 119, "the last frame of it");
    studio.release(at);
    assert_eq!(spans(&mut studio)[0], 60..120);
    let step = undo_label(&mut studio);
    assert_eq!(step.as_deref(), Some("Change Zoom Length"));
    let at = pull(&mut studio, 60, 3., 45);
    studio.release(at);
    assert_eq!(spans(&mut studio)[0], 45..120);
    let at = pull(&mut studio, 120, -3., 0);
    studio.release(at);
    assert_eq!(spans(&mut studio)[0], 45..60, "half a second");
    studio.end();
}

#[test]
fn either_end_of_a_zoom_snaps_unless_told_not_to() {
    needs_gpu!("either_end_of_a_zoom_snaps_unless_told_not_to");
    let (_recording, mut studio) = two_zooms();
    studio.apply([split(20, 30)]);
    seek(&mut studio, 130);
    let from = on_zoom(&mut studio, 75);
    let start = on_ruler(&mut studio, 60).x;
    let near = |s: &mut Studio, frame: i64, by: f32| {
        let along = on_ruler(s, frame).x - start;
        from + point(along + px(by), px(0.))
    };
    studio.press(from);
    let ends_at_the_playhead = near(&mut studio, 100, 5.);
    studio.hold(ends_at_the_playhead, NONE);
    assert_eq!(frame(&mut studio), 100);
    studio.hold(ends_at_the_playhead, ALT);
    assert!(frame(&mut studio) > 100, "Alt lets go");
    let starts_at_a_clip = near(&mut studio, 20, -5.);
    studio.hold(starts_at_a_clip, NONE);
    assert_eq!(frame(&mut studio), 20);
    studio.release(starts_at_a_clip);
    assert_eq!(spans(&mut studio)[0], 20..50);
    studio.end();
}

#[test]
fn escape_leaves_a_dragged_zoom_as_it_was() {
    needs_gpu!("escape_leaves_a_dragged_zoom_as_it_was");
    let (_recording, mut studio) = two_zooms();
    seek(&mut studio, 200);
    let at = pull(&mut studio, 75, 0., 110);
    studio.key("escape");
    assert_eq!(frame(&mut studio), 200);
    studio.hold(beside(at, 30.), NONE);
    studio.release(at);
    assert_eq!(spans(&mut studio), [60..90, 150..180]);
    assert_eq!(undo_label(&mut studio), None);
    assert!(studio.timeline(|t, _| t.bar_label().is_none()));
    let at = pull(&mut studio, 75, 0., 75);
    studio.hold(beside(at, 5.), NONE);
    studio.hold(at, NONE);
    studio.release(at);
    assert_eq!(undo_label(&mut studio), None, "dropped where it was");
    studio.end();
}

#[test]
fn zooms_are_selected_like_clips_and_removed_in_one_step() {
    needs_gpu!("zooms_are_selected_like_clips_and_removed_in_one_step");
    let (_recording, mut studio) = two_zooms();
    seek(&mut studio, 70);
    let first = on_zoom(&mut studio, 75);
    studio.click(first, NONE);
    assert_eq!(chosen(&mut studio), [0]);
    assert_eq!(frame(&mut studio), 70, "the playhead is in it");
    let second = on_zoom(&mut studio, 165);
    studio.click(second, NONE);
    assert_eq!(chosen(&mut studio), [1]);
    assert_eq!(frame(&mut studio), 150);
    studio.click(first, CTRL);
    assert_eq!(chosen(&mut studio), [0, 1]);
    studio.key("delete");
    assert_eq!(spans(&mut studio), []);
    let step = undo_label(&mut studio);
    assert_eq!(step.as_deref(), Some("Remove 2 Zooms"));
    assert_eq!(ids(&mut studio).len(), 1, "the clip stays");
    studio.key("ctrl-z");
    assert_eq!(spans(&mut studio).len(), 2);
    studio.click(second, NONE);
    studio.key("escape");
    assert!(chosen(&mut studio).is_empty());
    studio.end();
}

fn focused(studio: &mut Studio) -> Option<usize> {
    let cues = cues(studio);
    let id = studio.update(|this, window, cx| this.timeline().read(cx).focused_zoom(window))?;
    cues.iter().position(|c| c.id == id)
}

#[test]
fn after_a_removal_the_keyboard_is_on_the_next_zoom() {
    needs_gpu!("after_a_removal_the_keyboard_is_on_the_next_zoom");
    let (_recording, mut studio) = two_zooms();
    seek(&mut studio, 100);
    studio.key("z");
    assert_eq!(spans(&mut studio), [60..90, 150..180, 100..150]);
    let middle = on_zoom(&mut studio, 125);
    studio.click(middle, NONE);
    assert_eq!(focused(&mut studio), Some(2));
    studio.key("delete");
    assert_eq!(spans(&mut studio), [60..90, 150..180]);
    assert_eq!(focused(&mut studio), Some(1), "not back to the first");
    studio.end();
}

#[test]
fn the_keyboard_goes_from_zoom_to_zoom_and_moves_one() {
    needs_gpu!("the_keyboard_goes_from_zoom_to_zoom_and_moves_one");
    let (_recording, mut studio) = two_zooms();
    let first = on_zoom(&mut studio, 75);
    studio.click(first, NONE);
    assert_eq!(focused(&mut studio), Some(0));
    for _ in 0..3 {
        studio.key("alt-right");
    }
    studio.key("alt-left");
    assert_eq!(spans(&mut studio)[0], 62..92);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Move Zoom"));
    studio.key("ctrl-z");
    assert_eq!(spans(&mut studio)[0], 60..90, "a run of presses is one");
    assert_eq!(undo_label(&mut studio), None);
    studio.key("tab");
    assert_eq!(focused(&mut studio), None, "on to the clips");
    studio.key("shift-tab");
    assert_eq!(focused(&mut studio), Some(0));
    studio.key("right");
    assert_eq!(focused(&mut studio), Some(1));
    for key in ["tab", "shift-tab"] {
        studio.key(key);
    }
    assert_eq!(focused(&mut studio), Some(1), "the one last used");
    studio.key("shift-f10");
    studio.pick("Lock Zoom");
    assert!(cues(&mut studio)[1].locked);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Lock Zoom"));
    studio.end();
}

#[test]
fn a_zoom_is_moved_in_a_slow_clip_by_the_keyboard_too() {
    needs_gpu!("a_zoom_is_moved_in_a_slow_clip_by_the_keyboard_too");
    let (_recording, mut studio) = two_zooms();
    let slow = at_speed(&mut studio, 0, 25);
    studio.apply([slow]);
    let first = on_zoom(&mut studio, 300);
    studio.click(first, NONE);
    studio.key("alt-right");
    assert_eq!(spans(&mut studio)[0], 61..91);
    studio.key("alt-left");
    assert_eq!(spans(&mut studio)[0], 60..90);
    studio.end();
}

#[test]
fn z_adds_a_zoom_at_the_playhead_as_long_as_there_is_room() {
    needs_gpu!("z_adds_a_zoom_at_the_playhead_as_long_as_there_is_room");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    seek(&mut studio, 30);
    studio.key("z");
    assert_eq!(spans(&mut studio), [30..90]);
    assert_eq!(chosen(&mut studio), [0]);
    assert_eq!(focused(&mut studio), Some(0));
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Add Zoom"));
    seek(&mut studio, 0);
    studio.key("z");
    assert_eq!(spans(&mut studio)[1], 0..30, "up to the next one");

    seek(&mut studio, 50);
    studio.key("z");
    let why = refused(&mut studio).unwrap();
    assert!(why.contains("already"), "{why}");
    seek(&mut studio, 230);
    studio.key("z");
    let why = refused(&mut studio).unwrap();
    assert!(why.contains("end of the clip"), "{why}");
    studio.apply([zoom_over(120..150)]);
    seek(&mut studio, 110);
    studio.key("z");
    let why = refused(&mut studio).unwrap();
    assert!(why.contains("next zoom"), "{why}");
    assert_eq!(spans(&mut studio).len(), 3);
    studio.end();
}

#[test]
fn a_double_click_in_the_lane_and_both_menus_add_a_zoom_there() {
    needs_gpu!("a_double_click_in_the_lane_and_both_menus_add_a_zoom_there");
    let (_recording, mut studio) = two_zooms();
    let empty = on_zoom(&mut studio, 100);
    studio.click(empty, NONE);
    assert_eq!(spans(&mut studio).len(), 2, "one click adds nothing");
    double_click(&mut studio, empty);
    assert_eq!(spans(&mut studio)[2], 100..150);
    assert_eq!(chosen(&mut studio), [2]);
    assert_eq!(frame(&mut studio), 100);
    let on_a_zoom = on_zoom(&mut studio, 120);
    double_click(&mut studio, on_a_zoom);
    assert_eq!(spans(&mut studio).len(), 3);

    let empty = on_zoom(&mut studio, 190);
    studio.right_click(empty);
    studio.pick("Add Zoom Here");
    assert_eq!(spans(&mut studio)[3], 190..240);
    let clip = on_clip(&mut studio, 10);
    studio.right_click(clip);
    studio.pick("Add Zoom Here");
    assert_eq!(spans(&mut studio)[4], 10..60);
    studio.end();
}

#[test]
fn a_zoom_over_a_cut_is_one_bar_and_keeps_its_length_when_moved() {
    needs_gpu!("a_zoom_over_a_cut_is_one_bar_and_keeps_its_length_when_moved");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([
        zoom_over(60..150),
        zoom_over(200..220),
        cut(90..120),
        zoom_over(95..110),
    ]);
    assert_eq!(shown(&mut studio), [vec![60..120], vec![170..190]]);
    let at = pull(&mut studio, 75, 0., 25);
    studio.release(at);
    assert_eq!(shown(&mut studio)[0], [10..70]);
    assert_eq!(
        spans(&mut studio)[0],
        10..70,
        "what was cut out is left behind"
    );
    let at = pull(&mut studio, 25, 0., 80);
    studio.release(at);
    assert_eq!(shown(&mut studio)[0], [65..125]);
    assert_eq!(spans(&mut studio)[0], 65..155);
    studio.end();
}

#[test]
fn a_zoom_in_two_places_is_one_item() {
    needs_gpu!("a_zoom_in_two_places_is_one_item");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([zoom_over(90..150), split(120, 30)]);
    let last = ids(&mut studio)[1];
    let id = last.into();
    studio.apply([ClipMove { id, index: 0 }.into()]);
    assert_eq!(shown(&mut studio), [vec![0..30, 210..240]]);
    let second = on_zoom(&mut studio, 225);
    studio.click(second, NONE);
    assert_eq!(chosen(&mut studio), [0]);
    assert_eq!(frame(&mut studio), 0, "the playhead was in the other place");
    let at = pull(&mut studio, 210, 3., 220);
    studio.release(at);
    assert_eq!(spans(&mut studio), [100..150], "its start is there");
    let gone = without(&mut studio, 0);
    studio.apply([gone]);
    assert_eq!(shown(&mut studio).len(), 1);
    let gone = without(&mut studio, 0);
    studio.apply([gone]);
    assert_eq!(shown(&mut studio).len(), 0);
    studio.end();
}

#[test]
fn a_zoom_in_a_faster_clip_is_moved_at_its_speed() {
    needs_gpu!("a_zoom_in_a_faster_clip_is_moved_at_its_speed");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(120, 30), zoom_over(160..200)]);
    let fast = at_speed(&mut studio, 1, 200);
    studio.apply([fast]);
    assert_eq!(shown(&mut studio), [[140..160]]);
    let at = pull(&mut studio, 150, 0., 160);
    studio.release(at);
    assert_eq!(shown(&mut studio), [[150..170]]);
    let at = pull(&mut studio, 160, 0., 30);
    studio.release(at);
    assert_eq!(shown(&mut studio), [[20..40]]);
    assert_eq!(spans(&mut studio), [20..40], "as long to look at");
    studio.end();
}

#[test]
fn hidden_zooms_can_still_be_changed_and_a_read_only_video_cannot() {
    needs_gpu!("hidden_zooms_can_still_be_changed_and_a_read_only_video_cannot");
    let (recording, mut studio) = two_zooms();
    let hide = ZoomApplyAll {
        scale: None,
        enabled: Some(false),
        speed: None,
    };
    studio.apply([hide.into()]);
    let at = pull(&mut studio, 75, 0., 85);
    studio.release(at);
    assert_eq!(spans(&mut studio)[0], 70..100);
    studio.key("ctrl-s");
    studio.end();

    let agent = recording.agent();
    let mut studio = Studio::open(&recording);
    assert!(matches!(studio.state(), State::ReadOnly(_)));
    let whole = spans(&mut studio);
    let at = pull(&mut studio, 85, 0., 120);
    studio.release(at);
    let first = on_zoom(&mut studio, 85);
    studio.click(first, NONE);
    assert_eq!(chosen(&mut studio), [0], "it can be looked at");
    assert_eq!(frame(&mut studio), 70);
    for key in ["alt-right", "delete", "z"] {
        studio.key(key);
    }
    let empty = on_zoom(&mut studio, 10);
    double_click(&mut studio, empty);
    assert_eq!(spans(&mut studio), whole);
    drop(agent);
    studio.end();
}
