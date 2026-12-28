mod error;
mod files;
mod graph;
mod level;
mod premix;

pub use error::{Error, Result};

use crate::tool;
use es_model::studio::{EditDocument, SourceId, SpedAudio, Ticks};
use es_studio::{ClipSound, SAMPLE_RATE, TimeMap, TimelineSound};
use files::{Key, Lock, Partial};
use graph::Track;
use premix::{Premix, Premixes};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const MODEL: &[u8] = include_bytes!("../../assets/sh.rnnn");
/// Changes when `TimelineSound` or this module makes other sound from the same document.
const VERSION: &str = "1";
const BLOCK: usize = 4096;

/// The document must have passed its own `check`. `progress` gets 0..=1.
pub fn render(
    doc: &EditDocument,
    folder: &Path,
    work: &Path,
    progress: &mut dyn FnMut(f64),
    cancel: &AtomicBool,
) -> Result<Option<PathBuf>> {
    let folder = std::path::absolute(folder)?;
    let work = std::path::absolute(work)?;
    std::fs::create_dir_all(&work)?;
    let _lock = Lock::take(&work, cancel)?;
    files::remove(&work, files::is_partial);

    let clips: Vec<(ClipSound, SpedAudio)> = TimeMap::new(doc)
        .sounds()
        .zip(doc.clips.iter().map(|c| c.sped_audio))
        .collect();
    let samples = clips.iter().map(|(sound, _)| sound.samples).sum();
    let premixes = wanted(doc, &folder, &clips)?;
    let music = doc.audio.music.as_ref().filter(|m| m.volume > 0.0);
    if samples == 0 || (premixes.is_empty() && music.is_none()) {
        files::remove(&work, files::is_ours);
        return Ok(None);
    }

    let mut key = Key::new(VERSION);
    for (sound, audio) in &clips {
        let premix = premixes.get(&sound.span.source).map_or("", |p| &p.name);
        let (start, end) = (sound.span.start.0, sound.span.end.0);
        let (percent, samples) = (sound.speed.percent(), sound.samples);
        key.add(format!(
            "{premix} {start} {end} {percent} {samples} {audio:?}"
        ));
    }
    if let Some(m) = music {
        key.add(graph::music(m, samples));
        key.add_file(&folder, &m.path)?;
    }
    let music = music.map(|m| (folder.join(&m.path), graph::music(m, samples)));
    let name = key.name("wav");
    let out = work.join(&name);
    let loudness = &doc.audio.loudness;
    let levelled = loudness.enabled.then(|| {
        let mut key = Key::new(VERSION);
        key.add(&name);
        key.add(loudness.target_lufs.to_string());
        key.name("wav")
    });
    let to_level = levelled.as_ref().filter(|l| !work.join(l).is_file());
    let mixed = match to_level {
        None => 1.0,
        Some(_) if out.is_file() => 0.0,
        Some(_) => 0.5,
    };

    if !out.is_file() {
        let missing: Vec<&Premix> = premixes
            .values()
            .filter(|p| !work.join(&p.name).is_file())
            .collect();
        let length = samples as f64 / f64::from(SAMPLE_RATE);
        let total = length + missing.iter().map(|p| p.seconds).sum::<f64>();
        let mut done = 0.0;
        for premix in missing {
            premix.make(&work, cancel, &mut |t| progress(mixed * (done + t) / total))?;
            done += premix.seconds;
        }
        let mut premixed = Premixes::open(&work, &premixes)?;
        let mut sound = TimelineSound::new(clips);
        let mut feed = |pipe: &mut dyn Write| {
            let mut frames = vec![[0.0; 2]; BLOCK];
            let mut bytes = Vec::with_capacity(BLOCK * premix::FRAME);
            loop {
                let n = sound.read(&mut premixed, &mut frames)?;
                if n == 0 {
                    return Ok(());
                }
                bytes.clear();
                bytes.extend(frames[..n].iter().flatten().flat_map(|x| x.to_le_bytes()));
                pipe.write_all(&bytes)?;
            }
        };
        let partial = Partial::create(&work, &name)?;
        let args = graph::finish_args(music.as_ref(), &partial.name);
        if let Some((path, _)) = &music {
            tool::check_has_sound(path, &work, cancel)?;
        }
        tool::ffmpeg(
            Path::new(tool::FFMPEG),
            &work,
            &args,
            Some(&mut feed),
            cancel,
            &mut |t| {
                progress(mixed * (done + t.min(length)) / total);
            },
        )?;
        partial.keep(&name)?;
    }
    let mut heard = out;
    if let Some(levelled) = &levelled {
        let made = match to_level {
            Some(_) => level::level(
                &work,
                &name,
                levelled,
                loudness.target_lufs,
                samples,
                cancel,
                &mut |t| progress(mixed + (1.0 - mixed) * t),
            )?,
            None => true,
        };
        if made {
            heard = work.join(levelled);
        }
    }
    files::remove(&work, |file| {
        files::is_ours(file)
            && file != name
            && levelled.as_deref() != Some(file)
            && premixes.values().all(|p| p.name != file)
    });
    progress(1.0);
    Ok(Some(heard))
}

fn wanted(
    doc: &EditDocument,
    folder: &Path,
    clips: &[(ClipSound, SpedAudio)],
) -> Result<HashMap<SourceId, Premix>> {
    let mut premixes = HashMap::new();
    for source in &doc.sources {
        let heard = clips
            .iter()
            .any(|(sound, audio)| sound.span.source == source.id && *audio != SpedAudio::Mute);
        let tracks: Vec<Track> = doc
            .audio
            .tracks
            .iter()
            .filter(|t| t.source == source.id && !t.mute && t.volume > 0.0)
            .map(|t| Track::new(t, source.offsets, &doc.audio))
            .collect();
        if heard && !tracks.is_empty() {
            let seconds = source.duration.0 as f64 / Ticks::PER_SECOND as f64;
            let premix = Premix::new(folder, &source.path, tracks, seconds)?;
            premixes.insert(source.id, premix);
        }
    }
    Ok(premixes)
}
