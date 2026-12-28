use super::piece::bar::Edge;
use super::scale::Scale;
use es_media::{Peak, Peaks};
use es_model::studio::{EditDocument, FrameRate, Speed, Ticks};
use es_studio::{MappedClip, TimeMap};
use std::ops::Range;

pub const BAR_PITCH: f64 = 3.;
const NARROWEST_WITH_PICTURES: f64 = 14.;
const HANDLE: f64 = 8.;
const NARROWEST_HANDLE: f64 = 3.;
const ROOM_TO_SELECT: f64 = 10.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile {
    pub left: f64,
    pub right: f64,
    pub at: Ticks,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub x: f64,
    pub loudness: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    pub frame: i64,
    pub removed: Ticks,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub frames: Range<f64>,
    pub start: Ticks,
    pub speed: Speed,
}

impl From<&MappedClip> for Part {
    fn from(clip: &MappedClip) -> Part {
        let Range { start, end } = clip.output();
        Part {
            frames: start as f64..end as f64,
            start: clip.span.start,
            speed: clip.speed,
        }
    }
}

pub fn edges(scale: &Scale, clip: &MappedClip) -> (f64, f64) {
    let Range { start, end } = clip.output();
    (scale.x(start as f64), scale.x(end as f64))
}

pub fn handle(width: f64) -> f64 {
    let room = ((width - ROOM_TO_SELECT) / 2.).min(HANDLE);
    if room < NARROWEST_HANDLE { 0. } else { room }
}

pub fn grip((left, right): (f64, f64), x: f64) -> Option<Edge> {
    let handle = handle(right - left);
    if x < left + handle {
        Some(Edge::Start)
    } else if x > right - handle {
        Some(Edge::End)
    } else {
        None
    }
}

pub fn visible<'a>(map: &'a TimeMap, scale: &Scale) -> &'a [MappedClip] {
    let clips = map.clips();
    let Range { start, end } = scale.visible();
    let first = clips.partition_point(|c| c.output().end <= start);
    let last = clips.partition_point(|c| c.first_frame < end);
    &clips[first..last.max(first)]
}

pub fn a_frame(fps: FrameRate, speed: Speed) -> f64 {
    Ticks::PER_SECOND as f64 / fps.as_f64() * f64::from(speed.percent()) / 100.
}

fn moment(scale: &Scale, fps: FrameRate, part: &Part, x: f64) -> f64 {
    let frames = scale.frame(x) - part.frames.start;
    part.start.0 as f64 + frames * a_frame(fps, part.speed)
}

/// Times are on a coarse grid, so that a small change of zoom asks for the same pictures again.
pub fn tiles(scale: &Scale, fps: FrameRate, clip: &MappedClip, width: f64) -> Vec<Tile> {
    let (left, right) = edges(scale, clip);
    if right - left < NARROWEST_WITH_PICTURES {
        return Vec::new();
    }
    let first = (-left / width).floor().max(0.) as i64;
    let end = ((right.min(scale.width()) - left) / width).ceil() as i64;
    let long = width / scale.per_frame() * a_frame(fps, clip.speed);
    let part = Part::from(clip);
    let grid = 2f64.powf(long.log2().floor());
    let last_moment = (clip.span.end - Ticks(1)).max(clip.span.start);
    (first..end)
        .map(|i| {
            let x = left + i as f64 * width;
            let near = (moment(scale, fps, &part, x) / grid).round() * grid;
            Tile {
                left: x,
                right: (x + width).min(right),
                at: Ticks(near as i64).clamp(clip.span.start, last_moment),
            }
        })
        .collect()
}

