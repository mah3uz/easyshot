use crate::canvas_pin::{go, on_picture, style};
use crate::canvas_placed::{
    mask_over, painted, rect, select_mask, sits_on_what_is_painted, white, zoom_in,
};
use crate::inspector::{last_step, undo_steps};
use crate::recording::Recording;
use crate::sources::video;
use crate::studio::{Studio, gpu, marker_at};
use crate::timeline::{ALT, NONE};
use crate::timeline_drawings::{add, is_typing, until_typing};
use es_anno::crop::{AspectPreset, CropState};
use es_model::studio::{MaskEffect, UnitRect, VideoAspect, VideoFit};
use es_studio::ops::CropSet;
use es_studio_ui::AgentChange;
use es_studio_ui::inspector::{Side, Tab};
use es_studio_ui::timeline::Spot;
use es_studio_ui::window::Cropping;
use gpui::{Bounds, Context, Focusable, Pixels, Point, point, px};
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const AT_REST: i64 = 20;

impl Studio {
    pub fn cropping<R>(&mut self, f: impl FnOnce(&mut Cropping, &mut Context<Cropping>) -> R) -> R {
        self.update(|this, _, cx| this.cropping().clone().update(cx, f))
    }

    pub fn begin_crop(&mut self) {
        self.key("shift-c");
        assert!(self.is_cropping());
        self.crop_frame();
    }

    fn is_cropping(&mut self) -> bool {
        self.cropping(|c, _| c.is_cropping())
    }

    pub fn crop_frame(&mut self) -> Bounds<Pixels> {
        let window = self.window.clone();
        self.app.until("the crop's frame", |cx| {
            window.read(cx).cropping().read(cx).frame(cx).is_some()
        });
        self.cropping(|c, cx| c.frame(cx)).unwrap()
    }

    fn crop_state(&mut self) -> CropState {
        self.cropping(|c, _| c.state().cloned()).unwrap()
    }

    pub fn crop(&mut self) -> Option<UnitRect> {
        self.session(|s, _| s.document().unwrap().crop)
    }

    fn drag_to(&mut self, from: Point<Pixels>, to: Point<Pixels>, keys: gpui::Modifiers) {
        self.press(from);
        self.hold(from + (to - from) / 2., keys);
        self.hold(to, keys);
        self.release(to);
    }
}

fn studio() -> (Recording, Studio) {
    let recording = white();
    let mut studio = Studio::open(&recording);
    studio.apply([style(0.1, VideoAspect::Auto, VideoFit::Fit)]);
    go(&mut studio, AT_REST);
    (recording, studio)
}

fn is_near(got: Option<UnitRect>, wanted: UnitRect) {
    let got = got.unwrap();
    let away = [
        got.x - wanted.x,
        got.y - wanted.y,
        got.w - wanted.w,
        got.h - wanted.h,
    ];
    let is_near = away.iter().all(|by| by.abs() < 0.006);
    assert!(is_near, "{got:?} is not {wanted:?}");
}

fn is_painted_at(studio: &mut Studio, wanted: Bounds<Pixels>, is_part: fn([u8; 3]) -> bool) {
    let got = painted(studio, is_part);
    let away = (got.origin - wanted.origin)
        .magnitude()
        .max((got.bottom_right() - wanted.bottom_right()).magnitude());
    assert!(away < 4., "{got:?} is not {wanted:?}");
}

#[test]
fn a_dragged_crop_is_the_part_of_the_video_under_its_frame_in_one_step() {
    needs_gpu!("a_dragged_crop_is_the_part_of_the_video_under_its_frame_in_one_step");
    let (_recording, mut studio) = studio();
    let steps = undo_steps(&mut studio);
    studio.begin_crop();
    let whole = studio.crop_frame();
    is_painted_at(&mut studio, whole, |[_, green, _]| green > 200);
    let to = on_picture(&mut studio, 0.7, 0.8);
    studio.drag_to(whole.bottom_right(), to, NONE);
    let from = studio.crop_frame().center();
    let by = to - on_picture(&mut studio, 0.6, 0.7);
    studio.drag_to(from, from + by, NONE);
    assert_eq!(studio.crop(), None, "not before it is done");
    assert_eq!(undo_steps(&mut studio), steps);
    studio.key("enter");
    assert!(!studio.is_cropping());
    is_near(studio.crop(), rect(0.1, 0.1, 0.7, 0.8));
    assert_eq!(undo_steps(&mut studio), steps + 1);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Crop Video"));
    studio.key("ctrl-z");
    assert_eq!(studio.crop(), None);
    studio.end();
}

