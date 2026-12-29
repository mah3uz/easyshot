use crate::canvas_placed::{mask_over, rect};
use crate::inspector_looks::scroll_down;
use crate::inspector_picked_sounds::select;
use crate::sources::beside;
use crate::sources_looks::{MODES, open, recording};
use crate::sources_sound_looks::away;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, NONE, beside as along, seek, split};
use crate::timeline_drawings::{drawings, on, titles, type_words, until_fonts, until_typing};
use crate::timeline_images::{image, images, shows};
use crate::timeline_masks::{open_add, pick_under};
use crate::timeline_menus::on_track;
use crate::timeline_sounds::document;
use crate::timeline_zooms::zoom_over;
use es_model::studio::MaskEffect;
use es_model::{ShapeKind, Swatch};
use es_studio::ops::AnnotationSet;
use es_studio_ui::Item;
use es_studio_ui::inspector::{PickedKnob, Tab};
use gpui::Focusable;
use std::time::Duration;

fn take(studio: &mut Studio, name: &str) {
    studio.wait_for_lanes();
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(40));
        studio.inspector(|_, _, cx| cx.notify());
    }
    studio.app.screenshot(&format!("drawings-{name}"));
}

fn typed(studio: &mut Studio, words: &str) {
    until_typing(studio);
    type_words(studio, words);
    studio.key("escape");
}

#[test]
#[ignore = "makes pictures to look at"]
fn drawings_on_the_timeline() {
    if gpu("drawings_on_the_timeline").is_none() {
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
        for _ in 0..6 {
            studio.key("down");
        }
        studio.key("right");
        take(&mut studio, &format!("0-add-menu-{name}"));
        studio.key("escape");
        studio.key("escape");

        open_add(&mut studio);
        studio.pick("Text");
        until_typing(&mut studio);
        take(&mut studio, &format!("1-text-added-{name}"));
        typed(&mut studio, "Press here first, then wait");
        studio.inspector(|i, _, cx| i.show(Tab::Drawing, cx));
        until_fonts(&mut studio);
        away(&mut studio);
        take(&mut studio, &format!("2-text-typed-{name}"));
        for (at, shape) in [(230, 0), (250, 3), (270, 5), (330, 5), (360, 4), (20, 1)] {
            seek(&mut studio, at);
            open_add(&mut studio);
            pick_under(&mut studio, "Shape", shape);
            studio.wait_for_picture();
            if at == 230 || at == 250 {
                studio.inspector(|i, _, cx| i.show(Tab::Drawing, cx));
                away(&mut studio);
                let kind = if at == 230 { "3-rectangle" } else { "4-arrow" };
                take(&mut studio, &format!("{kind}-{name}"));
            }
        }
        let made = drawings(&mut studio);
        select(&mut studio, &made[4..6]);
        away(&mut studio);
        take(&mut studio, &format!("5-step-and-highlighter-{name}"));
        let mut other = document(&mut studio).annotations[1].shape.clone();
        other.opacity = 0.5;
        if let ShapeKind::Geo(props) = &mut other.kind {
            props.swatch = Swatch::by_id("blue").unwrap();
            props.stroke_width *= 2.;
        }
        let set = AnnotationSet {
            shape: Some((&other).into()),
            ..AnnotationSet::new(document(&mut studio).annotations[1].id)
        };
        studio.apply([set.into()]);
        select(&mut studio, &made);
        away(&mut studio);
        take(&mut studio, &format!("6-several-mixed-{name}"));
        scroll_down(&mut studio);
        take(&mut studio, &format!("6-several-mixed-end-{name}"));

        seek(&mut studio, 420);
        open_add(&mut studio);
        studio.pick("Title");
        until_typing(&mut studio);
        take(&mut studio, &format!("7-title-added-{name}"));
        typed(&mut studio, "What is new");
        studio.inspector(|i, _, cx| i.show(Tab::Title, cx));
        away(&mut studio);
        take(&mut studio, &format!("8-title-{name}"));
        scroll_down(&mut studio);
        studio.inspector(|i, window, cx| {
            let last = i.picked_slider(PickedKnob::TitleStrength);
            let focus = last.focus_handle(cx);
            window.focus(&focus, cx);
        });
        for _ in 0..3 {
            studio.key("shift-tab");
        }
        take(&mut studio, &format!("8-title-end-focus-{name}"));

        studio.apply([
            mask_over(500..560, rect(0.1, 0.1, 0.3, 0.3), MaskEffect::PIXELATE),
            shows(beside(&recording, "Logo.png"), 480, 90),
        ]);
        let text = on(&mut studio, made[0], 210);
        studio.right_click(text);
        studio.key("down");
        take(&mut studio, &format!("9-menu-{name}"));
        studio.key("escape");

        let document = document(&mut studio);
        let mut every = vec![made[0], Item::Clip(document.clips[0].id)];
        every.push(Item::Mask(document.masks[0].id));
        every.push(Item::Image(images(&mut studio)[0].id));
        every.extend(titles(&mut studio));
        select(&mut studio, &every);
        studio.inspector(|i, _, cx| i.show(Tab::Drawing, cx));
        away(&mut studio);
        take(&mut studio, &format!("10-every-tab-{name}"));
        studio.inspector(|i, _, cx| i.show(Tab::Background, cx));
        take(&mut studio, &format!("10-every-tab-widest-{name}"));
        studio.begin_crop();
        take(&mut studio, &format!("10-every-tab-crop-{name}"));
        studio.inspector(|i, _, cx| i.show(Tab::Background, cx));
        take(&mut studio, &format!("10-every-tab-crop-widest-{name}"));
        studio.cropping(|c, cx| c.done(cx));
        studio.inspector(|i, _, cx| i.show(Tab::Drawing, cx));
        let track = on_track(&mut studio, "Text & Drawings");
        studio.click(track, NONE);
        for _ in 0..4 {
            studio.key("tab");
        }
        studio.key("right");
        take(&mut studio, &format!("11-keyboard-focus-{name}"));
        let rectangle = on(&mut studio, made[1], 260);
        studio.press(rectangle);
        studio.hold(along(rectangle, -90.), ALT);
        take(&mut studio, &format!("12-moving-{name}"));
        studio.key("escape");
        studio.release(rectangle);
        studio.end();

        let mut studio = open(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        seek(&mut studio, 60);
        open_add(&mut studio);
        studio.pick("Text");
        typed(&mut studio, "A long note that says what happens");
        studio.inspector(|i, _, cx| i.show(Tab::Drawing, cx));
        until_fonts(&mut studio);
        away(&mut studio);
        take(&mut studio, &format!("13-smallest-{name}"));
        studio.end();
    }
}
