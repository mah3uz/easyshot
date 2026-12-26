use super::edit::{Edit, Result};
use super::shape::{ShapeChange, TextChange};
use super::wire::{As, Given, Moment, Rect, Ref, Secs, Span, Wire};
use es_model::studio::*;
use es_model::{AnnoShape, TextProps};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Focus {
    Pointer,
    Smart,
    Pinned { x: f64, y: f64 },
}

impl Wire<ZoomFocus> for Focus {
    fn wire(value: &ZoomFocus) -> Self {
        match *value {
            ZoomFocus::Pointer => Focus::Pointer,
            ZoomFocus::Smart => Focus::Smart,
            ZoomFocus::Pinned { x, y } => Focus::Pinned { x, y },
        }
    }
    fn value(self) -> ZoomFocus {
        match self {
            Focus::Pointer => ZoomFocus::Pointer,
            Focus::Smart => ZoomFocus::Smart,
            Focus::Pinned { x, y } => ZoomFocus::Pinned { x, y },
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    Blur { amount: f64 },
    Pixelate { block: f64 },
    Highlight { dim: f64 },
}

impl Wire<MaskEffect> for Effect {
    fn wire(value: &MaskEffect) -> Self {
        match *value {
            MaskEffect::Blur { amount } => Effect::Blur { amount },
            MaskEffect::Pixelate { block } => Effect::Pixelate { block },
            MaskEffect::Highlight { dim } => Effect::Highlight { dim },
        }
    }
    fn value(self) -> MaskEffect {
        match self {
            Effect::Blur { amount } => MaskEffect::Blur { amount },
            Effect::Pixelate { block } => MaskEffect::Pixelate { block },
            Effect::Highlight { dim } => MaskEffect::Highlight { dim },
        }
    }
}

macro_rules! adds {
    ($($(#[$doc:meta])* $name:ident {
        $($field:ident: $ty:ty = $wire:tt,)*
        $(? $maybe:ident: $maybe_ty:ty = $maybe_wire:tt,)*
    })*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $(
                #[serde(with = $wire)]
                pub $field: $ty,
            )*
            $(
                #[serde(default, skip_serializing_if = "Option::is_none", with = $maybe_wire)]
                pub $maybe: Option<$maybe_ty>,
            )*
        }
    )*};
}

adds! {
    ZoomAdd {
        range: Span = "As::<Span>",
        ? scale: f64 = "Given::<f64>",
        ? focus: ZoomFocus = "Given::<Focus>",
        ? ease: ZoomEase = "Given::<ZoomEase>",
        ? r#as: String = "Given::<String>",
    }

    AutoCue {
        range: Span = "As::<Span>",
        ? scale: f64 = "Given::<f64>",
        ? focus: ZoomFocus = "Given::<Focus>",
        ? ease: ZoomEase = "Given::<ZoomEase>",
    }

    /// Puts these in the place of every automatic zoom that no one has changed.
    AutoZoom {
        cues: Vec<AutoCue> = "As::<Vec<AutoCue>>",
    }

    ZoomMove {
        id: Ref<ZoomId> = "As::<Ref<ZoomId>>",
        range: Span = "As::<Span>",
    }

    /// For all zooms at once.
    ZoomApplyAll {
        ? scale: f64 = "Given::<f64>",
        ? enabled: bool = "Given::<bool>",
        ? speed: ZoomSpeed = "Given::<ZoomSpeed>",
    }

    MaskAdd {
        range: Span = "As::<Span>",
        rect: UnitRect = "As::<Rect>",
        effect: MaskEffect = "As::<Effect>",
        ? r#as: String = "Given::<String>",
    }

    AnnotationAdd {
        range: Span = "As::<Span>",
        shape: AnnoShape = "As::<ShapeChange>",
        ? fade_in: Ticks = "Given::<Secs>",
        ? fade_out: Ticks = "Given::<Secs>",
        ? r#as: String = "Given::<String>",
    }

    TitleCardAdd {
        range: Span = "As::<Span>",
        text: TextProps = "As::<TextChange>",
        ? fade_in: Ticks = "Given::<Secs>",
        ? fade_out: Ticks = "Given::<Secs>",
        ? r#as: String = "Given::<String>",
    }

    MarkerAdd {
        time: Moment = "As::<Moment>",
        name: String = "As::<String>",
        ? r#as: String = "Given::<String>",
    }
}

item_changes! {
    ZoomSet for ZoomId, ZoomCue {
        scale: f64 = "Given::<f64>",
        focus: ZoomFocus = "Given::<Focus>",
        ease: ZoomEase = "Given::<ZoomEase>",
        locked: bool = "Given::<bool>",
    }

    MaskSet for MaskId, Mask {
        + range: Span = "Given::<Span>",
        rect: UnitRect = "Given::<Rect>",
        effect: MaskEffect = "Given::<Effect>",
    }

    AnnotationSet for AnnotationId, Annotation {
        + range: Span = "Given::<Span>",
        shape: ShapeChange = "Given::<ShapeChange>",
        fade_in: Ticks = "Given::<Secs>",
        fade_out: Ticks = "Given::<Secs>",
    }

    TitleCardSet for TitleId, TitleCard {
        + range: Span = "Given::<Span>",
        text: TextChange = "Given::<TextChange>",
        fade_in: Ticks = "Given::<Secs>",
        fade_out: Ticks = "Given::<Secs>",
    }

    MarkerSet for MarkerId, Marker {
        + time: Moment = "Given::<Moment>",
        name: String = "Given::<String>",
    }
}

