use crate::time_map::TimeMap;
use es_model::studio::{
    Clip, ClipId, EditDocument, FrameRate, IdCounter, MIN_CLIP, SourceId, SourceSpan, Speed, Ticks,
};
use std::ops::{Range, RangeInclusive};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClipEditError {
    #[error("there is no clip {0}")]
    UnknownClip(ClipId),
    #[error("there is no source {0}")]
    UnknownSource(SourceId),
    #[error("{at} is outside {source_id}, which runs from 0 to {duration}")]
    OutsideSource {
        at: Ticks,
        source_id: SourceId,
        duration: Ticks,
    },
    #[error("frames {start} to {end} are not all in the video, which has {frames}")]
    OutsideVideo { start: i64, end: i64, frames: i64 },
    #[error("there is nothing between frame {start} and frame {end}")]
    EmptyRange { start: i64, end: i64 },
    #[error("frame {0} is already the start of a clip")]
    AlreadySplit(i64),
    #[error("a clip would be {length} long; the shortest is {min}", min = MIN_CLIP)]
    TooShort { length: Ticks },
    #[error("position {index} is not in a list of {clips} clips")]
    NoSuchPosition { index: usize, clips: usize },
    #[error("the document has no ids left")]
    OutOfIds,
}

type Result<T> = std::result::Result<T, ClipEditError>;

pub fn split(doc: &mut EditDocument, frame: i64) -> Result<ClipId> {
    let map = TimeMap::new(doc);
    let (index, mapped) = map.clip_at(frame).ok_or(ClipEditError::OutsideVideo {
        start: frame,
        end: frame,
        frames: map.frames(),
    })?;
    if frame == mapped.first_frame {
        return Err(ClipEditError::AlreadySplit(frame));
    }
    let (id, next_id) = new_id(doc)?;
    let tries = ticks_from(mapped.moment(frame)).map(|end| {
        let mut left = doc.clips[index].clone();
        let mut right = left.clone();
        right.id = id;
        left.span.end = end;
        right.span.start = end;
        spliced(doc, index..=index, [left, right])
    });
    let clips = best(tries, doc.fps, index, frame, map.frames());
    long_enough(&clips[index..=index + 1])?;
    doc.clips = clips;
    doc.next_id = next_id;
    Ok(id)
}

pub fn cut(doc: &mut EditDocument, range: Range<i64>) -> Result<Option<ClipId>> {
    let Range { start, end } = range;
    if start >= end {
        return Err(ClipEditError::EmptyRange { start, end });
    }
    let map = TimeMap::new(doc);
    let (Some((i, first)), Some((j, last))) = (map.clip_at(start), map.clip_at(end - 1)) else {
        let frames = map.frames();
        return Err(ClipEditError::OutsideVideo { start, end, frames });
    };
    let mut right = (end < last.output().end).then(|| doc.clips[j].clone());
    if let Some(right) = &mut right {
        right.span.start = last.moment(end);
    }
    if start == first.first_frame {
        long_enough(right.as_slice())?;
        doc.clips.splice(i..=j, right);
        return Ok(None);
    }
    let mut next_id = doc.next_id;
    let mut divided = None;
    if let Some(right) = right.as_mut().filter(|_| i == j) {
        (right.id, next_id) = new_id(doc)?;
        divided = Some(right.id);
    }
    // What follows keeps its distance from the frame grid, so exactly the range goes.
    let tries = [0, -1, 1].into_iter().flat_map(|nudge| {
        let mut right = right.clone();
        let follows = match &mut right {
            Some(right) => {
                right.span.start = right.span.start + Ticks(nudge);
                last.exact_at(right.span.start)
            }
            None => map.exact_end_of(j),
        };
        let left_end = first.moment_at(map.moved(follows, end, start));
        ticks_from(left_end).map(move |end| (end, right.clone()))
    });
    let tries = tries.map(|(end, right)| {
        let mut left = doc.clips[i].clone();
        left.span.end = end.min(left.span.end);
        spliced(doc, i..=j, std::iter::once(left).chain(right))
    });
    let clips = best(tries, doc.fps, i, start, map.frames() - (end - start));
    long_enough(&clips[i..=i + right.iter().len()])?;
    doc.clips = clips;
    doc.next_id = next_id;
    Ok(divided)
}

