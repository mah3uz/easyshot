use super::files::{inodes, long, runs_in};
use super::media::*;
use super::place::onset;
use es_engine::sound::Error;
use es_model::studio::*;
use es_studio::Frame;
use std::io::{Write, stdout};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

fn half(_: i64) -> f32 {
    0.5
}

fn hiss(i: i64) -> f32 {
    0.3 * noise(i)
}

fn silent_video(seconds: i64) -> Project {
    let mut p = Project::new();
    p.add_picture(seconds);
    p.clip(0, 0..seconds * 1000, 100);
    p
}

/// Cuts a piece at `at`, in output ticks.
fn halve(p: &mut Project, at: i64) {
    let id = p.doc.next_id.mint();
    let first = &mut p.doc.audio.pieces[0];
    let percent = i64::from(first.speed_percent.percent());
    let middle = first.start + Ticks((at - first.at.0) * percent / 100);
    let second = SoundPiece {
        id,
        start: middle,
        at: Ticks(at),
        fade_in: Ticks::ZERO,
        ..first.clone()
    };
    first.end = middle;
    first.fade_out = Ticks::ZERO;
    p.doc.audio.pieces.push(second);
}

#[test]
fn a_click_in_a_piece_lands_on_its_sample_at_every_speed() {
    for percent in [50, 100, 400] {
        let mut p = silent_video(12);
        let clicking = p.file("clicks.wav", &sound(clicks, 20));
        p.piece(clicking, 1500..19_500, percent, 1010);
        let got = p.heard();
        let speed = f64::from(percent) / 100.0;
        let mut found = 0;
        for second in 2..19 {
            let at = 1.01 + (f64::from(second) - 1.5) / speed;
            if at > 11.8 {
                break;
            }
            // At 4x a short burst can fall between two windows.
            if let Some(heard) = onset(&got, at) {
                let off = (heard - at) * 1000.0;
                assert!(off.abs() < 9.1, "{off} ms at {at} s, {speed}x");
                found += 1;
            }
        }
        assert!(found >= if percent == 50 { 5 } else { 9 }, "{found}");
        if percent == 100 {
            for (i, frame) in (72_000..).zip(&got[48_480..]).skip(240) {
                assert_eq!(*frame, [clicks(i); 2], "sample {i} of the file");
            }
        }
    }
}

#[test]
fn the_halves_of_a_cut_piece_sound_as_the_whole() {
    for percent in [50, 100, 400] {
        let mut p = silent_video(5);
        let voice = p.file("voice.wav", &sound(voice, 20));
        let piece = p.piece(voice, 700..700 + 40 * i64::from(percent), percent, 500);
        piece.fade_in = Ticks::from_millis(300);
        piece.fade_out = Ticks::from_millis(900);
        let whole = p.heard();
        let doc = p.doc.clone();
        halve(&mut p, 187_200);
        assert!(p.heard() == whole, "{percent}%");
        p.doc.audio.pieces.swap(0, 1);
        assert!(p.heard() == whole, "{percent}%, the other way round");

        // Half a tick lost in the cut can end the piece a sample later.
        p.doc = doc;
        halve(&mut p, 187_201);
        for (got, whole) in p.heard().iter().zip(&whole) {
            assert!((got[0] - whole[0]).abs() < 1e-4, "{percent}%");
        }
    }
}

#[test]
fn a_change_of_volume_at_a_cut_does_not_click() {
    let mut p = silent_video(3);
    let half = p.file("half.wav", &sound(half, 4));
    p.piece(half, 1000..3000, 100, 500);
    halve(&mut p, 135_000);
    p.doc.audio.pieces[1].volume = 0.5;
    let changes: [fn(&mut EditDocument); 4] = [
        |_| {},
        |d| d.audio.pieces[0].fade_out = Ticks::from_millis(400),
        |d| d.audio.pieces[1].fade_in = Ticks::from_millis(400),
        |d| d.audio.pieces[1].mute = true,
    ];
    for change in changes {
        change(&mut p.doc);
        let got = p.heard();
        let steps = got.windows(2).map(|w| (w[1][0] - w[0][0]).abs());
        let most = steps.fold(0f32, f32::max);
        assert!(most < 0.5 / 200.0, "{most}");
    }
}

