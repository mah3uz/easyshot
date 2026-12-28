use crate::strings::fl;
use es_model::AudioTrack;
use es_model::studio::{EditDocument, SoundTrack, SourceKind};
use es_ui::icons::IconName;

pub const TICKS: f64 = 24.;
pub const RULER: f64 = TICKS + 18.;
const TOP: f64 = 8.;
const GAP: f64 = 6.;
const CLIPS: f64 = 64.;
const SOUND: f64 = 44.;
const LEAST_SOUND: f64 = 28.;
const ZOOMS: f64 = 26.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Zooms,
    Clips,
    Sound(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub kind: Kind,
    pub name: String,
    pub icon: IconName,
    pub is_off: bool,
    pub top: f64,
    pub height: f64,
}

fn plays(doc: &EditDocument, track: &SoundTrack) -> bool {
    doc.clips.iter().any(|c| c.span.source == track.source)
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

pub fn rows(doc: &EditDocument) -> Vec<Row> {
    let mut rows = Vec::new();
    if !doc.zoom.cues.is_empty() {
        rows.push(Row {
            kind: Kind::Zooms,
            name: fl!("studio-lane-zoom"),
            icon: IconName::ZoomIn,
            is_off: !doc.zoom.enabled,
            top: TOP,
            height: ZOOMS,
        });
    }
    rows.push(Row {
        kind: Kind::Clips,
        name: fl!("studio-lane-video"),
        icon: IconName::Film,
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
        rows.push(Row {
            kind: Kind::Sound(index),
            name: if is_shared {
                fl!("studio-lane-numbered", name = name, number = number)
            } else {
                name
            },
            icon,
            is_off,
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

/// The zooms take their room from the sound, so that no lane is pushed out of view.
pub fn fit(rows: &mut [Row], room: f64) {
    let has_zooms = rows.iter().any(|row| row.kind == Kind::Zooms);
    let sounds = rows.iter().filter(|r| matches!(r.kind, Kind::Sound(_)));
    let count = sounds.count() as f64;
    let over = (bottom(rows) - room).clamp(0., ZOOMS + GAP);
    if !has_zooms || count == 0. {
        return;
    }
    let less = (over / count).min(SOUND - LEAST_SOUND);
    let mut up = 0.;
    for row in rows {
        row.top -= up;
        if let Kind::Sound(_) = row.kind {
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
        Clip, CueOrigin, FrameRate, Source, SourceId, SourceSpan, Ticks, ZoomCue,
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
