use crate::inspector_words::say;
use crate::recording::Recording;
use crate::studio::{Studio, gpu, marker_at};
use crate::timeline::{NONE, long, on_clip, seek, selected, split};
use crate::timeline_captions::show as show_captions;
use crate::timeline_menus::full;
use crate::timeline_zooms::{on_zoom, zoom_over};
use es_model::studio::MaskEffect;
use es_studio_ui::Item;
use es_studio_ui::inspector::Tab;
use es_studio_ui::window::{Part, Place};
use gpui::{FocusHandle, point, px};
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

fn part(studio: &mut Studio) -> Part {
    studio.update(|this, window, cx| this.part_with_focus(window, cx))
}

fn focus(studio: &mut Studio) -> Option<FocusHandle> {
    studio.update(|_, window, cx| window.focused(cx))
}

fn focused_piece(studio: &mut Studio) -> Option<Item> {
    studio.update(|this, window, cx| this.timeline().read(cx).focused_piece(window))
}

fn has_menu(studio: &mut Studio) -> bool {
    studio.timeline(|t, _| t.has_menu())
}

#[test]
fn a_track_of_many_captions_is_one_stop_of_the_tab_key() {
    needs_gpu!("a_track_of_many_captions_is_one_stop_of_the_tab_key");
    let recording = long(60);
    let said: Vec<_> = (0..25)
        .flat_map(|i| {
            [
                ("Well", i * 2300, i * 2300 + 300),
                ("said.", i * 2300 + 350, i * 2300 + 600),
            ]
        })
        .collect();
    say(&recording, &said);
    let mut studio = Studio::open(&recording);
    show_captions(&mut studio);
    let captions = studio.timeline(|t, _| t.captions().len());
    assert!(captions >= 20, "{captions}");
    let is_on_one = |s: &mut Studio| matches!(focused_piece(s), Some(Item::Caption(..)));
    studio.key("tab");
    let start = focus(&mut studio);
    let mut stops = 0;
    for _ in 0..80 {
        studio.key("tab");
        stops += usize::from(is_on_one(&mut studio));
        if focus(&mut studio) == start {
            break;
        }
    }
    assert_eq!(stops, 1);

    while !is_on_one(&mut studio) {
        studio.key("shift-tab");
    }
    let first = focused_piece(&mut studio);
    for _ in 0..3 {
        studio.key("right");
    }
    let fourth = focused_piece(&mut studio);
    assert_ne!(first, fourth);
    studio.key("tab");
    assert!(!is_on_one(&mut studio));
    studio.key("shift-tab");
    assert_eq!(focused_piece(&mut studio), fourth, "the one last used");
    studio.end();
}

#[test]
fn f6_goes_through_the_parts_and_each_keeps_its_place() {
    needs_gpu!("f6_goes_through_the_parts_and_each_keeps_its_place");
    let (_recording, mut studio) = full();
    assert_eq!(part(&mut studio), Part::Picture);
    for expected in [Part::Controls, Part::Timeline, Part::Toolbar, Part::Panel] {
        studio.key("f6");
        assert_eq!(part(&mut studio), expected);
    }
    studio.key("tab");
    let in_the_panel = focus(&mut studio);
    assert_eq!(part(&mut studio), Part::Panel);
    studio.key("f6");
    assert_eq!(part(&mut studio), Part::Picture);
    studio.key("shift-f6");
    assert_eq!(focus(&mut studio), in_the_panel, "where it was last");

    for _ in 0..3 {
        studio.key("f6");
    }
    let first = focused_piece(&mut studio);
    studio.key("right");
    let second = focused_piece(&mut studio);
    assert_ne!(first, second);
    for _ in 0..5 {
        studio.key("shift-f6");
    }
    assert_eq!(focused_piece(&mut studio), second, "all the way round");

    studio.key("ctrl-i");
    let order = [Part::Toolbar, Part::Picture, Part::Controls, Part::Timeline];
    for expected in order {
        studio.key("f6");
        assert_eq!(part(&mut studio), expected, "the panel is closed");
    }
    studio.key("ctrl-t");
    assert!(!studio.update(|this, _, _| this.is_open(Place::Timeline)));
    assert_eq!(
        part(&mut studio),
        Part::Picture,
        "it closed under the keyboard"
    );
    studio.key("shift-f6");
    assert_eq!(part(&mut studio), Part::Toolbar);
    studio.key("shift-f6");
    assert_eq!(
        part(&mut studio),
        Part::Controls,
        "the timeline is closed too"
    );
    studio.end();
}

#[test]
fn a_press_on_the_window_leaves_the_arrow_keys_to_the_video() {
    needs_gpu!("a_press_on_the_window_leaves_the_arrow_keys_to_the_video");
    let (_recording, mut studio) = full();
    let frame = |s: &mut Studio| s.playback(|p, _| p.frame());
    studio.key("f6");
    studio.key("f6");
    studio.key("right");
    assert_eq!(frame(&mut studio), 0, "from piece to piece");
    studio.click(point(px(700.), px(300.)), NONE);
    studio.key("right");
    assert_eq!(frame(&mut studio), 1, "after a press on the picture");
    let clip = on_clip(&mut studio, 60);
    studio.click(clip, NONE);
    let was = frame(&mut studio);
    studio.key("right");
    assert_eq!(frame(&mut studio), was + 1, "after a press on a piece");
    studio.end();
}

