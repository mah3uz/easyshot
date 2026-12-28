use super::edit::{Item, Result, fail};
use super::wire::{As, Given, Moment, OutputSpan, Secs, Span};
use crate::time_map::{RangeError, TimeMap};
use es_model::studio::*;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Serialize, Serializer};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Default, Serialize, JsonSchema)]
pub struct Times {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<Span>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<Moment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range_start: Option<Moment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range_end: Option<Moment>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub output: Vec<OutputSpan>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "Given::<Secs>::serialize"
    )]
    #[schemars(with = "Given::<Secs>")]
    pub output_at: Option<Ticks>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, JsonSchema)]
pub struct OpAnswer {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
    #[serde(flatten)]
    pub times: Times,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Answer {
    pub rev: u64,
    pub ops: Vec<OpAnswer>,
    #[serde(serialize_with = "As::<Secs>::serialize")]
    #[schemars(with = "As::<Secs>")]
    pub length_before: Ticks,
    #[serde(serialize_with = "As::<Secs>::serialize")]
    #[schemars(with = "As::<Secs>")]
    pub length_after: Ticks,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, JsonSchema)]
#[schemars(with = "String")]
pub enum Warning {
    #[error("{0} is not seen: no clip shows its part of the source")]
    Hidden(String),
    #[error("{0} and {1} overlap")]
    ZoomsOverlap(ZoomId, ZoomId),
    #[error("the cover frame is not in any clip")]
    CoverHidden,
    #[error("the export range does not fit the video: {0}")]
    RangeLost(RangeError),
}

impl Serialize for Warning {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl Answer {
    pub fn between(before: &EditDocument, after: &EditDocument) -> Result<Answer> {
        Ok(Answer {
            rev: after.rev,
            ops: vec![OpAnswer::between(before, after)?],
            length_before: length(before),
            length_after: length(after),
            warnings: warnings(before, after),
        })
    }
}

pub(super) fn length(doc: &EditDocument) -> Ticks {
    TimeMap::new(doc).length()
}

impl OpAnswer {
    pub(super) fn between(before: &EditDocument, after: &EditDocument) -> Result<OpAnswer> {
        let mut answer = OpAnswer::default();
        answer.items::<Source>(before, after)?;
        answer.items::<Clip>(before, after)?;
        answer.items::<ZoomCue>(before, after)?;
        answer.items::<Mask>(before, after)?;
        answer.items::<Annotation>(before, after)?;
        answer.items::<TitleCard>(before, after)?;
        answer.items::<Scene>(before, after)?;
        answer.items::<Marker>(before, after)?;
        answer.items::<SoundFile>(before, after)?;
        answer.items::<SoundPiece>(before, after)?;
        answer.items::<ImagePiece>(before, after)?;

        fn look(doc: &EditDocument) -> VideoStyle {
            VideoStyle {
                cursor: CursorStyle::default(),
                keys: KeysStyle::default(),
                watermark: None,
                ..doc.style.clone()
            }
        }
        fn sound(doc: &EditDocument) -> Audio {
            Audio {
                files: Vec::new(),
                pieces: Vec::new(),
                ..doc.audio.clone()
            }
        }
        let (a, b) = (before, after);
        let zoom = |d: &EditDocument| (d.zoom.enabled, d.zoom.speed);
        answer.setting("zoom", &zoom(a), &zoom(b))?;
        answer.setting("crop", &a.crop, &b.crop)?;
        answer.setting("style", &look(a), &look(b))?;
        answer.setting("style.cursor", &a.style.cursor, &b.style.cursor)?;
        answer.setting("style.keys", &a.style.keys, &b.style.keys)?;
        answer.setting("style.watermark", &a.style.watermark, &b.style.watermark)?;
        answer.setting("camera", &a.camera, &b.camera)?;
        answer.setting("audio", &sound(a), &sound(b))?;
        answer.setting("captions", &a.captions, &b.captions)?;
        answer.setting("cover_frame", &a.cover_frame, &b.cover_frame)?;
        answer.setting("export", &a.export, &b.export)?;
        answer.setting("range", &a.range, &b.range)?;
        Ok(answer)
    }

