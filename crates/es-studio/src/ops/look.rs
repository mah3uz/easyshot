use super::edit::{Edit, Result, fail};
use super::wire::{Given, Hex, List, Nullable, OrNull, Rect, Secs, Wire};
use es_geom::Rgba;
use es_model::UnitPoint;
use es_model::studio::*;
use es_model::{Alignment, BackgroundColor, BackgroundGradient, BackgroundStyle, ShadowStyle};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

changes! {
    UnitPointChange of UnitPoint {
        x: f64 = "Given::<f64>",
        y: f64 = "Given::<f64>",
    }

    GradientChange of BackgroundGradient {
        id: String = "Given::<String>",
        title: String = "Given::<String>",
        colors: Vec<BackgroundColor> = "Given::<List<Hex>>",
        start: UnitPointChange = "Given::<UnitPointChange>",
        end: UnitPointChange = "Given::<UnitPointChange>",
    }

    StyleSet of VideoStyle {
        background: BackgroundStyle = "Given::<Background>",
        padding: f64 = "Given::<f64>",
        corner_radius: f64 = "Given::<f64>",
        shadow: f64 = "Given::<f64>",
        shadow_style: ShadowStyle = "Given::<ShadowStyle>",
        inset: f64 = "Given::<f64>",
        aspect: VideoAspect = "Given::<VideoAspect>",
        fit: VideoFit = "Given::<VideoFit>",
        motion_blur: f64 = "Given::<f64>",
    }

    RippleChange of Ripple {
        enabled: bool = "Given::<bool>",
        color: Rgba = "Given::<Hex>",
        duration: Ticks = "Given::<Secs>",
        strength: f64 = "Given::<f64>",
        scale: f64 = "Given::<f64>",
    }

    CursorSet of CursorStyle {
        show: bool = "Given::<bool>",
        scale: f64 = "Given::<f64>",
        smoothing: Smoothing = "Given::<Smoothing>",
        hide_idle: bool = "Given::<bool>",
        idle_delay: Ticks = "Given::<Secs>",
        idle_fade_out: Ticks = "Given::<Secs>",
        idle_fade_in: Ticks = "Given::<Secs>",
        hide_typing: bool = "Given::<bool>",
        click_scale: f64 = "Given::<f64>",
        click_time: Ticks = "Given::<Secs>",
        ripple: RippleChange = "Given::<RippleChange>",
        motion_blur: f64 = "Given::<f64>",
    }

    KeysSet of KeysStyle {
        show: bool = "Given::<bool>",
        placement: Alignment = "Given::<Alignment>",
        scale: f64 = "Given::<f64>",
        linger: Ticks = "Given::<Secs>",
        fade: Ticks = "Given::<Secs>",
    }

    CameraSet of CameraStyle {
        default_layout: Layout = "Given::<Layout>",
        shape: CameraShape = "Given::<CameraShape>",
        corner: Corner = "Given::<Corner>",
        size: f64 = "Given::<f64>",
        mirror: bool = "Given::<bool>",
        zoom_scale: f64 = "Given::<f64>",
    }
}

from_default! {
    GradientChange => BackgroundGradient,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Background {
    None,
    Solid(Hex),
    Gradient(GradientChange),
    Wallpaper { path: PathBuf },
}

impl Wire<BackgroundStyle> for Background {
    fn wire(value: &BackgroundStyle) -> Self {
        match value {
            BackgroundStyle::None => Background::None,
            BackgroundStyle::Solid(color) => Background::Solid(Hex::wire(color)),
            BackgroundStyle::Gradient(g) => Background::Gradient(GradientChange::wire(g)),
            BackgroundStyle::Wallpaper { path } => Background::Wallpaper { path: path.clone() },
        }
    }
    fn value(self) -> BackgroundStyle {
        match self {
            Background::None => BackgroundStyle::None,
            Background::Solid(color) => BackgroundStyle::Solid(color.value()),
            Background::Gradient(g) => BackgroundStyle::Gradient(g.value()),
            Background::Wallpaper { path } => BackgroundStyle::Wallpaper { path },
        }
    }
}

/// A null image takes the watermark away.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatermarkSet {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Nullable::<PathBuf>"
    )]
    pub image: Option<Option<PathBuf>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<Corner>"
    )]
    pub corner: Option<Corner>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<f64>"
    )]
    pub size: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<f64>"
    )]
    pub opacity: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CropSet {
    #[serde(with = "OrNull::<Rect>")]
    pub rect: Option<UnitRect>,
}

/// A preset's contents replace the look, or the export settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PresetApply {
    pub preset: PresetContent,
}

settings! {
    StyleSet, "style", style;
    CursorSet, "style.cursor", style.cursor;
    KeysSet, "style.keys", style.keys;
    CameraSet, "camera", camera;
}

pub(super) fn with_file<T>(
    field: &str,
    path: &Option<Option<PathBuf>>,
    old: Option<T>,
    others_given: bool,
    new: fn(PathBuf) -> T,
    file: fn(&mut T) -> &mut PathBuf,
) -> Result<Option<T>> {
    match (path, old) {
        (Some(None), _) if others_given => fail(field, "is null, which allows no other field"),
        (Some(None), _) => Ok(None),
        (Some(Some(path)), Some(mut old)) => {
            file(&mut old).clone_from(path);
            Ok(Some(old))
        }
        (Some(Some(path)), None) => Ok(Some(new(path.clone()))),
        (None, None) => fail(field, "is missing, and there is none yet; give a file path"),
        (None, old) => Ok(old),
    }
}

impl WatermarkSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        edit.place = "style.watermark".into();
        let slot = &mut edit.doc.style.watermark;
        let others = self.corner.is_some() || self.size.is_some() || self.opacity.is_some();
        let old = slot.take();
        *slot = with_file("image", &self.image, old, others, Watermark::new, |w| {
            &mut w.image
        })?;
        if let Some(w) = slot {
            w.corner = self.corner.unwrap_or(w.corner);
            w.size = self.size.unwrap_or(w.size);
            w.opacity = self.opacity.unwrap_or(w.opacity);
        }
        Ok(())
    }
}

impl PresetApply {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        match &self.preset {
            PresetContent::Look(look) => look.apply(&mut edit.doc),
            PresetContent::Export(export) => edit.doc.export = export.clone(),
        }
        Ok(())
    }
}

impl CropSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        edit.place = "crop".into();
        edit.doc.crop = self.rect;
        Ok(())
    }
}
