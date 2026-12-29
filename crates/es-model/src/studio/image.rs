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

    pub fn first([x, y]: [f64; 2], ratio: f64, frame_ratio: f64) -> Self {
        let as_high_as_the_frame = ratio / frame_ratio;
        let width = as_high_as_the_frame.clamp(Self::MIN_WIDTH, 0.5);
        Self::Free { x, y, width }
    }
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
    pub const FADE: Ticks = DEFAULT_FADE;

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
            fade_in: Self::FADE,
            fade_out: Self::FADE,
        };
        piece.place = ImagePlace::first([0.5, 0.5], piece.ratio(), frame_ratio);
        piece
    }

    pub fn ratio(&self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }
}
