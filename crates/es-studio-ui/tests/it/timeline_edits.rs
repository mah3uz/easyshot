use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, CTRL, NONE, beside, frame, ids, long, on_clip, seek, selected, split};
use es_model::studio::{Clip, ClipId, SpedAudio, Ticks};
use es_studio::TimeMap;
use es_studio::ops::{ClipSet, Op};
use es_studio_ui::Item;
use gpui::{Pixels, Point, point, px};
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

fn clips(studio: &mut Studio) -> Vec<Clip> {
    studio.session(|s, _| s.document().unwrap().clips.clone())
}

fn spans(studio: &mut Studio) -> Vec<(i64, i64)> {
    let frames = |at: Ticks| at.0 * 30 / Ticks::PER_SECOND;
    let clips = clips(studio);
    let spans = clips.iter().map(|c| c.span);
    spans.map(|s| (frames(s.start), frames(s.end))).collect()
}

fn undo_label(studio: &mut Studio) -> Option<String> {
    studio.session(|s, _| s.undo_step().and_then(|step| step.label.clone()))
}

fn redo_label(studio: &mut Studio) -> Option<String> {
    studio.session(|s, _| s.redo_step().and_then(|step| step.label.clone()))
}

fn four_clips() -> (Recording, Studio) {
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(60, 30), split(120, 30), split(180, 30)]);
    (recording, studio)
}

const FOUR: [(i64, i64); 4] = [(0, 60), (60, 120), (120, 180), (180, 240)];

fn edge_x(studio: &mut Studio, frame: i64) -> Pixels {
    studio.timeline(|t, _| t.place(frame)).x
}

fn drag_edge(studio: &mut Studio, edge: i64, inside: f32, to: i64) -> Point<Pixels> {
    let from = beside(on_clip(studio, edge), inside);
    let to = beside(on_clip(studio, to), inside);
    studio.press(from);
    studio.hold(to, ALT);
    to
}

#[test]
fn trimming_an_end_is_one_step_and_the_rest_closes_up() {
    needs_gpu!("trimming_an_end_is_one_step_and_the_rest_closes_up");
    let (_recording, mut studio) = four_clips();
    let steps = undo_label(&mut studio);
    seek(&mut studio, 150);
    let width = edge_x(&mut studio, 240) - edge_x(&mut studio, 0);
    let from = beside(on_clip(&mut studio, 120), -3.);
    studio.press(from);
    for frame in [110, 80, 100, 90] {
        let to = beside(on_clip(&mut studio, 0), 0.) + point(width * (frame as f32 / 240.), px(0.));
        let to = beside(to, -3.);
        studio.hold(to, ALT);
        let edge = edge_x(&mut studio, frame);
        assert!((edge - to.x - px(3.)).abs() < px(1.), "under the pointer");
        assert_eq!(spans(&mut studio)[1], (60, frame));
        let shown = studio.playback(|p, _| p.frame());
        assert_eq!(shown, frame - 1, "the last frame that is left");
        let label = studio.timeline(|t, _| t.trim_label().cloned());
        assert!(label.is_some());
        let now = edge_x(&mut studio, 240) - edge_x(&mut studio, 0);
        assert!((now - width).abs() < px(0.1), "the scale is held");
        if frame == 90 {
            studio.release(to);
        }
    }
    assert_eq!(
        spans(&mut studio),
        [(0, 60), (60, 90), (120, 180), (180, 240)]
    );
    let fitted = edge_x(&mut studio, 210) - edge_x(&mut studio, 0);
    assert!((fitted - width).abs() < px(1.), "it fits again");
    assert_eq!(frame(&mut studio), 120, "the playhead is at its picture");
    studio.until_shown(120);
    assert_eq!(selected(&mut studio).len(), 1);
    assert_ne!(undo_label(&mut studio), steps);
    studio.key("ctrl-z");
    assert_eq!(spans(&mut studio), FOUR);
    assert_eq!(undo_label(&mut studio), steps, "one step");
    studio.end();
}

