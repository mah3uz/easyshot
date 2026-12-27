use super::support::*;
use crate::player::Seek;
use es_model::studio::*;
use std::time::Duration;

fn one_clip(dir: &std::path::Path) -> EditDocument {
    clip(dir, "a.mkv", 60, 480);
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, 480);
    cut(&mut doc, a, 0, 8000, 100);
    doc
}

#[test]
fn a_drag_shows_keyframes_and_its_release_the_exact_frame() {
    if gpu("a drag").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new(dir.path());
    rig.set(&one_clip(dir.path()));
    rig.settled(0);
    for frame in (20..320).step_by(7) {
        rig.player.seek(frame, Seek::Drag);
        std::thread::sleep(Duration::from_millis(4));
    }
    rig.player.seek(317, Seek::Drag);
    rig.until("dragged", |state, shown| {
        !state.busy && shown.is_some_and(|s| s.frame == 317 && !s.exact)
    });
    assert_eq!(number(&rig.player.latest().unwrap()), 300);
    let during = rig.seen();
    assert!(
        during.len() > 10,
        "only {} pictures while dragging",
        during.len()
    );
    for s in &during {
        let got = number(&s.shown) as i64;
        assert_eq!(s.shown.exact, got == s.shown.frame);
        assert!(s.shown.exact || got % 60 == 0 && (got - s.shown.frame).abs() <= 30);
    }

    rig.player.seek(317, Seek::Exact);
    assert_eq!(number(&rig.settled(317)), 317);
}

#[test]
fn a_seek_while_playing_goes_on_from_there() {
    if gpu("a seek while playing").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new(dir.path());
    rig.set(&one_clip(dir.path()));
    rig.player.play();
    rig.until("playing", |_, shown| shown.is_some_and(|s| s.frame > 10));
    rig.player.seek(200, Seek::Drag);
    rig.until("dragged", |state, shown| {
        state.playing && shown.is_some_and(|s| s.frame == 200 && !s.exact)
    });
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(rig.player.state().frame, 200, "a drag holds the clock");
    let before = rig.seen().len();
    rig.player.seek(400, Seek::Exact);
    rig.until("going on", |state, shown| {
        state.playing && shown.is_some_and(|s| s.frame > 420)
    });
    let after = &rig.seen()[before..];
    assert_eq!(after[0].shown.frame, 400);
    assert!(
        after
            .iter()
            .all(|s| number(&s.shown) as i64 == s.shown.frame)
    );
}

#[test]
fn a_storm_of_seeks_and_documents_ends_on_the_last_and_leaves_no_thread() {
    if gpu("a storm").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut doc = one_clip(dir.path());
    let rig = Rig::new(dir.path());
    rig.set(&doc);
    rig.settled(0);
    let mut most = 0;
    for i in 0..200 {
        doc.clips[0].span.start = Ticks::from_millis(i * 10);
        rig.set(&doc);
        let seek = if i % 3 == 0 { Seek::Exact } else { Seek::Drag };
        rig.player.seek((i * 37) % 300, seek);
        if i % 50 == 25 {
            rig.player.play();
        }
        std::thread::sleep(Duration::from_millis(1));
        most = most.max(threads());
    }
    rig.player.pause();
    rig.player.seek(123, Seek::Exact);
    let shown = rig.settled(123);
    assert_eq!(
        number(&shown),
        123 + 119,
        "1.99 s in is nearest frame 119 of the file"
    );
    let state = rig.player.state();
    assert_eq!(
        (state.playing, state.length, state.error),
        (false, 361, None)
    );
    assert!(most <= 12, "{most} threads at once");
    drop(rig);
    assert_no_threads();
}

#[test]
fn dropping_a_busy_player_ends_its_threads() {
    if gpu("dropping").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut doc = one_clip(dir.path());
    let a = doc.sources[0].id;
    cut(&mut doc, a, 1000, 2000, 100);
    for busy in 0..4 {
        let rig = Rig::new(dir.path());
        rig.set(&doc);
        if busy > 0 {
            rig.settled(0);
            rig.player.seek(290, Seek::Exact);
        }
        if busy > 1 {
            rig.player.play();
        }
        if busy > 2 {
            rig.until("playing", |_, shown| shown.is_some_and(|s| s.frame > 295));
        }
        drop(rig);
        assert_no_threads();
    }
}
