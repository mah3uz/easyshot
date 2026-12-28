#![allow(clippy::single_range_in_vec_init)]

use crate::inspector::undo_steps;
use crate::recording::Recording;
use crate::sources::{beside, clips, ffmpeg, missing, named, until_missing, video};
use crate::studio::{Studio, gpu};
use crate::timeline::{NONE, long, seek, selected};
use crate::timeline_marks::{at_speed, refused, undo_label};
use crate::timeline_sounds::{document, free, on_sound, pieces, shown, tied, two_clips};
use es_model::studio::{Repeat, SoundMedia, SpedAudio, Ticks};
use es_studio::ops::{ClipSet, Op, SoundMove, SoundSet};
use es_studio_ui::inspector::Tab;
use es_studio_ui::sources::What;
use es_studio_ui::timeline::Spot;
use es_studio_ui::window::{Fix, Place};
use es_studio_ui::{AUTOSAVE_DELAY, Item};
use gpui::FileDropEvent;
use std::fs;
use std::path::{Path, PathBuf};

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn tone(recording: &Recording, name: &str, seconds: f64) -> PathBuf {
    let path = beside(recording, name);
    ffmpeg(&["-f", "lavfi", "-i", &format!("sine=d={seconds}")], &path);
    path
}

fn add_sounds(studio: &mut Studio, files: &[PathBuf]) {
    studio.answer_with(files);
    studio.sources(|s, cx| s.choose_sounds(cx));
    studio.until_added();
}

fn replace(studio: &mut Studio, item: Item, file: &Path) {
    studio.answer_with(&[file.to_path_buf()]);
    let at = on_sound(studio, item, 10);
    studio.right_click(at);
    let rows = if matches!(item, Item::TiedSound(..)) {
        4
    } else {
        5
    };
    for _ in 0..rows {
        studio.key("down");
    }
    studio.key("enter");
    studio.until_added();
}

pub fn files(studio: &mut Studio) -> Vec<String> {
    let doc = document(studio);
    let names = doc.audio.files.iter().map(|f| f.path.file_name().unwrap());
    names.map(|n| n.to_string_lossy().into_owned()).collect()
}

pub fn refusals(studio: &mut Studio) -> Vec<String> {
    studio.sources(|s, _| s.refused().iter().map(ToString::to_string).collect())
}

#[test]
fn several_sounds_come_in_at_the_playhead_one_after_the_other_as_one_step() {
    needs_gpu!("several_sounds_come_in_at_the_playhead_one_after_the_other_as_one_step");
    let recording = long(4);
    let chosen = [
        tone(&recording, "bell.wav", 1.),
        video(&recording, "silent.mp4", "160x90", 1),
        recording.dir.join("screen.mkv"),
        beside(&recording, "gone.wav"),
        tone(&recording, "rain.mp3", 2.),
    ];
    let mut studio = Studio::open(&recording);
    seek(&mut studio, 30);
    studio.answer_with(&chosen);
    studio.update(|this, window, cx| {
        let timeline = this.timeline().clone();
        timeline.update(cx, |t, cx| t.open_add_menu(window, cx));
    });
    for key in ["down", "down", "enter"] {
        studio.key(key);
    }
    studio.until_added();
    let added = shown(&mut studio)[1..].to_vec();
    assert_eq!(added[0], (false, 30..60));
    assert_eq!(added[1], (false, 60..180), "a video gives its sound");
    assert_eq!((added[2].1.start, added.len()), (180, 3));
    assert_eq!(files(&mut studio), ["bell.wav", "screen.mkv", "rain.mp3"]);
    assert_eq!(clips(&mut studio), named(&[("screen", 40)]));
    let items: Vec<Item> = (0..3).map(|i| free(&mut studio, i)).collect();
    assert_eq!(selected(&mut studio), items);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Add 3 Sounds"));
    let refused = refusals(&mut studio);
    assert_eq!(refused.len(), 2, "{refused:?}");
    assert_eq!(refused[0], "silent.mp4 has no sound in it.");
    assert_eq!(refused[1], "gone.wav is missing.");
    assert_eq!(undo_steps(&mut studio), 1);
    studio.key("ctrl-z");
    assert_eq!(shown(&mut studio), [(true, 0..120)]);
    studio.end();
}