#[test]
fn trimming_a_start_keeps_the_edge_under_the_pointer() {
    needs_gpu!("trimming_a_start_keeps_the_edge_under_the_pointer");
    let (_recording, mut studio) = four_clips();
    seek(&mut studio, 70);
    let following = edge_x(&mut studio, 120);
    let at = drag_edge(&mut studio, 60, 3., 90);
    assert_eq!(spans(&mut studio)[1], (90, 120));
    let edge = edge_x(&mut studio, 60);
    assert!((edge + px(3.) - at.x).abs() < px(1.), "{edge:?} for {at:?}");
    assert!((edge_x(&mut studio, 90) - following).abs() < px(1.));
    assert_eq!(studio.playback(|p, _| p.frame()), 60);
    studio.release(at);
    assert!(studio.timeline(|t, _| t.is_fitted()));
    assert_eq!(
        frame(&mut studio),
        60,
        "its picture is gone, so the nearest"
    );
    studio.key("ctrl-z");
    assert_eq!(spans(&mut studio), FOUR);

    for _ in 0..4 {
        let middle = on_clip(&mut studio, 60);
        studio.wheel(middle, 3., CTRL);
    }
    let at = drag_edge(&mut studio, 60, 3., 75);
    let edge = edge_x(&mut studio, 60);
    assert!((edge + px(3.) - at.x).abs() < px(1.));
    studio.release(at);
    assert_eq!(edge_x(&mut studio, 60), edge, "a zoomed view stays");
    studio.end();
}

#[test]
fn an_edge_stops_at_the_source_and_at_the_shortest_clip() {
    needs_gpu!("an_edge_stops_at_the_source_and_at_the_shortest_clip");
    let (_recording, mut studio) = four_clips();
    let at = drag_edge(&mut studio, 120, -3., 20);
    let shortest = spans(&mut studio)[1];
    assert!((64..=65).contains(&shortest.1), "{shortest:?}");
    studio.release(at);
    studio.key("ctrl-z");
    let at = drag_edge(&mut studio, 60, 3., 10);
    assert_eq!(spans(&mut studio)[1], (10, 120), "more of the source");
    let far = beside(at, -2000.);
    studio.hold(far, ALT);
    assert_eq!(spans(&mut studio)[1], (0, 120));
    studio.release(far);
    assert_eq!(studio.timeline(|t, _| t.refused().cloned()), None);
    studio.key("ctrl-z");
    let at = drag_edge(&mut studio, 240, -3., 230);
    studio.hold(beside(at, 900.), ALT);
    assert_eq!(spans(&mut studio)[3], (180, 240));
    studio.key("escape");
    studio.release(at);
    assert_eq!(spans(&mut studio), FOUR);
    studio.end();
}

#[test]
fn an_edge_snaps_to_the_playhead_and_to_clips_unless_told_not_to() {
    needs_gpu!("an_edge_snaps_to_the_playhead_and_to_clips_unless_told_not_to");
    let (_recording, mut studio) = four_clips();
    seek(&mut studio, 90);
    let from = beside(on_clip(&mut studio, 120), -3.);
    let near = beside(on_clip(&mut studio, 90), -3. + 6.);
    studio.press(from);
    studio.hold(near, NONE);
    assert_eq!(spans(&mut studio)[1], (60, 90), "the playhead");
    studio.hold(near, ALT);
    let free = spans(&mut studio)[1].1;
    assert!(free > 90, "{free}");
    studio.key("n");
    studio.hold(beside(near, 1.), NONE);
    assert!(spans(&mut studio)[1].1 > 90, "off after N");
    studio.key("n");
    studio.hold(beside(from, -6.), NONE);
    assert_eq!(spans(&mut studio)[1], (60, 120), "its own old place");
    studio.release(beside(from, -6.));
    let label = undo_label(&mut studio);
    assert_eq!(label, None, "nothing was changed");

    let edge = beside(on_clip(&mut studio, 120), -3.);
    let near = beside(on_clip(&mut studio, 180), -3. - 6.);
    studio.press(edge);
    studio.hold(near, NONE);
    assert_eq!(spans(&mut studio)[1], (60, 180), "the edge of a clip");
    studio.release(near);
    studio.end();
}

#[test]
fn escape_puts_a_trim_back_and_leaves_no_step() {
    needs_gpu!("escape_puts_a_trim_back_and_leaves_no_step");
    let (_recording, mut studio) = four_clips();
    seek(&mut studio, 200);
    studio.key("ctrl-b");
    studio.key("ctrl-z");
    let (undo, redo) = (undo_label(&mut studio), redo_label(&mut studio));
    assert!(redo.is_some());
    let start = edge_x(&mut studio, 0);
    let at = drag_edge(&mut studio, 60, 3., 100);
    assert_eq!(spans(&mut studio)[1], (100, 120));
    studio.key("escape");
    assert_eq!(spans(&mut studio), FOUR);
    assert_eq!(edge_x(&mut studio, 0), start);
    studio.hold(beside(at, 40.), NONE);
    studio.release(at);
    assert_eq!(
        spans(&mut studio),
        FOUR,
        "the rest of the drag does nothing"
    );
    assert_eq!(undo_label(&mut studio), undo);
    assert_eq!(
        redo_label(&mut studio),
        redo,
        "what was undone can be redone"
    );
    assert_eq!(frame(&mut studio), 200);
    studio.end();
}