#[test]
fn a_chosen_shape_is_kept_by_a_drag_and_by_a_typed_size() {
    needs_gpu!("a_chosen_shape_is_kept_by_a_drag_and_by_a_typed_size");
    let (_recording, mut studio) = studio();
    studio.begin_crop();
    studio.cropping(|c, cx| c.set_aspect(AspectPreset::Square, cx));
    assert_eq!(studio.crop_state().output_size(), (360, 360));
    let corner = studio.crop_frame().bottom_right();
    studio.drag_to(corner, corner - point(px(90.), px(90.)), NONE);
    let (width, height) = studio.crop_state().output_size();
    assert_eq!(width, height);
    assert!((100..340).contains(&width), "{width}");

    let slider = studio.inspector(|i, _, _| i.crop_size(Side::Width).unwrap().clone());
    assert_eq!(
        studio.app.cx.update(|cx| slider.read(cx).value()),
        f64::from(width)
    );
    studio.cropping(|c, cx| c.set_aspect(AspectPreset::Portrait9x16, cx));
    let track = studio.app.cx.update(|cx| slider.read(cx).track());
    let at = point(track.left() + track.size.width / 2., track.center().y);
    studio.click(at, NONE);
    let (width, height) = studio.crop_state().output_size();
    let ratio = f64::from(width) / f64::from(height);
    assert!((ratio - 9. / 16.).abs() < 0.01, "{width} by {height}");
    let shown = studio.app.cx.update(|cx| slider.read(cx).value());
    assert_eq!(shown, f64::from(width), "the size follows the frame");

    studio.cropping(|c, cx| c.done(cx));
    let crop = studio.crop().unwrap();
    let ratio = crop.w * 640. / (crop.h * 360.);
    assert!((ratio - 9. / 16.).abs() < 0.01, "{crop:?}");
    studio.end();
}

#[test]
fn a_size_can_be_typed_and_its_enter_is_not_done() {
    needs_gpu!("a_size_can_be_typed_and_its_enter_is_not_done");
    let (_recording, mut studio) = studio();
    studio.update(|_, window, _| window.activate_window());
    studio.begin_crop();
    studio.cropping(|c, cx| c.set_aspect(AspectPreset::Landscape16x9, cx));
    studio.inspector(|i, window, cx| {
        let slider = i.crop_size(Side::Width).unwrap().clone();
        window.focus(&slider.read(cx).focus_handle(cx), cx);
    });
    studio.key("tab");
    for key in ["3", "2", "0", "enter"] {
        studio.type_key(key);
    }
    assert!(studio.is_cropping());
    assert_eq!(studio.crop_state().output_size(), (320, 180));
    assert_eq!(studio.crop(), None);
    studio.end();
}

#[test]
fn cancel_changes_nothing_and_the_next_crop_starts_from_the_last() {
    needs_gpu!("cancel_changes_nothing_and_the_next_crop_starts_from_the_last");
    let (_recording, mut studio) = studio();
    let crop = rect(0.25, 0.25, 0.5, 0.5);
    studio.apply([CropSet { rect: Some(crop) }.into()]);
    let steps = undo_steps(&mut studio);
    for cancel in ["escape", "shift-c"] {
        studio.begin_crop();
        assert_eq!(studio.crop_state().output_size(), (320, 180));
        studio.key("right");
        studio.key("shift-down");
        let moved = studio.crop_state().pixel_region();
        assert_eq!((moved.x, moved.y), (161, 100));
        studio.key(cancel);
        assert!(!studio.is_cropping(), "{cancel}");
        assert_eq!(studio.crop(), Some(crop));
        assert_eq!(undo_steps(&mut studio), steps);
    }

    studio.begin_crop();
    let corner = studio.crop_frame().bottom_right();
    studio.press(corner);
    studio.hold(corner - point(px(60.), px(60.)), NONE);
    assert_ne!(studio.crop_state().output_size(), (320, 180));
    studio.key("escape");
    assert!(studio.is_cropping(), "the first press ends the drag alone");
    assert_eq!(studio.crop_state().output_size(), (320, 180));
    studio.release(corner);
    studio.key("enter");
    assert_eq!(undo_steps(&mut studio), steps, "the same crop is no step");

    studio.begin_crop();
    studio.cropping(|c, cx| c.reset(cx));
    studio.key("enter");
    assert_eq!(studio.crop(), None, "all of the video is no crop");
    assert_eq!(last_step(&mut studio).as_deref(), Some("Remove Crop"));
    studio.end();
}

