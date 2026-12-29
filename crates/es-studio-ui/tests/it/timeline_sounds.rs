#![allow(clippy::single_range_in_vec_init)]

use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, CTRL, NONE, beside, frame, ids, long, on_clip, seek, selected, split};
use crate::timeline_marks::{at_speed, refused, undo_label, without};
use crate::timeline_menus::full;
use crate::timeline_zooms::cut;
use es_model::studio::{EditDocument, SoundPiece, SpedAudio};
use es_studio::ops::{ClipSet, Op};
use es_studio_ui::{Item, State};
use gpui::{Pixels, Point};
use std::ops::Range;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn document(studio: &mut Studio) -> EditDocument {
    studio.session(|s, _| (**s.document().unwrap()).clone())
}

pub fn pieces(studio: &mut Studio) -> Vec<SoundPiece> {
    document(studio).audio.pieces
}

pub fn shown(studio: &mut Studio) -> Vec<(bool, Range<i64>)> {
    studio.timeline(|t, _| {
        let sounds = t.sounds().iter();
        sounds.map(|s| (s.is_tied(), s.frames.clone())).collect()
    })
}

pub fn tied(studio: &mut Studio, clip: usize) -> Item {
    Item::TiedSound(ids(studio)[clip], 0)
}

pub fn free(studio: &mut Studio, piece: usize) -> Item {
    Item::FreeSound(pieces(studio)[piece].id)
}

pub fn on_sound(studio: &mut Studio, item: Item, frame: i64) -> Point<Pixels> {
    let place = studio.timeline(|t, cx| t.sound_place(item, frame, cx));
    place.unwrap_or_else(|| panic!("{item:?} is not shown"))
}

pub fn drag(studio: &mut Studio, item: Item, inside: f32, from: i64, to: i64) {
    let from = beside(on_sound(studio, item, from), inside);
    let to = beside(on_sound(studio, item, to), inside);
    studio.press(from);
    studio.hold(to, ALT);
    studio.release(to);
}

pub fn two_clips() -> (Recording, Studio) {
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(120, 30)]);
    (recording, studio)
}

const TIED: [(bool, Range<i64>); 2] = [(true, 0..120), (true, 120..240)];

#[test]
fn a_sound_and_its_clip_are_selected_apart() {
    needs_gpu!("a_sound_and_its_clip_are_selected_apart");
    let (_recording, mut studio) = two_clips();
    let (first, second) = (tied(&mut studio, 0), tied(&mut studio, 1));
    let clips = ids(&mut studio);
    let at = on_sound(&mut studio, first, 60);
    studio.click(at, NONE);
    assert_eq!(selected(&mut studio), [first]);
    let other = on_sound(&mut studio, second, 180);
    studio.click(other, CTRL);
    assert_eq!(selected(&mut studio), [first, second]);
    let clip = on_clip(&mut studio, 60);
    studio.click(clip, NONE);
    assert_eq!(selected(&mut studio), [Item::Clip(clips[0])]);
    studio.key("delete");
    assert_eq!(shown(&mut studio), [(true, 0..120)], "its sound goes along");
    assert_eq!(ids(&mut studio), [clips[1]]);
    studio.end();
}

#[test]
fn deleting_a_sound_leaves_the_video_and_closes_nothing_up() {
    needs_gpu!("deleting_a_sound_leaves_the_video_and_closes_nothing_up");
    let (_recording, mut studio) = two_clips();
    let clips = ids(&mut studio);
    let first = tied(&mut studio, 0);
    let at = on_sound(&mut studio, first, 60);
    studio.click(at, NONE);
    studio.key("delete");
    assert_eq!(shown(&mut studio), [(true, 120..240)]);
    assert_eq!(ids(&mut studio), clips);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Remove Sound"));
    assert!(selected(&mut studio).is_empty());
    let empty = on_clip(&mut studio, 60);
    let second = tied(&mut studio, 1);
    let row = on_sound(&mut studio, second, 60);
    assert!(row.y > empty.y);
    studio.click(row, NONE);
    assert!(selected(&mut studio).is_empty(), "nothing is there");
    studio.key("ctrl-z");
    assert_eq!(shown(&mut studio), TIED);
    studio.end();
}

