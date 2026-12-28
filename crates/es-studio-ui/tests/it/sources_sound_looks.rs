use crate::recording::Recording;
use crate::sources::{beside, ffmpeg};
use crate::sources_looks::{MODES, open, recording, talk};
use crate::studio::{Studio, gpu};
use crate::timeline::{CTRL, NONE, seek, split};
use crate::timeline_sounds::{free, on_sound, tied};
use es_model::studio::{Speed, Ticks};
use es_studio::ops::{Op, SoundSet};
use es_studio_ui::{AUTOSAVE_DELAY, Item};
use gpui::{FileDropEvent, point, px};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

pub fn wave(recording: &Recording, name: &str, seconds: f64) -> PathBuf {
    let path = beside(recording, name);
    let sound = format!("sine=f=220:d={seconds},volume='0.3+0.7*abs(sin(t*3))':eval=frame");
    ffmpeg(&["-f", "lavfi", "-i", &sound], &path);
    path
}

fn take(studio: &mut Studio, name: &str) {
    studio.wait_for_lanes();
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(40));
        studio.inspector(|_, _, cx| cx.notify());
    }
    studio.app.screenshot(&format!("sounds-{name}"));
}

pub fn away(studio: &mut Studio) {
    studio.move_to(point(px(700.), px(300.)), false);
}

fn set(studio: &mut Studio, piece: usize, change: impl Fn(&mut SoundSet)) {
    let Item::FreeSound(id) = free(studio, piece) else {
        return;
    };
    let mut set = SoundSet::new(id);
    change(&mut set);
    studio.apply([Op::from(set)]);
}

fn add_menu(studio: &mut Studio) {
    studio.update(|this, window, cx| {
        let timeline = this.timeline().clone();
        timeline.update(cx, |t, cx| t.open_add_menu(window, cx));
    });
}

fn add(studio: &mut Studio, files: &[PathBuf]) {
    studio.answer_with(files);
    studio.sources(|s, cx| s.choose_sounds(cx));
    studio.until_added();
}

#[test]
#[ignore = "makes pictures to look at"]
fn adding_and_changing_sounds() {
    if gpu("adding_and_changing_sounds").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let long = "Applause at the end of the talk in the big hall, second take.wav";
        let files = [
            wave(&recording, "Door bell.wav", 3.),
            wave(&recording, long, 6.),
            wave(&recording, "Rain.wav", 4.),
        ];
        let outro = talk(&recording, "outro.webm", 5, 6);
        let notes = beside(&recording, "notes.txt");
        fs::write(&notes, "nothing").unwrap();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.apply([split(300, 30)]);
        seek(&mut studio, 90);
        add_menu(&mut studio);
        studio.key("down");
        take(&mut studio, &format!("1-add-menu-{name}"));
        studio.key("right");
        take(&mut studio, &format!("2-add-menu-video-{name}"));
        studio.key("escape");
        studio.key("escape");
        add(&mut studio, &files);
        away(&mut studio);
        take(&mut studio, &format!("3-three-added-{name}"));

        let item = free(&mut studio, 1);
        set(&mut studio, 1, |set| {
            set.fade_in = Ticks::from_seconds(1.5);
            set.fade_out = Ticks::from_seconds(2.5);
        });
        let at = on_sound(&mut studio, item, 270);
        studio.click(at, NONE);
        away(&mut studio);
        take(&mut studio, &format!("4-one-with-fades-{name}"));
        studio.right_click(at);
        for _ in 0..5 {
            studio.key("down");
        }
        take(&mut studio, &format!("5-menu-{name}"));
        studio.key("escape");

        let own = tied(&mut studio, 0);
        let on_own = on_sound(&mut studio, own, 200);
        studio.click(on_own, NONE);
        away(&mut studio);
        take(&mut studio, &format!("6-tied-{name}"));
        set(&mut studio, 0, |set| {
            set.mute = Some(true);
            set.speed_percent = Speed::from_percent(150).ok();
        });
        let bell = free(&mut studio, 0);
        let on_bell = on_sound(&mut studio, bell, 110);
        for (at, keys) in [(on_own, NONE), (at, CTRL), (on_bell, CTRL)] {
            studio.click(at, keys);
        }
        away(&mut studio);
        take(&mut studio, &format!("7-several-mixed-{name}"));

        add(&mut studio, &[notes, beside(&recording, "gone.wav")]);
        take(&mut studio, &format!("8-refused-{name}"));
        studio.sources(|s, cx| s.forget_refused(cx));
        let over = studio.timeline(|t, _| t.clip_place(400));
        studio.hold_files(over, std::slice::from_ref(&files[0]));
        take(&mut studio, &format!("9-drop-on-the-timeline-{name}"));
        let picture = studio.over_the_picture();
        studio.files(FileDropEvent::Pending { position: picture });
        take(&mut studio, &format!("10-drop-on-the-picture-{name}"));
        studio.files(FileDropEvent::Exited);
        studio.hold_files(over, &[files[0].clone(), outro]);
        take(&mut studio, &format!("11-drop-a-mix-{name}"));
        studio.files(FileDropEvent::Exited);
        studio.pass(AUTOSAVE_DELAY);
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn lost_sounds_and_the_smallest_window() {
    if gpu("lost_sounds_and_the_smallest_window").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let bell = wave(&recording, "Door bell.wav", 5.);
        let click = wave(&recording, "Click.wav", 0.3);
        let mut studio = open(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        seek(&mut studio, 60);
        add(&mut studio, &[bell.clone(), click.clone()]);
        let item = free(&mut studio, 0);
        studio.session(|s, cx| s.select([item], cx));
        take(&mut studio, &format!("12-smallest-{name}"));
        studio.pass(AUTOSAVE_DELAY);
        studio.app.until("a save", |_| {
            recording
                .on_disk()
                .is_some_and(|doc| doc.audio.pieces.len() == 2)
        });
        studio.end();
        for file in [bell, click] {
            fs::remove_file(file).unwrap();
        }
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.until_sources("two missing", |s, _| s.missing().len() == 2);
        take(&mut studio, &format!("13-lost-{name}"));
        studio.end();
    }
}
