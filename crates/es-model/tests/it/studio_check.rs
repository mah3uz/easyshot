use crate::studio::full;
use es_model::studio::*;
use es_model::{AnnoShape, HighlightProps, RedactionProps, ShapeKind};

fn ms(ms: i64) -> Ticks {
    Ticks::from_millis(ms)
}

fn broken(edit: impl FnOnce(&mut EditDocument)) -> Vec<(String, Problem)> {
    broken_from(full(), edit)
}

pub fn broken_from(
    mut doc: EditDocument,
    edit: impl FnOnce(&mut EditDocument),
) -> Vec<(String, Problem)> {
    assert_eq!(doc.check(), Ok(()));
    edit(&mut doc);
    let errors = doc.check().expect_err("the document is broken");
    errors.into_iter().map(|e| (e.path, e.problem)).collect()
}

pub fn one(path: &str, problem: Problem) -> Vec<(String, Problem)> {
    vec![(path.into(), problem)]
}

#[test]
fn a_clip_stays_inside_its_source() {
    let source_id = full().sources[0].id;
    let duration = ms(60_000);
    let outside = |at| Problem::OutsideSource {
        at,
        source_id,
        duration,
    };
    assert_eq!(
        broken(|d| d.clips[2].span.end = duration + Ticks(1)),
        one("clips[2].span.end", outside(duration + Ticks(1)))
    );
    assert_eq!(
        broken(|d| d.clips[0].span.start = Ticks(-1)),
        one("clips[0].span.start", outside(Ticks(-1)))
    );
    let mut whole = full();
    whole.clips[0].span.start = Ticks::ZERO;
    whole.clips[0].span.end = duration;
    assert_eq!(whole.check(), Ok(()));
}

#[test]
fn a_clip_is_at_least_as_long_as_the_shortest() {
    let resize = |length: Ticks| {
        move |d: &mut EditDocument| d.clips[0].span.end = d.clips[0].span.start + length
    };
    let length = MIN_CLIP - Ticks(1);
    assert_eq!(
        broken(resize(length)),
        one("clips[0].span", Problem::ClipTooShort { length })
    );
    let mut shortest = full();
    resize(MIN_CLIP)(&mut shortest);
    assert_eq!(shortest.check(), Ok(()));
}

#[test]
fn a_fast_clip_is_long_enough_in_the_video_too() {
    let fast = |length: Ticks| {
        move |d: &mut EditDocument| {
            d.clips[0].speed_percent = Speed::from_percent(800).unwrap();
            d.clips[0].span.end = d.clips[0].span.start + length;
        }
    };
    let length = MIN_CLIP - Ticks(1);
    assert_eq!(
        broken(fast(ms(960) - Ticks(1))),
        one("clips[0].span", Problem::ClipTooShort { length })
    );
    let mut shortest = full();
    fast(ms(960))(&mut shortest);
    assert_eq!(shortest.check(), Ok(()));

    let mut slow = full();
    slow.clips[0].speed_percent = Speed::from_percent(25).unwrap();
    slow.clips[0].span.end = slow.clips[0].span.start + MIN_CLIP;
    assert_eq!(slow.check(), Ok(()));
}

#[test]
fn a_picture_is_turned_by_quarter_turns_only() {
    assert_eq!(
        broken(|d| d.sources[0].rotation = 45),
        one("sources[0].rotation", Problem::BadRotation(45))
    );
    for rotation in [0, 90, 180, 270] {
        let mut turned = full();
        turned.sources[0].rotation = rotation;
        assert_eq!(turned.check(), Ok(()));
    }
}

