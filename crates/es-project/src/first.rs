use crate::error::{Error, Result};
use crate::sources::shown;
use es_media::Info;
use es_model::studio::{
    Clip, EditDocument, FrameRate, Offsets, SoundTrack, Source, SourceId, SourceKind, SourceSpan,
    Ticks,
};
use es_model::{AudioTrack, RecordingCapture};
use es_store::media::PROJECT_VIDEOS;
use std::path::{Path, PathBuf};

pub(crate) fn document(dir: &Path, capture: &RecordingCapture) -> Result<EditDocument> {
    let path = movie(dir, capture)?;
    let file = dir.join(&path);
    let info = es_media::probe(&file).map_err(|source| Error::Movie { path: file, source })?;
    let fps = rate(capture, &info);
    let mut doc = EditDocument {
        fps,
        ..EditDocument::default()
    };
    let source = source(doc.next_id.mint(), SourceKind::Recorded, path, &info, fps);
    let whole = SourceSpan {
        source: source.id,
        start: Ticks::ZERO,
        end: source.duration,
    };
    doc.clips.push(Clip::new(doc.next_id.mint(), whole));
    let roles = roles(capture);
    let known = roles.len() == info.audio.len();
    doc.audio.tracks = (0..)
        .zip(&info.audio)
        .map(|(i, _)| {
            let role = roles.get(i as usize).copied().filter(|_| known);
            SoundTrack::new(source.id, i, role)
        })
        .collect();
    doc.sources.push(source);
    Ok(doc)
}

pub(crate) fn source(
    id: SourceId,
    kind: SourceKind,
    path: PathBuf,
    info: &Info,
    fps: FrameRate,
) -> Source {
    let (width, height) = shown(info.width, info.height, info.rotation);
    Source {
        id,
        kind,
        path,
        camera_path: None,
        duration: info.duration,
        width,
        height,
        rotation: info.rotation,
        fps,
        offsets: Offsets::default(),
    }
}

fn movie(dir: &Path, capture: &RecordingCapture) -> Result<PathBuf> {
    let mut names = std::iter::once(capture.video_file.as_str())
        .chain(PROJECT_VIDEOS)
        .filter(|name| !name.is_empty());
    let looked_for = names.clone().next().unwrap_or_default();
    names
        .find(|name| dir.join(name).is_file())
        .map(PathBuf::from)
        .ok_or_else(|| Error::MovieMissing(dir.join(looked_for)))
}

/// A recorder that skips unchanged frames leaves a file whose own rate is an average.
fn rate(capture: &RecordingCapture, info: &Info) -> FrameRate {
    FrameRate::new(capture.fps, 1)
        .ok()
        .filter(|_| info.variable_rate)
        .unwrap_or(info.fps)
}

fn roles(capture: &RecordingCapture) -> Vec<AudioTrack> {
    if !capture.audio_tracks.is_empty() {
        return capture.audio_tracks.clone();
    }
    match (capture.includes_system_audio, capture.includes_microphone) {
        (true, false) => vec![AudioTrack::System],
        (false, true) => vec![AudioTrack::Mic],
        _ => Vec::new(),
    }
}
