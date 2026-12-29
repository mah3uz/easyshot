#![allow(clippy::single_range_in_vec_init)]

use crate::canvas_drawings::{arrow, boxed, card, drawn, highlighter, step, words};
use crate::canvas_placed::frame as frame_on_the_picture;
use crate::inspector::{last_step, tall, undo_steps};
use crate::inspector_picked_sounds::select;
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, NONE, beside, frame, long, seek, selected};
use crate::timeline_marks::{frames, refused};
use crate::timeline_masks::{open_add, pick_under};
use crate::timeline_menus::{on_empty, on_track, opened, pick, under_the_tracks};
use crate::timeline_sounds::document;
use crate::timeline_zooms::cut;
use es_anno::{BundledText, Editor};
use es_geom::BBox;
use es_model::shape::{FillStyle, GeoKind};
use es_model::studio::{EditDocument, FrameRate, SourceSpan};
use es_model::{AnnoShape, AnnotationDocument, ShapeKind, StylePreset, TextProps};
use es_studio::ops::{Op, Span};
use es_studio_ui::Item;
use es_ui::text_edit::EditsText;
use gpui::{EntityInputHandler, Pixels, Point};
use std::ops::Range;
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const SHAPES: [&str; 6] = [
    "Rectangle",
    "Ellipse",
    "Line",
    "Arrow",
    "Highlighter",
    "Numbered Step",
];

pub fn drawings(studio: &mut Studio) -> Vec<Item> {
    let document = document(studio);
    let drawings = document.annotations.iter();
    drawings.map(|a| Item::Annotation(a.id)).collect()
}

pub fn titles(studio: &mut Studio) -> Vec<Item> {
    let document = document(studio);
    let titles = document.title_cards.iter();
    titles.map(|card| Item::TitleCard(card.id)).collect()
}

pub fn is_typing(studio: &mut Studio) -> bool {
    studio.update(|this, _, cx| this.pin().read(cx).text_edit().is_some())
}

pub fn until_typing(studio: &mut Studio) {
    for _ in 0..200 {
        if is_typing(studio) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(40));
    }
    panic!("nothing is typed in");
}

/// In the place of the words that are selected.
pub fn type_words(studio: &mut Studio, words: &str) {
    studio.update(|this, window, cx| {
        let pin = this.pin().clone();
        pin.update(cx, |pin, cx| {
            pin.replace_text_in_range(None, words, window, cx);
        });
    });
}

/// They are read beside the window, which takes a while with many of them.
pub fn until_fonts(studio: &mut Studio) {
    for _ in 0..500 {
        if studio.inspector(|i, _, _| i.fonts().is_some()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(40));
    }
    panic!("the fonts are not read");
}

fn shapes(studio: &mut Studio) -> Vec<AnnoShape> {
    let drawings = document(studio).annotations.into_iter();
    drawings.map(|a| a.shape).collect()
}

fn frames_of(span: &SourceSpan) -> Range<i64> {
    let frame = |t| FrameRate::FPS_30.nearest_frame(t);
    frame(span.start)..frame(span.end)
}

fn in_the_source(studio: &mut Studio) -> Vec<Range<i64>> {
    let EditDocument {
        annotations,
        title_cards,
        ..
    } = document(studio);
    let titles = title_cards.iter().map(|card| frames_of(&card.span));
    let drawings = annotations.iter().map(|a| frames_of(&a.span));
    drawings.chain(titles).collect()
}

/// The row of each and where it is, row by row.
fn shown(studio: &mut Studio) -> Vec<(usize, Vec<Range<i64>>)> {
    studio.timeline(|t, _| {
        let drawings = t.drawings().iter();
        drawings.map(|d| (d.level, d.on.places())).collect()
    })
}

fn titles_shown(studio: &mut Studio) -> Vec<(usize, Vec<Range<i64>>)> {
    studio.timeline(|t, _| {
        let titles = t.titles().iter();
        titles.map(|d| (d.level, d.on.places())).collect()
    })
}

