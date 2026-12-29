use crate::canvas_placed::{mask_over, rect, select_mask};
use crate::inspector_picked_sounds::select;
use crate::sources::beside;
use crate::sources_looks::{MODES, open, recording};
use crate::sources_sound_looks::away;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, CTRL, NONE, beside as along, on_clip, seek, split};
use crate::timeline_images::{image, on_image, shows};
use crate::timeline_masks::{on_mask, open_add, pick_under};
use crate::timeline_menus::on_track;
use crate::timeline_zooms::{cut, zoom_over};
use es_model::studio::MaskEffect;
use es_studio_ui::Item;
use es_studio_ui::inspector::Tab;
use std::time::Duration;

fn take(studio: &mut Studio, name: &str) {
    studio.wait_for_lanes();
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(40));
        studio.inspector(|_, _, cx| cx.notify());
    }
    studio.app.screenshot(&format!("masks-{name}"));
}

#[test]
#[ignore = "makes pictures to look at"]
fn masks_on_the_timeline() {
    if gpu("masks_on_the_timeline").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        image(&recording, "Logo.png", "400x400");
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.apply([split(300, 30), zoom_over(60..150)]);
        seek(&mut studio, 200);
        open_add(&mut studio);
        for key in ["up", "right"] {
            studio.key(key);
        }
        take(&mut studio, &format!("0-add-menu-{name}"));
        studio.key("escape");
        studio.key("escape");
        open_add(&mut studio);
        pick_under(&mut studio, "Blur or Highlight", 0);
        away(&mut studio);
        take(&mut studio, &format!("1-added-{name}"));

        studio.apply([
            mask_over(240..420, rect(0.1, 0.1, 0.3, 0.3), MaskEffect::PIXELATE),
            mask_over(330..520, rect(0.6, 0.5, 0.3, 0.3), MaskEffect::HIGHLIGHT),
            mask_over(20..40, rect(0.6, 0.5, 0.3, 0.3), MaskEffect::HIGHLIGHT),
            mask_over(44..50, rect(0.6, 0.5, 0.3, 0.3), MaskEffect::BLUR),
            shows(beside(&recording, "Logo.png"), 480, 90),
        ]);
        let first = on_mask(&mut studio, 1, 250);
        studio.click(first, NONE);
        seek(&mut studio, 260);
        studio.right_click(first);
        studio.key("down");
        take(&mut studio, &format!("2-menu-{name}"));
        studio.key("escape");
        studio.right_click(first);
        studio.pick("Settings");
        away(&mut studio);
        take(&mut studio, &format!("3-pixelate-tab-{name}"));
        select_mask(&mut studio, 2);
        seek(&mut studio, 340);
        take(&mut studio, &format!("4-highlight-tab-{name}"));
        let ids = studio.session(|s, _| {
            let masks = s.document().unwrap().masks.iter();
            masks.map(|m| Item::Mask(m.id)).collect::<Vec<_>>()
        });
        select(&mut studio, &ids);
        take(&mut studio, &format!("5-several-{name}"));
        let clip = on_clip(&mut studio, 100);
        studio.click(clip, CTRL);
        let logo = on_image(&mut studio, 0, 520);
        studio.click(logo, CTRL);
        away(&mut studio);
        take(&mut studio, &format!("6-every-tab-{name}"));

        studio.inspector(|i, _, cx| i.show(Tab::Background, cx));
        let highlight = on_mask(&mut studio, 2, 400);
        studio.press(highlight);
        studio.hold(along(highlight, -130.), ALT);
        take(&mut studio, &format!("7-moving-over-another-{name}"));
        studio.key("escape");
        studio.release(highlight);
        let track = on_track(&mut studio, "Effects");
        studio.click(track, NONE);
        for _ in 0..7 {
            studio.key("tab");
        }
        studio.key("right");
        take(&mut studio, &format!("8-keyboard-focus-{name}"));
        studio.end();

        let mut studio = open(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        studio.apply([
            mask_over(60..150, rect(0.1, 0.1, 0.3, 0.3), MaskEffect::BLUR),
            mask_over(90..420, rect(0.5, 0.5, 0.3, 0.3), MaskEffect::PIXELATE),
            split(120, 30),
            cut(200..260),
        ]);
        select_mask(&mut studio, 0);
        seek(&mut studio, 100);
        away(&mut studio);
        studio.inspector(|i, _, cx| i.show(Tab::Mask, cx));
        take(&mut studio, &format!("9-smallest-{name}"));
        studio.end();
    }
}
