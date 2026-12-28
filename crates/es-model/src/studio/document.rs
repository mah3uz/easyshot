use super::ids::{IdCounter, SourceId};
use super::image::ImagePiece;
use super::look::{CameraStyle, VideoStyle};
use super::output::{Audio, Captions, ExportSettings};
use super::time::{FrameRate, Ticks};
use super::timeline::{
    Annotation, Clip, EditRange, Marker, Mask, Scene, Source, SourceTime, TitleCard, UnitRect, Zoom,
};
use crate::format::{Envelope, FormatKind};
use schemars::{JsonSchema, Schema, schema_for};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "i64", into = "i64")]
#[schemars(extend("const" = Ticks::PER_SECOND))]
pub struct Timebase;

impl TryFrom<i64> for Timebase {
    type Error = String;
    fn try_from(n: i64) -> Result<Self, String> {
        if n == Ticks::PER_SECOND {
            Ok(Timebase)
        } else {
            Err(format!("the timebase is {}, not {n}", Ticks::PER_SECOND))
        }
    }
}

impl From<Timebase> for i64 {
    fn from(_: Timebase) -> i64 {
        Ticks::PER_SECOND
    }
}

/// Look, mask, camera and caption sizes are fractions of the frame's shorter side.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct EditDocument {
    pub rev: u64,
    pub next_id: IdCounter,
    pub timebase: Timebase,
    pub fps: FrameRate,
    pub sources: Vec<Source>,
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub zoom: Zoom,
    #[serde(default)]
    pub masks: Vec<Mask>,
    #[serde(default)]
    pub annotations: Vec<Annotation>,
    #[serde(default)]
    pub title_cards: Vec<TitleCard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<UnitRect>,
    #[serde(default)]
    pub style: VideoStyle,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub camera: CameraStyle,
    #[serde(default)]
    pub audio: Audio,
    #[serde(default)]
    pub captions: Captions,
    /// A later one lies over an earlier one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImagePiece>,
    #[serde(default)]
    pub markers: Vec<Marker>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_frame: Option<SourceTime>,
    #[serde(default)]
    pub export: ExportSettings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<EditRange>,
}

impl EditDocument {
    pub fn source(&self, id: SourceId) -> Option<&Source> {
        self.sources.iter().find(|s| s.id == id)
    }

    /// Version 3 knows no images and would drop them; without any it is still the whole document.
    pub fn format_version(&self) -> u32 {
        if self.images.is_empty() {
            3
        } else {
            FormatKind::Edit.version()
        }
    }

    pub fn json_schema() -> Schema {
        schema_for!(Envelope<EditDocument>)
    }
}
