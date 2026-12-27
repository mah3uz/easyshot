use crate::random::{add, empty, rates};
use es_model::studio::*;
use es_studio::{Frame, SoundSource, TimeMap, TimelineSound};
use std::f64::consts::TAU;
use std::io::{self, Write};
use std::time::Instant;

const SR: f64 = 48_000.0;

struct Made<F> {
    len: i64,
    at: F,
}

impl<F: Fn(i64) -> Frame> SoundSource for Made<F> {
    fn read(&mut self, _: SourceId, first: i64, out: &mut [Frame]) -> io::Result<usize> {
        let n = (self.len - first).clamp(0, out.len() as i64) as usize;
        for (i, frame) in (first..).zip(&mut out[..n]) {
            *frame = (self.at)(i);
        }
        Ok(n)
    }
}

fn endless<F: Fn(i64) -> Frame>(at: F) -> Made<F> {
    Made { len: i64::MAX, at }
}

fn noise(i: i64) -> f32 {
    let mut x = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    ((x >> 40) as f32 / (1u64 << 23) as f32) - 1.0
}

fn clicks(i: i64) -> Frame {
    let into = i % 48_000;
    let mut x = 0.01 * noise(i);
    if i >= 48_000 && into < 2880 {
        x += 0.3 * (TAU * 1000.0 * into as f64 / SR).cos() as f32;
    }
    [x, x]
}

fn document(clips: &[(std::ops::Range<i64>, u32)], fps: FrameRate) -> EditDocument {
    let mut doc = empty(fps);
    for (ms, percent) in clips {
        add(&mut doc, 0, ms.clone(), *percent);
    }
    doc
}

fn sound_of(doc: &EditDocument) -> TimelineSound {
    let audio = doc.clips.iter().map(|c| c.sped_audio);
    TimelineSound::new(TimeMap::new(doc).sounds().zip(audio))
}

fn render(doc: &EditDocument, source: &mut impl SoundSource, block: usize) -> Vec<Frame> {
    let mut sound = sound_of(doc);
    let mut all = Vec::new();
    let mut out = vec![[0.0; 2]; block];
    loop {
        let n = sound.read(source, &mut out).expect("made sound");
        if n == 0 {
            return all;
        }
        all.extend_from_slice(&out[..n]);
    }
}

fn one(ms: std::ops::Range<i64>, percent: u32) -> EditDocument {
    document(&[(ms, percent)], FrameRate::FPS_60)
}

fn bits(sound: &[Frame]) -> Vec<[u32; 2]> {
    sound.iter().map(|f| f.map(f32::to_bits)).collect()
}

#[test]
fn the_length_is_the_timelines_to_the_sample() {
    let clips = [
        (13..1717, 100),
        (2000..2999, 25),
        (4000..9001, 150),
        (100..3333, 800),
        (5000..5211, 50),
    ];
    for fps in rates() {
        let doc = document(&clips, fps);
        let frames = TimeMap::new(&doc).frames();
        let want = (frames as f64 * SR * f64::from(fps.den()) / f64::from(fps.num())).round();
        let got = render(&doc, &mut endless(clicks), 4096).len();
        assert_eq!(got, want as usize, "{fps:?}");
    }
}

#[test]
fn normal_speed_copies_the_samples_and_a_short_source_ends_in_silence() {
    let doc = one(1000..3000, 100);
    let mut source = Made {
        len: 120_000,
        at: |i| [noise(i), noise(-i)],
    };
    let got = render(&doc, &mut source, 700);
    assert_eq!(got.len(), 96_000);
    let want: Vec<Frame> = (48_000..144_000)
        .map(|i| match i < 120_000 {
            true => [noise(i), noise(-i)],
            false => [0.0; 2],
        })
        .collect();
    assert_eq!(bits(&got), bits(&want));
}

#[test]
fn a_muted_clip_is_silent() {
    let mut doc = document(&[(0..1000, 200), (3000..4000, 100)], FrameRate::FPS_60);
    doc.clips[0].sped_audio = SpedAudio::Mute;
    let got = render(&doc, &mut endless(|_| [0.5; 2]), 4096);
    assert!(got[..24_000].iter().all(|f| *f == [0.0; 2]));
    assert_eq!(got[30_000], [0.5; 2]);
}

#[test]
fn neither_the_block_size_nor_a_second_run_changes_a_bit() {
    let doc = document(
        &[(0..2000, 50), (5000..6000, 100), (8000..12_000, 400)],
        FrameRate::FPS_60,
    );
    let mut source = endless(|i| [noise(i), noise(i + 7)]);
    let whole = bits(&render(&doc, &mut source, 1 << 20));
    for block in [1, 977, 1024, 4096] {
        assert!(bits(&render(&doc, &mut source, block)) == whole, "{block}");
    }
}

#[test]
fn an_unedited_split_sounds_as_the_whole_clip_and_a_cut_is_faded() {
    for percent in [50, 100, 200] {
        let mut source = endless(|i| [noise(i), noise(i + 3)]);
        let whole = render(&one(0..4000, percent), &mut source, 4096);
        let split = document(
            &[(0..1500, percent), (1500..4000, percent)],
            FrameRate::FPS_60,
        );
        let split = render(&split, &mut source, 4096);
        assert!(bits(&split) == bits(&whole), "{percent}");
    }
    let cut = document(&[(0..1000, 100), (2000..3000, 100)], FrameRate::FPS_60);
    let got = render(&cut, &mut endless(|_| [0.5; 2]), 4096);
    assert_eq!((got[47_999], got[48_000]), ([0.0; 2], [0.0; 2]));
    assert_eq!((got[47_879], got[48_120]), ([0.25; 2], [0.25; 2]));
    assert_eq!((got[0], got[95_999]), ([0.5; 2], [0.5; 2]));
}

