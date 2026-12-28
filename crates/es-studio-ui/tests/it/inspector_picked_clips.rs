use crate::inspector::{last_step, tall, undo_steps};
use crate::inspector_picked_sounds::{select, slide, words};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{CTRL, NONE, frame, ids, long, on_clip, seek, selected, split};
use crate::timeline_marks::{at_speed, refused};
use crate::timeline_sounds::{document, tied};
use crate::timeline_zooms::{on_zoom, zoom_over};
use es_model::studio::{Clip, SpedAudio};
use es_studio::ops::{ClipSoundSet, Op};
use es_studio_ui::Item;
use es_studio_ui::inspector::{PickedKnob, Tab};
use gpui::Focusable;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn with_two_tracks(name: &str, video: &str, seconds: u32) -> Recording {
    let video = format!("{video}:r=30:d={seconds}");
    let sounds = [190, 330].map(|f| format!("sine=f={f}:d={seconds}"));
    let inputs = [&video, &sounds[0], &sounds[1]].map(|input| ["-f", "lavfi", "-i", input]);
    let maps = ["-map", "0:v", "-map", "1:a", "-map", "2:a", "-g", "30"];
    let recording = Recording::made_of(name, &[&inputs.concat()[..], &maps].concat());
    recording.set_tracks(&["mic", "system"]);
    recording
}

fn clips(studio: &mut Studio) -> Vec<Clip> {
    document(studio).clips
}

fn speeds(studio: &mut Studio) -> Vec<u32> {
    let clips = clips(studio);
    clips.iter().map(|c| c.speed_percent.percent()).collect()
}

fn mutes(studio: &mut Studio) -> Vec<[bool; 2]> {
    let clips = clips(studio);
    let is_muted = |clip: &Clip, index| {
        let mut own = clip.sounds.iter();
        own.any(|s| s.audio_index == index && s.mute)
    };
    clips
        .iter()
        .map(|c| [0, 1].map(|i| is_muted(c, i)))
        .collect()
}

fn mute(studio: &mut Studio, clip: usize, audio_index: u32) {
    let set = ClipSoundSet {
        clip: ids(studio)[clip].into(),
        audio_index,
        volume: None,
        mute: Some(true),
        removed: None,
    };
    studio.apply([Op::from(set)]);
}

fn select_clips(studio: &mut Studio, chosen: &[usize]) {
    let ids = ids(studio);
    let items: Vec<Item> = chosen.iter().map(|i| Item::Clip(ids[*i])).collect();
    select(studio, &items);
}

fn tab(studio: &mut Studio) -> Tab {
    studio.inspector(|i, _, _| i.tab())
}

fn show(studio: &mut Studio, tab: Tab) {
    studio.inspector(|i, _, cx| i.show(tab, cx));
}

/// Two stops are the slider and its number.
pub fn after_the_speed(studio: &mut Studio, tabs: usize) {
    studio.inspector(|i, window, cx| {
        let focus = i.picked_slider(PickedKnob::ClipSpeed).focus_handle(cx);
        window.focus(&focus, cx);
    });
    for _ in 0..tabs {
        studio.key("tab");
    }
}

fn press(studio: &mut Studio, tabs: usize) {
    after_the_speed(studio, tabs);
    studio.key("enter");
}

const MUTE: usize = 2;

#[test]
fn a_selected_clip_has_a_tab_that_never_opens_by_itself() {
    needs_gpu!("a_selected_clip_has_a_tab_that_never_opens_by_itself");
    let recording = long(8);
    let mut studio = tall(&recording);
    studio.apply([split(120, 30), zoom_over(60..90)]);
    let has_tab = |s: &mut Studio| s.inspector(|i, _, cx| i.tabs_shown(cx).contains(&Tab::Clip));
    show(&mut studio, Tab::Cursor);
    assert!(!has_tab(&mut studio));
    let first = on_clip(&mut studio, 30);
    studio.click(first, NONE);
    assert_eq!(
        (has_tab(&mut studio), tab(&mut studio)),
        (true, Tab::Cursor)
    );

    show(&mut studio, Tab::Clip);
    let second = on_clip(&mut studio, 180);
    studio.click(second, NONE);
    assert_eq!(tab(&mut studio), Tab::Clip, "it shows the other clip");
    studio.key("escape");
    assert_eq!(
        (has_tab(&mut studio), tab(&mut studio)),
        (false, Tab::Cursor)
    );
    studio.click(second, NONE);
    assert_eq!(tab(&mut studio), Tab::Cursor);

    show(&mut studio, Tab::Clip);
    let zoom = on_zoom(&mut studio, 75);
    studio.click(zoom, NONE);
    assert_eq!(tab(&mut studio), Tab::Zoom);
    show(&mut studio, Tab::Audio);
    studio.click(first, CTRL);
    assert_eq!(selected(&mut studio).len(), 2);
    assert_eq!(tab(&mut studio), Tab::Audio, "the zoom was selected before");
    studio.end();
}

