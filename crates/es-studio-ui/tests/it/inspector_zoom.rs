use crate::inspector::{drag, focus, is_disabled, last_step, tall, undo_steps, until_step, value};
use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use es_model::studio::{CueOrigin, SourceId, Ticks, Zoom, ZoomSpeed};
use es_studio::ops::{Cut, Op, OutputSpan, Span, Split, ZoomAdd, ZoomSet};
use es_studio_ui::inspector::{Knob, Tab};
use std::time::Duration;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const AT_CLICKS: &str = "Zoom at Clicks";

fn seconds(s: f64) -> Ticks {
    Ticks::from_seconds(s).unwrap()
}

fn long() -> Recording {
    let video = ["-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=12"];
    Recording::made_of("demo.easyshot", &video)
}

/// Its clicks are at 0.4 and 6.5 seconds, far enough apart for a zoom each.
fn two_clicks() -> Recording {
    let recording = long().with_input();
    recording.click(6.5);
    recording
}

fn by_hand(start: f64, end: f64) -> Op {
    let source: SourceId = "src_1".parse().unwrap();
    let range = Span {
        source: source.into(),
        start: seconds(start),
        end: seconds(end),
    };
    ZoomAdd {
        range,
        scale: Some(3.5),
        focus: None,
        ease: None,
        r#as: None,
    }
    .into()
}

fn zoom(studio: &mut Studio) -> Zoom {
    studio.session(|s, _| s.document().unwrap().zoom.clone())
}

fn scales(studio: &mut Studio) -> Vec<f64> {
    zoom(studio).cues.iter().map(|cue| cue.scale).collect()
}

fn show(studio: &mut Studio) {
    studio.inspector(|i, _, cx| i.show(Tab::Zoom, cx));
}

fn zoom_at_clicks(studio: &mut Studio) {
    studio.inspector(|i, _, cx| i.zoom_at_clicks(cx));
    studio.pass(Duration::from_secs(1));
}

/// Goes to the first control under the tabs with the keyboard alone.
pub fn first_control(studio: &mut Studio, tab: Tab) {
    studio.inspector(|i, _, cx| i.show(Tab::Background, cx));
    focus(studio, Knob::Padding);
    for _ in 0..5 {
        studio.key("shift-tab");
    }
    let tabs = studio.inspector(|i, _, cx| i.tabs_shown(cx));
    let along = tabs.iter().position(|t| *t == tab).unwrap();
    for _ in 0..along {
        studio.key("right");
    }
    assert_eq!(studio.inspector(|i, _, _| i.tab()), tab);
    for _ in along..tabs.len() {
        studio.key("tab");
    }
}

#[test]
fn zooming_at_clicks_again_keeps_what_was_locked_or_made_by_hand() {
    needs_gpu!("zooming_at_clicks_again_keeps_what_was_locked_or_made_by_hand");
    let mut studio = tall(&two_clicks());
    zoom_at_clicks(&mut studio);
    let first = zoom(&mut studio).cues;
    assert_eq!(first.len(), 2);
    assert!(first.iter().all(|cue| cue.origin == CueOrigin::Auto));
    assert_eq!(last_step(&mut studio).as_deref(), Some(AT_CLICKS));
    assert_eq!(undo_steps(&mut studio), 1);

    let locked = ZoomSet {
        scale: Some(3.),
        ..ZoomSet::new(first[1].id)
    };
    studio.apply([locked.into(), by_hand(10., 11.)]);
    let before = zoom(&mut studio);
    zoom_at_clicks(&mut studio);
    let after = zoom(&mut studio);
    assert_eq!(after.cues.len(), 3);
    for kept in before.cues.iter().filter(|cue| cue.id != first[0].id) {
        assert!(after.cues.contains(kept), "{kept:?}");
    }
    assert!(after.cues.iter().all(|cue| cue.id != first[0].id));
    assert_eq!(undo_steps(&mut studio), 3);
    studio.key("ctrl-z");
    assert_eq!(zoom(&mut studio), before);
    studio.end();
}

#[test]
fn without_a_click_to_use_nothing_is_changed() {
    needs_gpu!("without_a_click_to_use_nothing_is_changed");
    let recording = long().with_input();
    std::fs::remove_file(recording.dir.join("clicks.jsonl")).unwrap();
    let mut studio = tall(&recording);
    show(&mut studio);
    assert_eq!(studio.inspector(|i, _, cx| i.why_not(cx)), None);
    studio.apply([by_hand(1., 3.)]);
    zoom_at_clicks(&mut studio);
    assert_eq!(zoom(&mut studio).cues.len(), 1);
    assert_eq!(undo_steps(&mut studio), 1);
    studio.end();

    let mut studio = tall(&two_clicks());
    let output_range = Some(OutputSpan {
        start: Ticks::ZERO,
        end: seconds(7.),
    });
    studio.apply([Cut {
        output_range,
        ..Cut::default()
    }
    .into()]);
    zoom_at_clicks(&mut studio);
    assert_eq!(zoom(&mut studio).cues.len(), 0);
    assert_eq!(undo_steps(&mut studio), 1, "an empty step was made");
    studio.end();
}