#[test]
fn every_kind_of_item_needs_an_id_of_its_own_that_was_given_out() {
    fn twice<T: Clone>(list: &mut Vec<T>) {
        let last = list[list.len() - 1].clone();
        list.push(last);
    }
    type Edit = fn(&mut EditDocument);
    let doubles: [(&str, Edit); 8] = [
        ("sources[2].id", |d| twice(&mut d.sources)),
        ("clips[3].id", |d| twice(&mut d.clips)),
        ("zoom.cues[2].id", |d| twice(&mut d.zoom.cues)),
        ("masks[3].id", |d| twice(&mut d.masks)),
        ("annotations[1].id", |d| twice(&mut d.annotations)),
        ("title_cards[1].id", |d| twice(&mut d.title_cards)),
        ("scenes[2].id", |d| twice(&mut d.scenes)),
        ("markers[1].id", |d| twice(&mut d.markers)),
    ];
    for (path, edit) in doubles {
        let errors = broken(edit);
        assert_eq!(errors[0].0, path);
        assert!(matches!(errors[0].1, Problem::DuplicateId(_)), "{errors:?}");
    }

    let next_id = full().next_id.next_number();
    let id = ClipId::from_number(next_id);
    assert_eq!(
        broken(|d| d.clips[1].id = id),
        one(
            "clips[1].id",
            Problem::IdNotGiven {
                id: id.to_string(),
                next_id
            }
        )
    );
}

#[test]
fn the_counter_cannot_give_out_an_id_that_would_not_read_back() {
    for bad in [0, IdCounter::MAX + 1] {
        let errors = broken(|d| d.next_id = serde_json::from_value(bad.into()).unwrap());
        assert_eq!(errors[0], ("next_id".into(), Problem::BadCounter(bad)));
    }
}

#[test]
fn every_source_reference_exists() {
    let nobody = SourceId::from_number(3);
    type Edit = fn(&mut EditDocument, SourceId);
    let edits: [(&str, Edit); 11] = [
        ("clips[0].span.source", |d, s| d.clips[0].span.source = s),
        ("zoom.cues[1].span.source", |d, s| {
            d.zoom.cues[1].span.source = s;
        }),
        ("masks[2].span.source", |d, s| d.masks[2].span.source = s),
        ("annotations[0].span.source", |d, s| {
            d.annotations[0].span.source = s;
        }),
        ("title_cards[0].span.source", |d, s| {
            d.title_cards[0].span.source = s;
        }),
        ("scenes[0].span.source", |d, s| d.scenes[0].span.source = s),
        ("markers[0].time.source", |d, s| {
            d.markers[0].time.source = s
        }),
        ("cover_frame.source", |d, s| {
            d.cover_frame.as_mut().unwrap().source = s;
        }),
        ("range.start.source", |d, s| {
            d.range.as_mut().unwrap().start.source = s;
        }),
        ("range.end.source", |d, s| {
            d.range.as_mut().unwrap().end.source = s;
        }),
        ("audio.tracks[1].source", |d, s| {
            d.audio.tracks[1].source = s
        }),
    ];
    for (path, edit) in edits {
        assert_eq!(
            broken(|d| edit(d, nobody)),
            one(path, Problem::UnknownSource(nobody))
        );
    }
}

#[test]
fn a_range_ends_after_it_starts() {
    type Edit = fn(&mut EditDocument) -> &mut SourceSpan;
    let spans: [(&str, Edit); 6] = [
        ("clips[0].span.end", |d| &mut d.clips[0].span),
        ("zoom.cues[0].span.end", |d| &mut d.zoom.cues[0].span),
        ("masks[0].span.end", |d| &mut d.masks[0].span),
        ("annotations[0].span.end", |d| &mut d.annotations[0].span),
        ("title_cards[0].span.end", |d| &mut d.title_cards[0].span),
        ("scenes[1].span.end", |d| &mut d.scenes[1].span),
    ];
    for (path, span) in spans {
        let mut start = Ticks::ZERO;
        let errors = broken(|d| {
            let s = span(d);
            start = s.start;
            s.end = s.start;
        });
        assert_eq!(
            errors,
            one(path, Problem::EndNotAfterStart { start, end: start })
        );
    }
    let errors = broken(|d| {
        let r = d.range.as_mut().unwrap();
        r.end = SourceTime {
            at: r.start.at - Ticks(1),
            ..r.start
        };
    });
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].0, "range.end.at");
}

