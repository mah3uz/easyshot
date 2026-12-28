use crate::recording::Recording;
use crate::sources::{beside, ffmpeg};
use crate::studio::{Studio, gpu};
use es_model::BackgroundStyle;
use es_studio::ops::{Op, StyleSet};
use es_studio_ui::timeline::Spot;
use es_studio_ui::window::Fix;
use es_ui::motion::set_reduce_motion;
use es_ui::tokens::ThemeMode;
use gpui::{FileDropEvent, point, px};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

pub const MODES: [(&str, ThemeMode); 2] = [("dark", ThemeMode::Dark), ("light", ThemeMode::Light)];

pub fn recording() -> Recording {
    let video = "gradients=s=1280x720:r=30:d=20:speed=0.02:nb_colors=5:seed=3";
    let sound = "aevalsrc='0.6*sin(2*PI*190*t)*pow(abs(sin(2*PI*0.3*t)),1.5)':d=20";
    let inputs = ["-f", "lavfi", "-i", video, "-f", "lavfi", "-i", sound];
    let recording = Recording::made_of("Settings window.easyshotrec", &inputs);
    recording.set_tracks(&["mic"]);
    recording
}

pub fn talk(recording: &Recording, name: &str, seed: u32, seconds: u32) -> PathBuf {
    let path = beside(recording, name);
    let picture = format!("gradients=s=1280x720:r=30:d={seconds}:speed=0.03:seed={seed}");
    let sound = format!("sine=d={seconds}:f=400");
    let inputs = ["-f", "lavfi", "-i", &picture, "-f", "lavfi", "-i", &sound];
    ffmpeg(&[&inputs[..], &["-pix_fmt", "yuv420p"]].concat(), &path);
    path
}

pub fn open(recording: &Recording, mode: ThemeMode, width: f32, height: f32) -> Studio {
    let mut studio = Studio::start(recording, mode, width, height);
    studio.app.cx.update(|cx| set_reduce_motion(true, cx));
    studio
}

fn take(studio: &mut Studio, name: &str) {
    std::thread::sleep(Duration::from_millis(500));
    studio.pass(Duration::from_secs(1));
    studio.app.screenshot(&format!("sources-{name}"));
}

fn add(studio: &mut Studio, files: &[PathBuf]) {
    let files = files.to_vec();
    studio.sources(|s, cx| s.add(files, Spot::End, cx));
    studio.until_added();
}

#[test]
#[ignore = "makes pictures to look at"]
fn adding_videos() {
    if gpu("adding_videos").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let talk_file = talk(&recording, "Talk at the spring conference.mp4", 9, 8);
        let outro = talk(&recording, "outro.webm", 5, 6);
        let long = "Recording 2026-02-03 at 14.23.07 of the whole settings window with sound.mp4";
        let long = talk(&recording, long, 7, 4);
        let notes = beside(&recording, "notes.txt");
        fs::write(&notes, "nothing").unwrap();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.wait_for_lanes();
        let at = studio.timeline(|t, _| t.place(240));
        studio.click(at, Default::default());
        studio.wait_for_picture();
        let button = studio.timeline(|t, _| t.place(0)) - point(px(80.), px(-8.));
        studio.click(button, Default::default());
        take(&mut studio, &format!("1-menu-{name}"));
        studio.key("escape");

        let files = vec![long.clone(), talk_file.clone(), outro.clone()];
        // A settled app has read the files already, so this picture is taken before it settles.
        let (handle, window) = (studio.app.window.into(), studio.window.clone());
        let adding = studio.app.cx.update(|cx| {
            let sources = window.read(cx).sources().clone();
            sources.update(cx, |s, cx| s.add(files, Spot::End, cx));
            sources.read(cx).adding().is_some()
        });
        assert!(adding);
        let picture = studio.app.cx.capture_screenshot(handle).unwrap();
        let folder = "../../target/screenshots/sources-2-adding";
        picture.save(format!("{folder}-{name}.png")).unwrap();
        studio.until_added();
        studio.wait_for_picture();
        studio.wait_for_lanes();
        take(&mut studio, &format!("3-added-{name}"));

        let over = studio.timeline(|t, _| t.clip_place(690));
        studio.hold_files(over, std::slice::from_ref(&outro));
        take(&mut studio, &format!("4-drop-timeline-{name}"));
        let picture = studio.over_the_picture();
        studio.files(FileDropEvent::Pending { position: picture });
        take(&mut studio, &format!("5-drop-picture-{name}"));
        studio.files(FileDropEvent::Exited);

        add(&mut studio, &[notes, beside(&recording, "gone.mov")]);
        take(&mut studio, &format!("6-refused-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn missing_files() {
    if gpu("missing_files").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let talk_file = talk(&recording, "Talk at the spring conference.mp4", 9, 8);
        let outro = talk(&recording, "outro.webm", 5, 1);
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        add(&mut studio, &[talk_file.clone(), outro.clone()]);
        let path = beside(&recording, "A photo of the beach at noon.png");
        studio.apply([Op::from(StyleSet {
            background: Some(BackgroundStyle::Wallpaper { path }),
            ..StyleSet::default()
        })]);
        studio.until_sources("the wallpaper", |s, _| s.missing().len() == 1);
        take(&mut studio, &format!("7-missing-wallpaper-{name}"));
        studio.end();

        fs::remove_file(&talk_file).unwrap();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.until_sources("two missing", |s, _| s.missing().len() == 2);
        let at = studio.timeline(|t, _| t.place(700));
        studio.click(at, Default::default());
        take(&mut studio, &format!("8-missing-clip-{name}"));
        studio.end();

        let mut studio = open(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        studio.until_sources("two missing", |s, _| s.missing().len() == 2);
        studio.answer_with(std::slice::from_ref(&outro));
        studio.update(|this, _, cx| this.fix(Fix::FindFile, cx));
        studio.until_sources("a refusal", |s, _| s.misfit().is_some());
        take(&mut studio, &format!("9-misfit-smallest-{name}"));
        studio.end();

        fs::remove_file(recording.dir.join("screen.mkv")).unwrap();
        let mut studio = open(&recording, mode, 1100., 720.);
        studio.until_sources("the lost movie", |s, _| s.missing().len() == 1);
        take(&mut studio, &format!("10-own-movie-lost-{name}"));
        studio.end();
    }
}
