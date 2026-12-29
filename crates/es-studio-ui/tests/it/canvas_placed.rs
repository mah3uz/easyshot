use crate::canvas_pin::{go, on_picture, style};
use crate::inspector::{last_step, undo_steps};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, NONE, selected};
use crate::timeline_zooms::zoom_over;
use es_model::studio::{MaskEffect, UnitRect, VideoAspect, VideoFit, ZoomFocus};
use es_studio::ops::{CropSet, MaskAdd, Op, Span, ZoomSet};
use es_studio_ui::Item;
use gpui::{Bounds, Pixels, Point, point, px};
use std::ops::Range;
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const AT_REST: i64 = 20;
const ZOOMED_IN: i64 = 140;
const EDGE: UnitRect = rect(0.2, 0.2, 0.3, 0.4);

pub const fn rect(x: f64, y: f64, w: f64, h: f64) -> UnitRect {
    UnitRect { x, y, w, h }
}

pub fn mask_over(frames: Range<i64>, rect: UnitRect, effect: MaskEffect) -> Op {
    let at = crate::timeline_marks::frames;
    let source: es_model::studio::SourceId = "src_1".parse().unwrap();
    MaskAdd {
        range: Span {
            source: source.into(),
            start: at(frames.start),
            end: at(frames.end),
        },
        rect,
        effect,
        r#as: None,
    }
    .into()
}

pub fn select_mask(studio: &mut Studio, index: usize) {
    let id = studio.session(|s, _| s.document().unwrap().masks[index].id);
    studio.session(|s, cx| s.select([Item::Mask(id)], cx));
}

pub fn white() -> Recording {
    let video = "color=white:s=640x360:r=30:d=8";
    Recording::made_of("demo.easyshot", &["-f", "lavfi", "-i", video, "-g", "30"])
}

fn masked(aspect: VideoAspect) -> (Recording, Studio) {
    let recording = white();
    let mut studio = Studio::open(&recording);
    studio.apply([
        mask_over(10..200, EDGE, MaskEffect::HIGHLIGHT),
        style(0., aspect, VideoFit::Fit),
    ]);
    select_mask(&mut studio, 0);
    go(&mut studio, AT_REST);
    (recording, studio)
}

pub fn zoom_in(studio: &mut Studio) {
    studio.apply([zoom_over(30..200)]);
    let id = studio.session(|s, _| s.document().unwrap().zoom.cues[0].id);
    let set = ZoomSet {
        scale: Some(2.),
        focus: Some(ZoomFocus::Pinned { x: 0.25, y: 0.25 }),
        ..ZoomSet::new(id)
    };
    studio.apply([set.into()]);
    go(studio, ZOOMED_IN);
}

fn mask(studio: &mut Studio, index: usize) -> UnitRect {
    studio.session(|s, _| s.document().unwrap().masks[index].rect)
}

pub fn frame(studio: &mut Studio) -> Option<Bounds<Pixels>> {
    studio.app.settle();
    studio.update(|this, _, cx| this.pin().read(cx).placed_frame(cx))
}

pub fn lines(studio: &mut Studio) -> [Option<f64>; 2] {
    studio.update(|this, _, cx| this.pin().read(cx).snapped_to())
}

fn is_near(studio: &mut Studio, wanted: UnitRect) {
    let got = mask(studio, 0);
    let away = [
        got.x - wanted.x,
        got.y - wanted.y,
        got.w - wanted.w,
        got.h - wanted.h,
    ];
    let is_near = away.iter().all(|by| by.abs() < 0.004);
    assert!(is_near, "{got:?} is not {wanted:?}");
}

pub fn drag(studio: &mut Studio, from: Point<Pixels>, by: (f32, f32), keys: gpui::Modifiers) {
    let picture = studio.update(|this, _, cx| this.canvas().read(cx).place().unwrap());
    let by = point(picture.size.width * by.0, picture.size.height * by.1);
    studio.press(from);
    studio.hold(from + by / 2., keys);
    studio.hold(from + by, keys);
}

pub fn corner(studio: &mut Studio) -> Point<Pixels> {
    frame(studio).unwrap().bottom_right()
}

pub fn middle(studio: &mut Studio) -> Point<Pixels> {
    frame(studio).unwrap().center()
}

/// The part of the picture that the highlight leaves bright.
fn bright(studio: &mut Studio) -> Bounds<Pixels> {
    painted(studio, |[_, green, _]| green > 200)
}

