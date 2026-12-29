#![allow(clippy::single_range_in_vec_init)]

use crate::canvas_pin::go;
use crate::canvas_placed::{frame as frame_on_the_picture, mask_over, rect};
use crate::inspector::{last_step, tall, undo_steps};
use crate::inspector_picked_sounds::{select, slide, words};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, NONE, beside, frame, long, on_clip, seek, selected, split};
use crate::timeline_marks::{at_speed, refused};
use crate::timeline_menus::{on_empty, on_track, opened, pick, under_the_tracks};
use crate::timeline_sounds::document;
use crate::timeline_zooms::{cut, zoom_over};
use es_model::studio::{FrameRate, Mask, MaskEffect, UnitRect, ZoomFocus};
use es_studio::ops::{ClipMove, ZoomSet};
use es_studio_ui::Item;
use es_studio_ui::inspector::{PickedKnob, Tab};
use gpui::{Pixels, Point};
use std::ops::Range;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const HERE: &str = "Add Blur or Highlight Here";
const PLACE: UnitRect = rect(0.2, 0.2, 0.3, 0.4);

fn masks(studio: &mut Studio) -> Vec<Mask> {
    document(studio).masks
}

fn items(studio: &mut Studio) -> Vec<Item> {
    masks(studio).iter().map(|m| Item::Mask(m.id)).collect()
}

fn effects(studio: &mut Studio) -> Vec<MaskEffect> {
    masks(studio).iter().map(|m| m.effect).collect()
}

fn in_the_source(studio: &mut Studio) -> Vec<Range<i64>> {
    let frame = |t| FrameRate::FPS_30.nearest_frame(t);
    let masks = masks(studio);
    let spans = masks.iter().map(|m| frame(m.span.start)..frame(m.span.end));
    spans.collect()
}

/// The row of each and where it is, row by row.
fn shown(studio: &mut Studio) -> Vec<(usize, Vec<Range<i64>>)> {
    studio.timeline(|t, _| {
        let masks = t.masks().iter();
        masks.map(|m| (m.level, m.on.places())).collect()
    })
}

pub fn on_mask(studio: &mut Studio, index: usize, frame: i64) -> Point<Pixels> {
    let item = items(studio)[index];
    let place = studio.timeline(|t, cx| t.piece_place(item, frame, cx));
    place.unwrap_or_else(|| panic!("{item:?} is not shown"))
}

pub fn open_add(studio: &mut Studio) {
    studio.update(|this, window, cx| {
        let timeline = this.timeline().clone();
        timeline.update(cx, |t, cx| t.open_add_menu(window, cx));
    });
}

/// With a menu open whose row of this name has the three effects under it.
pub fn pick_under(studio: &mut Studio, row: &str, effect: usize) {
    let choices = studio.choices();
    let at = choices.iter().position(|choice| choice == row).unwrap();
    for _ in 0..=at {
        studio.key("down");
    }
    studio.key("right");
    for _ in 0..effect {
        studio.key("down");
    }
    studio.key("enter");
    assert!(!studio.timeline(|t, _| t.has_menu()), "it closes");
}

fn add(studio: &mut Studio, effect: usize) {
    open_add(studio);
    pick_under(studio, "Blur or Highlight", effect);
}

fn drag(studio: &mut Studio, index: usize, inside: f32, from: i64, to: i64) {
    let from = beside(on_mask(studio, index, from), inside);
    let to = beside(on_mask(studio, index, to), inside);
    studio.press(from);
    studio.hold(to, ALT);
    studio.release(to);
}

fn with(effects: &[(Range<i64>, MaskEffect)]) -> (Recording, Studio) {
    let recording = long(8);
    let mut studio = tall(&recording);
    let masks = effects.iter();
    studio.apply(masks.map(|(frames, effect)| mask_over(frames.clone(), PLACE, *effect)));
    (recording, studio)
}

fn is_near(got: UnitRect, wanted: UnitRect) {
    let pairs = [
        (got.x, wanted.x),
        (got.y, wanted.y),
        (got.w, wanted.w),
        (got.h, wanted.h),
    ];
    let is_near = pairs.iter().all(|(a, b)| (a - b).abs() < 0.01);
    assert!(is_near, "{got:?} is not {wanted:?}");
}

