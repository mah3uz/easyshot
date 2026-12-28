use crate::time_map::{MappedClip, TimeMap};
use es_model::studio::{EditDocument, Repeat, SoundPiece, SourceTime, Ticks};

pub(crate) fn follow(before: &EditDocument, doc: &mut EditDocument) {
    if doc.audio.pieces.is_empty() && doc.images.is_empty() {
        return;
    }
    let (old, new) = (TimeMap::new(before), TimeMap::new(doc));
    if old == new {
        return;
    }
    let is_under_all = |p: &SoundPiece| p.repeat == Repeat::ToEnd && p.at == Ticks::ZERO;
    let sounds = doc.audio.pieces.iter_mut().filter(|p| !is_under_all(p));
    let images = doc.images.iter_mut().map(|image| &mut image.at);
    for at in sounds.map(|p| &mut p.at).chain(images) {
        *at = followed(&old, &new, *at).min(Ticks::MAX);
    }
}

fn followed(old: &TimeMap, new: &TimeMap, at: Ticks) -> Ticks {
    let fps = old.fps();
    let frame = fps.frame_at(at);
    let Some((index, clip)) = old.clip_at(frame) else {
        return at - fps.frame_start(old.frames()) + fps.frame_start(new.frames());
    };
    let to = same_picture(old, new, frame, index, clip);
    let moved = fps.frame_start(to) + (at - fps.frame_start(frame));
    // Frames differ by a tick in length, and a tick too many is the next picture.
    moved.min(fps.frame_start(to + 1) - Ticks(1))
}

fn same_picture(old: &TimeMap, new: &TimeMap, frame: i64, index: usize, clip: &MappedClip) -> i64 {
    let time = SourceTime {
        source: clip.span.source,
        at: clip.moment(frame),
    };
    let find = |id| new.clips().iter().find(|c| c.id == id);
    let same = find(clip.id);
    if let Some(shown) = same.and_then(|c| c.frame_showing(time.at)) {
        return shown;
    }
    // Only a part split off now is the same picture; another clip can show the same moment again.
    let is_new = |c: &&MappedClip| old.clips().iter().all(|o| o.id != c.id);
    let new_parts = new.clips().iter().filter(is_new);
    let holding = new_parts.filter(|c| c.span.source == time.source);
    let shown = holding.filter_map(|c| c.frame_showing(time.at));
    if let Some(nearest) = shown.min_by_key(|f| (f - frame).abs()) {
        return nearest;
    }
    if let Some(same) = same {
        return match time.at < same.span.start {
            true => same.first_frame,
            false => same.output().end,
        };
    }
    let next = old.clips()[index + 1..].iter().find_map(|c| find(c.id));
    next.map_or(new.frames(), |c| c.first_frame)
}
