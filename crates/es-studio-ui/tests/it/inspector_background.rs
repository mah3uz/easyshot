use crate::inspector::{focus, last_step, tall, undo_steps};
use crate::inspector_looks::{MODES, open, take};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_engine::player::Seek;
use es_model::PointerRecord;
use es_model::studio::{Ticks, VideoAspect, VideoFit};
use es_studio::ops::{Span, StyleSet, ZoomAdd};
use es_studio_ui::inspector::Knob;
use es_ui::tokens::ThemeMode;
use std::path::Path;
use std::time::Duration;

fn style(studio: &mut Studio, aspect: VideoAspect, fit: VideoFit) {
    let set = StyleSet {
        aspect: Some(aspect),
        fit: Some(fit),
        ..StyleSet::default()
    };
    studio.apply([set.into()]);
}

fn fit(studio: &mut Studio) -> VideoFit {
    studio.session(|s, _| s.document().unwrap().style.fit)
}

fn note(studio: &mut Studio) -> Option<String> {
    studio.inspector(|i, _, cx| i.fit_note(cx).map(Into::into))
}

fn focus_fit(studio: &mut Studio) {
    focus(studio, Knob::Shadow);
    (0..3).for_each(|_| studio.key("tab"));
}

#[test]
fn following_the_pointer_is_one_step_and_is_shown_as_chosen() {
    if gpu("following_the_pointer_is_one_step_and_is_shown_as_chosen").is_none() {
        return;
    }
    let recording = Recording::new().with_input();
    let mut studio = tall(&recording);
    style(&mut studio, VideoAspect::NineSixteen, VideoFit::Fill);
    assert_eq!(note(&mut studio), None);
    let steps = undo_steps(&mut studio);
    focus_fit(&mut studio);
    studio.key("right");
    assert_eq!(fit(&mut studio), VideoFit::FollowPointer);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Change Fit"));
    assert_eq!(undo_steps(&mut studio), steps + 1);
    studio.key("left");
    assert_eq!(fit(&mut studio), VideoFit::Fill, "read back as the third");
    style(&mut studio, VideoAspect::Auto, VideoFit::Fill);
    assert!(note(&mut studio).unwrap().contains("Auto"));
    studio.end();
}

#[test]
fn a_background_without_pointer_data_cannot_follow_and_says_why() {
    if gpu("a_background_without_pointer_data_cannot_follow_and_says_why").is_none() {
        return;
    }
    let recording = Recording::new();
    let mut studio = tall(&recording);
    style(&mut studio, VideoAspect::NineSixteen, VideoFit::Fill);
    assert!(note(&mut studio).unwrap().contains("no pointer to follow"));
    focus_fit(&mut studio);
    studio.key("right");
    assert_eq!(fit(&mut studio), VideoFit::Fill);
    studio.end();
}

#[test]
#[ignore = "makes pictures to look at"]
fn background_fit_looks() {
    if gpu("background_fit_looks").is_none() {
        return;
    }
    for (name, mode) in MODES {
        for (case, recording) in [
            ("follow", Recording::new().with_input()),
            ("no-pointer", Recording::new()),
            ("auto", Recording::new().with_input()),
        ] {
            let mut studio = open(&recording, mode, 1440., 900.);
            let (aspect, fit) = match case {
                "follow" => (VideoAspect::NineSixteen, VideoFit::FollowPointer),
                "no-pointer" => (VideoAspect::NineSixteen, VideoFit::Fill),
                _ => (VideoAspect::Auto, VideoFit::Fit),
            };
            style(&mut studio, aspect, fit);
            crate::inspector_looks::scroll_down(&mut studio);
            take(&mut studio, &format!("fit-{case}-{name}"));
            studio.end();
        }
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn background_follow_strip() {
    if gpu("background_follow_strip").is_none() {
        return;
    }
    let video = "testsrc2=s=1280x720:r=30:d=6";
    let recording = Recording::made_of("demo.easyshot", &["-f", "lavfi", "-i", video]);
    recording.keep_cursor_apart();
    let pointer: Vec<PointerRecord> = (0..360)
        .map(|i| {
            let s = f64::from(i) / 60.;
            let x = match s {
                s if s < 2.5 => 0.1 + 0.16 * s,
                s if s < 4. => 0.85,
                _ => 0.35,
            };
            PointerRecord {
                t: Ticks::from_millis(i64::from(i) * 1000 / 60),
                x,
                y: 0.5,
                shape: None,
            }
        })
        .collect();
    recording.add(&pointer);
    let mut studio = open(&recording, ThemeMode::Dark, 1440., 900.);
    let id = studio.session(|s, _| s.document().unwrap().sources[0].id);
    let zoom = ZoomAdd {
        range: Span {
            source: id.into(),
            start: Ticks::from_millis(4500),
            end: Ticks::from_millis(6000),
        },
        scale: None,
        focus: None,
        ease: None,
        r#as: None,
    };
    studio.apply([zoom.into()]);
    for (shape, aspect) in [
        ("9-16", VideoAspect::NineSixteen),
        ("1-1", VideoAspect::Square),
        ("4-5", VideoAspect::FourFive),
    ] {
        style(&mut studio, aspect, VideoFit::FollowPointer);
        let length = studio.playback(|p, _| p.frames());
        let mut strip = image::RgbaImage::new(1080 * 8, 1010);
        let seconds = [0.0, 1.0, 2.4, 2.7, 3.0, 3.8, 5.0, 5.8];
        for (i, at) in seconds.into_iter().enumerate() {
            let frame = ((at / 6.0 * length as f64) as i64).min(length - 1);
            studio.update(|this, _, cx| {
                let playback = this.playback().clone();
                playback.update(cx, |p, cx| p.seek(frame, Seek::Exact, cx));
            });
            studio.until_shown(frame);
            std::thread::sleep(Duration::from_millis(400));
            studio.pass(Duration::from_secs(1));
            let shot = studio.app.screenshot(&format!("follow-{shape}"));
            let part = image::imageops::crop_imm(&shot, 1200, 95, 1080, 1010).to_image();
            image::imageops::replace(&mut strip, &part, 1080 * i as i64, 0);
        }
        let small =
            image::imageops::resize(&strip, 2880, 337, image::imageops::FilterType::Triangle);
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/screenshots");
        small
            .save(out.join(format!("follow-strip-{shape}.png")))
            .unwrap();
    }
    studio.end();
}
