#![allow(clippy::single_range_in_vec_init)]

use crate::inspector::{focus, tall, undo_steps};
use crate::inspector_picked_sounds::{after_the_speed, select, slide};
use crate::recording::Recording;
use crate::sources::{beside, missing, until_missing};
use crate::sources_sounds::{files, refusals, tone};
use crate::studio::{Studio, gpu};
use crate::timeline::{NONE, frame, long, seek, selected, split};
use crate::timeline_marks::{refused, undo_label};
use crate::timeline_sounds::{document, drag, free, on_sound, pieces, shown, tied};
use crate::timeline_zooms::cut;
use es_model::studio::{Ducking, Music, Repeat, SoundPiece, Ticks};
use es_studio::ops::LoudnessSet;
use es_studio_ui::inspector::{Knob, PickedKnob, Tab};
use es_studio_ui::sources::What;
use es_studio_ui::window::Fix;
use es_studio_ui::{Item, State};
use std::fs;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

fn at(frame: i64) -> Ticks {
    Ticks(frame * Ticks::PER_SECOND / 30)
}

/// The video is 240 frames long and a round of the music 75.
fn with_music() -> (Recording, Studio) {
    let recording = long(8);
    let song = tone(&recording, "Quiet mornings.wav", 2.5);
    let mut studio = tall(&recording);
    studio.answer_with(&[song]);
    studio.sources(|s, cx| s.choose_music(cx));
    studio.until_added();
    (recording, studio)
}

fn music(studio: &mut Studio) -> SoundPiece {
    pieces(studio).remove(0)
}

fn frames(studio: &mut Studio) -> Vec<std::ops::Range<i64>> {
    let sounds = shown(studio).into_iter();
    sounds.filter(|s| !s.0).map(|s| s.1).collect()
}

fn rounds(studio: &mut Studio, item: Item) -> Vec<(f64, f64)> {
    let sound = studio.timeline(|t, _| t.sound(item).unwrap().clone());
    let fps = document(studio).fps;
    let rounds = sound.rounds(fps, &(0..240)).into_iter();
    rounds.map(|r| (r.frames.start, r.frames.end)).collect()
}

fn choose(studio: &mut Studio, item: Item, near: i64, row: usize) {
    let place = on_sound(studio, item, near);
    studio.right_click(place);
    for _ in 0..row {
        studio.key("down");
    }
    studio.key("enter");
}

#[test]
fn music_from_the_add_menu_plays_under_all_the_video_and_is_one_step() {
    needs_gpu!("music_from_the_add_menu_plays_under_all_the_video_and_is_one_step");
    let recording = long(8);
    let song = tone(&recording, "Quiet mornings.wav", 2.5);
    let notes = beside(&recording, "notes.txt");
    fs::write(&notes, "words").unwrap();
    let mut studio = Studio::open(&recording);
    seek(&mut studio, 90);
    let before = document(&mut studio).audio;
    let add = |studio: &mut Studio, file| {
        studio.answer_with(&[file]);
        studio.update(|this, window, cx| {
            let timeline = this.timeline().clone();
            timeline.update(cx, |t, cx| t.open_add_menu(window, cx));
        });
        for key in ["down", "down", "down", "enter"] {
            studio.key(key);
        }
        studio.until_added();
    };
    add(&mut studio, notes);
    assert!(refusals(&mut studio)[0].starts_with("notes.txt can't be used"));
    assert_eq!(document(&mut studio).audio, before);

    add(&mut studio, song);
    let piece = music(&mut studio);
    assert_eq!((piece.at, piece.volume), (Ticks::ZERO, 0.3));
    assert_eq!(piece.repeat, Repeat::ToEnd);
    assert_eq!(piece.fade_out, Ticks::from_millis(2000));
    assert_eq!(piece.ducking, Some(Ducking::default()));
    assert_eq!(files(&mut studio), ["Quiet mornings.wav"]);
    assert_eq!(frames(&mut studio), [0..240]);
    let whole = [(0., 75.), (75., 150.), (150., 225.), (225., 240.)];
    let item = Item::FreeSound(piece.id);
    assert_eq!(rounds(&mut studio, item), whole);
    assert_eq!(selected(&mut studio), [Item::FreeSound(piece.id)]);
    assert_eq!(frame(&mut studio), 90, "the playhead stays");
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Add Music"));
    assert_eq!(undo_steps(&mut studio), 1);
    studio.key("ctrl-z");
    assert_eq!(document(&mut studio).audio, before);
    studio.end();
}