#[test]
fn a_moment_stays_inside_its_source() {
    type Edit = fn(&mut EditDocument) -> &mut SourceTime;
    let moments: [(&str, Edit); 4] = [
        ("markers[0].time.at", |d| &mut d.markers[0].time),
        ("cover_frame.at", |d| d.cover_frame.as_mut().unwrap()),
        ("range.start.at", |d| &mut d.range.as_mut().unwrap().start),
        ("range.end.at", |d| &mut d.range.as_mut().unwrap().end),
    ];
    for (path, moment) in moments {
        let errors = broken(|d| moment(d).at = ms(60_001));
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].0, path);
        assert!(matches!(errors[0].1, Problem::OutsideSource { .. }));
    }
}

#[test]
fn scenes_of_one_source_do_not_overlap_in_any_order() {
    let first = full().scenes[0].id.to_string();
    let overlap = |d: &mut EditDocument| d.scenes[1].span.start = ms(9_999);
    assert_eq!(
        broken(overlap),
        one("scenes[1].span", Problem::Overlaps(first.clone()))
    );
    let errors = broken(|d| {
        overlap(d);
        d.scenes.swap(0, 1);
    });
    assert_eq!(errors, one("scenes[0].span", Problem::Overlaps(first)));
    let mut apart = full();
    overlap(&mut apart);
    apart.scenes[1].span.source = apart.sources[1].id;
    apart.scenes[1].span.end = ms(20_000);
    assert_eq!(apart.check(), Ok(()));
}

#[test]
fn numbers_out_of_range_are_named_and_so_is_nan() {
    type Edit = fn(&mut EditDocument) -> &mut f64;
    let numbers: [(&str, Edit); 22] = [
        ("zoom.cues[0].scale", |d| &mut d.zoom.cues[0].scale),
        ("style.padding", |d| &mut d.style.padding),
        ("style.corner_radius", |d| &mut d.style.corner_radius),
        ("style.shadow", |d| &mut d.style.shadow),
        ("style.inset", |d| &mut d.style.inset),
        ("style.motion_blur", |d| &mut d.style.motion_blur),
        ("style.cursor.scale", |d| &mut d.style.cursor.scale),
        ("style.cursor.click_scale", |d| {
            &mut d.style.cursor.click_scale
        }),
        ("style.cursor.motion_blur", |d| {
            &mut d.style.cursor.motion_blur
        }),
        ("style.cursor.ripple.strength", |d| {
            &mut d.style.cursor.ripple.strength
        }),
        ("style.cursor.ripple.scale", |d| {
            &mut d.style.cursor.ripple.scale
        }),
        ("style.keys.scale", |d| &mut d.style.keys.scale),
        ("style.watermark.size", |d| {
            &mut d.style.watermark.as_mut().unwrap().size
        }),
        ("style.watermark.opacity", |d| {
            &mut d.style.watermark.as_mut().unwrap().opacity
        }),
        ("camera.size", |d| &mut d.camera.size),
        ("camera.zoom_scale", |d| &mut d.camera.zoom_scale),
        ("captions.style.size", |d| &mut d.captions.style.size),
        ("audio.tracks[0].volume", |d| &mut d.audio.tracks[0].volume),
        ("audio.music.volume", |d| {
            &mut d.audio.music.as_mut().unwrap().volume
        }),
        ("audio.music.ducking.ratio", |d| {
            &mut d.audio.music.as_mut().unwrap().ducking.ratio
        }),
        ("audio.music.ducking.threshold", |d| {
            &mut d.audio.music.as_mut().unwrap().ducking.threshold
        }),
        ("audio.loudness.target_lufs", |d| {
            &mut d.audio.loudness.target_lufs
        }),
    ];
    for (path, number) in numbers {
        for bad in [f64::NAN, f64::INFINITY, -1000.0] {
            let mut doc = full();
            *number(&mut doc) = bad;
            let errors = doc.check().unwrap_err();
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(errors[0].path, path);
            assert!(matches!(
                errors[0].problem,
                Problem::NumberOutOfRange { .. }
            ));
        }
    }

    let errors = broken(|d| {
        d.zoom.cues[1].focus = ZoomFocus::Pinned { x: -0.1, y: 1.1 };
        d.masks[0].effect = MaskEffect::Blur { amount: 2.0 };
        d.masks[1].effect = MaskEffect::Pixelate { block: 0.0 };
        d.masks[2].effect = MaskEffect::Highlight { dim: 1.5 };
        d.sources[1].width = 0;
    });
    let paths: Vec<_> = errors.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        [
            "sources[1].width",
            "zoom.cues[1].focus.x",
            "zoom.cues[1].focus.y",
            "masks[0].effect.amount",
            "masks[1].effect.block",
            "masks[2].effect.dim",
        ]
    );
}

