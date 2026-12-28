use super::ids::{SoundFileId, SoundId, SourceId};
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
        }
    }

    pub fn length(&self) -> Ticks {
        let percent = i128::from(self.speed_percent.percent());
        let twice = i128::from((self.end - self.start).0) * 200;
        Ticks((twice + percent).div_euclid(2 * percent) as i64)
    }

    pub(super) fn shorter_length(&self) -> Ticks {
        self.speed_percent.shorter_length(self.end - self.start)
    }
}