#[test]
fn a_slide_of_a_clips_speed_is_one_step_and_keeps_the_picture() {
    needs_gpu!("a_slide_of_a_clips_speed_is_one_step_and_keeps_the_picture");
    let recording = long(8);
    let mut studio = tall(&recording);
    studio.apply([split(120, 30)]);
    seek(&mut studio, 180);
    select_clips(&mut studio, &[0]);
    show(&mut studio, Tab::Clip);
    slide(&mut studio, PickedKnob::ClipSpeed, &[0.2, 0.9, 0.05, 0.4]);
    let [first, second] = speeds(&mut studio)[..] else {
        panic!("two clips");
    };
    assert!((330..=340).contains(&first), "{first}");
    assert_eq!(second, 100);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Change Speed"));
    let shorter = 120. * 100. / f64::from(first);
    let expected = shorter.round() as i64 + 60;
    let at = frame(&mut studio);
    assert!((at - expected).abs() <= 1, "{at} is not {expected}");
    assert_eq!(undo_steps(&mut studio), 2);
    studio.key("ctrl-z");
    assert_eq!(speeds(&mut studio), [100, 100]);
    studio.end();
}

#[test]
fn several_selected_clips_of_different_speeds_get_one_speed() {
    needs_gpu!("several_selected_clips_of_different_speeds_get_one_speed");
    let recording = long(8);
    recording.keep_cursor_apart();
    let mut studio = tall(&recording);
    studio.apply([split(60, 30), split(120, 30)]);
    let faster = at_speed(&mut studio, 1, 200);
    studio.apply([faster]);
    select_clips(&mut studio, &[0, 1]);
    show(&mut studio, Tab::Clip);
    assert_eq!(words(&mut studio, PickedKnob::ClipSpeed), "Mixed");
    let steps = undo_steps(&mut studio);
    press(&mut studio, MUTE + 1);
    let sped: Vec<SpedAudio> = clips(&mut studio).iter().map(|c| c.sped_audio).collect();
    let (keep, mute) = (SpedAudio::KeepPitch, SpedAudio::Mute);
    assert_eq!(sped, [keep, mute, keep], "only the one that is sped up");
    press(&mut studio, MUTE + 2);
    let hidden: Vec<bool> = clips(&mut studio).iter().map(|c| c.hide_cursor).collect();
    assert_eq!(hidden, [true, true, false]);

    slide(&mut studio, PickedKnob::ClipSpeed, &[0.1, 0.2]);
    let now = speeds(&mut studio);
    assert_eq!((now[0], now[2]), (now[1], 100), "{now:?}");
    assert_ne!(words(&mut studio, PickedKnob::ClipSpeed), "Mixed");
    assert_eq!(undo_steps(&mut studio), steps + 3);
    press(&mut studio, MUTE + 3);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Delete 2 Clips"));
    assert_eq!(clips(&mut studio).len(), 1);
    assert_eq!(tab(&mut studio), Tab::Background);
    studio.end();
}

#[test]
fn a_slide_to_a_speed_that_is_too_fast_for_a_clip_stops_and_stays_one_step() {
    needs_gpu!("a_slide_to_a_speed_that_is_too_fast_for_a_clip_stops_and_stays_one_step");
    let recording = long(8);
    let mut studio = tall(&recording);
    studio.apply([split(6, 30)]);
    select_clips(&mut studio, &[0, 1]);
    show(&mut studio, Tab::Clip);
    let steps = undo_steps(&mut studio);
    slide(&mut studio, PickedKnob::ClipSpeed, &[0.15, 1.]);
    let stopped = speeds(&mut studio);
    assert!(stopped[0] < 200 && stopped[0] == stopped[1], "{stopped:?}");
    let shown = words(&mut studio, PickedKnob::ClipSpeed);
    assert!(shown.starts_with("1."), "{shown} is not the clip's");
    let why = refused(&mut studio).unwrap();
    assert!(why.starts_with("Too short for this speed"), "{why}");

    slide(&mut studio, PickedKnob::ClipSpeed, &[0.15, 1., 0.17]);
    assert!(speeds(&mut studio)[0] > stopped[0]);
    assert_eq!(refused(&mut studio), None);
    assert_eq!(undo_steps(&mut studio), steps + 2, "one for each slide");
    studio.end();
}

