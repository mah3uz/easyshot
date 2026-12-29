use super::edit::{Edit, Result, fail};
use super::wire::{Given, Moment, OutputSpan, Ref, Secs, Span};
use super::{Batch, Op};
use crate::clips::{self, ClipEditError};
use crate::time_map::TimeMap;
use es_model::studio::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt::Display;
use std::ops::Range;

/// A new start or end for a clip, in the time of its source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Trim {
    pub id: Ref<ClipId>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<Secs>"
    )]
    pub start: Option<Ticks>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<Secs>"
    )]
    pub end: Option<Ticks>,
}

impl Batch {
    /// `cuts` are frames of `doc` and run from the last to the first, so that none moves another.
    pub fn cutting(doc: &EditDocument, cuts: &[Range<i64>]) -> Batch {
        let ops = cuts.iter().map(|frames| {
            Op::from(Cut {
                range: None,
                output_range: Some(OutputSpan {
                    start: doc.fps.frame_start(frames.start),
                    end: doc.fps.frame_start(frames.end),
                }),
            })
        });
        Batch {
            base_rev: Some(doc.rev),
            ..Batch::new(ops)
        }
    }
}

/// Takes out a part of the video, or a part of a source wherever it plays.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cut {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<Span>"
    )]
    pub range: Option<Span>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<OutputSpan>"
    )]
    pub output_range: Option<OutputSpan>,
}

/// Divides a clip at a moment of its source or of the video; the later half is the new clip.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Split {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<Moment>"
    )]
    pub time: Option<Moment>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<Secs>"
    )]
    pub output_at: Option<Ticks>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<String>"
    )]
    pub r#as: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteClip {
    pub id: Ref<ClipId>,
}

/// The speed of a part of the video, which becomes clips of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetSpeed {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<Span>"
    )]
    pub range: Option<Span>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<OutputSpan>"
    )]
    pub output_range: Option<OutputSpan>,
    pub speed_percent: Speed,
}

item_changes! {
    ClipSet for ClipId, Clip {
        speed_percent: Speed = "Given::<Speed>",
        sped_audio: SpedAudio = "Given::<SpedAudio>",
        hide_cursor: bool = "Given::<bool>",
    }
}

/// A part of a source as a new clip, at the end when no index is given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClipAdd {
    pub range: Span,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<usize>"
    )]
    pub index: Option<usize>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "Given::<String>"
    )]
    pub r#as: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClipMove {
    pub id: Ref<ClipId>,
    pub index: usize,
}

fn at<T>(path: &str, result: std::result::Result<T, ClipEditError>) -> Result<T> {
    result.or_else(|error| fail(path, error))
}

impl Trim {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let clip = edit.doc.clips[edit.find::<Clip>("id", &self.id)?].clone();
        let snapped = |path, time: Option<Ticks>| {
            time.map(|t| edit.snap_in(path, clip.span.source, t))
                .transpose()
        };
        let (start, end) = (snapped("start", self.start)?, snapped("end", self.end)?);
        let path = match (start, end) {
            (None, None) => return fail("", "give start, end or both"),
            (Some(_), None) => "start",
            _ => "end",
        };
        at(path, clips::trim(&mut edit.doc, clip.id, start, end))?;
        edit.times.range = Some(Span {
            source: clip.span.source.into(),
            start: start.unwrap_or(clip.span.start),
            end: end.unwrap_or(clip.span.end),
        });
        Ok(())
    }
}

fn range_field(range: &Option<Span>) -> &'static str {
    match range {
        Some(_) => "range",
        None => "output_range",
    }
}

impl Cut {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let parts = edit.frames(&self.range, &self.output_range)?;
        for part in parts.into_iter().rev() {
            at(range_field(&self.range), clips::cut(&mut edit.doc, part))?;
        }
        Ok(())
    }
}

