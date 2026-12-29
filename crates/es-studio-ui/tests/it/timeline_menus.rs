#![allow(clippy::single_range_in_vec_init)]

use crate::inspector::tall;
use crate::recording::Recording;
use crate::sources::{clips, named, video};
use crate::sources_sounds::tone;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, NONE, beside, frame, ids, long, on_clip, seek, selected, split};
use crate::timeline_marks::{at_speed, frames, on_ruler, range, refused, undo_label};
use crate::timeline_sounds::{document, free, on_sound, pieces, shown, tied};
use crate::timeline_zooms::{on_zoom, zoom_over};
use es_model::studio::{ClipTrack, SpedAudio, ZoomCue};
use es_studio::TimeMap;
use es_studio::ops::{ClipSet, ClipSoundSet, Op, SoundAdd, SoundFree, SoundMove, ZoomSet};
use es_studio_ui::inspector::Tab;
use es_studio_ui::window::Place;
use es_studio_ui::{Item, State};
use gpui::{Pixels, Point, point, px};
use std::ops::Range;
use std::path::PathBuf;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn on_track(studio: &mut Studio, name: &str) -> Point<Pixels> {
    let places = studio.timeline(|t, cx| t.track_places(cx));
    let place = places.iter().find(|(n, _)| n == name);
    place.unwrap_or_else(|| panic!("no {name}: {places:?}")).1
}

pub fn on_empty(studio: &mut Studio, track: &str, frame: i64) -> Point<Pixels> {
    point(on_ruler(studio, frame).x, on_track(studio, track).y)
}

pub fn under_the_tracks(studio: &mut Studio, frame: i64) -> Point<Pixels> {
    let places = studio.timeline(|t, cx| t.track_places(cx));
    let last = places.iter().map(|(_, at)| at.y).max().unwrap();
    point(on_ruler(studio, frame).x, last + px(34.))
}

pub fn rows(studio: &mut Studio) -> Vec<String> {
    let rows = studio.timeline(|t, _| t.menu_choices().to_vec());
    rows.into_iter()
        .map(|(words, _)| words.to_string())
        .collect()
}

pub fn opened(studio: &mut Studio, at: Point<Pixels>) -> Vec<String> {
    studio.right_click(at);
    let rows = rows(studio);
    studio.key("escape");
    assert!(!studio.timeline(|t, _| t.has_menu()));
    rows
}

pub fn pick(studio: &mut Studio, at: Point<Pixels>, words: &str) {
    studio.right_click(at);
    studio.pick(words);
}

pub fn file(path: PathBuf, at: i64, length: i64) -> Op {
    SoundAdd {
        path,
        duration: frames(length),
        at: frames(at),
        start: None,
        end: None,
        r#as: None,
    }
    .into()
}

pub fn full() -> (Recording, Studio) {
    let recording = long(8);
    let bell = tone(&recording, "bell.wav", 1.);
    let rain = tone(&recording, "rain.wav", 2.);
    let mut studio = tall(&recording);
    studio.apply([
        split(120, 30),
        zoom_over(60..120),
        file(bell, 30, 30),
        file(rain, 210, 60),
    ]);
    (recording, studio)
}

fn outputs(studio: &mut Studio) -> Vec<Range<i64>> {
    let map = TimeMap::new(&document(studio));
    map.clips().iter().map(|c| c.output()).collect()
}

fn cues(studio: &mut Studio) -> Vec<ZoomCue> {
    document(studio).zoom.cues
}

fn zooms(studio: &mut Studio) -> Vec<Range<i64>> {
    studio.timeline(|t, _| {
        let zooms = t.zooms().iter();
        zooms.map(|z| z.stretches[0].frames.clone()).collect()
    })
}

