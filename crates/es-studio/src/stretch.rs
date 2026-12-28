use crate::{ClipSound, SAMPLE_RATE};
use es_model::studio::{SourceId, SpedAudio, Speed, Ticks};
use std::f32::consts::TAU;
use std::io;
use std::ops::Range;

pub type Frame = [f32; 2];

const WINDOW: usize = 2048;
const HOP: usize = WINDOW / 2;
/// Reaches a whole period of a voice as low as 85 Hz.
const SEARCH: i64 = 288;
const COARSE: usize = 4;
/// Below normal speed a sound's first copy is early by about this much per `1 / speed - 1`: 14 ms.
const EARLY: i64 = 14 * SAMPLE_RATE as i64 / 1000;
const FADE: i64 = 240;

pub trait SoundSource<M = SourceId> {
    /// `first` and the count returned are 48 kHz frames; fewer than `out.len()` means the source ended.
    fn read(&mut self, media: M, first: i64, out: &mut [Frame]) -> io::Result<usize>;

    /// What is read next is for these clips of those given to `new`; they play on from each other.
    fn enter(&mut self, _clips: Range<usize>) {}
}

/// Clips that play on from each other sound as one, so an unedited split changes nothing.
#[derive(Debug, Clone)]
struct Run<M> {
    media: M,
    clips: Range<usize>,
    start: Ticks,
    end: Ticks,
    speed: Speed,
    audio: SpedAudio,
    samples: i64,
}

impl<M> Run<M> {
    fn first_sample(&self) -> i64 {
        (16 * self.start.0 + 15).div_euclid(30)
    }
}

impl Run<SourceId> {
    fn continued_by(&self, sound: &ClipSound, audio: SpedAudio) -> bool {
        (self.media, self.end, self.speed, self.audio)
            == (sound.span.source, sound.span.start, sound.speed, audio)
    }
}

pub struct TimelineSound<M = SourceId> {
    runs: Vec<Run<M>>,
    run: usize,
    done: i64,
    grains: Grains,
    chunk: Vec<Frame>,
    taken: usize,
}

impl TimelineSound {
    pub fn new(clips: impl IntoIterator<Item = (ClipSound, SpedAudio)>) -> TimelineSound {
        let mut runs: Vec<Run<SourceId>> = Vec::new();
        for (i, (sound, audio)) in clips.into_iter().enumerate() {
            match runs.last_mut() {
                Some(run) if run.continued_by(&sound, audio) => {
                    run.end = sound.span.end;
                    run.samples += sound.samples;
                    run.clips.end = i + 1;
                }
                _ => runs.push(Run {
                    media: sound.span.source,
                    clips: i..i + 1,
                    start: sound.span.start,
                    end: sound.span.end,
                    speed: sound.speed,
                    audio,
                    samples: sound.samples,
                }),
            }
        }
        TimelineSound::of(runs)
    }
}

impl<M: Copy> TimelineSound<M> {
    /// One stretch of a sound by itself, with no fades.
    pub fn single(media: M, span: Range<Ticks>, speed: Speed, samples: i64) -> TimelineSound<M> {
        TimelineSound::of(vec![Run {
            media,
            clips: 0..1,
            start: span.start,
            end: span.end,
            speed,
            audio: SpedAudio::KeepPitch,
            samples,
        }])
    }

    fn of(runs: Vec<Run<M>>) -> TimelineSound<M> {
        TimelineSound {
            runs,
            run: 0,
            done: 0,
            grains: Grains::new(),
            chunk: Vec::with_capacity(HOP),
            taken: 0,
        }
    }

    pub fn read(
        &mut self,
        source: &mut impl SoundSource<M>,
        out: &mut [Frame],
    ) -> io::Result<usize> {
        let mut written = 0;
        while written < out.len() {
            if self.taken == self.chunk.len() && !self.next_chunk(source)? {
                break;
            }
            let n = (out.len() - written).min(self.chunk.len() - self.taken);
            out[written..written + n].copy_from_slice(&self.chunk[self.taken..self.taken + n]);
            self.taken += n;
            written += n;
        }
        Ok(written)
    }

    fn next_chunk(&mut self, source: &mut impl SoundSource<M>) -> io::Result<bool> {
        let Some(run) = self.runs.get(self.run) else {
            return Ok(false);
        };
        if self.done == 0 {
            source.enter(run.clips.clone());
        }
        let n = (run.samples - self.done).min(HOP as i64) as usize;
        self.chunk.clear();
        self.chunk.resize(n, [0.0; 2]);
        self.taken = 0;
        match run.audio {
            SpedAudio::Mute => {}
            SpedAudio::KeepPitch if run.speed == Speed::NORMAL => {
                let first = run.first_sample() + self.done;
                read_padded(source, run.media, first, &mut self.chunk)?;
            }
            SpedAudio::KeepPitch => {
                self.grains
                    .hop(source, run, self.done / HOP as i64, &mut self.chunk)?;
            }
        }
        fade(
            &mut self.chunk,
            self.done,
            run.samples,
            self.run > 0,
            self.run + 1 < self.runs.len(),
        );
        self.done += n as i64;
        if self.done >= run.samples {
            self.run += 1;
            self.done = 0;
        }
        Ok(true)
    }
}

