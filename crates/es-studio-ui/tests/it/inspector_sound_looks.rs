use crate::inspector::answer_with;
use crate::inspector_looks::{MODES, open, scroll_down, take};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_model::studio::{FrameRate, SourceKind, Ticks};
use es_studio::ops::{
    AudioSet, ClipAdd, DenoiseSet, LoudnessSet, OffsetChange, SourceAdd, SourceOffset, Span,
    ZoomAdd,
};
use es_studio_ui::inspector::{Knob, Tab, Wanted};
use gpui::{Focusable, point};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const VIDEO: &str = "gradients=s=1280x720:r=30:d=12:speed=0.02:nb_colors=5:seed=3";
const SPEECH: &str =
    "aevalsrc='0.7*sin(2*PI*190*t)*pow(abs(sin(2*PI*0.21*t)*sin(2*PI*1.7*t+sin(t))),1.5)':d=12";
const SYSTEM: &str = "aevalsrc='0.35*sin(2*PI*330*t)*(0.6+0.4*sin(2*PI*2*t))':d=12";

fn silent() -> Recording {
    Recording::made_of(
        "Recording 2026-02-03 of the settings window.easyshotrec",
        &["-f", "lavfi", "-i", VIDEO, "-g", "30"],
    )
}

fn with_two_sounds() -> Recording {
    let inputs = [VIDEO, SPEECH, SYSTEM].map(|input| ["-f", "lavfi", "-i", input]);
    let maps = ["-map", "0:v", "-map", "1:a", "-map", "2:a", "-g", "30"];
    let recording = Recording::made_of(
        "Recording 2026-02-03 of the settings window.easyshotrec",
        &[&inputs.concat()[..], &maps].concat(),
    );
    recording.set_tracks(&["mic", "system"]);
    recording
}

fn ffmpeg(args: &[&str], out: &Path) {
    let mut command = Command::new("ffmpeg");
    let made = command
        .args(["-v", "error", "-nostdin"])
        .args(args)
        .arg(out);
    assert!(made.status().unwrap().success());
}

fn add_talk(recording: &Recording, studio: &mut Studio) {
    let name = "Talk at the spring conference in the large hall, second day.mp4";
    let picture = ["-f", "lavfi", "-i", "testsrc=s=1280x720:r=30:d=6"];
    let sound = ["-f", "lavfi", "-i", "sine=d=6:f=400"];
    let format = ["-g", "30", "-pix_fmt", "yuv420p"];
    ffmpeg(
        &[&picture[..], &sound, &format].concat(),
        &recording.dir.join(name),
    );
    let talk = SourceAdd {
        kind: SourceKind::Imported,
        path: name.into(),
        camera_path: None,
        duration: Ticks::from_millis(6000),
        width: 1280,
        height: 720,
        rotation: 0,
        fps: FrameRate::FPS_30,
        sound_tracks: vec![None],
        r#as: None,
    };
    studio.apply([talk.into()]);
    let id = studio.session(|s, _| s.document().unwrap().sources[1].id);
    let part = ClipAdd {
        range: Span {
            source: id.into(),
            start: Ticks::ZERO,
            end: Ticks::from_millis(5000),
        },
        index: None,
        r#as: None,
    };
    studio.apply([part.into()]);
}

fn show(studio: &mut Studio, tab: Tab) {
    studio.inspector(|i, _, cx| {
        i.show(Tab::Background, cx);
        i.show(tab, cx);
    });
}

fn choose_music(studio: &mut Studio, path: &Path) {
    answer_with(studio, path);
    studio.inspector(|i, _, cx| i.choose(Wanted::Music, cx));
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(200));
        studio.pass(Duration::from_secs(1));
    }
}

fn song(recording: &Recording) -> PathBuf {
    let song = recording
        .dir
        .with_file_name("Quiet mornings, piano and strings.flac");
    ffmpeg(&["-f", "lavfi", "-i", "sine=d=3"], &song);
    song
}

