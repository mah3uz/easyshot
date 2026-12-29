use crate::canvas_drawings::{card, drawn, words};
use crate::canvas_placed::{mask_over, rect};
use crate::inspector::picture;
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline_images::shows;
use es_model::TextProps;
use es_model::studio::{ClipId, MaskEffect, Ticks};
use es_studio::TimeMap;
use es_studio::ops::{Op, Split};
use es_studio_ui::inspector::Tab;
use es_studio_ui::timeline::Tool;
use es_studio_ui::{Item, State};
use gpui::{Modifiers, Pixels, Point, point, px};
use std::fs;
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub const NONE: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: false,
    function: false,
};
pub const CTRL: Modifiers = Modifiers {
    control: true,
    ..NONE
};
pub const ALT: Modifiers = Modifiers { alt: true, ..NONE };

pub fn long(seconds: u32) -> Recording {
    let video = format!("testsrc2=s=160x90:r=30:d={seconds}");
    let sound = format!("sine=d={seconds}");
    let inputs = ["-f", "lavfi", "-i", &video, "-f", "lavfi", "-i", &sound];
    Recording::made_of("demo.easyshot", &[&inputs[..], &["-g", "30"]].concat())
}

pub fn split(frame: i64, fps: i64) -> Op {
    Split {
        output_at: Some(Ticks(frame * Ticks::PER_SECOND / fps)),
        ..Split::default()
    }
    .into()
}

fn starts(studio: &mut Studio) -> Vec<i64> {
    let document = studio.session(|s, _| s.document().unwrap().clone());
    let map = TimeMap::new(&document);
    map.clips().iter().map(|c| c.first_frame).collect()
}

pub fn ids(studio: &mut Studio) -> Vec<ClipId> {
    studio.session(|s, _| s.document().unwrap().clips.iter().map(|c| c.id).collect())
}

pub fn selected(studio: &mut Studio) -> Vec<Item> {
    studio.session(|s, _| s.selection().iter().copied().collect())
}

pub fn frame(studio: &mut Studio) -> i64 {
    studio.playback(|p, _| p.frame())
}

fn on_ruler(studio: &mut Studio, frame: i64) -> Point<Pixels> {
    studio.timeline(|t, _| t.place(frame))
}

pub fn on_clip(studio: &mut Studio, frame: i64) -> Point<Pixels> {
    studio.timeline(|t, _| t.clip_place(frame))
}

pub fn seek(studio: &mut Studio, frame: i64) {
    let at = on_ruler(studio, frame);
    studio.click(at, ALT);
}

pub fn beside(at: Point<Pixels>, by: f32) -> Point<Pixels> {
    at + point(px(by), px(0.))
}

#[test]
fn the_ruler_seeks_to_the_frame_under_the_pointer() {
    needs_gpu!("the_ruler_seeks_to_the_frame_under_the_pointer");
    let recording = long(4);
    let mut studio = Studio::open(&recording);
    seek(&mut studio, 33);
    assert_eq!(frame(&mut studio), 33);
    studio.until_shown(33);

    let from = on_ruler(&mut studio, 33);
    studio.press(from);
    for on_the_way in [50, 90, 71] {
        let to = on_ruler(&mut studio, on_the_way);
        studio.move_to(to, true);
        assert_eq!(frame(&mut studio), on_the_way);
        assert!(studio.playback(|p, _| p.is_dragging()));
    }
    let to = on_ruler(&mut studio, 64);
    studio.release(to);
    assert!(!studio.playback(|p, _| p.is_dragging()));
    studio.until_shown(64);
    let after = on_ruler(&mut studio, 10);
    studio.move_to(after, false);
    assert_eq!(frame(&mut studio), 64);
    studio.end();
}

#[test]
fn the_ruler_snaps_to_the_start_of_a_clip_unless_told_not_to() {
    needs_gpu!("the_ruler_snaps_to_the_start_of_a_clip_unless_told_not_to");
    let recording = long(20);
    let mut studio = Studio::open(&recording);
    studio.apply([split(300, 30)]);
    let near = beside(on_ruler(&mut studio, 300), 6.);
    studio.click(near, NONE);
    assert_eq!(frame(&mut studio), 300);
    studio.click(near, ALT);
    let free = frame(&mut studio);
    assert!(free > 300, "Alt lets go: {free}");
    studio.key("n");
    studio.click(near, NONE);
    assert_eq!(frame(&mut studio), free, "off after N");
    let far = beside(on_ruler(&mut studio, 300), 12.);
    studio.key("n");
    studio.click(far, NONE);
    assert!(frame(&mut studio) > free);
    studio.end();
}

