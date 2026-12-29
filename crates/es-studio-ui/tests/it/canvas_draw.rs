use crate::canvas_drawings::{
    AT_REST, SHIFT, ZOOMED_IN, boxed, drawn, is_like, is_typing, pointer, shape,
};
use crate::canvas_pin::{go, on_picture, style};
use crate::canvas_placed::{frame, painted, white, zoom_in};
use crate::inspector::{last_step, undo_steps};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{NONE, selected};
use crate::timeline_drawings::{drawings, on, type_words, until_typing};
use crate::timeline_marks::refused;
use crate::timeline_masks::open_add;
use crate::timeline_menus::pick;
use crate::timeline_sounds::document;
use es_anno::{BundledText, Editor, PointerInfo, Viewport};
use es_geom::Size;
use es_model::shape::*;
use es_model::studio::{Ticks, UnitRect, VideoAspect, VideoFit};
use es_model::{StylePreset, Swatch, Tool as Kind};
use es_studio::ops::{CropSet, Op};
use es_studio_ui::inspector::Tab;
use es_studio_ui::timeline::Tool;
use es_ui::components::drawing::SizePicked;
use gpui::{Modifiers, Pixels, Point, point, px};
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const DRAGGED: [(Kind, &str); 6] = [
    (Kind::Rectangle, "Rectangle"),
    (Kind::Ellipse, "Ellipse"),
    (Kind::Line, "Line"),
    (Kind::Arrow, "Arrow"),
    (Kind::Highlighter, "Highlighter"),
    (Kind::Freehand, "Freehand"),
];

fn paper() -> (Recording, Studio) {
    let recording = white();
    let mut studio = Studio::open(&recording);
    studio.apply([style(0., VideoAspect::Auto, VideoFit::Fit)]);
    go(&mut studio, AT_REST);
    (recording, studio)
}

pub fn choose(studio: &mut Studio, tool: Kind) {
    let set = |studio: &mut Studio| {
        studio.update(|this, _, cx| {
            let timeline = this.timeline().clone();
            timeline.update(cx, |t, cx| t.set_tool(Tool::Draw(tool), cx));
        });
    };
    set(studio);
    // The fonts are read beside the window.
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(20));
    }
}

pub fn open_tools(studio: &mut Studio) {
    studio.click(point(px(211.), px(18.)), NONE);
}

fn tool(studio: &mut Studio) -> Tool {
    studio.timeline(|t, cx| t.tool(cx))
}

fn count(studio: &mut Studio) -> usize {
    document(studio).annotations.len()
}

/// The image editor on an image as large as the video, of which `part` of each side is seen.
fn image_editor(studio: &mut Studio, tool: Kind, part: f64) -> Editor {
    let place = studio.update(|this, _, cx| this.canvas().read(cx).place().unwrap());
    let style = StylePreset {
        tool,
        ..StylePreset::default()
    };
    let words = Box::new(BundledText::installed());
    let mut editor = Editor::new(Default::default(), words, &style);
    editor.set_viewport(Viewport {
        origin: es_geom::Point::new(place.origin.x.into(), place.origin.y.into()),
        scale: f64::from(place.size.width) / (640. * part),
        image_size: Size::new(640., 360.),
    });
    editor
}

fn drag(studio: &mut Studio, way: &[Point<Pixels>], keys: Modifiers) {
    studio.press(way[0]);
    for at in &way[1..] {
        studio.hold(*at, keys);
    }
    studio.release(way[way.len() - 1]);
}

fn draws_alike(studio: &mut Studio, tool: Kind, way: &[Point<Pixels>], keys: Modifiers, part: f64) {
    let mut editor = image_editor(studio, tool, part);
    let place = studio.update(|this, _, cx| this.canvas().read(cx).place().unwrap());
    // The picture is rounded to whole pixels, so its sides are not quite as 16 to 9.
    let pointer = |editor: &Editor, at: Point<Pixels>, shift: bool| {
        let from = at - place.origin;
        let across = f64::from(from.x / place.size.width) * 640. * part;
        let down = f64::from(from.y / place.size.height) * 360. * part;
        PointerInfo {
            page: es_geom::Point::new(across, down),
            ..pointer(editor, at, shift)
        }
    };
    editor.pointer_down(pointer(&editor, way[0], false));
    for at in &way[1..] {
        editor.pointer_move(pointer(&editor, *at, keys.shift));
    }
    editor.pointer_up(pointer(&editor, way[way.len() - 1], false));
    let wanted = editor.doc().shapes().last().cloned();

    let before = count(studio);
    drag(studio, way, keys);
    let made = document(studio).annotations.split_off(before);
    let got = made.into_iter().next().map(|a| a.shape);
    let json = |shape: Option<AnnoShape>| {
        let mut json = serde_json::to_value(shape).unwrap();
        if let Some(fields) = json.as_object_mut() {
            fields.remove("id");
        }
        json
    };
    assert!(
        is_like(&json(got.clone()), &json(wanted.clone())),
        "{tool:?}: {got:?} is not {wanted:?}"
    );
}