pub fn delete_clip(doc: &mut EditDocument, id: ClipId) -> Result<()> {
    let index = position(doc, id)?;
    doc.clips.remove(index);
    Ok(())
}

pub fn set_speed(doc: &mut EditDocument, id: ClipId, speed: Speed) -> Result<()> {
    let index = position(doc, id)?;
    let mut clip = doc.clips[index].clone();
    clip.speed_percent = speed;
    replace(doc, index, clip)
}

pub fn trim_start(doc: &mut EditDocument, id: ClipId, at: Ticks) -> Result<()> {
    let index = position(doc, id)?;
    let mut clip = doc.clips[index].clone();
    clip.span.start = at;
    inside_source(doc, clip.span)?;
    replace(doc, index, clip)
}

pub fn trim_end(doc: &mut EditDocument, id: ClipId, at: Ticks) -> Result<()> {
    let index = position(doc, id)?;
    let mut clip = doc.clips[index].clone();
    clip.span.end = at;
    inside_source(doc, clip.span)?;
    replace(doc, index, clip)
}

pub fn append_clip(doc: &mut EditDocument, span: SourceSpan) -> Result<ClipId> {
    inside_source(doc, span)?;
    let (id, next_id) = new_id(doc)?;
    let clip = Clip::new(id, span);
    long_enough(std::slice::from_ref(&clip))?;
    doc.clips.push(clip);
    doc.next_id = next_id;
    Ok(id)
}

pub fn move_clip(doc: &mut EditDocument, id: ClipId, index: usize) -> Result<()> {
    let from = position(doc, id)?;
    let clips = doc.clips.len();
    if index >= clips {
        return Err(ClipEditError::NoSuchPosition { index, clips });
    }
    let clip = doc.clips.remove(from);
    doc.clips.insert(index, clip);
    Ok(())
}

fn position(doc: &EditDocument, id: ClipId) -> Result<usize> {
    let found = doc.clips.iter().position(|c| c.id == id);
    found.ok_or(ClipEditError::UnknownClip(id))
}

fn replace(doc: &mut EditDocument, index: usize, clip: Clip) -> Result<()> {
    long_enough(std::slice::from_ref(&clip))?;
    doc.clips[index] = clip;
    Ok(())
}

fn new_id(doc: &EditDocument) -> Result<(ClipId, IdCounter)> {
    let mut next_id = doc.next_id;
    if next_id.next_number() >= IdCounter::MAX {
        return Err(ClipEditError::OutOfIds);
    }
    Ok((next_id.mint(), next_id))
}

fn inside_source(doc: &EditDocument, span: SourceSpan) -> Result<()> {
    let source = doc.source(span.source);
    let duration = source
        .ok_or(ClipEditError::UnknownSource(span.source))?
        .duration;
    for at in [span.start, span.end] {
        if !(Ticks::ZERO..=duration).contains(&at) {
            return Err(ClipEditError::OutsideSource {
                at,
                source_id: span.source,
                duration,
            });
        }
    }
    Ok(())
}

/// Holds on the output too: a fast clip under one frame long would push later clips off the grid.
fn long_enough(clips: &[Clip]) -> Result<()> {
    for clip in clips {
        let source = clip.span.length();
        let percent = i64::from(clip.speed_percent.percent()).max(100);
        if source.0 * 100 < MIN_CLIP.0 * percent {
            let length = Ticks(source.0 * 100 / percent);
            return Err(ClipEditError::TooShort { length });
        }
    }
    Ok(())
}

/// Rounding to a tick can tip a clip's end over the middle of a frame; a tick or two later cannot.
fn ticks_from(at: Ticks) -> impl Iterator<Item = Ticks> {
    (0..3).map(move |extra| at + Ticks(extra))
}

fn spliced(
    doc: &EditDocument,
    replaced: RangeInclusive<usize>,
    with: impl IntoIterator<Item = Clip>,
) -> Vec<Clip> {
    let mut clips = doc.clips.clone();
    clips.splice(replaced, with);
    clips
}

fn best(
    tries: impl Iterator<Item = Vec<Clip>>,
    fps: FrameRate,
    index: usize,
    end: i64,
    frames: i64,
) -> Vec<Clip> {
    tries
        .min_by_key(|clips| {
            let map = TimeMap::of(fps, clips);
            (
                map.clips()[index].output().end != end,
                map.frames() != frames,
            )
        })
        .unwrap_or_default()
}
