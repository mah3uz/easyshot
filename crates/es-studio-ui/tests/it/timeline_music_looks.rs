use crate::recording::Recording;
use crate::sources::{beside, ffmpeg};
use crate::sources_looks::{MODES, open, recording};
use crate::sources_sound_looks::{away, wave};
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, CTRL, NONE, split};
use crate::timeline_sounds::{drag, free, on_sound, tied};
use es_model::studio::{Music, Repeat, Ticks};
use es_studio::ops::{SoundSet, SoundSplit};
use es_studio_ui::{AUTOSAVE_DELAY, Item};
use gpui::point;
use std::path::PathBuf;
use std::time::Duration;

const LONG: &str = "Quiet mornings, piano and strings, live from the big hall.wav";

fn take(studio: &mut Studio, name: &str) {
    studio.wait_for_lanes();
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(40));
        studio.inspector(|_, _, cx| cx.notify());
    }
    studio.app.screenshot(&format!("music-{name}"));
}

fn song(recording: &Recording, seconds: f64) -> PathBuf {
    let path = beside(recording, LONG);
    let sound = format!("sine=f=220:d={seconds},volume='1-0.8*t/{seconds}':eval=frame");
    ffmpeg(&["-f", "lavfi", "-i", &sound], &path);
    path
}

fn add_music(studio: &mut Studio, file: PathBuf) {
    studio.answer_with(&[file]);
    studio.sources(|s, cx| s.choose_music(cx));
    studio.until_added();
    away(studio);
}

fn set(studio: &mut Studio, piece: usize, change: impl Fn(&mut SoundSet)) {
    let Item::FreeSound(id) = free(studio, piece) else {
        return;
    };
    let mut set = SoundSet::new(id);
    change(&mut set);
    studio.apply([set.into()]);
}

fn select(studio: &mut Studio, items: &[Item]) {
    let items = items.to_vec();
    studio.session(|s, cx| s.select(items, cx));
}

fn scroll_to(studio: &mut Studio, along: f32) {
    studio.inspector(|i, _, cx| {
        let most = i.scroll().max_offset();
        i.scroll().set_offset(point(gpui::px(0.), -most.y * along));
        cx.notify();
    });
}

#[test]
#[ignore = "makes pictures to look at"]
fn music_on_the_timeline() {
    if gpu("music_on_the_timeline").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let song = song(&recording, 4.5);
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.apply([split(300, 30)]);
        studio.update(|this, window, cx| {
            let timeline = this.timeline().clone();
            timeline.update(cx, |t, cx| t.open_add_menu(window, cx));
        });
        for _ in 0..4 {
            studio.key("down");
        }
        take(&mut studio, &format!("1-add-menu-{name}"));
        studio.key("escape");
        add_music(&mut studio, song);
        take(&mut studio, &format!("2-added-{name}"));
        scroll_to(&mut studio, 0.3);
        take(&mut studio, &format!("3-panel-{name}"));
        let item = free(&mut studio, 0);
        select(&mut studio, &[]);
        take(&mut studio, &format!("4-not-selected-{name}"));
        scroll_to(&mut studio, 1.);
        take(&mut studio, &format!("5-audio-tab-with-music-{name}"));

        let at = on_sound(&mut studio, item, 330);
        studio.right_click(at);
        for _ in 0..6 {
            studio.key("down");
        }
        take(&mut studio, &format!("6-menu-{name}"));
        studio.key("escape");
        drag(&mut studio, item, -3., 600, 455);
        away(&mut studio);
        scroll_to(&mut studio, 0.3);
        take(&mut studio, &format!("7-ended-by-its-edge-{name}"));
        let from = on_sound(&mut studio, item, 200);
        let to = on_sound(&mut studio, item, 250);
        studio.press(from);
        studio.hold(to, ALT);
        take(&mut studio, &format!("8-dragging-{name}"));
        studio.key("escape");
        studio.release(to);

        set(&mut studio, 0, |set| set.repeat = Some(Repeat::ToEnd));
        let Item::FreeSound(id) = item else {
            return;
        };
        let output_at = Ticks::from_millis(8000);
        let id = id.into();
        let r#as = None;
        studio.apply([SoundSplit {
            id,
            output_at,
            r#as,
        }
        .into()]);
        set(&mut studio, 1, |set| set.volume = Some(1.));
        let (own, second) = (tied(&mut studio, 0), free(&mut studio, 1));
        let own_at = on_sound(&mut studio, own, 100);
        let second_at = on_sound(&mut studio, second, 400);
        studio.click(own_at, NONE);
        away(&mut studio);
        scroll_to(&mut studio, 0.3);
        take(&mut studio, &format!("9-cut-and-recorded-sound-{name}"));
        studio.click(second_at, CTRL);
        away(&mut studio);
        scroll_to(&mut studio, 0.3);
        take(&mut studio, &format!("10-mixed-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn music_in_small_windows_and_old_projects() {
    if gpu("music_in_small_windows_and_old_projects").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let quiet = recording();
        let beep = wave(&quiet, "Beep.wav", 0.2);
        let song = song(&quiet, 3.);
        let mut studio = open(&quiet, mode, 1100., 720.);
        studio.wait_for_picture();
        studio.inspector(|i, _, cx| i.show(es_studio_ui::inspector::Tab::Audio, cx));
        scroll_to(&mut studio, 1.);
        take(&mut studio, &format!("11-no-music-smallest-{name}"));
        add_music(&mut studio, song);
        add_music(&mut studio, beep);
        take(&mut studio, &format!("12-short-rounds-smallest-{name}"));
        studio.pass(AUTOSAVE_DELAY);
        studio.app.until("a save", |_| {
            let saved = quiet.on_disk();
            saved.is_some_and(|doc| doc.audio.pieces.len() == 2)
        });
        studio.end();

        let mut document = quiet.on_disk().unwrap();
        document.audio.pieces.clear();
        document.audio.files.clear();
        document.audio.music = Some(Music::new(beside(&quiet, LONG)));
        quiet.overwrite(&document);
        let agent = quiet.agent();
        let mut studio = open(&quiet, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.inspector(|i, _, cx| i.show(es_studio_ui::inspector::Tab::Audio, cx));
        scroll_to(&mut studio, 1.);
        take(&mut studio, &format!("13-old-music-read-only-{name}"));
        studio.end();
        drop(agent);

        std::fs::write(beside(&quiet, LONG), "not a sound").unwrap();
        let mut studio = open(&quiet, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.inspector(|i, _, cx| i.show(es_studio_ui::inspector::Tab::Audio, cx));
        scroll_to(&mut studio, 1.);
        take(&mut studio, &format!("14-unusable-music-{name}"));
        studio.end();
    }
}
