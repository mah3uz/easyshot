use crate::inspector_looks::{MODES, open, scroll_down, take};
use crate::inspector_review::say;
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_studio_ui::inspector::{LevelReader, SilenceKnob, Sought, Tab};
use gpui::point;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

const VIDEO: &str = "gradients=s=1280x720:r=30:d=90:speed=0.02:nb_colors=5:seed=3";
const SPEECH: &str = "aevalsrc='0.7*sin(2*PI*190*t)*pow(abs(sin(2*PI*1.7*t+sin(t))),1.5)\
                      *gt(sin(2*PI*0.23*t)+0.6*sin(2*PI*0.071*t),-0.45)':d=90";

fn talk(sound: &str) -> Recording {
    let inputs = [VIDEO, sound].map(|input| ["-f", "lavfi", "-i", input]);
    let recording = Recording::made_of(
        "Recording 2026-02-03 of the settings window.easyshotrec",
        &[&inputs.concat()[..], &["-g", "30"]].concat(),
    );
    recording.set_tracks(&["mic"]);
    recording
}

fn show(studio: &mut Studio) {
    studio.inspector(|i, _, cx| i.show(Tab::Audio, cx));
}

fn stuck() -> LevelReader {
    Arc::new(|_, _, progress| {
        while progress(0.42) == ControlFlow::Continue(()) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Err(es_project::Error::Cancelled)
    })
}

#[test]
#[ignore = "makes pictures to look at"]
fn inspector_review_pictures() {
    if gpu("inspector_review_pictures").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = talk(SPEECH);
        let mut studio = open(&recording, mode, 1440., 900.);
        show(&mut studio);
        scroll_down(&mut studio);
        take(&mut studio, &format!("review-1-tidy-up-{name}"));
        studio.find(Sought::Silences);
        take(&mut studio, &format!("review-2-silences-{name}"));
        studio.inspector(|i, _, cx| {
            i.tick(1, cx);
            i.tick(3, cx);
        });
        let row = studio.inspector(|i, _, _| i.place_bounds(2)).unwrap();
        studio.click(point(row.center().x, row.center().y), Default::default());
        studio.key("space");
        let above = studio.inspector(|i, _, _| i.place_bounds(1)).unwrap();
        studio.move_to(above.center(), false);
        take(&mut studio, &format!("review-3-some-hover-{name}"));
        studio.inspector(|i, window, cx| i.focus_places(window, cx));
        for _ in 0..9 {
            studio.key("down");
        }
        take(&mut studio, &format!("review-4-keyboard-{name}"));
        studio.inspector(|i, _, cx| i.remove_places(cx));
        take(&mut studio, &format!("review-5-removed-{name}"));
        studio.end();

        let recording = talk(SPEECH);
        let mut studio = open(&recording, mode, 1100., 720.);
        show(&mut studio);
        studio.find(Sought::Fillers);
        take(
            &mut studio,
            &format!("review-6-no-captions-smallest-{name}"),
        );
        studio.find(Sought::Silences);
        take(&mut studio, &format!("review-7-smallest-{name}"));
        let track = studio.inspector(|i, _, cx| {
            let slider = i.silence_slider(SilenceKnob::Length);
            slider.read(cx).track()
        });
        let at = |along: f32| point(track.left() + track.size.width * along, track.center().y);
        studio.press(at(0.8));
        studio.release(at(0.8));
        take(&mut studio, &format!("review-8-none-smallest-{name}"));
        studio.inspector(|i, _, cx| {
            i.set_level_reader(stuck());
            i.find_places(Sought::Silences, cx);
        });
        std::thread::sleep(Duration::from_millis(200));
        take(&mut studio, &format!("review-9-reading-{name}"));
        studio.end();

        let recording = talk("sine=d=90");
        let said = [
            ("So,", 900, 1200),
            ("um,", 1500, 1900),
            ("this", 2500, 2900),
            ("Uh", 4000, 4300),
            ("um", 4400, 4700),
            ("uhhhhhhhhhhhhhhhhhhhhhhhhh", 4800, 6900),
            ("window", 7500, 7900),
            ("erm…", 64_000, 64_500),
            ("closes.", 66_000, 66_500),
        ];
        say(&recording, "en", &said);
        let mut studio = open(&recording, mode, 1440., 900.);
        show(&mut studio);
        studio.find(Sought::Fillers);
        take(&mut studio, &format!("review-10-fillers-{name}"));
        studio.end();
    }
}
