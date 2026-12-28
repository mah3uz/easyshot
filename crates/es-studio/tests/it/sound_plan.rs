use crate::random::{Random, add, empty, for_many};
use es_model::studio::*;
use es_studio::ops::{Batch, Editor};
use es_studio::{
    ClipSound, FreeSound, Heard, SAMPLE_RATE, TiedSound, TimeMap, length_in_video, music_as_piece,
    sound_plan,
};
use serde_json::json;

fn tied(doc: &EditDocument) -> Vec<TiedSound> {
    let all = sound_plan(doc).into_iter();
    all.filter_map(|heard| match heard {
        Heard::Tied(sound) => Some(sound),
        Heard::Free(_) => None,
    })
    .collect()
}

fn free(doc: &EditDocument) -> Vec<FreeSound> {
    let all = sound_plan(doc).into_iter();
    all.filter_map(|heard| match heard {
        Heard::Free(sound) => Some(sound),
        Heard::Tied(_) => None,
    })
    .collect()
}

fn gains(sound: &TiedSound) -> Vec<(u32, f64)> {
    let tracks = sound.tracks.iter();
    tracks.map(|t| (t.audio_index, t.gain)).collect()
}

fn piece(doc: &mut EditDocument, ms: std::ops::Range<i64>, percent: u32, at: Ticks) {
    let media = SoundMedia::Track {
        source: doc.sources[0].id,
        audio_index: 0,
    };
    let (start, end) = (Ticks::from_millis(ms.start), Ticks::from_millis(ms.end));
    let mut piece = SoundPiece::new(doc.next_id.mint(), media, start, end, at);
    piece.speed_percent = Speed::from_percent(percent).expect("a speed");
    doc.audio.pieces.push(piece);
}

/// Two tracks of src_1 and one of src_2; 10 s of src_1, then 5 s of src_2, at 30 fps.
fn video() -> EditDocument {
    let mut doc = empty(FrameRate::FPS_30);
    add(&mut doc, 0, 0..10_000, 100);
    add(&mut doc, 1, 0..10_000, 200);
    let (screen, extra) = (doc.sources[0].id, doc.sources[1].id);
    doc.audio.tracks = vec![
        SoundTrack::new(screen, 0, None),
        SoundTrack::new(screen, 1, None),
        SoundTrack::new(extra, 0, None),
    ];
    doc
}

#[test]
fn a_document_without_pieces_is_planned_as_the_sound_of_its_clips() {
    for_many(|random, mut doc| {
        for source in doc.sources.clone() {
            for index in 0..2 {
                let mut track = SoundTrack::new(source.id, index, None);
                track.volume = random.from(0, 4) as f64 / 2.0;
                track.mute = random.from(0, 3) == 0;
                doc.audio.tracks.push(track);
            }
        }
        for clip in &mut doc.clips {
            clip.sped_audio = random.pick(&[SpedAudio::KeepPitch, SpedAudio::Mute]);
        }
        let plan = tied(&doc);
        assert_eq!(sound_plan(&doc).len(), plan.len());
        let sounds: Vec<ClipSound> = TimeMap::new(&doc).sounds().collect();
        let planned: Vec<ClipSound> = plan.iter().map(|t| t.sound).collect();
        assert_eq!(planned, sounds);
        for (clip, sound) in doc.clips.iter().zip(&plan) {
            let tracks = doc.audio.tracks.iter().filter(|t| {
                clip.sped_audio == SpedAudio::KeepPitch
                    && t.source == clip.span.source
                    && !t.mute
                    && t.volume > 0.0
            });
            let expected: Vec<_> = tracks.map(|t| (t.audio_index, t.volume)).collect();
            assert_eq!(gains(sound), expected);
        }
    });
}

