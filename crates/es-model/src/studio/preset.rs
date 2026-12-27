use super::document::EditDocument;
use super::look::{CameraStyle, VideoStyle};
use super::output::ExportSettings;
use super::timeline::ZoomSpeed;
use crate::background::BackgroundStyle;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

/// What of the zoom is not a cue.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct ZoomFeel {
    pub enabled: bool,
    pub speed: ZoomSpeed,
}

impl Default for ZoomFeel {
    fn default() -> Self {
        Self {
            enabled: true,
            speed: ZoomSpeed::Normal,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Look {
    pub style: VideoStyle,
    pub zoom: ZoomFeel,
    pub camera: CameraStyle,
}

impl Look {
    /// A preset belongs to no project, so the document's relative pictures are joined to `dir`.
    pub fn of(document: &EditDocument, dir: &Path) -> Look {
        let mut style = document.style.clone();
        if let BackgroundStyle::Wallpaper { path } = &mut style.background {
            *path = dir.join(&path);
        }
        if let Some(watermark) = &mut style.watermark {
            watermark.image = dir.join(&watermark.image);
        }
        Look {
            style,
            zoom: ZoomFeel {
                enabled: document.zoom.enabled,
                speed: document.zoom.speed,
            },
            camera: document.camera.clone(),
        }
    }

    pub fn apply(&self, document: &mut EditDocument) {
        document.style = self.style.clone();
        document.zoom.enabled = self.zoom.enabled;
        document.zoom.speed = self.zoom.speed;
        document.camera = self.camera.clone();
    }

    /// Every number is in the range a document allows.
    pub fn is_sound(&self) -> bool {
        let mut document = EditDocument::default();
        self.apply(&mut document);
        document.check().is_ok()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresetContent {
    Look(Box<Look>),
    Export(ExportSettings),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioPreset {
    pub id: Uuid,
    pub name: String,
    #[serde(flatten)]
    pub content: PresetContent,
}

impl StudioPreset {
    /// Today's default document look. Its name is the catalogue's, so it holds none.
    pub fn built_in() -> StudioPreset {
        StudioPreset {
            id: Uuid::nil(),
            name: String::new(),
            content: PresetContent::Look(Box::default()),
        }
    }
}

impl Default for StudioPreset {
    fn default() -> Self {
        Self::built_in()
    }
}

/// The preset whose look a new recording gets; none is the built-in one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioDefault {
    pub preset: Option<Uuid>,
}