#[test]
fn every_menu_has_its_rows_in_the_same_order() {
    needs_gpu!("every_menu_has_its_rows_in_the_same_order");
    let (_recording, mut studio) = full();
    let clip = on_clip(&mut studio, 30);
    let of_a_clip = [
        "Go To",
        "Split Here",
        "Mute",
        "Duplicate",
        "Speed",
        "Mute When Sped Up",
        "Hide Cursor (it is part of the video)",
        "Add Zoom Here",
        "Settings",
        "Delete Clip",
    ];
    assert_eq!(opened(&mut studio, clip), of_a_clip);
    let zoom = on_zoom(&mut studio, 90);
    let of_a_zoom = ["Go To", "Duplicate", "Lock Zoom", "Settings", "Remove Zoom"];
    assert_eq!(opened(&mut studio, zoom), of_a_zoom);
    let bell = free(&mut studio, 0);
    let bell = on_sound(&mut studio, bell, 40);
    let of_a_sound = [
        "Go To",
        "Split Here",
        "Mute",
        "Duplicate",
        "Replace…",
        "Repeat",
        "Quieter Under Speech",
        "Settings",
        "Remove Sound",
    ];
    assert_eq!(opened(&mut studio, bell), of_a_sound);

    let all = "Select All on This Track";
    let of_tracks = [
        ("Zoom", vec!["Add Zoom", all, "Settings"]),
        ("Video", vec!["Add Video", all, "Settings"]),
        (
            "System audio",
            vec!["Mute", "Add Sound…", "Add Music…", all, "Settings"],
        ),
        (
            "bell, rain",
            vec!["Mute", "Add Sound…", "Add Music…", all, "Settings"],
        ),
    ];
    for (track, expected) in of_tracks {
        let at = on_track(&mut studio, track);
        assert_eq!(opened(&mut studio, at), expected, "{track}");
    }

    let there = "Go To 00:05.00";
    let of_empty_parts = [
        ("Zoom", 150, vec![there, "Add Zoom Here", "Select All"]),
        (
            "bell, rain",
            150,
            vec![there, "Add Sound Here…", "Add Music…", "Select All"],
        ),
        (
            "Video",
            255,
            vec!["Go To 00:07.96", "Add Video Here…", "Select All"],
        ),
    ];
    for (track, frame, expected) in of_empty_parts {
        let at = on_empty(&mut studio, track, frame);
        assert_eq!(opened(&mut studio, at), expected, "{track}");
    }
    let under = under_the_tracks(&mut studio, 150);
    let anything = [
        there,
        "Add Video Here…",
        "Add Image Here…",
        "Add Text Here",
        "Add Shape Here",
        "Add Title Here",
        "Add Zoom Here",
        "Add Blur or Highlight Here",
        "Add Sound Here…",
        "Add Music…",
        "Select All",
    ];
    assert_eq!(opened(&mut studio, under), anything);
    let ruler = on_ruler(&mut studio, 150);
    let of_the_ruler = [
        there,
        "Add Marker",
        "Set Export Start",
        "Set Export End",
        "Clear Export Start and End",
    ];
    assert_eq!(opened(&mut studio, ruler), of_the_ruler);
    studio.end();
}

#[test]
fn a_tracks_menu_mutes_the_track_or_the_sounds_of_its_row() {
    needs_gpu!("a_tracks_menu_mutes_the_track_or_the_sounds_of_its_row");
    let (recording, mut studio) = full();
    let song = tone(&recording, "song.wav", 2.);
    studio.apply([file(song, 200, 60)]);
    let muted = |s: &mut Studio| pieces(s).iter().map(|p| p.mute).collect::<Vec<_>>();
    let row = on_track(&mut studio, "bell, song");
    let steps = undo_label(&mut studio);
    pick(&mut studio, row, "Mute");
    assert_eq!(
        muted(&mut studio),
        [true, false, true],
        "not the row under it"
    );
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Mute 2 Sounds"));
    pick(&mut studio, row, "Unmute");
    assert_eq!(muted(&mut studio), [false; 3]);
    studio.key("ctrl-z");
    studio.key("ctrl-z");
    assert_eq!(undo_label(&mut studio), steps, "one step each");

    let track = on_track(&mut studio, "System audio");
    pick(&mut studio, track, "Mute");
    let tracks = document(&mut studio).audio.tracks;
    assert!(tracks[0].mute, "the switch of the Audio tab");
    assert_eq!(muted(&mut studio), [false; 3]);
    pick(&mut studio, track, "Unmute");
    assert!(!document(&mut studio).audio.tracks[0].mute);
    studio.end();
}