#[test]
fn a_clip_track_is_as_loud_as_its_own_volume_times_the_fader() {
    let mut doc = video();
    doc.audio.tracks[0].volume = 0.5;
    doc.clips[0].sounds = vec![ClipTrack {
        volume: 1.5,
        ..ClipTrack::new(0)
    }];
    let plan = tied(&doc);
    assert_eq!(gains(&plan[0]), [(0, 0.75), (1, 1.0)]);
    assert_eq!(gains(&plan[1]), [(0, 1.0)], "another source's track 0");

    let quiet: [fn(&mut ClipTrack); 3] = [
        |t| t.mute = true,
        |t| t.removed = true,
        |t| {
            t.volume = 0.0;
        },
    ];
    for change in quiet {
        let mut doc = doc.clone();
        change(&mut doc.clips[0].sounds[0]);
        assert_eq!(gains(&tied(&doc)[0]), [(1, 1.0)]);
    }
}

#[test]
fn free_pieces_come_after_the_clips_from_first_to_last() {
    let mut doc = video();
    for at in [5000, 2000, 2000, 0] {
        piece(&mut doc, 0..1000, 100, Ticks::from_millis(at));
    }
    let ids: Vec<SoundId> = doc.audio.pieces.iter().map(|p| p.id).collect();
    doc.audio.pieces.swap(1, 2);
    let order: Vec<SoundId> = free(&doc).iter().map(|f| f.piece).collect();
    assert_eq!(order, [ids[3], ids[1], ids[2], ids[0]]);
    assert!(matches!(
        sound_plan(&doc)[..3],
        [Heard::Tied(_), Heard::Tied(_), Heard::Free(_)]
    ));
}

#[test]
fn a_free_piece_has_its_track_fader_and_its_own_volume_mute_and_fades() {
    let mut doc = video();
    piece(&mut doc, 1000..5000, 200, Ticks::from_millis(3000));
    doc.audio.pieces[0].volume = 0.5;
    doc.audio.pieces[0].fade_in = Ticks::from_millis(500);
    doc.audio.pieces[0].fade_out = Ticks::from_millis(1500);
    doc.audio.tracks[0].volume = 0.5;
    let p = doc.audio.pieces[0].clone();
    let expected = FreeSound {
        piece: p.id,
        media: p.media,
        start: p.start,
        end: p.end,
        speed: p.speed_percent,
        first_sample: 144_000,
        samples: 96_000,
        whole_samples: 96_000,
        gain: 0.25,
        fade_in: 24_000,
        fade_out: 72_000,
        repeats: false,
        begins: p.start,
        then: p.end,
        plays_out: false,
        ducking: None,
    };
    assert_eq!(free(&doc), [expected]);

    let silent: [fn(&mut EditDocument); 4] = [
        |d| d.audio.tracks[0].mute = true,
        |d| d.audio.tracks[0].volume = 0.0,
        |d| d.audio.pieces[0].mute = true,
        |d| d.audio.pieces[0].volume = 0.0,
    ];
    for change in silent {
        let mut doc = doc.clone();
        change(&mut doc);
        assert_eq!(free(&doc), []);
    }

    let file = doc.next_id.mint();
    doc.audio.files.push(SoundFile {
        id: file,
        path: "song.ogg".into(),
        duration: Ticks::from_millis(9000),
    });
    doc.audio.pieces[0].media = SoundMedia::File { file };
    assert_eq!(free(&doc)[0].gain, 0.5, "a file has no fader");
}

#[test]
fn a_piece_is_heard_only_as_far_as_the_video_goes() {
    let mut doc = video();
    let second = i64::from(SAMPLE_RATE);
    piece(&mut doc, 0..4000, 100, Ticks::from_millis(13_000));
    piece(&mut doc, 0..4000, 100, Ticks::from_millis(15_000));
    piece(&mut doc, 0..4000, 100, Ticks::from_millis(90_000));
    let heard = free(&doc);
    assert_eq!(heard.len(), 1);
    assert_eq!(
        (heard[0].samples, heard[0].whole_samples),
        (2 * second, 4 * second)
    );
    doc.clips.clear();
    assert_eq!(sound_plan(&doc), []);
}