#[test]
fn each_tool_draws_what_the_same_drag_draws_in_the_image_editor() {
    needs_gpu!("each_tool_draws_what_the_same_drag_draws_in_the_image_editor");
    let (_recording, mut studio) = paper();
    for in_a_zoom in [false, true] {
        if in_a_zoom {
            zoom_in(&mut studio);
        }
        let (at, part) = if in_a_zoom {
            (ZOOMED_IN, 0.5)
        } else {
            (AT_REST, 1.)
        };
        for (kind, name) in DRAGGED {
            choose(&mut studio, kind);
            let way = [(0.2, 0.2), (0.3, 0.5), (0.5, 0.4), (0.6, 0.7)];
            let way = way.map(|(x, y)| on_picture(&mut studio, x, y));
            for keys in [NONE, SHIFT] {
                go(&mut studio, at);
                let steps = undo_steps(&mut studio);
                draws_alike(&mut studio, kind, &way, keys, part);
                assert_eq!(undo_steps(&mut studio), steps + 1, "{name} is one step");
                assert_eq!(last_step(&mut studio), Some(format!("Add {name}")));
                assert_eq!(selected(&mut studio), drawings(&mut studio));
                let span = document(&mut studio).annotations[0].span;
                assert_eq!(span.end - span.start, Ticks::from_millis(3000));
                studio.key("ctrl-z");
                assert_eq!(count(&mut studio), 0);
            }
            go(&mut studio, at);
            draws_alike(&mut studio, kind, &way[..1], NONE, part);
            if count(&mut studio) > 0 {
                studio.key("ctrl-z");
            }
        }
        choose(&mut studio, Kind::NumberedCircle);
        go(&mut studio, at);
        let there = on_picture(&mut studio, 0.4, 0.6);
        draws_alike(&mut studio, Kind::NumberedCircle, &[there], NONE, part);
        studio.key("ctrl-z");
    }
    studio.end();
}

#[test]
fn the_draw_button_has_every_tool() {
    needs_gpu!("the_draw_button_has_every_tool");
    let (_recording, mut studio) = paper();
    let tools = [
        &[Kind::Text][..],
        &DRAGGED.map(|(kind, _)| kind),
        &[Kind::NumberedCircle],
    ];
    for (i, kind) in tools.concat().into_iter().enumerate() {
        open_tools(&mut studio);
        for _ in 0..=i {
            studio.key("down");
        }
        studio.key("enter");
        assert_eq!(tool(&mut studio), Tool::Draw(kind));
    }
    studio.key("escape");
    assert_eq!(tool(&mut studio), Tool::Select, "with one press");
    studio.end();
}

#[test]
fn what_is_drawn_is_seen_at_once_and_after_its_fade() {
    needs_gpu!("what_is_drawn_is_seen_at_once_and_after_its_fade");
    let (_recording, mut studio) = paper();
    choose(&mut studio, Kind::Rectangle);
    let (from, to) = (
        on_picture(&mut studio, 0.25, 0.25),
        on_picture(&mut studio, 0.5, 0.75),
    );
    studio.press(from);
    studio.hold(to, NONE);
    std::thread::sleep(Duration::from_millis(300));
    studio.wait_for_picture();
    let ink = |studio: &mut Studio| painted(studio, |[_, green, red]| red > 200 && green < 128);
    let while_drawn = ink(&mut studio);
    assert!((while_drawn.bottom_right() - to).magnitude() < 4.);
    let span = document(&mut studio).annotations[0].span;
    assert_eq!(span.start, Ticks(AT_REST * Ticks::PER_SECOND / 30));
    studio.release(to);
    let drawn = document(&mut studio).annotations[0].clone();
    assert_eq!(drawn.fade_in, Ticks::from_millis(200));
    assert_eq!(studio.playback(|p, _| p.frame()), AT_REST + 6);
    studio.until_shown(AT_REST + 6);
    assert!((ink(&mut studio).bottom_right() - to).magnitude() < 4.);
    studio.end();
}

