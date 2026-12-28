use super::ids::{SoundFileId, SoundId, SourceId};
use super::output::Ducking;
use super::time::Ticks;
use super::timeline::Speed;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ClipTrack {
    pub audio_index: u32,
    pub volume: f64,
    pub mute: bool,
    pub removed: bool,
}

impl ClipTrack {
    pub fn new(audio_index: u32) -> Self {
        Self {
            audio_index,
            volume: 1.0,
            mute: false,
            removed: false,
        }
    }
}

/// The path is relative to the project folder, or absolute for a linked file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SoundFile {
    pub id: SoundFileId,
    pub path: PathBuf,
    pub duration: Ticks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SoundMedia {
    Track { source: SourceId, audio_index: u32 },
    File { file: SoundFileId },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "length", rename_all = "snake_case")]
pub enum Repeat {
    #[default]
    No,
    ToEnd,
    /// For this long in the video.
    For(Ticks),
}

impl Repeat {
    fn is_no(&self) -> bool {
        *self == Repeat::No
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SoundPiece {
    pub id: SoundId,
    pub media: SoundMedia,
    /// In the time of the media; for a track, that of its source's picture.
    pub start: Ticks,
    pub end: Ticks,
    pub speed_percent: Speed,
    pub at: Ticks,
    pub volume: f64,
    pub mute: bool,
    pub fade_in: Ticks,
    pub fade_out: Ticks,
    #[serde(default, skip_serializing_if = "Repeat::is_no")]
    pub repeat: Repeat,
    /// Where in `start`..`end` a piece that repeats begins, when that is not `start`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub begins: Option<Ticks>,
    /// Quieter while the pieces and clips without this are heard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ducking: Option<Ducking>,
}

impl SoundPiece {
    pub fn new(id: SoundId, media: SoundMedia, start: Ticks, end: Ticks, at: Ticks) -> Self {
        Self {
            id,
            media,
            start,
            end,
            speed_percent: Speed::NORMAL,
            at,
            volume: 1.0,
            mute: false,
            fade_in: Ticks::ZERO,
            fade_out: Ticks::ZERO,
            repeat: Repeat::No,
            begins: None,
            ducking: None,
        }
    }

    pub fn own_length(&self) -> Option<Ticks> {
        match self.repeat {
            Repeat::No => Some(self.length()),
            Repeat::ToEnd => None,
            Repeat::For(length) => Some(length),
        }
    }

    pub fn length_in(&self, video: Ticks) -> Ticks {
        let to_end = (video - self.at).max(Ticks::ZERO);
        self.own_length().unwrap_or(to_end)
    }

    pub fn begins_at(&self) -> Ticks {
        let inside = self.begins.filter(|_| self.repeat != Repeat::No);
        inside.unwrap_or(self.start)
    }

    /// The moment of the media that is heard, or would be, this long in the video after the first.
    pub fn moment_after(&self, length: Ticks) -> Ticks {
        let percent = i128::from(self.speed_percent.percent());
        let media = (i128::from(length.0) * percent * 2 + 100).div_euclid(200);
        let into = i128::from((self.begins_at() - self.start).0) + media;
        let into = match self.repeat {
            Repeat::No => into,
            _ => into.rem_euclid(i128::from((self.end - self.start).0)),
        };
        self.start + Ticks(into as i64)
    }

    pub fn is_ducked(&self) -> bool {
        self.ducking.is_some_and(|d| d.enabled)
    }

    /// Of one round in the video, for a piece that repeats.
    pub fn length(&self) -> Ticks {
        let percent = i128::from(self.speed_percent.percent());
        let twice = i128::from((self.end - self.start).0) * 200;
        Ticks((twice + percent).div_euclid(2 * percent) as i64)
    }

    pub(super) fn shorter_length(&self) -> Ticks {
        self.speed_percent.shorter_length(self.end - self.start)
    }
}