#[test]
fn a_dropped_mix_adds_each_file_as_what_it_is_in_one_step() {
    needs_gpu!("a_dropped_mix_adds_each_file_as_what_it_is_in_one_step");
    let recording = long(4);
    let bell = tone(&recording, "bell.wav", 1.);
    let talk = video(&recording, "talk.mp4", "160x90", 2);
    let mut studio = Studio::open(&recording);
    let drop = |studio: &mut Studio, frame, files: &[PathBuf]| {
        let position = studio.timeline(|t, _| t.clip_place(frame));
        // After a key nothing is under the pointer until it moves.
        studio.move_to(position, false);
        studio.hold_files(position, files);
        let line = studio.timeline(|t, cx| t.arriving(cx));
        studio.files(FileDropEvent::Submit { position });
        studio.until_added();
        line
    };
    let line = drop(&mut studio, 100, &[bell.clone(), talk]);
    assert_eq!(line, Some(120), "between clips");
    assert_eq!(clips(&mut studio), named(&[("screen", 40), ("talk", 20)]));
    assert_eq!(shown(&mut studio), [(true, 0..120), (false, 120..150)]);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Add 2 Files"));
    studio.key("ctrl-z");
    assert_eq!(clips(&mut studio), named(&[("screen", 40)]));
    assert_eq!(shown(&mut studio), [(true, 0..120)]);

    let line = drop(&mut studio, 50, std::slice::from_ref(&bell));
    let line = line.unwrap();
    assert!((49..=51).contains(&line), "under the pointer: {line}");
    assert_eq!(shown(&mut studio)[1], (false, line..line + 30));
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Add Sound"));

    studio.key("ctrl-z");
    seek(&mut studio, 20);
    studio.sources(|s, cx| s.add(vec![bell], Spot::End, cx));
    studio.until_added();
    assert_eq!(shown(&mut studio)[1], (false, 20..50), "over the picture");
    studio.end();
}

#[test]
fn a_timeline_without_clips_takes_a_sound() {
    needs_gpu!("a_timeline_without_clips_takes_a_sound");
    let recording = long(2);
    let bell = tone(&recording, "bell.wav", 1.);
    let mut studio = Studio::open(&recording);
    studio.remove_every_clip();
    add_sounds(&mut studio, &[bell]);
    assert_eq!(shown(&mut studio), [(false, 0..30)]);
    studio.end();
}

#[test]
fn a_replaced_sound_keeps_its_place_and_volume_and_a_tied_one_is_freed_first() {
    needs_gpu!("a_replaced_sound_keeps_its_place_and_volume_and_a_tied_one_is_freed_first");
    let (recording, mut studio) = two_clips();
    let bell = tone(&recording, "bell.wav", 1.);
    let rain = tone(&recording, "rain.wav", 6.);
    let first = tied(&mut studio, 0);
    replace(&mut studio, first, &rain);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Replace Sound"));
    let now = [(true, 120..240), (false, 0..120)];
    assert_eq!(shown(&mut studio), now, "no longer than it was");
    let piece = free(&mut studio, 0);
    assert_eq!(selected(&mut studio), [piece]);
    studio.key("ctrl-z");
    assert_eq!(pieces(&mut studio), [], "one step");
    studio.key("ctrl-shift-z");

    let Item::FreeSound(id) = piece else {
        panic!("{piece:?}");
    };
    let quiet = SoundSet {
        volume: Some(0.4),
        ..SoundSet::new(id)
    };
    let id = id.into();
    let at = Ticks::from_millis(200);
    studio.apply([quiet.into(), SoundMove { id, at }.into()]);
    replace(&mut studio, piece, &bell);
    let sound = pieces(&mut studio).remove(0);
    assert_eq!((sound.at, sound.volume), (at, 0.4));
    assert_eq!(shown(&mut studio)[1], (false, 6..36), "as far as it goes");
    assert_eq!(files(&mut studio), ["bell.wav"]);

    let notes = beside(&recording, "notes.txt");
    fs::write(&notes, "no sound").unwrap();
    replace(&mut studio, piece, &notes);
    assert_eq!(files(&mut studio), ["bell.wav"]);
    assert!(refusals(&mut studio)[0].starts_with("notes.txt can't be used"));
    studio.end();
}

