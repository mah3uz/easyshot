use crate::canvas_pin::{go, on_picture, style};
use crate::canvas_placed::{frame, mask_over, rect, select_mask};
use crate::inspector_looks::{MODES, open, take};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::NONE;
use crate::timeline_zooms::zoom_over;
use es_model::studio::{MaskEffect, VideoAspect, VideoFit, ZoomFocus};
use es_studio::ops::ZoomSet;
use gpui::{Pixels, Point, point, px};

const COLOURFUL: &str = "mandelbrot=s=1280x720:r=30:end_scale=0.3:maxiter=600";
const WHITE: &str = "color=white:s=1280x720:r=30,drawgrid=w=160:h=90:t=2:c=gray@0.4";

fn away(studio: &mut Studio) {
    studio.move_to(point(px(320.), px(60.)), false);
}

fn drag(studio: &mut Studio, from: Point<Pixels>, to: Point<Pixels>) {
    studio.press(from);
    studio.hold(from + (to - from) / 2., NONE);
    studio.hold(to, NONE);
}

#[test]
#[ignore = "makes pictures to look at"]
fn placed_masks() {
    if gpu("placed_masks").is_none() {
        return;
    }
    for (name, mode) in MODES {
        for (kind, shapes) in [("colourful", COLOURFUL), ("white", WHITE)] {
            let recording = Recording::made_of(
                "Recording 2026-02-03 of the settings window.easyshotrec",
                &["-f", "lavfi", "-i", shapes, "-t", "8"],
            );
            let mut studio = open(&recording, mode, 1440., 900.);
            studio.apply([
                mask_over(10..230, rect(0.12, 0.2, 0.3, 0.35), MaskEffect::PIXELATE),
                mask_over(10..230, rect(0.6, 0.55, 0.05, 0.06), MaskEffect::BLUR),
            ]);
            go(&mut studio, 20);
            away(&mut studio);
            take(&mut studio, &format!("0-nothing-selected-{kind}-{name}"));
            select_mask(&mut studio, 0);
            take(&mut studio, &format!("1-selected-{kind}-{name}"));
            let box_ = frame(&mut studio).unwrap();
            studio.move_to(box_.bottom_right(), false);
            take(
                &mut studio,
                &format!("2-corner-under-the-pointer-{kind}-{name}"),
            );
            let to = on_picture(&mut studio, 0.498, 0.497);
            drag(&mut studio, box_.center(), to);
            take(
                &mut studio,
                &format!("3-dragged-to-the-middle-{kind}-{name}"),
            );
            studio.key("escape");
            studio.release(to);
            away(&mut studio);
            studio.key("right");
            take(&mut studio, &format!("4-with-the-keyboard-{kind}-{name}"));
            select_mask(&mut studio, 1);
            studio.click(point(px(320.), px(60.)), NONE);
            take(&mut studio, &format!("5-small-{kind}-{name}"));

            select_mask(&mut studio, 0);
            studio.apply([style(0.08, VideoAspect::NineSixteen, VideoFit::Fit)]);
            go(&mut studio, 21);
            away(&mut studio);
            take(&mut studio, &format!("6-tall-with-padding-{kind}-{name}"));
            studio.key("ctrl-z");

            studio.apply([zoom_over(30..200)]);
            let zoom = studio.session(|s, _| s.document().unwrap().zoom.cues[0].id);
            let set = ZoomSet {
                scale: Some(2.),
                focus: Some(ZoomFocus::Pinned { x: 0.4, y: 0.5 }),
                ..ZoomSet::new(zoom)
            };
            studio.apply([set.into()]);
            go(&mut studio, 140);
            away(&mut studio);
            take(&mut studio, &format!("7-in-a-zoom-{kind}-{name}"));
            studio.end();
        }
    }
}
