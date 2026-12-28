use crate::inspector::{drag, is_disabled, last_step, tall, undo_steps, value};
use crate::inspector_zoom::first_control;
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_model::studio::{Audio, FrameRate, Offsets, SourceKind, Ticks};
use es_studio::ops::{AudioSet, ClipAdd, LoudnessSet, OffsetChange, SourceAdd, SourceOffset, Span};
use es_studio_ui::State;
use es_studio_ui::inspector::{Inspector, Knob, Tab};
use es_studio_ui::playback::{Playback, SOUND_DELAY, SoundState};
use es_ui::components::InspectorSlider;
use gpui::{Entity, Pixels, Point, point};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const MIC: usize = 0;
const SYSTEM: usize = 1;

fn two_sounds(seconds: u32) -> Recording {
    let video = format!("testsrc2=s=320x180:r=30:d={seconds}");
    let (mic, system) = (
        format!("sine=f=300:d={seconds}"),
        format!("sine=f=700:d={seconds}"),
    );
    let inputs = [&video, &mic, &system].map(|input| ["-f", "lavfi", "-i", input.as_str()]);
    let maps = ["-map", "0:v", "-map", "1:a", "-map", "2:a"];
    let recording = Recording::made_of("demo.easyshot", &[&inputs.concat()[..], &maps].concat());
    recording.set_tracks(&["mic", "system"]);
    recording
}

fn audio(studio: &mut Studio) -> Audio {
    studio.session(|s, _| s.document().unwrap().audio.clone())
}

fn offsets(studio: &mut Studio) -> Offsets {
    studio.session(|s, _| s.document().unwrap().sources[0].offsets)
}

fn show(studio: &mut Studio) {
    studio.inspector(|i, _, cx| i.show(Tab::Audio, cx));
}

type Pick = fn(&Inspector) -> Entity<InspectorSlider>;

fn along(studio: &mut Studio, pick: Pick, along: f32) -> Point<Pixels> {
    let track = studio.inspector(|i, _, cx| pick(i).read(cx).track());
    point(track.left() + track.size.width * along, track.center().y)
}

fn slide(studio: &mut Studio, pick: Pick, stops: &[f32]) {
    let from = along(studio, pick, stops[0]);
    studio.press(from);
    for stop in stops {
        let to = along(studio, pick, *stop);
        studio.move_to(to, true);
    }
    let to = along(studio, pick, *stops.last().unwrap());
    studio.release(to);
}

fn shown(studio: &mut Studio, pick: Pick) -> f64 {
    studio.inspector(|i, _, cx| pick(i).read(cx).value())
}

const SOUNDS: [(Pick, &str); 4] = [
    (|i| i.volume_slider(MIC).unwrap().clone(), "Change Volume"),
    (|i| i.offset_slider(MIC).unwrap().clone(), "Move Sound"),
    (
        |i| i.volume_slider(SYSTEM).unwrap().clone(),
        "Change Volume",
    ),
    (|i| i.offset_slider(SYSTEM).unwrap().clone(), "Move Sound"),
];