impl Split {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let (path, frame) = match (&self.time, self.output_at) {
            (None, Some(t)) => ("output_at", edit.frame("output_at", t)?),
            (Some(time), None) => ("time", split_frame(edit, time)?),
            _ => return fail("", "give either time or output_at"),
        };
        let fps = edit.doc.fps;
        let id = match clips::split(&mut edit.doc, frame) {
            Err(ClipEditError::AlreadySplit(_)) => {
                let start = fps.frame_start(frame);
                let message = format!("a clip already starts at {start} of the video");
                return fail(path, format!("{message}; use a time inside a clip"));
            }
            Err(ClipEditError::OutsideVideo { frames, .. }) => {
                let end = fps.frame_start(frames);
                let message = format!("{end} is the end of the video");
                return fail(path, format!("{message}; use a time inside a clip"));
            }
            other => at(path, other)?,
        };
        edit.times.output_at = Some(fps.frame_start(frame));
        edit.name(&self.r#as, id)
    }
}

fn split_frame(edit: &mut Edit, time: &Moment) -> Result<i64> {
    let time = edit.moment("time", time)?;
    let map = TimeMap::new(&edit.doc);
    let frames: Vec<i64> = map.frames_of(time).collect();
    match frames[..] {
        [frame] => Ok(frame),
        [] => {
            let ms = format!("no clip shows {} of {}", time.at, time.source);
            fail("time", format!("{ms}; use a time that is in the video"))
        }
        _ => {
            let starts = frames.iter().map(|f| map.fps().frame_start(*f).to_string());
            let places = starts.collect::<Vec<_>>().join(", ");
            fail(
                "time",
                format!("that moment plays more than once; use output_at with one of {places}"),
            )
        }
    }
}

impl DeleteClip {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        edit.remove::<Clip>(&self.id)
    }
}

impl SetSpeed {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let path = range_field(&self.range);
        let parts = edit.frames(&self.range, &self.output_range)?;
        for part in parts.into_iter().rev() {
            for edge in [part.end, part.start] {
                if edge == TimeMap::new(&edit.doc).frames() {
                    continue;
                }
                match clips::split(&mut edit.doc, edge) {
                    Err(ClipEditError::AlreadySplit(_)) => {}
                    other => at(path, other).map(drop)?,
                }
            }
            let map = TimeMap::new(&edit.doc);
            let inside = |c: &&crate::MappedClip| part.contains(&c.first_frame);
            for clip in map.clips().iter().filter(inside) {
                let done = clips::set_speed(&mut edit.doc, clip.id, self.speed_percent);
                at("speed_percent", done)?;
            }
        }
        Ok(())
    }
}

impl ClipSet {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let clip: &mut Clip = edit.change(&self.id)?;
        let (id, speed) = (clip.id, clip.speed_percent);
        self.change(clip);
        let new_speed = std::mem::replace(&mut clip.speed_percent, speed);
        let done = clips::set_speed(&mut edit.doc, id, new_speed);
        at("speed_percent", done)
    }
}

impl ClipAdd {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let span = edit.span(&self.range)?;
        let id = at("range", clips::append_clip(&mut edit.doc, span))?;
        edit.name(&self.r#as, id)?;
        match self.index {
            Some(index) => move_to(edit, id, index),
            None => Ok(()),
        }
    }
}

impl ClipMove {
    pub(super) fn run(&self, edit: &mut Edit) -> Result<()> {
        let index = edit.find::<Clip>("id", &self.id)?;
        let id = edit.doc.clips[index].id;
        if index != self.index {
            edit.moved = Some(id.to_string());
        }
        move_to(edit, id, self.index)
    }
}

fn move_to(edit: &mut Edit, id: ClipId, index: usize) -> Result<()> {
    let last = edit.doc.clips.len() - 1;
    let message: &dyn Display = &format!("there is no place {index}; use one from 0 to {last}");
    clips::move_clip(&mut edit.doc, id, index).or_else(|_| fail("index", message))
}