#[test]
fn a_tool_stays_until_escape_which_leaves_the_last_drawing_to_be_changed() {
    needs_gpu!("a_tool_stays_until_escape_which_leaves_the_last_drawing_to_be_changed");
    let (_recording, mut studio) = paper();
    choose(&mut studio, Kind::Ellipse);
    let way = [(0.2, 0.2), (0.4, 0.4), (0.6, 0.6)];
    let way = way.map(|(x, y)| on_picture(&mut studio, x, y));
    let steps = undo_steps(&mut studio);
    studio.press(way[0]);
    studio.hold(way[1], NONE);
    assert_eq!(count(&mut studio), 1, "it is seen while it is drawn");
    studio.key("escape");
    studio.hold(way[2], NONE);
    studio.release(way[2]);
    assert_eq!((count(&mut studio), undo_steps(&mut studio)), (0, steps));
    assert_eq!(tool(&mut studio), Tool::Draw(Kind::Ellipse));

    drag(&mut studio, &way, NONE);
    go(&mut studio, AT_REST + 10);
    drag(&mut studio, &way, NONE);
    assert_eq!(count(&mut studio), 2, "over the first one, another");
    assert_eq!(frame(&mut studio), None, "as in the image editor");
    let last = drawings(&mut studio)[1];
    studio.key("escape");
    assert_eq!(tool(&mut studio), Tool::Select);
    assert_eq!(selected(&mut studio), [last]);
    go(&mut studio, AT_REST + 30);
    assert!(frame(&mut studio).is_some());
    studio.end();
}

#[test]
fn the_drawing_tab_stays_while_more_is_drawn() {
    needs_gpu!("the_drawing_tab_stays_while_more_is_drawn");
    let (_recording, mut studio) = paper();
    choose(&mut studio, Kind::Rectangle);
    let way = [(0.2, 0.2), (0.4, 0.4)].map(|(x, y)| on_picture(&mut studio, x, y));
    drag(&mut studio, &way, NONE);
    studio.inspector(|i, _, cx| i.show(Tab::Drawing, cx));
    let tab = |studio: &mut Studio| studio.inspector(|i, _, _| i.tab());
    studio.press(way[0]);
    studio.hold(way[1], NONE);
    assert_eq!(tab(&mut studio), Tab::Drawing);
    studio.release(way[1]);
    assert_eq!(tab(&mut studio), Tab::Drawing);
    choose(&mut studio, Kind::Text);
    let there = on_picture(&mut studio, 0.6, 0.7);
    studio.click(there, NONE);
    type_words(&mut studio, "Here");
    assert_eq!(tab(&mut studio), Tab::Drawing);
    studio.end();
}

#[test]
fn a_drag_from_beside_the_video_draws_from_its_edge() {
    needs_gpu!("a_drag_from_beside_the_video_draws_from_its_edge");
    let (_recording, mut studio) = paper();
    studio.apply([style(0.1, VideoAspect::NineSixteen, VideoFit::Fit)]);
    go(&mut studio, AT_REST + 1);
    choose(&mut studio, Kind::Rectangle);
    let beside = [(0.02, 0.5), (0.04, 0.6)].map(|(x, y)| on_picture(&mut studio, x, y));
    drag(&mut studio, &beside, NONE);
    assert_eq!(count(&mut studio), 0, "never on the video");
    let onto = [(0.02, 0.5), (0.3, 0.52), (0.5, 0.9)].map(|(x, y)| on_picture(&mut studio, x, y));
    drag(&mut studio, &onto, NONE);
    let drawn = shape(&mut studio, 0);
    let ShapeKind::Geo(props) = &drawn.kind else {
        panic!("{drawn:?}");
    };
    let box_of = [drawn.x, drawn.y, props.w, props.h];
    let wanted = [0., 180., 320., 180.];
    let is_near = box_of
        .iter()
        .zip(wanted)
        .all(|(a, b): (&f64, f64)| (a - b).abs() < 2.);
    assert!(is_near, "{box_of:?} is not {wanted:?}");
    choose(&mut studio, Kind::NumberedCircle);
    studio.click(beside[0], NONE);
    assert_eq!(count(&mut studio), 1);
    studio.end();
}

