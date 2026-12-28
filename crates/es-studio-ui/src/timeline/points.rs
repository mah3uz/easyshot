use es_model::studio::{ClipId, EditDocument, EditRange, MarkerId, SourceTime, Ticks};
use es_studio::{MappedClip, TimeMap};
use std::collections::BTreeSet;
use std::ops::Range;

/// A marker where the video shows it: one marker has several when its source plays more than once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flag {
    pub id: MarkerId,
    pub clip: ClipId,
    pub frame: i64,
    pub name: String,
}

pub fn flags(doc: &EditDocument, map: &TimeMap) -> Vec<Flag> {
    let mut flags = Vec::new();
    for marker in &doc.markers {
        for frame in map.frames_of(marker.time) {
            if let Some((_, clip)) = map.clip_at(frame) {
                flags.push(Flag {
                    id: marker.id,
                    clip: clip.id,
                    frame,
                    name: marker.name.trim().to_owned(),
                });
            }
        }
    }
    flags.sort_by_key(|f| f.frame);
    flags
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounded {
    Earlier,
    Later,
}

/// Edits keep only times on the grid of the video's frames, which a slow or fast clip can miss.
pub fn moment(map: &TimeMap, clip: &MappedClip, frame: i64, rounded: Rounded) -> SourceTime {
    let time = |at: Ticks| SourceTime {
        source: clip.span.source,
        at,
    };
    let played = clip.output();
    if frame <= played.start {
        return time(clip.span.start);
    }
    let exact = match map.source_at(frame) {
        Some((_, exact)) if frame < played.end => exact.at,
        _ => return time(clip.span.end),
    };
    let fps = map.fps();
    let near = fps.nearest_frame(exact);
    let on_the_grid = [near - 1, near, near + 1].map(|n| fps.frame_start(n));
    let placed = on_the_grid.into_iter().filter_map(|at| {
        let place = map.frames_of(time(at)).find(|f| played.contains(f))?;
        Some((place, at))
    });
    let best = placed.min_by_key(|(place, _)| {
        let is_other_way = match rounded {
            Rounded::Earlier => *place > frame,
            Rounded::Later => *place < frame,
        };
        (is_other_way, (place - frame).abs())
    });
    time(best.map_or(exact, |(_, at)| at))
}

pub fn marker_time(map: &TimeMap, frame: i64) -> Option<SourceTime> {
    let (_, clip) = map.clip_at(frame)?;
    Some(moment(map, clip, frame, Rounded::Earlier))
}

struct Candidate {
    time: SourceTime,
    /// Where it has to play: the same moment can be in another clip as well.
    within: Range<i64>,
}

fn start_at(map: &TimeMap, frame: i64) -> Option<Candidate> {
    let (_, clip) = map.clip_at(frame)?;
    Some(Candidate {
        time: moment(map, clip, frame, Rounded::Earlier),
        within: clip.output(),
    })
}

/// The second is a frame shorter, for an end where another clip happens to begin.
fn ends_at(map: &TimeMap, end: i64) -> Vec<Candidate> {
    let Some((_, clip)) = map.clip_at(end - 1) else {
        return Vec::new();
    };
    let played = clip.output();
    let ends = [end, end - 1].into_iter().filter(|e| *e > played.start);
    ends.map(|end| Candidate {
        time: moment(map, clip, end, Rounded::Later),
        within: played.start + 1..played.end + 1,
    })
    .collect()
}

fn kept(time: SourceTime, place: Option<i64>) -> Candidate {
    Candidate {
        time,
        within: place.map_or(i64::MIN..i64::MAX, |place| place..place + 1),
    }
}

fn joined(map: &TimeMap, starts: &[Candidate], ends: &[Candidate]) -> Option<EditRange> {
    let pairs = starts.iter().flat_map(|s| ends.iter().map(move |e| (s, e)));
    pairs.into_iter().find_map(|(start, end)| {
        let range = EditRange {
            start: start.time,
            end: end.time,
        };
        let plays = map.range_of(range).ok()?;
        let is_there = start.within.contains(&plays.start) && end.within.contains(&plays.end);
        is_there.then_some(range)
    })
}

/// `None` when the document cannot say it, as in a piece that plays more than once.
pub fn with_start(map: &TimeMap, was: Option<EditRange>, frame: i64) -> Option<EditRange> {
    let place = was.and_then(|r| map.range_of(r).ok());
    let old = was.map(|was| kept(was.end, place.map(|p| p.end)));
    let ends: Vec<Candidate> = old.into_iter().chain(ends_at(map, map.frames())).collect();
    joined(map, &[start_at(map, frame)?], &ends)
}

pub fn with_end(map: &TimeMap, was: Option<EditRange>, end: i64) -> Option<EditRange> {
    let place = was.and_then(|r| map.range_of(r).ok());
    let old = was.map(|was| kept(was.start, place.map(|p| p.start)));
    let starts: Vec<Candidate> = old.into_iter().chain(start_at(map, 0)).collect();
    joined(map, &starts, &ends_at(map, end))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Points {
    pub range: Option<Range<i64>>,
    pub flags: Vec<Flag>,
}

impl Points {
    pub fn frames(&self) -> impl Iterator<Item = i64> {
        let range = self.range.iter().flat_map(|r| [r.start, r.end]);
        range.chain(self.flags.iter().map(|f| f.frame))
    }

    /// An end is the last frame before it, which is the one that is still in the video.
    pub fn edits(&self, map: &TimeMap) -> BTreeSet<i64> {
        let starts = map.clips().iter().map(|c| c.first_frame);
        let last = map.frames() - 1;
        let range = self.range.iter().flat_map(|r| [r.start, r.end - 1]);
        let flags = self.flags.iter().map(|f| f.frame);
        let all = starts.chain([last]).chain(range).chain(flags);
        all.filter(|frame| (0..=last).contains(frame)).collect()
    }
}

pub fn next(edits: &BTreeSet<i64>, frame: i64, is_forward: bool) -> Option<i64> {
    if is_forward {
        edits.range(frame + 1..).next().copied()
    } else {
        edits.range(..frame).next_back().copied()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::super::layout::tests::document;
    use super::*;
    use es_model::studio::{FrameRate, Marker};

    const SECOND: i64 = Ticks::PER_SECOND;

    fn places(map: &TimeMap, range: Option<EditRange>) -> Range<i64> {
        map.range_of(range.unwrap()).unwrap()
    }

    #[test]
    fn one_point_alone_leaves_the_other_at_the_videos_own_end() {
        let doc = document(&[(0, 10, 100), (20, 30, 100)]);
        let map = TimeMap::new(&doc);
        assert_eq!(places(&map, with_start(&map, None, 100)), 100..600);
        assert_eq!(places(&map, with_end(&map, None, 401)), 0..401);
    }

    #[test]
    fn a_point_past_the_other_moves_the_other_to_the_videos_end() {
        let doc = document(&[(0, 10, 100), (20, 30, 100)]);
        let map = TimeMap::new(&doc);
        let range = with_end(&map, with_start(&map, None, 100), 401);
        assert_eq!(places(&map, range), 100..401);
        assert_eq!(places(&map, with_start(&map, range, 200)), 200..401);
        assert_eq!(places(&map, with_start(&map, range, 401)), 401..600);
        assert_eq!(places(&map, with_end(&map, range, 90)), 0..90);
        assert_eq!(places(&map, with_end(&map, range, 101)), 100..101);
    }

    #[test]
    fn the_first_and_the_last_frame_of_every_clip_can_be_ends() {
        for percent in [25, 50, 100, 150, 200, 400, 800] {
            let doc = document(&[(0, 10, 100), (20, 60, percent), (70, 80, 100)]);
            let map = TimeMap::new(&doc);
            let clip = map.clips()[1].output();
            let slack = i64::from(100 / percent.min(100)) - 1;
            for frame in [clip.start, clip.start + 1, clip.start + 7, clip.end - 1] {
                let start = places(&map, with_start(&map, None, frame)).start;
                assert!((frame - slack..=frame).contains(&start), "{percent} %");
                let end = places(&map, with_end(&map, None, frame + 1)).end;
                assert!(
                    (frame + 1..=frame + 1 + slack).contains(&end),
                    "{percent} %"
                );
            }
        }
    }

    #[test]
    fn a_range_keeps_its_place_when_a_point_was_cut_away() {
        let doc = document(&[(0, 10, 100), (20, 30, 100)]);
        let map = TimeMap::new(&doc);
        let range = with_end(&map, with_start(&map, None, 100), 401);
        let cut = TimeMap::new(&document(&[(5, 10, 100), (20, 30, 100)]));
        assert!(cut.range_of(range.unwrap()).is_err());
        let again = with_start(&cut, range, 10);
        assert_eq!(places(&cut, again), 10..251, "the end is where it was");
    }

    #[test]
    fn moved_clips_do_not_end_the_part_early() {
        let doc = document(&[(50, 60, 100), (10, 20, 100), (0, 10, 100)]);
        let map = TimeMap::new(&doc);
        let range = places(&map, with_start(&map, None, 30));
        assert_eq!(range, 30..899, "the end is also where the second begins");
    }

    #[test]
    fn a_piece_that_plays_twice_can_only_be_told_where_it_plays_first() {
        let doc = document(&[(0, 10, 100), (0, 10, 100)]);
        let map = TimeMap::new(&doc);
        assert_eq!(places(&map, with_end(&map, None, 200)), 0..200);
        assert_eq!(with_end(&map, None, 500), None);
        assert_eq!(with_start(&map, None, 330), None);
    }

    fn marked(doc: &mut EditDocument, second: i64, name: &str) {
        let time = SourceTime {
            source: doc.sources[0].id,
            at: Ticks(second * SECOND),
        };
        let id = doc.next_id.mint();
        let name = name.into();
        doc.markers.push(Marker { id, time, name });
    }

    #[test]
    fn a_marker_is_in_every_clip_that_plays_its_moment_and_in_no_other() {
        let mut doc = document(&[(20, 30, 100), (0, 10, 200), (5, 25, 100)]);
        marked(&mut doc, 22, " twice ");
        marked(&mut doc, 6, "");
        marked(&mut doc, 40, "cut out");
        let map = TimeMap::new(&doc);
        let flags = flags(&doc, &map);
        let shown: Vec<_> = flags.iter().map(|f| (f.frame, f.name.as_str())).collect();
        let last = 300 + 150;
        assert_eq!(
            shown,
            [
                (60, "twice"),
                (300 + 90, ""),
                (last + 30, ""),
                (last + 17 * 30, "twice")
            ]
        );
        assert!(
            flags
                .iter()
                .all(|f| map.clip_at(f.frame).unwrap().1.id == f.clip)
        );
    }

    #[test]
    fn a_new_marker_is_on_the_frame_it_was_put_on() {
        for fps in [FrameRate::FPS_30, FrameRate::new(30_000, 1001).unwrap()] {
            for percent in [50, 100, 150, 200] {
                let mut doc = document(&[(3, 10, 100), (20, 60, percent)]);
                doc.fps = fps;
                let map = TimeMap::new(&doc);
                let first = map.clips()[1].first_frame;
                for frame in [0, 1, 77, first - 1, first, first + 13] {
                    let time = marker_time(&map, frame).unwrap();
                    if map.clips().iter().all(|c| c.first_frame != frame) {
                        assert_eq!(time.at, fps.frame_start(fps.nearest_frame(time.at)));
                    }
                    let shown = map.frames_of(time).next().unwrap();
                    let slack = i64::from(percent == 50);
                    assert!((frame - slack..=frame).contains(&shown), "{frame} {shown}");
                }
            }
        }
    }

    #[test]
    fn edit_points_are_in_order_and_each_is_a_frame_of_the_video() {
        let mut doc = document(&[(0, 10, 100), (20, 30, 100)]);
        marked(&mut doc, 25, "");
        marked(&mut doc, 2, "");
        let map = TimeMap::new(&doc);
        let points = Points {
            range: Some(30..450),
            flags: flags(&doc, &map),
        };
        let edits = points.edits(&map);
        let all: Vec<i64> = edits.iter().copied().collect();
        assert_eq!(all, [0, 30, 60, 300, 449, 450, 599]);
        assert_eq!(next(&edits, 60, true), Some(300));
        assert_eq!(next(&edits, 61, false), Some(60));
        assert_eq!(next(&edits, 60, false), Some(30));
        assert_eq!(
            (next(&edits, 599, true), next(&edits, 0, false)),
            (None, None)
        );
        let empty = TimeMap::new(&document(&[]));
        assert!(Points::default().edits(&empty).is_empty());
    }
}
