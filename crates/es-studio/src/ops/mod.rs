#[macro_use]
mod change;
mod answer;
mod clips;
mod edit;
mod editor;
mod image;
mod lanes;
mod look;
mod order;
mod output;
mod piece;
mod scenes;
mod shape;
mod sound;
mod wire;

pub use answer::{Answer, OpAnswer, Times, Warning};
pub use clips::{ClipAdd, ClipMove, ClipSet, Cut, DeleteClip, SetSpeed, Split, Trim};
pub use edit::OpError;
pub use editor::{ApplyError, Editor, MAX_UNDO, StepInfo};
pub use image::{
    ImageAdd, ImageDuplicate, ImageMove, ImageOrder, ImageRemove, ImageReplace, ImageSet,
    ImageSplit, ImageTrim,
};
pub use lanes::{
    AnnotationAdd, AnnotationOrder, AnnotationRemove, AnnotationSet, AutoCue, AutoZoom, MarkerAdd,
    MarkerRemove, MarkerSet, MaskAdd, MaskRemove, MaskSet, TitleCardAdd, TitleCardRemove,
    TitleCardSet, ZoomAdd, ZoomApplyAll, ZoomMove, ZoomRemove, ZoomSet,
};
pub use look::{
    CameraSet, CropSet, CursorSet, GradientChange, KeysSet, PresetApply, RippleChange, StyleSet,
    UnitPointChange, WatermarkSet,
};
pub use order::Order;
pub use output::{
    AudioSet, CaptionStyleSet, CaptionsEnable, CoverSet, DenoiseSet, DuckingChange, Ends,
    ExportSet, LoudnessSet, MonoSet, MusicSet, OffsetChange, RangeSet, SourceAdd, SourceOffset,
    WordListSet,
};
pub use scenes::SceneSet;
pub use shape::{
    ArrowChange, BorderChange, DrawChange, GeoChange, HighlightChange, HighlighterChange,
    KindChange, NumberedChange, PointChange, RedactionChange, ShapeChange, TextChange,
};
pub use sound::{
    ClipSoundSet, SoundAdd, SoundDuplicate, SoundFree, SoundMove, SoundRemove, SoundReplace,
    SoundSet, SoundSplit, SoundTrim,
};
pub use wire::{Moment, OutputSpan, Ref, Span};

use edit::{Edit, Result, fail};
use schemars::{JsonSchema, Schema, schema_for};
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

macro_rules! ops {
    ($($name:literal: $op:ident,)*) => {
        #[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
        #[serde(tag = "op")]
        pub enum Op {
            $(#[serde(rename = $name)] $op($op),)*
        }

        impl Op {
            pub const NAMES: &[&str] = &[$($name),*];

            pub fn name(&self) -> &'static str {
                match self {
                    $(Op::$op(_) => $name,)*
                }
            }

            fn read(name: &str, fields: Value) -> Result<Op> {
                match name {
                    $($name => read(fields).map(Op::$op),)*
                    _ => {
                        let names = Op::NAMES.join(", ");
                        fail("op", format!("{name:?} is not an op; use one of {names}"))
                    }
                }
            }

            fn run(&self, edit: &mut Edit) -> Result<()> {
                match self {
                    $(Op::$op(op) => op.run(edit),)*
                }
            }
        }

        $(impl From<$op> for Op {
            fn from(op: $op) -> Op {
                Op::$op(op)
            }
        })*
    };
}

