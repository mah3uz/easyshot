use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_studio_ui::AUTOSAVE_DELAY;
use es_studio_ui::State;
use es_studio_ui::keys::Command;
use es_ui::tokens::ThemeMode;
use std::fs;
use std::path::Path;

const MODES: [(&str, ThemeMode); 2] = [("dark", ThemeMode::Dark), ("light", ThemeMode::Light)];

fn long_named() -> Recording {
    Recording::made_of(
        "Recording 2026-02-03 at 14.23.07 of the settings window.easyshotrec",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1920x1080:r=30:d=4",
            "-f",
            "lavfi",
            "-i",
            "sine=d=4",
        ],
    )
}

fn smallest(recording: &Recording, mode: ThemeMode) -> Studio {
    Studio::start(recording, mode, 1100., 720.)
}

#[test]
#[ignore = "makes pictures to look at"]
fn playing_and_paused() {
    if gpu("playing_and_paused").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = long_named();
        let mut studio = Studio::start(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.update(|this, window, cx| this.run(Command::PlayOrPause, window, cx));
        studio.until("two seconds", |p| p.frame() > 60);
        studio.app.screenshot(&format!("1-playing-{name}"));
        studio.end();

        let mut studio = smallest(&recording, mode);
        studio.wait_for_picture();
        studio.mark("Add marker");
        studio.app.screenshot(&format!("5-smallest-edited-{name}"));
        studio.key("ctrl-i");
        studio.update(|this, w, cx| this.toggle(es_studio_ui::window::Place::Timeline, w, cx));
        studio.wait_for_picture();
        studio.app.screenshot(&format!("6-panels-hidden-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn states() {
    if gpu("states").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = long_named();
        let agent = recording.agent();
        let mut studio = smallest(&recording, mode);
        studio.wait_for_picture();
        studio.app.screenshot(&format!("2-read-only-{name}"));
        studio.end();
        drop(agent);

        let mut studio = smallest(&recording, mode);
        studio.wait_for_picture();
        studio.make_conflict(&recording);
        studio.app.screenshot(&format!("3-conflict-{name}"));
        studio.update(|this, _, cx| this.request_close(cx).detach());
        studio.app.screenshot(&format!("9-close-conflict-{name}"));
        studio.update(|this, _, cx| {
            this.answer(es_studio_ui::window::Answer::CloseAnyway, cx);
        });
        studio.end();

        let recording = long_named();
        let mut studio = smallest(&recording, mode);
        studio.wait_for_picture();
        recording.allow_writing(false);
        studio.remove_every_clip();
        studio.app.screenshot(&format!("7-no-video-left-{name}"));
        studio.key("ctrl-z");
        studio.pass(AUTOSAVE_DELAY);
        studio.wait_for_picture();
        studio.app.screenshot(&format!("8-save-failed-{name}"));
        studio.update(|this, _, cx| this.request_close(cx).detach());
        studio.app.screenshot(&format!("10-close-not-saved-{name}"));
        recording.allow_writing(true);
        studio.key("escape");
        studio.end();

        let recording = long_named();
        fs::remove_file(recording.dir.join("screen.mkv")).unwrap();
        let mut studio = smallest(&recording, mode);
        assert!(matches!(studio.state(), State::Failed(_)));
        studio.app.screenshot(&format!("4-movie-missing-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn trouble_and_focus() {
    if gpu("trouble_and_focus").is_none() {
        return;
    }
    let recording = long_named();
    let mut studio = smallest(&recording, ThemeMode::Dark);
    studio.app.screenshot("11-opening-dark");
    studio.wait_for_picture();
    for _ in 0..11 {
        studio.key("tab");
    }
    studio.app.screenshot("12-keyboard-focus-dark");
    studio.end();

    let damaged = Path::new("screen.mkv");
    let recording = long_named();
    let mut studio = smallest(&recording, ThemeMode::Dark);
    studio.wait_for_picture();
    studio.mark("saved");
    studio.pass(AUTOSAVE_DELAY);
    studio.end();
    fs::write(recording.dir.join(damaged), "not a video").unwrap();
    let mut studio = smallest(&recording, ThemeMode::Dark);
    studio.until("the player's error", |p| p.shown().is_some());
    studio.app.screenshot("13-player-error-dark");
    studio.end();
}