#[test]
fn a_press_stops_the_video_and_draws_where_it_stopped() {
    needs_gpu!("a_press_stops_the_video_and_draws_where_it_stopped");
    let (_recording, mut studio) = paper();
    choose(&mut studio, Kind::Text);
    for kind in [Kind::Rectangle, Kind::Text] {
        choose(&mut studio, kind);
        studio.key("space");
        std::thread::sleep(Duration::from_millis(200));
        studio.pass(Duration::from_millis(20));
        assert!(studio.playback(|p, _| p.is_playing()));
        let way = [(0.2, 0.2), (0.6, 0.6)].map(|(x, y)| on_picture(&mut studio, x, y));
        let before = count(&mut studio);
        studio.press(way[0]);
        assert!(!studio.playback(|p, _| p.is_playing()));
        studio.hold(way[1], NONE);
        studio.release(way[1]);
        if kind == Kind::Text {
            assert!(is_typing(&mut studio));
            type_words(&mut studio, "Here");
            studio.key("escape");
        }
        assert_eq!(count(&mut studio), before + 1, "{kind:?}");
    }
    studio.end();
}

#[test]
fn drawing_ends_in_a_sound_state_whatever_comes_between() {
    needs_gpu!("drawing_ends_in_a_sound_state_whatever_comes_between");
    let (_recording, mut studio) = paper();
    choose(&mut studio, Kind::Rectangle);
    let way = [(0.2, 0.2), (0.4, 0.4), (0.6, 0.6)].map(|(x, y)| on_picture(&mut studio, x, y));
    let begin = |studio: &mut Studio| {
        studio.press(way[0]);
        studio.hold(way[1], NONE);
        assert_eq!(count(studio), 1);
    };
    let finish = |studio: &mut Studio| {
        studio.hold(way[2], NONE);
        studio.release(way[2]);
    };
    begin(&mut studio);
    studio.session(|s, cx| s.undo(cx));
    finish(&mut studio);
    assert_eq!(count(&mut studio), 0, "undone");
    begin(&mut studio);
    studio.mark("From elsewhere");
    finish(&mut studio);
    assert_eq!(count(&mut studio), 1, "changed by someone else");
    studio.key("ctrl-z");
    studio.key("ctrl-z");
    begin(&mut studio);
    studio.key("space");
    finish(&mut studio);
    assert_eq!(count(&mut studio), 0, "played");
    studio.end();
}