#[test]
fn a_sound_that_its_clip_silences_is_not_replaced() {
    needs_gpu!("a_sound_that_its_clip_silences_is_not_replaced");
    let (recording, mut studio) = two_clips();
    let bell = tone(&recording, "bell.wav", 1.);
    let item = tied(&mut studio, 0);
    let Item::TiedSound(clip, _) = item else {
        panic!("{item:?}");
    };
    let mute = ClipSet {
        sped_audio: Some(SpedAudio::Mute),
        ..ClipSet::new(clip)
    };
    let faster = at_speed(&mut studio, 0, 200);
    studio.apply([faster, mute.into()]);
    replace(&mut studio, item, &bell);
    assert!(refused(&mut studio).unwrap().contains("Unmute it first"));
    assert_eq!(pieces(&mut studio), []);
    studio.end();
}

#[test]
fn a_copy_of_a_sound_starts_where_it_ends() {
    needs_gpu!("a_copy_of_a_sound_starts_where_it_ends");
    let (recording, mut studio) = two_clips();
    let bell = tone(&recording, "bell.wav", 1.);
    add_sounds(&mut studio, &[bell]);
    let clips = document(&mut studio).clips[1].id;
    let free_it = es_studio::ops::SoundFree {
        clip: clips.into(),
        audio_index: 0,
        r#as: None,
    };
    studio.apply([Op::from(free_it)]);
    for piece in [0, 1] {
        let item = free(&mut studio, piece);
        let Item::FreeSound(id) = item else {
            panic!("{item:?}");
        };
        studio.apply([SoundSet {
            fade_in: Some(Ticks::from_millis(200)),
            fade_out: Some(Ticks::from_millis(300)),
            volume: Some(0.7),
            ..SoundSet::new(id)
        }
        .into()]);
        let before = document(&mut studio).audio;
        let frame = studio.timeline(|t, _| t.sound(item).unwrap().frames.start + 5);
        let at = on_sound(&mut studio, item, frame);
        studio.right_click(at);
        for key in ["down", "down", "down", "down", "enter"] {
            studio.key(key);
        }
        let label = undo_label(&mut studio);
        assert_eq!(label.as_deref(), Some("Duplicate Sound"));
        let mut after = document(&mut studio).audio;
        let copy = after.pieces.pop().unwrap();
        assert_eq!(after, before, "the first one and its file stay");
        let first = &before.pieces[piece];
        let same = es_model::studio::SoundPiece {
            id: copy.id,
            at: first.at + first.length(),
            ..first.clone()
        };
        assert_eq!(copy, same);
        assert_eq!(selected(&mut studio), [Item::FreeSound(copy.id)]);
        studio.key("ctrl-z");
        assert_eq!(document(&mut studio).audio, before, "one step");
    }
    studio.end();
}

#[test]
fn settings_in_the_menu_of_a_sound_open_the_panel_on_its_options() {
    needs_gpu!("settings_in_the_menu_of_a_sound_open_the_panel_on_its_options");
    let (_recording, mut studio) = two_clips();
    let item = tied(&mut studio, 0);
    let at = on_sound(&mut studio, item, 60);
    studio.click(at, NONE);
    studio.inspector(|i, _, cx| i.show(Tab::Cursor, cx));
    studio.update(|this, window, cx| this.toggle(Place::Inspector, window, cx));
    studio.right_click(at);
    for _ in 0..7 {
        studio.key("down");
    }
    studio.key("enter");
    assert!(studio.update(|this, _, _| this.is_open(Place::Inspector)));
    assert_eq!(studio.inspector(|i, _, _| i.tab()), Tab::Audio);
    studio.end();
}

