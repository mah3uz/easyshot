use super::ids::ImageId;
use super::time::Ticks;
use super::timeline::DEFAULT_FADE;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// `x` and `y` are the centre. With `width` they are parts of the finished frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ImagePlace {
    Free { x: f64, y: f64, width: f64 },
    Fit,
    Fill,
}

impl ImagePlace {
    pub const MIN_WIDTH: f64 = 0.001;
    pub const MAX_WIDTH: f64 = 4.0;
}

/// The path is relative to the project folder, or absolute for a linked file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImagePiece {
    pub id: ImageId,
    pub path: PathBuf,
    /// As shown: after the file is turned by its own orientation.
    pub width: u32,
    pub height: u32,
    pub at: Ticks,
    pub length: Ticks,
    pub place: ImagePlace,
    pub opacity: f64,
    pub corners: f64,
    pub fade_in: Ticks,
    pub fade_out: Ticks,
}

impl ImagePiece {
    pub const LENGTH: Ticks = Ticks::from_millis(3000);

    pub fn new(
        id: ImageId,
        path: PathBuf,
        (width, height): (u32, u32),
        at: Ticks,
        frame_ratio: f64,
    ) -> Self {
        let mut piece = Self {
            id,
            path,
            width,
            height,
            at,
            length: Self::LENGTH,
            place: ImagePlace::Fit,
            opacity: 1.0,
            corners: 0.0,
            fade_in: DEFAULT_FADE,
            fade_out: DEFAULT_FADE,
        };
        let as_high_as_the_frame = piece.ratio() / frame_ratio;
        piece.place = ImagePlace::Free {
            x: 0.5,
            y: 0.5,
            width: as_high_as_the_frame.clamp(ImagePlace::MIN_WIDTH, 0.5),
        };
        piece
    }

    pub fn ratio(&self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }
}