#[test]
fn a_clips_mute_brings_back_only_what_was_heard() {
    needs_gpu!("a_clips_mute_brings_back_only_what_was_heard");
    let recording = with_two_tracks("demo.easyshot", "testsrc2=s=160x90", 8);
    let mut studio = tall(&recording);
    studio.apply([split(120, 30)]);
    mute(&mut studio, 0, 1);
    let before = clips(&mut studio);
    let steps = undo_steps(&mut studio);
    let at = on_clip(&mut studio, 60);
    studio.right_click(at);
    studio.pick("Mute");
    assert_eq!(mutes(&mut studio), [[true, true], [false, false]]);
    assert_eq!(undo_steps(&mut studio), steps + 1);
    studio.key("ctrl-z");
    assert_eq!(clips(&mut studio), before);
    studio.key("ctrl-shift-z");
    studio.right_click(at);
    studio.pick("Unmute");
    assert_eq!(clips(&mut studio), before, "the other was muted before");

    select_clips(&mut studio, &[0, 1]);
    show(&mut studio, Tab::Clip);
    press(&mut studio, MUTE);
    assert_eq!(mutes(&mut studio), [[true; 2]; 2]);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Mute 3 Sounds"));
    press(&mut studio, MUTE);
    assert_eq!(clips(&mut studio), before);
    studio.end();
}

#[test]
fn a_clip_that_is_muted_by_its_speed_is_heard_again_as_it_was() {
    needs_gpu!("a_clip_that_is_muted_by_its_speed_is_heard_again_as_it_was");
    let recording = with_two_tracks("demo.easyshot", "testsrc2=s=160x90", 4);
    let mut studio = tall(&recording);
    mute(&mut studio, 0, 0);
    let faster = at_speed(&mut studio, 0, 200);
    studio.apply([faster]);
    let before = clips(&mut studio);
    select_clips(&mut studio, &[0]);
    show(&mut studio, Tab::Clip);
    press(&mut studio, MUTE + 1);
    assert_eq!(clips(&mut studio)[0].sped_audio, SpedAudio::Mute);
    press(&mut studio, MUTE);
    assert_eq!(clips(&mut studio), before);
    studio.end();
}

#[test]
fn a_clip_without_sound_cannot_be_muted() {
    needs_gpu!("a_clip_without_sound_cannot_be_muted");
    let recording = long(4);
    let mut studio = tall(&recording);
    let sound = tied(&mut studio, 0);
    select(&mut studio, &[sound]);
    studio.key("delete");
    let before = document(&mut studio);
    let at = on_clip(&mut studio, 60);
    studio.right_click(at);
    let rows = studio.timeline(|t, _| t.menu_choices().to_vec());
    assert!(rows.contains(&("Mute".into(), false)), "{rows:?}");
    studio.key("escape");
    show(&mut studio, Tab::Clip);
    press(&mut studio, MUTE);
    let after = document(&mut studio);
    assert_eq!(after.clips[0].sounds, before.clips[0].sounds);
    studio.end();
}

#[test]
fn a_clip_is_duplicated_and_deleted_from_the_panel() {
    needs_gpu!("a_clip_is_duplicated_and_deleted_from_the_panel");
    let recording = long(8);
    recording.keep_cursor_apart();
    let mut studio = tall(&recording);
    studio.apply([split(120, 30), zoom_over(150..180)]);
    select_clips(&mut studio, &[0]);
    show(&mut studio, Tab::Clip);
    press(&mut studio, MUTE + 2);
    let now = ids(&mut studio);
    assert_eq!(now.len(), 3);
    assert_eq!(selected(&mut studio), [Item::Clip(now[1])], "the new one");
    assert_eq!(tab(&mut studio), Tab::Clip);
    let zoom = Item::Zoom(document(&mut studio).zoom.cues[0].id);
    select(&mut studio, &[Item::Clip(now[1]), zoom]);
    show(&mut studio, Tab::Clip);
    press(&mut studio, MUTE + 3);
    assert_eq!(ids(&mut studio), [now[0], now[2]]);
    assert_eq!(document(&mut studio).zoom.cues.len(), 1, "not the zoom");
    assert_eq!(last_step(&mut studio).as_deref(), Some("Delete Clip"));
    studio.end();
}

#[test]
fn a_clip_of_a_read_only_video_can_be_looked_at_but_not_changed() {
    needs_gpu!("a_clip_of_a_read_only_video_can_be_looked_at_but_not_changed");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(120, 30)]);
    studio.key("ctrl-s");
    studio.end();
    let agent = recording.agent();
    let mut studio = tall(&recording);
    let before = document(&mut studio);
    let at = on_clip(&mut studio, 60);
    studio.right_click(at);
    studio.pick("Settings");
    assert_eq!(tab(&mut studio), Tab::Clip);
    let is_off = studio.inspector(|i, _, cx| {
        let slider = i.picked_slider(PickedKnob::ClipSpeed).read(cx);
        slider.is_disabled()
    });
    assert!(is_off);
    slide(&mut studio, PickedKnob::ClipSpeed, &[0.2, 0.5]);
    for stop in 1..8 {
        press(&mut studio, stop);
    }
    assert_eq!(document(&mut studio), before);
    drop(agent);
    studio.end();
}