fn text(studio: &mut Studio) -> TextProps {
    let last = count(studio) - 1;
    match shape(studio, last).kind {
        ShapeKind::Text(props) => props,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_click_puts_a_text_there_and_it_is_one_step_with_its_words() {
    needs_gpu!("a_click_puts_a_text_there_and_it_is_one_step_with_its_words");
    let (_recording, mut studio) = paper();
    choose(&mut studio, Kind::Text);
    let steps = undo_steps(&mut studio);
    let here = on_picture(&mut studio, 0.3, 0.3);
    studio.click(here, NONE);
    assert!(is_typing(&mut studio));
    type_words(&mut studio, "Press here");
    let props = text(&mut studio);
    assert_eq!(props.text, "Press here");
    assert!((props.font_size - 16.).abs() < 1e-6, "{props:?}");
    studio.key("escape");
    assert!(!is_typing(&mut studio));
    assert_eq!(undo_steps(&mut studio), steps + 1);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Add Text"));
    assert_eq!(
        document(&mut studio).annotations[0].fade_in,
        Ticks::from_millis(200)
    );

    studio.wait_for_picture();
    studio.click(here + point(px(20.), px(0.)), NONE);
    assert!(is_typing(&mut studio), "a click on a text edits it");
    assert_eq!(count(&mut studio), 1);
    studio.key("escape");

    let there = on_picture(&mut studio, 0.6, 0.7);
    studio.click(there, NONE);
    assert_eq!(count(&mut studio), 2);
    studio.key("escape");
    assert_eq!(count(&mut studio), 1, "left empty, there is none");
    assert_eq!(undo_steps(&mut studio), steps + 1);
    assert_eq!(tool(&mut studio), Tool::Draw(Kind::Text));
    studio.key("ctrl-z");
    assert_eq!(count(&mut studio), 0);
    studio.end();
}

#[test]
fn nothing_is_drawn_under_a_title_card() {
    needs_gpu!("nothing_is_drawn_under_a_title_card");
    let (_recording, mut studio) = paper();
    studio.apply([crate::canvas_drawings::card(TextProps::default())]);
    choose(&mut studio, Kind::Rectangle);
    let way = [(0.3, 0.3), (0.6, 0.6)].map(|(x, y)| on_picture(&mut studio, x, y));
    drag(&mut studio, &way, NONE);
    assert_eq!(count(&mut studio), 0);
    let why = refused(&mut studio).map(|why| why.to_string());
    assert_eq!(why.as_deref(), Some("A title card is over the video here."));
    choose(&mut studio, Kind::Text);
    studio.click(way[0], NONE);
    assert!(is_typing(&mut studio), "a text there is to be edited");
    assert_eq!(count(&mut studio), 0);
    studio.end();
}

#[test]
fn a_new_text_stays_in_the_middle_while_it_is_typed() {
    needs_gpu!("a_new_text_stays_in_the_middle_while_it_is_typed");
    let (recording, mut studio) = paper();
    let saved = StylePreset {
        text_font_size: 30.,
        swatch: Swatch::blue(),
        ..StylePreset::default()
    };
    let paths = recording.paths();
    let mut file = es_store::presets::open_style(&paths).unwrap();
    file.value = saved.clone();
    file.save().unwrap();

    open_add(&mut studio);
    studio.pick("Text");
    until_typing(&mut studio);
    let middle = on_picture(&mut studio, 0.5, 0.5);
    for words in ["A", "Press here", "Press here first, then wait"] {
        studio.key("ctrl-a");
        type_words(&mut studio, words);
        let box_of = studio.update(|this, _, cx| this.pin().read(cx).placed_frame(cx));
        let away = f32::from((box_of.unwrap().center().x - middle.x).abs());
        assert!(away < 1.5, "{words}: {away} from the middle");
    }
    let props = text(&mut studio);
    assert!((props.font_size - 16.).abs() < 1e-6, "48 at 1080 high");
    assert_eq!(props.swatch, saved.swatch, "its colour is the last one");
    studio.key("escape");
    studio.inspector(|i, _, cx| i.show(Tab::Drawing, cx));
    let size = studio.inspector(|i, _, _| i.text_size().clone());
    studio.update(|_, _, cx| size.update(cx, |_, cx| cx.emit(SizePicked(90.))));
    assert!((text(&mut studio).font_size - 30.).abs() < 1e-6);
    studio.pass(Duration::from_secs(2));
    studio.end();
    let file = es_store::presets::open_style(&paths).unwrap();
    assert_eq!(file.value, saved, "the style of the image editor");
}

#[test]
fn a_drawing_is_brought_forward_and_sent_back() {
    needs_gpu!("a_drawing_is_brought_forward_and_sent_back");
    let (_recording, mut studio) = paper();
    let filled = |x| boxed(GeoKind::Rectangle, FillStyle::Solid, [x, 90., 160., 90.]);
    studio.apply([drawn(&filled(160.)), drawn(&filled(240.))]);
    let [first, second] = drawings(&mut studio)[..] else {
        panic!("two drawings");
    };
    let at = on(&mut studio, first, 60);
    studio.right_click(at);
    let rows = studio.timeline(|t, _| t.menu_choices().to_vec());
    let is_on = |words: &str| rows.iter().find(|(row, _)| row == words).map(|(_, on)| *on);
    assert_eq!(is_on("Bring Forward"), Some(true));
    assert_eq!(is_on("Send Back"), Some(false));
    studio.key("escape");
    pick(&mut studio, at, "Bring Forward");
    assert_eq!(drawings(&mut studio), [second, first]);
    assert_eq!(
        last_step(&mut studio).as_deref(),
        Some("Bring Rectangle Forward")
    );
    let both = on_picture(&mut studio, 0.4, 0.4);
    studio.click(both, NONE);
    assert_eq!(selected(&mut studio), [first], "it lies on top");
    let at = on(&mut studio, first, 60);
    pick(&mut studio, at, "Send Back");
    assert_eq!(drawings(&mut studio), [first, second]);
    studio.end();
}

#[test]
fn a_cropped_video_is_drawn_on_where_the_pointer_is_and_not_while_it_is_cropped() {
    needs_gpu!("a_cropped_video_is_drawn_on_where_the_pointer_is_and_not_while_it_is_cropped");
    let (_recording, mut studio) = paper();
    let quarter = UnitRect {
        x: 0.,
        y: 0.,
        w: 0.5,
        h: 0.5,
    };
    studio.apply([Op::from(CropSet {
        rect: Some(quarter),
    })]);
    choose(&mut studio, Kind::Arrow);
    go(&mut studio, AT_REST + 1);
    let way = [(0.2, 0.2), (0.4, 0.5), (0.8, 0.7)];
    let way = way.map(|(x, y)| on_picture(&mut studio, x, y));
    draws_alike(&mut studio, Kind::Arrow, &way, NONE, 0.5);
    assert_eq!(count(&mut studio), 1);

    studio.begin_crop();
    drag(&mut studio, &way, NONE);
    assert_eq!(count(&mut studio), 1, "the drag was for the crop");
    studio.key("escape");
    assert_eq!(tool(&mut studio), Tool::Draw(Kind::Arrow));
    studio.end();
}