#[test]
fn a_piece_freed_from_its_clip_starts_on_the_same_sample() {
    for_many(|_, mut doc| {
        let source = doc.sources[0].id;
        doc.audio.tracks.push(SoundTrack::new(source, 0, None));
        let map = TimeMap::new(&doc);
        for clip in map.clips() {
            piece(
                &mut doc,
                0..10_000,
                100,
                map.fps().frame_start(clip.first_frame),
            );
        }
        let heard = free(&doc);
        assert_eq!(heard.len(), doc.clips.len());
        for (piece, sound) in heard.iter().zip(map.sounds()) {
            assert_eq!(piece.first_sample, sound.first_sample);
        }
    });
}

/// Cuts the only piece at an output time, as near as the ticks of its media allow.
fn halve(doc: &mut EditDocument, cut: Ticks) {
    let first = doc.audio.pieces[0].clone();
    let percent = i64::from(first.speed_percent.percent());
    let middle = first.start + Ticks(((cut - first.at).0 * percent + 50).div_euclid(100));
    let id = doc.next_id.mint();
    let second = SoundPiece {
        id,
        start: middle,
        at: cut,
        ..first
    };
    doc.audio.pieces[0].end = middle;
    doc.audio.pieces.push(second);
}

fn cut_somewhere(random: &mut Random, doc: &mut EditDocument) -> Option<()> {
    let source = doc.sources[0].clone();
    doc.audio.tracks.push(SoundTrack::new(source.id, 0, None));
    let length = TimeMap::new(doc).frames();
    let speed = random.speed();
    let span = random.span(&source, Ticks(MIN_CLIP.0 * 17));
    let at = random.from(0, doc.fps.frame_start(length).0);
    piece(doc, 0..1000, speed.percent(), Ticks(at));
    let whole = &mut doc.audio.pieces[0];
    (whole.start, whole.end) = (span.start, span.end);
    let edge = Ticks(MIN_CLIP.0 + 4);
    let cut = random.from((whole.at + edge).0, (whole.at + whole.length() - edge).0);
    halve(doc, Ticks(cut));
    doc.check().is_ok().then_some(())
}

fn assert_they_meet(doc: &EditDocument) -> bool {
    let heard = free(doc);
    let [first, second] = heard[..] else {
        return false;
    };
    assert_eq!(first.first_sample + first.samples, second.first_sample);
    assert_eq!(first.samples, first.whole_samples);
    true
}

#[test]
fn the_halves_of_a_cut_piece_meet_to_the_sample_at_every_speed() {
    let mut met = 0;
    for_many(|random, mut doc| {
        if cut_somewhere(random, &mut doc).is_some() {
            met += i32::from(assert_they_meet(&doc));
        }
    });
    assert!(met > 500, "{met}");
}

#[test]
fn the_halves_still_meet_after_the_video_before_them_is_cut() {
    let mut met = 0;
    for_many(|random, mut doc| {
        doc.clips.truncate(1);
        doc.clips[0].speed_percent = Speed::NORMAL;
        if cut_somewhere(random, &mut doc).is_none() {
            return;
        }
        let mut editor = Editor::new(doc).expect("a sound document");
        for _ in 0..4 {
            let (fps, first) = (editor.document().fps, editor.document().audio.pieces[0].at);
            let start = first.to_seconds() * random.from(0, 400) as f64 / 1000.0;
            let end = first.to_seconds() * random.from(500, 900) as f64 / 1000.0;
            let op = json!({"op": "cut", "output_range": {"start": start, "end": end}});
            let batch = Batch::from_value(json!({"ops": [op]})).expect("a batch");
            if fps.nearest_frame(Ticks::from_seconds(end).unwrap()) >= fps.frame_at(first) {
                continue;
            }
            if editor.apply(&batch).is_ok() {
                met += i32::from(assert_they_meet(editor.document()));
            }
        }
    });
    assert!(met > 500, "{met}");
}