#[test]
fn fades_are_straight_lines_and_run_on_past_the_end_of_the_video() {
    let mut p = silent_video(4);
    let half = p.file("half.wav", &sound(half, 6));
    let piece = p.piece(half, 0..3000, 100, 500);
    piece.fade_in = Ticks::from_millis(1000);
    piece.fade_out = Ticks::from_millis(2000);
    piece.volume = 0.8;
    let near = |got: &[Frame], ms: usize, want: f32| {
        let got = got[ms * 48];
        assert!((got[0] - want).abs() < 1e-6, "{got:?} {want} at {ms} ms");
        assert_eq!(got[0], got[1]);
    };
    let got = p.heard();
    let lines = [(499, 0.0), (500, 0.0), (750, 0.1), (1000, 0.2), (1500, 0.4)];
    let down = [(2000, 0.3), (2500, 0.2), (3000, 0.1), (3500, 0.0)];
    for (ms, want) in lines.into_iter().chain(down) {
        near(&got, ms, want);
    }

    p.doc.audio.pieces[0].at = Ticks::from_millis(2500);
    let got = p.heard();
    assert_eq!(got.len(), 4 * 48_000);
    for (ms, want) in [(2500, 0.0), (3500, 0.4), (3750, 0.35), (3999, 0.3002)] {
        near(&got, ms, want);
    }
    p.doc.audio.pieces[0].at = Ticks::from_millis(4000);
    assert_eq!(p.render().unwrap(), None);
}

#[test]
fn a_piece_that_starts_inside_a_sound_does_not_click_and_a_file_keeps_its_first_sample() {
    let mut p = silent_video(4);
    let half = p.file("half.wav", &sound(half, 6));
    p.piece(half, 1000..2000, 100, 1000);
    p.piece(half, 0..1000, 100, 3000);
    let got = p.heard();
    assert_eq!((got[48_000], got[48_120]), ([0.0; 2], [0.25; 2]));
    assert_eq!((got[95_880], got[96_000]), ([0.25; 2], [0.0; 2]));
    assert_eq!((got[143_999], got[144_000]), ([0.0; 2], [0.5; 2]));
    assert_eq!(got[191_999], [0.5; 2], "the video ends here too");
}

#[test]
fn a_piece_is_added_to_the_sound_of_the_video_and_to_other_pieces() {
    let mut p = Project::of(sound(voice, 5));
    p.clip(0, 0..4000, 100);
    let alone = p.heard();
    let hissing = p.file("hiss.wav", &sound(hiss, 5));
    p.piece(p.track(0), 1000..3000, 50, 0);
    let (tied, track) = (alone, p.heard());
    p.piece(hissing, 0..5000, 100, 1000).volume = 0.25;
    p.piece(hissing, 2000..3000, 100, 2000);
    let got = p.heard();
    assert!(tied != track);
    for i in 0..got.len() {
        let mut want = track[i][0];
        let from = i as i64 - 48_000;
        if from >= 0 {
            want += 0.25 * hiss(from);
        }
        let inside = i as i64 - 96_000;
        if (240..48_000 - 240).contains(&inside) {
            want += hiss(96_000 + inside);
        }
        let is_edge = (0..240).contains(&inside) || (47_760..48_000).contains(&inside);
        assert!(is_edge || (got[i][0] - want).abs() < 1e-6, "sample {i}");
    }
}

#[test]
fn sound_freed_from_its_clip_sounds_the_same() {
    let mut p = Project::new();
    p.source(&[sound(voice, 6), sound(hiss, 6)]);
    p.doc.sources[0].offsets.mic = Ticks::from_millis(35);
    p.doc.audio.tracks[1].volume = 0.5;
    p.clip(0, 0..2000, 100);
    p.clip(0, 3000..5000, 100);
    let tied = p.heard();
    for index in 0..2 {
        let track = p.track(index);
        p.piece(track, 0..2000, 100, 0);
        p.piece(track, 3000..5000, 100, 2000);
        for clip in &mut p.doc.clips {
            clip.sounds.push(ClipTrack {
                removed: true,
                ..ClipTrack::new(index as u32)
            });
        }
    }
    let freed = p.heard();
    assert_eq!(freed.len(), tied.len());
    for (i, (a, b)) in freed.iter().zip(&tied).enumerate() {
        let near = if (95_760..96_240).contains(&i) {
            0.005
        } else {
            1e-6
        };
        assert!((a[0] - b[0]).abs() < near, "sample {i}: {a:?} {b:?}");
    }
}