ops! {
    "trim": Trim,
    "cut": Cut,
    "split": Split,
    "delete_clip": DeleteClip,
    "speed": SetSpeed,
    "clip_set": ClipSet,
    "clip_add": ClipAdd,
    "clip_move": ClipMove,
    "source_add": SourceAdd,
    "source_offset": SourceOffset,
    "zoom_add": ZoomAdd,
    "zoom_move": ZoomMove,
    "zoom_set": ZoomSet,
    "zoom_remove": ZoomRemove,
    "zoom_apply_all": ZoomApplyAll,
    "auto_zoom": AutoZoom,
    "style_set": StyleSet,
    "cursor_set": CursorSet,
    "keys_set": KeysSet,
    "watermark_set": WatermarkSet,
    "preset_apply": PresetApply,
    "mask_add": MaskAdd,
    "mask_set": MaskSet,
    "mask_remove": MaskRemove,
    "annotation_add": AnnotationAdd,
    "annotation_set": AnnotationSet,
    "annotation_order": AnnotationOrder,
    "annotation_remove": AnnotationRemove,
    "title_card_add": TitleCardAdd,
    "title_card_set": TitleCardSet,
    "title_card_remove": TitleCardRemove,
    "crop_set": CropSet,
    "scene_set": SceneSet,
    "camera_set": CameraSet,
    "audio_set": AudioSet,
    "music_set": MusicSet,
    "denoise_set": DenoiseSet,
    "mono_set": MonoSet,
    "loudness_set": LoudnessSet,
    "clip_sound_set": ClipSoundSet,
    "sound_free": SoundFree,
    "sound_add": SoundAdd,
    "sound_replace": SoundReplace,
    "sound_move": SoundMove,
    "sound_trim": SoundTrim,
    "sound_split": SoundSplit,
    "sound_set": SoundSet,
    "sound_duplicate": SoundDuplicate,
    "sound_remove": SoundRemove,
    "image_add": ImageAdd,
    "image_replace": ImageReplace,
    "image_move": ImageMove,
    "image_trim": ImageTrim,
    "image_split": ImageSplit,
    "image_set": ImageSet,
    "image_duplicate": ImageDuplicate,
    "image_order": ImageOrder,
    "image_remove": ImageRemove,
    "captions_enable": CaptionsEnable,
    "caption_style": CaptionStyleSet,
    "word_list_set": WordListSet,
    "marker_add": MarkerAdd,
    "marker_set": MarkerSet,
    "marker_remove": MarkerRemove,
    "cover_set": CoverSet,
    "export_set": ExportSet,
    "range_set": RangeSet,
}

fn read<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_path_to_error::deserialize(value).or_else(|error| {
        let path = error.path().to_string();
        fail(if path == "." { "" } else { &path }, error.inner())
    })
}

impl Op {
    /// Takes the tag off by hand: serde would buffer the fields and lose the path of an error.
    fn from_value(value: Value) -> Result<Op> {
        let Value::Object(mut fields) = value else {
            return fail("", format!("{value} is not an op; use {{\"op\": ...}}"));
        };
        match fields.remove("op") {
            Some(Value::String(name)) => Op::read(&name, fields.into()),
            Some(other) => fail("op", format!("{other} is not the name of an op")),
            None => fail("op", "is missing; use the name of an op"),
        }
    }
}

impl<'de> Deserialize<'de> for Op {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Op, D::Error> {
        Op::from_value(Value::deserialize(d)?).map_err(D::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    #[schemars(length(min = 1))]
    pub ops: Vec<Op>,
    /// Refused when the document's rev is another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_rev: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBatch {
    ops: Vec<Value>,
    base_rev: Option<u64>,
    client_id: Option<String>,
    label: Option<String>,
}

impl Batch {
    pub fn new(ops: impl IntoIterator<Item = Op>) -> Batch {
        Batch {
            ops: ops.into_iter().collect(),
            ..Batch::default()
        }
    }

    pub fn from_json(json: &str) -> Result<Batch> {
        match serde_json::from_str(json) {
            Ok(value) => Batch::from_value(value),
            Err(error) => fail("", format!("this is not JSON: {error}")),
        }
    }

    pub fn from_value(value: Value) -> Result<Batch> {
        let raw: RawBatch = read(value)?;
        let ops = raw.ops.into_iter().enumerate();
        let ops = ops
            .map(|(i, op)| Op::from_value(op).map_err(|error| error.inside(&format!("ops[{i}]"))));
        Ok(Batch {
            ops: ops.collect::<Result<_>>()?,
            base_rev: raw.base_rev,
            client_id: raw.client_id,
            label: raw.label,
        })
    }

    pub fn json_schema() -> Schema {
        schema_for!(Batch)
    }
}

impl<'de> Deserialize<'de> for Batch {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Batch, D::Error> {
        Batch::from_value(Value::deserialize(d)?).map_err(D::Error::custom)
    }
}