macro_rules! removes {
    ($($name:ident: $item:ty, $id:ty;)*) => {$(
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            pub id: Ref<$id>,
        }

        impl $name {
            pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
                edit.remove::<$item>(&self.id)
            }
        }
    )*};
}

removes! {
    ZoomRemove: ZoomCue, ZoomId;
    MaskRemove: Mask, MaskId;
    AnnotationRemove: Annotation, AnnotationId;
    TitleCardRemove: TitleCard, TitleId;
    MarkerRemove: Marker, MarkerId;
}

impl AutoCue {
    fn add(&self, edit: &mut Edit, origin: CueOrigin, name: &Option<String>) -> Result<()> {
        let span = edit.span(&self.range)?;
        let mut cue = ZoomCue::new(edit.mint()?, span, origin);
        cue.scale = self.scale.unwrap_or(cue.scale);
        cue.focus = self.focus.unwrap_or(cue.focus);
        cue.ease = self.ease.unwrap_or(cue.ease);
        edit.add(name, cue)
    }
}

impl ZoomAdd {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let cue = AutoCue {
            range: self.range.clone(),
            scale: self.scale,
            focus: self.focus,
            ease: self.ease,
        };
        cue.add(edit, CueOrigin::Manual, &self.r#as)
    }
}

impl AutoZoom {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let cues = &mut edit.doc.zoom.cues;
        cues.retain(|c| c.locked || c.origin == CueOrigin::Manual);
        for (i, cue) in self.cues.iter().enumerate() {
            let place = format!("cues[{i}]");
            cue.add(edit, CueOrigin::Auto, &None)
                .map_err(|e| e.inside(&place))?;
        }
        edit.times.range = None;
        Ok(())
    }
}

impl ZoomMove {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let span = edit.span(&self.range)?;
        let cue: &mut ZoomCue = edit.change(&self.id)?;
        cue.span = span;
        cue.locked = true;
        Ok(())
    }
}

impl ZoomSet {
    /// Locks the zoom unless told not to, or the next automatic run would undo the change.
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let cue: &mut ZoomCue = edit.change(&self.id)?;
        cue.locked = true;
        self.change(cue);
        Ok(())
    }
}

impl ZoomApplyAll {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        edit.place = "zoom.cues[0]".into();
        let zoom = &mut edit.doc.zoom;
        zoom.enabled = self.enabled.unwrap_or(zoom.enabled);
        zoom.speed = self.speed.unwrap_or(zoom.speed);
        for cue in &mut zoom.cues {
            cue.scale = self.scale.unwrap_or(cue.scale);
        }
        Ok(())
    }
}

impl MaskAdd {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let mask = Mask {
            span: edit.span(&self.range)?,
            id: edit.mint()?,
            rect: self.rect,
            effect: self.effect,
        };
        edit.add(&self.r#as, mask)
    }
}

impl AnnotationAdd {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let span = edit.span(&self.range)?;
        let mut item = Annotation::new(edit.mint()?, span, self.shape.clone());
        item.fade_in = self.fade_in.unwrap_or(item.fade_in);
        item.fade_out = self.fade_out.unwrap_or(item.fade_out);
        edit.add(&self.r#as, item)
    }
}

impl TitleCardAdd {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let span = edit.span(&self.range)?;
        let mut card = TitleCard::new(edit.mint()?, span, self.text.clone());
        card.fade_in = self.fade_in.unwrap_or(card.fade_in);
        card.fade_out = self.fade_out.unwrap_or(card.fade_out);
        edit.add(&self.r#as, card)
    }
}

impl MarkerAdd {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let marker = Marker {
            time: edit.moment("time", &self.time)?,
            id: edit.mint()?,
            name: self.name.clone(),
        };
        edit.add(&self.r#as, marker)
    }
}

macro_rules! set_with_range {
    ($($name:ident)*) => {$(
        impl $name {
            pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
                let span = self.range.as_ref().map(|r| edit.span(r)).transpose()?;
                let item = edit.change(&self.id)?;
                self.change(item);
                item.span = span.unwrap_or(item.span);
                Ok(())
            }
        }
    )*};
}

set_with_range!(MaskSet AnnotationSet TitleCardSet);

impl MarkerSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let time = self
            .time
            .as_ref()
            .map(|t| edit.moment("time", t))
            .transpose()?;
        let marker: &mut Marker = edit.change(&self.id)?;
        self.change(marker);
        marker.time = time.unwrap_or(marker.time);
        Ok(())
    }
}