#[test]
fn volume_mute_fades_and_place_prepare_nothing_again() {
    let mut p = Project::new();
    p.source(&[sound(voice, 4), sound(hiss, 4), sound(half, 4)]);
    p.clip(0, 0..4000, 100);
    p.doc.audio.tracks[2].mute = true;
    let file = p.file("hiss.wav", &sound(hiss, 5));
    p.file("unused.wav", &sound(hiss, 1));
    p.piece(file, 0..2000, 100, 0);
    p.render().unwrap();
    let prepared = inodes(&p, ".f32");
    assert_eq!(prepared.len(), 3, "only what is heard");

    let changes: [fn(&mut EditDocument); 9] = [
        |d| d.audio.tracks[0].volume = 0.5,
        |d| d.clips[0].sounds = vec![ClipTrack::new(1)],
        |d| d.clips[0].sounds[0].volume = 1.5,
        |d| d.audio.pieces[0].volume = 0.3,
        |d| d.audio.pieces[0].fade_in = Ticks::from_millis(200),
        |d| d.audio.pieces[0].at = Ticks::from_millis(900),
        |d| d.audio.pieces[0].mute = true,
        |d| d.audio.tracks[0].mute = true,
        |d| d.clips[0].sounds[0].removed = true,
    ];
    let mut seen = vec![p.files(".wav")];
    for (i, change) in changes.into_iter().enumerate() {
        change(&mut p.doc);
        let is_silent = p.render().unwrap().is_none();
        assert_eq!(is_silent, i == 8);
        assert_eq!(inodes(&p, ".f32"), prepared, "change {i}");
        assert!(i == 1 || !seen.contains(&p.files(".wav")), "change {i}");
        seen.push(p.files(".wav"));
    }
    p.doc.audio.tracks[0].mute = false;
    assert!(p.render().unwrap().is_some());
    assert_eq!(inodes(&p, ".f32"), prepared, "heard again");

    p.doc.audio.pieces.clear();
    p.doc.audio.files.clear();
    p.render().unwrap();
    assert_eq!(p.files(".f32").len(), 2, "a file taken out goes");
}

#[test]
fn a_video_without_sound_of_its_own_has_that_of_its_piece() {
    let mut p = silent_video(3);
    let half = p.file("half.wav", &sound(half, 6));
    assert_eq!(p.render().unwrap(), None);
    p.piece(half, 0..1000, 100, 1000);
    let got = p.heard();
    assert_eq!(got.len(), 3 * 48_000);
    let at = [24_000, 72_000, 120_000].map(|i| got[i][0]);
    assert_eq!(at, [0.0, 0.5, 0.0]);
    p.doc.audio.pieces[0].mute = true;
    assert_eq!(p.render().unwrap(), None);
}

#[test]
fn a_sound_file_starts_at_its_own_beginning_whatever_its_times_say() {
    let mut p = silent_video(5);
    wav(&p.dir.path().join("plain.wav"), &sound(clicks, 5));
    let plain = p.dir.path().join("plain.wav");
    let plain = ["-i", plain.to_str().unwrap()];
    let shifted = ["-c:a", "pcm_f32le", "-output_ts_offset", "7"];
    ffmpeg(
        &[&plain[..], &shifted].concat(),
        &p.dir.path().join("late.mkv"),
    );
    ffmpeg(
        &[&plain[..], &["-q:a", "0"]].concat(),
        &p.dir.path().join("a.mp3"),
    );
    for name in ["late.mkv", "a.mp3"] {
        let file = p.add_file(name, 5);
        p.doc.audio.pieces.clear();
        p.piece(file, 0..4900, 100, 0);
        let got = p.heard();
        for second in [1.0, 4.0] {
            let off = onset(&got, second).unwrap() - second;
            assert!(off.abs() < 0.0015, "{name}: {off} s");
        }
    }
}

