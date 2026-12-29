use crate::canvas_images::{item, put};
use crate::canvas_pin::{go, on_picture, style};
use crate::canvas_placed::frame;
use crate::inspector_looks::{MODES, scroll_down};
use crate::inspector_picked_sounds::select;
use crate::sources_looks::{open, recording};
use crate::studio::{Studio, gpu};
use crate::timeline::NONE;
use crate::timeline_images::image;
use es_model::studio::{ImagePlace, VideoAspect, VideoFit};
use es_studio::ops::{ImageAdd, ImageSet, Op};
use es_studio_ui::inspector::{PickedKnob, Tab};
use gpui::{FileDropEvent, Focusable, Pixels, Point, point, px};
use std::path::PathBuf;
use std::time::Duration;

fn take(studio: &mut Studio, name: &str) {
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(40));
        studio.inspector(|_, _, cx| cx.notify());
    }
    studio.app.screenshot(&format!("picture-{name}"));
}

fn away(studio: &mut Studio) {
    studio.move_to(point(px(320.), px(60.)), false);
}

fn shows(path: PathBuf, (width, height): (u32, u32), length: i64) -> Op {
    ImageAdd {
        path,
        at: crate::timeline_marks::frames(30),
        width: Some(width),
        height: Some(height),
        length: Some(crate::timeline_marks::frames(length)),
        place: None,
        r#as: None,
    }
    .into()
}

fn drag(studio: &mut Studio, from: Point<Pixels>, to: Point<Pixels>) {
    studio.press(from);
    studio.hold(from + (to - from) / 2., NONE);
    studio.hold(to, NONE);
}

fn free(x: f64, y: f64, width: f64) -> ImagePlace {
    ImagePlace::Free { x, y, width }
}

fn choose(studio: &mut Studio, chosen: &[usize]) {
    let items: Vec<_> = chosen.iter().map(|i| item(studio, *i)).collect();
    select(studio, &items);
}

#[test]
#[ignore = "makes pictures to look at"]
fn images_on_the_picture() {
    if gpu("images_on_the_picture").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let long = "A photo of the beach at noon with the whole family and the dog, second try.jpg";
        let beach = image(&recording, long, "1600x900");
        let logo = image(&recording, "Logo.png", "400x400");
        let phone = image(&recording, "Phone.webp", "400x900");
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.apply([
            shows(beach, (1600, 900), 150),
            shows(logo.clone(), (400, 400), 120),
            shows(phone, (400, 900), 100),
        ]);
        put(&mut studio, 0, free(0.4, 0.42, 0.5));
        put(&mut studio, 1, free(0.62, 0.7, 0.2));
        put(&mut studio, 2, free(0.88, 0.4, 0.14));
        go(&mut studio, 60);
        away(&mut studio);
        take(&mut studio, &format!("0-nothing-selected-{name}"));
        choose(&mut studio, &[0]);
        studio.inspector(|i, _, cx| i.show(Tab::Image, cx));
        take(&mut studio, &format!("1-selected-{name}"));
        let bounds = frame(&mut studio).unwrap();
        studio.move_to(bounds.bottom_right(), false);
        take(&mut studio, &format!("2-corner-under-the-pointer-{name}"));
        let to = on_picture(&mut studio, 0.498, 0.497);
        drag(&mut studio, bounds.center(), to);
        take(&mut studio, &format!("3-dragged-to-the-middle-{name}"));
        studio.key("escape");
        studio.release(to);
        away(&mut studio);
        studio.key("right");
        take(&mut studio, &format!("4-with-the-keyboard-{name}"));

        choose(&mut studio, &[0, 1, 2]);
        take(&mut studio, &format!("5-several-{name}"));
        choose(&mut studio, &[1]);
        put(&mut studio, 1, ImagePlace::Fill);
        go(&mut studio, 61);
        take(&mut studio, &format!("6-fill-{name}"));
        studio.key("ctrl-z");
        let id = studio.session(|s, _| s.document().unwrap().images[1].id);
        studio.apply([Op::from(ImageSet {
            opacity: Some(0.6),
            corners: Some(0.06),
            place: Some(free(0.9, 0.85, 0.2)),
            ..ImageSet::new(id)
        })]);
        go(&mut studio, 62);
        take(&mut studio, &format!("7-at-the-edge-see-through-{name}"));
        studio.inspector(|i, window, cx| {
            let focus = i.picked_slider(PickedKnob::ImageSize).focus_handle(cx);
            window.focus(&focus, cx);
        });
        studio.key("tab");
        studio.key("tab");
        take(&mut studio, &format!("8-place-with-the-keyboard-{name}"));

        select(&mut studio, &[]);
        let over = on_picture(&mut studio, 0.3, 0.3);
        studio.hold_files(over, &[logo]);
        take(&mut studio, &format!("9-drop-{name}"));
        studio.files(FileDropEvent::Exited);
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn images_on_a_tall_picture_in_the_smallest_window() {
    if gpu("images_on_a_tall_picture_in_the_smallest_window").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let beach = image(&recording, "Beach.jpg", "1600x900");
        let mut studio = open(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        studio.apply([
            style(0.08, VideoAspect::NineSixteen, VideoFit::Fit),
            shows(beach, (1600, 900), 150),
        ]);
        choose(&mut studio, &[0]);
        studio.inspector(|i, _, cx| i.show(Tab::Image, cx));
        go(&mut studio, 60);
        away(&mut studio);
        take(&mut studio, &format!("10-tall-{name}"));
        put(&mut studio, 0, ImagePlace::Fill);
        go(&mut studio, 61);
        scroll_down(&mut studio);
        take(&mut studio, &format!("11-tall-fill-scrolled-{name}"));
        studio.end();
    }
}