#[test]
fn a_crop_snaps_and_with_alt_is_sized_from_its_middle() {
    needs_gpu!("a_crop_snaps_and_with_alt_is_sized_from_its_middle");
    let (_recording, mut studio) = studio();
    let crop = rect(0.1, 0.1, 0.4, 0.4);
    studio.apply([CropSet { rect: Some(crop) }.into()]);
    studio.begin_crop();
    let from = studio.crop_frame().bottom_right();
    let near = on_picture(&mut studio, 0.5, 0.5) + point(px(5.), px(-4.));
    studio.press(from);
    studio.hold(from + (near - from) / 2., NONE);
    studio.hold(near, NONE);
    let lines = studio.cropping(|c, _| c.snapped_to());
    assert_eq!(lines, [Some(320.), Some(180.)]);
    studio.release(near);
    assert_eq!(studio.crop_state().output_size(), (256, 144));

    let middle = studio.crop_frame().center();
    let from = studio.crop_frame().bottom_right();
    studio.drag_to(from, from + point(px(20.), px(20.)), ALT);
    let away = (studio.crop_frame().center() - middle).magnitude();
    assert!(away < 1.5, "{away}");
    assert!(studio.crop_state().output_size().0 > 256);
    studio.end();
}

#[test]
fn what_lies_on_the_video_stays_where_it_was_on_it() {
    needs_gpu!("what_lies_on_the_video_stays_where_it_was_on_it");
    let (_recording, mut studio) = studio();
    let mask = rect(0.3, 0.3, 0.2, 0.3);
    studio.apply([mask_over(10..200, mask, MaskEffect::HIGHLIGHT)]);
    zoom_in(&mut studio);
    studio.begin_crop();
    let start = on_picture(&mut studio, 0.3, 0.3);
    let end = on_picture(&mut studio, 0.5, 0.6);
    let unzoomed = Bounds::from_corners(start, end);
    is_painted_at(&mut studio, unzoomed, |[_, green, _]| green > 200);
    studio.key("escape");
    go(&mut studio, AT_REST);
    select_mask(&mut studio, 0);
    sits_on_what_is_painted(&mut studio, AT_REST + 1, "before");
    let before = studio.session(|s, _| s.document().unwrap().clone());

    studio.begin_crop();
    let on_the_mask = on_picture(&mut studio, 0.4, 0.45);
    studio.drag_to(on_the_mask, on_the_mask + point(px(40.), px(0.)), NONE);
    let corner = studio.crop_frame().bottom_right();
    let to = on_picture(&mut studio, 0.75, 0.8);
    studio.drag_to(corner, to, NONE);
    studio.key("enter");
    is_near(studio.crop(), rect(0., 0., 0.75, 0.8));
    let after = studio.session(|s, _| s.document().unwrap().clone());
    assert_eq!((&after.masks, &after.zoom), (&before.masks, &before.zoom));
    sits_on_what_is_painted(&mut studio, AT_REST + 2, "after");

    studio.apply([style(0., VideoAspect::NineSixteen, VideoFit::Fill)]);
    go(&mut studio, AT_REST + 3);
    let picture = studio.update(|this, _, cx| this.canvas().read(cx).place().unwrap());
    studio.begin_crop();
    let whole = studio.update(|this, _, cx| this.canvas().read(cx).place().unwrap());
    let shape = |b: Bounds<Pixels>| b.size.width / b.size.height;
    assert!((shape(whole) - 16. / 9.).abs() < 0.02, "{whole:?}");
    studio.key("escape");
    studio.wait_for_picture();
    go(&mut studio, AT_REST + 4);
    let again = studio.update(|this, _, cx| this.canvas().read(cx).place().unwrap());
    assert!(
        (shape(again) - 9. / 16.).abs() < 0.02,
        "{picture:?} {again:?}"
    );
    studio.end();
}

