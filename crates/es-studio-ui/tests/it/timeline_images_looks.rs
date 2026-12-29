use crate::sources::beside;
use crate::sources_looks::{MODES, open, recording, talk};
use crate::sources_sound_looks::{away, wave};
use crate::studio::{Studio, gpu};
use crate::timeline::{CTRL, NONE, beside as along, on_clip, seek, split};
use crate::timeline_images::{image, on_image, shows};
use crate::timeline_menus::on_track;
use crate::timeline_zooms::zoom_over;
use es_model::studio::Ticks;
use es_studio::ops::{ImageSet, Op};
use es_studio_ui::AUTOSAVE_DELAY;
use es_studio_ui::inspector::Tab;
use gpui::FileDropEvent;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

fn take(studio: &mut Studio, name: &str) {
    studio.wait_for_lanes();
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(40));
        studio.inspector(|_, _, cx| cx.notify());
    }
    studio.app.screenshot(&format!("images-{name}"));
}

fn add(studio: &mut Studio, files: &[PathBuf]) {
    studio.answer_with(files);
    studio.sources(|s, cx| s.choose_images(cx));
    studio.until_added();
}

#[test]
#[ignore = "makes pictures to look at"]
fn images_on_the_timeline() {
    if gpu("images_on_the_timeline").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let long = "A photo of the beach at noon with the whole family and the dog, second try.jpg";
        let files = [
            image(&recording, "Logo.png", "400x400"),
            image(&recording, long, "1600x900"),
            image(&recording, "Phone.webp", "400x900"),
        ];
        let sound = wave(&recording, "Rain.wav", 4.);
        let video = talk(&recording, "outro.webm", 5, 6);
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.apply([split(300, 30), zoom_over(60..150)]);
        seek(&mut studio, 60);
        take(&mut studio, &format!("0-none-{name}"));
        studio.update(|this, window, cx| {
            let timeline = this.timeline().clone();
            timeline.update(cx, |t, cx| t.open_add_menu(window, cx));
        });
        studio.key("down");
        studio.key("down");
        take(&mut studio, &format!("1-add-menu-{name}"));
        studio.key("escape");
        add(&mut studio, &files);
        away(&mut studio);
        take(&mut studio, &format!("2-three-added-{name}"));

        studio.apply([
            shows(beside(&recording, long), 100, 200),
            shows(beside(&recording, "Logo.png"), 180, 60),
            shows(beside(&recording, "Phone.webp"), 400, 20),
            shows(beside(&recording, "Logo.png"), 430, 8),
        ]);
        let id = studio.session(|s, _| s.document().unwrap().images[3].id);
        let fades = ImageSet {
            fade_in: Ticks::from_seconds(1.5),
            fade_out: Ticks::from_seconds(2.),
            ..ImageSet::new(id)
        };
        studio.apply([Op::from(fades)]);
        let at = on_image(&mut studio, 3, 220);
        studio.click(at, NONE);
        away(&mut studio);
        take(&mut studio, &format!("3-rows-and-fades-{name}"));
        studio.right_click(at);
        studio.key("down");
        take(&mut studio, &format!("4-menu-{name}"));
        studio.key("escape");
        studio.right_click(at);
        studio.pick("Settings");
        away(&mut studio);
        take(&mut studio, &format!("5-its-tab-{name}"));
        let clip = on_clip(&mut studio, 200);
        studio.click(clip, CTRL);
        let logo = on_image(&mut studio, 4, 200);
        studio.click(logo, CTRL);
        away(&mut studio);
        take(&mut studio, &format!("6-two-images-and-a-clip-{name}"));
        studio.inspector(|i, _, cx| i.show(Tab::Background, cx));

        studio.press(at);
        studio.hold(along(at, 160.), NONE);
        take(&mut studio, &format!("7-moving-{name}"));
        studio.key("escape");
        studio.release(at);
        let track = on_track(&mut studio, "Images");
        studio.click(track, NONE);
        for _ in 0..3 {
            studio.key("tab");
        }
        studio.key("right");
        take(&mut studio, &format!("8-keyboard-focus-{name}"));
        let over = studio.timeline(|t, _| t.clip_place(500));
        studio.hold_files(over, &[files[0].clone(), sound.clone()]);
        take(&mut studio, &format!("9-drop-{name}"));
        studio.files(FileDropEvent::Exited);
        studio.hold_files(over, &[files[0].clone(), sound, video]);
        take(&mut studio, &format!("10-drop-with-a-video-{name}"));
        studio.files(FileDropEvent::Exited);
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn lost_images_and_the_smallest_window() {
    if gpu("lost_images_and_the_smallest_window").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let logo = image(&recording, "Logo.png", "400x400");
        let phone = image(&recording, "Phone.webp", "400x900");
        let mut studio = open(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        studio.apply([
            zoom_over(60..150),
            shows(logo.clone(), 30, 120),
            shows(phone.clone(), 90, 90),
            shows(phone, 560, 90),
            shows(logo.clone(), 300, 12),
        ]);
        seek(&mut studio, 120);
        take(&mut studio, &format!("11-smallest-{name}"));
        studio.pass(AUTOSAVE_DELAY);
        let is_saved = || recording.on_disk().is_some_and(|d| d.images.len() == 4);
        studio.app.until("a save", |_| is_saved());
        studio.end();
        fs::remove_file(logo).unwrap();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.until_sources("two missing", |s, _| s.missing().len() == 2);
        seek(&mut studio, 120);
        take(&mut studio, &format!("12-lost-{name}"));
        studio.end();
    }
}