#[test]
fn pressing_an_edge_or_a_clip_without_moving_selects_it() {
    needs_gpu!("pressing_an_edge_or_a_clip_without_moving_selects_it");
    let (_recording, mut studio) = four_clips();
    let clips = ids(&mut studio);
    for (place, inside, index) in [(60, 3., 1), (180, -3., 2), (210, 0., 3)] {
        let at = beside(on_clip(&mut studio, place), inside);
        studio.press(at);
        studio.hold(beside(at, 3.), NONE);
        studio.release(at);
        assert_eq!(selected(&mut studio), [Item::Clip(clips[index])]);
        assert_eq!(spans(&mut studio), FOUR);
    }
    studio.end();
}

fn drag_clip(studio: &mut Studio, from: i64, to: i64) -> Point<Pixels> {
    let (from, to) = (on_clip(studio, from), on_clip(studio, to));
    studio.press(from);
    studio.hold(beside(from, 5.), NONE);
    studio.hold(to, NONE);
    to
}

#[test]
fn a_clip_is_moved_to_where_the_line_is() {
    needs_gpu!("a_clip_is_moved_to_where_the_line_is");
    let (_recording, mut studio) = four_clips();
    let steps = undo_label(&mut studio);
    let [a, b, c, d] = ids(&mut studio)[..] else {
        panic!("four clips");
    };
    let landing = |s: &mut Studio| s.timeline(|t, _| t.landing());
    seek(&mut studio, 30);
    let to = drag_clip(&mut studio, 20, 170);
    assert_eq!(landing(&mut studio), Some(180));
    assert_eq!(ids(&mut studio), [a, b, c, d], "not before it is dropped");
    studio.release(to);
    assert_eq!(ids(&mut studio), [b, c, a, d]);
    assert_eq!(selected(&mut studio), [Item::Clip(a)]);
    assert_eq!(frame(&mut studio), 150, "the playhead stays at its picture");
    studio.key("alt-left");
    assert_eq!(
        ids(&mut studio),
        [b, a, c, d],
        "a dropped clip has the keys"
    );
    studio.key("ctrl-z");
    studio.key("ctrl-z");
    assert_eq!(ids(&mut studio), [a, b, c, d]);
    assert_eq!(undo_label(&mut studio), steps);

    let to = drag_clip(&mut studio, 80, 100);
    assert_eq!(landing(&mut studio), None);
    studio.release(to);
    assert_eq!(undo_label(&mut studio), steps, "dropped where it was");

    let to = drag_clip(&mut studio, 200, 10);
    assert_eq!(landing(&mut studio), Some(0));
    studio.key("escape");
    assert_eq!(landing(&mut studio), None);
    studio.release(to);
    assert_eq!(ids(&mut studio), [a, b, c, d]);
    assert_eq!(undo_label(&mut studio), steps);
    studio.end();
}

#[test]
fn clips_apart_from_each_other_are_moved_together() {
    needs_gpu!("clips_apart_from_each_other_are_moved_together");
    let (_recording, mut studio) = four_clips();
    let steps = undo_label(&mut studio);
    let [a, b, c, d] = ids(&mut studio)[..] else {
        panic!("four clips");
    };
    for (place, keys) in [(30, NONE), (150, CTRL)] {
        let at = on_clip(&mut studio, place);
        studio.click(at, keys);
    }
    let to = drag_clip(&mut studio, 150, 235);
    studio.release(to);
    assert_eq!(ids(&mut studio), [b, d, a, c]);
    assert_eq!(selected(&mut studio).len(), 2, "both are still selected");
    studio.key("ctrl-z");
    assert_eq!(ids(&mut studio), [a, b, c, d]);
    assert_eq!(undo_label(&mut studio), steps, "one step");
    studio.end();
}