#[test]
fn a_new_mask_is_one_step_and_its_frame_is_on_the_picture() {
    needs_gpu!("a_new_mask_is_one_step_and_its_frame_is_on_the_picture");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    let clip = on_clip(&mut studio, 10).y;
    go(&mut studio, 60);
    for (effect, (name, kind)) in [
        ("Add Blur", MaskEffect::BLUR),
        ("Add Pixelate", MaskEffect::PIXELATE),
        ("Add Highlight", MaskEffect::HIGHLIGHT),
    ]
    .into_iter()
    .enumerate()
    {
        add(&mut studio, effect);
        assert_eq!(shown(&mut studio), [(0, vec![60..150])]);
        assert_eq!(effects(&mut studio), [kind]);
        let third = 1. / 3.;
        is_near(masks(&mut studio)[0].rect, rect(third, third, third, third));
        assert_eq!(selected(&mut studio), items(&mut studio));
        assert_eq!(last_step(&mut studio).as_deref(), Some(name));
        assert_eq!(undo_steps(&mut studio), 1);
        go(&mut studio, 60);
        assert!(frame_on_the_picture(&mut studio).is_some());
        assert!(on_clip(&mut studio, 10).y > clip, "the video makes room");
        studio.key("ctrl-z");
        assert_eq!(on_clip(&mut studio, 10).y, clip);
    }
    studio.end();
}

#[test]
fn a_new_mask_goes_over_a_cut_and_fits_before_the_end_of_the_video() {
    needs_gpu!("a_new_mask_goes_over_a_cut_and_fits_before_the_end_of_the_video");
    let recording = long(8);
    let mut studio = tall(&recording);
    studio.apply([cut(90..120)]);
    seek(&mut studio, 60);
    add(&mut studio, 0);
    assert_eq!(shown(&mut studio), [(0, vec![60..150])], "3 s are seen");
    assert_eq!(in_the_source(&mut studio), [60..180]);
    studio.key("ctrl-z");
    seek(&mut studio, 90);
    add(&mut studio, 0);
    assert_eq!(in_the_source(&mut studio), [120..210], "on the cut");
    studio.key("ctrl-z");

    seek(&mut studio, 180);
    add(&mut studio, 0);
    assert_eq!(shown(&mut studio), [(0, vec![180..210])], "what is left");
    studio.key("ctrl-z");
    seek(&mut studio, 209);
    add(&mut studio, 0);
    assert_eq!(shown(&mut studio), [(0, vec![120..210])]);
    assert_eq!(frame(&mut studio), 209, "it is there already");
    assert_eq!(refused(&mut studio), None);
    studio.end();
}

#[test]
fn a_new_mask_lies_in_the_middle_of_what_a_zoom_shows() {
    needs_gpu!("a_new_mask_lies_in_the_middle_of_what_a_zoom_shows");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([zoom_over(30..200)]);
    let zoom = document(&mut studio).zoom.cues[0].id;
    let set = ZoomSet {
        scale: Some(2.),
        focus: Some(ZoomFocus::Pinned { x: 0.25, y: 0.25 }),
        ..ZoomSet::new(zoom)
    };
    studio.apply([set.into()]);
    go(&mut studio, 140);
    add(&mut studio, 0);
    let sixth = 1. / 6.;
    is_near(masks(&mut studio)[0].rect, rect(sixth, sixth, sixth, sixth));
    studio.end();
}

#[test]
fn a_menu_adds_a_mask_where_the_pointer_was() {
    needs_gpu!("a_menu_adds_a_mask_where_the_pointer_was");
    let recording = long(8);
    let mut studio = tall(&recording);
    seek(&mut studio, 10);
    let under = under_the_tracks(&mut studio, 120);
    studio.right_click(under);
    pick_under(&mut studio, HERE, 2);
    assert_eq!(shown(&mut studio), [(0, vec![120..210])]);
    assert_eq!(frame(&mut studio), 120, "it goes to the new one");

    let track = on_empty(&mut studio, "Effects", 15);
    studio.right_click(track);
    pick_under(&mut studio, HERE, 0);
    assert_eq!(
        shown(&mut studio),
        [(0, vec![15..105]), (0, vec![120..210])]
    );
    seek(&mut studio, 60);
    let name = on_track(&mut studio, "Effects");
    studio.right_click(name);
    pick_under(&mut studio, "Add Blur or Highlight", 1);
    assert_eq!(shown(&mut studio)[2], (1, vec![60..150]));
    pick(&mut studio, name, "Select All on This Track");
    assert_eq!(selected(&mut studio).len(), 3, "in both rows");
    studio.end();
}

