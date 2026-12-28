use super::curve::{Curve, SEAM};
use super::graph::samples_in;
use super::prepared::{Input, Reader};
use super::rounds::Rounds;
use super::{BLOCK, Result};
use es_model::studio::{Ducking, SoundMedia, SourceId, SpedAudio, Ticks};
use es_studio::{Frame, FreeSound, Heard, SoundSource, TiedSound, TimelineSound};
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

type Files = HashMap<SoundMedia, Arc<File>>;

pub(super) fn duckings(plan: &[Heard]) -> Vec<Ducking> {
    let mut all = Vec::new();
    for heard in plan {
        if let Heard::Free(FreeSound {
            ducking: Some(ducking),
            ..
        }) = heard
            && !all.contains(ducking)
        {
            all.push(*ducking);
        }
    }
    all
}

pub(super) struct Mix {
    clips: TimelineSound,
    tracks: Tracks,
    files: Files,
    waiting: Vec<Chain>,
    playing: Vec<Voice>,
    duckings: Vec<Ducking>,
    at: i64,
    end: i64,
    scratch: Vec<Frame>,
}

impl Mix {
    pub fn new(plan: Vec<Heard>, work: &Path, inputs: &[Input]) -> Result<Mix> {
        let mut files = Files::new();
        let sounds = inputs.iter().flat_map(|input| &input.sounds);
        for sound in sounds.filter(|s| s.is_heard) {
            files.insert(sound.media, Arc::new(File::open(work.join(&sound.name))?));
        }
        let duckings = duckings(&plan);
        let (mut tied, mut free) = (Vec::new(), Vec::new());
        for heard in plan {
            match heard {
                Heard::Tied(sound) => tied.push(sound),
                Heard::Free(sound) => free.push(sound),
            }
        }
        let end = tied.iter().map(|t| t.sound.samples).sum();
        let clips = tied.iter().map(|t| {
            let audio = match t.tracks.is_empty() {
                true => SpedAudio::Mute,
                false => SpedAudio::KeepPitch,
            };
            (t.sound, audio)
        });
        let mut waiting = chains(free);
        waiting.reverse();
        Ok(Mix {
            clips: TimelineSound::new(clips),
            tracks: Tracks::new(tied, &files),
            files,
            waiting,
            playing: Vec::new(),
            duckings,
            at: 0,
            end,
            scratch: vec![[0.0; 2]; BLOCK],
        })
    }

    /// The first of `out` gets what is not ducked, and each other what has one of the duckings.
    pub fn read(&mut self, out: &mut [Vec<Frame>]) -> io::Result<usize> {
        let [main, ducked @ ..] = out else {
            return Ok(0);
        };
        let length = main.len().min(BLOCK);
        let n = self.clips.read(&mut self.tracks, &mut main[..length])?;
        for bus in ducked {
            bus[..n].fill([0.0; 2]);
        }
        let end = self.at + n as i64;
        while let Some(chain) = self.waiting.pop_if(|c| c.first < end) {
            let file = chain.pieces.first().and_then(|p| self.files.get(&p.media));
            let file = file.ok_or(io::ErrorKind::NotFound)?.clone();
            let ducking = chain.pieces.first().and_then(|p| p.ducking);
            let bus = ducking.and_then(|d| self.duckings.iter().position(|o| *o == d));
            let bus = bus.map_or(0, |i| i + 1);
            let voice = Voice::new(&chain, file, bus, self.end)?;
            self.playing.extend(voice);
        }
        for voice in &mut self.playing {
            voice.add(
                &mut out[voice.bus][(voice.at - self.at) as usize..n],
                &mut self.scratch,
            )?;
        }
        self.playing.retain(|voice| voice.at < voice.end);
        self.at = end;
        Ok(n)
    }
}

struct Tracks {
    clips: Vec<TiedSound>,
    readers: HashMap<SoundMedia, Reader>,
    heard: Vec<(SoundMedia, Curve)>,
    scratch: Vec<Frame>,
}

impl Tracks {
    fn new(clips: Vec<TiedSound>, files: &Files) -> Tracks {
        let readers = files.iter().map(|(m, f)| (*m, Reader::new(f.clone())));
        Tracks {
            readers: readers.collect(),
            clips,
            heard: Vec::new(),
            scratch: Vec::new(),
        }
    }
}