#[test]
fn a_tracks_menu_selects_all_that_is_on_it() {
    needs_gpu!("a_tracks_menu_selects_all_that_is_on_it");
    let (_recording, mut studio) = full();
    let clip = ids(&mut studio)[1];
    let free_it = SoundFree {
        clip: clip.into(),
        audio_index: 0,
        r#as: Some("freed".into()),
    };
    let over_the_first = SoundMove {
        id: es_studio::ops::Ref::Name("freed".into()),
        at: frames(60),
    };
    studio.apply([Op::from(free_it), over_the_first.into()]);
    let all = "Select All on This Track";
    let row = on_track(&mut studio, "System audio");
    pick(&mut studio, row, all);
    let both = [tied(&mut studio, 0), free(&mut studio, 2)];
    assert_eq!(selected(&mut studio), both, "in both its rows");
    let row = on_track(&mut studio, "bell, rain");
    pick(&mut studio, row, all);
    let both = [free(&mut studio, 0), free(&mut studio, 1)];
    assert_eq!(selected(&mut studio), both);
    let row = on_track(&mut studio, "Zoom");
    pick(&mut studio, row, all);
    let zoom = Item::Zoom(cues(&mut studio)[0].id);
    assert_eq!(selected(&mut studio), [zoom]);
    let row = on_track(&mut studio, "Video");
    pick(&mut studio, row, all);
    let clips: Vec<Item> = ids(&mut studio).into_iter().map(Item::Clip).collect();
    assert_eq!(selected(&mut studio), clips);
    studio.key("delete");
    assert!(
        ids(&mut studio).is_empty(),
        "the keyboard goes on from there"
    );
    studio.end();
}

#[test]
fn an_empty_parts_menu_adds_where_the_pointer_was() {
    needs_gpu!("an_empty_parts_menu_adds_where_the_pointer_was");
    let (recording, mut studio) = full();
    seek(&mut studio, 20);
    let drip = tone(&recording, "drip.wav", 1.);
    studio.answer_with(&[drip]);
    let empty = on_empty(&mut studio, "bell, rain", 150);
    pick(&mut studio, empty, "Add Sound Here…");
    studio.until_added();
    assert_eq!(shown(&mut studio)[3], (false, 150..180));
    assert_eq!(frame(&mut studio), 20, "the playhead stays");

    let empty = on_empty(&mut studio, "Zoom", 170);
    pick(&mut studio, empty, "Add Zoom Here");
    assert_eq!(zooms(&mut studio)[1], 170..230);

    let a = video(&recording, "a.mp4", "320x180", 1);
    for (near, expected) in [
        (100, [("screen", 40), ("a", 10), ("screen", 40)]),
        (40, [("a", 10), ("screen", 40), ("screen", 40)]),
    ] {
        studio.answer_with(std::slice::from_ref(&a));
        let under = under_the_tracks(&mut studio, near);
        pick(&mut studio, under, "Add Video Here…");
        studio.until_added();
        assert_eq!(clips(&mut studio), named(&expected), "near {near}");
        studio.key("ctrl-z");
    }

    let empty = on_empty(&mut studio, "Zoom", 140);
    pick(&mut studio, empty, "Go To 00:04.66");
    assert_eq!(frame(&mut studio), 140);
    pick(&mut studio, empty, "Select All");
    assert_eq!(selected(&mut studio).len(), 2);
    studio.end();
}

#[test]
fn the_rulers_menu_works_at_the_pointer_and_from_the_keyboard_at_the_playhead() {
    needs_gpu!("the_rulers_menu_works_at_the_pointer_and_from_the_keyboard_at_the_playhead");
    let (_recording, mut studio) = full();
    let marks = |s: &mut Studio| {
        s.timeline(|t, _| t.points().flags.iter().map(|f| f.frame).collect::<Vec<_>>())
    };
    seek(&mut studio, 20);
    let at = on_ruler(&mut studio, 150);
    pick(&mut studio, at, "Add Marker");
    assert_eq!((marks(&mut studio), frame(&mut studio)), (vec![150], 20));
    let at = on_ruler(&mut studio, 90);
    pick(&mut studio, at, "Set Export Start");
    let at = on_ruler(&mut studio, 200);
    pick(&mut studio, at, "Set Export End");
    assert_eq!(range(&mut studio), Some(90..201));
    pick(&mut studio, at, "Clear Export Start and End");
    assert_eq!(range(&mut studio), None);
    studio.right_click(at);
    assert!(
        !studio
            .choices()
            .contains(&"Clear Export Start and End".into())
    );
    studio.pick("Go To 00:06.66");
    assert_eq!(frame(&mut studio), 200);

    studio.key("menu");
    assert_eq!(rows(&mut studio)[0], "Add Marker", "it is there already");
    studio.pick("Add Marker");
    assert_eq!(marks(&mut studio), [150, 200]);
    studio.end();
}

