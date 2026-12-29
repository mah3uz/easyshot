use crate::canvas_pin::{go, on_picture, style};
use crate::canvas_placed::{frame, mask_over, painted, rect, white, zoom_in};
use crate::inspector::{last_step, undo_steps};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, NONE, selected};
use crate::timeline_marks::{double_click, frames};
use es_anno::{BundledText, Editor, Handle, PointerButton, PointerInfo, Viewport};
use es_geom::{PVec, Size};
use es_model::shape::*;
use es_model::studio::{MaskEffect, VideoAspect, VideoFit};
use es_model::{AnnotationDocument, StylePreset};
use es_studio::ops::{AnnotationAdd, CropSet, Op, Span, TitleCardAdd};
use es_studio_ui::Item;
use es_ui::text_edit::EditsText;
use gpui::{EntityInputHandler, Modifiers, Pixels, Point, point, px};
use serde_json::Value;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub const AT_REST: i64 = 20;
pub const ZOOMED_IN: i64 = 140;
pub const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..NONE
};

fn whole() -> Span {
    let source: es_model::studio::SourceId = "src_1".parse().unwrap();
    Span {
        source: source.into(),
        start: frames(10),
        end: frames(220),
    }
}

pub fn drawn(shape: &AnnoShape) -> Op {
    AnnotationAdd {
        range: whole(),
        shape: shape.clone(),
        fade_in: Some(frames(0)),
        fade_out: Some(frames(0)),
        r#as: None,
    }
    .into()
}

pub fn card(text: TextProps) -> Op {
    TitleCardAdd {
        range: whole(),
        text,
        fade_in: Some(frames(0)),
        fade_out: Some(frames(0)),
        r#as: None,
    }
    .into()
}

pub fn boxed(geo: GeoKind, fill: FillStyle, [x, y, w, h]: [f64; 4]) -> AnnoShape {
    let props = GeoProps {
        geo,
        fill,
        w,
        h,
        stroke_width: 2.,
        ..GeoProps::default()
    };
    AnnoShape::new(x, y, ShapeKind::Geo(props))
}

pub fn words(x: f64, y: f64, text: &str, font_size: f64) -> AnnoShape {
    let props = TextProps {
        text: text.into(),
        font_size,
        ..TextProps::default()
    };
    AnnoShape::new(x, y, ShapeKind::Text(props))
}

pub fn arrow(x: f64, y: f64, to: (f64, f64)) -> AnnoShape {
    let props = ArrowProps {
        end: PVec::new(to.0, to.1),
        stroke_width: 3.,
        ..ArrowProps::default()
    };
    AnnoShape::new(x, y, ShapeKind::Arrow(props))
}

pub fn highlighter(x: f64, y: f64) -> AnnoShape {
    let points = [(0., 0.), (60., 20.), (140., 60.)];
    let props = HighlighterProps {
        points: points.map(|(x, y)| PVec::new(x, y)).to_vec(),
        stroke_width: 16.,
        ..HighlighterProps::default()
    };
    AnnoShape::new(x, y, ShapeKind::Highlighter(props))
}

pub fn step(x: f64, y: f64, diameter: f64) -> AnnoShape {
    let props = NumberedProps {
        diameter,
        ..NumberedProps::default()
    };
    AnnoShape::new(x, y, ShapeKind::Numbered(props))
}

pub fn drawings(shapes: &[AnnoShape]) -> (Recording, Studio) {
    let recording = white();
    let mut studio = Studio::open(&recording);
    studio.apply([style(0., VideoAspect::Auto, VideoFit::Fit)]);
    studio.apply(shapes.iter().map(drawn));
    select(&mut studio, 0);
    go(&mut studio, AT_REST);
    (recording, studio)
}

fn item(studio: &mut Studio, index: usize) -> Item {
    studio.session(|s, _| Item::Annotation(s.document().unwrap().annotations[index].id))
}

