use crate::error::{Error, Result};
use es_media::{LaneError, Peak, Peaks};
use es_model::studio::{EditDocument, SourceId, Ticks};
use es_studio::SoundLevels;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::Duration;

const POLL: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeardTrack {
    pub source: SourceId,
    pub path: PathBuf,
    pub index: usize,
    pub later: Ticks,
    pub length: Ticks,
}

/// The second are the sources that play without any sound of their own.
pub fn heard_tracks(doc: &EditDocument) -> (Vec<HeardTrack>, Vec<SourceId>) {
    let (mut heard, mut without) = (Vec::new(), Vec::new());
    for source in &doc.sources {
        if !doc.clips.iter().any(|c| c.span.source == source.id) {
            continue;
        }
        let before = heard.len();
        let tracks = doc.audio.tracks.iter();
        let tracks = tracks.filter(|t| t.source == source.id && !t.mute && t.volume > 0.0);
        heard.extend(tracks.map(|track| HeardTrack {
            source: source.id,
            path: source.path.clone(),
            index: track.audio_index as usize,
            later: source.offsets.of(track.role),
            length: source.duration,
        }));
        if heard.len() == before {
            without.push(source.id);
        }
    }
    (heard, without)
}

pub fn sound_levels(
    dir: &Path,
    tracks: &[HeardTrack],
    progress: &mut dyn FnMut(f64) -> ControlFlow<()>,
) -> Result<Vec<SoundLevels>> {
    let whole = tracks.iter().map(|t| t.length.0).sum::<i64>().max(1) as f64;
    let mut before = 0;
    let mut levels = Vec::new();
    for track in tracks {
        let mut tell = |read: Ticks| {
            let done = (before + read.0.min(track.length.0)) as f64 / whole;
            match progress(done) {
                ControlFlow::Continue(()) => Ok(()),
                ControlFlow::Break(()) => Err(Error::Cancelled),
            }
        };
        tell(Ticks::ZERO)?;
        levels.push(SoundLevels {
            source: track.source,
            later: track.later,
            bucket: Peaks::span(0),
            peaks: read(dir, track, &mut tell)?,
        });
        before += track.length.0;
    }
    Ok(levels)
}

fn read(
    dir: &Path,
    track: &HeardTrack,
    tell: &mut dyn FnMut(Ticks) -> Result<()>,
) -> Result<Vec<u16>> {
    let path = dir.join(&track.path);
    let explain = |error: LaneError| match error {
        LaneError::NotFound(path) => Error::MovieMissing(path),
        LaneError::NoFfmpeg => Error::ToolMissing("ffmpeg"),
        error => Error::Sound {
            path: path.clone(),
            problem: error.to_string(),
        },
    };
    // Dropping it stops the ffmpeg behind it.
    let peaks = Peaks::open(&path, track.index, &dir.join("cache"), || {}).map_err(explain)?;
    while !peaks.is_complete() {
        if let Some(error) = peaks.error() {
            return Err(explain(error));
        }
        tell(Ticks(peaks.len(0) as i64 * Peaks::span(0).0))?;
        std::thread::sleep(POLL);
    }
    let all = peaks.read(0, 0..peaks.len(0));
    let loudest = |p: Peak| p.low.unsigned_abs().max(p.high.unsigned_abs());
    Ok(all.into_iter().map(loudest).collect())
}