#[test]
fn a_lost_sound_is_found_again_in_every_step_or_removed() {
    needs_gpu!("a_lost_sound_is_found_again_in_every_step_or_removed");
    let recording = long(4);
    let bell = tone(&recording, "bell.wav", 1.);
    let mut studio = Studio::open(&recording);
    add_sounds(&mut studio, &[bell.clone(), bell.clone()]);
    studio.pass(AUTOSAVE_DELAY);
    studio.app.until("a save", |_| {
        recording
            .on_disk()
            .is_some_and(|doc| doc.audio.pieces.len() == 2)
    });
    studio.end();
    let moved = beside(&recording, "moved.wav");
    fs::rename(&bell, &moved).unwrap();

    let mut studio = Studio::open(&recording);
    until_missing(&mut studio, 1);
    let id = document(&mut studio).audio.files[0].id;
    assert_eq!(missing(&mut studio), [What::Sound(id)]);
    assert!(studio.timeline(|t, _| t.is_missing(id)));
    studio.mark("a step to undo");
    let short = tone(&recording, "short.wav", 0.5);
    studio.answer_with(&[short]);
    studio.update(|this, _, cx| this.fix(Fix::FindFile, cx));
    studio.until_sources("a refusal", |s, _| {
        s.misfit()
            .is_some_and(|words| words.contains("0.5 seconds"))
    });
    assert_eq!(document(&mut studio).audio.files[0].path, bell);

    studio.answer_with(std::slice::from_ref(&moved));
    studio.update(|this, _, cx| this.fix(Fix::FindFile, cx));
    until_missing(&mut studio, 0);
    assert!(!studio.timeline(|t, _| t.is_missing(id)));
    studio.key("ctrl-z");
    let undone = document(&mut studio);
    assert_eq!(undone.markers.len(), 0);
    assert_eq!(undone.audio.files[0].path, moved);

    fs::remove_file(&moved).unwrap();
    studio.sources(|s, cx| s.look(cx));
    until_missing(&mut studio, 1);
    studio.update(|this, _, cx| this.fix(Fix::Remove, cx));
    until_missing(&mut studio, 0);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Remove 2 Sounds"));
    let audio = document(&mut studio).audio;
    assert_eq!((audio.pieces.len(), audio.files.len()), (0, 0));
    studio.key("ctrl-z");
    let kept = document(&mut studio).audio.pieces;
    assert!(
        kept.iter()
            .all(|p| p.media == SoundMedia::File { file: id })
    );
    assert_eq!(kept.len(), 2, "one step");
    studio.end();
}

#[test]
fn after_a_find_every_step_repeats_all_of_a_shorter_file() {
    needs_gpu!("after_a_find_every_step_repeats_all_of_a_shorter_file");
    let recording = long(4);
    let song = tone(&recording, "song.wav", 1.);
    let mut studio = Studio::open(&recording);
    add_sounds(&mut studio, std::slice::from_ref(&song));
    let piece = document(&mut studio).audio.pieces[0].id;
    let repeat = SoundSet {
        repeat: Some(Repeat::ToEnd),
        ..SoundSet::new(piece)
    };
    studio.apply([Op::from(repeat)]);
    studio.mark("a step to undo");
    fs::remove_file(&song).unwrap();
    studio.sources(|s, cx| s.look(cx));
    until_missing(&mut studio, 1);

    studio.answer_with(&[tone(&recording, "short.wav", 0.5)]);
    studio.update(|this, _, cx| this.fix(Fix::FindFile, cx));
    until_missing(&mut studio, 0);
    studio.key("ctrl-z");
    let undone = document(&mut studio);
    assert_eq!(undone.markers.len(), 0);
    let ends = (undone.audio.files[0].duration, undone.audio.pieces[0].end);
    assert_eq!(ends, (Ticks::from_millis(500), Ticks::from_millis(500)));
    studio.end();
}