#[test]
fn the_right_edge_ends_the_music_and_at_the_end_of_the_video_it_goes_on_to_the_end() {
    needs_gpu!("the_right_edge_ends_the_music_and_at_the_end_of_the_video_it_goes_on_to_the_end");
    let (_recording, mut studio) = with_music();
    let (item, was) = (free(&mut studio, 0), music(&mut studio));
    drag(&mut studio, item, -3., 240, 200);
    assert_eq!(frames(&mut studio), [0..200], "more than two rounds");
    let repeat = Repeat::For(at(200));
    let ended = SoundPiece {
        repeat,
        ..was.clone()
    };
    assert_eq!(music(&mut studio), ended);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Trim Sound"));

    drag(&mut studio, item, -3., 200, 230);
    assert_eq!(music(&mut studio).repeat, Repeat::For(at(230)));
    drag(&mut studio, item, -3., 230, 240);
    assert_eq!(music(&mut studio), was);
    assert_eq!(undo_steps(&mut studio), 4);
    studio.end();
}

#[test]
fn the_left_edge_starts_the_music_later_and_what_stays_is_heard_when_it_was() {
    needs_gpu!("the_left_edge_starts_the_music_later_and_what_stays_is_heard_when_it_was");
    let (_recording, mut studio) = with_music();
    let (item, was) = (free(&mut studio, 0), music(&mut studio));
    drag(&mut studio, item, 3., 0, 100);
    let trimmed = SoundPiece {
        at: at(100),
        begins: Some(at(25)),
        ..was.clone()
    };
    assert_eq!(
        music(&mut studio),
        trimmed,
        "25 frames into its second round"
    );
    assert_eq!(frames(&mut studio), [100..240]);
    let left = [(100., 150.), (150., 225.), (225., 240.)];
    assert_eq!(rounds(&mut studio, item), left);
    drag(&mut studio, item, 3., 100, 0);
    assert_eq!(music(&mut studio), was);
    studio.end();
}

#[test]
fn moved_music_and_music_under_a_changed_video_still_go_to_the_end() {
    needs_gpu!("moved_music_and_music_under_a_changed_video_still_go_to_the_end");
    let (_recording, mut studio) = with_music();
    let item = free(&mut studio, 0);
    let from = on_sound(&mut studio, item, 100);
    let to = on_sound(&mut studio, item, 130);
    studio.press(from);
    studio.hold(to, crate::timeline::ALT);
    let label = studio.timeline(|t, _| t.bar_label()).unwrap();
    assert_eq!(label, ("00:01.00".into(), "00:07.00".into()));
    studio.release(to);
    assert_eq!(frames(&mut studio), [30..240]);
    assert_eq!(music(&mut studio).repeat, Repeat::ToEnd);
    studio.key("alt-left");
    assert_eq!(frames(&mut studio), [29..240], "with the keyboard too");
    studio.apply([cut(200..240)]);
    assert_eq!(frames(&mut studio), [29..200]);
    studio.key("ctrl-z");
    assert_eq!(frames(&mut studio), [29..240]);
    studio.end();
}