#[test]
fn a_clip_held_near_the_edge_of_the_view_scrolls_it() {
    needs_gpu!("a_clip_held_near_the_edge_of_the_view_scrolls_it");
    let (_recording, mut studio) = four_clips();
    let start = on_clip(&mut studio, 0);
    for _ in 0..8 {
        studio.wheel(start, 3., CTRL);
    }
    let first = ids(&mut studio)[0];
    let before = edge_x(&mut studio, 0);
    let from = on_clip(&mut studio, 10);
    studio.press(from);
    let edge = point(px(1095.), from.y);
    studio.hold(edge, NONE);
    for _ in 0..600 {
        studio.pass(Duration::from_millis(16));
    }
    assert!(edge_x(&mut studio, 0) < before - px(500.));
    studio.release(edge);
    assert_eq!(ids(&mut studio).last(), Some(&first));
    studio.end();
}

#[test]
fn the_focused_clip_moves_with_the_keyboard() {
    needs_gpu!("the_focused_clip_moves_with_the_keyboard");
    let (_recording, mut studio) = four_clips();
    let [a, b, c, d] = ids(&mut studio)[..] else {
        panic!("four clips");
    };
    let at = on_clip(&mut studio, 90);
    studio.click(at, NONE);
    let place = frame(&mut studio);
    studio.key("alt-right");
    assert_eq!(ids(&mut studio), [a, c, b, d]);
    studio.key("alt-right");
    studio.key("alt-right");
    assert_eq!(ids(&mut studio), [a, c, d, b], "it stops at the end");
    for _ in 0..4 {
        studio.key("alt-left");
    }
    assert_eq!(ids(&mut studio), [b, a, c, d]);
    assert_eq!(frame(&mut studio), place + 60, "no frame was stepped");
    studio.end();
}

fn choose(studio: &mut Studio, keys: &[&'static str]) {
    assert!(studio.timeline(|t, _| t.has_menu()));
    for key in keys {
        studio.key(key);
    }
    assert!(!studio.timeline(|t, _| t.has_menu()), "it closes");
}

fn speeds(studio: &mut Studio) -> Vec<u32> {
    let clips = clips(studio);
    clips.iter().map(|c| c.speed_percent.percent()).collect()
}

const FASTER_THAN_NORMAL: [&str; 9] = [
    "down", "down", "down", "down", "right", "down", "down", "down", "enter",
];

#[test]
fn a_clips_menu_changes_the_whole_selection_in_one_step() {
    needs_gpu!("a_clips_menu_changes_the_whole_selection_in_one_step");
    let recording = long(8);
    recording.keep_cursor_apart();
    let mut studio = Studio::open(&recording);
    studio.apply([split(60, 30), split(120, 30), split(180, 30)]);
    let steps = undo_label(&mut studio);
    for (place, keys) in [(30, NONE), (150, CTRL)] {
        let at = on_clip(&mut studio, place);
        studio.click(at, keys);
    }
    seek(&mut studio, 170);
    let at = on_clip(&mut studio, 150);
    studio.right_click(at);
    assert_eq!(selected(&mut studio).len(), 2);
    choose(&mut studio, &FASTER_THAN_NORMAL);
    assert_eq!(speeds(&mut studio), [125, 100, 125, 100]);
    assert_eq!(frame(&mut studio), 48 + 60 + 40, "at its picture");

    studio.key("shift-f10");
    choose(
        &mut studio,
        &["down", "down", "down", "down", "down", "enter"],
    );
    let muted = |s: &mut Studio| {
        let clips = clips(s);
        let muted = clips.iter().map(|c| c.sped_audio == SpedAudio::Mute);
        muted.collect::<Vec<_>>()
    };
    assert_eq!(muted(&mut studio), [true, false, true, false]);

    studio.key("menu");
    choose(
        &mut studio,
        &["down", "down", "down", "down", "down", "down", "enter"],
    );
    let hidden = |s: &mut Studio| {
        let clips = clips(s);
        clips.iter().map(|c| c.hide_cursor).collect::<Vec<_>>()
    };
    assert_eq!(hidden(&mut studio), [true, false, true, false]);
    studio.key("menu");
    choose(
        &mut studio,
        &["down", "down", "down", "down", "down", "down", "enter"],
    );
    assert_eq!(hidden(&mut studio), [false; 4]);

    studio.key("menu");
    choose(&mut studio, &["up", "enter"]);
    assert_eq!(ids(&mut studio).len(), 2);
    for _ in 0..5 {
        studio.key("ctrl-z");
    }
    assert_eq!(spans(&mut studio), FOUR);
    assert_eq!(undo_label(&mut studio), steps, "one step each");
    studio.end();
}

#[test]
fn a_cursor_that_is_part_of_the_video_cannot_be_hidden() {
    needs_gpu!("a_cursor_that_is_part_of_the_video_cannot_be_hidden");
    let (_recording, mut studio) = four_clips();
    let at = on_clip(&mut studio, 90);
    studio.right_click(at);
    let choices = studio.choices();
    let hide = choices.iter().any(|choice| choice.contains("Hide Cursor"));
    assert!(!hide, "{choices:?}");
    studio.pick("Delete Clip");
    assert_eq!(spans(&mut studio), [FOUR[0], FOUR[2], FOUR[3]]);
    assert!(clips(&mut studio).iter().all(|c| !c.hide_cursor));
    studio.end();
}

#[test]
fn a_menu_on_another_clip_selects_it_and_splits_under_the_pointer() {
    needs_gpu!("a_menu_on_another_clip_selects_it_and_splits_under_the_pointer");
    let (_recording, mut studio) = four_clips();
    let clips = ids(&mut studio);
    let first = on_clip(&mut studio, 30);
    studio.click(first, NONE);
    let at = on_clip(&mut studio, 150);
    studio.right_click(at);
    assert_eq!(selected(&mut studio), [Item::Clip(clips[2])]);
    studio.key("space");
    studio.key("delete");
    assert_eq!(ids(&mut studio), clips, "keys wait while a menu is open");
    studio.key("escape");
    assert!(!studio.timeline(|t, _| t.has_menu()));
    assert_eq!(selected(&mut studio).len(), 1, "Esc closes only the menu");
    studio.right_click(at);
    studio.pick("Split Here");
    assert_eq!(spans(&mut studio)[2], (120, 150));

    studio.right_click(first);
    let elsewhere = on_clip(&mut studio, 100);
    studio.click(elsewhere, NONE);
    assert!(!studio.timeline(|t, _| t.has_menu()));
    studio.end();
}

#[test]
fn a_speed_that_makes_a_clip_too_short_is_refused_for_all() {
    needs_gpu!("a_speed_that_makes_a_clip_too_short_is_refused_for_all");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(60, 30), split(66, 30)]);
    let at = on_clip(&mut studio, 30);
    studio.click(at, NONE);
    studio.key("ctrl-a");
    studio.key("shift-f10");
    let fastest = ["down", "down", "down", "down", "right", "up", "enter"];
    choose(&mut studio, &fastest);
    assert_eq!(speeds(&mut studio), [100; 3]);
    assert!(studio.timeline(|t, _| t.refused().is_some()));
    studio.end();
}