#[test]
#[ignore = "makes pictures to look at"]
fn inspector_zoom_pictures() {
    if gpu("inspector_zoom_pictures").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = silent().with_input();
        recording.click(6.5);
        let mut studio = open(&recording, mode, 1440., 900.);
        show(&mut studio, Tab::Zoom);
        take(&mut studio, &format!("zoom-1-none-yet-{name}"));
        studio.inspector(|i, _, cx| i.zoom_at_clicks(cx));
        studio.pass(Duration::from_secs(1));
        studio.inspector(|i, _, cx| i.go_to_next_zoom(cx));
        for _ in 0..40 {
            studio.key("right");
        }
        take(&mut studio, &format!("zoom-2-two-zooms-{name}"));
        studio.inspector(|i, window, cx| {
            window.focus(&i.slider(Knob::ZoomAmount).focus_handle(cx), cx);
        });
        for _ in 0..4 {
            studio.key("right");
        }
        studio.key("tab");
        studio.key("tab");
        scroll_down(&mut studio);
        take(
            &mut studio,
            &format!("zoom-3-scrolled-apply-focused-{name}"),
        );
        studio.end();

        let recording = silent();
        recording.keep_cursor_apart();
        let mut studio = open(&recording, mode, 1100., 720.);
        show(&mut studio, Tab::Zoom);
        take(&mut studio, &format!("zoom-4-disabled-smallest-{name}"));
        let source = studio.session(|s, _| s.document().unwrap().sources[0].id);
        let range = Span {
            source: source.into(),
            start: Ticks::from_millis(2000),
            end: Ticks::from_millis(5000),
        };
        let by_hand = ZoomAdd {
            range,
            scale: None,
            focus: None,
            ease: None,
            r#as: None,
        };
        studio.apply([by_hand.into()]);
        take(&mut studio, &format!("zoom-5-disabled-with-a-zoom-{name}"));
        studio.end();

        let recording = silent().with_input();
        std::fs::remove_file(recording.dir.join("clicks.jsonl")).unwrap();
        let mut studio = open(&recording, mode, 1100., 720.);
        show(&mut studio, Tab::Zoom);
        take(&mut studio, &format!("zoom-6-no-clicks-smallest-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn inspector_audio_pictures() {
    if gpu("inspector_audio_pictures").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = with_two_sounds();
        let mut studio = open(&recording, mode, 1440., 900.);
        show(&mut studio, Tab::Audio);
        take(&mut studio, &format!("audio-1-top-{name}"));
        scroll_down(&mut studio);
        take(&mut studio, &format!("audio-2-scrolled-{name}"));

        choose_music(&mut studio, &song(&recording));
        let source = studio.session(|s, _| s.document().unwrap().sources[0].id);
        let offset = SourceOffset {
            id: source.into(),
            offsets: OffsetChange {
                mic: Some(Ticks::from_millis(-350)),
                system: Some(Ticks::from_millis(1200)),
                ..OffsetChange::default()
            },
        };
        let loudness = LoudnessSet {
            enabled: Some(true),
            ..LoudnessSet::default()
        };
        let clean = DenoiseSet { enabled: true };
        studio.apply([offset.into(), loudness.into(), clean.into()]);
        scroll_down(&mut studio);
        take(&mut studio, &format!("audio-3-music-scrolled-{name}"));
        let notes = recording.dir.with_file_name("Notes about the video.txt");
        std::fs::write(&notes, "words").unwrap();
        choose_music(&mut studio, &notes);
        scroll_down(&mut studio);
        take(&mut studio, &format!("audio-4-refused-{name}"));

        add_talk(&recording, &mut studio);
        let quiet = AudioSet {
            source: source.into(),
            audio_index: 1,
            volume: None,
            mute: Some(true),
        };
        studio.apply([quiet.into()]);
        studio.wait_for_lanes();
        show(&mut studio, Tab::Audio);
        take(&mut studio, &format!("audio-5-two-sources-{name}"));
        studio.end();

        let mut studio = open(&recording, mode, 1100., 720.);
        show(&mut studio, Tab::Audio);
        let track = studio.inspector(|i, _, cx| i.offset_slider(0).unwrap().read(cx).track());
        let at = |along: f32| point(track.left() + track.size.width * along, track.center().y);
        studio.press(at(0.5));
        studio.move_to(at(0.7), true);
        take(&mut studio, &format!("audio-6-dragging-smallest-{name}"));
        studio.release(at(0.7));
        studio.end();

        let recording = silent();
        let mut studio = open(&recording, mode, 1100., 720.);
        show(&mut studio, Tab::Audio);
        take(&mut studio, &format!("audio-7-no-sound-smallest-{name}"));
        choose_music(&mut studio, &song(&recording));
        scroll_down(&mut studio);
        take(&mut studio, &format!("audio-8-only-music-{name}"));
        studio.end();

        let recording = with_two_sounds();
        let agent = recording.agent();
        let mut studio = open(&recording, mode, 1100., 720.);
        show(&mut studio, Tab::Audio);
        take(&mut studio, &format!("audio-9-read-only-{name}"));
        studio.end();
        drop(agent);
    }
}
