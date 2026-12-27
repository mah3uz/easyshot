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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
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
    let mut rows = vec![Row {
        kind: Kind::Clips,
        name: fl!("studio-lane-video"),
        icon: IconName::Film,
        is_off: false,
        top: TOP,
        height: CLIPS,
    }];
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
            top: bottom(&rows) + GAP,
            height: SOUND,
        });
    }
    rows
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
    use es_model::studio::{Clip, FrameRate, Source, SourceId, SourceSpan, Ticks};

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
}
