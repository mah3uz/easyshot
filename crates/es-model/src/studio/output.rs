use super::ids::{SoundFileId, SourceId};
use super::sound::{SoundFile, SoundPiece};
use super::time::FrameRate;
use crate::recording::AudioTrack;
use crate::shape::FontFamily;
use es_geom::Rgba;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SoundTrack {
    pub source: SourceId,
    pub audio_index: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<AudioTrack>,
    pub volume: f64,
    pub mute: bool,
}

impl SoundTrack {
    pub const MAX_VOLUME: f64 = 2.0;

    pub fn new(source: SourceId, audio_index: u32, role: Option<AudioTrack>) -> Self {
        Self {
            source,
            audio_index,
            role,
            volume: 1.0,
            mute: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Ducking {
    pub enabled: bool,
    pub ratio: f64,
    pub threshold: f64,
}

impl Default for Ducking {
    fn default() -> Self {
        Self {
            enabled: true,
            ratio: 8.0,
            threshold: 0.05,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Music {
    pub path: PathBuf,
    pub volume: f64,
    pub ducking: Ducking,
}

impl Music {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            volume: 0.3,
            ducking: Ducking::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Loudness {
    pub enabled: bool,
    pub target_lufs: f64,
}

impl Default for Loudness {
    fn default() -> Self {
        Self {
            enabled: false,
            target_lufs: -16.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Audio {
    pub tracks: Vec<SoundTrack>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub music: Option<Music>,
    pub denoise: bool,
    pub mono: bool,
    pub loudness: Loudness,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<SoundFile>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<SoundPiece>,
}

impl Audio {
    pub fn track(&self, source: SourceId, audio_index: u32) -> Option<&SoundTrack> {
        let mut tracks = self.tracks.iter();
        tracks.find(|t| t.source == source && t.audio_index == audio_index)
    }

    pub fn file(&self, id: SoundFileId) -> Option<&SoundFile> {
        self.files.iter().find(|f| f.id == id)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Captions {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub style: CaptionStyle,
    pub word_list: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CaptionPosition {
    Top,
    Middle,
    #[default]
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct CaptionStyle {
    pub font_family: FontFamily,
    pub size: f64,
    pub color: Rgba,
    pub background: Rgba,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spoken_word_color: Option<Rgba>,
    pub position: CaptionPosition,
    pub max_chars: u32,
    pub max_lines: u32,
}

impl CaptionStyle {
    pub fn subtitle() -> Self {
        Self {
            font_family: FontFamily::Pro,
            size: 0.045,
            color: Rgba::new(1.0, 1.0, 1.0, 1.0),
            background: Rgba::new(0.0, 0.0, 0.0, 0.7),
            spoken_word_color: None,
            position: CaptionPosition::Bottom,
            max_chars: 42,
            max_lines: 2,
        }
    }

    pub fn highlight() -> Self {
        Self {
            size: 0.065,
            background: Rgba::new(0.0, 0.0, 0.0, 0.0),
            spoken_word_color: Some(Rgba::new(1.0, 0.82, 0.18, 1.0)),
            max_chars: 20,
            max_lines: 1,
            ..Self::subtitle()
        }
    }
}

impl Default for CaptionStyle {
    fn default() -> Self {
        Self::subtitle()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    Mp4,
    WebmAv1,
    WebmVp9,
    Gif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum ExportSize {
    #[serde(rename = "720p")]
    P720,
    #[default]
    #[serde(rename = "1080p")]
    P1080,
    #[serde(rename = "4k")]
    P2160,
}

impl ExportSize {
    pub fn short_side(self) -> u32 {
        match self {
            ExportSize::P720 => 720,
            ExportSize::P1080 => 1080,
            ExportSize::P2160 => 2160,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportQuality {
    Small,
    #[default]
    Balanced,
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct ExportSettings {
    pub format: ExportFormat,
    pub size: ExportSize,
    pub fps: FrameRate,
    pub quality: ExportQuality,
    pub chapters: bool,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            format: ExportFormat::Mp4,
            size: ExportSize::P1080,
            fps: FrameRate::FPS_30,
            quality: ExportQuality::Balanced,
            chapters: true,
        }
    }
}