#[test]
fn cut_music_is_two_pieces_that_both_repeat() {
    needs_gpu!("cut_music_is_two_pieces_that_both_repeat");
    let (_recording, mut studio) = with_music();
    let item = free(&mut studio, 0);
    choose(&mut studio, item, 100, 2);
    let [first, second] = &pieces(&mut studio)[..] else {
        panic!("{:?}", pieces(&mut studio));
    };
    let place = second.at;
    assert_eq!(first.repeat, Repeat::For(place), "more than one round");
    assert_eq!(second.repeat, Repeat::ToEnd);
    assert_eq!(second.begins, Some(place - at(75)));
    let [one, two] = &frames(&mut studio)[..] else {
        panic!("two pieces");
    };
    assert_eq!((one.start, one.end, two.end), (0, two.start, 240));
    let (first, second) = (free(&mut studio, 0), free(&mut studio, 1));
    let place = one.end as f64;
    assert_eq!(rounds(&mut studio, first), [(0., 75.), (75., place)]);
    let after = [(place, 150.), (150., 225.), (225., 240.)];
    assert_eq!(rounds(&mut studio, second), after);
    let rows = studio.timeline(|t, _| t.sounds()[1].row == t.sounds()[2].row);
    assert!(rows, "in one row");

    seek(&mut studio, two.start + 2);
    select(&mut studio, &[second]);
    studio.key("ctrl-b");
    assert!(refused(&mut studio).unwrap().contains("Too close"));
    assert_eq!(pieces(&mut studio).len(), 2);
    studio.end();
}

#[test]
fn repeat_and_quieter_are_switched_in_the_menu() {
    needs_gpu!("repeat_and_quieter_are_switched_in_the_menu");
    let (_recording, mut studio) = with_music();
    let (item, was) = (free(&mut studio, 0), music(&mut studio));
    let after_no_duplicate = 5;
    choose(&mut studio, item, 100, after_no_duplicate);
    assert_eq!(music(&mut studio).repeat, Repeat::No);
    assert_eq!(frames(&mut studio), [0..75], "one round");
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Change Repeat"));
    choose(&mut studio, item, 30, 6);
    assert_eq!(music(&mut studio), was);
    choose(&mut studio, item, 100, after_no_duplicate + 1);
    assert!(!music(&mut studio).is_ducked());
    let label = undo_label(&mut studio);
    assert_eq!(label.as_deref(), Some("Change Quieter Under Speech"));
    choose(&mut studio, item, 100, after_no_duplicate + 1);
    assert_eq!(music(&mut studio), was);
    assert_eq!(undo_steps(&mut studio), 5);
    studio.key("delete");

    studio.apply([split(120, 30)]);
    let own = tied(&mut studio, 1);
    choose(&mut studio, own, 200, 5);
    let freed = free(&mut studio, 0);
    assert_eq!(music(&mut studio).repeat, Repeat::ToEnd);
    assert_eq!(selected(&mut studio), [freed], "it left its clip");
    studio.end();
}

#[test]
fn repeat_and_quieter_are_set_in_the_panel() {
    needs_gpu!("repeat_and_quieter_are_set_in_the_panel");
    let (_recording, mut studio) = with_music();
    let (item, was) = (free(&mut studio, 0), music(&mut studio));
    assert_eq!(studio.inspector(|i, _, _| i.tab()), Tab::Audio);
    after_the_speed(&mut studio, 2);
    studio.key("left");
    assert_eq!(music(&mut studio).repeat, Repeat::No);
    studio.key("right");
    assert_eq!(music(&mut studio), was);
    drag(&mut studio, item, -3., 240, 200);
    after_the_speed(&mut studio, 2);
    studio.key("left");
    assert_eq!(music(&mut studio), was, "from as long as it was dragged");

    slide(&mut studio, PickedKnob::HowMuchQuieter, &[0.8, 0.3, 0.5]);
    let ratio = music(&mut studio).ducking.unwrap().ratio;
    assert!((1.8..2.0).contains(&ratio), "about half as loud: {ratio}");
    let steps = undo_steps(&mut studio);
    after_the_speed(&mut studio, 3);
    studio.key("enter");
    assert!(!music(&mut studio).is_ducked());
    let is_off = |studio: &mut Studio| {
        studio.inspector(|i, _, cx| {
            let slider = i.picked_slider(PickedKnob::HowMuchQuieter);
            slider.read(cx).is_disabled()
        })
    };
    assert!(is_off(&mut studio));
    studio.key("enter");
    assert_eq!(music(&mut studio).ducking.unwrap().ratio, ratio, "kept");
    assert_eq!(undo_steps(&mut studio), steps + 2);

    slide(&mut studio, PickedKnob::FadeOut, &[0.2, 1.]);
    let long = music(&mut studio).fade_out;
    assert_eq!(long, at(240), "as long as all the rounds, not one of them");

    let own = tied(&mut studio, 0);
    select(&mut studio, &[own]);
    assert!(is_off(&mut studio));
    after_the_speed(&mut studio, 3);
    studio.key("enter");
    let freed = free(&mut studio, 1);
    assert!(pieces(&mut studio)[1].is_ducked());
    assert_eq!(selected(&mut studio), [freed]);
    studio.end();
}

