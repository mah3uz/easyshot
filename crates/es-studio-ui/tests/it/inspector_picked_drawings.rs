use crate::canvas_drawings::{arrow, boxed, card, drawn, highlighter, step, words};
use crate::canvas_placed::white;
use crate::inspector::{last_step, tall, undo_steps};
use crate::inspector_picked_sounds::{select, slide, words as amount};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::seek;
use crate::timeline_drawings::{drawings, is_typing, titles, until_fonts, until_typing};
use crate::timeline_masks::{open_add, pick_under};
use crate::timeline_sounds::document;
use es_model::shape::{FillStyle, GeoKind};
use es_model::{
    AnnoShape, Arrowhead, DashStyle, FontFamily, ShapeKind, Swatch, TextAlign, TextProps,
};
use es_studio::ops::Op;
use es_studio_ui::Item;
use es_studio_ui::inspector::{PickedKnob, Tab};
use es_ui::components::drawing::{FontPicked, SizePicked};
use gpui::Focusable;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

fn with(ops: impl IntoIterator<Item = Op>) -> (Recording, Studio) {
    let recording = white();
    let mut studio = tall(&recording);
    studio.apply(ops);
    (recording, studio)
}
fn show(studio: &mut Studio, items: &[Item], tab: Tab) {
    select(studio, items);
    studio.inspector(|i, _, cx| i.show(tab, cx));
    studio.app.settle();
}

/// The control that many stops of the Tab key before the last slider.
fn before(studio: &mut Studio, knob: PickedKnob, stops: usize) {
    studio.inspector(|i, window, cx| {
        let focus = i.picked_slider(knob).focus_handle(cx);
        window.focus(&focus, cx);
    });
    for _ in 0..stops {
        studio.key("shift-tab");
    }
}

fn shapes(studio: &mut Studio) -> Vec<AnnoShape> {
    let drawings = document(studio).annotations.into_iter();
    drawings.map(|a| a.shape).collect()
}

fn text_of(shape: &AnnoShape) -> TextProps {
    match &shape.kind {
        ShapeKind::Text(props) => props.clone(),
        other => panic!("{other:?}"),
    }
}

fn arrow_of(shape: &AnnoShape) -> es_model::ArrowProps {
    match &shape.kind {
        ShapeKind::Arrow(props) => props.clone(),
        other => panic!("{other:?}"),
    }
}

fn rectangle() -> AnnoShape {
    boxed(GeoKind::Rectangle, FillStyle::None, [200., 100., 140., 90.])
}

fn after_red() -> Swatch {
    Swatch::by_id("orange").unwrap()
}

fn is_one_step(studio: &mut Studio, steps: &mut usize, name: &str) {
    *steps += 1;
    assert_eq!(last_step(studio).as_deref(), Some(name));
    assert_eq!(undo_steps(studio), *steps, "{name}");
}

#[test]
fn each_option_of_a_drawing_is_one_step() {
    needs_gpu!("each_option_of_a_drawing_is_one_step");
    let (_recording, mut studio) =
        with([drawn(&rectangle()), drawn(&arrow(150., 80., (240., 160.)))]);
    let all = drawings(&mut studio);
    let mut steps = undo_steps(&mut studio);
    let last = PickedKnob::DrawingOpacity;
    show(&mut studio, &all[..1], Tab::Drawing);

    before(&mut studio, last, 1);
    studio.key("right");
    is_one_step(&mut studio, &mut steps, "Change Drawing Style");
    let width = shapes(&mut studio)[0].stroke_width();
    before(&mut studio, last, 1);
    studio.key("right");
    is_one_step(&mut studio, &mut steps, "Change Drawing Style");
    assert!(shapes(&mut studio)[0].stroke_width() > width);
    before(&mut studio, last, 4);
    studio.key("right");
    is_one_step(&mut studio, &mut steps, "Change Color");
    assert_eq!(shapes(&mut studio)[0].swatch(), Some(&after_red()));
    before(&mut studio, last, 2);
    studio.key("right");
    is_one_step(&mut studio, &mut steps, "Change Drawing Style");
    let ShapeKind::Geo(props) = shapes(&mut studio).remove(0).kind else {
        panic!("not a rectangle");
    };
    assert_eq!(props.fill, FillStyle::Solid);
    before(&mut studio, last, 1);
    studio.key("left");
    is_one_step(&mut studio, &mut steps, "Change Drawing Style");
    slide(&mut studio, last, &[0.9, 0.7, 0.5]);
    is_one_step(&mut studio, &mut steps, "Change Opacity");
    assert!((shapes(&mut studio)[0].opacity - 0.5).abs() < 0.03);

    show(&mut studio, &all[1..], Tab::Drawing);
    before(&mut studio, last, 3);
    studio.key("right");
    is_one_step(&mut studio, &mut steps, "Change Drawing Style");
    assert_eq!(arrow_of(&shapes(&mut studio)[1]).dash, DashStyle::Dashed);
    before(&mut studio, last, 2);
    for key in ["enter", "down", "down", "enter"] {
        studio.key(key);
    }
    is_one_step(&mut studio, &mut steps, "Change Drawing Style");
    let start = arrow_of(&shapes(&mut studio)[1]).arrowhead_start;
    assert_ne!(start, Arrowhead::None);
    studio.end();
}