pub fn bars(
    scale: &Scale,
    fps: FrameRate,
    part: &Part,
    later: Ticks,
    read: impl Fn(usize, Range<usize>) -> Vec<Peak>,
) -> Vec<Bar> {
    let (left, right) = (scale.x(part.frames.start), scale.x(part.frames.end));
    let long = BAR_PITCH / scale.per_frame() * a_frame(fps, part.speed);
    let level = (0..Peaks::LEVELS)
        .rev()
        .find(|level| Peaks::span(*level).0 as f64 <= long)
        .unwrap_or(0);
    let span = Peaks::span(level).0 as f64;
    let first = (-left / BAR_PITCH).floor().max(0.) as i64;
    let end = ((right.min(scale.width()) - left) / BAR_PITCH).floor() as i64;
    let x = |i: i64| left + i as f64 * BAR_PITCH;
    let bucket = |x: f64| (moment(scale, fps, part, x) - later.0 as f64) / span;
    let from = bucket(x(first)).floor().max(0.) as usize;
    let to = (bucket(x(end)).ceil() + 1.).max(0.) as usize;
    let peaks = read(level, from..to.max(from));
    let loudness = |i: i64| {
        let i = usize::try_from(i).ok()?.checked_sub(from)?;
        let peak = peaks.get(i)?;
        let most = peak.low.unsigned_abs().max(peak.high.unsigned_abs());
        Some(f64::from(most) / f64::from(i16::MAX))
    };
    (first..end)
        .map(|i| {
            let (a, b) = (bucket(x(i)), bucket(x(i + 1)));
            let all = a.floor() as i64..(b.ceil() as i64).max(a.floor() as i64 + 1);
            let most = all.filter_map(loudness).fold(0., f64::max);
            Bar {
                x: x(i),
                loudness: most.min(1.),
            }
        })
        .collect()
}

pub fn cuts(doc: &EditDocument, map: &TimeMap) -> Vec<Cut> {
    let clips = map.clips();
    let least = Ticks::PER_SECOND as f64 / doc.fps.as_f64() / 2.;
    let mut cuts = Vec::new();
    let mut add = |frame, removed: Ticks| {
        if removed.0 as f64 > least {
            cuts.push(Cut { frame, removed });
        }
    };
    if let Some(first) = clips.first() {
        add(0, first.span.start);
    }
    for pair in clips.windows(2) {
        if pair[0].span.source == pair[1].span.source {
            add(pair[1].first_frame, pair[1].span.start - pair[0].span.end);
        }
    }
    if let Some(last) = clips.last() {
        let source = doc.source(last.span.source);
        let left = source.map_or(Ticks::ZERO, |s| s.duration - last.span.end);
        add(map.frames(), left);
    }
    cuts
}

