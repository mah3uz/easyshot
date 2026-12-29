use crate::inspector_captions::{Fake, HELLO, Said};
use crate::inspector_looks::{MODES, open, scroll_down, take};
use crate::recording::Recording;
use crate::sources::{beside, ffmpeg, picture};
use crate::studio::{Studio, gpu};
use crate::timeline_images::shows;
use es_studio_ui::inspector::{Now, Tab};
use es_studio_ui::session::Item;
use es_studio_ui::timeline::Spot;
use es_whisper::models::{self, Model};
use gpui::{Focusable, point, px};
use std::sync::Arc;

const SPEECH: Said<'static> = &[
    ("Open", 100, 400),
    ("the", 420, 560),
    ("settings,", 580, 1100),
    ("choose", 1150, 1500),
    ("a", 1520, 1580),
    ("folder", 1600, 2000),
    ("for", 2020, 2200),
    ("your", 2220, 2400),
    ("recordings", 2420, 3000),
    ("and", 3020, 3200),
    ("close", 3220, 3500),
    ("the", 3520, 3650),
    ("window.", 3660, 3950),
];

fn recording() -> Recording {
    let video = "gradients=s=1280x720:r=30:d=4:speed=0.02:nb_colors=5:seed=3";
    let inputs = ["-f", "lavfi", "-i", video, "-f", "lavfi", "-i", "sine=d=4"];
    Recording::made_of("Settings window.easyshotrec", &inputs).with_input()
}

pub fn select_a_clip_and_an_image(studio: &mut Studio) {
    studio.session(|s, cx| {
        let document = s.document().unwrap();
        let items = [
            Item::Clip(document.clips[0].id),
            Item::Image(document.images[0].id),
        ];
        s.select(items, cx);
    });
}

fn started(
    recording: &Recording,
    fake: &Arc<Fake>,
    mode: es_ui::tokens::ThemeMode,
    size: (f32, f32),
) -> Studio {
    let mut studio = open(recording, mode, size.0, size.1);
    studio.listen_with(fake);
    studio
}

#[test]
#[ignore = "makes pictures to look at"]
fn captions_before_and_while_they_are_made() {
    if gpu("captions_before_and_while_they_are_made").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let fake = Fake::new(&recording, &[Model::Fast], SPEECH);
        let mut studio = started(&recording, &fake, mode, (1440., 900.));
        take(&mut studio, &format!("captions-1-model-there-{name}"));
        studio.inspector(|i, window, cx| window.focus(i.tab_focus(Tab::Captions), cx));
        for _ in 0..2 {
            studio.key("tab");
        }
        studio.key("enter");
        for _ in 0..3 {
            studio.key("down");
        }
        take(&mut studio, &format!("captions-1b-languages-{name}"));
        studio.key("escape");
        studio.inspector(|i, _, cx| i.set_quality(Model::Standard, cx));
        take(&mut studio, &format!("captions-2-to-download-{name}"));
        fake.hold_download(true);
        fake.hold_hearing(true);
        studio.inspector(|i, _, cx| i.make_captions(cx));
        studio.until_captions("the download", |now| {
            matches!(now, Some(Now::Downloading { .. }))
        });
        take(&mut studio, &format!("captions-3-downloading-{name}"));
        fake.hold_download(false);
        studio.until_captions(
            "the sound",
            |now| matches!(now, Some(Now::Listening(done)) if done > 0.3),
        );
        take(&mut studio, &format!("captions-4-listening-{name}"));
        studio.inspector(|i, _, cx| i.stop_captions(cx));
        studio.until_ended();
        fake.refuse(Some(|| models::Error::NoSpace {
            needed: 574_000_000,
            free: 31_000_000,
        }));
        studio.inspector(|i, _, cx| i.set_quality(Model::Best, cx));
        studio.make_captions();
        take(&mut studio, &format!("captions-5-no-space-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn captions_that_are_made() {
    if gpu("captions_that_are_made").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let fake = Fake::new(&recording, &[Model::Standard], SPEECH);
        let mut studio = started(&recording, &fake, mode, (1440., 900.));
        studio.make_captions();
        for _ in 0..12 {
            studio.key("right");
        }
        take(&mut studio, &format!("captions-6-made-{name}"));
        studio.inspector(|i, _, cx| i.pick_caption_style(true, cx));
        scroll_down(&mut studio);
        take(
            &mut studio,
            &format!("captions-7-highlight-scrolled-{name}"),
        );
        studio.inspector(|i, _, cx| i.make_again(true, cx));
        take(&mut studio, &format!("captions-8-make-again-{name}"));
        studio.inspector(|i, _, cx| i.set_quality(Model::Best, cx));
        take(
            &mut studio,
            &format!("captions-8b-make-again-download-{name}"),
        );
        studio.inspector(|i, _, cx| {
            i.set_quality(Model::Standard, cx);
            i.make_again(false, cx);
        });

        let interview = beside(&recording, "Interview with the whole team, part 2.mp4");
        let inputs = "-f lavfi -i testsrc=s=320x180:r=30:d=2 -f lavfi -i sine=d=2 -pix_fmt yuv420p";
        ffmpeg(&inputs.split(' ').collect::<Vec<_>>(), &interview);
        studio.answer_with(&[interview]);
        studio.sources(|s, cx| s.choose_videos(Spot::End, cx));
        studio.until_added();
        let logo = picture(&recording, "Logo.png");
        studio.answer_with(&[logo]);
        studio.sources(|s, cx| s.choose_images(cx));
        studio.until_added();
        select_a_clip_and_an_image(&mut studio);
        studio.inspector(|i, _, cx| {
            i.show(Tab::Captions, cx);
            i.scroll().set_offset(point(px(0.), px(0.)));
        });
        take(
            &mut studio,
            &format!("captions-9-not-heard-seven-tabs-{name}"),
        );
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn captions_in_the_smallest_window() {
    if gpu("captions_in_the_smallest_window").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let fake = Fake::new(&recording, &[Model::Standard], HELLO);
        let mut studio = started(&recording, &fake, mode, (1100., 720.));
        studio.make_captions();
        studio.inspector(|i, window, cx| {
            let size = i.slider(es_studio_ui::inspector::Knob::CaptionSize);
            window.focus(&size.focus_handle(cx), cx);
        });
        studio.key("tab");
        take(
            &mut studio,
            &format!("captions-10-smallest-keyboard-{name}"),
        );
        studio.apply([shows(picture(&recording, "Logo.png"), 10, 60)]);
        select_a_clip_and_an_image(&mut studio);
        for tab in [Tab::Background, Tab::Captions] {
            studio.inspector(|i, _, cx| i.show(tab, cx));
            take(
                &mut studio,
                &format!("captions-12-seven-tabs-{tab:?}-{name}"),
            );
        }
        studio.end();

        let silent = Recording::new();
        let fake = Fake::new(&silent, &[], HELLO);
        let mut studio = started(&silent, &fake, mode, (1100., 720.));
        take(&mut studio, &format!("captions-11-no-sound-{name}"));
        studio.end();
    }
}
