use super::support::*;
use crate::player::{Seek, Shown, State};
use es_model::studio::*;

#[test]
fn a_changed_document_keeps_the_position_and_goes_on_playing() {
    if gpu("a changed document").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    clip(dir.path(), "a.mkv", 60, 480);
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, 480);
    cut(&mut doc, a, 0, 8000, 100);
    let rig = Rig::new(dir.path());
    rig.set(&doc);
    rig.player.play();
    rig.until("playing", |_, shown| shown.is_some_and(|s| s.frame > 30));

    let before = rig.player.state().frame;
    doc.clips[0].span.start = Ticks::from_millis(2000);
    rig.set(&doc);
    let shifted = |state: &State, shown: Option<&Shown>| {
        state.playing && shown.is_some_and(|s| number(s) as i64 == s.frame + 120)
    };
    let state = rig.until("showing the change", shifted);
    assert!(
        (before..before + 60).contains(&state.frame),
        "{before} became {}",
        state.frame
    );
    let at = state.frame;
    rig.until("going on", |state, _| {
        state.playing && state.frame > at + 30
    });
    let frames: Vec<_> = rig.seen().iter().map(|s| s.shown.frame).collect();
    assert!(
        frames.is_sorted(),
        "the position never goes back: {frames:?}"
    );

    rig.player.pause();
    rig.player.seek(300, Seek::Exact);
    rig.settled(300);
    doc.clips[0].span.end = Ticks::from_millis(3000);
    rig.set(&doc);
    assert_eq!(number(&rig.settled(59)), 179, "clamped to the last frame");
}

#[test]
fn a_change_that_keeps_the_picture_needs_no_decoding() {
    if gpu("a change of look").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    clip(dir.path(), "a.mkv", 60, 120);
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, 120);
    cut(&mut doc, a, 0, 2000, 100);
    let rig = Rig::new(dir.path());
    rig.set(&doc);
    rig.player.seek(45, Seek::Exact);
    let first = rig.settled(45);
    std::fs::write(dir.path().join("a.mkv"), b"no longer a video").unwrap();
    doc.crop = Some(UnitRect {
        x: 0.0,
        y: 0.0,
        w: 0.5,
        h: 0.5,
    });
    rig.set(&doc);
    rig.until("drawn again", |state, shown| {
        !state.busy && shown.is_some_and(|s| s.bgra != first.bgra)
    });
    assert_eq!(rig.player.state().error, None);
}

#[test]
fn a_turned_source_is_shown_upright() {
    if gpu("a turned source").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    clip(dir.path(), "a.mkv", 60, 120);
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, 120);
    let turned = &mut doc.sources[0];
    (turned.width, turned.height, turned.rotation) = (HEIGHT, 640, 90);
    cut(&mut doc, a, 0, 2000, 100);
    let rig = Rig::new(dir.path());
    rig.set(&doc);
    rig.player.seek(77, Seek::Exact);
    let shown = rig.settled(77);
    assert_eq!((shown.width, shown.height), (HEIGHT, 640));
    assert_eq!(number_turned_clockwise(&shown), 77);
}

#[test]
fn a_picture_is_never_larger_than_full_hd() {
    if gpu("the largest size").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    clip(dir.path(), "a.mkv", 60, 60);
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, 60);
    cut(&mut doc, a, 0, 1000, 100);
    let rig = Rig::new(dir.path());
    rig.set(&doc);
    rig.settled(0);
    rig.player.set_short_side(2160);
    rig.until("larger", |state, shown| {
        !state.busy && shown.is_some_and(|s| (s.width, s.height) == (1920, 1080))
    });
}