#[test]
fn every_zoom_control_works_with_the_keyboard_and_is_one_step() {
    needs_gpu!("every_zoom_control_works_with_the_keyboard_and_is_one_step");
    let mut studio = tall(&two_clicks());
    let tab = |studio: &mut Studio, times: usize| (0..times).for_each(|_| studio.key("tab"));
    first_control(&mut studio, Tab::Zoom);
    studio.key("enter");
    assert!(!zoom(&mut studio).enabled);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Hide Zooms"));
    studio.key("enter");
    assert_eq!(last_step(&mut studio).as_deref(), Some("Show Zooms"));

    assert!(is_disabled(&mut studio, Knob::ZoomAmount), "no zoom yet");
    tab(&mut studio, 1);
    studio.key("right");
    assert_eq!(undo_steps(&mut studio), 2, "a strength changes no zoom");
    tab(&mut studio, 1);
    studio.key("enter");
    until_step(&mut studio, AT_CLICKS);
    assert_eq!(scales(&mut studio), [2.5, 2.5]);
    assert_eq!(value(&mut studio, Knob::ZoomAmount), 2.5);

    focus(&mut studio, Knob::ZoomAmount);
    studio.key("shift-tab");
    studio.key("right");
    assert_eq!(zoom(&mut studio).speed, ZoomSpeed::Fast);
    assert_eq!(undo_steps(&mut studio), 4);

    drag(&mut studio, Knob::ZoomAmount, &[0.2, 0.5]);
    assert_eq!(
        scales(&mut studio),
        [2.5, 2.5],
        "applied before it was asked"
    );
    let amount = value(&mut studio, Knob::ZoomAmount);
    assert!((amount - 2.5).abs() < 0.05, "{amount}");
    studio.key("right");
    let amount = value(&mut studio, Knob::ZoomAmount);
    tab(&mut studio, 2);
    studio.key("enter");
    assert_eq!(scales(&mut studio), [amount; 2]);
    let step = last_step(&mut studio);
    assert_eq!(step.as_deref(), Some("Change Zoom Amount"));
    assert_eq!(undo_steps(&mut studio), 5);
    studio.key("ctrl-z");
    assert_eq!(scales(&mut studio), [2.5; 2]);
    assert_eq!(value(&mut studio, Knob::ZoomAmount), 2.5);

    focus(&mut studio, Knob::ZoomAmount);
    tab(&mut studio, 2);
    studio.key("enter");
    assert_eq!(zoom(&mut studio).cues.len(), 0);
    let step = last_step(&mut studio);
    assert_eq!(step.as_deref(), Some("Remove All Zooms"));
    assert_eq!(undo_steps(&mut studio), 5);
    studio.key("ctrl-z");
    assert_eq!(zoom(&mut studio).cues.len(), 2);
    studio.end();
}

#[test]
fn the_count_leads_from_zoom_to_zoom_and_round_again() {
    needs_gpu!("the_count_leads_from_zoom_to_zoom_and_round_again");
    let mut studio = tall(&two_clicks());
    zoom_at_clicks(&mut studio);
    let inside_the_first = Split {
        output_at: Some(seconds(1.)),
        ..Split::default()
    };
    studio.apply([inside_the_first.into()]);
    let mut next = |expected: i64| {
        studio.inspector(|i, _, cx| i.go_to_next_zoom(cx));
        assert_eq!(studio.playback(|p, _| p.frame()), expected);
    };
    next(3);
    next(186);
    next(3);
    studio.end();
}

#[test]
fn zooms_can_be_hidden_and_removed_where_the_cursor_was_not_recorded() {
    needs_gpu!("zooms_can_be_hidden_and_removed_where_the_cursor_was_not_recorded");
    let recording = long();
    recording.keep_cursor_apart();
    let mut studio = tall(&recording);
    show(&mut studio);
    let why = studio.inspector(|i, _, cx| i.why_not(cx)).unwrap();
    assert!(why.contains("not recorded"), "{why}");
    first_control(&mut studio, Tab::Zoom);
    studio.key("enter");
    assert_eq!(last_step(&mut studio), None, "there is nothing to hide");

    studio.apply([by_hand(1., 3.)]);
    assert!(is_disabled(&mut studio, Knob::ZoomAmount));
    first_control(&mut studio, Tab::Zoom);
    studio.key("enter");
    assert!(!zoom(&mut studio).enabled);
    studio.key("tab");
    studio.key("enter");
    assert_eq!(studio.playback(|p, _| p.frame()), 30);
    // The value beside a slider that is off is still a stop.
    studio.key("tab");
    studio.key("tab");
    studio.key("enter");
    assert_eq!(zoom(&mut studio).cues.len(), 0);
    assert_eq!(undo_steps(&mut studio), 3);
    studio.end();
}