pub fn select(studio: &mut Studio, index: usize) {
    let item = item(studio, index);
    studio.session(|s, cx| s.select([item], cx));
}

pub fn shape(studio: &mut Studio, index: usize) -> AnnoShape {
    studio.session(|s, _| s.document().unwrap().annotations[index].shape.clone())
}

fn text(studio: &mut Studio) -> String {
    match shape(studio, 0).kind {
        ShapeKind::Text(props) => props.text,
        other => panic!("{other:?}"),
    }
}

/// The image editor with the shape on an image as large as the video, seen as the preview shows it.
fn image_editor(studio: &mut Studio, shape: &AnnoShape) -> Editor {
    let place = studio.update(|this, _, cx| this.canvas().read(cx).place().unwrap());
    let model = AnnotationDocument {
        shapes: vec![shape.clone()],
        ..Default::default()
    };
    let words = Box::new(BundledText::installed());
    let mut editor = Editor::new(model, words, &StylePreset::default());
    editor.set_viewport(Viewport {
        origin: es_geom::Point::new(place.origin.x.into(), place.origin.y.into()),
        scale: f64::from(place.size.width) / 640.,
        image_size: Size::new(640., 360.),
    });
    editor.select_all();
    editor
}

pub fn pointer(editor: &Editor, at: Point<Pixels>, shift: bool) -> PointerInfo {
    let screen = es_geom::Point::new(at.x.into(), at.y.into());
    PointerInfo {
        screen,
        page: editor.viewport().screen_to_page(screen),
        shift,
        alt: false,
        ctrl: false,
        is_pen: false,
        pressure: 0.5,
        click_count: 1,
        button: PointerButton::Primary,
    }
}

fn on_screen(editor: &Editor, page: PVec) -> Point<Pixels> {
    let at = editor
        .viewport()
        .page_to_screen(es_geom::Point::new(page.x, page.y));
    point(px(at.x as f32), px(at.y as f32))
}

fn drag(studio: &mut Studio, from: Point<Pixels>, by: Point<Pixels>, keys: Modifiers) {
    studio.press(from);
    studio.hold(from + by / 2., keys);
    studio.hold(from + by, keys);
    studio.release(from + by);
}

pub fn is_like(got: &Value, wanted: &Value) -> bool {
    match (got, wanted) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 0.02
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_like(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| is_like(v, w)))
        }
        _ => got == wanted,
    }
}

fn drags_alike(studio: &mut Studio, handle: Option<Handle>, by: (f32, f32), shift: bool) {
    let before = shape(studio, 0);
    let mut editor = image_editor(studio, &before);
    let from = match handle {
        Some(handle) => on_screen(&editor, editor.handle_point(handle).unwrap()),
        None if before.is_arrow() => {
            let end = |handle| editor.handle_point(handle).unwrap();
            let (start, end) = (end(Handle::ArrowStart), end(Handle::ArrowEnd));
            on_screen(&editor, PVec::lrp(start, end, 0.25))
        }
        None => on_screen(&editor, editor.selection_bounds().unwrap().page_center()),
    };
    let by = point(px(by.0), px(by.1));
    editor.pointer_down(pointer(&editor, from, false));
    editor.pointer_move(pointer(&editor, from + by, shift));
    editor.pointer_up(pointer(&editor, from + by, shift));
    let wanted = editor.doc().shape(before.id).unwrap().clone();
    assert_ne!(wanted, before, "the image editor changed it");

    let steps = undo_steps(studio);
    drag(studio, from, by, Modifiers { shift, ..ALT });
    let got = shape(studio, 0);
    let json = |shape: &AnnoShape| serde_json::to_value(shape).unwrap();
    assert!(
        is_like(&json(&got), &json(&wanted)),
        "{handle:?}: {got:?} is not {wanted:?}"
    );
    assert_eq!(undo_steps(studio), steps + 1, "{handle:?} is one step");
}

