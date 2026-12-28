use super::media::*;
use super::place::onset;
use es_engine::sound::Error;
use es_model::studio::*;
use es_studio::ops::{Batch, Editor, Op, SoundSplit, SoundTrim};
use es_studio::{Frame, music_as_piece};
use std::f64::consts::TAU;
use std::io::{Write, stdout};

fn hiss(i: i64) -> f32 {
    0.2 * noise(i)
}

/// 100.3 turns a second, so that no whole number of rounds hides a jump.
fn hum(i: i64) -> f32 {
    (0.4 * (TAU * 100.3 * i as f64 / SR).sin()) as f32
}

fn silent_video(seconds: i64) -> Project {
    let mut p = Project::new();
    p.add_picture(seconds);
    p.clip(0, 0..seconds * 1000, 100);
    p
}

fn repeating(at: fn(i64) -> f32, part: std::ops::Range<i64>, video: i64) -> Project {
    let mut p = silent_video(video);
    let file = p.file("loop.wav", &sound(at, 3));
    p.piece(file, part, 100, 0).repeat = Repeat::ToEnd;
    p
}

fn most_apart(a: &[Frame], b: &[Frame]) -> f32 {
    assert_eq!(a.len(), b.len());
    let pairs = a.iter().flatten().zip(b.iter().flatten());
    pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

fn assert_no_click(got: &[Frame]) {
    let steepest = (0.4 * TAU * 100.3 / SR) as f32 + 0.8 / 240.0;
    let steps = got.windows(2).map(|w| (w[1][0] - w[0][0]).abs());
    let most = steps.fold(0.0, f32::max);
    assert!(most < steepest, "{most}, at most {steepest}");
}

#[test]
fn a_whole_file_repeats_to_the_sample_to_the_end_of_the_video() {
    let p = repeating(hiss, 0..3000, 20);
    let got = p.heard();
    assert_eq!(got.len(), 20 * 48_000);
    for (i, frame) in (0..).zip(&got) {
        assert_eq!(*frame, [hiss(i % 144_000); 2], "sample {i}");
    }
}

#[test]
fn rounds_are_as_long_as_the_file_really_is_and_not_as_its_rounded_duration() {
    let mut p = silent_video(30);
    wav(&p.dir.path().join("whole.wav"), &sound(hiss, 1));
    let whole = p.dir.path().join("whole.wav");
    let args = ["-i", whole.to_str().unwrap(), "-c:a", "pcm_f32le"];
    let cut = ["-af", "atrim=end_sample=30011"];
    ffmpeg(&[&args[..], &cut].concat(), &p.dir.path().join("odd.wav"));
    let file = p.add_file("odd.wav", 1);
    for off in [0, 1, -90, 4000] {
        let duration = Ticks(30_011 * 15 / 8 + off);
        p.doc.audio.files[0].duration = duration;
        p.doc.audio.pieces.clear();
        p.piece(file, 0..600, 100, 0);
        p.doc.audio.pieces[0].end = duration;
        p.doc.audio.pieces[0].repeat = Repeat::ToEnd;
        for (i, frame) in (0..).zip(&p.heard()) {
            assert_eq!(*frame, [hiss(i % 30_011); 2], "sample {i}, {off} ticks off");
        }
    }
    p.doc.audio.files[0].duration = Ticks::from_millis(5000);
    p.doc.audio.pieces[0].start = Ticks::from_millis(3000);
    p.doc.audio.pieces[0].end = Ticks::from_millis(5000);
    assert!(
        level(&p.heard()) < 1e-9,
        "a part that the file does not have"
    );
}

#[test]
fn the_rounds_of_a_part_join_without_a_click_and_keep_their_samples() {
    for part in [0..2100, 700..2100, 700..3000] {
        let p = repeating(hum, part.clone(), 10);
        let got = p.heard();
        assert_no_click(&got[240..]);
        let (start, round) = (part.start * 48, (part.end - part.start) * 48);
        let mut same = 0;
        for (i, frame) in (0..).zip(&got) {
            let into = i % round;
            if (240..round - 240).contains(&into) {
                assert_eq!(*frame, [hum(start + into); 2], "sample {i} of {part:?}");
                same += 1;
            }
        }
        assert!(same > 400_000);
    }
}

#[test]
fn rounds_keep_their_places_at_every_speed() {
    for percent in [50, 150, 200] {
        let mut p = silent_video(20);
        let clicking = p.file("clicks.wav", &sound(clicks, 3));
        let piece = p.piece(clicking, 500..2000, percent, 1000);
        piece.repeat = Repeat::ToEnd;
        let got = p.heard();
        let speed = f64::from(percent) / 100.0;
        let mut found = 0;
        for round in 0.. {
            let at = 1.0 + (f64::from(round) * 1.5 + 0.5) / speed;
            if at > 19.8 {
                break;
            }
            let heard = onset(&got, at).expect("a click in every round");
            let off = (heard - at) * 1000.0;
            assert!(off.abs() < 9.1, "{off} ms in round {round}, {speed}x");
            found += 1;
        }
        assert!(found >= 6, "{found}");
    }
}

#[test]
fn a_repeated_length_ends_there_with_its_fade() {
    let mut p = repeating(|_| 0.5, 0..3000, 10);
    let piece = &mut p.doc.audio.pieces[0];
    piece.at = Ticks::from_millis(1000);
    piece.repeat = Repeat::For(Ticks::from_millis(7000));
    piece.fade_out = Ticks::from_millis(4000);
    let got = p.heard();
    for (ms, want) in [
        (500, 0.0),
        (1000, 0.5),
        (3999, 0.5),
        (6000, 0.25),
        (8000, 0.0),
    ] {
        let heard = got[ms * 48][0];
        assert!((heard - want).abs() < 1e-5, "{heard} {want} at {ms} ms");
    }
}

fn with_music(music: &Music) -> (Vec<Frame>, Vec<Frame>) {
    let mut p = Project::of(sound(|i| if i < 192_000 { 0.0 } else { voice(i) }, 12));
    p.clip(0, 0..12_000, 100);
    wav(&p.dir.path().join("bed.wav"), &sound(hiss, 3));
    p.doc.audio.music = Some(music.clone());
    let as_music = p.heard();
    p.doc.audio.music = None;
    let length = Ticks::from_millis(3000);
    let (file, piece) = music_as_piece(music, length, &mut p.doc.next_id).unwrap();
    p.doc.audio.files.push(file);
    p.doc.audio.pieces.push(piece);
    (as_music, p.heard())
}

#[test]
fn music_written_as_a_piece_sounds_as_the_music_did() {
    let plain = Music::new("bed.wav".into());
    let mut strong = plain.clone();
    (strong.volume, strong.ducking.ratio) = (1.3, 20.0);
    let mut steady = plain.clone();
    steady.ducking.enabled = false;
    for music in [plain, strong, steady] {
        let (as_music, as_piece) = with_music(&music);
        let apart = most_apart(&as_music, &as_piece);
        let _ = writeln!(stdout(), "{:?}: at most {apart} apart", music.ducking);
        assert!(apart < 1e-6, "{apart}");
    }
}

fn cut(p: &mut Project, at: i64) {
    let before = p.doc.audio.pieces.len();
    let id = p.doc.audio.pieces[0].id.into();
    let split = SoundSplit {
        id,
        output_at: Ticks(at),
        r#as: None,
    };
    edit(p, split.into());
    assert_eq!(p.doc.audio.pieces.len(), before + 1);
}

fn edit(p: &mut Project, op: Op) {
    let mut editor = Editor::new(p.doc.clone()).unwrap();
    editor.apply(&Batch::new([op])).unwrap();
    p.doc = editor.document().clone();
}

/// A part of 2 s from 0.5 s on, heard from 1 s on; or from 0 s, whose seam is after the join.
fn in_parts(start: i64, percent: u32) -> Project {
    let mut p = silent_video(12);
    let file = p.file("loop.wav", &sound(voice, 3));
    let piece = p.piece(file, start..start + 2000, percent, 1000);
    piece.repeat = Repeat::ToEnd;
    piece.fade_in = Ticks::from_millis(500);
    piece.fade_out = Ticks::from_millis(900);
    p
}

#[test]
fn the_halves_of_a_repeating_piece_sound_as_the_whole() {
    let round = 180_000;
    for (start, percent, repeat) in [
        (500, 100, Repeat::ToEnd),
        (0, 100, Repeat::For(Ticks::from_millis(9500))),
        (500, 70, Repeat::ToEnd),
        (0, 300, Repeat::ToEnd),
    ] {
        let mut p = in_parts(start, percent);
        p.doc.audio.pieces[0].repeat = repeat;
        let whole = p.heard();
        let round = round * 100 / i64::from(percent);
        // On the join, in the middle of its seam on either side, and well inside a round.
        for off in [0, -225, 225, 61_237] {
            let doc = p.doc.clone();
            cut(&mut p, 90_000 + 2 * round + off);
            assert_eq!(most_apart(&p.heard(), &whole), 0.0, "{percent} %, {off}");
            cut(&mut p, 90_000 + round + off);
            assert_eq!(most_apart(&p.heard(), &whole), 0.0, "{percent} %, {off}");
            p.doc = doc;
        }
    }
}

#[test]
fn a_later_half_by_itself_is_what_it_was_in_the_whole() {
    for start in [500, 0] {
        let mut p = in_parts(start, 100);
        let whole = p.heard();
        for off in [0, -225, 225, 60_000] {
            let doc = p.doc.clone();
            let at = 90_000 + 2 * 180_000 + off;
            cut(&mut p, at);
            p.doc.audio.pieces.remove(0);
            let (from, got) = ((at * 8 / 15) as usize, p.heard());
            assert!(level(&got[..from]) == 0.0);
            assert_eq!(most_apart(&got[from + 240..], &whole[from + 240..]), 0.0);
            p.doc = doc;
        }
    }
}

#[test]
fn a_trimmed_start_leaves_the_rest_at_its_moments() {
    let mut p = in_parts(500, 100);
    p.doc.audio.pieces[0].fade_in = Ticks::ZERO;
    let whole = p.heard();
    let start_at = |p: &mut Project, ms: i64| {
        let trim = SoundTrim {
            id: p.doc.audio.pieces[0].id.into(),
            start: Some(Ticks::from_millis(ms)),
            end: None,
        };
        edit(p, trim.into());
    };
    for ms in [6300, 200, 3001] {
        start_at(&mut p, ms);
        let from = (ms.max(1000) * 48 + 240) as usize;
        let got = p.heard();
        assert_eq!(most_apart(&got[from..], &whole[from..]), 0.0, "{ms} ms");
        assert!(
            level(&got[(ms * 48) as usize..][..28_800]) > 1e-3,
            "{ms} ms"
        );
    }
    start_at(&mut p, 1000);
    assert_eq!(p.heard(), whole);
}

/// `edit` is given the sounds under a voice of 9 s: two hisses, the second louder and later.
fn under_a_voice(edit: impl FnOnce(&mut Vec<SoundPiece>)) -> Vec<Frame> {
    let mut p = Project::of(sound(voice, 9));
    p.clip(0, 0..9000, 100);
    let file = p.file("bed.wav", &sound(hiss, 3));
    let other = p.file("other.wav", &sound(|i| 0.8 * noise(i + 77_777), 5));
    p.piece(file, 0..3000, 100, 0).repeat = Repeat::ToEnd;
    p.piece(other, 1000..5000, 100, 2000);
    edit(&mut p.doc.audio.pieces);
    p.heard()
}

fn ducked(ratio: f64) -> Option<Ducking> {
    Some(Ducking {
        ratio,
        ..Ducking::default()
    })
}

#[test]
fn ducked_pieces_give_way_to_what_is_not_ducked_and_not_to_each_other() {
    for (first, second) in [(8.0, 8.0), (8.0, 3.0)] {
        let voice = under_a_voice(Vec::clear);
        let both = under_a_voice(|p| {
            p[0].ducking = ducked(first);
            p[1].ducking = ducked(second);
        });
        let one = under_a_voice(|p| {
            p[0].ducking = ducked(first);
            p.truncate(1);
        });
        let other = under_a_voice(|p| {
            p[1].ducking = ducked(second);
            p.remove(0);
        });
        let steady = [
            under_a_voice(|p| p.truncate(1)),
            under_a_voice(|p| *p = p.split_off(1)),
        ];
        for (steady, ducked) in steady.iter().zip([&one, &other]) {
            let alone = |got: &[Frame]| {
                let only = got.iter().zip(&voice).map(|(a, v)| [a[0] - v[0], 0.0]);
                level(&only.collect::<Vec<Frame>>())
            };
            let (steady, ducked) = (alone(steady), alone(ducked));
            assert!(
                ducked < 0.9 * steady,
                "{ducked} {steady}: not ducked at all"
            );
        }
        let summed = one.iter().zip(&other).zip(&voice);
        let summed: Vec<Frame> = summed
            .map(|((a, b), v)| [0, 1].map(|c| a[c] + b[c] - v[c]))
            .collect();
        assert!(most_apart(&both, &summed) < 1e-5);
    }
}

#[test]
fn a_ducked_piece_gives_way_to_a_piece_that_is_not() {
    let bed = |loud: bool, ducking| {
        let got = under_a_voice(|p| {
            p[0].ducking = ducking;
            p[1].mute = !loud;
        });
        let without = under_a_voice(|p| {
            p.remove(0);
            p[0].mute = !loud;
        });
        let only = got.iter().zip(&without);
        let only: Vec<Frame> = only.map(|(a, b)| [a[0] - b[0], 0.0]).collect();
        level(&only[3 * 48_000..5 * 48_000])
    };
    let (steady, quieter, quietest) = (
        bed(true, None),
        bed(false, ducked(8.0)),
        bed(true, ducked(8.0)),
    );
    assert!(quieter < 0.8 * steady, "{quieter} {steady}");
    assert!(quietest < 0.5 * quieter, "{quietest} {quieter}");
}

#[test]
fn a_ducking_that_is_off_or_has_nothing_over_it_changes_nothing() {
    let off = Ducking {
        enabled: false,
        ..Ducking::default()
    };
    assert!(under_a_voice(|_| {}) == under_a_voice(|p| p[0].ducking = Some(off)));

    let mut p = repeating(hiss, 0..3000, 7);
    let plain = p.heard();
    p.doc.audio.pieces[0].ducking = ducked(8.0);
    assert!(most_apart(&p.heard(), &plain) < 1e-7);
}

#[test]
fn as_many_duckings_as_ffmpeg_has_channels_for_work_beside_music_and_one_more_is_refused() {
    let mut p = repeating(hiss, 0..3000, 4);
    wav(&p.dir.path().join("bed.wav"), &sound(hiss, 3));
    let mut music = Music::new("bed.wav".into());
    music.volume = 0.5;
    p.doc.audio.music = Some(music);
    let media = p.doc.audio.pieces[0].media;
    p.doc.audio.pieces.clear();
    for i in 0..31 {
        let piece = p.piece(media, 0..3000, 100, 0);
        piece.volume = 0.1;
        piece.ducking = ducked(2.0 + f64::from(i) / 4.0);
    }
    let got = p.heard();
    for (i, frame) in (0..).zip(&got[..90_000]) {
        assert!((frame[0] - 3.6 * hiss(i)).abs() < 1e-5, "sample {i}");
    }
    p.piece(media, 0..3000, 100, 0).ducking = ducked(19.0);
    assert!(matches!(p.render(), Err(Error::Failed { .. })));
}
