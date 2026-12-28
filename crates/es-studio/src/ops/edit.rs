use super::answer::Times;
use super::wire::{Moment, OutputSpan, Ref, Span};
use crate::time_map::TimeMap;
use es_model::studio::*;
use std::collections::HashMap;
use std::fmt::Display;
use std::ops::Range;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}{}{message}", path, if path.is_empty() { "" } else { ": " })]
pub struct OpError {
    pub path: String,
    pub message: String,
}

pub(super) type Result<T> = std::result::Result<T, OpError>;

pub(super) fn fail<T>(path: &str, message: impl Display) -> Result<T> {
    Err(OpError {
        path: path.into(),
        message: message.to_string(),
    })
}

impl OpError {
    pub(super) fn inside(mut self, outer: &str) -> OpError {
        self.path = match self.path.as_str() {
            "" => outer.into(),
            path => format!("{outer}.{path}"),
        };
        self
    }
}

pub(super) trait Item: Clone + PartialEq + 'static {
    type Id: ItemId + FromStr;
    const NAME: &'static str;
    const LIST: &'static str;
    fn id(&self) -> Self::Id;
    fn all(doc: &EditDocument) -> &Vec<Self>;
    fn all_mut(doc: &mut EditDocument) -> &mut Vec<Self>;
}

macro_rules! items {
    ($($item:ty, $id:ty, $name:literal, $list:literal, $($field:ident).+;)*) => {$(
        impl Item for $item {
            type Id = $id;
            const NAME: &'static str = $name;
            const LIST: &'static str = $list;
            fn id(&self) -> $id {
                self.id
            }
            fn all(doc: &EditDocument) -> &Vec<Self> {
                &doc.$($field).+
            }
            fn all_mut(doc: &mut EditDocument) -> &mut Vec<Self> {
                &mut doc.$($field).+
            }
        }
    )*};
}

items! {
    Source, SourceId, "source", "sources", sources;
    Clip, ClipId, "clip", "clips", clips;
    ZoomCue, ZoomId, "zoom", "zoom.cues", zoom.cues;
    Mask, MaskId, "mask", "masks", masks;
    Annotation, AnnotationId, "annotation", "annotations", annotations;
    TitleCard, TitleId, "title card", "title_cards", title_cards;
    Scene, SceneId, "scene", "scenes", scenes;
    Marker, MarkerId, "marker", "markers", markers;
    SoundFile, SoundFileId, "sound file", "audio.files", audio.files;
    SoundPiece, SoundId, "sound", "audio.pieces", audio.pieces;
    ImagePiece, ImageId, "image", "images", images;
}

pub(super) struct Edit {
    pub doc: EditDocument,
    names: HashMap<String, String>,
    /// Where in the document the op writes, so that a failed check can name the op's own field.
    pub place: String,
    pub times: Times,
    pub moved: Option<String>,
}

const LISTED_IDS: usize = 20;

fn listed(ids: impl ExactSizeIterator<Item = String>) -> String {
    let more = ids.len().saturating_sub(LISTED_IDS);
    let shown: Vec<String> = ids.take(LISTED_IDS).collect();
    match (shown.is_empty(), more) {
        (true, _) => "there are none".into(),
        (_, 0) => format!("use one of {}", shown.join(", ")),
        _ => format!("use one of {} or {more} more", shown.join(", ")),
    }
}

impl Edit {
    pub fn new(doc: EditDocument) -> Edit {
        Edit {
            doc,
            names: HashMap::new(),
            place: String::new(),
            times: Times::default(),
            moved: None,
        }
    }

    pub fn start_op(&mut self) {
        self.place.clear();
        self.times = Times::default();
        self.moved = None;
    }

    pub fn find<T: Item>(&self, path: &str, item: &Ref<T::Id>) -> Result<usize> {
        let id = match item {
            Ref::Id(id) => Some(*id),
            Ref::Name(name) => self.names.get(name).and_then(|id| id.parse().ok()),
        };
        let list = T::all(&self.doc);
        if let Some(index) = id.and_then(|id| list.iter().position(|x| x.id() == id)) {
            return Ok(index);
        }
        let ids = listed(list.iter().map(|x| x.id().to_string()));
        fail(path, format!("there is no {} \"{item}\"; {ids}", T::NAME))
    }

    pub fn track(&self, source: SourceId, audio_index: u32) -> Result<usize> {
        let tracks = &self.doc.audio.tracks;
        let wanted = |t: &SoundTrack| t.source == source && t.audio_index == audio_index;
        tracks.iter().position(wanted).map_or_else(
            || {
                let own = tracks.iter().filter(|t| t.source == source);
                let own: Vec<String> = own.map(|t| t.audio_index.to_string()).collect();
                let unknown = format!("{source} has no sound track {audio_index}");
                let message = format!("{unknown}; {}", listed(own.into_iter()));
                fail("audio_index", message)
            },
            Ok,
        )
    }

    pub fn change<T: Item>(&mut self, item: &Ref<T::Id>) -> Result<&mut T> {
        let index = self.find::<T>("id", item)?;
        self.place = format!("{}[{index}]", T::LIST);
        Ok(&mut T::all_mut(&mut self.doc)[index])
    }

    pub fn add<T: Item>(&mut self, name: &Option<String>, item: T) -> Result<()> {
        let last = T::all(&self.doc).len();
        self.insert(name, last, item)
    }

    pub fn insert<T: Item>(&mut self, name: &Option<String>, index: usize, item: T) -> Result<()> {
        self.name(name, item.id())?;
        self.place = format!("{}[{index}]", T::LIST);
        T::all_mut(&mut self.doc).insert(index, item);
        Ok(())
    }