/// Where the picture at a frame is after an edit, or the nearest place that is left.
pub fn same_picture(before: &TimeMap, after: &TimeMap, frame: i64) -> i64 {
    let last = (after.frames() - 1).max(0);
    let Some((index, clip)) = before.clip_at(frame) else {
        return frame.min(last);
    };
    let place = |of: &MappedClip| after.clips().iter().find(|c| c.id == of.id);
    if let Some(kept) = place(clip) {
        let Some((_, time)) = before.source_at(frame) else {
            return kept.first_frame;
        };
        let mut frames = after.frames_of(time);
        return match frames.find(|f| kept.output().contains(f)) {
            Some(same) => same,
            None if time.at < kept.span.start => kept.first_frame,
            None => kept.output().end - 1,
        };
    }
    let next = before.clips()[index..].iter().find_map(place);
    next.map_or(last, |next| next.first_frame)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use es_model::studio::{Clip, Source, SourceId, SourceKind, SourceSpan};
    use std::cell::Cell;
    use std::collections::BTreeSet;

    const SECOND: i64 = Ticks::PER_SECOND;

    pub fn document(clips: &[(i64, i64, u32)]) -> EditDocument {
        let mut doc = EditDocument::default();
        let source: SourceId = doc.next_id.mint();
        doc.sources.push(Source {
            id: source,
            kind: SourceKind::Recorded,
            path: "screen.mkv".into(),
            camera_path: None,
            duration: Ticks(1000 * SECOND),
            width: 1920,
            height: 1080,
            rotation: 0,
            fps: FrameRate::FPS_30,
            offsets: Default::default(),
        });
        for &(start, end, percent) in clips {
            let span = SourceSpan {
                source,
                start: Ticks(start * SECOND),
                end: Ticks(end * SECOND),
            };
            let mut clip = Clip::new(doc.next_id.mint(), span);
            clip.speed_percent = Speed::from_percent(percent).unwrap_or(Speed::NORMAL);
            doc.clips.push(clip);
        }
        doc
    }

    fn view(map: &TimeMap, per_frame: f64) -> Scale {
        let mut scale = Scale::default();
        scale.set_width(1000.);
        scale.set_frames(map.frames());
        scale.zoom_to(per_frame, 0.);
        scale
    }

    #[test]
    fn only_clips_and_tiles_in_view_are_asked_for() {
        let clips: Vec<_> = (0..300).map(|i| (i * 3, i * 3 + 2, 100)).collect();
        let doc = document(&clips);
        let map = TimeMap::new(&doc);
        let mut scale = view(&map, 16.);
        scale.pan(100_000.);
        let shown = visible(&map, &scale);
        assert!((1..=3).contains(&shown.len()), "{}", shown.len());
        let long = document(&[(0, 900, 100)]);
        let map = TimeMap::new(&long);
        let mut scale = view(&map, 16.);
        scale.pan(200_000.);
        let tiles = tiles(&scale, long.fps, &map.clips()[0], 100.);
        assert!((10..=12).contains(&tiles.len()), "{}", tiles.len());
        assert!(tiles[0].left <= 0. && tiles[0].right > 0.);
        assert!(tiles.windows(2).all(|t| t[0].right == t[1].left));
    }

    #[test]
    fn a_tile_shows_the_moment_at_its_left_edge_at_any_speed() {
        let doc = document(&[(5, 65, 200), (100, 160, 50)]);
        let map = TimeMap::new(&doc);
        let scale = view(&map, 1.);
        for clip in map.clips() {
            for tile in tiles(&scale, doc.fps, clip, 100.) {
                let frame = scale.nearest_frame(tile.left);
                let Some((_, exact)) = map.source_at(frame) else {
                    panic!("no clip at {frame}");
                };
                let tile_long = 100. / 30. * f64::from(clip.speed.percent()) / 100.;
                let away = (tile.at - exact.at).to_seconds().abs();
                assert!(away <= tile_long / 2. + 0.05, "{away} s in {tile_long} s");
                assert!(tile.at >= clip.span.start && tile.at < clip.span.end);
            }
        }
    }

    #[test]
    fn zooming_slowly_asks_for_few_new_pictures() {
        let doc = document(&[(0, 600, 100)]);
        let map = TimeMap::new(&doc);
        let mut times = BTreeSet::new();
        let steps = 40;
        for step in 0..steps {
            let scale = view(&map, 0.5 + 0.4 * f64::from(step) / f64::from(steps));
            let tiles = tiles(&scale, doc.fps, &map.clips()[0], 100.);
            times.extend(tiles.iter().map(|t| t.at));
        }
        assert!(times.len() < 40, "{} pictures", times.len());
    }

    #[test]
    fn a_waveform_follows_the_cut_the_speed_and_the_offset() {
        let doc = document(&[(10, 30, 200)]);
        let map = TimeMap::new(&doc);
        let scale = view(&map, 2.);
        let loud_at = 20;
        let read = |level: usize, range: Range<usize>| {
            let span = Peaks::span(level).0;
            range
                .map(|i| {
                    let loud =
                        (i as i64 * span..(i as i64 + 1) * span).contains(&(loud_at * SECOND));
                    let high = if loud { i16::MAX } else { 0 };
                    Peak { low: 0, high }
                })
                .collect()
        };
        for later in [0, 2] {
            let bars = bars(
                &scale,
                doc.fps,
                &Part::from(&map.clips()[0]),
                Ticks(later * SECOND),
                read,
            );
            let loud: Vec<f64> = bars
                .iter()
                .filter(|b| b.loudness > 0.9)
                .map(|b| b.x)
                .collect();
            let output = (loud_at + later - 10) as f64 / 2. * 30.;
            let expected = scale.x(output);
            assert!(!loud.is_empty());
            for x in loud {
                assert!((x - expected).abs() <= 2. * BAR_PITCH, "{x} for {expected}");
            }
        }
    }

    #[test]
    fn a_waveform_reads_only_what_is_in_view() {
        let doc = document(&[(0, 1000, 100)]);
        let map = TimeMap::new(&doc);
        for per_frame in [0.0, 0.5, 16.] {
            let mut scale = view(&map, per_frame);
            scale.pan(5000.);
            let read = Cell::new(0);
            let part = Part::from(&map.clips()[0]);
            let bars = bars(&scale, doc.fps, &part, Ticks::ZERO, |_, range| {
                read.set(range.len());
                Vec::new()
            });
            assert!(bars.len() <= 335);
            assert!(read.get() < 335 * 5, "{} peaks", read.get());
        }
    }

    #[test]
    fn handles_leave_room_to_select_a_narrow_clip() {
        let doc = document(&[(0, 100, 100), (100, 101, 100)]);
        let map = TimeMap::new(&doc);
        for per_frame in [0.4, 0.6, 1., 4.] {
            let mut scale = view(&map, per_frame);
            scale.pan(1e9);
            let clip = &map.clips()[1];
            let (left, right) = edges(&scale, clip);
            let at = |x| grip((left, right), x);
            assert_eq!(at((left + right) / 2.), None);
            let is_wide = right - left >= 16.;
            assert_eq!(at(left + 1.), is_wide.then_some(Edge::Start));
            assert_eq!(at(right - 1.), is_wide.then_some(Edge::End));
            let handle = handle(right - left);
            assert!(handle <= 8. && right - left - 2. * handle >= 10.);
        }
    }

    #[test]
    fn a_split_leaves_no_mark_and_a_cut_does() {
        let doc = document(&[(0, 10, 100), (10, 20, 100), (25, 1000, 100)]);
        let map = TimeMap::new(&doc);
        let cut = Cut {
            frame: 600,
            removed: Ticks(5 * SECOND),
        };
        assert_eq!(cuts(&doc, &map), [cut]);
        let doc = document(&[(3, 990, 100)]);
        let map = TimeMap::new(&doc);
        let ends: Vec<i64> = cuts(&doc, &map).iter().map(|c| c.frame).collect();
        assert_eq!(ends, [0, map.frames()]);
    }

    #[test]
    fn the_playhead_stays_with_its_picture_or_at_the_cut() {
        let doc = document(&[(0, 10, 100), (20, 30, 100), (40, 50, 100)]);
        let before = TimeMap::new(&doc);
        let without = |index: &[usize]| {
            let mut doc = doc.clone();
            let mut i = 0;
            doc.clips.retain(|_| {
                i += 1;
                !index.contains(&(i - 1))
            });
            TimeMap::new(&doc)
        };
        assert_eq!(same_picture(&before, &without(&[1]), 450), 300);
        assert_eq!(same_picture(&before, &without(&[1]), 100), 100);
        assert_eq!(same_picture(&before, &without(&[1]), 700), 400);
        assert_eq!(same_picture(&before, &without(&[2]), 700), 599);
        assert_eq!(same_picture(&before, &without(&[0, 1, 2]), 700), 0);

        let mut trimmed = doc.clone();
        trimmed.clips[1].span.start = Ticks(24 * SECOND);
        trimmed.clips[1].span.end = Ticks(28 * SECOND);
        let trimmed = TimeMap::new(&trimmed);
        assert_eq!(same_picture(&before, &trimmed, 450), 330, "still there");
        assert_eq!(same_picture(&before, &trimmed, 330), 300, "cut off before");
        assert_eq!(same_picture(&before, &trimmed, 590), 419, "cut off after");
        assert_eq!(same_picture(&before, &trimmed, 610), 430, "in the next");
    }
}
