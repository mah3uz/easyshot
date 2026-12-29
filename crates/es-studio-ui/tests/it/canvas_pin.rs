use crate::inspector::{last_step, undo_steps};
use crate::inspector_picked::cues;
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{NONE, long, seek, selected};
use crate::timeline_marks::double_click;
use crate::timeline_zooms::zoom_over;
use es_model::studio::{UnitRect, VideoAspect, VideoFit, ZoomFocus};
use es_studio::ops::{CropSet, Op, StyleSet, ZoomApplyAll, ZoomSet};
use es_studio_ui::Item;
use gpui::{Pixels, Point, point};

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const BEFORE_THE_ZOOM: i64 = 5;
const ZOOMED_IN: i64 = 140;

fn pin(studio: &mut Studio, x: f64, y: f64) -> Op {
    ZoomSet {
        scale: Some(2.),
        focus: Some(ZoomFocus::Pinned { x, y }),
        ..ZoomSet::new(cues(studio)[0].id)
    }
    .into()
}

fn pinned(x: f64, y: f64) -> (Recording, Studio) {
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([zoom_over(30..200)]);
    let set = pin(&mut studio, x, y);
    studio.apply([set, style(0., VideoAspect::Auto, VideoFit::Fit)]);
    let id = cues(&mut studio)[0].id;
    studio.session(|s, cx| s.select([Item::Zoom(id)], cx));
    go(&mut studio, ZOOMED_IN);
    (recording, studio)
}

pub fn go(studio: &mut Studio, frame: i64) {
    seek(studio, frame);
    studio.until_shown(frame);
    studio.app.settle();
}

pub fn style(padding: f64, aspect: VideoAspect, fit: VideoFit) -> Op {
    StyleSet {
        padding: Some(padding),
        aspect: Some(aspect),
        fit: Some(fit),
        ..StyleSet::default()
    }
    .into()
}

pub fn on_picture(studio: &mut Studio, across: f32, down: f32) -> Point<Pixels> {
    studio.app.settle();
    let picture = studio.update(|this, _, cx| this.canvas().read(cx).place().unwrap());
    picture.origin + point(picture.size.width * across, picture.size.height * down)
}

fn place(studio: &mut Studio) -> (f64, f64) {
    match cues(studio)[0].focus {
        ZoomFocus::Pinned { x, y } => (x, y),
        other => panic!("{other:?}"),
    }
}

fn handle(studio: &mut Studio) -> Option<Point<Pixels>> {
    studio.app.settle();
    studio.update(|this, _, cx| this.pin().read(cx).handle(cx))
}

fn is_near(place: (f64, f64), (x, y): (f64, f64)) {
    let away = (place.0 - x).abs().max((place.1 - y).abs());
    assert!(away < 0.01, "{place:?} is not {:?}", (x, y));
}

fn is_at(handle: Option<Point<Pixels>>, at: Point<Pixels>) {
    let away = (handle.unwrap() - at).magnitude();
    assert!(away < 2., "{handle:?} is not {at:?}");
}

fn drag(studio: &mut Studio, to: (f32, f32)) {
    let from = handle(studio).unwrap();
    studio.press(from);
    for (across, down) in [(0.5, 0.4), to] {
        let at = on_picture(studio, across, down);
        studio.move_to(at, true);
    }
    let at = on_picture(studio, to.0, to.1);
    studio.release(at);
}

#[test]
fn a_dragged_place_lands_under_the_pointer_with_padding() {
    needs_gpu!("a_dragged_place_lands_under_the_pointer_with_padding");
    let (_recording, mut studio) = pinned(0.25, 0.25);
    // With room for the same shape, the clip is the middle eight tenths of the picture.
    studio.apply([style(0.1, VideoAspect::Auto, VideoFit::Fit)]);
    let steps = undo_steps(&mut studio);
    let before = cues(&mut studio);
    drag(&mut studio, (0.7, 0.3));
    is_near(place(&mut studio), (0.75, 0.25));
    assert_eq!(undo_steps(&mut studio), steps + 1);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Move Zoom Place"));
    studio.key("ctrl-z");
    assert_eq!(cues(&mut studio), before);

    let from = handle(&mut studio).unwrap();
    studio.press(from);
    let at = on_picture(&mut studio, 0.4, 0.6);
    studio.move_to(at, true);
    is_at(handle(&mut studio), at);
    studio.release(at);

    drag(&mut studio, (0.02, 0.98));
    is_near(place(&mut studio), (0., 1.));
    studio.end();
}

#[test]
fn a_place_can_be_set_on_what_fill_cuts_off() {
    needs_gpu!("a_place_can_be_set_on_what_fill_cuts_off");
    let (_recording, mut studio) = pinned(0.5, 0.5);
    studio.apply([style(0., VideoAspect::Square, VideoFit::Fill)]);
    drag(&mut studio, (0.1, 0.5));
    is_near(place(&mut studio), (0.1, 0.5));

    // At rest the square shows the middle nine sixteenths of the clip.
    go(&mut studio, BEFORE_THE_ZOOM);
    let at = on_picture(&mut studio, 0.9, 0.2);
    studio.click(at, NONE);
    is_near(place(&mut studio), (0.5 + 0.4 * 9. / 16., 0.2));
    is_at(handle(&mut studio), at);
    studio.end();
}

