use super::media::*;
use es_model::AudioTrack;
use es_model::studio::*;
use es_studio::{Frame, TimeMap};
use std::f64::consts::TAU;

fn want(at: fn(i64) -> f32, first: i64, samples: i64) -> Vec<Frame> {
    (first..first + samples)
        .map(|i| if i < 0 { [0.0; 2] } else { [at(i); 2] })
        .collect()
}

pub fn onset(sound: &[Frame], at: f64) -> Option<f64> {
    let middle = (at * SR) as usize;
    (middle - 2880..middle + 2880).step_by(12).find_map(|j| {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, f) in sound[j - 48..j + 48].iter().enumerate() {
            let w = TAU * i as f64 / 48.0;
            re += f64::from(f[0]) * w.cos();
            im += f64::from(f[0]) * w.sin();
        }
        (f64::hypot(re, im) * 2.0 / 96.0 > 0.15).then_some(j as f64 / SR)
    })
}

#[test]
fn clicks_stay_within_15_ms_of_the_picture_at_every_speed_and_across_cuts() {
    let mut p = Project::of(sound(clicks, 60));
    for (from, to, percent) in [
        (513, 8250, 50),
        (10_137, 20_411, 100),
        (22_250, 45_013, 400),
        (3300, 9700, 100),
        (46_020, 59_990, 50),
    ] {
        p.clip(0, from..to, percent);
    }
    let got = p.heard();
    let (mut found, mut lost) = (0, 0);
    for (clip, sound) in p.doc.clips.iter().zip(TimeMap::new(&p.doc).sounds()) {
        let speed = f64::from(clip.speed_percent.percent()) / 100.0;
        let (start, end) = (clip.span.start.to_seconds(), clip.span.end.to_seconds());
        for second in (start + 0.05).ceil() as i64..(end - 0.3) as i64 + 1 {
            let at = sound.first_sample as f64 / SR + (second as f64 - start) / speed;
            match onset(&got, at) {
                Some(heard) => {
                    let off = (heard - at) * 1000.0;
                    assert!(off.abs() < 15.0, "{off} ms at {at} s, {speed}x");
                    found += 1;
                }
                // At 4x a short burst can fall between two windows.
                None => {
                    assert_eq!(speed, 4.0, "no click at {at}");
                    lost += 1;
                }
            }
        }
    }
    assert!(found > 50 && lost <= 3, "{found} {lost}");

    let plain = TimeMap::new(&p.doc).sounds().nth(1).unwrap();
    let inside = 240..plain.samples - 240;
    let from = plain.first_sample;
    let source = want(clicks, 10_137 * 48, plain.samples);
    for i in inside {
        assert_eq!(got[(from + i) as usize], source[i as usize], "sample {i}");
    }
}

#[test]
fn the_sound_is_as_long_as_the_timeline_to_the_sample() {
    let mut p = Project::of(sound(clicks, 3));
    p.source(&[]);
    p.doc.fps = FrameRate::new(30_000, 1001).unwrap();
    p.clip(0, 13..2917, 150);
    p.clip(1, 0..7001, 100);
    p.clip(0, 700..2917, 25);
    let map = TimeMap::new(&p.doc);
    let samples = (map.frames() as f64 * SR * 1001.0 / 30_000.0).round() as usize;
    assert_eq!(p.heard().len(), samples);

    wav(&p.dir.path().join("bed.wav"), &sound(noise, 2));
    p.doc.audio.music = Some(Music::new("bed.wav".into()));
    assert_eq!(p.heard().len(), samples);
}