#[test]
fn ctrl_d_is_the_key_that_duplicates_what_is_chosen() {
    needs_gpu!("ctrl_d_is_the_key_that_duplicates_what_is_chosen");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([split(60, 30), zoom_over(90..120)]);
    let count = |s: &mut Studio| {
        s.session(|s, _| {
            let doc = s.document().unwrap();
            (doc.clips.len(), doc.zoom.cues.len())
        })
    };
    studio.key("ctrl-d");
    assert_eq!(count(&mut studio), (2, 1), "nothing is chosen");
    let zoom = on_zoom(&mut studio, 100);
    studio.click(zoom, NONE);
    studio.key("ctrl-d");
    assert_eq!(count(&mut studio), (2, 2));
    let clip = on_clip(&mut studio, 30);
    studio.click(clip, NONE);
    studio.key("ctrl-d");
    assert_eq!(count(&mut studio), (3, 2));
    studio.end();
}

#[test]
fn f2_is_the_key_that_renames_a_marker() {
    needs_gpu!("f2_is_the_key_that_renames_a_marker");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([marker_at(2., "a"), marker_at(5., "b")]);
    let is_naming = |s: &mut Studio| s.timeline(|t, _| t.naming().is_some());
    studio.key("f2");
    assert!(!is_naming(&mut studio), "no marker is here");
    seek(&mut studio, 60);
    studio.key("f2");
    assert!(is_naming(&mut studio), "the one under the playhead");
    for key in ["c", "f2", "enter"] {
        studio.type_key(key);
    }
    let names = studio.session(|s, _| {
        let markers = s.document().unwrap().markers.iter();
        markers.map(|m| m.name.clone()).collect::<Vec<_>>()
    });
    assert_eq!(names, ["c", "b"]);
    studio.key("shift-tab");
    studio.key("tab");
    studio.key("right");
    studio.key("f2");
    studio.type_key("d");
    studio.type_key("enter");
    let last = studio.session(|s, _| s.document().unwrap().markers[1].name.clone());
    assert_eq!(last, "d", "the one with the keyboard");
    studio.end();
}

#[test]
fn b_and_h_are_the_keys_that_add_a_blur_and_a_highlight_at_the_playhead() {
    needs_gpu!("b_and_h_are_the_keys_that_add_a_blur_and_a_highlight_at_the_playhead");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    seek(&mut studio, 60);
    studio.key("b");
    studio.key("h");
    let masks = studio.session(|s, _| s.document().unwrap().masks.clone());
    let effects: Vec<_> = masks.iter().map(|m| m.effect).collect();
    assert_eq!(effects, [MaskEffect::BLUR, MaskEffect::HIGHLIGHT]);
    assert!(masks.iter().all(|m| m.span.start.to_seconds() == 2.));
    assert_eq!(selected(&mut studio), [Item::Mask(masks[1].id)]);
    studio.end();
}

#[test]
fn a_is_the_key_of_the_add_menu_and_shows_a_hidden_timeline() {
    needs_gpu!("a_is_the_key_of_the_add_menu_and_shows_a_hidden_timeline");
    let recording = long(4);
    let mut studio = Studio::open(&recording);
    studio.key("a");
    assert!(has_menu(&mut studio));
    assert!(studio.choices().iter().any(|row| row == "Zoom"));
    studio.key("escape");
    studio.key("ctrl-t");
    assert!(!studio.update(|this, _, _| this.is_open(Place::Timeline)));
    studio.key("a");
    assert!(studio.update(|this, _, _| this.is_open(Place::Timeline)));
    assert!(has_menu(&mut studio));
    studio.end();
}

#[test]
fn ctrl_w_closes_the_window_by_the_question_of_the_close_button() {
    needs_gpu!("ctrl_w_closes_the_window_by_the_question_of_the_close_button");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    recording.allow_writing(false);
    studio.mark("a");
    studio.key("ctrl-w");
    assert!(studio.update(|this, _, _| this.is_asking()));
    studio.key("ctrl-w");
    assert!(studio.is_open(), "the question is still to be answered");
    studio.key("escape");
    recording.allow_writing(true);
    studio.key("ctrl-w");
    studio.pass(Duration::from_millis(100));
    assert!(!studio.is_open());
    assert_eq!(recording.on_disk().unwrap().markers.len(), 1);
}

#[test]
fn the_row_of_tabs_is_one_stop_of_the_tab_key() {
    needs_gpu!("the_row_of_tabs_is_one_stop_of_the_tab_key");
    let recording = Recording::new();
    let mut studio = Studio::open(&recording);
    studio.inspector(|i, window, cx| {
        i.show(Tab::Zoom, cx);
        window.focus(i.tab_focus(Tab::Zoom), cx);
    });
    let on_a_tab = |s: &mut Studio| {
        s.inspector(|i, window, cx| {
            let mut tabs = i.tabs_shown(cx).into_iter();
            tabs.find(|tab| i.tab_focus(*tab).is_focused(window))
        })
    };
    studio.key("tab");
    assert_eq!(on_a_tab(&mut studio), None);
    studio.key("shift-tab");
    assert_eq!(on_a_tab(&mut studio), Some(Tab::Zoom));
    studio.key("right");
    assert_eq!(on_a_tab(&mut studio), Some(Tab::Audio));
    studio.key("shift-tab");
    assert_eq!(on_a_tab(&mut studio), None);
    studio.key("tab");
    assert_eq!(on_a_tab(&mut studio), Some(Tab::Audio), "the open one");
    studio.end();
}