#[test]
fn a_mask_follows_cuts_speed_and_the_order_of_the_clips() {
    needs_gpu!("a_mask_follows_cuts_speed_and_the_order_of_the_clips");
    let (_recording, mut studio) = with(&[(60..150, MaskEffect::BLUR)]);
    studio.apply([cut(0..30)]);
    assert_eq!(shown(&mut studio), [(0, vec![30..120])]);
    studio.apply([cut(60..90)]);
    assert_eq!(shown(&mut studio), [(0, vec![30..90])]);
    studio.key("ctrl-z");
    studio.key("ctrl-z");
    let faster = at_speed(&mut studio, 0, 200);
    studio.apply([faster]);
    assert_eq!(shown(&mut studio), [(0, vec![30..75])]);
    studio.key("ctrl-z");
    studio.apply([split(120, 30)]);
    let id = document(&mut studio).clips[1].id.into();
    studio.apply([ClipMove { id, index: 0 }.into()]);
    assert_eq!(shown(&mut studio), [(0, vec![0..30, 180..240])]);
    studio.key("ctrl-z");
    studio.key("ctrl-z");
    studio.apply([cut(50..160)]);
    assert_eq!(shown(&mut studio), [], "all of it was cut out");
    studio.end();
}

#[test]
fn masks_at_the_same_time_lie_in_rows_and_others_share_one() {
    needs_gpu!("masks_at_the_same_time_lie_in_rows_and_others_share_one");
    let (_recording, mut studio) = with(&[
        (30..90, MaskEffect::BLUR),
        (60..120, MaskEffect::PIXELATE),
        (90..150, MaskEffect::HIGHLIGHT),
    ]);
    let rows = [(0, vec![30..90]), (0, vec![90..150]), (1, vec![60..120])];
    assert_eq!(shown(&mut studio), rows);
    let second = on_mask(&mut studio, 1, 100);
    studio.click(second, NONE);
    assert_eq!(selected(&mut studio), [items(&mut studio)[1]]);
    drag(&mut studio, 1, 0., 90, 210);
    let rows = [(0, vec![30..90]), (0, vec![90..150]), (0, vec![180..240])];
    assert_eq!(
        shown(&mut studio),
        rows,
        "the row it no longer needs is gone"
    );
    studio.end();
}

#[test]
fn a_mask_is_moved_and_trimmed_in_one_step_and_stops_at_the_least_length() {
    needs_gpu!("a_mask_is_moved_and_trimmed_in_one_step_and_stops_at_the_least_length");
    let (_recording, mut studio) = with(&[(60..120, MaskEffect::BLUR)]);
    drag(&mut studio, 0, 0., 90, 110);
    assert_eq!(in_the_source(&mut studio), [80..140]);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Move Blur"));
    assert_eq!(undo_steps(&mut studio), 2);
    drag(&mut studio, 0, -3., 140, 170);
    assert_eq!(in_the_source(&mut studio), [80..170]);
    assert_eq!(
        last_step(&mut studio).as_deref(),
        Some("Change Blur Length")
    );
    drag(&mut studio, 0, 3., 80, 230);
    assert_eq!(in_the_source(&mut studio), [166..170]);
    studio.key("ctrl-z");
    drag(&mut studio, 0, 0., 120, 30);
    assert_eq!(
        in_the_source(&mut studio)[0].start,
        0,
        "not before the start"
    );
    studio.key("alt-right");
    studio.key("alt-right");
    assert_eq!(in_the_source(&mut studio)[0].start, 2);
    assert_eq!(undo_steps(&mut studio), 5, "a run of keys is one step");
    studio.end();
}

#[test]
fn a_mask_is_split_duplicated_and_removed() {
    needs_gpu!("a_mask_is_split_duplicated_and_removed");
    let look = MaskEffect::Pixelate { block: 0.05 };
    let (_recording, mut studio) = with(&[(60..120, look)]);
    let first = items(&mut studio);
    select(&mut studio, &first);
    seek(&mut studio, 62);
    studio.key("ctrl-b");
    assert!(refused(&mut studio).unwrap().contains("0.12 seconds"));
    seek(&mut studio, 200);
    studio.key("ctrl-b");
    assert!(refused(&mut studio).unwrap().contains("isn't shown here"));
    seek(&mut studio, 80);
    studio.key("ctrl-b");
    assert_eq!(in_the_source(&mut studio), [60..80, 80..120]);
    assert_eq!(undo_steps(&mut studio), 2);
    assert_eq!(document(&mut studio).clips.len(), 1, "the clip is whole");
    let at = on_mask(&mut studio, 1, 100);
    let of_a_mask = [
        "Go To",
        "Split Here",
        "Duplicate",
        "Blur",
        "Pixelate",
        "Highlight",
        "Settings",
        "Remove Effect",
    ];
    assert_eq!(opened(&mut studio, at), of_a_mask);
    pick(&mut studio, at, "Split Here");
    assert_eq!(in_the_source(&mut studio), [60..80, 80..100, 100..120]);
    studio.key("ctrl-z");

    pick(&mut studio, at, "Duplicate");
    assert_eq!(in_the_source(&mut studio)[2], 120..160, "after it");
    let all = masks(&mut studio);
    assert_eq!((all[2].effect, all[2].rect), (look, PLACE));
    assert_eq!(selected(&mut studio), [items(&mut studio)[2]]);
    studio.key("delete");
    assert_eq!(in_the_source(&mut studio), [60..80, 80..120]);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Remove Effect"));
    drag(&mut studio, 1, -3., 120, 240);
    pick(&mut studio, at, "Duplicate");
    let rows = shown(&mut studio);
    assert_eq!(rows[1..], [(0, vec![80..240]), (1, vec![80..240])]);
    studio.end();
}