#[test]
fn a_file_that_is_gone_or_has_no_sound_is_named() {
    let mut p = silent_video(2);
    let gone = p.add_file("gone.wav", 5);
    p.piece(gone, 0..1000, 100, 0);
    assert!(matches!(p.render(), Err(Error::Missing(path)) if path.ends_with("gone.wav")));
    p.doc.audio.pieces.clear();
    assert!(p.render().unwrap().is_none(), "nobody hears it");
    let mute = p.add_file("0.mkv", 2);
    p.piece(mute, 0..1000, 100, 0);
    assert!(matches!(p.render(), Err(Error::NoSound(path)) if path.ends_with("0.mkv")));
    assert_eq!(p.files("").len(), 1, "only the lock: {:?}", p.files(""));
}

#[test]
fn music_gives_way_to_a_piece() {
    let mut p = silent_video(9);
    wav(&p.dir.path().join("bed.wav"), &sound(|i| 0.2 * noise(i), 3));
    p.doc.audio.music = Some(Music::new("bed.wav".into()));
    let voice_file = p.file("voice.wav", &sound(voice, 5));
    p.piece(voice_file, 0..5000, 100, 3000);
    let got = p.heard();
    let bed = |seconds: std::ops::Range<usize>| {
        let range = seconds.start * 48_000..seconds.end * 48_000;
        let spoken = |i: usize| i.checked_sub(144_000).map_or(0.0, |i| voice(i as i64));
        let only = range.map(|i| [got[i][0] - spoken(i), 0.0]);
        level(&only.collect::<Vec<Frame>>())
    };
    let (alone, under) = (bed(1..3), bed(4..7));
    assert!(alone > 0.02 && under < alone * 0.7, "{under} under {alone}");
}

#[test]
fn cancel_while_pieces_are_mixed_leaves_no_partial_file() {
    let mut p = Project::new();
    long(&mut p);
    let track = p.track(0);
    for i in 0..10 {
        p.piece(track, i * 1000..1_700_000, 70 + 10 * i as u32, i * 5000);
    }
    let cancel = AtomicBool::new(false);
    let mut asked = None;
    let ended = p.render_with(
        &mut |done| {
            if done > 0.5 && asked.is_none() {
                asked = Some(Instant::now());
                cancel.store(true, Ordering::Relaxed);
            }
        },
        &cancel,
    );
    assert!(matches!(ended, Err(Error::Cancelled)), "{ended:?}");
    assert!(asked.unwrap().elapsed().as_secs_f64() < 1.0);
    assert_eq!(p.files(".part"), [""; 0]);
    assert_eq!((p.files(".wav").len(), p.files(".f32").len()), (0, 1));
    assert!(!runs_in(&p.work()));
}

#[test]
#[ignore = "a timing to read, run in release"]
fn ten_minutes_with_ten_pieces() {
    for minutes in [10, 60] {
        let mut p = Project::new();
        p.source(&[sound(voice, 60), sound(hiss, 60)]);
        let input = p.dir.path().join("0.mkv");
        let again = (minutes - 1).to_string();
        let args = ["-stream_loop", &again, "-i", input.to_str().unwrap()];
        let codecs = ["-map", "0", "-c:v", "copy", "-c:a", "aac"];
        ffmpeg(
            &[&args[..], &codecs].concat(),
            &p.dir.path().join("long.mkv"),
        );
        p.doc.sources[0].path = "long.mkv".into();
        p.doc.sources[0].duration = Ticks::from_millis(minutes * 60_000);
        for minute in 0..minutes {
            let percent = if minute % 4 == 0 { 150 } else { 100 };
            p.clip(0, minute * 60_000..(minute + 1) * 60_000, percent);
        }
        let effect = p.file("effect.wav", &sound(hiss, 60));
        for i in 0..10 {
            let percent = if i % 2 == 0 { 100 } else { 150 };
            let media = if i < 5 { p.track(0) } else { effect };
            p.piece(media, 0..60_000, percent, i * minutes * 5000);
        }
        for denoise in [false, true] {
            p.doc.audio.denoise = denoise;
            for what in ["first", "a volume changed"] {
                let began = Instant::now();
                p.render().unwrap();
                let took = began.elapsed();
                let status = std::fs::read_to_string("/proc/self/status").unwrap();
                let most = status.lines().find(|l| l.starts_with("VmHWM")).unwrap();
                let line = format!("{minutes} min, denoise {denoise}, {what}: {took:?}, {most}");
                let _ = writeln!(stdout(), "{line}");
                p.doc.audio.pieces[0].volume *= 0.9;
            }
        }
    }
}