pub fn painted(studio: &mut Studio, is_part: impl Fn([u8; 3]) -> bool) -> Bounds<Pixels> {
    studio.app.settle();
    let (picture, place) = studio.update(|this, _, cx| {
        let canvas = this.canvas().read(cx);
        (canvas.picture().unwrap().clone(), canvas.place().unwrap())
    });
    let (width, height) = {
        let size = picture.size(0);
        (size.width.0 as usize, size.height.0 as usize)
    };
    let bytes = picture.as_bytes(0).unwrap();
    let is_in = |x: usize, y: usize| {
        let at = (y * width + x) * 4;
        is_part([bytes[at], bytes[at + 1], bytes[at + 2]])
    };
    let xs: Vec<usize> = (0..width)
        .filter(|x| (0..height).any(|y| is_in(*x, y)))
        .collect();
    let ys: Vec<usize> = (0..height)
        .filter(|y| (0..width).any(|x| is_in(x, *y)))
        .collect();
    let at = |x: usize, y: usize| {
        let (across, down) = (x as f32 / width as f32, y as f32 / height as f32);
        place.origin + point(place.size.width * across, place.size.height * down)
    };
    Bounds::from_corners(
        at(xs[0], ys[0]),
        at(xs[xs.len() - 1] + 1, ys[ys.len() - 1] + 1),
    )
}

/// A frame that was not shown yet, so that the picture is of the document as it is now.
pub fn sits_on_what_is_painted(studio: &mut Studio, new_frame: i64, what: &str) {
    go(studio, new_frame);
    let mut left = 100;
    loop {
        let (frame, bright) = (frame(studio).unwrap(), bright(studio));
        let away = (frame.origin - bright.origin)
            .magnitude()
            .max((frame.bottom_right() - bright.bottom_right()).magnitude());
        if away < 3. {
            return;
        }
        // The last edit of a drag can be planned after the frame is shown.
        assert!(left > 0, "{what}: {frame:?} is not on {bright:?}");
        left -= 1;
        std::thread::sleep(Duration::from_millis(20));
        studio.pass(Duration::from_millis(20));
    }
}

#[test]
fn a_placed_frame_sits_on_what_is_painted() {
    needs_gpu!("a_placed_frame_sits_on_what_is_painted");
    let (_recording, mut studio) = masked(VideoAspect::Auto);
    sits_on_what_is_painted(&mut studio, AT_REST + 1, "at rest");
    studio.apply([style(0.1, VideoAspect::NineSixteen, VideoFit::Fit)]);
    sits_on_what_is_painted(&mut studio, AT_REST + 2, "in a tall frame with padding");
    studio.apply([style(0., VideoAspect::Auto, VideoFit::Fit)]);
    let crop = rect(0.1, 0.1, 0.8, 0.8);
    studio.apply([Op::from(CropSet { rect: Some(crop) })]);
    sits_on_what_is_painted(&mut studio, AT_REST + 3, "cropped");
    studio.key("ctrl-z");
    zoom_in(&mut studio);
    let zoomed = frame(&mut studio).unwrap();
    // The zoom shows the first half each way, so what starts at 0.2 starts at 0.4 of the picture.
    let start = on_picture(&mut studio, 0.4, 0.4);
    assert!((zoomed.origin - start).magnitude() < 3., "{zoomed:?}");
    studio.end();
}

