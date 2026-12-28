use crate::inspector::{focus, last_step, undo_steps};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{CTRL, NONE, long};
use crate::timeline_zooms::{on_zoom, zoom_over};
use es_model::studio::{ZoomCue, ZoomEase, ZoomFocus};
use es_studio::ops::ZoomSet;
use es_studio_ui::Item;
use es_studio_ui::inspector::{Knob, PickedKnob, Tab};
use gpui::{Focusable, point};

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

pub fn cues(studio: &mut Studio) -> Vec<ZoomCue> {
    studio.session(|s, _| s.document().unwrap().zoom.cues.clone())
}

fn scales(studio: &mut Studio) -> Vec<f64> {
    cues(studio).iter().map(|cue| cue.scale).collect()
}

fn tab(studio: &mut Studio) -> Tab {
    studio.inspector(|i, _, _| i.tab())
}

fn two_zooms() -> (Recording, Studio) {
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([zoom_over(60..90), zoom_over(150..180)]);
    (recording, studio)
}

fn drag_amount(studio: &mut Studio, stops: &[f32]) {
    studio.app.settle();
    let track =
        studio.inspector(|i, _, cx| i.picked_slider(PickedKnob::ZoomAmount).read(cx).track());
    let at = |along: f32| point(track.left() + track.size.width * along, track.center().y);
    studio.press(at(stops[0]));
    for along in stops {
        studio.move_to(at(*along), true);
    }
    studio.release(at(*stops.last().unwrap()));
}

fn focus_amount(studio: &mut Studio) {
    studio.inspector(|i, window, cx| {
        window.focus(
            &i.picked_slider(PickedKnob::ZoomAmount).focus_handle(cx),
            cx,
        )
    });
}

fn amount_shown(studio: &mut Studio) -> String {
    studio.inspector(|i, _, cx| {
        i.picked_slider(PickedKnob::ZoomAmount)
            .read(cx)
            .shown()
            .to_string()
    })
}

fn tabs(studio: &mut Studio, times: usize) {
    for _ in 0..times {
        studio.key("tab");
    }
}

#[test]
fn a_selected_zoom_has_options_and_each_change_is_one_step_that_locks_it() {
    needs_gpu!("a_selected_zoom_has_options_and_each_change_is_one_step_that_locks_it");
    let (_recording, mut studio) = two_zooms();
    assert_eq!(tab(&mut studio), Tab::Background);
    let second = on_zoom(&mut studio, 165);
    studio.click(second, NONE);
    assert_eq!(tab(&mut studio), Tab::Zoom);
    let before = cues(&mut studio);

    drag_amount(&mut studio, &[0.2, 0.9, 0.5]);
    let after = cues(&mut studio);
    assert_eq!(after[0], before[0], "the other zoom");
    assert!((after[1].scale - 2.5).abs() < 0.05, "{}", after[1].scale);
    assert!(after[1].locked);
    assert_eq!(undo_steps(&mut studio), 2);
    studio.key("ctrl-z");
    assert_eq!(cues(&mut studio), before);

    focus_amount(&mut studio);
    tabs(&mut studio, 2);
    studio.key("left");
    assert_eq!(cues(&mut studio)[1].focus, before[1].focus, "the first");
    studio.key("right");
    assert_eq!(cues(&mut studio)[1].focus, ZoomFocus::Pointer);
    studio.key("right");
    let middle = ZoomFocus::Pinned { x: 0.5, y: 0.5 };
    assert_eq!(cues(&mut studio)[1].focus, middle);
    assert_eq!(undo_steps(&mut studio), 3);
    tabs(&mut studio, 1);
    studio.key("right");
    assert_eq!(cues(&mut studio)[1].ease, ZoomEase::Linear);
    tabs(&mut studio, 1);
    studio.key("enter");
    assert!(!cues(&mut studio)[1].locked);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Unlock Zoom"));
    tabs(&mut studio, 1);
    studio.key("enter");
    assert_eq!(cues(&mut studio), before[..1]);
    assert_eq!(undo_steps(&mut studio), 6);
    studio.end();
}

