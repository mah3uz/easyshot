use crate::random::{Random, add, empty, for_many};
use es_model::studio::*;
use es_studio::*;

fn rest(doc: &EditDocument) -> EditDocument {
    EditDocument {
        clips: Vec::new(),
        next_id: IdCounter::default(),
        ..doc.clone()
    }
}

fn refused<T: std::fmt::Debug>(
    doc: &EditDocument,
    edit: impl FnOnce(&mut EditDocument) -> Result<T, ClipEditError>,
) -> ClipEditError {
    let mut changed = doc.clone();
    let error = edit(&mut changed).expect_err("the edit is refused");
    assert_eq!(&changed, doc);
    error
}

fn assert_same_moment(doc: &EditDocument, a: (ClipId, SourceTime), b: (ClipId, SourceTime)) {
    assert_eq!(a.1.source, b.1.source);
    let off = (a.1.at - b.1.at).0.abs();
    assert!(off <= 3, "{off} ticks between {a:?} and {b:?} in {doc:?}");
}

#[test]
fn a_split_changes_nothing_that_is_seen_or_heard() {
    let mut splits = 0;
    for_many(|random, mut doc| {
        for _ in 0..6 {
            let before = TimeMap::new(&doc);
            let old = doc.clone();
            let frame = random.from(0, before.frames() - 1);
            let Ok(id) = split(&mut doc, frame) else {
                assert_eq!(doc, old);
                continue;
            };
            splits += 1;
            let after = TimeMap::new(&doc);
            assert_eq!(after.frames(), before.frames());
            let (index, new) = after.clip_at(frame).unwrap();
            assert_eq!((new.id, new.first_frame), (id, frame));
            assert_eq!(doc.clips[index - 1].span.end, doc.clips[index].span.start);
            for (clip, mapped) in doc.clips.iter().zip(after.clips()) {
                assert!(clip.span.length() >= MIN_CLIP);
                let (first, last) = (mapped.first_frame, mapped.output().end - 1);
                for frame in [first, random.from(first, last), last] {
                    let (was, is) = (before.source_at(frame), after.source_at(frame));
                    assert_same_moment(&doc, was.unwrap(), is.unwrap());
                }
            }
        }
    });
    assert!(splits > 5000, "{splits}");
}

#[test]
fn a_cut_takes_out_the_range_and_moves_the_rest_up() {
    let (mut exact, mut near) = (0, 0);
    for_many(|random, mut doc| {
        for _ in 0..4 {
            let before = TimeMap::new(&doc);
            if before.frames() < 2 {
                break;
            }
            let start = random.from(0, before.frames() - 1);
            let longest = random.pick(&[before.frames() - start, 40]);
            let end = (start + random.from(1, longest)).min(before.frames());
            let old = doc.clone();
            if cut(&mut doc, start..end).is_err() {
                assert_eq!(doc, old);
                continue;
            }
            let after = TimeMap::new(&doc);
            let off = after.frames() - (before.frames() - (end - start));
            if before.clip_at(start).unwrap().1.first_frame == start {
                assert!(off.abs() <= 1, "{off} frames");
                near += 1;
            } else {
                assert_eq!(off, 0, "{start}..{end} of {old:?}");
                exact += 1;
            }
            for _ in 0..8 {
                let frame = random.from(0, before.frames() - 1);
                if frame < start {
                    let (was, is) = (before.source_at(frame), after.source_at(frame));
                    assert_same_moment(&doc, was.unwrap(), is.unwrap());
                }
            }
            if end < before.frames() {
                let (was, is) = (before.source_at(end), after.source_at(start));
                assert_same_moment(&doc, was.unwrap(), is.unwrap());
            }
        }
    });
    assert!(exact > 3000 && near > 100, "{exact} {near}");
}

