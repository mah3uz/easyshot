use crate::recording::Recording;
use crate::sources_looks::{MODES, open, recording};
use crate::sources_sounds::tone;
use crate::studio::{Studio, gpu};
use crate::timeline::{on_clip, seek, split};
use crate::timeline_marks::on_ruler;
use crate::timeline_menus::{file, on_empty, on_track, under_the_tracks};
use crate::timeline_sounds::{free, on_sound};
use crate::timeline_zooms::{on_zoom, zoom_over};
use std::time::Duration;

fn take(studio: &mut Studio, name: &str) {
    studio.wait_for_lanes();
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(40));
        studio.inspector(|_, _, cx| cx.notify());
    }
    studio.app.screenshot(&format!("menus-{name}"));
}

fn fill(recording: &Recording, studio: &mut Studio) {
    let bell = tone(recording, "Bell at the door.wav", 1.);
    let rain = tone(recording, "Rain on a tin roof, all night long.wav", 3.);
    studio.apply([
        split(200, 30),
        zoom_over(60..120),
        file(bell, 30, 30),
        file(rain, 120, 90),
    ]);
}

#[test]
#[ignore = "makes pictures to look at"]
fn menus_on_the_timeline() {
    if gpu("menus_on_the_timeline").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        fill(&recording, &mut studio);
        seek(&mut studio, 20);
        let track = studio.timeline(|t, cx| t.track_places(cx)[2].0.clone());
        let files = studio.timeline(|t, cx| t.track_places(cx).pop().unwrap().0);
        let bell = free(&mut studio, 0);
        let places = [
            ("1-clip", on_clip(&mut studio, 160)),
            ("2-zoom", on_zoom(&mut studio, 90)),
            ("3-sound", on_sound(&mut studio, bell, 40)),
            ("4-track-video", on_track(&mut studio, "Video")),
            ("5-track-sound", on_track(&mut studio, &track)),
            ("6-track-files", on_track(&mut studio, &files)),
            ("7-empty-zoom", on_empty(&mut studio, "Zoom", 150)),
            ("9-ruler", on_ruler(&mut studio, 150)),
        ];
        for (what, at) in places {
            studio.right_click(at);
            studio.key("down");
            take(&mut studio, &format!("{what}-{name}"));
            studio.key("escape");
        }
        let at = on_track(&mut studio, &files);
        studio.right_click(at);
        studio.pick("Mute");
        studio.key("tab");
        take(&mut studio, &format!("10-ruler-focus-{name}"));
        studio.key("shift-tab");
        take(&mut studio, &format!("11-muted-row-focus-{name}"));
        studio.key("menu");
        take(&mut studio, &format!("12-by-keyboard-{name}"));
        studio.key("escape");
        studio.key("ctrl-s");
        studio.end();

        let agent = recording.agent();
        let mut studio = open(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        let at = on_track(&mut studio, "Video");
        studio.right_click(at);
        take(&mut studio, &format!("13-read-only-small-{name}"));
        studio.key("escape");
        drop(agent);
        studio.end();

        let mut studio = open(&recording, mode, 1440., 1300.);
        studio.wait_for_picture();
        let at = under_the_tracks(&mut studio, 150);
        studio.right_click(at);
        take(&mut studio, &format!("8-under-{name}"));
        studio.key("escape");
        studio.end();
    }
}