#[test]
fn a_drawing_is_moved_and_sized_as_in_the_image_editor() {
    needs_gpu!("a_drawing_is_moved_and_sized_as_in_the_image_editor");
    let hollow = |geo| boxed(geo, FillStyle::None, [200., 100., 140., 90.]);
    let shapes = [
        (hollow(GeoKind::Rectangle), "Rectangle"),
        (hollow(GeoKind::Ellipse), "Ellipse"),
        (highlighter(200., 100.), "Highlighter"),
        (step(250., 120., 80.), "Numbered Step"),
        (words(180., 100., "Some words here", 32.), "Text"),
    ];
    for (shape, name) in shapes {
        let (_recording, mut studio) = drawings(std::slice::from_ref(&shape));
        drags_alike(&mut studio, None, (40., 24.), false);
        assert_eq!(last_step(&mut studio), Some(format!("Move {name}")));
        drags_alike(&mut studio, None, (40., 9.), true);
        drags_alike(&mut studio, Some(Handle::BottomRight), (36., 20.), false);
        assert_eq!(last_step(&mut studio), Some(format!("Resize {name}")));
        drags_alike(&mut studio, Some(Handle::TopLeft), (-20., 12.), true);
        if name != "Numbered Step" {
            drags_alike(&mut studio, Some(Handle::Right), (30., 4.), false);
        }
        studio.end();
    }
}

#[test]
fn a_drawn_text_gets_wider_by_a_side_and_larger_by_a_corner() {
    needs_gpu!("a_drawn_text_gets_wider_by_a_side_and_larger_by_a_corner");
    let (_recording, mut studio) = drawings(&[words(180., 100., "Some words here", 32.)]);
    let props = |studio: &mut Studio| match shape(studio, 0).kind {
        ShapeKind::Text(props) => props,
        other => panic!("{other:?}"),
    };
    let side = frame(&mut studio).unwrap();
    let side = point(side.right(), side.center().y);
    drag(&mut studio, side, point(px(-60.), px(0.)), ALT);
    let wrapped = props(&mut studio);
    assert!(
        !wrapped.auto_size && wrapped.font_size == 32.,
        "{wrapped:?}"
    );
    let corner = frame(&mut studio).unwrap().bottom_right();
    drag(&mut studio, corner, point(px(50.), px(50.)), ALT);
    let larger = props(&mut studio);
    assert!(larger.font_size > 36., "{larger:?}");
    studio.end();
}

fn ends(studio: &mut Studio) -> Vec<Point<Pixels>> {
    studio.app.settle();
    studio.update(|this, _, cx| this.pin().read(cx).placed_ends(cx))
}

fn angle(studio: &mut Studio) -> f64 {
    let ShapeKind::Arrow(props) = shape(studio, 0).kind else {
        panic!("not an arrow");
    };
    let along = PVec::sub(props.end, props.start);
    along.y.atan2(along.x).to_degrees()
}

#[test]
fn a_drawn_arrow_is_held_by_its_ends_and_its_bend() {
    needs_gpu!("a_drawn_arrow_is_held_by_its_ends_and_its_bend");
    let (_recording, mut studio) = drawings(&[arrow(150., 80., (240., 160.))]);
    assert_eq!(frame(&mut studio), None, "no frame around it");
    assert_eq!(ends(&mut studio).len(), 3);
    drags_alike(&mut studio, Some(Handle::ArrowEnd), (30., -44.), false);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Resize Arrow"));
    drags_alike(&mut studio, Some(Handle::ArrowStart), (-20., 33.), false);
    drags_alike(&mut studio, None, (0., 40.), false);
    drags_alike(&mut studio, Some(Handle::ArrowMiddle), (-20., 33.), false);

    let end = ends(&mut studio)[2];
    drag(
        &mut studio,
        end,
        point(px(9.), px(50.)),
        Modifiers { alt: true, ..SHIFT },
    );
    let steps = angle(&mut studio) / 15.;
    assert!((steps - steps.round()).abs() < 1e-6, "{steps} steps of 15");
    studio.end();
}