    fn items<T>(&mut self, before: &EditDocument, after: &EditDocument) -> Result<()>
    where
        T: Item + Serialize + DeserializeOwned,
    {
        let mut old: HashMap<T::Id, &T> = T::all(before).iter().map(|x| (x.id(), x)).collect();
        for item in T::all(after) {
            let list = match old.remove(&item.id()) {
                Some(was) if was == item => continue,
                Some(_) => &mut self.changed,
                None => &mut self.added,
            };
            list.push(item.id().to_string());
            savable(item)?;
        }
        let gone = T::all(before).iter().map(Item::id);
        self.removed.extend(
            gone.filter(|id| old.contains_key(id))
                .map(|id| id.to_string()),
        );
        Ok(())
    }

    fn setting<T>(&mut self, name: &str, before: &T, after: &T) -> Result<()>
    where
        T: PartialEq + Serialize + DeserializeOwned,
    {
        if before != after {
            self.changed.push(name.into());
            savable(after)?;
        }
        Ok(())
    }
}

/// JSON has no NaN and no infinity: they are written as null, and the file would not open again.
fn savable<T: PartialEq + Serialize + DeserializeOwned>(value: &T) -> Result<()> {
    let read = serde_json::to_value(value).and_then(serde_json::from_value::<T>);
    match read {
        Ok(read) if read == *value => Ok(()),
        _ => fail("", "a number is not finite; use ordinary numbers"),
    }
}

pub(super) fn warnings(before: &EditDocument, after: &EditDocument) -> Vec<Warning> {
    let (old_map, map) = (TimeMap::new(before), TimeMap::new(after));
    let mut found = Vec::new();

    let hidden_before: HashSet<String> = hidden(before, &old_map).collect();
    let hidden = hidden(after, &map).filter(|id| !hidden_before.contains(id));
    found.extend(hidden.map(Warning::Hidden));

    let old: HashMap<ZoomId, &ZoomCue> = before.zoom.cues.iter().map(|c| (c.id, c)).collect();
    let mut cues: Vec<&ZoomCue> = after.zoom.cues.iter().collect();
    cues.sort_by_key(|c| (c.span.source, c.span.start));
    for (i, a) in cues.iter().enumerate() {
        let next = cues[i + 1..]
            .iter()
            .take_while(|b| b.span.source == a.span.source && b.span.start < a.span.end);
        for b in next {
            let is_new = |c: &ZoomCue| old.get(&c.id).is_none_or(|was| was.span != c.span);
            if is_new(a) || is_new(b) {
                found.push(Warning::ZoomsOverlap(a.id, b.id));
            }
        }
    }

    let shown =
        |map: &TimeMap, t: Option<SourceTime>| t.is_none_or(|t| map.frames_of(t).next().is_some());
    if !shown(&map, after.cover_frame)
        && (before.cover_frame != after.cover_frame || shown(&old_map, before.cover_frame))
    {
        found.push(Warning::CoverHidden);
    }
    let lost = |map: &TimeMap, doc: &EditDocument| doc.range.and_then(|r| map.range_of(r).err());
    if let Some(error) = lost(&map, after)
        && (before.range != after.range || lost(&old_map, before).is_none())
    {
        found.push(Warning::RangeLost(error));
    }
    found
}

fn hidden(doc: &EditDocument, map: &TimeMap) -> impl Iterator<Item = String> {
    let zooms = doc.zoom.cues.iter().map(|x| (x.id.to_string(), x.span));
    let masks = doc.masks.iter().map(|x| (x.id.to_string(), x.span));
    let notes = doc.annotations.iter().map(|x| (x.id.to_string(), x.span));
    let cards = doc.title_cards.iter().map(|x| (x.id.to_string(), x.span));
    let scenes = doc.scenes.iter().map(|x| (x.id.to_string(), x.span));
    let spans = zooms.chain(masks).chain(notes).chain(cards).chain(scenes);
    let spans = spans.filter(|(_, span)| map.spans_of(*span).next().is_none());
    let markers = doc.markers.iter();
    let markers = markers.filter(|m| map.frames_of(m.time).next().is_none());
    spans
        .map(|(id, _)| id)
        .chain(markers.map(|m| m.id.to_string()))
}