#[test]
fn dragging_a_tied_sound_frees_and_moves_it_in_one_step() {
    needs_gpu!("dragging_a_tied_sound_frees_and_moves_it_in_one_step");
    let (_recording, mut studio) = two_clips();
    seek(&mut studio, 200);
    let steps = undo_label(&mut studio);
    let first = tied(&mut studio, 0);
    let from = on_sound(&mut studio, first, 60);
    let to = on_sound(&mut studio, first, 75);
    studio.press(from);
    studio.hold(to, ALT);
    assert_eq!(frame(&mut studio), 15, "the picture at its start");
    let label = studio.timeline(|t, _| t.bar_label()).unwrap();
    assert_eq!(label, ("00:00.50".into(), "00:04.00".into()));
    assert_eq!(pieces(&mut studio), [], "not written yet");
    studio.release(to);
    assert_eq!(frame(&mut studio), 200, "the playhead is where it was");
    let overlapping = [(true, 120..240), (false, 15..135)];
    assert_eq!(shown(&mut studio), overlapping);
    let piece = free(&mut studio, 0);
    assert_eq!(selected(&mut studio), [piece]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Move Sound"));
    studio.key("ctrl-z");
    assert_eq!(shown(&mut studio), TIED);
    assert_eq!(undo_label(&mut studio), steps, "one step");

    studio.press(from);
    studio.hold(to, ALT);
    studio.key("escape");
    studio.release(to);
    assert_eq!(shown(&mut studio), TIED);
    assert_eq!(undo_label(&mut studio), steps);
    studio.end();
}

#[test]
fn a_sound_in_the_way_of_another_has_a_row_of_its_own_after_the_drop() {
    needs_gpu!("a_sound_in_the_way_of_another_has_a_row_of_its_own_after_the_drop");
    let (_recording, mut studio) = two_clips();
    let (first, second) = (tied(&mut studio, 0), tied(&mut studio, 1));
    let row = on_sound(&mut studio, second, 0).y;
    let from = on_sound(&mut studio, first, 60);
    let to = on_sound(&mut studio, first, 100);
    studio.press(from);
    studio.hold(to, ALT);
    assert_eq!(on_sound(&mut studio, first, 0).y, row, "not while it moves");
    studio.release(to);
    let piece = free(&mut studio, 0);
    assert!(on_sound(&mut studio, piece, 0).y > row);
    assert_eq!(on_sound(&mut studio, second, 0).y, row);
    drag(&mut studio, piece, 0., 100, 60);
    assert_eq!(shown(&mut studio)[0], (false, 0..120));
    assert_eq!(on_sound(&mut studio, piece, 0).y, row, "it fits again");
    studio.end();
}

#[test]
fn both_ends_of_a_sound_are_trimmed_and_give_back_what_they_took() {
    needs_gpu!("both_ends_of_a_sound_are_trimmed_and_give_back_what_they_took");
    let (_recording, mut studio) = two_clips();
    let steps = undo_label(&mut studio);
    let second = tied(&mut studio, 1);
    drag(&mut studio, second, 3., 120, 150);
    assert_eq!(shown(&mut studio), [(true, 0..120), (false, 150..240)]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Trim Sound"));
    studio.key("ctrl-z");
    assert_eq!(shown(&mut studio), TIED);
    assert_eq!(undo_label(&mut studio), steps, "freed and trimmed in one");
    studio.key("ctrl-shift-z");
    let piece = free(&mut studio, 0);
    drag(&mut studio, piece, -3., 240, 200);
    assert_eq!(shown(&mut studio)[1], (false, 150..200));
    drag(&mut studio, piece, -3., 200, 260);
    assert_eq!(shown(&mut studio)[1].1, 150..240, "no more than there is");
    drag(&mut studio, piece, 3., 150, 100);
    assert_eq!(shown(&mut studio)[1].1, 100..240, "from before the split");
    drag(&mut studio, piece, -3., 240, 0);
    let shortest = shown(&mut studio)[1].1.clone();
    assert!((104..=106).contains(&shortest.end), "{shortest:?}");
    assert_eq!(refused(&mut studio), None);
    assert_eq!(ids(&mut studio).len(), 2);
    studio.end();
}

#[test]
fn a_fast_sound_is_trimmed_at_its_own_speed() {
    needs_gpu!("a_fast_sound_is_trimmed_at_its_own_speed");
    let (_recording, mut studio) = two_clips();
    let faster = at_speed(&mut studio, 1, 200);
    studio.apply([faster]);
    let second = tied(&mut studio, 1);
    drag(&mut studio, second, 3., 120, 130);
    assert_eq!(shown(&mut studio)[1], (false, 130..180));
    let piece = pieces(&mut studio)[0].clone();
    let fps = es_model::studio::FrameRate::FPS_30;
    let span = [piece.start, piece.end].map(|t| fps.nearest_frame(t));
    assert_eq!(span, [140, 240]);
    studio.end();
}

#[test]
fn the_selected_sound_is_split_alone() {
    needs_gpu!("the_selected_sound_is_split_alone");
    let (_recording, mut studio) = two_clips();
    let steps = undo_label(&mut studio);
    let clips = ids(&mut studio);
    let second = tied(&mut studio, 1);
    let at = on_sound(&mut studio, second, 200);
    studio.click(at, NONE);
    seek(&mut studio, 60);
    studio.key("ctrl-b");
    assert!(refused(&mut studio).is_some(), "it doesn't play here");
    seek(&mut studio, 180);
    studio.key("ctrl-b");
    let halves = [(true, 0..120), (false, 120..180), (false, 180..240)];
    assert_eq!(shown(&mut studio), halves);
    assert_eq!(ids(&mut studio), clips);
    let first_half = free(&mut studio, 0);
    assert_eq!(selected(&mut studio), [first_half]);
    studio.key("ctrl-z");
    assert_eq!(shown(&mut studio), TIED);
    assert_eq!(undo_label(&mut studio), steps, "one step");

    studio.key("s");
    let first = tied(&mut studio, 0);
    let at = on_sound(&mut studio, first, 60);
    studio.click(at, NONE);
    assert_eq!(shown(&mut studio)[..2], [(false, 0..60), (false, 60..120)]);
    let near = on_sound(&mut studio, second, 122);
    studio.click(near, NONE);
    assert!(refused(&mut studio).is_some(), "too close to its end");
    studio.key("s");
    studio.key("escape");
    seek(&mut studio, 60);
    studio.key("ctrl-b");
    assert_eq!(ids(&mut studio).len(), 3, "nothing selected cuts the video");
    let clip = on_clip(&mut studio, 200);
    studio.click(clip, NONE);
    seek(&mut studio, 200);
    studio.key("ctrl-b");
    assert_eq!(ids(&mut studio).len(), 4);
    let last = shown(&mut studio)[2..].to_vec();
    assert_eq!(last, [(true, 120..200), (true, 200..240)]);
    studio.end();
}

#[test]
fn a_free_sound_goes_along_when_the_video_before_it_is_cut() {
    needs_gpu!("a_free_sound_goes_along_when_the_video_before_it_is_cut");
    let (_recording, mut studio) = two_clips();
    let second = tied(&mut studio, 1);
    drag(&mut studio, second, 0., 180, 200);
    assert_eq!(shown(&mut studio)[1], (false, 140..260), "past the end");
    let end = studio.timeline(|t, _| t.place(260));
    assert!(end.x < gpui::px(1100.), "all of it is in view");
    studio.apply([cut(30..60)]);
    let all = shown(&mut studio);
    assert!(all.contains(&(false, 110..230)), "{all:?}");
    studio.end();
}

fn choose(studio: &mut Studio, item: Item, frame: i64, keys: &[&'static str]) {
    let at = on_sound(studio, item, frame);
    studio.right_click(at);
    assert!(studio.timeline(|t, _| t.has_menu()));
    for key in keys {
        studio.key(key);
    }
    assert!(!studio.timeline(|t, _| t.has_menu()), "it closes");
}

const FIRST: [&str; 2] = ["down", "enter"];
const SECOND: [&str; 3] = ["down", "down", "enter"];
const THIRD: [&str; 4] = ["down", "down", "down", "enter"];
const LAST: [&str; 2] = ["up", "enter"];

#[test]
fn the_menu_of_a_sound() {
    needs_gpu!("the_menu_of_a_sound");
    let (_recording, mut studio) = two_clips();
    let second = tied(&mut studio, 1);
    choose(&mut studio, second, 200, &FIRST);
    assert_eq!(frame(&mut studio), 120, "Go To");
    assert_eq!(selected(&mut studio), [second]);
    let muted = |s: &mut Studio| {
        s.timeline(|t, _| t.sounds().iter().map(|s| s.is_muted).collect::<Vec<_>>())
    };
    choose(&mut studio, second, 200, &THIRD);
    assert_eq!(muted(&mut studio), [false, true]);
    assert_eq!(shown(&mut studio), TIED, "muting does not free it");
    choose(&mut studio, second, 200, &THIRD);
    assert_eq!(muted(&mut studio), [false, false]);
    choose(&mut studio, second, 200, &SECOND);
    let halves = [(true, 0..120), (false, 120..200), (false, 200..240)];
    assert_eq!(shown(&mut studio), halves);
    let half = free(&mut studio, 1);
    choose(&mut studio, half, 220, &THIRD);
    assert!(pieces(&mut studio)[1].mute);
    choose(&mut studio, half, 220, &LAST);
    assert_eq!(shown(&mut studio), halves[..2]);
    studio.end();
}

#[test]
fn a_sound_silenced_by_its_fast_clip_is_unmuted_before_it_is_moved() {
    needs_gpu!("a_sound_silenced_by_its_fast_clip_is_unmuted_before_it_is_moved");
    let (_recording, mut studio) = two_clips();
    let faster = at_speed(&mut studio, 1, 200);
    let clip = ids(&mut studio)[1];
    let silenced = Op::from(ClipSet {
        sped_audio: Some(SpedAudio::Mute),
        ..ClipSet::new(clip)
    });
    studio.apply([faster, silenced]);
    let second = tied(&mut studio, 1);
    drag(&mut studio, second, 0., 150, 160);
    assert_eq!(pieces(&mut studio), []);
    assert!(refused(&mut studio).is_some());
    choose(&mut studio, second, 150, &THIRD);
    drag(&mut studio, second, 0., 150, 160);
    assert_eq!(shown(&mut studio)[1], (false, 130..190));
    studio.end();
}

fn clip_menu(studio: &mut Studio, frame: i64) {
    let at = on_clip(studio, frame);
    studio.right_click(at);
}

#[test]
fn a_removed_sound_is_restored_unless_it_would_be_heard_twice() {
    needs_gpu!("a_removed_sound_is_restored_unless_it_would_be_heard_twice");
    let (_recording, mut studio) = two_clips();
    let second = tied(&mut studio, 1);
    choose(&mut studio, second, 200, &LAST);
    assert_eq!(shown(&mut studio), [(true, 0..120)]);
    clip_menu(&mut studio, 200);
    studio.pick("Restore Sound");
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Restore Sound"));
    assert_eq!(shown(&mut studio), TIED);

    drag(&mut studio, second, 0., 180, 160);
    let moved = [(true, 0..120), (false, 100..220)];
    assert_eq!(shown(&mut studio), moved);
    clip_menu(&mut studio, 200);
    let choices = studio.choices();
    assert!(!choices.contains(&"Restore Sound".into()), "{choices:?}");
    studio.key("escape");
    let piece = free(&mut studio, 0);
    choose(&mut studio, piece, 210, &LAST);
    clip_menu(&mut studio, 200);
    studio.pick("Restore Sound");
    assert_eq!(shown(&mut studio), TIED);
    studio.end();
}

#[test]
fn the_keyboard_goes_from_sound_to_sound_and_moves_one() {
    needs_gpu!("the_keyboard_goes_from_sound_to_sound_and_moves_one");
    let (_recording, mut studio) = two_clips();
    let steps = undo_label(&mut studio);
    let focused = |s: &mut Studio| {
        s.update(|this, window, cx| this.timeline().read(cx).focused_sound(window))
    };
    let (first, second) = (tied(&mut studio, 0), tied(&mut studio, 1));
    let at = on_sound(&mut studio, first, 60);
    studio.click(at, NONE);
    studio.key("right");
    assert_eq!(
        focused(&mut studio),
        Some(first),
        "the video's after a click"
    );
    for key in ["shift-tab", "tab", "right"] {
        studio.key(key);
    }
    assert_eq!(focused(&mut studio), Some(second));
    studio.key("left");
    assert_eq!(focused(&mut studio), Some(first));
    for key in ["alt-right", "alt-right", "alt-right", "alt-left"] {
        studio.key(key);
    }
    assert_eq!(shown(&mut studio), [(true, 120..240), (false, 2..122)]);
    let piece = free(&mut studio, 0);
    assert_eq!(focused(&mut studio), Some(piece));
    assert_eq!(selected(&mut studio), [piece]);
    studio.key("menu");
    for key in THIRD {
        studio.key(key);
    }
    assert!(pieces(&mut studio)[0].mute, "a free one has the menu too");
    studio.key("ctrl-z");
    studio.key("ctrl-z");
    assert_eq!(shown(&mut studio), TIED);
    assert_eq!(undo_label(&mut studio), steps, "a run of presses is one");
    studio.key("shift-f10");
    for key in LAST {
        studio.key(key);
    }
    assert_eq!(shown(&mut studio).len(), 1);
    studio.end();
}

#[test]
fn each_track_of_sounds_is_one_stop_of_the_tab_key() {
    needs_gpu!("each_track_of_sounds_is_one_stop_of_the_tab_key");
    let (_recording, mut studio) = full();
    let focused = |s: &mut Studio| {
        s.update(|this, window, cx| this.timeline().read(cx).focused_sound(window))
    };
    let (own, files) = (tied(&mut studio, 1), [0, 1].map(|i| free(&mut studio, i)));
    let at = on_sound(&mut studio, own, 200);
    studio.click(at, NONE);
    for (key, expected) in [
        ("tab", Some(files[0])),
        ("right", Some(files[1])),
        ("right", Some(files[1])),
        ("tab", None),
        ("shift-tab", Some(files[1])),
        ("shift-tab", Some(own)),
        ("shift-tab", None),
        ("tab", Some(own)),
    ] {
        studio.key(key);
        assert_eq!(focused(&mut studio), expected, "after {key}");
    }
    studio.end();
}

#[test]
fn a_sound_outlives_the_clip_it_came_from() {
    needs_gpu!("a_sound_outlives_the_clip_it_came_from");
    let (_recording, mut studio) = two_clips();
    let first = tied(&mut studio, 0);
    drag(&mut studio, first, 0., 60, 80);
    let gone = without(&mut studio, 0);
    studio.apply([gone]);
    let kept = [(true, 0..120), (false, 0..120)];
    assert_eq!(shown(&mut studio), kept, "at the join");
    studio.wait_for_lanes();
    studio.end();
}

#[test]
fn sounds_of_a_read_only_video_can_only_be_looked_at() {
    needs_gpu!("sounds_of_a_read_only_video_can_only_be_looked_at");
    let (recording, mut studio) = two_clips();
    studio.key("ctrl-s");
    studio.end();
    let agent = recording.agent();
    let mut studio = Studio::open(&recording);
    assert!(matches!(studio.state(), State::ReadOnly(_)));
    let first = tied(&mut studio, 0);
    drag(&mut studio, first, 0., 60, 100);
    drag(&mut studio, first, 3., 0, 40);
    let at = on_sound(&mut studio, first, 60);
    studio.click(at, NONE);
    assert_eq!(selected(&mut studio), [first]);
    for key in ["ctrl-b", "delete", "alt-right"] {
        studio.key(key);
    }
    assert_eq!(shown(&mut studio), TIED);
    let second = tied(&mut studio, 1);
    choose(&mut studio, second, 200, &FIRST);
    assert_eq!(frame(&mut studio), 120, "Go To still goes");
    drop(agent);
    studio.end();
}
