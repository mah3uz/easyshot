use crate::recording::Recording;
use crate::studio::{Studio, gpu, marker_at};
use es_media::Encoder;
use es_model::studio::{ExportFormat, FrameRate};
use es_studio_ui::Export;
use es_ui::motion::set_reduce_motion;
use es_ui::tokens::ThemeMode;
use std::fs;
use std::time::{Duration, Instant};

const MODES: [(&str, ThemeMode); 2] = [("dark", ThemeMode::Dark), ("light", ThemeMode::Light)];
const MOTION: Duration = Duration::from_secs(1);

fn recording() -> Recording {
    let video = "gradients=s=1280x720:r=30:d=40:speed=0.02:nb_colors=5:seed=3";
    let sound = "sine=d=40";
    Recording::made_of(
        "Recording 2026-02-03 at 14.23.07 of the settings window.easyshotrec",
        &["-f", "lavfi", "-i", video, "-f", "lavfi", "-i", sound],
    )
}

fn open(recording: &Recording, mode: ThemeMode, width: f32, height: f32) -> Studio {
    let mut studio = Studio::start(recording, mode, width, height);
    studio.app.cx.update(|cx| set_reduce_motion(true, cx));
    studio.wait_for_picture();
    studio.wait_for_lanes();
    let all = [
        Encoder::NvencH264,
        Encoder::X264,
        Encoder::SvtAv1,
        Encoder::Vp9,
    ];
    studio.export(|e, _, cx| e.set_encoders(all.to_vec(), cx));
    studio
}

fn choose(studio: &mut Studio, format: ExportFormat, fps: FrameRate) {
    studio.export(|e, _, cx| {
        let mut settings = e.settings(cx).unwrap();
        (settings.format, settings.fps) = (format, fps);
        e.set(settings, cx);
    });
    studio.pass(MOTION);
}

fn until(studio: &mut Studio, what: &str, done: impl Fn(&Export) -> bool) {
    let window = studio.window.clone();
    studio
        .app
        .until(what, |cx| done(window.read(cx).export().read(cx)));
    studio.pass(MOTION);
}

/// Longer than the window test's own patience.
fn finish(studio: &mut Studio) {
    let start = Instant::now();
    while studio.export(|e, _, _| e.now().is_some()) {
        assert!(start.elapsed() < Duration::from_secs(90), "still exporting");
        std::thread::sleep(Duration::from_millis(20));
    }
    studio.pass(MOTION);
}

#[test]
#[ignore = "makes pictures to look at"]
fn choosing() {
    if gpu("choosing").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.app.screenshot(&format!("0-button-{name}"));
        studio.apply([marker_at(12., "A part")]);
        studio.key("ctrl-e");
        studio.pass(MOTION);
        studio.app.screenshot(&format!("1-mp4-{name}"));
        choose(&mut studio, ExportFormat::Gif, FrameRate::FPS_30);
        studio.app.screenshot(&format!("2-gif-{name}"));
        choose(&mut studio, ExportFormat::WebmVp9, FrameRate::FPS_60);
        studio.app.screenshot(&format!("3-webm-{name}"));
        studio.export(|e, _, cx| e.set_encoders(vec![Encoder::Vp9], cx));
        let odd = FrameRate::new(24_000, 1001).unwrap();
        choose(&mut studio, ExportFormat::WebmVp9, odd);
        for _ in 0..2 {
            studio.key("tab");
        }
        studio
            .app
            .screenshot(&format!("4-missing-and-focus-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn running_and_ended() {
    if gpu("running_and_ended").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = open(&recording, mode, 1440., 900.);
        for second in [0., 12., 25.] {
            studio.apply([marker_at(second, "A part")]);
        }
        studio.key("ctrl-e");
        choose(&mut studio, ExportFormat::Mp4, FrameRate::FPS_60);
        studio.key("enter");
        until(&mut studio, "a part", |e| {
            e.now().is_none_or(|now| now.whole > 0.4)
        });
        studio.app.screenshot(&format!("5-exporting-{name}"));
        studio.update(|this, _, cx| this.request_close(cx).detach());
        studio.pass(MOTION);
        studio.app.screenshot(&format!("6-closing-{name}"));
        studio.key("escape");
        finish(&mut studio);
        studio.app.screenshot(&format!("7-finished-{name}"));
        studio.export(|e, window, cx| e.choose_again(window, cx));
        choose(&mut studio, ExportFormat::Gif, FrameRate::FPS_30);
        studio.key("enter");
        finish(&mut studio);
        studio.app.screenshot(&format!("8-finished-gif-{name}"));
        studio.export(|e, window, cx| e.choose_again(window, cx));

        let videos = recording.paths().videos_dir();
        fs::remove_dir_all(&videos).unwrap();
        fs::write(&videos, "not a folder").unwrap();
        studio.key("enter");
        finish(&mut studio);
        studio.app.screenshot(&format!("9-failed-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn shared() {
    if gpu("shared").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = open(&recording, mode, 1440., 900.);
        crate::export::sharing(&mut studio);
        studio.key("ctrl-e");
        choose(&mut studio, ExportFormat::Mp4, FrameRate::FPS_60);
        studio.key("enter");
        finish(&mut studio);
        studio.app.screenshot(&format!("13-share-button-{name}"));
        studio.export(|e, _, cx| e.share(cx));
        studio.pass(MOTION);
        studio.app.screenshot(&format!("14-share-popover-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn smallest() {
    if gpu("smallest").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = open(&recording, mode, 1100., 720.);
        studio.apply([marker_at(12., "A part")]);
        studio.key("ctrl-e");
        choose(&mut studio, ExportFormat::WebmAv1, FrameRate::FPS_60);
        studio.app.screenshot(&format!("10-smallest-{name}"));
        choose(&mut studio, ExportFormat::Mp4, FrameRate::FPS_60);
        studio.key("enter");
        until(&mut studio, "a part", |e| {
            e.now().is_none_or(|now| now.whole > 0.4)
        });
        studio
            .app
            .screenshot(&format!("11-smallest-exporting-{name}"));
        studio.export(|e, _, cx| e.cancel(cx));
        studio
            .app
            .screenshot(&format!("12-smallest-stopping-{name}"));
        finish(&mut studio);
        studio.end();
    }
}