#[test]
fn a_drag_of_any_sound_slider_is_one_named_step() {
    needs_gpu!("a_drag_of_any_sound_slider_is_one_named_step");
    let recording = two_sounds(2);
    let mut studio = tall(&recording);
    show(&mut studio);
    let of = |studio: &mut Studio| (audio(studio), offsets(studio));
    for (pick, step) in SOUNDS {
        let (before, was) = (of(&mut studio), shown(&mut studio, pick));
        slide(&mut studio, pick, &[0.3, 0.9, 0.7]);
        assert_ne!(of(&mut studio), before);
        assert_eq!(last_step(&mut studio).as_deref(), Some(step));
        assert_eq!(undo_steps(&mut studio), 1);
        studio.key("ctrl-z");
        assert_eq!(of(&mut studio), before);
        assert_eq!(shown(&mut studio, pick), was);
    }

    slide(&mut studio, SOUNDS[1].0, &[0.4, 0.8]);
    let moved = offsets(&mut studio);
    assert!(moved.mic > Ticks::ZERO && moved.system == Ticks::ZERO);
    assert_eq!(moved.mic.0 % Ticks::from_millis(10).0, 0, "{moved:?}");

    first_control(&mut studio, Tab::Audio);
    assert!(is_disabled(&mut studio, Knob::Loudness));
    studio.apply([LoudnessSet {
        enabled: Some(true),
        ..LoudnessSet::default()
    }
    .into()]);
    let steps = undo_steps(&mut studio);
    let was = value(&mut studio, Knob::Loudness);
    let before = audio(&mut studio);
    drag(&mut studio, Knob::Loudness, &[0.9, 0.1, 0.3]);
    assert_ne!(audio(&mut studio), before);
    let step = last_step(&mut studio);
    assert_eq!(step.as_deref(), Some("Change Loudness Target"));
    assert_eq!(undo_steps(&mut studio), steps + 1);
    studio.key("ctrl-z");
    assert_eq!(audio(&mut studio), before);
    assert_eq!(value(&mut studio, Knob::Loudness), was);
    studio.end();
}

#[test]
fn every_sound_switch_works_with_the_keyboard_and_is_one_step() {
    needs_gpu!("every_sound_switch_works_with_the_keyboard_and_is_one_step");
    let recording = two_sounds(2);
    let mut studio = tall(&recording);
    let tab = |studio: &mut Studio, times: usize| (0..times).for_each(|_| studio.key("tab"));
    let plain = audio(&mut studio);

    first_control(&mut studio, Tab::Audio);
    studio.key("enter");
    let muted = audio(&mut studio);
    assert!(muted.tracks[MIC].mute && !muted.tracks[SYSTEM].mute);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Turn Sound Off"));
    assert!(studio.inspector(|i, _, cx| {
        i.volume_slider(MIC).unwrap().read(cx).is_disabled()
            && !i.volume_slider(SYSTEM).unwrap().read(cx).is_disabled()
    }));
    // The value beside a slider that is off is still a stop.
    tab(&mut studio, 3);
    studio.key("enter");
    assert!(audio(&mut studio).tracks[SYSTEM].mute);

    tab(&mut studio, 3);
    studio.key("enter");
    assert!(audio(&mut studio).denoise);
    tab(&mut studio, 1);
    studio.key("enter");
    assert!(audio(&mut studio).mono);
    tab(&mut studio, 1);
    studio.key("enter");
    assert!(audio(&mut studio).loudness.enabled);
    assert_eq!(undo_steps(&mut studio), 5);

    for _ in 0..5 {
        studio.key("ctrl-z");
    }
    assert_eq!(audio(&mut studio), plain);
    studio.end();
}

fn made(recording: &Recording) -> Vec<PathBuf> {
    let files = fs::read_dir(recording.dir.join("cache")).unwrap();
    let mut files: Vec<PathBuf> = files.map(|file| file.unwrap().path()).collect();
    files.retain(|file| file.extension().is_some_and(|e| e == "wav"));
    files
}

fn ready(studio: &mut Studio) -> bool {
    studio.playback(|p, _| *p.sound() == SoundState::Ready)
}

#[test]
fn a_drag_makes_the_sound_once_at_its_end_and_playing_goes_on() {
    needs_gpu!("a_drag_makes_the_sound_once_at_its_end_and_playing_goes_on");
    let recording = two_sounds(20);
    let mut studio = tall(&recording);
    show(&mut studio);
    studio.pass(SOUND_DELAY);
    assert!(ready(&mut studio));
    studio.key("space");
    studio.until("playing", Playback::is_playing);
    for (pick, _) in [SOUNDS[0], SOUNDS[1]] {
        let before = made(&recording);
        assert_eq!(before.len(), 1);
        let from = along(&mut studio, pick, 0.2);
        studio.press(from);
        for stop in [0.3, 0.6, 0.8] {
            let to = along(&mut studio, pick, stop);
            studio.move_to(to, true);
            studio.pass(SOUND_DELAY * 2);
            assert!(!ready(&mut studio), "made while the hand rests");
            assert_eq!(made(&recording), before);
        }
        let to = along(&mut studio, pick, 0.8);
        studio.release(to);
        assert!(!ready(&mut studio));
        studio.pass(SOUND_DELAY);
        assert!(ready(&mut studio));
        assert_ne!(made(&recording), before);
    }
    assert!(studio.playback(|p, _| p.is_playing()));
    studio.end();
}