fn five_minutes() -> EditDocument {
    let mut clips = Vec::new();
    let mut from = 0;
    for round in 1..=6 {
        let jitter = 137 * round / 10;
        for (percent, seconds) in [(25, 3), (50, 5), (100, 8), (150, 12), (200, 16), (400, 16)] {
            let start = from + jitter;
            clips.push((start..start + seconds * 1000, percent));
            from += seconds * 1000 + 2300;
        }
    }
    document(&clips, FrameRate::FPS_60)
}

fn onset(sound: &[Frame], at: f64) -> Option<f64> {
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
fn clicks_stay_within_9_ms_of_their_place_over_five_minutes() {
    let doc = five_minutes();
    let got = render(&doc, &mut endless(clicks), 4096);
    assert!((got.len() as f64 / SR - 300.0).abs() < 1.0);
    let (mut found, mut lost) = (0, 0);
    let mut worst = std::collections::BTreeMap::<u32, (f64, f64)>::new();
    for (clip, sound) in doc.clips.iter().zip(TimeMap::new(&doc).sounds()) {
        let speed = f64::from(clip.speed_percent.percent()) / 100.0;
        let start = clip.span.start.0 as f64 / Ticks::PER_SECOND as f64;
        let end = clip.span.end.0 as f64 / Ticks::PER_SECOND as f64;
        for second in start.ceil() as i64..end as i64 {
            let second = second as f64;
            let at = sound.first_sample as f64 / SR + (second - start) / speed;
            if second < 1.0 || second - start < 0.05 || end - second < 0.3 {
                continue;
            }
            match onset(&got, at) {
                Some(heard) => {
                    let off = (heard - at) * 1000.0;
                    let range = worst.entry(clip.speed_percent.percent()).or_default();
                    *range = (range.0.min(off), range.1.max(off));
                    found += 1;
                }
                // At 4x a window is taken only every 85 ms of source, so a short burst can fall between two.
                None => {
                    assert_eq!(clip.speed_percent.percent(), 400, "no click at {at}");
                    lost += 1;
                }
            }
        }
    }
    let _ = writeln!(io::stdout(), "{found} found, {lost} lost, ms: {worst:?}");
    assert!(found > 200 && lost * 20 <= found, "{found} {lost}");
    assert!(
        worst.values().all(|r| r.0 >= -9.01 && r.1 <= 9.01),
        "{worst:?}"
    );
}

fn off_harmonic(sound: &[Frame], f0: f64) -> f64 {
    let n = 9600;
    let (mut total, mut got) = (0.0, 0.0);
    for window in sound[24_000..].chunks_exact(n).take(10) {
        total += window.iter().map(|f| f64::from(f[0]).powi(2)).sum::<f64>();
        for h in 1..=3 {
            let step = TAU * f0 * f64::from(h) / SR;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, f) in window.iter().enumerate() {
                re += f64::from(f[0]) * (step * i as f64).cos();
                im += f64::from(f[0]) * (step * i as f64).sin();
            }
            got += 2.0 * (re * re + im * im) / n as f64;
        }
    }
    10.0 * (1.0 - got / total).max(1e-6).log10()
}

#[test]
fn a_low_voice_like_tone_stays_clean() {
    for f0 in [85.0, 110.0, 220.0] {
        let tone = |i: i64| {
            let h = |h: f64| (TAU * f0 * h * i as f64 / SR).sin() / h;
            [0.2 * (h(1.0) + h(2.0) + h(3.0)) as f32; 2]
        };
        for percent in [25, 50, 150, 200, 400, 800] {
            let got = render(&one(0..24_000, percent), &mut endless(tone), 4096);
            let off = off_harmonic(&got, f0);
            assert!(off < -30.0, "{f0} Hz at {percent}%: {off} dB");
        }
    }
}

#[test]
fn right_stays_5_ms_behind_left() {
    let mut source = endless(|i| [noise(i), noise(i - 240)]);
    for percent in [50, 150, 400] {
        let got = render(&one(1000..9000, percent), &mut source, 4096);
        for window in got[4800..].as_chunks::<4800>().0 {
            let lag = (0..=576).max_by_key(|lag| {
                let pairs = window[..4200].iter().zip(&window[*lag..]);
                (pairs.map(|(l, r)| l[0] * r[1]).sum::<f32>() * 1000.0) as i64
            });
            assert_eq!(lag, Some(240), "{percent}%");
        }
    }
}

#[test]
#[ignore = "a timing to read, run in release"]
fn stretch_speed() {
    let doc = five_minutes();
    let mut source = endless(|i| [noise(i), noise(i + 7)]);
    let began = Instant::now();
    let samples = render(&doc, &mut source, 4096).len();
    let seconds = samples as f64 / SR;
    let _ = writeln!(
        io::stdout(),
        "{seconds:.1} s of sound in {:?}",
        began.elapsed()
    );
}