#[test]
fn an_offset_moves_the_sound_by_exactly_that_much() {
    for ms in [250, -250, 1] {
        let mut p = Project::of(sound(voice, 6));
        p.doc.sources[0].offsets.mic = Ticks::from_millis(ms);
        p.clip(0, 0..5000, 100);
        assert!(p.heard() == want(voice, -ms * 48, 5 * 48_000), "{ms} ms");

        p.doc.audio.tracks[0].role = None;
        assert!(p.heard() == want(voice, 0, 5 * 48_000), "without a role");

        p.doc.audio.tracks[0].role = Some(AudioTrack::Mic);
        p.doc.audio.denoise = true;
        let moved = p.heard();
        p.doc.sources[0].offsets.mic = Ticks::ZERO;
        let still = p.heard();
        assert!(still != want(voice, 0, 5 * 48_000), "not cleaned");
        // The filter remembers what it heard, so an earlier start leaves small differences.
        let apart = |lag: i64| -> f32 {
            let later = (96_000 + ms * 48 + lag) as usize;
            let pairs = moved[later..].iter().zip(&still[96_000..192_000]);
            pairs.map(|(a, b)| (a[0] - b[0]).powi(2)).sum()
        };
        let lag = (-5..=5).min_by(|a, b| apart(*a).total_cmp(&apart(*b)));
        assert_eq!(lag, Some(0), "cleaned, {ms} ms");
    }
}

#[test]
fn noise_reduction_does_not_delay_the_sound() {
    let mut p = Project::of(sound(voice, 5));
    p.clip(0, 0..5000, 100);
    p.doc.audio.denoise = true;
    let got = p.heard();
    let lag = (-600..=600).max_by_key(|lag| {
        let heard = got[96_000..].iter().step_by(7).take(3000);
        let sum: f32 = (0..)
            .map(|i| voice(96_000 + i * 7 - lag))
            .zip(heard)
            .map(|(v, f)| v * f[0])
            .sum();
        (sum * 1000.0) as i64
    });
    assert!(lag.is_some_and(|lag| lag.abs() <= 3), "{lag:?} samples");
}

#[test]
fn a_stream_that_starts_late_or_early_keeps_its_place_against_the_picture() {
    for late in [700, -400] {
        let mut p = Project::of(Sound {
            late,
            ..sound(noise, 5)
        });
        p.clip(0, 0..4000, 100);
        let (got, want) = (p.heard(), want(noise, -late * 48, 4 * 48_000));
        let wrong: Vec<usize> = (0..want.len()).filter(|&i| got[i] != want[i]).collect();
        let first = &wrong[..wrong.len().min(9)];
        assert!(wrong.is_empty(), "{late} ms: {} {first:?}", wrong.len());
    }
}

#[test]
fn a_60_ms_gap_inside_a_stream_does_not_move_what_follows() {
    let mut p = Project::of(sound(noise, 6));
    let (whole, gap) = (p.dir.path().join("0.mkv"), p.dir.path().join("gap.mkv"));
    let args = [
        "-i",
        whole.to_str().unwrap(),
        "-c:v",
        "copy",
        "-c:a",
        "pcm_f32le",
        "-af",
        "asetnsamples=480,aselect='not(between(t,2,2.055))'",
    ];
    ffmpeg(&args, &gap);
    p.doc.sources[0].path = "gap.mkv".into();
    p.clip(0, 0..5000, 100);
    let got = p.heard();
    let want = want(noise, 0, 5 * 48_000);
    let after = 96_000 + 60 * 48;
    assert!(got[..96_000] == want[..96_000]);
    assert!(got[96_000..after].iter().all(|f| *f == [0.0; 2]));
    assert!(got[after..] == want[after..]);
}

#[test]
fn an_mp4_with_reordered_pictures_and_aac_sound_is_in_step() {
    let mut p = Project::of(sound(clicks, 6));
    let (whole, mp4) = (p.dir.path().join("0.mkv"), p.dir.path().join("a.mp4"));
    let codecs = ["-c:v", "libx264", "-bf", "3", "-c:a", "aac", "-b:a", "256k"];
    let args = [&["-i", whole.to_str().unwrap()], &codecs[..]].concat();
    ffmpeg(&args, &mp4);
    p.doc.sources[0].path = "a.mp4".into();
    p.clip(0, 0..5900, 100);
    let got = p.heard();
    for second in 1..5 {
        let off = onset(&got, f64::from(second)).unwrap() - f64::from(second);
        assert!(off.abs() < 0.0015, "{off} s");
    }
}
