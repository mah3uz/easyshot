use crate::studio::{with_repeats, with_sounds};
use crate::studio_check::{broken_from, one};
use es_model::studio::*;

fn ms(ms: i64) -> Ticks {
    Ticks::from_millis(ms)
}

fn broken(edit: impl FnOnce(&mut EditDocument)) -> Vec<(String, Problem)> {
    broken_from(with_sounds(), edit)
}

#[test]
fn a_piece_of_sound_stays_inside_its_media() {
    let doc = with_sounds();
    let (source_id, file) = (doc.sources[0].id, doc.audio.files[0].id);
    let at = ms(60_000) + Ticks(1);
    let duration = ms(60_000);
    assert_eq!(
        broken(|d| d.audio.pieces[0].end = at),
        one(
            "audio.pieces[0].end",
            Problem::OutsideSource {
                at,
                source_id,
                duration
            }
        )
    );
    let (at, duration) = (Ticks(-1), ms(3_000));
    assert_eq!(
        broken(|d| d.audio.pieces[1].start = at),
        one(
            "audio.pieces[1].start",
            Problem::OutsideFile { at, file, duration }
        )
    );
    let start = ms(2_500);
    assert_eq!(
        broken(|d| d.audio.pieces[1].start = start),
        one(
            "audio.pieces[1].end",
            Problem::EndNotAfterStart { start, end: start }
        )
    );
}

#[test]
fn a_piece_of_sound_is_at_least_as_long_as_the_shortest_clip() {
    let resize = |length: Ticks| {
        move |d: &mut EditDocument| d.audio.pieces[0].end = d.audio.pieces[0].start + length
    };
    let length = MIN_CLIP - Ticks(1);
    assert_eq!(
        broken(resize(ms(480) - Ticks(1))),
        one("audio.pieces[0]", Problem::SoundTooShort { length }),
        "at 400 % it is a quarter as long in the video"
    );
    let mut shortest = with_sounds();
    resize(ms(480))(&mut shortest);
    assert_eq!(shortest.check(), Ok(()));
}

#[test]
fn a_piece_of_sound_starts_in_the_video_or_after_it() {
    let (min, max) = (Ticks::ZERO, Ticks::MAX);
    for value in [Ticks(-1), Ticks(i64::MIN), Ticks(i64::MAX)] {
        assert_eq!(
            broken(|d| d.audio.pieces[0].at = value),
            one(
                "audio.pieces[0].at",
                Problem::TimeOutOfRange { value, min, max }
            )
        );
    }
}

#[test]
fn the_volumes_of_clips_and_pieces_have_the_limits_of_a_fader() {
    type Edit = fn(&mut EditDocument) -> &mut f64;
    let volumes: [(&str, Edit); 2] = [
        ("clips[0].sounds[1].volume", |d| {
            &mut d.clips[0].sounds[1].volume
        }),
        ("audio.pieces[1].volume", |d| &mut d.audio.pieces[1].volume),
    ];
    for (path, volume) in volumes {
        for bad in [f64::NAN, -0.1, SoundTrack::MAX_VOLUME + 0.1] {
            let errors = broken(|d| *volume(d) = bad);
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(errors[0].0, path);
            assert!(matches!(errors[0].1, Problem::NumberOutOfRange { .. }));
        }
        for good in [0.0, SoundTrack::MAX_VOLUME] {
            let mut doc = with_sounds();
            *volume(&mut doc) = good;
            assert_eq!(doc.check(), Ok(()));
        }
    }
}

#[test]
fn fades_fit_in_the_piece_together() {
    let length = ms(2_000);
    assert_eq!(
        broken(|d| d.audio.pieces[1].fade_out = ms(1_700) + Ticks(1)),
        one("audio.pieces[1].fade_out", Problem::FadesTooLong { length })
    );
    assert_eq!(
        broken(|d| d.audio.pieces[1].fade_in = ms(2_001)),
        one("audio.pieces[1].fade_in", Problem::FadesTooLong { length })
    );
    assert_eq!(
        broken(|d| d.audio.pieces[1].speed_percent = Speed::from_percent(200).unwrap()),
        one(
            "audio.pieces[1].fade_out",
            Problem::FadesTooLong { length: ms(1_000) }
        ),
        "fades are in the time of the video"
    );
    for bad in [Ticks(-1), Ticks(i64::MAX)] {
        let errors = broken(|d| d.audio.pieces[1].fade_in = bad);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].0, "audio.pieces[1].fade_in");
        assert!(matches!(errors[0].1, Problem::TimeOutOfRange { .. }));
    }
}

