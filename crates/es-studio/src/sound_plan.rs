use crate::time_map::{ClipSound, SAMPLE_RATE, TimeMap};
use es_model::studio::{
    Clip, EditDocument, SoundId, SoundMedia, SoundPiece, SpedAudio, Speed, Ticks,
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
    let whole_samples = map.sample_of(end_of(doc, piece)) - first_sample;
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
    })
}

/// Rounding when a piece is freed, cut or follows the picture can move its end by this.
pub(crate) const NEAR: i64 = 8;

fn end_of(doc: &EditDocument, piece: &SoundPiece) -> Ticks {
    let end = piece.at + piece.length();
    let goes_on = |next: &&SoundPiece| {
        (next.media, next.start, next.speed_percent)
            == (piece.media, piece.end, piece.speed_percent)
            && (next.at - end).0.abs() <= NEAR
    };
    let next = doc.audio.pieces.iter().filter(goes_on).map(|next| next.at);
    let next = next.min_by_key(|at| (*at - end).0.abs());
    let frame = doc.fps.frame_start(doc.fps.nearest_frame(end));
    let frame = Some(frame).filter(|frame| (*frame - end).0.abs() <= NEAR);
    next.or(frame).unwrap_or(end)
}

fn samples_in(length: Ticks) -> i64 {
    let (n, d) = (length.0 * i64::from(SAMPLE_RATE), Ticks::PER_SECOND);
    (2 * n + d).div_euclid(2 * d)
}