#[test]
fn the_audio_tab_adds_music_and_then_selects_it() {
    needs_gpu!("the_audio_tab_adds_music_and_then_selects_it");
    let recording = long(8);
    let song = tone(&recording, "Quiet mornings.wav", 2.5);
    let mut studio = tall(&recording);
    studio.inspector(|i, _, cx| i.show(Tab::Audio, cx));
    let loudness = LoudnessSet {
        enabled: Some(true),
        ..LoudnessSet::default()
    };
    studio.apply([loudness.into()]);
    studio.answer_with(&[song]);
    let press_the_last = |studio: &mut Studio| {
        focus(studio, Knob::Loudness);
        for key in ["tab", "tab", "enter"] {
            studio.key(key);
        }
    };
    press_the_last(&mut studio);
    studio.until_added();
    assert_eq!(music(&mut studio).repeat, Repeat::ToEnd);

    let item = free(&mut studio, 0);
    choose(&mut studio, item, 100, 2);
    studio.key("escape");
    assert_eq!(selected(&mut studio), []);
    press_the_last(&mut studio);
    let both = [free(&mut studio, 0), free(&mut studio, 1)];
    assert_eq!(selected(&mut studio), both, "every piece of the music");
    let clip = on_sound(&mut studio, item, 50);
    studio.click(clip, NONE);
    assert_eq!(selected(&mut studio), [item]);
    studio.end();
}

#[test]
fn music_that_cannot_be_a_piece_is_removed_in_the_audio_tab_or_when_missing() {
    needs_gpu!("music_that_cannot_be_a_piece_is_removed_in_the_audio_tab_or_when_missing");
    let recording = long(8);
    let broken = beside(&recording, "broken.wav");
    fs::write(&broken, "not a sound").unwrap();
    let mut studio = Studio::open(&recording);
    let mut before = document(&mut studio);
    studio.end();
    before.audio.music = Some(Music::new(broken.clone()));
    before.audio.loudness.enabled = true;
    recording.overwrite(&before);

    let agent = recording.agent();
    let mut studio = tall(&recording);
    studio.inspector(|i, _, cx| i.show(Tab::Audio, cx));
    focus(&mut studio, Knob::Loudness);
    for key in ["tab", "tab", "enter"] {
        studio.key(key);
    }
    assert!(document(&mut studio).audio.music.is_some(), "read only");
    studio.end();
    drop(agent);

    let mut studio = tall(&recording);
    assert_eq!(studio.state(), State::Ready);
    studio.inspector(|i, _, cx| i.show(Tab::Audio, cx));
    focus(&mut studio, Knob::Loudness);
    for key in ["tab", "tab", "enter"] {
        studio.key(key);
    }
    assert_eq!(document(&mut studio).audio.music, None);
    assert_eq!(undo_label(&mut studio).as_deref(), Some("Remove Music"));
    studio.key("ctrl-z");
    assert_eq!(document(&mut studio).audio, before.audio);

    fs::remove_file(&broken).unwrap();
    studio.sources(|s, cx| s.look(cx));
    until_missing(&mut studio, 1);
    assert_eq!(missing(&mut studio), [What::Music]);
    studio.update(|this, _, cx| this.fix(Fix::ChooseAnother, cx));
    assert!(document(&mut studio).audio.music.is_some());
    studio.update(|this, _, cx| this.fix(Fix::Remove, cx));
    until_missing(&mut studio, 0);
    assert_eq!(document(&mut studio).audio.music, None);
    studio.end();
}