#[test]
fn a_click_sets_the_place_that_is_seen_there_zoomed_or_cropped() {
    needs_gpu!("a_click_sets_the_place_that_is_seen_there_zoomed_or_cropped");
    let (_recording, mut studio) = pinned(0.25, 0.25);
    let at = on_picture(&mut studio, 0.5, 0.5);
    is_at(handle(&mut studio), at);
    let at = on_picture(&mut studio, 0.8, 0.6);
    studio.click(at, NONE);
    is_near(place(&mut studio), (0.4, 0.3));

    let crop = UnitRect {
        x: 0.5,
        y: 0.,
        w: 0.5,
        h: 0.5,
    };
    studio.apply([Op::from(CropSet { rect: Some(crop) })]);
    go(&mut studio, BEFORE_THE_ZOOM);
    let at = on_picture(&mut studio, 0.2, 0.8);
    studio.click(at, NONE);
    is_near(place(&mut studio), (0.6, 0.4));
    is_at(handle(&mut studio), at);
    studio.end();
}

#[test]
fn a_drag_writes_nothing_until_its_end_and_escape_ends_it_without() {
    needs_gpu!("a_drag_writes_nothing_until_its_end_and_escape_ends_it_without");
    let (_recording, mut studio) = pinned(0.25, 0.25);
    let before = cues(&mut studio);
    let steps = undo_steps(&mut studio);
    let from = handle(&mut studio).unwrap();
    studio.click(from, NONE);
    assert_eq!(cues(&mut studio), before, "a click on the handle");
    studio.press(from);
    let to = on_picture(&mut studio, 0.7, 0.7);
    studio.move_to(to, true);
    assert_eq!(cues(&mut studio), before);
    studio.key("escape");
    studio.release(to);
    assert_eq!(cues(&mut studio), before);
    assert_eq!(undo_steps(&mut studio), steps);
    assert_eq!(selected(&mut studio), [Item::Zoom(before[0].id)]);
    let middle = on_picture(&mut studio, 0.5, 0.5);
    is_at(handle(&mut studio), middle);
    studio.end();
}

#[test]
fn arrows_move_the_place_over_the_whole_frame_in_one_step() {
    needs_gpu!("arrows_move_the_place_over_the_whole_frame_in_one_step");
    let (_recording, mut studio) = pinned(0.25, 0.25);
    let steps = undo_steps(&mut studio);
    let at = handle(&mut studio).unwrap();
    studio.click(at, NONE);
    for key in ["right", "right", "right", "down"] {
        studio.key(key);
    }
    is_near(place(&mut studio), (0.28, 0.26));
    assert_eq!(studio.playback(|p, _| p.frame()), ZOOMED_IN);
    let whole = on_picture(&mut studio, 0.28, 0.26);
    is_at(handle(&mut studio), whole);

    studio.key("escape");
    let zoomed = on_picture(&mut studio, 0.5, 0.5);
    is_at(handle(&mut studio), zoomed);
    assert_eq!(selected(&mut studio).len(), 1);
    studio.key("escape");
    assert_eq!(selected(&mut studio), []);
    assert_eq!(handle(&mut studio), None);
    assert_eq!(undo_steps(&mut studio), steps + 1);
    studio.end();
}

#[test]
fn a_double_click_on_the_handle_goes_back_to_the_middle() {
    needs_gpu!("a_double_click_on_the_handle_goes_back_to_the_middle");
    let (_recording, mut studio) = pinned(0.25, 0.25);
    go(&mut studio, BEFORE_THE_ZOOM);
    let elsewhere = on_picture(&mut studio, 0.8, 0.8);
    double_click(&mut studio, elsewhere);
    is_near(place(&mut studio), (0.8, 0.8));
    let at = handle(&mut studio).unwrap();
    double_click(&mut studio, at);
    assert_eq!(place(&mut studio), (0.5, 0.5));
    studio.end();
}

#[test]
fn only_one_shown_zoom_that_stays_on_a_place_has_a_handle() {
    needs_gpu!("only_one_shown_zoom_that_stays_on_a_place_has_a_handle");
    let (_recording, mut studio) = pinned(0.25, 0.25);
    assert!(handle(&mut studio).is_some());
    let hidden = ZoomApplyAll {
        scale: None,
        enabled: Some(false),
        speed: None,
    };
    studio.apply([hidden.into()]);
    assert_eq!(handle(&mut studio), None, "zooms are hidden");
    studio.key("ctrl-z");
    assert!(handle(&mut studio).is_some());

    studio.apply([zoom_over(210..230)]);
    let all: Vec<Item> = cues(&mut studio).iter().map(|c| Item::Zoom(c.id)).collect();
    let one = all[0];
    studio.session(|s, cx| s.select(all, cx));
    assert_eq!(handle(&mut studio), None, "two are selected");
    studio.session(|s, cx| s.select([one], cx));
    assert!(handle(&mut studio).is_some());

    let smart = ZoomSet {
        focus: Some(ZoomFocus::Smart),
        ..ZoomSet::new(cues(&mut studio)[0].id)
    };
    studio.apply([smart.into()]);
    assert_eq!(handle(&mut studio), None, "it follows the pointer");
    studio.end();
}