#[test]
fn another_effect_keeps_the_place_and_the_time_of_every_selected_mask() {
    needs_gpu!("another_effect_keeps_the_place_and_the_time_of_every_selected_mask");
    let own = MaskEffect::Pixelate { block: 0.05 };
    let (_recording, mut studio) = with(&[
        (30..90, MaskEffect::BLUR),
        (60..120, own),
        (150..200, MaskEffect::HIGHLIGHT),
    ]);
    let before = masks(&mut studio);
    let all = items(&mut studio);
    select(&mut studio, &all[..2]);
    let first = on_mask(&mut studio, 0, 50);
    let steps = undo_steps(&mut studio);
    pick(&mut studio, first, "Pixelate");
    let now = effects(&mut studio);
    assert_eq!(now, [MaskEffect::PIXELATE, own, MaskEffect::HIGHLIGHT]);
    let after = masks(&mut studio);
    let place = |m: &Mask| (m.id, m.span, m.rect);
    assert!(before.iter().map(place).eq(after.iter().map(place)));
    assert_eq!(undo_steps(&mut studio), steps + 1);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Change Effect"));
    studio.end();
}

fn tabs(studio: &mut Studio) -> (bool, Tab) {
    studio.inspector(|i, _, cx| (i.tabs_shown(cx).contains(&Tab::Mask), i.tab()))
}

#[test]
fn a_picked_mask_has_a_tab_and_each_slide_is_one_step() {
    needs_gpu!("a_picked_mask_has_a_tab_and_each_slide_is_one_step");
    let (_recording, mut studio) = with(&[
        (0..60, MaskEffect::BLUR),
        (60..120, MaskEffect::PIXELATE),
        (120..200, MaskEffect::HIGHLIGHT),
        (200..230, MaskEffect::Blur { amount: 0.2 }),
    ]);
    let all = items(&mut studio);
    assert_eq!(tabs(&mut studio), (false, Tab::Background));
    let first = on_mask(&mut studio, 0, 30);
    studio.click(first, NONE);
    assert_eq!(tabs(&mut studio), (true, Tab::Background), "it stays shut");
    pick(&mut studio, first, "Settings");
    assert_eq!(tabs(&mut studio), (true, Tab::Mask));

    let steps = undo_steps(&mut studio);
    for (i, knob, words_of_it, step) in [
        (0, PickedKnob::BlurStrength, "55%", "Change Blur Strength"),
        (1, PickedKnob::BlockSize, "16 px", "Change Block Size"),
        (2, PickedKnob::DimOutside, "60%", "Change Dimming"),
    ] {
        select(&mut studio, &all[i..=i]);
        assert_eq!(words(&mut studio, knob), words_of_it);
        slide(&mut studio, knob, &[0.2, 0.7, 1.]);
        assert_eq!(undo_steps(&mut studio), steps + i + 1);
        assert_eq!(last_step(&mut studio).as_deref(), Some(step));
    }
    let now = effects(&mut studio);
    let most = [
        MaskEffect::Blur { amount: 1. },
        MaskEffect::Pixelate { block: 80. / 1080. },
        MaskEffect::Highlight { dim: 1. },
    ];
    assert_eq!(now[..3], most);

    select(&mut studio, &all);
    assert_eq!(words(&mut studio, PickedKnob::BlurStrength), "Mixed");
    slide(&mut studio, PickedKnob::BlurStrength, &[0.5, 0.]);
    let none = MaskEffect::Blur { amount: 0. };
    assert_eq!(effects(&mut studio), [none, most[1], most[2], none]);
    studio.key("escape");
    assert_eq!(tabs(&mut studio), (false, Tab::Background));
    studio.end();
}