fn fade(chunk: &mut [Frame], offset: i64, samples: i64, rise: bool, fall: bool) {
    let length = FADE.min(samples / 2);
    for (i, frame) in (offset..).zip(chunk) {
        for (on, from_edge) in [(rise, i), (fall, samples - 1 - i)] {
            if on && from_edge < length {
                let gain = from_edge as f32 / FADE as f32;
                *frame = [frame[0] * gain, frame[1] * gain];
            }
        }
    }
}

fn read_padded<M>(
    source: &mut impl SoundSource<M>,
    media: M,
    first: i64,
    out: &mut [Frame],
) -> io::Result<()> {
    out.fill([0.0; 2]);
    let before = (-first).clamp(0, out.len() as i64) as usize;
    let rest = &mut out[before..];
    if !rest.is_empty() {
        let got = source.read(media, first.max(0), rest)?.min(rest.len());
        rest[got..].fill([0.0; 2]);
    }
    Ok(())
}

struct Grains {
    hann: Vec<f32>,
    area: Vec<Frame>,
    mid: Vec<f32>,
    want: Vec<f32>,
    tail: Vec<Frame>,
}

impl Grains {
    fn new() -> Grains {
        Grains {
            hann: (0..WINDOW)
                .map(|i| 0.5 - 0.5 * (TAU * i as f32 / WINDOW as f32).cos())
                .collect(),
            area: vec![[0.0; 2]; WINDOW + 2 * SEARCH as usize],
            mid: Vec::new(),
            want: Vec::new(),
            tail: vec![[0.0; 2]; HOP],
        }
    }

    // Each hop continues the one before, so they must come in order.
    fn hop<M: Copy>(
        &mut self,
        source: &mut impl SoundSource<M>,
        run: &Run<M>,
        k: i64,
        out: &mut [Frame],
    ) -> io::Result<()> {
        if k == 0 {
            self.want.clear();
            let first = self.grain(source, run, 0)?;
            self.keep_tail(first);
        }
        let next = self.grain(source, run, k + 1)?;
        for (i, frame) in out.iter_mut().enumerate() {
            let (new, gain) = (self.area[next + i], self.hann[i]);
            *frame = [0, 1].map(|c| self.tail[i][c] + gain * new[c]);
        }
        self.keep_tail(next);
        Ok(())
    }

    fn keep_tail(&mut self, at: usize) {
        for (i, frame) in self.tail.iter_mut().enumerate() {
            let gain = self.hann[HOP + i];
            *frame = self.area[at + HOP + i].map(|x| gain * x);
        }
    }

    fn grain<M: Copy>(
        &mut self,
        source: &mut impl SoundSource<M>,
        run: &Run<M>,
        k: i64,
    ) -> io::Result<usize> {
        let percent = i64::from(run.speed.percent());
        // Worked out from the start each time, so that no error adds up.
        let along = k * HOP as i64 * percent - EARLY * (100 - percent).max(0);
        let at = run.first_sample() + (along + 50).div_euclid(100) - HOP as i64;
        read_padded(source, run.media, at - SEARCH, &mut self.area)?;
        let shift = if self.want.is_empty() {
            SEARCH as usize
        } else {
            self.mid.clear();
            self.mid.extend(self.area.iter().map(mid));
            best_match(&self.want, &self.mid)
        };
        let next = at - SEARCH + shift as i64 + HOP as i64;
        let mut ahead = [[0.0; 2]; WINDOW];
        read_padded(source, run.media, next, &mut ahead)?;
        self.want.clear();
        self.want.extend(ahead.iter().map(mid));
        Ok(shift)
    }
}

fn mid(frame: &Frame) -> f32 {
    (frame[0] + frame[1]) * 0.5
}

// A tie, as in silence, stays in the middle: on the ideal place.
fn best_match(want: &[f32], mid: &[f32]) -> usize {
    let score = |at: usize| -> f32 {
        let pairs = want.iter().zip(&mid[at..at + WINDOW]).step_by(COARSE);
        pairs.map(|(a, b)| a * b).sum()
    };
    let last = 2 * SEARCH as usize;
    let mut best = (SEARCH as usize, score(SEARCH as usize));
    let mut consider = |at: usize| {
        let s = score(at);
        if s > best.1 {
            best = (at, s);
        }
        best.0
    };
    let coarse = (0..=last).step_by(COARSE).map(&mut consider).last();
    let near = coarse.unwrap_or(SEARCH as usize);
    (near.saturating_sub(COARSE - 1)..=(near + COARSE - 1).min(last))
        .map(consider)
        .last()
        .unwrap_or(near)
}
