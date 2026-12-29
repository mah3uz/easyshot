use super::ids::{AnnotationId, ClipId, MarkerId, MaskId, SceneId, SourceId, TitleId, ZoomId};
use super::look::Layout;
use super::sound::ClipTrack;
use super::time::{FrameRate, Ticks};
use crate::AudioTrack;
use crate::shape::{AnnoShape, TextProps};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MIN_CLIP: Ticks = Ticks::from_millis(120);
pub(super) const DEFAULT_FADE: Ticks = Ticks::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Recorded,
    Imported,
}

/// Positive plays the stream later than the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Offsets {
    pub mic: Ticks,
    pub system: Ticks,
    pub camera: Ticks,
}

impl Offsets {
    pub const LIMIT: Ticks = Ticks::from_millis(2000);

    pub fn of(&self, role: Option<AudioTrack>) -> Ticks {
        match role {
            Some(AudioTrack::Mic) => self.mic,
            Some(AudioTrack::System) => self.system,
            None => Ticks::ZERO,
        }
    }
}

/// Paths are relative to the project folder, or absolute for a linked file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Source {
    pub id: SourceId,
    pub kind: SourceKind,
    pub path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_path: Option<PathBuf>,
    pub duration: Ticks,
    /// As shown: after the file is turned by `rotation`.
    pub width: u32,
    pub height: u32,
    /// Degrees clockwise to turn a stored frame: 0, 90, 180 or 270.
    #[serde(default, skip_serializing_if = "upright")]
    #[schemars(extend("enum" = [0, 90, 180, 270]))]
    pub rotation: u16,
    pub fps: FrameRate,
    #[serde(default)]
    pub offsets: Offsets,
}