pub fn on(studio: &mut Studio, item: Item, frame: i64) -> Point<Pixels> {
    let place = studio.timeline(|t, cx| t.piece_place(item, frame, cx));
    place.unwrap_or_else(|| panic!("{item:?} is not shown"))
}

fn drag(studio: &mut Studio, item: Item, inside: f32, from: i64, to: i64) {
    let from = beside(on(studio, item, from), inside);
    let to = beside(on(studio, item, to), inside);
    studio.press(from);
    studio.hold(to, ALT);
    studio.release(to);
}

pub fn add(studio: &mut Studio, row: &str) {
    open_add(studio);
    studio.pick(row);
}

fn add_shape(studio: &mut Studio, shape: usize) {
    open_add(studio);
    pick_under(studio, "Shape", shape);
}

fn over(op: Op, at: Range<i64>) -> Op {
    let range = Span {
        source: "src_1"
            .parse::<es_model::studio::SourceId>()
            .unwrap()
            .into(),
        start: frames(at.start),
        end: frames(at.end),
    };
    match op {
        Op::AnnotationAdd(mut add) => {
            add.range = range;
            add.into()
        }
        Op::TitleCardAdd(mut add) => {
            add.range = range;
            add.into()
        }
        other => other,
    }
}

fn title(words: &str) -> Op {
    card(TextProps {
        text: words.into(),
        ..TextProps::default()
    })
}

fn with(ops: impl IntoIterator<Item = (Op, Range<i64>)>) -> (Recording, Studio) {
    let recording = long(8);
    let mut studio = tall(&recording);
    let ops = ops.into_iter().map(|(op, frames)| over(op, frames));
    studio.apply(ops);
    (recording, studio)
}

fn rectangle() -> AnnoShape {
    boxed(GeoKind::Rectangle, FillStyle::None, [200., 100., 140., 90.])
}

fn bounds(shape: &AnnoShape) -> BBox {
    let model = AnnotationDocument {
        shapes: vec![shape.clone()],
        ..Default::default()
    };
    let words = Box::new(BundledText::bundled());
    let editor = Editor::new(model, words, &StylePreset::default());
    editor.doc().page_bounds(shape.id).unwrap()
}

#[test]
fn a_new_drawing_is_one_step_in_the_middle_with_its_frame() {
    needs_gpu!("a_new_drawing_is_one_step_in_the_middle_with_its_frame");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    for (i, name) in SHAPES.into_iter().enumerate() {
        seek(&mut studio, 60);
        add_shape(&mut studio, i);
        assert_eq!(shown(&mut studio), [(0, vec![60..150])], "{name}");
        assert_eq!(selected(&mut studio), drawings(&mut studio));
        assert_eq!(last_step(&mut studio), Some(format!("Add {name}")));
        assert_eq!(undo_steps(&mut studio), 1);
        let source = document(&mut studio).sources[0].clone();
        let shape = shapes(&mut studio).remove(0);
        let bounds = bounds(&shape);
        let middle = (bounds.x + bounds.w / 2., bounds.y + bounds.h / 2.);
        let wanted = (f64::from(source.width) / 2., f64::from(source.height) / 2.);
        let is_near = |a: f64, b: f64| (a - b).abs() < 2.;
        assert!(
            is_near(middle.0, wanted.0) && is_near(middle.1, wanted.1),
            "{name}: {middle:?}"
        );
        assert!(frame(&mut studio) > 60, "it is seen, after its fade");
        if !shape.is_arrow() {
            studio.wait_for_picture();
            assert!(frame_on_the_picture(&mut studio).is_some(), "{name}");
        }
        assert!(!is_typing(&mut studio));
        studio.key("ctrl-z");
        assert_eq!(shown(&mut studio), []);
    }
    studio.end();
}