#[test]
fn a_piece_that_repeats_to_the_end_ends_with_the_video_however_long_that_becomes() {
    let mut doc = video();
    let second = i64::from(SAMPLE_RATE);
    piece(&mut doc, 0..4000, 100, Ticks::from_millis(3000));
    doc.audio.pieces[0].repeat = Repeat::ToEnd;
    doc.audio.pieces[0].fade_out = Ticks::from_millis(13_000);
    let heard = |doc: &EditDocument| {
        let [free] = free(doc)[..] else {
            panic!("one piece");
        };
        assert_eq!(free.samples, free.whole_samples);
        assert!(free.repeats);
        (free.samples, free.fade_out)
    };
    assert_eq!(heard(&doc), (12 * second, 12 * second), "the fade is cut");
    add(&mut doc, 0, 0..10_000, 100);
    assert_eq!(heard(&doc), (22 * second, 13 * second), "and comes back");
    assert_eq!(
        length_in_video(&doc, &doc.audio.pieces[0]),
        Ticks::from_millis(22_000)
    );
    doc.audio.pieces[0].at = Ticks::from_millis(25_000);
    assert_eq!(free(&doc), []);
    assert_eq!(length_in_video(&doc, &doc.audio.pieces[0]), Ticks::ZERO);
}

#[test]
fn a_piece_that_repeats_to_the_end_ends_on_the_last_sample_at_every_rate() {
    for_many(|_, mut doc| {
        let source = doc.sources[0].id;
        doc.audio.tracks.push(SoundTrack::new(source, 0, None));
        piece(&mut doc, 0..10_000, 100, Ticks(1234));
        doc.audio.pieces[0].repeat = Repeat::ToEnd;
        let samples: i64 = TimeMap::new(&doc).sounds().map(|s| s.samples).sum();
        for heard in free(&doc) {
            assert_eq!(heard.first_sample + heard.whole_samples, samples);
        }
    });
}

#[test]
fn a_repeated_length_is_heard_as_far_as_the_video_goes() {
    let mut doc = video();
    let second = i64::from(SAMPLE_RATE);
    piece(&mut doc, 0..4000, 100, Ticks::from_millis(3000));
    for (seconds, samples) in [(1, 1), (9, 9), (30, 12)] {
        doc.audio.pieces[0].repeat = Repeat::For(Ticks::from_millis(seconds * 1000));
        let heard = free(&doc)[0];
        assert_eq!(
            (heard.samples, heard.whole_samples),
            (samples * second, seconds * second)
        );
    }
}

#[test]
fn only_a_ducking_that_is_turned_on_is_planned() {
    let mut doc = video();
    piece(&mut doc, 0..4000, 100, Ticks::ZERO);
    let mut ducking = Ducking::default();
    doc.audio.pieces[0].ducking = Some(ducking);
    assert_eq!(free(&doc)[0].ducking, Some(ducking));
    ducking.enabled = false;
    doc.audio.pieces[0].ducking = Some(ducking);
    assert_eq!(free(&doc)[0].ducking, None);
}

#[test]
fn music_becomes_a_piece_that_repeats_to_the_end_and_passes_the_check() {
    let mut doc = video();
    let mut music = Music::new("song.ogg".into());
    music.volume = 0.4;
    music.ducking.enabled = false;
    let length = Ticks::from_millis(3000);
    let (file, song) = music_as_piece(&music, length, &mut doc.next_id).expect("a piece");
    assert_eq!(
        (file.path.to_str(), file.duration),
        (Some("song.ogg"), length)
    );
    assert_eq!(
        (song.at, song.start, song.end),
        (Ticks::ZERO, Ticks::ZERO, length)
    );
    assert_eq!((song.volume, song.ducking), (0.4, Some(music.ducking)));
    assert_eq!(
        (song.repeat, song.fade_in, song.fade_out),
        (Repeat::ToEnd, Ticks::ZERO, Ticks::from_millis(2000))
    );
    doc.audio.files.push(file);
    doc.audio.pieces.push(song);
    assert_eq!(doc.check(), Ok(()));
    let heard = free(&doc)[0];
    assert!(heard.plays_out && heard.repeats);

    let ids = &mut doc.next_id;
    assert_eq!(music_as_piece(&music, MIN_CLIP - Ticks(1), ids), None);
    assert_eq!(music_as_piece(&music, Ticks::MAX + Ticks(1), ids), None);
}