fn any_edit(random: &mut Random, doc: &mut EditDocument) -> Result<(), ClipEditError> {
    let frames = TimeMap::new(doc).frames();
    let frame = random.from(-1, frames);
    let source = doc.sources[random.from(0, 2) as usize].clone();
    let last = doc.clips.len() as i64 - 1;
    let id = match last {
        -1 => ClipId::from_number(1),
        _ => doc.clips[random.from(0, last) as usize].id,
    };
    match random.from(0, 7) {
        0 => split(doc, frame).map(drop),
        1 => cut(doc, frame..frame + random.from(0, 200)).map(drop),
        2 if random.from(0, 3) == 0 => delete_clip(doc, id),
        3 => set_speed(doc, id, random.speed()),
        4 => trim_start(doc, id, Ticks(random.from(-9, source.duration.0))),
        5 => trim_end(doc, id, Ticks(random.from(-9, source.duration.0))),
        6 => {
            let span = random.span(&source, Ticks(1));
            append_clip(doc, span).map(drop)
        }
        _ => move_clip(doc, id, random.from(0, last + 2) as usize),
    }
}

#[test]
fn a_chain_of_edits_keeps_the_document_sound_and_the_lanes_alone() {
    let (mut done, mut refused) = (0, 0);
    for_many(|random, mut doc| {
        let lanes = rest(&doc);
        for _ in 0..25 {
            let old = doc.clone();
            if let Err(error) = any_edit(random, &mut doc) {
                assert_eq!(doc, old, "{error}");
                refused += 1;
                continue;
            }
            done += 1;
            assert_eq!(rest(&doc), lanes);
            assert_eq!(doc.check(), Ok(()));
            let known: Vec<ClipId> = old.clips.iter().map(|c| c.id).collect();
            for clip in &doc.clips {
                let fresh = clip.id.number() >= old.next_id.next_number();
                assert!(fresh || known.contains(&clip.id), "{} came back", clip.id);
                let output = clip.span.length().0 * 100 / i64::from(clip.speed_percent.percent());
                assert!(Ticks(output) >= MIN_CLIP, "{clip:?}");
            }
        }
        let map = TimeMap::new(&doc);
        let ticks: f64 = doc
            .clips
            .iter()
            .map(|c| c.span.length().0 as f64 * 100.0 / f64::from(c.speed_percent.percent()))
            .sum();
        let exact = ticks * doc.fps.as_f64() / Ticks::PER_SECOND as f64;
        assert!((map.frames() as f64 - exact).abs() < 0.501);
    });
    assert!(done > 20_000 && refused > 5000, "{done} {refused}");
}

fn three() -> EditDocument {
    let mut doc = empty(FrameRate::FPS_30);
    add(&mut doc, 0, 0..2000, 100);
    add(&mut doc, 1, 0..2000, 200);
    add(&mut doc, 0, 4000..6000, 100);
    doc
}

fn layout(doc: &EditDocument) -> Vec<(u64, i64, i64)> {
    let ms = |t: Ticks| t.0 / 90;
    doc.clips
        .iter()
        .map(|c| (c.id.number(), ms(c.span.start), ms(c.span.end)))
        .collect()
}

#[test]
fn a_cut_divides_shortens_or_removes_clips() {
    let old = three();
    let [a, b, c] = [0, 1, 2].map(|i| old.clips[i].id.number());
    let new = old.next_id.next_number();
    let after = |range| {
        let mut doc = old.clone();
        let id = cut(&mut doc, range).unwrap();
        (id.map(ItemId::number), layout(&doc))
    };
    let (whole_b, whole_c) = ((b, 0, 2000), (c, 4000, 6000));
    assert_eq!(
        after(15..30),
        (
            Some(new),
            vec![(a, 0, 500), (new, 1000, 2000), whole_b, whole_c]
        )
    );
    assert_eq!(after(45..105), (None, vec![(a, 0, 1500), (c, 4500, 6000)]));
    assert_eq!(
        after(60..75),
        (None, vec![(a, 0, 2000), (b, 1000, 2000), whole_c])
    );
    assert_eq!(after(60..90), (None, vec![(a, 0, 2000), whole_c]));
    assert_eq!(after(0..150), (None, vec![]));
}

#[test]
fn clips_are_moved_trimmed_sped_up_and_appended() {
    let mut doc = three();
    let [a, b, c] = [0, 1, 2].map(|i| doc.clips[i].id);
    move_clip(&mut doc, a, 2).unwrap();
    assert_eq!(
        doc.clips.iter().map(|x| x.id).collect::<Vec<_>>(),
        [b, c, a]
    );
    trim_start(&mut doc, c, Ticks::from_millis(3000)).unwrap();
    trim_end(&mut doc, c, Ticks::from_millis(7000)).unwrap();
    assert_eq!(layout(&doc)[1], (c.number(), 3000, 7000));
    set_speed(&mut doc, c, Speed::from_percent(400).unwrap()).unwrap();
    assert_eq!(TimeMap::new(&doc).clips()[1].frames, 30);
    let span = doc.clips[0].span;
    let id = append_clip(&mut doc, span).unwrap();
    assert_eq!(doc.clips[3], Clip::new(id, span));
}

