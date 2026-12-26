use super::time::Ticks;
use crate::background::{
    Alignment, BackgroundColor, BackgroundGradient, BackgroundStyle, ShadowStyle, UnitPoint,
};
use es_geom::Rgba;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VideoAspect {
    #[default]
    Auto,
    SixteenNine,
    NineSixteen,
    Square,
    FourFive,
    FourThree,
}

impl VideoAspect {
    pub fn value(self) -> Option<f64> {
        match self {
            VideoAspect::Auto => None,
            VideoAspect::SixteenNine => Some(16.0 / 9.0),
            VideoAspect::NineSixteen => Some(9.0 / 16.0),
            VideoAspect::Square => Some(1.0),
            VideoAspect::FourFive => Some(4.0 / 5.0),
            VideoAspect::FourThree => Some(4.0 / 3.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VideoFit {
    #[default]
    Fit,
    Fill,
    FollowPointer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct VideoStyle {
    pub background: BackgroundStyle,
    pub padding: f64,
    pub corner_radius: f64,
    pub shadow: f64,
    pub shadow_style: ShadowStyle,
    pub inset: f64,
    pub aspect: VideoAspect,
    pub fit: VideoFit,
    pub motion_blur: f64,
    pub cursor: CursorStyle,
    pub keys: KeysStyle,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watermark: Option<Watermark>,
}

impl Default for VideoStyle {
    fn default() -> Self {
        let channel = |v: u8| f64::from(v) / 255.0;
        let color = |r, g, b| BackgroundColor::custom(channel(r), channel(g), channel(b));
        Self {
            background: BackgroundStyle::Gradient(BackgroundGradient {
                id: "violet".into(),
                title: "Violet".into(),
                colors: vec![color(0x87, 0x28, 0xE2), color(0x51, 0x05, 0xE0)],
                start: UnitPoint { x: 0.0, y: 0.0 },
                end: UnitPoint { x: 1.0, y: 1.0 },
            }),
            padding: 0.07,
            corner_radius: 12.0 / 1080.0,
            shadow: 0.36,
            shadow_style: ShadowStyle::Soft,
            inset: 0.0,
            aspect: VideoAspect::Auto,
            fit: VideoFit::Fit,
            motion_blur: 1.0,
            cursor: CursorStyle::default(),
            keys: KeysStyle::default(),
            watermark: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Smoothing {
    Slow,
    Smooth,
    #[default]
    Mellow,
    Fast,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct CursorStyle {
    pub show: bool,
    pub scale: f64,
    pub smoothing: Smoothing,
    pub hide_idle: bool,
    pub idle_delay: Ticks,
    pub idle_fade_out: Ticks,
    pub idle_fade_in: Ticks,
    pub hide_typing: bool,
    pub click_scale: f64,
    pub click_time: Ticks,
    pub ripple: Ripple,
    pub motion_blur: f64,
}

impl Default for CursorStyle {
    fn default() -> Self {
        Self {
            show: true,
            scale: 1.0,
            smoothing: Smoothing::Mellow,
            hide_idle: false,
            idle_delay: Ticks::from_millis(2000),
            idle_fade_out: Ticks::from_millis(400),
            idle_fade_in: Ticks::from_millis(250),
            hide_typing: false,
            click_scale: 0.8,
            click_time: Ticks::from_millis(130),
            ripple: Ripple::default(),
            motion_blur: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Ripple {
    pub enabled: bool,
    pub color: Rgba,
    pub duration: Ticks,
    pub strength: f64,
    pub scale: f64,
}

impl Default for Ripple {
    fn default() -> Self {
        Self {
            enabled: false,
            color: Rgba::new(71.0 / 255.0, 133.0 / 255.0, 1.0, 1.0),
            duration: Ticks::from_millis(600),
            strength: 0.7,
            scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct KeysStyle {
    pub show: bool,
    pub placement: Alignment,
    pub scale: f64,
    pub linger: Ticks,
    pub fade: Ticks,
}

impl Default for KeysStyle {
    fn default() -> Self {
        Self {
            show: false,
            placement: Alignment::Bottom,
            scale: 1.0,
            linger: Ticks::from_millis(800),
            fade: Ticks::from_millis(150),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

impl From<Corner> for Alignment {
    fn from(c: Corner) -> Alignment {
        match c {
            Corner::TopLeft => Alignment::TopLeading,
            Corner::TopRight => Alignment::TopTrailing,
            Corner::BottomLeft => Alignment::BottomLeading,
            Corner::BottomRight => Alignment::BottomTrailing,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Watermark {
    pub image: PathBuf,
    pub corner: Corner,
    pub size: f64,
    pub opacity: f64,
}

impl Watermark {
    pub fn new(image: PathBuf) -> Self {
        Self {
            image,
            corner: Corner::BottomRight,
            size: 0.15,
            opacity: 0.8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Screen,
    Camera,
    #[default]
    Pip,
    SideBySide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CameraShape {
    #[default]
    Circle,
    Rounded,
    Square,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct CameraStyle {
    pub default_layout: Layout,
    pub shape: CameraShape,
    pub corner: Corner,
    pub size: f64,
    pub mirror: bool,
    pub zoom_scale: f64,
}

impl Default for CameraStyle {
    fn default() -> Self {
        Self {
            default_layout: Layout::Pip,
            shape: CameraShape::Circle,
            corner: Corner::BottomRight,
            size: 0.22,
            mirror: false,
            zoom_scale: 0.7,
        }
    }
}