#[test]
fn a_drag_that_never_ends_still_gets_its_sound() {
    needs_gpu!("a_drag_that_never_ends_still_gets_its_sound");
    let recording = two_sounds(2);
    let mut studio = tall(&recording);
    show(&mut studio);
    studio.pass(SOUND_DELAY);
    let from = along(&mut studio, SOUNDS[0].0, 0.2);
    studio.press(from);
    studio.key("ctrl-i");
    studio.pass(SOUND_DELAY);
    assert!(!ready(&mut studio));
    studio.pass(Duration::from_secs(5));
    assert!(ready(&mut studio));
    studio.end();
}

#[test]
fn sounds_changed_elsewhere_show_and_each_source_brings_its_own() {
    needs_gpu!("sounds_changed_elsewhere_show_and_each_source_brings_its_own");
    let recording = two_sounds(2);
    let mut studio = tall(&recording);
    show(&mut studio);
    let source = audio(&mut studio).tracks[MIC].source;
    let volume = AudioSet {
        source: source.into(),
        audio_index: 1,
        volume: Some(0.4),
        mute: None,
    };
    let offset = SourceOffset {
        id: source.into(),
        offsets: OffsetChange {
            mic: Some(Ticks::from_millis(-250)),
            ..OffsetChange::default()
        },
    };
    studio.apply([volume.into(), offset.into()]);
    assert_eq!(shown(&mut studio, SOUNDS[1].0), -0.25);
    assert_eq!(shown(&mut studio, SOUNDS[2].0), 0.4);

    fs::copy(
        recording.dir.join("screen.mkv"),
        recording.dir.join("talk.mkv"),
    )
    .unwrap();
    let talk = SourceAdd {
        kind: SourceKind::Imported,
        path: "talk.mkv".into(),
        camera_path: None,
        duration: Ticks::from_millis(2000),
        width: 320,
        height: 180,
        rotation: 0,
        fps: FrameRate::FPS_30,
        sound_tracks: vec![None],
        r#as: None,
    };
    studio.apply([talk.into()]);
    assert!(studio.inspector(|i, _, _| i.volume_slider(2).is_none()));
    let id = studio.session(|s, _| s.document().unwrap().sources[1].id);
    let clip = ClipAdd {
        range: Span {
            source: id.into(),
            start: Ticks::ZERO,
            end: Ticks::from_millis(1000),
        },
        index: None,
        r#as: None,
    };
    studio.apply([clip.into()]);
    studio.inspector(|i, _, _| {
        assert!(i.volume_slider(2).is_some());
        assert!(i.offset_slider(2).is_none(), "its sound is in its own file");
    });
    assert_eq!(shown(&mut studio, SOUNDS[2].0), 0.4);
    studio.end();
}

#[test]
fn a_video_an_agent_edits_shows_its_sound_and_keeps_it() {
    needs_gpu!("a_video_an_agent_edits_shows_its_sound_and_keeps_it");
    let recording = two_sounds(2);
    let agent = recording.agent();
    let mut studio = tall(&recording);
    assert!(matches!(studio.state(), State::ReadOnly(_)));
    show(&mut studio);
    let before = (audio(&mut studio), offsets(&mut studio));
    for (pick, _) in SOUNDS {
        slide(&mut studio, pick, &[0.2, 0.7]);
    }
    assert!(is_disabled(&mut studio, Knob::Loudness));
    assert_eq!((audio(&mut studio), offsets(&mut studio)), before);
    drop(agent);
    studio.end();
}