#[test]
fn several_selected_zooms_change_together_in_one_step() {
    needs_gpu!("several_selected_zooms_change_together_in_one_step");
    let (_recording, mut studio) = two_zooms();
    let first = cues(&mut studio)[0].id;
    let bigger = ZoomSet {
        scale: Some(3.5),
        ..ZoomSet::new(first)
    };
    studio.apply([bigger.into()]);
    for (frame, keys) in [(75, NONE), (165, CTRL)] {
        let at = on_zoom(&mut studio, frame);
        studio.click(at, keys);
    }
    let before = cues(&mut studio);
    assert_eq!(scales(&mut studio), [3.5, 1.8]);
    assert_eq!(amount_shown(&mut studio), "Mixed");
    drag_amount(&mut studio, &[0.2, 0.5]);
    let after = cues(&mut studio);
    assert_eq!(after[0].scale, after[1].scale);
    assert_ne!(amount_shown(&mut studio), "Mixed");
    assert!(after.iter().all(|cue| cue.locked));
    assert_eq!(undo_steps(&mut studio), 3);
    studio.key("ctrl-z");
    assert_eq!(cues(&mut studio), before);
    assert_eq!(amount_shown(&mut studio), "Mixed");

    focus_amount(&mut studio);
    tabs(&mut studio, 2);
    studio.key("enter");
    assert!(
        cues(&mut studio).iter().all(|cue| cue.locked),
        "one was not"
    );
    tabs(&mut studio, 1);
    studio.key("enter");
    assert_eq!(cues(&mut studio), []);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Remove 2 Zooms"));
    studio.key("ctrl-z");
    assert_eq!(cues(&mut studio).len(), 2);
    studio.end();
}

#[test]
fn a_change_of_one_zoom_is_kept_when_another_is_changed_next() {
    needs_gpu!("a_change_of_one_zoom_is_kept_when_another_is_changed_next");
    let (_recording, mut studio) = two_zooms();
    let ids: Vec<_> = cues(&mut studio).iter().map(|cue| cue.id).collect();
    for id in ids {
        studio.session(|s, cx| s.select([Item::Zoom(id)], cx));
        focus_amount(&mut studio);
        studio.key("right");
        studio.key("right");
    }
    let scales = scales(&mut studio);
    assert!(scales.iter().all(|s| (s - 2.).abs() < 1e-9), "{scales:?}");
    assert_eq!(undo_steps(&mut studio), 3);
    studio.end();
}

#[test]
fn the_tab_someone_picks_stays_until_another_zoom_is_selected() {
    needs_gpu!("the_tab_someone_picks_stays_until_another_zoom_is_selected");
    let (_recording, mut studio) = two_zooms();
    let first = on_zoom(&mut studio, 75);
    studio.click(first, NONE);
    studio.inspector(|i, _, cx| i.show(Tab::Audio, cx));
    let id = cues(&mut studio)[0].id;
    let change = ZoomSet {
        scale: Some(3.),
        ..ZoomSet::new(id)
    };
    studio.apply([change.into()]);
    studio.click(first, NONE);
    assert_eq!(tab(&mut studio), Tab::Audio);
    studio.key("escape");
    assert_eq!(tab(&mut studio), Tab::Audio, "nothing is selected");
    let second = on_zoom(&mut studio, 165);
    studio.click(second, NONE);
    assert_eq!(tab(&mut studio), Tab::Zoom);
    focus(&mut studio, Knob::ZoomAmount);
    studio.key("escape");
    assert_eq!(tab(&mut studio), Tab::Zoom);
    studio.end();
}

#[test]
fn a_zoom_of_a_read_only_project_can_be_looked_at_but_not_changed() {
    needs_gpu!("a_zoom_of_a_read_only_project_can_be_looked_at_but_not_changed");
    let recording = long(8);
    let mut studio = Studio::open(&recording);
    studio.apply([zoom_over(60..90)]);
    studio.pass(es_studio_ui::AUTOSAVE_DELAY);
    studio.end();
    let agent = recording.agent();
    let mut studio = Studio::open(&recording);
    let zoom = on_zoom(&mut studio, 75);
    studio.click(zoom, NONE);
    assert_eq!(tab(&mut studio), Tab::Zoom);
    let is_off = studio.inspector(|i, _, cx| {
        i.picked_slider(PickedKnob::ZoomAmount)
            .read(cx)
            .is_disabled()
    });
    assert!(is_off);
    drag_amount(&mut studio, &[0.2, 0.5]);
    assert_eq!(scales(&mut studio), [ZoomCue::DEFAULT_SCALE]);
    studio.end();
    drop(agent);
}