#[test]
fn a_split_at_the_playhead_and_one_that_is_refused() {
    needs_gpu!("a_split_at_the_playhead_and_one_that_is_refused");
    let recording = long(4);
    let mut studio = Studio::open(&recording);
    seek(&mut studio, 40);
    studio.key("ctrl-b");
    assert_eq!(starts(&mut studio), [0, 40]);
    seek(&mut studio, 90);
    studio.key("c");
    assert_eq!(starts(&mut studio), [0, 40, 90]);
    let refused = |s: &mut Studio| s.timeline(|t, _| t.refused().cloned());
    assert_eq!(refused(&mut studio), None);

    let mut told = Vec::new();
    for place in [40, 42] {
        seek(&mut studio, place);
        studio.key("ctrl-b");
        assert_eq!(starts(&mut studio), [0, 40, 90]);
        told.push(refused(&mut studio).expect("a reason"));
    }
    assert_ne!(told[0], told[1]);
    studio.pass(Duration::from_secs(6));
    assert_eq!(refused(&mut studio), None);
    studio.key("ctrl-z");
    assert_eq!(starts(&mut studio), [0, 40], "a refusal is not a step");
    studio.end();
}

#[test]
fn the_split_tool_splits_where_it_is_clicked() {
    needs_gpu!("the_split_tool_splits_where_it_is_clicked");
    let recording = long(20);
    let mut studio = Studio::open(&recording);
    studio.key("s");
    assert_eq!(studio.timeline(|t, cx| t.tool(cx)), Tool::Split);
    let at = on_clip(&mut studio, 200);
    studio.click(at, NONE);
    assert_eq!(starts(&mut studio), [0, 200]);
    assert!(selected(&mut studio).is_empty());

    seek(&mut studio, 400);
    let near = beside(on_clip(&mut studio, 400), -6.);
    studio.click(near, NONE);
    assert_eq!(starts(&mut studio), [0, 200, 400], "at the playhead");
    studio.key("escape");
    assert_eq!(studio.timeline(|t, cx| t.tool(cx)), Tool::Select);
    studio.click(near, NONE);
    assert_eq!(starts(&mut studio).len(), 3);
    assert_eq!(selected(&mut studio).len(), 1);
    studio.end();
}

#[test]
fn deleting_two_clips_is_one_step_and_the_playhead_is_at_the_cut() {
    needs_gpu!("deleting_two_clips_is_one_step_and_the_playhead_is_at_the_cut");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(60, 30), split(120, 30), split(180, 30)]);
    let before = ids(&mut studio);
    studio.key("delete");
    assert_eq!(ids(&mut studio), before, "nothing is selected");

    seek(&mut studio, 100);
    for (place, modifiers) in [(90, NONE), (150, CTRL)] {
        let at = on_clip(&mut studio, place);
        studio.click(at, modifiers);
    }
    studio.key("delete");
    assert_eq!(ids(&mut studio), [before[0], before[3]]);
    assert_eq!(starts(&mut studio), [0, 60]);
    assert_eq!(frame(&mut studio), 60);
    studio.until_shown(60);
    assert!(selected(&mut studio).is_empty());
    studio.key("ctrl-z");
    assert_eq!(ids(&mut studio), before);

    studio.key("ctrl-a");
    studio.key("delete");
    assert!(ids(&mut studio).is_empty());
    studio.key("ctrl-b");
    studio.key("ctrl-=");
    studio.key("ctrl-z");
    assert_eq!(ids(&mut studio), before, "an empty timeline can be undone");
    studio.end();
}

#[test]
fn clips_are_selected_with_the_pointer() {
    needs_gpu!("clips_are_selected_with_the_pointer");
    let recording = long(6);
    let mut studio = Studio::open(&recording);
    studio.apply([split(60, 30), split(120, 30)]);
    let clips: Vec<Item> = ids(&mut studio).into_iter().map(Item::Clip).collect();
    let places = [30, 90, 150].map(|f| on_clip(&mut studio, f));
    studio.click(places[0], NONE);
    assert_eq!(selected(&mut studio), [clips[0]]);
    studio.click(places[2], CTRL);
    assert_eq!(selected(&mut studio), [clips[0], clips[2]]);
    studio.click(places[0], CTRL);
    assert_eq!(selected(&mut studio), [clips[2]]);
    studio.click(places[1], NONE);
    assert_eq!(selected(&mut studio), [clips[1]]);
    studio.key("escape");
    assert!(selected(&mut studio).is_empty());
    studio.key("ctrl-a");
    assert_eq!(selected(&mut studio).len(), 3);
    let under_the_lanes = places[1] + point(px(0.), px(125.));
    studio.click(under_the_lanes, NONE);
    assert!(selected(&mut studio).is_empty());
    studio.end();
}