#[test]
fn a_piece_of_sound_names_media_that_exists() {
    let (nobody, no_file) = (SourceId::from_number(3), SoundFileId::from_number(1));
    let source_id = with_sounds().sources[0].id;
    let track = |source, audio_index| SoundMedia::Track {
        source,
        audio_index,
    };
    let audio_index = 7;
    let unknown = Problem::UnknownTrack {
        source_id,
        audio_index,
    };
    for (media, path, problem) in [
        (
            track(nobody, 1),
            "audio.pieces[0].media.source",
            Problem::UnknownSource(nobody),
        ),
        (
            track(source_id, audio_index),
            "audio.pieces[0].media.audio_index",
            unknown.clone(),
        ),
        (
            SoundMedia::File { file: no_file },
            "audio.pieces[0].media.file",
            Problem::UnknownFile(no_file),
        ),
    ] {
        assert_eq!(
            broken(|d| d.audio.pieces[0].media = media),
            one(path, problem)
        );
    }
    assert_eq!(
        broken(|d| d.clips[0].sounds[0].audio_index = audio_index),
        one("clips[0].sounds[0].audio_index", unknown)
    );
    let errors = broken(|d| d.audio.files[0].duration = Ticks::ZERO);
    assert_eq!(errors[0].0, "audio.files[0].duration");
}

#[test]
fn a_clip_lists_each_sound_track_once() {
    let source_id = with_sounds().sources[0].id;
    assert_eq!(
        broken(|d| d.clips[0].sounds[1].audio_index = 1),
        one(
            "clips[0].sounds[1].audio_index",
            Problem::DuplicateTrack {
                source_id,
                audio_index: 1
            }
        )
    );
}

#[test]
fn sound_files_and_pieces_have_ids_of_their_own() {
    let errors = broken(|d| d.audio.files.push(d.audio.files[0].clone()));
    assert_eq!(errors[0].0, "audio.files[1].id");
    assert!(matches!(errors[0].1, Problem::DuplicateId(_)));
    let errors = broken(|d| d.audio.pieces[1].id = d.audio.pieces[0].id);
    assert_eq!(errors[0].0, "audio.pieces[1].id");
    assert!(matches!(errors[0].1, Problem::DuplicateId(_)));
    let errors = broken(|d| d.audio.pieces[1].id = SoundId::from_number(99));
    assert_eq!(errors[0].0, "audio.pieces[1].id");
    assert!(matches!(errors[0].1, Problem::IdNotGiven { .. }));
}

#[test]
fn a_piece_that_repeats_has_its_own_length_in_the_video_whatever_a_round_is() {
    let doc = with_repeats();
    let (timed, to_end) = (&doc.audio.pieces[0], &doc.audio.pieces[1]);
    let video = ms(60_000);
    assert_eq!(timed.length_in(video), ms(20_000));
    assert_eq!(to_end.length_in(video), video - to_end.at);
    assert_eq!(to_end.length_in(to_end.at - Ticks(1)), Ticks::ZERO);
    let once = with_sounds();
    assert_eq!(once.audio.pieces[1].length_in(video), ms(2_000));
}

#[test]
fn fades_fit_in_all_the_rounds_and_a_piece_to_the_end_never_refuses_a_shorter_video() {
    let repeats = |edit: fn(&mut SoundPiece)| {
        broken_from(with_repeats(), |d| {
            d.audio.pieces.iter_mut().for_each(|p| p.fade_in = ms(300));
            d.audio.pieces.iter_mut().for_each(edit);
        })
    };
    let length = ms(20_000);
    assert_eq!(
        repeats(|p| p.fade_out = ms(20_000)),
        one("audio.pieces[0].fade_out", Problem::FadesTooLong { length }),
        "the other one ends where the video does"
    );
    let mut doc = with_repeats();
    doc.audio.pieces[0].fade_out = ms(19_000);
    assert_eq!(doc.check(), Ok(()), "longer than a round of 7.125 s");
}

#[test]
fn a_repeated_length_and_a_ducking_have_limits() {
    let (min, max) = (MIN_CLIP, Ticks::MAX);
    for value in [MIN_CLIP - Ticks(1), Ticks(-1), Ticks::MAX + Ticks(1)] {
        assert_eq!(
            broken_from(with_repeats(), |d| d.audio.pieces[0].repeat =
                Repeat::For(value)),
            one(
                "audio.pieces[0].repeat.length",
                Problem::TimeOutOfRange { value, min, max }
            )
        );
    }
    let ducked = |ratio, threshold| {
        broken_from(with_repeats(), |d| {
            d.audio.pieces[1].ducking = Some(Ducking {
                enabled: false,
                ratio,
                threshold,
            });
        })
    };
    assert_eq!(ducked(0.9, 0.05)[0].0, "audio.pieces[1].ducking.ratio");
    assert_eq!(ducked(8.0, 0.0)[0].0, "audio.pieces[1].ducking.threshold");
}

#[test]
fn a_piece_begins_inside_what_it_repeats() {
    let (min, end) = (ms(30_000), ms(58_500));
    let max = end - Ticks(1);
    for value in [min - Ticks(1), end] {
        assert_eq!(
            broken_from(with_repeats(), |d| d.audio.pieces[0].begins = Some(value)),
            one(
                "audio.pieces[0].begins",
                Problem::TimeOutOfRange { value, min, max }
            )
        );
    }
    let mut piece = with_repeats().audio.pieces[0].clone();
    assert_eq!(piece.moment_after(Ticks::ZERO), Ticks(3_000_000));
    piece.begins = Some(max);
    assert_eq!(
        piece.moment_after(ms(1)),
        min + ms(4) - Ticks(1),
        "at 400 %"
    );
    piece.begins = Some(min);
    assert_eq!(piece.moment_after(-ms(1)), end - ms(4));
}
