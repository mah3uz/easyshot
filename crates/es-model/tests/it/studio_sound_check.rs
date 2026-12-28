use crate::studio::with_sounds;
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