#[test]
fn clips_are_reached_and_selected_with_the_keyboard() {
    needs_gpu!("clips_are_reached_and_selected_with_the_keyboard");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    let picture = picture(&recording, "logo.png");
    let (over, blur) = (rect(0.2, 0.2, 0.2, 0.2), MaskEffect::BLUR);
    studio.apply([
        split(60, 30),
        split(120, 30),
        shows(picture, 0, 30),
        mask_over(0..30, over, blur),
        drawn(&words(20., 20., "Look", 12.)),
        card(TextProps::default()),
    ]);
    let clips: Vec<Item> = ids(&mut studio).into_iter().map(Item::Clip).collect();
    studio.session(|s, cx| {
        let doc = s.document().unwrap();
        let one_of_each = [
            clips[2],
            Item::Image(doc.images[0].id),
            Item::Mask(doc.masks[0].id),
            Item::Annotation(doc.annotations[0].id),
            Item::TitleCard(doc.title_cards[0].id),
        ];
        s.select(one_of_each, cx);
    });
    studio.inspector(|i, _, cx| i.show(Tab::Background, cx));
    let tabs = studio.inspector(|i, _, cx| i.tabs_shown(cx).len());
    assert_eq!(
        tabs, 10,
        "every one but that of the crop, which has no timeline"
    );
    let is_there = |studio: &mut Studio| {
        studio.update(|this, window, cx| this.timeline().read(cx).is_focused(window))
    };
    let mut presses = 0;
    while !is_there(&mut studio) {
        studio.key("tab");
        presses += 1;
        assert!(presses <= 41, "Tab never reaches the clips");
    }
    for clip in &clips {
        assert!(is_there(&mut studio));
        studio.key("enter");
        assert_eq!(selected(&mut studio), [*clip]);
        studio.key("right");
    }
    assert!(is_there(&mut studio), "the arrows stay on the track");
    studio.key("tab");
    assert!(!is_there(&mut studio), "all clips are one stop");
    studio.key("shift-tab");
    assert!(is_there(&mut studio));
    studio.key("left");
    studio.key("enter");
    assert_eq!(selected(&mut studio), [clips[1]]);
    studio.end();
}

#[test]
fn the_wheel_zooms_around_the_pointer_and_an_edit_keeps_the_zoom() {
    needs_gpu!("the_wheel_zooms_around_the_pointer_and_an_edit_keeps_the_zoom");
    let recording = long(60);
    let mut studio = Studio::open(&recording);
    let at = on_ruler(&mut studio, 900);
    let away = |studio: &mut Studio| f32::from(on_ruler(studio, 900).x - at.x).abs();
    for _ in 0..4 {
        studio.wheel(at, 3., CTRL);
        assert!(away(&mut studio) < 0.1);
    }
    assert!(!studio.timeline(|t, _| t.is_fitted()));
    let level = studio.timeline(|t, _| t.zoom_level());
    studio.wheel(at, -1., NONE);
    assert!(away(&mut studio) > 30.);

    let place = on_ruler(&mut studio, 900);
    studio.apply([split(950, 30)]);
    assert_eq!(on_ruler(&mut studio, 900), place);
    studio.key("shift-z");
    assert!(studio.timeline(|t, _| t.is_fitted()));
    studio.apply([split(1500, 30)]);
    let last = on_clip(&mut studio, 1600);
    studio.click(last, NONE);
    studio.key("delete");
    assert!(studio.timeline(|t, _| t.is_fitted()));
    let end = on_ruler(&mut studio, 1500).x;
    assert!(end > px(1050.) && end < px(1100.), "{end:?}");
    studio.key("ctrl-=");
    assert!(studio.timeline(|t, _| t.zoom_level()) < level);
    studio.key("ctrl-0");
    assert!(studio.timeline(|t, _| t.is_fitted()));
    studio.end();
}

#[test]
fn the_view_follows_the_playhead_but_not_away_from_where_the_user_went() {
    needs_gpu!("the_view_follows_the_playhead_but_not_away_from_where_the_user_went");
    let recording = long(60);
    let mut studio = Studio::open(&recording);
    let start = on_ruler(&mut studio, 0);
    for _ in 0..30 {
        studio.wheel(start, 3., CTRL);
    }
    let start = on_ruler(&mut studio, 0).x;
    studio.key("space");
    studio.until("a page of frames", |p| p.frame() > 70);
    assert!(on_ruler(&mut studio, 0).x < start, "it followed");
    let now = frame(&mut studio);
    let head = on_ruler(&mut studio, now).x;
    assert!(head > px(100.) && head < px(1100.), "{head:?}");

    let on_lanes = on_clip(&mut studio, now);
    studio.wheel(on_lanes, -200., NONE);
    let gone = on_ruler(&mut studio, 0);
    let from = frame(&mut studio);
    studio.until("more frames", |p| p.frame() > from + 10);
    assert_eq!(on_ruler(&mut studio, 0), gone);
    studio.key("k");
    studio.until("a pause", |p| !p.is_playing());
    studio.key("home");
    assert_eq!(on_ruler(&mut studio, 0).x, start, "a jump shows its place");
    studio.end();
}