#[test]
fn a_thin_drawn_arrow_is_hit_on_its_line_and_nowhere_else() {
    needs_gpu!("a_thin_drawn_arrow_is_hit_on_its_line_and_nowhere_else");
    let (_recording, mut studio) = drawings(&[
        boxed(
            GeoKind::Rectangle,
            FillStyle::Solid,
            [320., 60., 200., 240.],
        ),
        arrow(100., 60., (400., 240.)),
        boxed(GeoKind::Rectangle, FillStyle::None, [40., 20., 560., 320.]),
    ]);
    let items = [0, 1, 2].map(|i| item(&mut studio, i));
    let mut click = |x: f32, y: f32| {
        studio.session(|s, cx| s.select([], cx));
        let at = on_picture(&mut studio, x / 640., y / 360.);
        studio.click(at, NONE);
        selected(&mut studio)
    };
    assert_eq!(click(200., 120.), [items[1]], "on its line");
    assert_eq!(
        click(200., 260.),
        [],
        "in its rectangle, and in a hollow one"
    );
    assert_eq!(click(400., 240.), [items[1]], "above what is under it");
    assert_eq!(click(500., 90.), [items[0]], "beside it");
    assert_eq!(click(40., 200.), [items[2]], "the edge of a hollow one");
    studio.end();
}

#[test]
fn a_drawn_frame_sits_on_what_is_painted() {
    needs_gpu!("a_drawn_frame_sits_on_what_is_painted");
    let filled = boxed(GeoKind::Rectangle, FillStyle::Solid, [160., 90., 160., 90.]);
    let (_recording, mut studio) = drawings(&[filled]);
    let sits = |studio: &mut Studio, at: i64, what: &str| {
        go(studio, at);
        let (frame, ink) = (
            frame(studio).unwrap(),
            painted(studio, |[_, green, red]| red > 200 && green < 128),
        );
        let away = (frame.origin - ink.origin)
            .magnitude()
            .max((frame.bottom_right() - ink.bottom_right()).magnitude());
        assert!(away < 2.5, "{what}: {frame:?} is not on {ink:?}");
    };
    sits(&mut studio, AT_REST + 1, "at rest");
    let crop = rect(0.1, 0.1, 0.8, 0.8);
    studio.apply([Op::from(CropSet { rect: Some(crop) })]);
    sits(&mut studio, AT_REST + 2, "cropped");
    studio.key("ctrl-z");
    zoom_in(&mut studio);
    sits(&mut studio, ZOOMED_IN, "in a zoom");

    let from = frame(&mut studio).unwrap().center();
    let to = on_picture(&mut studio, 0.6, 0.4);
    drag(&mut studio, from, to - from, ALT);
    assert!((frame(&mut studio).unwrap().center() - to).magnitude() < 1.5);
    sits(&mut studio, ZOOMED_IN + 1, "moved in a zoom");
    studio.end();
}

#[test]
fn a_drawn_frame_sits_on_what_is_painted_in_a_tall_frame() {
    needs_gpu!("a_drawn_frame_sits_on_what_is_painted_in_a_tall_frame");
    let filled = boxed(GeoKind::Rectangle, FillStyle::Solid, [160., 90., 160., 90.]);
    let (_recording, mut studio) = drawings(&[filled]);
    studio.apply([style(0.1, VideoAspect::NineSixteen, VideoFit::Fit)]);
    go(&mut studio, AT_REST + 1);
    let frame = frame(&mut studio).unwrap();
    // With padding of a tenth, the video is 0.8 of the width and 0.8 * 81 / 256 of the height.
    let high = 0.8 * 81. / 256.;
    let start = on_picture(&mut studio, 0.1 + 0.8 * 0.25, 0.5 - high / 4.);
    assert!(
        (frame.origin - start).magnitude() < 2.,
        "{frame:?} {start:?}"
    );
    studio.end();
}