#[test]
fn a_placed_mask_moves_and_is_sized_in_every_shape_of_frame() {
    needs_gpu!("a_placed_mask_moves_and_is_sized_in_every_shape_of_frame");
    for aspect in [VideoAspect::SixteenNine, VideoAspect::NineSixteen] {
        let (_recording, mut studio) = masked(aspect);
        // A wide video takes 81 of the 256 parts of the height of a tall frame.
        let down = if aspect == VideoAspect::SixteenNine {
            1.
        } else {
            81. / 256.
        };
        let steps = undo_steps(&mut studio);
        let from = middle(&mut studio);
        drag(&mut studio, from, (0.1, 0.1 * down), ALT);
        is_near(&mut studio, rect(0.3, 0.3, 0.3, 0.4));
        studio.release(from);
        assert_eq!(undo_steps(&mut studio), steps + 1);
        assert_eq!(last_step(&mut studio).as_deref(), Some("Move Highlight"));
        sits_on_what_is_painted(&mut studio, AT_REST + 1, "after a drag");

        let from = corner(&mut studio);
        drag(&mut studio, from, (0.1, -0.1 * down), ALT);
        studio.release(from);
        is_near(&mut studio, rect(0.3, 0.3, 0.4, 0.3));
        let bounds = frame(&mut studio).unwrap();
        // In the tall frame it is too low for handles on its sides.
        let (side, down) = match aspect {
            VideoAspect::SixteenNine => (point(bounds.left(), bounds.center().y), 0.1),
            _ => (bounds.origin, 0.),
        };
        drag(&mut studio, side, (0.1, down), ALT);
        studio.release(side);
        is_near(&mut studio, rect(0.4, 0.3, 0.3, 0.3));
        assert_eq!(undo_steps(&mut studio), steps + 3);
        assert_eq!(last_step(&mut studio).as_deref(), Some("Resize Highlight"));

        let from = corner(&mut studio);
        drag(&mut studio, from, (-0.9, -0.9), NONE);
        studio.release(from);
        is_near(&mut studio, rect(0.4, 0.3, 0.02, 0.02));
        studio.key("ctrl-z");
        let from = middle(&mut studio);
        drag(&mut studio, from, (0.9, 0.9), NONE);
        studio.release(from);
        is_near(&mut studio, rect(0.7, 0.7, 0.3, 0.3));
        studio.end();
    }
}

#[test]
fn a_placed_mask_follows_the_pointer_inside_a_zoom() {
    needs_gpu!("a_placed_mask_follows_the_pointer_inside_a_zoom");
    let (_recording, mut studio) = masked(VideoAspect::Auto);
    zoom_in(&mut studio);
    let from = on_picture(&mut studio, 0.5, 0.5);
    drag(&mut studio, from, (-0.2, 0.1), ALT);
    studio.release(from);
    is_near(&mut studio, rect(0.1, 0.25, 0.3, 0.4));
    studio.end();
}

#[test]
fn a_placed_edge_snaps_to_the_frame_unless_alt_is_down() {
    needs_gpu!("a_placed_edge_snaps_to_the_frame_unless_alt_is_down");
    let (_recording, mut studio) = masked(VideoAspect::Auto);
    let from = middle(&mut studio);
    drag(&mut studio, from, (0.147, 0.102), NONE);
    assert_eq!(lines(&mut studio), [Some(960.), Some(540.)]);
    let snapped = mask(&mut studio, 0);
    assert!(
        (snapped.x + snapped.w / 2. - 0.5).abs() < 1e-9,
        "{snapped:?}"
    );
    let picture = on_picture(&mut studio, 0.5, 0.5);
    assert!((middle(&mut studio) - picture).magnitude() < 1.);

    let by = on_picture(&mut studio, 0.147, 0.102) - on_picture(&mut studio, 0., 0.);
    studio.hold(from + by, ALT);
    assert_eq!(lines(&mut studio), [None, None]);
    is_near(&mut studio, rect(0.347, 0.302, 0.3, 0.4));
    studio.release(from);

    let from = corner(&mut studio);
    let edge = on_picture(&mut studio, 0.995, 0.8);
    studio.press(from);
    studio.hold(edge, NONE);
    assert_eq!(lines(&mut studio), [Some(1920.), None]);
    studio.release(edge);
    let sized = mask(&mut studio, 0);
    assert!((sized.x + sized.w - 1.).abs() < 1e-9, "{sized:?}");
    studio.end();
}

#[test]
fn escape_puts_a_placed_mask_back() {
    needs_gpu!("escape_puts_a_placed_mask_back");
    let (_recording, mut studio) = masked(VideoAspect::Auto);
    let steps = undo_steps(&mut studio);
    let from = middle(&mut studio);
    drag(&mut studio, from, (0.1, 0.1), ALT);
    assert_ne!(mask(&mut studio, 0), EDGE);
    studio.key("escape");
    assert_eq!(mask(&mut studio, 0), EDGE);
    studio.hold(from + point(px(50.), px(50.)), NONE);
    studio.release(from);
    assert_eq!(mask(&mut studio, 0), EDGE);
    assert_eq!(undo_steps(&mut studio), steps);
    assert_eq!(selected(&mut studio).len(), 1);
    studio.key("escape");
    assert_eq!(selected(&mut studio), []);
    assert_eq!(frame(&mut studio), None);
    studio.end();
}