#[test]
fn changes_from_elsewhere_leave_a_crop_in_a_sound_state() {
    needs_gpu!("changes_from_elsewhere_leave_a_crop_in_a_sound_state");
    let (recording, mut studio) = studio();
    studio.mark("mine");
    studio.begin_crop();
    studio.key("right");
    let corner = studio.crop_frame().bottom_right();
    let to = on_picture(&mut studio, 0.5, 0.5);
    studio.drag_to(corner, to, NONE);
    let state = studio.crop_state();

    for key in ["ctrl-z", "s", "m"] {
        let before = studio.session(|s, _| s.document().unwrap().clone());
        studio.key(key);
        let after = studio.session(|s, _| s.document().unwrap().clone());
        assert_eq!(before, after, "{key} waits");
    }
    assert!(!studio.export(|e, _, cx| e.can_open(cx)));

    studio.session(|s, cx| s.undo(cx));
    assert_eq!(studio.crop_state().rect(), state.rect());
    let theirs = rect(0.2, 0.2, 0.6, 0.6);
    studio.update(|this, _, cx| {
        let mut work = this.agent_may_change(cx).unwrap();
        let ops = [CropSet { rect: Some(theirs) }.into(), marker_at(1., "a")];
        work.apply(&es_studio::ops::Batch::new(ops)).unwrap();
        this.take_from_agent(work, AgentChange::Edit, cx).unwrap();
    });
    assert_eq!(
        studio.crop_state().rect(),
        state.rect(),
        "the user's own stays"
    );

    studio.key("space");
    assert!(studio.playback(|p, _| p.is_playing()));
    studio.crop_frame();
    studio.key("space");
    studio.key("enter");
    is_near(studio.crop(), rect(0., 0., 0.5, 0.5));

    studio.begin_crop();
    studio.remove_every_clip();
    assert!(!studio.is_cropping(), "no video is left to crop");
    studio.session(|s, cx| s.undo(cx));
    studio.wait_for_picture();
    studio.begin_crop();
    studio.key("right");
    let crop = studio.crop();
    studio.end();
    assert_eq!(
        recording.on_disk().unwrap().crop,
        crop,
        "closing is no Done"
    );
}

#[test]
fn a_video_of_another_shape_loses_the_same_share_of_each_side() {
    needs_gpu!("a_video_of_another_shape_loses_the_same_share_of_each_side");
    let (recording, mut studio) = studio();
    let tall = video(&recording, "tall.mp4", "180x320", 2);
    studio.sources(|s, cx| s.add(vec![tall], Spot::End, cx));
    studio.until_added();
    studio.apply([style(0., VideoAspect::Auto, VideoFit::Fit)]);
    go(&mut studio, 260);
    studio.begin_crop();
    let picture = studio.update(|this, _, cx| this.canvas().read(cx).place().unwrap());
    let frame = studio.crop_frame();
    let shape = frame.size.width / frame.size.height;
    assert!(
        (shape - 9. / 16.).abs() < 0.02,
        "on the tall video: {frame:?}"
    );
    assert!((frame.center() - picture.center()).magnitude() < 2.);
    is_painted_at(&mut studio, frame, |c| c.iter().any(|v| *v > 60));
    let half = point(frame.center().x, frame.bottom());
    studio.drag_to(half, frame.center(), NONE);
    studio.key("enter");
    is_near(studio.crop(), rect(0., 0., 1., 0.5));
    studio.end();
}

#[test]
fn the_page_of_the_crop_comes_and_goes_with_it() {
    needs_gpu!("the_page_of_the_crop_comes_and_goes_with_it");
    let (_recording, mut studio) = studio();
    let tab = |studio: &mut Studio| studio.inspector(|i, _, _| i.tab());
    studio.inspector(|i, _, cx| i.show(Tab::Audio, cx));
    studio.begin_crop();
    assert_eq!(tab(&mut studio), Tab::Crop);
    studio.key("escape");
    assert_eq!(tab(&mut studio), Tab::Audio);
    studio.end();
}

#[test]
fn a_text_added_while_cropping_is_typed_in_once_it_can_be_seen() {
    needs_gpu!("a_text_added_while_cropping_is_typed_in_once_it_can_be_seen");
    let (_recording, mut studio) = studio();
    studio.begin_crop();
    add(&mut studio, "Text");
    studio.crop_frame();
    studio.pass(Duration::from_secs(1));
    assert!(studio.is_cropping() && !is_typing(&mut studio));
    studio.cropping(|c, cx| c.done(cx));
    until_typing(&mut studio);
}