#[test]
fn a_read_only_video_has_no_drags_and_a_menu_that_changes_nothing() {
    needs_gpu!("a_read_only_video_has_no_drags_and_a_menu_that_changes_nothing");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(120, 30)]);
    studio.key("ctrl-s");
    studio.end();
    let agent = recording.agent();
    let mut studio = Studio::open(&recording);
    let whole = [(0, 120), (120, 240)];
    assert_eq!(spans(&mut studio), whole);
    let at = drag_edge(&mut studio, 120, -3., 60);
    studio.release(at);
    let to = drag_clip(&mut studio, 30, 230);
    studio.release(to);
    studio.key("alt-right");
    let at = on_clip(&mut studio, 60);
    studio.right_click(at);
    assert!(studio.timeline(|t, _| t.has_menu()));
    for key in ["down", "enter", "escape"] {
        studio.key(key);
    }
    assert_eq!(spans(&mut studio), whole);
    drop(agent);
    studio.end();
}

fn faster(id: ClipId) -> Op {
    ClipSet {
        speed_percent: es_model::studio::Speed::from_percent(200).ok(),
        ..ClipSet::new(id)
    }
    .into()
}

#[test]
fn a_faster_clip_is_trimmed_at_its_own_speed() {
    needs_gpu!("a_faster_clip_is_trimmed_at_its_own_speed");
    let (_recording, mut studio) = four_clips();
    let clips = ids(&mut studio);
    studio.apply([faster(clips[1])]);
    let at = drag_edge(&mut studio, 90, -3., 80);
    studio.release(at);
    assert_eq!(spans(&mut studio)[1], (60, 100));
    let document = studio.session(|s, _| s.document().unwrap().clone());
    assert_eq!(TimeMap::new(&document).clips()[1].output(), 60..80);
    studio.end();
}
