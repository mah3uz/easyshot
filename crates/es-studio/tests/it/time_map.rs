use crate::random::{Random, add, empty, for_many, rates, shortest_at};
use es_model::studio::*;
use es_studio::{RangeError, SAMPLE_RATE, TimeMap};
use std::time::{Duration, Instant};

fn exact_frames(doc: &EditDocument) -> f64 {
    let ticks: f64 = doc.clips.iter().map(output_ticks).sum();
    ticks * doc.fps.as_f64() / Ticks::PER_SECOND as f64
}

fn output_ticks(clip: &Clip) -> f64 {
    clip.span.length().0 as f64 * 100.0 / f64::from(clip.speed_percent.percent())
}

fn at(doc: &EditDocument, source: usize, ms: i64) -> SourceTime {
    SourceTime {
        source: doc.sources[source].id,
        at: Ticks::from_millis(ms),
    }
}

fn frames_of(map: &TimeMap, t: SourceTime) -> Vec<i64> {
    map.frames_of(t).collect()
}

fn spans_of(map: &TimeMap, start: SourceTime, end: SourceTime) -> Vec<std::ops::Range<i64>> {
    map.spans_of(SourceSpan {
        source: start.source,
        start: start.at,
        end: end.at,
    })
    .collect()
}

#[test]
fn every_frame_shows_one_moment_inside_its_clip_and_maps_back() {
    for_many(|random, doc| {
        let map = TimeMap::new(&doc);
        let mut next = 0;
        for (clip, mapped) in doc.clips.iter().zip(map.clips()) {
            assert_eq!((mapped.id, mapped.first_frame), (clip.id, next));
            assert!(mapped.frames >= 1);
            next += mapped.frames;
            let some = random.from(mapped.first_frame, next - 1);
            for frame in [mapped.first_frame, some, next - 1] {
                let (id, time) = map.source_at(frame).unwrap();
                assert_eq!(id, clip.id);
                assert!(clip.span.contains(time), "{frame} of {doc:?}");
                assert!(frames_of(&map, time).contains(&frame), "{frame} of {doc:?}");
            }
            assert_eq!(
                map.source_at(mapped.first_frame).unwrap().1.at,
                clip.span.start
            );
        }
        assert_eq!(map.frames(), next);
        assert_eq!(map.source_at(next), None);
        assert_eq!(map.source_at(-1), None);
    });
}

#[test]
fn clip_edges_never_drift_from_the_exact_length() {
    for (i, fps) in rates().into_iter().enumerate() {
        let mut random = Random::new(i as u64);
        let mut doc = empty(fps);
        for _ in 0..3000 {
            let speed = random.speed();
            let source = doc.sources[0].clone();
            let mut clip = Clip::new(doc.next_id.mint(), random.span(&source, shortest_at(speed)));
            clip.speed_percent = speed;
            doc.clips.push(clip);
        }
        let map = TimeMap::new(&doc);
        let mut ticks = 0.0;
        for (clip, mapped) in doc.clips.iter().zip(map.clips()) {
            ticks += output_ticks(clip);
            let exact = ticks * fps.as_f64() / Ticks::PER_SECOND as f64;
            let off = mapped.output().end as f64 - exact;
            assert!(off.abs() < 0.501, "{off} frames at {fps:?}");
        }
    }
}

#[test]
fn clips_shorter_than_a_frame_get_one_and_a_longer_clip_makes_up_for_it() {
    let mut doc = empty(FrameRate::new(24, 1).unwrap());
    for _ in 0..10 {
        add(&mut doc, 0, 0..120, 800);
    }
    add(&mut doc, 1, 0..10_000, 100);
    assert_eq!(doc.check(), Ok(()));
    let map = TimeMap::new(&doc);
    assert!(map.clips()[..10].iter().all(|c| c.frames == 1));
    assert!((map.frames() as f64 - exact_frames(&doc)).abs() <= 0.5);
    for frame in 0..map.frames() {
        let (_, time) = map.source_at(frame).unwrap();
        assert!(frames_of(&map, time).contains(&frame));
    }
}

#[test]
fn an_item_is_on_exactly_the_frames_whose_moment_it_covers() {
    for_many(|random, mut doc| {
        doc.clips.truncate(4);
        let map = TimeMap::new(&doc);
        let source = doc.sources[random.from(0, 2) as usize].clone();
        let item = random.span(&source, Ticks(1));
        let shown: Vec<i64> = map.spans_of(item).flatten().collect();
        let covered: Vec<i64> = (0..map.frames())
            .filter(|&f| item.contains(map.source_at(f).unwrap().1))
            .collect();
        assert_eq!(shown, covered);
    });
}