#[test]
fn an_edit_that_cannot_be_made_is_refused_and_changes_nothing() {
    let doc = three();
    let (a, b) = (doc.clips[0].id, doc.clips[1].id);
    let ms = Ticks::from_millis;
    let too_short = |length| ClipEditError::TooShort { length: ms(length) };
    let outside = |start, end| ClipEditError::OutsideVideo {
        start,
        end,
        frames: 150,
    };
    assert_eq!(refused(&doc, |d| split(d, 3)), too_short(100));
    assert_eq!(
        refused(&doc, |d| split(d, 60)),
        ClipEditError::AlreadySplit(60)
    );
    assert_eq!(refused(&doc, |d| split(d, 150)), outside(150, 150));
    assert_eq!(refused(&doc, |d| split(d, -1)), outside(-1, -1));
    assert_eq!(refused(&doc, |d| cut(d, 3..20)), too_short(100));
    assert_eq!(refused(&doc, |d| cut(d, 0..57)), too_short(100));
    assert_eq!(refused(&doc, |d| cut(d, 100..151)), outside(100, 151));
    assert_eq!(
        refused(&doc, |d| cut(d, 9..9)),
        ClipEditError::EmptyRange { start: 9, end: 9 }
    );
    assert_eq!(refused(&doc, |d| trim_end(d, a, ms(119))), too_short(119));
    assert_eq!(refused(&doc, |d| trim_start(d, a, ms(2001))), too_short(-1));
    assert!(matches!(
        refused(&doc, |d| trim_end(d, a, ms(21_000))),
        ClipEditError::OutsideSource { .. }
    ));
    assert_eq!(
        refused(&doc, |d| move_clip(d, a, 3)),
        ClipEditError::NoSuchPosition { index: 3, clips: 3 }
    );
    let gone: ClipId = "clip_99".parse().unwrap();
    assert_eq!(
        refused(&doc, |d| delete_clip(d, gone)),
        ClipEditError::UnknownClip(gone)
    );
    let source: SourceId = "src_99".parse().unwrap();
    let span = SourceSpan {
        source,
        ..doc.clips[0].span
    };
    assert_eq!(
        refused(&doc, |d| append_clip(d, span)),
        ClipEditError::UnknownSource(source)
    );

    let mut short = doc.clone();
    trim_end(&mut short, b, ms(900)).unwrap();
    let fastest = Speed::from_percent(800).unwrap();
    assert!(matches!(
        refused(&short, |d| set_speed(d, b, fastest)),
        ClipEditError::TooShort { .. }
    ));
}

#[test]
fn a_document_out_of_ids_refuses_a_new_clip_and_stays_valid() {
    let mut doc = three();
    doc.next_id = serde_json::from_value(IdCounter::MAX.into()).unwrap();
    assert_eq!(doc.check(), Ok(()));
    let span = doc.clips[0].span;
    assert_eq!(refused(&doc, |d| split(d, 20)), ClipEditError::OutOfIds);
    assert_eq!(refused(&doc, |d| cut(d, 20..30)), ClipEditError::OutOfIds);
    assert_eq!(
        refused(&doc, |d| append_clip(d, span)),
        ClipEditError::OutOfIds
    );
    assert_eq!(cut(&mut doc, 20..60), Ok(None));
}

#[test]
fn both_halves_of_a_divided_clip_keep_what_was_done_to_its_sound() {
    let mut doc = empty(FrameRate::FPS_30);
    add(&mut doc, 0, 0..10_000, 100);
    let sounds = vec![ClipTrack {
        mute: true,
        ..ClipTrack::new(1)
    }];
    doc.clips[0].sounds.clone_from(&sounds);
    split(&mut doc, 100).unwrap();
    cut(&mut doc, 20..40).unwrap();
    assert_eq!(doc.clips.len(), 3);
    assert!(doc.clips.iter().all(|c| c.sounds == sounds));
}