fn upright(rotation: &u16) -> bool {
    *rotation == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceTime {
    pub source: SourceId,
    pub at: Ticks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceSpan {
    pub source: SourceId,
    pub start: Ticks,
    pub end: Ticks,
}

impl SourceSpan {
    pub fn length(self) -> Ticks {
        self.end - self.start
    }

    pub fn contains(self, t: SourceTime) -> bool {
        t.source == self.source && self.start <= t.at && t.at < self.end
    }
}

/// `start` and `end` may sit in different sources, so only the clips say which comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EditRange {
    pub start: SourceTime,
    pub end: SourceTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UnitRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl UnitRect {
    pub const FULL: UnitRect = UnitRect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
#[error("a speed is a whole percentage from 25 to 800")]
pub struct InvalidSpeed;

/// Whole percent, so output times stay exact fractions.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "u32", into = "u32")]
#[schemars(extend("minimum" = 25, "maximum" = 800))]
pub struct Speed(u32);

impl Speed {
    pub const NORMAL: Speed = Speed(100);
    pub const PRESETS: [Speed; 7] = [
        Speed(25),
        Speed(50),
        Speed(100),
        Speed(150),
        Speed(200),
        Speed(400),
        Speed(800),
    ];

    pub fn from_percent(percent: u32) -> Result<Speed, InvalidSpeed> {
        if (25..=800).contains(&percent) {
            Ok(Speed(percent))
        } else {
            Err(InvalidSpeed)
        }
    }

    pub fn percent(self) -> u32 {
        self.0
    }

    pub(super) fn shorter_length(self, length: Ticks) -> Ticks {
        let percent = i128::from(self.0).max(100);
        Ticks((i128::from(length.0) * 100).div_euclid(percent) as i64)
    }
}

impl TryFrom<u32> for Speed {
    type Error = InvalidSpeed;
    fn try_from(percent: u32) -> Result<Self, InvalidSpeed> {
        Speed::from_percent(percent)
    }
}

impl From<Speed> for u32 {
    fn from(s: Speed) -> u32 {
        s.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SpedAudio {
    #[default]
    KeepPitch,
    Mute,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Clip {
    pub id: ClipId,
    pub span: SourceSpan,
    pub speed_percent: Speed,
    pub sped_audio: SpedAudio,
    pub hide_cursor: bool,
    /// Only the sound tracks that are not played as they are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<ClipTrack>,
}

impl Clip {
    pub fn new(id: ClipId, span: SourceSpan) -> Self {
        Self {
            id,
            span,
            speed_percent: Speed::NORMAL,
            sped_audio: SpedAudio::KeepPitch,
            hide_cursor: false,
            sounds: Vec::new(),
        }
    }

    /// Its length in the source or in the video, whichever is less: `MIN_CLIP` holds for both.
    pub fn shorter_length(&self) -> Ticks {
        self.speed_percent.shorter_length(self.span.length())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ZoomSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Zoom {
    pub enabled: bool,
    pub speed: ZoomSpeed,
    pub cues: Vec<ZoomCue>,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            enabled: true,
            speed: ZoomSpeed::Normal,
            cues: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CueOrigin {
    Auto,
    Manual,
}

/// `Pointer` keeps the pointer centred; `Smart` moves only when it leaves the middle.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ZoomFocus {
    Pointer,
    #[default]
    Smart,
    Pinned {
        x: f64,
        y: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ZoomEase {
    #[default]
    Spring,
    Linear,
    Instant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ZoomCue {
    pub id: ZoomId,
    pub span: SourceSpan,
    pub origin: CueOrigin,
    pub locked: bool,
    pub scale: f64,
    pub focus: ZoomFocus,
    pub ease: ZoomEase,
}

impl ZoomCue {
    pub const DEFAULT_SCALE: f64 = 1.8;
    pub const MAX_SCALE: f64 = 4.0;

    pub fn new(id: ZoomId, span: SourceSpan, origin: CueOrigin) -> Self {
        Self {
            id,
            span,
            origin,
            locked: false,
            scale: Self::DEFAULT_SCALE,
            focus: ZoomFocus::default(),
            ease: ZoomEase::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MaskEffect {
    Blur { amount: f64 },
    Pixelate { block: f64 },
    Highlight { dim: f64 },
}

impl MaskEffect {
    pub const BLUR: MaskEffect = MaskEffect::Blur { amount: 0.55 };
    pub const PIXELATE: MaskEffect = MaskEffect::Pixelate {
        block: 16.0 / 1080.0,
    };
    pub const HIGHLIGHT: MaskEffect = MaskEffect::Highlight { dim: 0.6 };
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Mask {
    pub id: MaskId,
    pub span: SourceSpan,
    pub rect: UnitRect,
    pub effect: MaskEffect,
}

/// The shape's page space is the source picture in pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Annotation {
    pub id: AnnotationId,
    pub span: SourceSpan,
    pub shape: AnnoShape,
    pub fade_in: Ticks,
    pub fade_out: Ticks,
}

impl Annotation {
    pub const DEFAULT_LENGTH: Ticks = Ticks::from_millis(3000);

    pub fn new(id: AnnotationId, span: SourceSpan, shape: AnnoShape) -> Self {
        Self {
            id,
            span,
            shape,
            fade_in: DEFAULT_FADE,
            fade_out: DEFAULT_FADE,
        }
    }
}

/// Text sizes are pixels in a frame whose shorter side is 1080.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TitleCard {
    pub id: TitleId,
    pub span: SourceSpan,
    pub text: TextProps,
    pub fade_in: Ticks,
    pub fade_out: Ticks,
}

impl TitleCard {
    pub fn new(id: TitleId, span: SourceSpan, text: TextProps) -> Self {
        Self {
            id,
            span,
            text,
            fade_in: DEFAULT_FADE,
            fade_out: DEFAULT_FADE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Transition {
    Cut,
    Fade,
    #[default]
    Spring,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Scene {
    pub id: SceneId,
    pub span: SourceSpan,
    pub layout: Layout,
    pub transition: Transition,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Marker {
    pub id: MarkerId,
    pub time: SourceTime,
    pub name: String,
}