#[test]
fn a_moment_and_an_item_follow_repeated_split_and_missing_clips() {
    let mut doc = empty(FrameRate::FPS_30);
    add(&mut doc, 0, 0..2000, 100);
    add(&mut doc, 0, 3000..5000, 200);
    add(&mut doc, 1, 0..1000, 100);
    add(&mut doc, 0, 0..2000, 50);
    let map = TimeMap::new(&doc);
    assert_eq!(map.frames(), 60 + 30 + 30 + 120);
    let t = |ms| at(&doc, 0, ms);
    assert_eq!(frames_of(&map, t(1000)), [30, 120 + 60]);
    assert_eq!(frames_of(&map, t(4000)), [60 + 15]);
    assert!(frames_of(&map, t(2500)).is_empty());
    assert_eq!(spans_of(&map, t(1000), t(4000)), [30..60, 60..75, 180..240]);
    assert_eq!(spans_of(&map, t(2000), t(3000)), []);
    assert_eq!(
        spans_of(&map, at(&doc, 1, 500), at(&doc, 1, 9000)),
        vec![105..120]
    );
}

/// The clip is exactly 12.5 frames long, which rounds up; its halves alone add up to a hair less.
#[test]
fn a_split_cannot_tip_an_edge_that_lies_between_two_frames() {
    let mut doc = empty(FrameRate::new(30_000, 1001).unwrap());
    add(&mut doc, 0, 0..1000, 104);
    doc.clips[0].span.end = Ticks(39_039);
    assert_eq!(TimeMap::new(&doc).frames(), 13);
    es_studio::split(&mut doc, 5).unwrap();
    assert_eq!(TimeMap::new(&doc).frames(), 13);
}

#[test]
fn sound_meets_the_picture_at_every_clip_edge() {
    for_many(|_, doc| {
        let map = TimeMap::new(&doc);
        let samples_at = |frame: i64| frame as f64 * f64::from(SAMPLE_RATE) / doc.fps.as_f64();
        let mut next = 0;
        for ((sound, mapped), clip) in map.sounds().zip(map.clips()).zip(&doc.clips) {
            assert_eq!(sound.first_sample, next);
            assert_eq!((sound.clip, sound.span), (clip.id, clip.span));
            assert_eq!(sound.speed, clip.speed_percent);
            next += sound.samples;
            assert!((next as f64 - samples_at(mapped.output().end)).abs() <= 0.501);
        }
        assert_eq!(map.sounds().count(), doc.clips.len());
        assert!((next as f64 - samples_at(map.frames())).abs() <= 1.0);
    });
}

#[test]
fn a_range_across_sources_follows_the_order_of_the_clips() {
    let mut doc = empty(FrameRate::FPS_30);
    add(&mut doc, 1, 1000..3000, 100);
    add(&mut doc, 0, 0..2000, 100);
    add(&mut doc, 1, 1000..3000, 100);
    let map = TimeMap::new(&doc);
    let range = |start, end| map.range_of(EditRange { start, end });
    let (a, b) = (|ms| at(&doc, 0, ms), |ms| at(&doc, 1, ms));
    assert_eq!(range(b(2000), a(1000)), Ok(30..90));
    assert_eq!(range(a(1000), b(2000)), Ok(90..150));
    assert_eq!(range(a(0), a(2000)), Ok(60..120));
    assert_eq!(range(b(1000), b(3000)), Ok(0..60));
    assert_eq!(range(a(3000), b(2000)), Err(RangeError::StartCutAway));
    assert_eq!(range(b(2000), a(3000)), Err(RangeError::EndCutAway));

    let (start, end) = (a(1000), b(2000));
    doc.clips.truncate(2);
    let map = TimeMap::new(&doc);
    assert_eq!(
        map.range_of(EditRange { start, end }),
        Err(RangeError::EndNotAfterStart)
    );
}

#[test]
fn a_range_set_from_two_frames_gives_those_frames_back() {
    for_many(|random, mut doc| {
        doc.clips.truncate(1);
        let map = TimeMap::new(&doc);
        let start = random.from(0, map.frames() - 2);
        let end = random.from(start + 1, map.frames() - 1);
        let moment = |frame| map.source_at(frame).unwrap().1;
        let (from, to) = (moment(start), moment(end));
        assert_eq!(
            map.range_of(EditRange {
                start: from,
                end: to
            }),
            Ok(start..end)
        );
    });
}

#[test]
fn an_empty_timeline_has_no_frames() {
    let map = TimeMap::new(&empty(FrameRate::FPS_30));
    assert_eq!((map.frames(), map.source_at(0)), (0, None));
    assert_eq!(map.sounds().count(), 0);
}

#[test]
fn three_hours_in_2000_clips_map_a_frame_in_microseconds() {
    let mut doc = empty(FrameRate::FPS_60);
    for _ in 0..2000 {
        add(&mut doc, 2, 1000..6400, 100);
    }
    let map = TimeMap::new(&doc);
    assert_eq!(map.frames(), 3 * 3600 * 60);
    let lookups = 100_000;
    let fastest = (0..5)
        .map(|_| {
            let started = Instant::now();
            for i in 0..lookups {
                assert!(map.source_at(i * 7919 % map.frames()).is_some());
            }
            started.elapsed()
        })
        .min()
        .unwrap();
    let each = fastest / lookups as u32;
    assert!(each < Duration::from_micros(3), "{each:?} a frame");
}