#[test]
fn a_read_only_video_can_be_looked_at_and_not_cut() {
    needs_gpu!("a_read_only_video_can_be_looked_at_and_not_cut");
    let recording = long(4);
    let agent = recording.agent();
    let mut studio = Studio::open(&recording);
    assert!(matches!(studio.state(), State::ReadOnly(_)));
    seek(&mut studio, 60);
    studio.until_shown(60);
    let clips = ids(&mut studio);
    let at = on_clip(&mut studio, 60);
    studio.key("s");
    assert_eq!(studio.timeline(|t, cx| t.tool(cx)), Tool::Select);
    studio.click(at, NONE);
    assert_eq!(selected(&mut studio), [Item::Clip(clips[0])]);
    studio.key("ctrl-b");
    studio.key("delete");
    assert_eq!(ids(&mut studio), clips);
    studio.key("ctrl-=");
    assert!(!studio.timeline(|t, _| t.is_fitted()));
    drop(agent);
    studio.end();
}

#[test]
fn playing_moves_the_playhead_and_leaves_the_clips_as_they_are() {
    needs_gpu!("playing_moves_the_playhead_and_leaves_the_clips_as_they_are");
    let recording = long(10);
    let mut studio = Studio::open(&recording);
    studio.wait_for_lanes();
    studio.key("space");
    studio.until("playing", |p| p.is_playing() && p.frame() > 3);
    let before = studio.timeline(|t, cx| t.drawn(cx));
    studio.until("a second", |p| p.frame() > 40);
    let after = studio.timeline(|t, cx| t.drawn(cx));
    assert!(before.bars > 0 && before.pictures > 0);
    assert_eq!(after, before, "drawn {} times", after.times - before.times);
    studio.key("k");
    studio.until("a pause", |p| !p.is_playing());
    studio.end();
}

#[test]
fn an_hour_of_three_hundred_clips_draws_only_what_is_in_view() {
    needs_gpu!("an_hour_of_three_hundred_clips_draws_only_what_is_in_view");
    let recording = Recording::made_of(
        "demo.easyshot",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=s=64x36:r=10:d=3600",
            "-f",
            "lavfi",
            "-i",
            "sine=d=3600:r=8000",
            "-preset",
            "ultrafast",
        ],
    );
    // The hour of sound would be mixed before the test goes on, and only its waveform is looked at.
    fs::create_dir_all(recording.dir.join("cache/sound.lock")).unwrap();
    let mut studio = Studio::open(&recording);
    studio.wait_for_lanes();
    studio.apply((1..300).map(|i| split(i * 120, 10)));
    let whole = studio.timeline(|t, cx| t.drawn(cx));
    assert_eq!(whole.clips, 300);
    assert_eq!(whole.pictures, 0, "too narrow for pictures");
    assert!(whole.bars < 400, "{} bars", whole.bars);

    let middle = on_clip(&mut studio, 18_050);
    for _ in 0..40 {
        studio.wheel(middle, 3., CTRL);
    }
    for _ in 0..20 {
        studio.wheel(middle, -40., NONE);
        let drawn = studio.timeline(|t, cx| t.drawn(cx));
        assert!((1..=3).contains(&drawn.clips), "{} clips", drawn.clips);
        assert!(drawn.pictures <= 14, "{} pictures", drawn.pictures);
        assert!((250..400).contains(&drawn.bars), "{} bars", drawn.bars);
    }
    studio.end();
}

#[test]
fn clips_without_pictures_or_sound_can_still_be_edited() {
    needs_gpu!("clips_without_pictures_or_sound_can_still_be_edited");
    let recording = long(4);
    fs::write(recording.dir.join("cache"), "not a folder").unwrap();
    let mut studio = Studio::open(&recording);
    assert_eq!(studio.state(), State::Ready);
    assert_eq!(studio.timeline(|t, cx| t.drawn(cx)).clips, 1);
    seek(&mut studio, 60);
    studio.key("ctrl-b");
    assert_eq!(starts(&mut studio), [0, 60]);
    studio.end();
}