#[test]
fn times_out_of_range_are_named() {
    let min = -Offsets::LIMIT;
    let max = Offsets::LIMIT;
    let value = max + Ticks(1);
    assert_eq!(
        broken(|d| d.sources[0].offsets.mic = value),
        one(
            "sources[0].offsets.mic",
            Problem::TimeOutOfRange { value, min, max }
        )
    );
    let errors = broken(|d| {
        d.sources[1].duration = Ticks(i64::MAX);
        d.annotations[0].fade_in = Ticks(-1);
        d.title_cards[0].fade_out = Ticks(-1);
        d.style.cursor.idle_delay = Ticks(-1);
        d.style.keys.linger = Ticks(-1);
    });
    let paths: Vec<_> = errors.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        paths,
        [
            "sources[1].duration",
            "annotations[0].fade_in",
            "title_cards[0].fade_out",
            "style.cursor.idle_delay",
            "style.keys.linger",
        ]
    );
}

#[test]
fn a_rectangle_has_an_area_inside_the_picture() {
    for bad in [
        UnitRect {
            w: 0.0,
            ..UnitRect::FULL
        },
        UnitRect {
            x: 0.1,
            ..UnitRect::FULL
        },
        UnitRect {
            y: -0.1,
            h: 0.5,
            ..UnitRect::FULL
        },
        UnitRect {
            h: f64::NAN,
            ..UnitRect::FULL
        },
    ] {
        assert_eq!(
            broken(|d| d.crop = Some(bad)),
            one("crop", Problem::BadRect)
        );
        assert_eq!(
            broken(|d| d.masks[1].rect = bad),
            one("masks[1].rect", Problem::BadRect)
        );
    }
    let mut rounded = full();
    rounded.crop = Some(UnitRect {
        x: 0.1 + 0.2,
        w: 0.7,
        ..UnitRect::FULL
    });
    assert_eq!(rounded.check(), Ok(()));
}

#[test]
fn a_redaction_is_refused_as_an_annotation_because_nothing_would_hide() {
    for kind in [
        ShapeKind::Redaction(RedactionProps::default()),
        ShapeKind::Highlight(HighlightProps::default()),
    ] {
        assert_eq!(
            broken(|d| d.annotations[0].shape = AnnoShape::new(0.0, 0.0, kind)),
            one("annotations[0].shape.kind", Problem::NotAnAnnotation)
        );
    }
}

#[test]
fn a_sound_track_is_listed_once() {
    let source_id = full().sources[0].id;
    assert_eq!(
        broken(|d| d.audio.tracks[1].audio_index = 0),
        one(
            "audio.tracks[1].audio_index",
            Problem::DuplicateTrack {
                source_id,
                audio_index: 0
            }
        )
    );
}

#[test]
fn every_problem_is_reported_with_its_path_in_words() {
    let mut doc = full();
    doc.clips[2].span.end = ms(91_200);
    doc.markers[0].time.source = SourceId::from_number(9);
    let words: Vec<_> = doc
        .check()
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        words,
        [
            "clips[2].span.end: 91.200 s is outside src_1, which runs from 0 to 60.000 s",
            "markers[0].time.source: there is no source src_9",
        ]
    );
}

#[test]
fn times_at_the_ends_of_the_number_range_are_refused_without_overflow() {
    let errors = broken(|d| {
        d.clips[0].span.start = Ticks(i64::MIN);
        d.clips[0].span.end = Ticks(i64::MAX);
        d.markers[0].time.at = Ticks(i64::MIN);
    });
    assert_eq!(errors.len(), 3);
}