impl SoundSource for Tracks {
    fn enter(&mut self, clips: Range<usize>) {
        let clips = &self.clips[clips];
        let mut indexes: Vec<u32> = Vec::new();
        for track in clips.iter().flat_map(|c| &c.tracks) {
            if !indexes.contains(&track.audio_index) {
                indexes.push(track.audio_index);
            }
        }
        let heard = indexes.into_iter().filter_map(|audio_index| {
            let source = clips.first()?.sound.span.source;
            let levels = clips.iter().map(|clip| {
                let track = clip.tracks.iter().find(|t| t.audio_index == audio_index);
                (
                    samples_in(clip.sound.span.start),
                    track.map_or(0.0, |t| t.gain),
                )
            });
            let media = SoundMedia::Track {
                source,
                audio_index,
            };
            Some((media, Curve::steps(levels)))
        });
        self.heard = heard.collect();
    }

    fn read(&mut self, _: SourceId, first: i64, out: &mut [Frame]) -> io::Result<usize> {
        out.fill([0.0; 2]);
        self.scratch.resize(out.len(), [0.0; 2]);
        let mut longest = 0;
        for (media, curve) in &self.heard {
            if let Some(reader) = self.readers.get_mut(media) {
                let n = reader.read(first, &mut self.scratch)?;
                curve.add(first, &self.scratch[..n], out);
                longest = longest.max(n);
            }
        }
        Ok(longest)
    }
}

/// Pieces that play on from each other are one sound, so a cut changes nothing.
struct Chain {
    first: i64,
    pieces: Vec<FreeSound>,
}

fn chains(pieces: Vec<FreeSound>) -> Vec<Chain> {
    let mut chains: Vec<Chain> = Vec::new();
    for piece in pieces {
        match chains.iter_mut().find(|c| {
            let last = c.pieces.last();
            last.is_some_and(|last| last.is_continued_by(&piece))
        }) {
            Some(chain) => chain.pieces.push(piece),
            None => chains.push(Chain {
                first: piece.first_sample,
                pieces: vec![piece],
            }),
        }
    }
    chains
}

fn loudness(pieces: &[FreeSound], video_end: i64) -> Curve {
    let mut points = Vec::new();
    let mut before = 0.0;
    for (i, piece) in pieces.iter().enumerate() {
        let (from, whole, gain) = (piece.first_sample, piece.whole_samples, piece.gain);
        let is_file_start =
            matches!(piece.media, SoundMedia::File { .. }) && piece.begins == Ticks::ZERO;
        if i == 0 && piece.fade_in == 0 && (from == 0 || is_file_start) {
            before = gain;
        }
        let is_open_end = i + 1 < pieces.len() || from + whole >= video_end;
        let shortest = |is_smooth: bool| if is_smooth { 0 } else { SEAM };
        let rise = piece.fade_in.max(shortest(before == gain));
        let fall = piece.fade_out.max(shortest(is_open_end));
        let fall = fall.min(whole - rise.min(SEAM));
        let rise = rise.min(whole - fall);
        points.push((from, before));
        if before > 0.0 && rise > SEAM {
            points.push((from + SEAM, gain * SEAM as f64 / rise as f64));
        }
        points.extend([(from + rise, gain), (from + whole - fall, gain)]);
        before = if fall > 0 { 0.0 } else { gain };
        points.push((from + whole, before));
    }
    Curve::through(points)
}

struct Voice {
    at: i64,
    end: i64,
    bus: usize,
    sound: TimelineSound<()>,
    rounds: Rounds,
    curve: Curve,
}

impl Voice {
    fn new(
        chain: &Chain,
        file: Arc<File>,
        bus: usize,
        video_end: i64,
    ) -> io::Result<Option<Voice>> {
        let (Some(first), Some(last)) = (chain.pieces.first(), chain.pieces.last()) else {
            return Ok(None);
        };
        let samples = last.first_sample + last.samples - chain.first;
        let rounds = Rounds::new(Reader::new(file), first)?;
        Ok(Some(Voice {
            at: chain.first,
            end: chain.first + samples,
            sound: TimelineSound::single((), rounds.first..last.end, first.speed, samples),
            bus,
            rounds,
            curve: loudness(&chain.pieces, video_end),
        }))
    }

    fn add(&mut self, out: &mut [Frame], scratch: &mut [Frame]) -> io::Result<()> {
        let n = self
            .sound
            .read(&mut self.rounds, &mut scratch[..out.len()])?;
        self.curve.add(self.at, &scratch[..n], out);
        self.at += n as i64;
        Ok(())
    }
}