#[test]
fn a_drawing_snaps_to_the_frame_and_escape_puts_it_back() {
    needs_gpu!("a_drawing_snaps_to_the_frame_and_escape_puts_it_back");
    let hollow = boxed(GeoKind::Rectangle, FillStyle::None, [200., 100., 140., 90.]);
    let (_recording, mut studio) = drawings(std::slice::from_ref(&hollow));
    let steps = undo_steps(&mut studio);
    let from = frame(&mut studio).unwrap().center();
    let middle = on_picture(&mut studio, 0.5, 0.5);
    studio.press(from);
    studio.hold(middle + point(px(4.), px(-3.)), NONE);
    let away = (frame(&mut studio).unwrap().center() - middle).magnitude();
    assert!(away < 0.5, "{away} from the middle");
    studio.key("escape");
    studio.release(middle);
    assert_eq!(shape(&mut studio, 0), hollow);
    assert_eq!(undo_steps(&mut studio), steps);

    studio.key("right");
    studio.key("shift-down");
    let moved = shape(&mut studio, 0);
    let by = (moved.x - hollow.x, moved.y - hollow.y);
    // The frame is three times as large as the video.
    assert!(
        (by.0 - 2. / 3.).abs() < 1e-3 && (by.1 - 20. / 3.).abs() < 1e-3,
        "{by:?}"
    );
    assert_eq!(undo_steps(&mut studio), steps + 1);
    studio.end();
}

pub fn is_typing(studio: &mut Studio) -> bool {
    studio.update(|this, _, cx| this.pin().read(cx).text_edit().is_some())
}

fn write(studio: &mut Studio, keys: &[&'static str]) {
    for key in keys {
        studio.type_key(key);
    }
}

#[test]
fn a_drawn_text_is_edited_on_the_picture_in_one_step() {
    needs_gpu!("a_drawn_text_is_edited_on_the_picture_in_one_step");
    let (_recording, mut studio) = drawings(&[words(180., 100., "Some words", 32.)]);
    let steps = undo_steps(&mut studio);
    let middle = frame_middle(&mut studio);
    studio.click(middle, NONE);
    studio.type_key("enter");
    assert!(is_typing(&mut studio));
    let at = studio.playback(|p, _| p.frame());
    write(&mut studio, &["space", "s", "c", "backspace", "left", "x"]);
    assert_eq!(text(&mut studio), "Some words xs");
    assert_eq!(
        studio.playback(|p, _| (p.frame(), p.is_playing())),
        (at, false)
    );
    write(&mut studio, &["ctrl-z", "ctrl-z"]);
    assert_eq!(
        text(&mut studio),
        "Some words sc",
        "undo is inside the text"
    );
    write(&mut studio, &["ctrl-shift-z", "end", "shift-left", "o"]);
    assert_eq!(text(&mut studio), "Some words o");
    studio.key("escape");
    assert!(!is_typing(&mut studio));
    assert_eq!(selected(&mut studio).len(), 1, "it stays selected");
    assert_eq!(undo_steps(&mut studio), steps + 1);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Edit Text"));
    studio.key("ctrl-z");
    assert_eq!(text(&mut studio), "Some words");
    studio.end();
}

pub fn frame_middle(studio: &mut Studio) -> Point<Pixels> {
    frame(studio).unwrap().center()
}

#[test]
fn a_drawn_text_left_empty_is_put_back() {
    needs_gpu!("a_drawn_text_left_empty_is_put_back");
    let before = words(180., 100., "Some words", 32.);
    let (_recording, mut studio) = drawings(std::slice::from_ref(&before));
    let steps = undo_steps(&mut studio);
    let middle = frame_middle(&mut studio);
    double_click(&mut studio, middle);
    assert!(is_typing(&mut studio));
    write(&mut studio, &["ctrl-a", "delete"]);
    assert_eq!(text(&mut studio), "");
    assert!(is_typing(&mut studio), "an empty text can be typed in");
    let outside = on_picture(&mut studio, 0.05, 0.9);
    studio.click(outside, NONE);
    assert!(!is_typing(&mut studio), "a click outside ends it");
    assert_eq!(shape(&mut studio, 0), before);
    assert_eq!(undo_steps(&mut studio), steps);

    double_click(&mut studio, middle);
    write(&mut studio, &["ctrl-a", "a"]);
    studio.click(outside, NONE);
    assert_eq!(text(&mut studio), "a");
    assert_eq!(undo_steps(&mut studio), steps + 1);
    studio.end();
}

#[test]
fn composing_in_a_drawn_text_is_one_undo_inside() {
    needs_gpu!("composing_in_a_drawn_text_is_one_undo_inside");
    let (_recording, mut studio) = drawings(&[words(180., 100., "a", 32.)]);
    let middle = frame_middle(&mut studio);
    double_click(&mut studio, middle);
    studio.key("end");
    let compose = |studio: &mut Studio, text: &'static str, is_done: bool| {
        studio.update(|this, window, cx| {
            this.pin().clone().update(cx, |pin, cx| match is_done {
                true => pin.replace_text_in_range(None, text, window, cx),
                false => pin.replace_and_mark_text_in_range(None, text, None, window, cx),
            });
        });
    };
    compose(&mut studio, "n", false);
    compose(&mut studio, "ni", false);
    assert_eq!(text(&mut studio), "ani");
    compose(&mut studio, "你", true);
    assert_eq!(text(&mut studio), "a你");
    studio.key("ctrl-z");
    assert_eq!(text(&mut studio), "a");
    studio.end();
}