#[test]
fn tab_reaches_every_track_and_the_ruler_and_both_menu_keys_open_theirs() {
    needs_gpu!("tab_reaches_every_track_and_the_ruler_and_both_menu_keys_open_theirs");
    let (_recording, mut studio) = full();
    let video = on_track(&mut studio, "Zoom");
    studio.click(video, NONE);
    studio.key("shift-tab");
    studio.key("tab");
    let first_rows = [
        ("Add Zoom", "down"),
        ("Add Video", "down"),
        ("Mute", "down"),
        ("Mute", "tab"),
        ("Add Marker", "tab"),
    ];
    for (i, (first, next)) in first_rows.into_iter().enumerate() {
        studio.key(["menu", "shift-f10"][i % 2]);
        assert_eq!(rows(&mut studio)[0], first, "stop {i}");
        studio.key("escape");
        studio.key(next);
    }
    studio.key("menu");
    assert_eq!(rows(&mut studio)[1], "Duplicate", "on to the zooms");
    studio.key("escape");
    studio.key("shift-tab");
    studio.key("shift-tab");
    studio.key("menu");
    studio.pick("Mute");
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Mute 2 Sounds"));
    studio.key("up");
    studio.key("menu");
    studio.pick("Mute");
    assert!(document(&mut studio).audio.tracks[0].mute);
    studio.end();
}

#[test]
fn a_clips_menu_duplicates_it_with_its_speed_and_its_sound() {
    needs_gpu!("a_clips_menu_duplicates_it_with_its_speed_and_its_sound");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(61, 30), split(120, 30)]);
    let clips = ids(&mut studio);
    let faster = at_speed(&mut studio, 1, 150);
    let looks = ClipSet {
        sped_audio: Some(SpedAudio::Mute),
        hide_cursor: Some(true),
        ..ClipSet::new(clips[1])
    };
    let sound = ClipSoundSet {
        clip: clips[1].into(),
        audio_index: 0,
        volume: Some(0.4),
        mute: None,
        removed: None,
    };
    studio.apply([faster, looks.into(), sound.into()]);
    let before = document(&mut studio);
    let at = on_clip(&mut studio, 80);
    pick(&mut studio, at, "Duplicate");
    let after = document(&mut studio);
    let copy = after.clips[2].clone();
    let mut same = before.clips[1].clone();
    same.id = copy.id;
    assert_eq!(copy, same);
    let quiet = ClipTrack {
        volume: 0.4,
        ..ClipTrack::new(0)
    };
    assert_eq!(copy.sounds, [quiet]);
    let now = ids(&mut studio);
    assert_eq!(now, [clips[0], clips[1], copy.id, clips[2]]);
    assert_eq!(selected(&mut studio), [Item::Clip(copy.id)]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Duplicate Clip"));
    studio.key("ctrl-z");
    assert_eq!(document(&mut studio).clips, before.clips, "one step");
    studio.end();
}

#[test]
fn a_zooms_menu_duplicates_it_right_after_it_where_there_is_room() {
    needs_gpu!("a_zooms_menu_duplicates_it_right_after_it_where_there_is_room");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([zoom_over(20..80), zoom_over(200..230)]);
    let id = cues(&mut studio)[0].id;
    let looks = ZoomSet {
        scale: Some(2.5),
        ..ZoomSet::new(id)
    };
    studio.apply([looks.into()]);
    let at = on_zoom(&mut studio, 50);
    pick(&mut studio, at, "Duplicate");
    assert_eq!(zooms(&mut studio), [20..80, 80..140, 200..230]);
    let copy = cues(&mut studio)[2].clone();
    assert_eq!((copy.scale, copy.locked), (2.5, true));
    assert_eq!(selected(&mut studio), [Item::Zoom(copy.id)]);
    assert_eq!(frame(&mut studio), 80, "at the new one");
    studio.key("menu");
    studio.pick("Duplicate");
    assert_eq!(zooms(&mut studio)[2], 140..200, "up to the next one");
    studio.key("menu");
    assert!(!studio.choices().contains(&"Duplicate".into()), "no room");
    studio.key("escape");
    assert_eq!(refused(&mut studio), None);
    studio.end();
}

