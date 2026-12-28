use crate::time_map::{ClipSound, SAMPLE_RATE, TimeMap};
use es_model::studio::{
    Audio, Clip, Ducking, EditDocument, IdCounter, MIN_CLIP, Music, Repeat, SoundFile, SoundFileId,
    SoundId, SoundMedia, SoundPiece, SpedAudio, Speed, Ticks,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    Tied(TiedSound),
    Free(FreeSound),
}

/// A silent clip has no tracks. It is listed all the same, so that the clips fill the video.
#[derive(Debug, Clone, PartialEq)]
pub struct TiedSound {
    pub sound: ClipSound,
    pub tracks: Vec<TrackGain>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackGain {
    pub audio_index: u32,
    pub gain: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreeSound {
    pub piece: SoundId,
    pub media: SoundMedia,
    pub start: Ticks,
    pub end: Ticks,
    pub speed: Speed,
    pub first_sample: i64,
    pub samples: i64,
    /// More than `samples` when the video ends first; the fade out ends here.
    pub whole_samples: i64,
    pub gain: f64,
    pub fade_in: i64,
    pub fade_out: i64,
    /// `start`..`end` is played again and again for all of `whole_samples`.
    pub repeats: bool,
    /// `start`, but for a part that repeats and begins inside a round.
    pub begins: Ticks,
    /// The moment of the media that would be heard next, after `whole_samples`.
    pub then: Ticks,
    /// `end` is that of the media, whose real length can differ a little from the known one.
    pub plays_out: bool,
    pub ducking: Option<Ducking>,
}

impl FreeSound {
    /// Two halves of a cut sound are heard as one.
    pub fn is_continued_by(&self, next: &FreeSound) -> bool {
        let part = |f: &FreeSound| Part {
            media: f.media,
            round: f.repeats.then_some((f.start, f.end)),
            speed: f.speed,
        };
        let end = self.first_sample + self.whole_samples;
        end == next.first_sample
            && self.ducking == next.ducking
            && part(self).goes_on(self.then, &part(next), next.begins)
    }
}

#[derive(PartialEq)]
struct Part {
    media: SoundMedia,
    round: Option<(Ticks, Ticks)>,
    speed: Speed,
}

impl Part {
    fn of(piece: &SoundPiece) -> Part {
        Part {
            media: piece.media,
            round: (piece.repeat != Repeat::No).then_some((piece.start, piece.end)),
            speed: piece.speed_percent,
        }
    }

    fn goes_on(&self, then: Ticks, next: &Part, begins: Ticks) -> bool {
        let apart = (then - begins).0;
        let is_same = match self.round {
            None => apart == 0,
            Some((start, end)) => {
                let round = (end - start).0;
                let apart = apart.rem_euclid(round);
                let near = NEAR * i64::from(self.speed.percent().max(100)) / 100;
                apart.min(round - apart) <= near
            }
        };
        is_same && self == next
    }
}

/// The document must have passed its own `check`.
pub fn sound_plan(doc: &EditDocument) -> Vec<Heard> {
    let map = TimeMap::new(doc);
    let tied = map.sounds().zip(&doc.clips).map(|(sound, clip)| {
        let tracks = tracks_of(doc, clip);
        Heard::Tied(TiedSound { sound, tracks })
    });
    let mut pieces: Vec<&SoundPiece> = doc.audio.pieces.iter().collect();
    pieces.sort_by_key(|p| (p.at, p.id));
    let free = pieces.into_iter().filter_map(|p| free(doc, &map, p));
    tied.chain(free.map(Heard::Free)).collect()
}

fn tracks_of(doc: &EditDocument, clip: &Clip) -> Vec<TrackGain> {
    if clip.sped_audio == SpedAudio::Mute {
        return Vec::new();
    }
    let tracks = doc.audio.tracks.iter();
    let tracks = tracks.filter(|t| t.source == clip.span.source && !t.mute);
    let gains = tracks.map(|t| {
        let own = clip.sounds.iter().find(|s| s.audio_index == t.audio_index);
        let volume = match own {
            Some(own) if own.mute || own.removed => 0.0,
            Some(own) => own.volume,
            None => 1.0,
        };
        TrackGain {
            audio_index: t.audio_index,
            gain: t.volume * volume,
        }
    });
    gains.filter(|t| t.gain > 0.0).collect()
}

fn free(doc: &EditDocument, map: &TimeMap, piece: &SoundPiece) -> Option<FreeSound> {
    let fader = match piece.media {
        SoundMedia::File { .. } => 1.0,
        SoundMedia::Track {
            source,
            audio_index,
        } => {
            let track = doc.audio.track(source, audio_index)?;
            if track.mute { 0.0 } else { track.volume }
        }
    };
    let gain = if piece.mute {
        0.0
    } else {
        piece.volume * fader
    };
    let first_sample = map.sample_of(piece.at);
    let whole_samples = map.sample_of(end_of(doc, map, piece)) - first_sample;
    let samples = whole_samples.min(map.samples() - first_sample);
    let fade_in = samples_in(piece.fade_in).min(whole_samples);
    (gain > 0.0 && samples > 0).then(|| FreeSound {
        piece: piece.id,
        media: piece.media,
        start: piece.start,
        end: piece.end,
        speed: piece.speed_percent,
        first_sample,
        samples,
        whole_samples,
        gain,
        fade_in,
        fade_out: samples_in(piece.fade_out).min(whole_samples - fade_in),
        repeats: piece.repeat != Repeat::No,
        begins: piece.begins_at(),
        then: match piece.repeat {
            Repeat::No => piece.end,
            _ => piece.moment_after(piece.length_in(map.length())),
        },
        plays_out: match piece.media {
            SoundMedia::File { file } => {
                let file = doc.audio.file(file);
                file.is_some_and(|f| f.duration == piece.end)
            }
            SoundMedia::Track { .. } => false,
        },
        ducking: piece.ducking.filter(|_| piece.is_ducked()),
    })
}

/// Rounding when a piece is freed, cut or follows the picture can move its end by this.
pub(crate) const NEAR: i64 = 8;

fn end_of(doc: &EditDocument, map: &TimeMap, piece: &SoundPiece) -> Ticks {
    let end = piece.at + piece.length_in(map.length());
    let then = match piece.repeat {
        Repeat::No => piece.end,
        // Its end is that of the video, to the sample.
        Repeat::ToEnd => return end,
        Repeat::For(length) => piece.moment_after(length),
    };
    let goes_on = |next: &&SoundPiece| {
        (next.at - end).0.abs() <= NEAR
            && Part::of(piece).goes_on(then, &Part::of(next), next.begins_at())
    };
    let next = doc.audio.pieces.iter().filter(goes_on).map(|next| next.at);
    let next = next.min_by_key(|at| (*at - end).0.abs());
    let frame = doc.fps.frame_start(doc.fps.nearest_frame(end));
    let frame = Some(frame).filter(|frame| (*frame - end).0.abs() <= NEAR);
    next.or(frame).unwrap_or(end)
}

pub fn length_in_video(doc: &EditDocument, piece: &SoundPiece) -> Ticks {
    piece.length_in(TimeMap::new(doc).length())
}

pub const MUSIC_FADE_OUT: Ticks = Ticks::from_millis(2000);

/// `length` is that of the music's file; none when a piece cannot be as short or as long.
pub fn music_as_piece(
    music: &Music,
    length: Ticks,
    ids: &mut IdCounter,
) -> Option<(SoundFile, SoundPiece)> {
    if !(MIN_CLIP..=Ticks::MAX).contains(&length) {
        return None;
    }
    let file = SoundFile {
        id: ids.mint(),
        path: music.path.clone(),
        duration: length,
    };
    let media = SoundMedia::File { file: file.id };
    let piece = SoundPiece {
        volume: music.volume,
        fade_out: MUSIC_FADE_OUT,
        repeat: Repeat::ToEnd,
        ducking: Some(music.ducking),
        ..SoundPiece::new(ids.mint(), media, Ticks::ZERO, length, Ticks::ZERO)
    };
    Some((file, piece))
}

/// A piece that repeats the whole file repeats all of it at its new length too.
pub fn set_duration(audio: &mut Audio, id: SoundFileId, duration: Ticks) {
    let Some(file) = audio.files.iter_mut().find(|f| f.id == id) else {
        return;
    };
    let old = std::mem::replace(&mut file.duration, duration);
    let media = SoundMedia::File { file: id };
    let whole = (media, Ticks::ZERO, old);
    let pieces = audio.pieces.iter_mut();
    let pieces = pieces.filter(|p| (p.media, p.start, p.end) == whole && p.repeat != Repeat::No);
    for piece in pieces {
        piece.end = duration;
        let begins = piece.begins.map(|at| Ticks(at.0 % duration.0.max(1)));
        piece.begins = begins.filter(|at| *at != Ticks::ZERO);
    }
}

fn samples_in(length: Ticks) -> i64 {
    let (n, d) = (length.0 * i64::from(SAMPLE_RATE), Ticks::PER_SECOND);
    (2 * n + d).div_euclid(2 * d)
}