#[test]
fn each_option_of_a_text_and_of_a_title_is_one_step() {
    needs_gpu!("each_option_of_a_text_and_of_a_title_is_one_step");
    let (_recording, mut studio) = with([
        drawn(&words(180., 100., "Press here", 32.)),
        card(TextProps {
            text: "New".into(),
            fill: Some(Swatch::black()),
            ..TextProps::default()
        }),
    ]);
    let texts = [drawings(&mut studio), titles(&mut studio)].concat();
    let mut steps = undo_steps(&mut studio);
    for (i, tab, name) in [
        (0, Tab::Drawing, "Change Drawing Style"),
        (1, Tab::Title, "Change Title Style"),
    ] {
        show(&mut studio, &texts[i..=i], tab);
        until_fonts(&mut studio);
        let text = |studio: &mut Studio| match i {
            0 => text_of(&shapes(studio)[0]),
            _ => document(studio).title_cards[0].text.clone(),
        };
        // The video is 360 high, so a size counts a third of what it would at 1080.
        let scale = if i == 0 { 1. / 3. } else { 1. };
        let size = studio.inspector(|i, _, _| i.text_size().clone());
        studio.update(|_, _, cx| size.update(cx, |_, cx| cx.emit(SizePicked(60.))));
        is_one_step(&mut studio, &mut steps, name);
        assert!((text(&mut studio).font_size - 60. * scale).abs() < 1e-6);
        let fonts = studio.inspector(|i, _, _| i.fonts().unwrap().clone());
        let serif = FontFamily::System("DejaVu Serif".into());
        let picked = FontPicked(serif.clone());
        studio.update(|_, _, cx| fonts.update(cx, |_, cx| cx.emit(picked)));
        is_one_step(&mut studio, &mut steps, name);
        assert_eq!(text(&mut studio).font_family, serif);

        let last = match tab {
            Tab::Title => PickedKnob::TitleStrength,
            _ => PickedKnob::DrawingOpacity,
        };
        before(&mut studio, last, 4);
        studio.key("right");
        is_one_step(&mut studio, &mut steps, name);
        assert_ne!(text(&mut studio).align, TextAlign::Start);
        before(&mut studio, last, 7);
        studio.key("enter");
        is_one_step(&mut studio, &mut steps, name);
        assert_ne!(text(&mut studio).is_bold, TextProps::default().is_bold);
        before(&mut studio, last, 2);
        studio.key("right");
        is_one_step(&mut studio, &mut steps, name);
        let behind = match tab {
            Tab::Title => Swatch::by_id("red").unwrap(),
            _ => Swatch::black(),
        };
        assert_eq!(text(&mut studio).fill, Some(behind));
    }
    studio.end();
}