#[test]
fn settings_in_a_menu_open_the_panel_on_what_it_is_about() {
    needs_gpu!("settings_in_a_menu_open_the_panel_on_what_it_is_about");
    let (_recording, mut studio) = full();
    let settings = |studio: &mut Studio, at, tab| {
        studio.inspector(|i, _, cx| i.show(Tab::Cursor, cx));
        studio.right_click(at);
        let is_open = studio.update(|this, _, _| this.is_open(Place::Inspector));
        if is_open {
            studio.update(|this, window, cx| this.toggle(Place::Inspector, window, cx));
        }
        studio.pick("Settings");
        assert!(studio.update(|this, _, _| this.is_open(Place::Inspector)));
        assert_eq!(studio.inspector(|i, _, _| i.tab()), tab);
    };
    let at = on_zoom(&mut studio, 90);
    settings(&mut studio, at, Tab::Zoom);
    let at = on_clip(&mut studio, 30);
    settings(&mut studio, at, Tab::Clip);
    let at = on_track(&mut studio, "Video");
    settings(&mut studio, at, Tab::Background);
    assert!(selected(&mut studio).is_empty(), "what holds for all clips");
    let at = on_track(&mut studio, "Zoom");
    settings(&mut studio, at, Tab::Zoom);
    assert!(selected(&mut studio).is_empty(), "those of all zooms");
    let at = on_track(&mut studio, "bell, rain");
    settings(&mut studio, at, Tab::Audio);
    assert_eq!(selected(&mut studio).len(), 2, "sound files have no others");
    let at = on_track(&mut studio, "System audio");
    settings(&mut studio, at, Tab::Audio);
    assert!(selected(&mut studio).is_empty());
    studio.end();
}

#[test]
fn the_menus_of_a_read_only_video_offer_only_what_changes_nothing() {
    needs_gpu!("the_menus_of_a_read_only_video_offer_only_what_changes_nothing");
    let (recording, mut studio) = full();
    studio.key("ctrl-s");
    studio.end();
    let agent = recording.agent();
    let mut studio = tall(&recording);
    assert!(matches!(studio.state(), State::ReadOnly(_)));
    let before = document(&mut studio);
    let (go, all) = ("Go To", "Select All on This Track");
    let bell = free(&mut studio, 0);
    let places = [
        (on_clip(&mut studio, 30), vec![go, "Settings"]),
        (on_zoom(&mut studio, 90), vec![go, "Settings"]),
        (on_sound(&mut studio, bell, 40), vec![go, "Settings"]),
        (on_track(&mut studio, "Video"), vec![all, "Settings"]),
        (on_track(&mut studio, "System audio"), vec![all, "Settings"]),
        (on_track(&mut studio, "bell, rain"), vec![all, "Settings"]),
        (
            under_the_tracks(&mut studio, 150),
            vec!["Go To 00:05.00", "Select All"],
        ),
        (on_ruler(&mut studio, 150), vec!["Go To 00:05.00"]),
    ];
    for (at, expected) in places {
        studio.right_click(at);
        assert_eq!(studio.choices(), expected);
        studio.key("escape");
    }
    let row = on_track(&mut studio, "System audio");
    pick(&mut studio, row, all);
    assert_eq!(selected(&mut studio).len(), 2);
    let ruler = on_ruler(&mut studio, 150);
    pick(&mut studio, ruler, "Go To 00:05.00");
    assert_eq!(frame(&mut studio), 150);
    assert_eq!(document(&mut studio), before);
    drop(agent);
    studio.end();
}

#[test]
fn a_menu_waits_for_the_end_of_a_drag() {
    needs_gpu!("a_menu_waits_for_the_end_of_a_drag");
    let (_recording, mut studio) = full();
    let bell = free(&mut studio, 0);
    let from = on_sound(&mut studio, bell, 40);
    studio.press(from);
    studio.hold(beside(from, 30.), ALT);
    for at in [
        on_track(&mut studio, "Video"),
        on_ruler(&mut studio, 150),
        under_the_tracks(&mut studio, 150),
    ] {
        studio.send(gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
            button: gpui::MouseButton::Right,
            position: at,
            modifiers: NONE,
            click_count: 1,
            first_mouse: false,
        }));
        assert!(!studio.timeline(|t, _| t.has_menu()));
    }
    studio.key("escape");
    studio.release(from);
    assert_eq!(outputs(&mut studio), [0..120, 120..240]);
    studio.end();
}
