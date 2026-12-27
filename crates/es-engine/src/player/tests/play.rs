use super::support::*;
use es_model::studio::*;
use std::time::Duration;

fn timeline(dir: &std::path::Path) -> EditDocument {
    // With a single keyframe, starting in the middle takes long enough to see.
    clip_with_keyframes(dir, "a.mkv", 60, 480, 480);
    clip(dir, "b.mkv", 30, 60);
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, 480);
    let b = source(&mut doc, "b.mkv", 30, 60);
    cut(&mut doc, a, 1000, 2000, 100);
    cut(&mut doc, a, 4000, 5000, 100);
    cut(&mut doc, a, 5000, 7000, 200);
    cut(&mut doc, b, 500, 1500, 100);
    cut(&mut doc, a, 0, 1000, 100);
    doc
}

fn source_frame(k: i64) -> f64 {
    let at = k as f64;
    match k {
        0..60 => 60.0 + at,
        60..120 => 240.0 + (at - 60.0),
        120..180 => 300.0 + (at - 120.0) * 2.0,
        180..240 => 15.0 + (at - 180.0) / 2.0,
        _ => at - 240.0,
    }
}

fn plays_on_time(rate: u32) {
    let dir = tempfile::tempdir().unwrap();
    let doc = timeline(dir.path());
    let rig = Rig::new(dir.path());
    rig.set(&doc);
    rig.settled(0);
    // The first cut comes half a second into the 2x run, sooner than a second decoder can open.
    std::thread::sleep(Duration::from_secs(1));
    rig.player.set_rate(rate);
    rig.player.play();
    rig.until("playing", |state, _| state.playing);
    let end = rig.until("at the end", |state, _| !state.playing);
    assert_eq!((end.frame, end.length, end.error), (299, 300, None));
    rig.settled(299);

    let seen = rig.seen();
    for s in &seen {
        let (got, want) = (number(&s.shown) as f64, source_frame(s.shown.frame));
        assert!(
            (got - want).abs() <= 0.5,
            "{} shows {got}, not {want}",
            s.shown.frame
        );
    }
    let played = &seen[1..];
    let due = |k: i64| Duration::from_secs_f64(k as f64 / 60.0 / f64::from(rate));
    let zero = played
        .iter()
        .map(|s| s.at - due(s.shown.frame))
        .min()
        .unwrap();
    let late = |s: &Seen| s.at - zero - due(s.shown.frame);
    let worst = played
        .iter()
        .map(|s| (late(s), s.shown.frame))
        .max()
        .unwrap();
    let on_time = played.iter().filter(|s| late(s) < due(1)).count();
    let longest_gap = played
        .windows(2)
        .map(|w| (w[1].shown.frame - w[0].shown.frame, w[0].shown.frame))
        .max()
        .unwrap();
    eprintln!(
        "{rate}x: {on_time} of 300 frames on time, worst {worst:?} late, longest gap {longest_gap:?}"
    );
    assert!(
        played
            .windows(2)
            .all(|w| w[0].shown.frame < w[1].shown.frame)
    );
    assert!(on_time >= 285, "only {on_time} within a frame of the clock");
    let shown = |frame| played.iter().any(|s| s.shown.frame == frame);
    let stalled = [60, 180, 240].map(|first| !(first..first + 3).any(shown));
    assert!(
        stalled.iter().filter(|s| **s).count() <= 1,
        "stalled at the cuts: {stalled:?}"
    );
}

#[test]
fn frames_keep_to_the_clock_through_cuts_a_speed_change_and_another_source() {
    if gpu("playing").is_some() {
        plays_on_time(1);
    }
}

#[test]
fn frames_keep_to_the_clock_at_twice_the_speed() {
    if gpu("playing at 2x").is_some() {
        plays_on_time(2);
    }
}

#[test]
fn the_end_pauses_on_the_last_frame_and_playing_from_there_starts_over() {
    if gpu("the end").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    clip(dir.path(), "a.mkv", 60, 60);
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, 60);
    cut(&mut doc, a, 0, 500, 100);
    let rig = Rig::new(dir.path());
    rig.set(&doc);
    rig.settled(0);
    for _ in 0..2 {
        rig.player.play();
        rig.until("playing", |state, _| state.playing && state.frame < 20);
        rig.until("at the end", |state, _| !state.playing);
        assert_eq!(number(&rig.settled(29)), 29);
    }
}

#[test]
fn an_empty_timeline_is_a_state_and_not_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new(dir.path());
    rig.player.play();
    rig.set(&document(FrameRate::FPS_60));
    rig.player.seek(12, crate::player::Seek::Exact);
    let state = rig.until("settled", |state, _| !state.busy && !state.playing);
    assert_eq!((state.frame, state.length, state.error), (0, 0, None));
    assert!(rig.player.latest().is_none());
}