#[test]
fn arrows_move_a_placed_mask_in_one_step() {
    needs_gpu!("arrows_move_a_placed_mask_in_one_step");
    let (_recording, mut studio) = masked(VideoAspect::Auto);
    let steps = undo_steps(&mut studio);
    let at = middle(&mut studio);
    studio.click(at, NONE);
    assert_eq!(mask(&mut studio, 0), EDGE, "a click moves nothing");
    let x = |studio: &mut Studio| (mask(studio, 0).x - EDGE.x) * 1920.;
    studio.key("right");
    let little = x(&mut studio);
    studio.key("shift-right");
    let more = x(&mut studio) - little;
    assert!(
        (little - 2.).abs() < 0.01 && (more - 20.).abs() < 0.01,
        "{little} {more}"
    );
    studio.key("down");
    assert_eq!(undo_steps(&mut studio), steps + 1);
    assert_eq!(studio.playback(|p, _| p.frame()), AT_REST);

    let from = middle(&mut studio);
    drag(&mut studio, from, (0.05, 0.), ALT);
    studio.release(from);
    studio.key("up");
    assert_eq!(undo_steps(&mut studio), steps + 3, "a drag ends the run");
    studio.end();
}

#[test]
fn a_click_picks_the_top_placed_mask() {
    needs_gpu!("a_click_picks_the_top_placed_mask");
    let (_recording, mut studio) = masked(VideoAspect::Auto);
    studio.apply([
        mask_over(10..200, rect(0.4, 0.4, 0.4, 0.4), MaskEffect::BLUR),
        mask_over(100..200, rect(0., 0., 1., 1.), MaskEffect::BLUR),
    ]);
    let ids = studio.session(|s, _| {
        let masks = s.document().unwrap().masks.iter();
        masks.map(|m| Item::Mask(m.id)).collect::<Vec<_>>()
    });
    studio.session(|s, cx| s.select([], cx));
    let nothing = on_picture(&mut studio, 0.9, 0.1);
    studio.click(nothing, NONE);
    assert_eq!(selected(&mut studio), []);
    let only_first = on_picture(&mut studio, 0.3, 0.3);
    studio.click(only_first, NONE);
    assert_eq!(selected(&mut studio), [ids[0]]);
    studio.click(nothing, NONE);
    assert_eq!(selected(&mut studio), [ids[0]], "it stays selected");

    let both = on_picture(&mut studio, 0.45, 0.5);
    drag(&mut studio, both, (-0.1, 0.), ALT);
    studio.release(both);
    is_near(&mut studio, rect(0.1, 0.2, 0.3, 0.4));
    studio.key("ctrl-z");
    studio.click(both, NONE);
    assert_eq!(selected(&mut studio), [ids[1]], "the top one");

    let before = mask(&mut studio, 0);
    drag(&mut studio, only_first, (0.1, 0.), ALT);
    studio.release(only_first);
    assert_eq!(selected(&mut studio), [ids[0]]);
    assert!(
        (mask(&mut studio, 0).x - before.x - 0.1).abs() < 0.004,
        "one press picks and moves"
    );
    studio.end();
}

#[test]
fn a_placed_frame_is_there_only_where_it_can_be_used() {
    needs_gpu!("a_placed_frame_is_there_only_where_it_can_be_used");
    let (recording, mut studio) = masked(VideoAspect::Auto);
    assert!(frame(&mut studio).is_some());
    go(&mut studio, 5);
    assert_eq!(frame(&mut studio), None, "before it starts");
    go(&mut studio, AT_REST);
    studio.key("space");
    assert_eq!(frame(&mut studio), None, "while playing");
    studio.key("space");
    let crop = rect(0.6, 0.6, 0.4, 0.4);
    studio.apply([Op::from(CropSet { rect: Some(crop) })]);
    go(&mut studio, AT_REST);
    assert_eq!(frame(&mut studio), None, "cropped away");
    studio.key("ctrl-z");
    assert!(frame(&mut studio).is_some());
    studio.pass(es_studio_ui::AUTOSAVE_DELAY);
    studio.end();

    let agent = recording.agent();
    let mut studio = Studio::open(&recording);
    select_mask(&mut studio, 0);
    go(&mut studio, AT_REST);
    assert_eq!(frame(&mut studio), None, "read-only");
    studio.end();
    drop(agent);
}
