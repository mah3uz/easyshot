use crate::canvas_pin::{go, on_picture};
use crate::canvas_placed::{mask_over, rect};
use crate::inspector_looks::{MODES, open, take};
use crate::recording::Recording;
use crate::sources::video;
use crate::studio::gpu;
use crate::timeline::NONE;
use es_anno::crop::AspectPreset;
use es_model::studio::{MaskEffect, VideoAspect};
use es_studio::ops::{Op, StyleSet};
use es_studio_ui::timeline::Spot;
use gpui::{point, px};

fn recording() -> Recording {
    let video = "testsrc2=s=1920x1080:r=30:d=6";
    Recording::made_of(
        "Recording 2026-02-03 of the settings window.easyshotrec",
        &["-f", "lavfi", "-i", video, "-g", "30"],
    )
}

fn aspect(aspect: VideoAspect) -> Op {
    let set = StyleSet {
        aspect: Some(aspect),
        ..StyleSet::default()
    };
    set.into()
}

#[test]
#[ignore = "makes pictures to look at"]
fn cropping_on_the_picture() {
    if gpu("cropping_on_the_picture").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = open(&recording, mode, 1440., 900.);
        let mask = rect(0.35, 0.3, 0.2, 0.25);
        studio.apply([mask_over(0..170, mask, MaskEffect::HIGHLIGHT)]);
        go(&mut studio, 40);
        take(&mut studio, &format!("crop-1-before-{name}"));

        studio.begin_crop();
        take(&mut studio, &format!("crop-2-begun-{name}"));
        let corner = studio.crop_frame().bottom_right();
        let to = on_picture(&mut studio, 0.82, 0.86);
        studio.press(corner);
        studio.hold(to, NONE);
        studio.release(to);
        let left = studio.crop_frame().origin;
        let near = on_picture(&mut studio, 0.18, 0.14) + point(px(3.), px(2.));
        studio.press(left);
        studio.hold(near, NONE);
        studio.release(near);
        let inside = studio.crop_frame().center();
        studio.press(inside);
        studio.hold(inside + point(px(3.), px(-2.)), NONE);
        take(&mut studio, &format!("crop-3-dragged-snapped-{name}"));
        studio.release(inside);
        studio.key("right");
        take(&mut studio, &format!("crop-4-keyboard-{name}"));

        studio.cropping(|c, cx| c.set_aspect(AspectPreset::Portrait9x16, cx));
        take(&mut studio, &format!("crop-5-tall-shape-{name}"));
        studio.cropping(|c, cx| c.set_aspect(AspectPreset::Landscape4x3, cx));
        studio.key("enter");
        go(&mut studio, 41);
        take(&mut studio, &format!("crop-6-done-{name}"));
        studio.apply([aspect(VideoAspect::NineSixteen)]);
        go(&mut studio, 42);
        take(&mut studio, &format!("crop-7-done-in-a-tall-frame-{name}"));

        let long = "Talk at the spring conference, held upright on a phone.mp4";
        let tall = video(&recording, long, "720x1280", 4);
        studio.sources(|s, cx| s.add(vec![tall], Spot::End, cx));
        studio.until_added();
        go(&mut studio, 230);
        studio.begin_crop();
        take(&mut studio, &format!("crop-8-another-shape-{name}"));
        studio.key("enter");
        go(&mut studio, 231);
        take(&mut studio, &format!("crop-9-another-shape-done-{name}"));
        studio.end();

        let mut studio = open(&recording, mode, 900., 600.);
        studio.move_to(point(px(208.), px(18.)), false);
        take(&mut studio, &format!("crop-11-tooltip-{name}"));
        studio.begin_crop();
        studio.click(point(px(203.), px(185.)), NONE);
        take(&mut studio, &format!("crop-12-shapes-{name}"));
        studio.key("escape");
        take(&mut studio, &format!("crop-10-small-window-{name}"));
        studio.end();
    }
}