#[test]
fn a_title_keeps_how_strong_its_background_is_in_another_colour() {
    needs_gpu!("a_title_keeps_how_strong_its_background_is_in_another_colour");
    let (_recording, mut studio) = with([card(TextProps {
        text: "New".into(),
        fill: Some(Swatch::black()),
        ..TextProps::default()
    })]);
    let all = titles(&mut studio);
    let mut steps = undo_steps(&mut studio);
    show(&mut studio, &all, Tab::Title);
    let knob = PickedKnob::TitleStrength;
    slide(&mut studio, knob, &[0.9, 0.5]);
    is_one_step(&mut studio, &mut steps, "Change Background Strength");
    let fill = |studio: &mut Studio| document(studio).title_cards[0].text.fill.clone();
    let strength = fill(&mut studio).unwrap().alpha;
    assert!((strength - 0.5).abs() < 0.03, "{strength}");
    before(&mut studio, knob, 2);
    studio.key("right");
    is_one_step(&mut studio, &mut steps, "Change Title Style");
    let red = Swatch {
        alpha: strength,
        ..Swatch::by_id("red").unwrap()
    };
    assert_eq!(fill(&mut studio), Some(red));
    before(&mut studio, knob, 3);
    studio.key("enter");
    assert_eq!(fill(&mut studio), None);
    studio.end();
}

#[test]
fn several_drawings_read_mixed_and_take_only_what_they_have() {
    needs_gpu!("several_drawings_read_mixed_and_take_only_what_they_have");
    let faint = AnnoShape {
        opacity: 0.4,
        ..step(250., 120., 80.)
    };
    let before_it = [rectangle(), highlighter(200., 100.), faint];
    let (_recording, mut studio) = with(before_it.iter().map(drawn));
    let all = drawings(&mut studio);
    show(&mut studio, &all, Tab::Drawing);
    assert_eq!(amount(&mut studio, PickedKnob::DrawingOpacity), "Mixed");
    let mut steps = undo_steps(&mut studio);
    before(&mut studio, PickedKnob::DrawingOpacity, 1);
    studio.key("right");
    is_one_step(&mut studio, &mut steps, "Change Drawing Style");
    let now = shapes(&mut studio);
    assert_ne!(now[0].stroke_width(), before_it[0].stroke_width());
    assert_eq!(now[2].stroke_width(), before_it[2].stroke_width());
    let twelve = now[1].stroke_width() / now[0].stroke_width();
    assert!((twelve - es_model::HIGHLIGHTER_WIDTH_FACTOR).abs() < 1e-6);
    before(&mut studio, PickedKnob::DrawingOpacity, 4);
    studio.key("right");
    is_one_step(&mut studio, &mut steps, "Change Color");
    let colours = shapes(&mut studio);
    assert!(colours.iter().all(|s| s.swatch() == Some(&after_red())));
    studio.end();
}

#[test]
fn the_next_drawing_has_the_last_colour_and_width() {
    needs_gpu!("the_next_drawing_has_the_last_colour_and_width");
    let recording = white();
    let mut studio = tall(&recording);
    seek(&mut studio, 30);
    let add = |studio: &mut Studio| {
        open_add(studio);
        pick_under(studio, "Shape", 0);
        studio.inspector(|i, _, cx| i.show(Tab::Drawing, cx));
        studio.app.settle();
    };
    add(&mut studio);
    let last = PickedKnob::DrawingOpacity;
    before(&mut studio, last, 1);
    studio.key("right");
    before(&mut studio, last, 4);
    studio.key("right");
    add(&mut studio);
    let made = shapes(&mut studio);
    assert_eq!(made[1].swatch(), Some(&after_red()));
    assert_eq!(made[1].stroke_width(), made[0].stroke_width());
    studio.end();
}

#[test]
fn edit_text_is_there_for_one_text_only() {
    needs_gpu!("edit_text_is_there_for_one_text_only");
    let (_recording, mut studio) = with([
        drawn(&words(180., 100., "Press here", 32.)),
        drawn(&rectangle()),
    ]);
    let all = drawings(&mut studio);
    show(&mut studio, &all[..1], Tab::Drawing);
    before(&mut studio, PickedKnob::DrawingOpacity, 0);
    for key in ["tab", "tab", "tab", "enter"] {
        studio.key(key);
    }
    until_typing(&mut studio);
    studio.key("escape");
    show(&mut studio, &all[1..], Tab::Drawing);
    before(&mut studio, PickedKnob::DrawingOpacity, 0);
    for key in ["tab", "tab", "tab", "enter"] {
        studio.key(key);
    }
    assert!(!is_typing(&mut studio));
    assert_eq!(drawings(&mut studio), all[..1], "that is its removal");
    studio.end();
}
