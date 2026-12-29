use crate::canvas_drawings::{arrow, boxed, card, drawn, highlighter, select, step, words};
use crate::canvas_pin::{go, on_picture, style};
use crate::canvas_placed::{frame, zoom_in};
use crate::inspector_looks::{MODES, open, take};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::NONE;
use crate::timeline_marks::double_click;
use es_model::shape::{FillStyle, GeoKind, TextProps};
use es_model::studio::{VideoAspect, VideoFit};
use gpui::{point, px};

fn away(studio: &mut Studio) {
    studio.move_to(point(px(320.), px(60.)), false);
}

#[test]
#[ignore = "makes pictures to look at"]
fn drawings_on_the_picture() {
    if gpu("drawings_on_the_picture").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let video = "color=0xe9edf2:s=640x360:r=30,drawgrid=w=80:h=45:t=1:c=gray@0.4";
        let recording = Recording::made_of(
            "Recording 2026-02-03 of the settings window.easyshotrec",
            &["-f", "lavfi", "-i", video, "-t", "8"],
        );
        let mut studio = open(&recording, mode, 1440., 900.);
        studio.apply([style(0., VideoAspect::Auto, VideoFit::Fit)]);
        let long = "A longer note that says what to press first";
        studio.apply(
            [
                boxed(GeoKind::Rectangle, FillStyle::None, [40., 40., 150., 90.]),
                boxed(GeoKind::Ellipse, FillStyle::None, [230., 40., 130., 90.]),
                highlighter(420., 50.),
                step(60., 170., 44.),
                words(150., 180., long, 18.),
                arrow(80., 320., (260., -70.)),
                arrow(420., 300., (150., 0.)),
            ]
            .iter()
            .map(drawn),
        );
        go(&mut studio, 20);
        away(&mut studio);
        take(&mut studio, &format!("0-nothing-selected-{name}"));
        let kinds = [
            "rectangle",
            "ellipse",
            "highlighter",
            "step",
            "text",
            "arrow",
            "flat-arrow",
        ];
        for (i, kind) in kinds.iter().enumerate() {
            select(&mut studio, i);
            away(&mut studio);
            take(&mut studio, &format!("{}-{kind}-{name}", i + 1));
        }
        select(&mut studio, 0);
        let around = frame(&mut studio).unwrap();
        studio.click(around.center(), NONE);
        away(&mut studio);
        studio.key("right");
        take(&mut studio, &format!("8-with-the-keyboard-{name}"));

        select(&mut studio, 4);
        let text = frame(&mut studio).unwrap().center();
        double_click(&mut studio, text);
        studio.key("end");
        take(&mut studio, &format!("9-typing-{name}"));
        studio.key("end");
        studio.app.screenshot(&format!("9-typing-{name}"));
        for _ in 0..5 {
            studio.key("shift-left");
        }
        take(&mut studio, &format!("10-words-selected-{name}"));
        studio.key("escape");
        double_click(&mut studio, text);
        studio.key("ctrl-a");
        studio.key("delete");
        take(&mut studio, &format!("11-typing-in-an-empty-text-{name}"));
        studio.key("end");
        studio
            .app
            .screenshot(&format!("11-typing-in-an-empty-text-{name}"));
        studio.key("escape");

        select(&mut studio, 5);
        studio.apply([style(0.08, VideoAspect::NineSixteen, VideoFit::Fit)]);
        go(&mut studio, 21);
        away(&mut studio);
        take(&mut studio, &format!("12-tall-with-padding-{name}"));
        studio.key("ctrl-z");

        zoom_in(&mut studio);
        select(&mut studio, 0);
        away(&mut studio);
        take(&mut studio, &format!("13-in-a-zoom-{name}"));

        studio.apply([card(TextProps {
            text: "Setting up the project\nfor the first time".into(),
            font_size: 84.,
            ..TextProps::default()
        })]);
        go(&mut studio, 22);
        let middle = on_picture(&mut studio, 0.5, 0.5);
        studio.click(middle, NONE);
        away(&mut studio);
        take(&mut studio, &format!("14-title-card-{name}"));
        double_click(&mut studio, middle);
        studio.key("ctrl-a");
        take(&mut studio, &format!("15-title-card-words-{name}"));
        studio.end();
    }
}