#[test]
fn a_new_drawing_goes_over_a_cut_and_fits_before_the_end_of_the_video() {
    needs_gpu!("a_new_drawing_goes_over_a_cut_and_fits_before_the_end_of_the_video");
    let recording = long(8);
    let mut studio = tall(&recording);
    studio.apply([cut(90..120)]);
    seek(&mut studio, 60);
    add_shape(&mut studio, 0);
    assert_eq!(shown(&mut studio), [(0, vec![60..150])], "3 s are seen");
    assert_eq!(in_the_source(&mut studio), [60..180]);
    studio.apply([cut(130..160)]);
    assert_eq!(shown(&mut studio), [(0, vec![60..130])], "it follows a cut");
    studio.key("ctrl-z");
    studio.key("ctrl-z");
    seek(&mut studio, 180);
    add(&mut studio, "Title");
    assert_eq!(titles_shown(&mut studio), [(0, vec![180..210])]);
    studio.key("escape");
    studio.apply([cut(0..30)]);
    assert_eq!(titles_shown(&mut studio), [(0, vec![150..180])]);
    assert_eq!(refused(&mut studio), None);
    studio.end();
}

fn typed(studio: &mut Studio) -> (String, String) {
    let document = document(studio);
    let drawing = document
        .annotations
        .iter()
        .find_map(|a| match &a.shape.kind {
            ShapeKind::Text(props) => Some(props.text.clone()),
            _ => None,
        });
    let title = document.title_cards.first();
    let title = title.map(|card| card.text.text.clone());
    (drawing.unwrap_or_default(), title.unwrap_or_default())
}

#[test]
fn a_new_text_or_title_is_typed_in_and_undone_after_its_words() {
    needs_gpu!("a_new_text_or_title_is_typed_in_and_undone_after_its_words");
    let recording = long(8);
    let mut studio = tall(&recording);
    for (row, before, after) in [
        ("Text", ("Text", ""), ("New", "")),
        ("Title", ("", "Title"), ("", "New")),
    ] {
        seek(&mut studio, 30);
        add(&mut studio, row);
        until_typing(&mut studio);
        let words = |studio: &mut Studio| typed(studio);
        let is = |(a, b): (&str, &str)| (a.to_owned(), b.to_owned());
        assert_eq!(words(&mut studio), is(before));
        for key in ["N", "e", "w"] {
            type_words(&mut studio, key);
        }
        assert_eq!(words(&mut studio), is(after), "over the selected words");
        studio.key("escape");
        assert!(!is_typing(&mut studio));
        assert_eq!(selected(&mut studio).len(), 1);
        assert_eq!(undo_steps(&mut studio), 2, "{row}");
        studio.key("ctrl-z");
        assert_eq!(words(&mut studio), is(before));
        studio.key("ctrl-z");
        assert_eq!(words(&mut studio), is(("", "")));
    }
    studio.end();
}

#[test]
fn a_new_step_is_one_more_than_the_highest_at_that_time() {
    needs_gpu!("a_new_step_is_one_more_than_the_highest_at_that_time");
    let numbered = |value| {
        let mut shape = step(100., 100., 40.);
        if let ShapeKind::Numbered(props) = &mut shape.kind {
            props.value = value;
        }
        drawn(&shape)
    };
    let (_recording, mut studio) = with([(numbered(4), 0..60), (numbered(9), 100..200)]);
    for (at, wanted) in [(30, 5), (70, 1), (150, 10)] {
        seek(&mut studio, at);
        add_shape(&mut studio, 5);
        let last = shapes(&mut studio).pop().unwrap();
        let ShapeKind::Numbered(props) = last.kind else {
            panic!("not a step");
        };
        assert_eq!(props.value, wanted, "at {at}");
        studio.key("ctrl-z");
    }
    studio.end();
}

#[test]
fn drawings_at_the_same_time_lie_in_rows_and_titles_in_their_own() {
    needs_gpu!("drawings_at_the_same_time_lie_in_rows_and_titles_in_their_own");
    let (_recording, mut studio) = with([
        (drawn(&rectangle()), 30..90),
        (drawn(&highlighter(100., 100.)), 60..120),
        (title("One"), 60..120),
        (drawn(&arrow(100., 100., (90., 40.))), 90..150),
        (title("Two"), 100..180),
    ]);
    let rows = [(0, vec![30..90]), (0, vec![90..150]), (1, vec![60..120])];
    assert_eq!(shown(&mut studio), rows);
    let rows = [(0, vec![60..120]), (1, vec![100..180])];
    assert_eq!(titles_shown(&mut studio), rows);
    let [titles, texts] =
        ["Titles", "Text & Drawings"].map(|name| f32::from(on_track(&mut studio, name).y));
    assert!(titles < texts);
    studio.end();
}

