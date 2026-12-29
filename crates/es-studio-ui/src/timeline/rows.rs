use super::drawings::DrawnShape;
use super::images::{Image, images};
use super::kinds::levelled::{levelled, levels};
use super::masks::Masked;
use super::sounds::{Sound, sounds};
use super::titles::Titled;
use crate::strings::fl;
use es_model::AudioTrack;
use es_model::studio::{EditDocument, SoundMedia, SoundTrack, SourceKind};
use es_studio::TimeMap;
use es_ui::icons::IconName;
use std::ops::Range;

pub const TICKS: f64 = 24.;
pub const RULER: f64 = TICKS + 18.;
const TOP: f64 = 8.;
const GAP: f64 = 6.;
const CLIPS: f64 = 64.;
const SOUND: f64 = 44.;
const LEAST_SOUND: f64 = 28.;
pub const BARS: f64 = 26.;
const IMAGES: f64 = 36.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Captions,
    /// Counted up from the video: an image lies over those in the rows below it.
    Images(usize),
    Titles(usize),
    Drawings(usize),
    Zooms,
    Masks(usize),
    Clips,
    Sound(usize),
    More(usize, usize),
    Files(usize),
}

impl Kind {
    fn is_sound(self) -> bool {
        matches!(self, Kind::Sound(_) | Kind::More(..) | Kind::Files(_))
    }

    pub fn track(self) -> Option<usize> {
        match self {
            Kind::Sound(index) | Kind::More(index, _) => Some(index),
            Kind::Captions
            | Kind::Images(_)
            | Kind::Titles(_)
            | Kind::Drawings(_)
            | Kind::Zooms
            | Kind::Masks(_)
            | Kind::Clips
            | Kind::Files(_) => None,
        }
    }