    pub fn remove<T: Item>(&mut self, item: &Ref<T::Id>) -> Result<()> {
        let index = self.find::<T>("id", item)?;
        T::all_mut(&mut self.doc).remove(index);
        Ok(())
    }

    pub fn mint<I: ItemId>(&mut self) -> Result<I> {
        if self.doc.next_id.next_number() >= IdCounter::MAX {
            return fail("", "the document has no ids left");
        }
        Ok(self.doc.next_id.mint())
    }

    pub fn name(&mut self, name: &Option<String>, id: impl ItemId) -> Result<()> {
        let Some(name) = name else {
            return Ok(());
        };
        let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
        if !(1..=40).contains(&name.len()) || !name.bytes().all(word) {
            let rule = "use up to 40 letters, digits, - and _";
            return fail("as", format!("{name:?} is not a name; {rule}"));
        }
        if looks_like_an_id(name) {
            return fail(
                "as",
                format!("{name:?} looks like an id; use a name such as \"new-zoom\""),
            );
        }
        if let Some(taken) = self.names.get(name) {
            let message = format!("{name:?} already names {taken}; use another name");
            return fail("as", message);
        }
        self.names.insert(name.clone(), id.to_string());
        Ok(())
    }

    fn snap(&self, path: &str, source: &Source, at: Ticks) -> Result<Ticks> {
        let (id, duration) = (source.id, source.duration);
        // An end echoed in milliseconds can be a hair past the real one.
        if at > Ticks::ZERO && (duration - at).0.abs() < Ticks::from_millis(1).0 {
            return Ok(duration);
        }
        if !(Ticks::ZERO..=duration).contains(&at) {
            let outside = format!("{at} is outside {id}; use a time from 0 to {duration}");
            return fail(path, outside);
        }
        let fps = self.doc.fps;
        Ok(fps.frame_start(fps.nearest_frame(at)).min(duration))
    }

    pub fn snap_in(&self, path: &str, source: SourceId, at: Ticks) -> Result<Ticks> {
        let index = self.find::<Source>(path, &source.into())?;
        self.snap(path, &self.doc.sources[index], at)
    }

    pub fn moment(&mut self, path: &str, moment: &Moment) -> Result<SourceTime> {
        let index = self.find::<Source>(&format!("{path}.source"), &moment.source)?;
        let source = &self.doc.sources[index];
        let time = SourceTime {
            source: source.id,
            at: self.snap(&format!("{path}.at"), source, moment.at)?,
        };
        self.times.time = Some(time.into());
        Ok(time)
    }

    pub fn span(&mut self, span: &Span) -> Result<SourceSpan> {
        let index = self.find::<Source>("range.source", &span.source)?;
        let source = &self.doc.sources[index];
        let span = SourceSpan {
            source: source.id,
            start: self.snap("range.start", source, span.start)?,
            end: self.snap("range.end", source, span.end)?,
        };
        in_order("range", span.start, span.end)?;
        self.times.range = Some(span.into());
        Ok(span)
    }

    pub fn frame(&self, path: &str, at: Ticks) -> Result<i64> {
        let fps = self.doc.fps;
        let frames = TimeMap::new(&self.doc).frames();
        let frame = fps.nearest_frame(at);
        if at < Ticks::ZERO || frame > frames {
            let end = fps.frame_start(frames);
            let outside = format!("{at} is outside the video; use a time from 0 to {end}");
            return fail(path, outside);
        }
        Ok(frame)
    }

    pub fn frames(
        &mut self,
        range: &Option<Span>,
        output: &Option<OutputSpan>,
    ) -> Result<Vec<Range<i64>>> {
        let fps = self.doc.fps;
        let parts = match (range, output) {
            (None, Some(output)) => {
                let start = self.frame("output_range.start", output.start)?;
                let end = self.frame("output_range.end", output.end)?;
                in_order("output_range", fps.frame_start(start), fps.frame_start(end))?;
                std::iter::once(start..end).collect()
            }
            (Some(range), None) => {
                let span = self.span(range)?;
                let map = TimeMap::new(&self.doc);
                let mut parts: Vec<Range<i64>> = Vec::new();
                for part in map.spans_of(span) {
                    match parts.last_mut() {
                        Some(last) if last.end == part.start => last.end = part.end,
                        _ => parts.push(part),
                    }
                }
                if parts.is_empty() {
                    let SourceSpan { source, start, end } = span;
                    let gone = format!("no clip shows {start} to {end} of {source}");
                    return fail("range", format!("{gone}; use a part that is in the video"));
                }
                parts
            }
            _ => return fail("", "give either range or output_range"),
        };
        self.times.output = parts
            .iter()
            .map(|part| OutputSpan {
                start: fps.frame_start(part.start),
                end: fps.frame_start(part.end),
            })
            .collect();
        Ok(parts)
    }
}

fn in_order(path: &str, start: Ticks, end: Ticks) -> Result<()> {
    if start < end {
        return Ok(());
    }
    let message = format!("{end} is not at least one frame after the start, {start}");
    fail(&format!("{path}.end"), message)
}

fn looks_like_an_id(name: &str) -> bool {
    [
        SourceId::PREFIX,
        ClipId::PREFIX,
        ZoomId::PREFIX,
        MaskId::PREFIX,
        AnnotationId::PREFIX,
        TitleId::PREFIX,
        SceneId::PREFIX,
        MarkerId::PREFIX,
        SoundFileId::PREFIX,
        SoundId::PREFIX,
        ImageId::PREFIX,
    ]
    .iter()
    .filter_map(|prefix| name.strip_prefix(prefix)?.strip_prefix('_'))
    .any(|number| number.bytes().all(|b| b.is_ascii_digit()))
}