#[test]
fn a_drawing_and_a_title_are_moved_trimmed_split_and_removed() {
    needs_gpu!("a_drawing_and_a_title_are_moved_trimmed_split_and_removed");
    let text = words(180., 100., "Press\nhere", 32.);
    for (op, name, removal, of_it) in [
        (drawn(&text), "Text", "Remove from Picture", "Edit Text"),
        (title("New"), "Title Card", "Remove Title Card", "Edit Text"),
    ] {
        let (_recording, mut studio) = with([(op, 60..120)]);
        let all = |studio: &mut Studio| [drawings(studio), titles(studio)].concat();
        let item = all(&mut studio)[0];
        drag(&mut studio, item, 0., 90, 110);
        assert_eq!(in_the_source(&mut studio), [80..140]);
        assert_eq!(last_step(&mut studio), Some(format!("Move {name}")));
        drag(&mut studio, item, -3., 140, 170);
        assert_eq!(in_the_source(&mut studio), [80..170]);
        assert_eq!(undo_steps(&mut studio), 3);
        let at = on(&mut studio, item, 100);
        let orders: &[_] = match name {
            "Title Card" => &[],
            _ => &["Bring Forward", "Send Back"],
        };
        let rows = [
            &["Go To", "Split Here", "Duplicate", of_it],
            orders,
            &["Settings", removal],
        ];
        assert_eq!(opened(&mut studio, at), rows.concat());
        pick(&mut studio, at, "Split Here");
        assert_eq!(in_the_source(&mut studio), [80..100, 100..170]);
        pick(&mut studio, at, "Duplicate");
        assert_eq!(in_the_source(&mut studio).len(), 3);
        studio.key("delete");
        assert_eq!(in_the_source(&mut studio), [80..100, 100..170]);
        assert_eq!(last_step(&mut studio).as_deref(), Some(removal));
        let both = all(&mut studio);
        select(&mut studio, &both);
        studio.key("delete");
        assert_eq!(in_the_source(&mut studio), []);
        studio.end();
    }
}

#[test]
fn a_menu_adds_a_drawing_where_the_pointer_was() {
    needs_gpu!("a_menu_adds_a_drawing_where_the_pointer_was");
    let recording = long(8);
    let mut studio = tall(&recording);
    seek(&mut studio, 10);
    let under = under_the_tracks(&mut studio, 120);
    studio.right_click(under);
    pick_under(&mut studio, "Add Shape Here", 1);
    assert_eq!(shown(&mut studio), [(0, vec![120..210])]);
    let track = on_empty(&mut studio, "Text & Drawings", 15);
    pick(&mut studio, track, "Add Text Here");
    assert_eq!(shown(&mut studio)[0], (0, vec![15..105]));
    studio.key("escape");
    let under = under_the_tracks(&mut studio, 60);
    pick(&mut studio, under, "Add Title Here");
    assert_eq!(titles_shown(&mut studio), [(0, vec![60..150])]);
    studio.key("escape");
    let name = on_track(&mut studio, "Text & Drawings");
    pick(&mut studio, name, "Select All on This Track");
    let mut chosen = selected(&mut studio);
    chosen.sort();
    let mut all = drawings(&mut studio);
    all.sort();
    assert_eq!(chosen, all);
    studio.end();
}

#[test]
fn edit_text_goes_to_a_text_that_is_not_shown_now() {
    needs_gpu!("edit_text_goes_to_a_text_that_is_not_shown_now");
    let text = words(180., 100., "Press here", 32.);
    let (_recording, mut studio) = with([(drawn(&text), 120..200)]);
    seek(&mut studio, 10);
    let item = drawings(&mut studio)[0];
    let at = on(&mut studio, item, 150);
    pick(&mut studio, at, "Edit Text");
    until_typing(&mut studio);
    assert!((120..200).contains(&frame(&mut studio)));
    studio.click(at, NONE);
    studio.end();
}