    pub fn is_on_track(self, track: Kind) -> bool {
        match (self, track) {
            (Kind::Images(_), Kind::Images(_))
            | (Kind::Titles(_), Kind::Titles(_))
            | (Kind::Drawings(_), Kind::Drawings(_))
            | (Kind::Masks(_), Kind::Masks(_)) => true,
            _ => match track.track() {
                Some(index) => self.track() == Some(index),
                None => self == track,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub kind: Kind,
    pub name: String,
    pub icon: IconName,
    pub is_more: bool,
    pub is_off: bool,
    pub top: f64,
    pub height: f64,
}

fn plays(doc: &EditDocument, track: &SoundTrack) -> bool {
    let media = SoundMedia::Track {
        source: track.source,
        audio_index: track.audio_index,
    };
    let is_tied = doc.clips.iter().any(|c| c.span.source == track.source);
    is_tied || doc.audio.pieces.iter().any(|p| p.media == media)
}

fn sound_name(doc: &EditDocument, track: &SoundTrack) -> String {
    match track.role {
        Some(AudioTrack::Mic) => return fl!("studio-lane-mic"),
        Some(AudioTrack::System) => return fl!("studio-lane-system"),
        None => {}
    }
    doc.source(track.source)
        .filter(|s| s.kind == SourceKind::Imported)
        .and_then(|s| s.path.file_stem())
        .map_or_else(
            || fl!("studio-lane-sound"),
            |stem| stem.to_string_lossy().into_owned(),
        )
}

fn files_name(sounds: &[Sound], kind: Kind) -> String {
    let mut names: Vec<&str> = Vec::new();
    for sound in sounds.iter().filter(|s| s.row == kind) {
        let name = sound.file.as_deref().unwrap_or_default();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(", ")
}

pub fn rows(doc: &EditDocument) -> Vec<Row> {
    let map = TimeMap::new(doc);
    rows_of(
        doc,
        false,
        &images(doc),
        (
            &levelled(doc, &map),
            &levelled(doc, &map),
            &levelled(doc, &map),
        ),
        &sounds(doc, &map),
    )
}

pub fn free_row(rows: &mut Vec<Vec<Range<i64>>>, places: Vec<Range<i64>>) -> usize {
    let is_free = |row: &Vec<Range<i64>>| {
        let is_apart = |a: &Range<i64>, b: &Range<i64>| a.end <= b.start || b.end <= a.start;
        row.iter().all(|a| places.iter().all(|b| is_apart(a, b)))
    };
    let free = rows.iter().position(is_free).unwrap_or(rows.len());
    rows.resize_with(rows.len().max(free + 1), Vec::new);
    rows[free].extend(places);
    free
}

pub fn rows_of(
    doc: &EditDocument,
    has_captions: bool,
    images: &[Image],
    (titles, drawings, masks): (&[Titled], &[DrawnShape], &[Masked]),
    sounds: &[Sound],
) -> Vec<Row> {
    let mut kinds: Vec<Kind> = sounds.iter().map(|s| s.row).collect();
    kinds.dedup();
    let mut rows = Vec::new();
    let bars = |rows: &mut Vec<Row>, count, kind: fn(usize) -> Kind, name: String, icon| {
        for level in 0..count {
            rows.push(Row {
                kind: kind(level),
                name: name.clone(),
                icon,
                is_more: level > 0,
                is_off: false,
                top: next(rows),
                height: BARS,
            });
        }
    };
    let (captions, name) = (usize::from(has_captions), fl!("studio-tab-captions"));
    bars(
        &mut rows,
        captions,
        |_| Kind::Captions,
        name,
        IconName::Captions,
    );
    let titles = levels(titles);
    let name = fl!("studio-lane-titles");
    bars(&mut rows, titles, Kind::Titles, name, IconName::Heading);
    let highest = images.iter().map(|image| image.level).max();
    for level in highest.into_iter().flat_map(|highest| (0..=highest).rev()) {
        rows.push(Row {
            kind: Kind::Images(level),
            name: fl!("studio-lane-images"),
            icon: IconName::Images,
            is_more: Some(level) != highest,
            is_off: false,
            top: next(&rows),
            height: IMAGES,
        });
    }
    let drawings = levels(drawings);
    let name = fl!("studio-lane-drawings");
    bars(&mut rows, drawings, Kind::Drawings, name, IconName::Type);
    if !doc.zoom.cues.is_empty() {
        rows.push(Row {
            kind: Kind::Zooms,
            name: fl!("studio-lane-zoom"),
            icon: IconName::ZoomIn,
            is_more: false,
            is_off: !doc.zoom.enabled,
            top: next(&rows),
            height: BARS,
        });
    }
    let masks = levels(masks);
    let name = fl!("studio-lane-masks");
    bars(&mut rows, masks, Kind::Masks, name, IconName::Droplet);
    rows.push(Row {
        kind: Kind::Clips,
        name: fl!("studio-lane-video"),
        icon: IconName::Film,
        is_more: false,
        is_off: false,
        top: next(&rows),
        height: CLIPS,
    });
    let tracks = doc.audio.tracks.iter().enumerate();
    for (index, track) in tracks.filter(|(_, t)| plays(doc, t)) {
        let is_off = track.mute || track.volume <= 0.;
        let name = sound_name(doc, track);
        let same = |t: &&SoundTrack| plays(doc, t) && sound_name(doc, t) == name;
        let number = doc.audio.tracks[..=index].iter().filter(same).count();
        let is_shared = doc.audio.tracks.iter().filter(same).count() > 1;
        let icon = match track.role {
            _ if is_off => IconName::VolumeOff,
            Some(AudioTrack::Mic) => IconName::Mic,
            _ => IconName::Volume2,
        };
        let name = if is_shared {
            fl!("studio-lane-numbered", name = name, number = number)
        } else {
            name
        };
        let more = kinds.iter().copied();
        let more = more.filter(|kind| matches!(kind, Kind::More(of, _) if *of == index));
        for kind in [Kind::Sound(index)].into_iter().chain(more) {
            rows.push(Row {
                kind,
                name: name.clone(),
                icon,
                is_more: matches!(kind, Kind::More(..)),
                is_off,
                top: next(&rows),
                height: SOUND,
            });
        }
    }
    let files = kinds.into_iter();
    for kind in files.filter(|kind| matches!(kind, Kind::Files(_))) {
        let mut here = sounds.iter().filter(|s| s.row == kind);
        rows.push(Row {
            kind,
            name: files_name(sounds, kind),
            icon: match here.all(|s| s.is_muted) {
                true => IconName::VolumeOff,
                false => IconName::Music,
            },
            is_more: false,
            is_off: false,
            top: next(&rows),
            height: SOUND,
        });
    }
    rows
}

fn next(rows: &[Row]) -> f64 {
    rows.last().map_or(TOP, |row| row.top + row.height + GAP)
}

pub fn top_of(kind: Kind, rows: &[Row]) -> f64 {
    let mut rows = rows.iter();
    rows.find(|row| row.kind == kind).map_or(TOP, |row| row.top)
}

/// Rows that are not always there take their room from the sound, so that no lane is pushed out of view.
pub fn fit(rows: &mut [Row], room: f64) {
    let is_added = |row: &&Row| !matches!(row.kind, Kind::Clips | Kind::Sound(_));
    let added = rows.iter().filter(is_added).map(|row| row.height + GAP);
    let over = (bottom(rows) - room).clamp(0., added.sum());
    let count = rows.iter().filter(|r| r.kind.is_sound()).count() as f64;
    if count == 0. {
        return;
    }
    let less = (over / count).min(SOUND - LEAST_SOUND);
    let mut up = 0.;
    for row in rows {
        row.top -= up;
        if row.kind.is_sound() {
            row.height -= less;
            up += less;
        }
    }
}

pub fn bottom(rows: &[Row]) -> f64 {
    rows.last().map_or(TOP, |row| row.top + row.height)
}

pub fn whole_height(rows: &[Row]) -> f64 {
    bottom(rows) + TOP
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_model::studio::{
        Clip, CueOrigin, FrameRate, SoundFile, SoundPiece, Source, SourceId, SourceSpan, Ticks,
        ZoomCue,
    };

    fn add(doc: &mut EditDocument, kind: SourceKind, path: &str, is_played: bool) -> SourceId {
        let id = doc.next_id.mint();
        let duration = Ticks(Ticks::PER_SECOND);
        doc.sources.push(Source {
            id,
            kind,
            path: path.into(),
            camera_path: None,
            duration,
            width: 16,
            height: 9,
            rotation: 0,
            fps: FrameRate::FPS_30,
            offsets: Default::default(),
        });
        if is_played {
            let span = SourceSpan {
                source: id,
                start: Ticks::ZERO,
                end: duration,
            };
            doc.clips.push(Clip::new(doc.next_id.mint(), span));
        }
        id
    }

    #[test]
    fn each_track_that_plays_has_a_lane_with_a_name_of_its_own() {
        let mut doc = EditDocument::default();
        let own = add(&mut doc, SourceKind::Recorded, "screen.mkv", true);
        let other = add(&mut doc, SourceKind::Imported, "in/Talk at noon.mp4", true);
        let unused = add(&mut doc, SourceKind::Imported, "unused.mp4", false);
        doc.audio.tracks = vec![
            SoundTrack::new(own, 0, Some(AudioTrack::Mic)),
            SoundTrack::new(own, 1, Some(AudioTrack::System)),
            SoundTrack::new(unused, 0, None),
            SoundTrack::new(other, 0, None),
            SoundTrack::new(other, 1, None),
        ];
        doc.audio.tracks[1].mute = true;
        let rows = rows(&doc);
        let shown: Vec<_> = rows.iter().map(|r| (r.kind, r.name.as_str())).collect();
        assert_eq!(
            shown,
            [
                (Kind::Clips, "Video"),
                (Kind::Sound(0), "Microphone"),
                (Kind::Sound(1), "System audio"),
                (Kind::Sound(3), "Talk at noon 1"),
                (Kind::Sound(4), "Talk at noon 2"),
            ]
        );
        let off: Vec<bool> = rows.iter().map(|r| r.is_off).collect();
        assert_eq!(off, [false, false, true, false, false]);
        let apart = |r: &[Row]| r[0].top + r[0].height < r[1].top;
        assert!(rows.windows(2).all(apart));
    }

    #[test]
    fn sounds_that_overlap_have_rows_under_each_other_and_others_share_one() {
        let mut doc = EditDocument::default();
        let own = add(&mut doc, SourceKind::Recorded, "screen.mkv", true);
        doc.audio.tracks = vec![
            SoundTrack::new(own, 0, Some(AudioTrack::Mic)),
            SoundTrack::new(own, 1, Some(AudioTrack::System)),
        ];
        let mut put = |media: SoundMedia, at: i64| {
            let (end, at) = (Ticks::from_millis(500), Ticks::from_millis(at));
            let id = doc.next_id.mint();
            let piece = SoundPiece::new(id, media, Ticks::ZERO, end, at);
            doc.audio.pieces.push(piece);
        };
        let mic = SoundMedia::Track {
            source: own,
            audio_index: 0,
        };
        for at in [2000, 500, 1000, 700] {
            put(mic, at);
        }
        for (path, at) in [("in/Bell.wav", 0), ("Rain.mp3", 500), ("Bell.wav", 700)] {
            let id = doc.next_id.mint();
            doc.audio.files.push(SoundFile {
                id,
                path: path.into(),
                duration: Ticks::from_millis(500),
            });
            let (end, at) = (Ticks::from_millis(500), Ticks::from_millis(at));
            let media = SoundMedia::File { file: id };
            let piece = SoundPiece::new(doc.next_id.mint(), media, Ticks::ZERO, end, at);
            doc.audio.pieces.push(piece);
        }
        let rows = rows(&doc);
        let shown: Vec<_> = rows.iter().map(|r| (r.kind, r.name.as_str())).collect();
        assert_eq!(
            shown,
            [
                (Kind::Clips, "Video"),
                (Kind::Sound(0), "Microphone"),
                (Kind::More(0, 1), "Microphone"),
                (Kind::More(0, 2), "Microphone"),
                (Kind::Sound(1), "System audio"),
                (Kind::Files(0), "Bell, Rain"),
                (Kind::Files(1), "Bell"),
            ]
        );
        let sounds = sounds(&doc, &TimeMap::new(&doc));
        let of_the_mic = sounds.iter().filter(|s| s.media == mic);
        let places: Vec<_> = of_the_mic.map(|s| (s.row, s.frames.start)).collect();
        let first = Kind::Sound(0);
        let (second, third) = (Kind::More(0, 1), Kind::More(0, 2));
        let expected = [
            (first, 0),
            (first, 30),
            (first, 60),
            (second, 15),
            (third, 21),
        ];
        assert_eq!(places, expected);
    }

    #[test]
    fn the_lane_of_the_zooms_pushes_no_sound_out_of_view() {
        let mut doc = EditDocument::default();
        let own = add(&mut doc, SourceKind::Recorded, "screen.mkv", true);
        let mic = SoundTrack::new(own, 0, Some(AudioTrack::Mic));
        doc.audio.tracks = vec![mic, SoundTrack::new(own, 1, Some(AudioTrack::System))];
        let plain = rows(&doc);
        let room = bottom(&plain);
        let mut fitted = plain.clone();
        fit(&mut fitted, room - 50.);
        assert_eq!(fitted, plain, "without zooms all is as it was");
        let span = doc.clips[0].span;
        let cue = ZoomCue::new(doc.next_id.mint(), span, CueOrigin::Manual);
        doc.zoom.cues.push(cue);
        let mut with_zooms = rows(&doc);
        assert_eq!(with_zooms[0].kind, Kind::Zooms);
        fit(&mut with_zooms, room);
        assert_eq!(bottom(&with_zooms), room);
        let mut roomy = rows(&doc);
        fit(&mut roomy, 999.);
        assert_eq!(roomy, rows(&doc));
    }
}