#[test]
fn undo_from_elsewhere_ends_the_typing_in_a_drawn_text() {
    needs_gpu!("undo_from_elsewhere_ends_the_typing_in_a_drawn_text");
    let (_recording, mut studio) = drawings(&[words(180., 100., "Some words", 32.)]);
    let middle = frame_middle(&mut studio);
    double_click(&mut studio, middle);
    write(&mut studio, &["end", "x"]);
    studio.session(|s, cx| s.undo(cx));
    assert!(!is_typing(&mut studio));
    write(&mut studio, &["left"]);
    assert_eq!(text(&mut studio), "Some words");
    studio.end();
}

#[test]
fn a_placed_title_card_has_no_frame_and_only_its_words_are_edited() {
    needs_gpu!("a_placed_title_card_has_no_frame_and_only_its_words_are_edited");
    let recording = white();
    let mut studio = Studio::open(&recording);
    let props = TextProps {
        text: "Chapter".into(),
        font_size: 96.,
        ..TextProps::default()
    };
    studio.apply([
        mask_over(10..220, rect(0.4, 0.4, 0.2, 0.2), MaskEffect::BLUR),
        card(props.clone()),
    ]);
    go(&mut studio, AT_REST);
    let at = on_picture(&mut studio, 0.5, 0.5);
    studio.click(at, NONE);
    let id = studio.session(|s, _| s.document().unwrap().title_cards[0].id);
    assert_eq!(
        selected(&mut studio),
        [Item::TitleCard(id)],
        "over the mask"
    );
    assert_eq!(frame(&mut studio), None);
    drag(&mut studio, at, point(px(60.), px(40.)), NONE);
    let text = |studio: &mut Studio| {
        studio.session(|s, _| s.document().unwrap().title_cards[0].text.clone())
    };
    assert_eq!(text(&mut studio), props, "a drag does nothing");
    double_click(&mut studio, at);
    write(&mut studio, &["end", "space", "2", "escape"]);
    let wanted = TextProps {
        text: "Chapter 2".into(),
        ..props
    };
    assert_eq!(text(&mut studio), wanted);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Edit Title Card"));
    studio.end();
}
