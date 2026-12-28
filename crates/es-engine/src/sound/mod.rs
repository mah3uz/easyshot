mod curve;
mod error;
mod files;
mod graph;
mod level;
mod mix;
mod prepared;
mod rounds;

pub use error::{Error, Result};

use crate::tool;
use es_model::studio::{EditDocument, SoundMedia};
use es_studio::{ClipSound, Heard, SAMPLE_RATE, sound_plan};
use files::{Key, Lock, Partial};
use mix::Mix;
use prepared::Input;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const MODEL: &[u8] = include_bytes!("../../assets/sh.rnnn");
/// Changes when `TimelineSound` or this module makes other sound from the same document.
const VERSION: &str = "2";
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

    let plan = sound_plan(doc);
    let heard = heard_media(&plan);
    let inputs = prepared::inputs(doc, &folder, &heard)?;
    let prepared = || inputs.iter().flat_map(|input| &input.sounds);
    let samples = plan.iter().map(length_of).sum();
    let music = doc.audio.music.as_ref().filter(|m| m.volume > 0.0);
    // What is only muted stays, to be heard again at once.
    let is_unwanted = |file: &str| files::is_ours(file) && prepared().all(|p| p.name != file);
    if samples == 0 || (heard.is_empty() && music.is_none()) {
        files::remove(&work, is_unwanted);
        return Ok(None);
    }

    let mut key = Key::new(VERSION);
    let names = prepared().map(|p| (p.media, p.name.as_str())).collect();
    for heard in &plan {
        key.add(written(heard, &names));
    }
    let duckings = mix::duckings(&plan);
    if duckings.len() > graph::MOST_DUCKINGS {
        return Err(Error::Failed {
            tool: "ffmpeg",
            why: format!("{} different kinds of ducking are too many", duckings.len()),
        });
    }
    let graph = graph::finish(&duckings, music, samples);
    if let Some(graph) = &graph {
        key.add(graph);
    }
    if let Some(m) = music {
        key.add_file(&folder, &m.path)?;
    }
    let music = music.map(|m| folder.join(&m.path));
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
        let missing: Vec<&Input> = inputs.iter().filter(|i| !i.is_ready(&work)).collect();
        let length = samples as f64 / f64::from(SAMPLE_RATE);
        let total = length + missing.iter().map(|i| i.seconds).sum::<f64>();
        let mut done = 0.0;
        for input in missing {
            input.make(&work, cancel, &mut |t| progress(mixed * (done + t) / total))?;
            done += input.seconds;
        }
        let mut mix = Mix::new(plan, &work, &inputs)?;
        let mut feed = |pipe: &mut dyn Write| {
            let mut buses = vec![vec![[0.0; 2]; BLOCK]; duckings.len() + 1];
            let mut bytes = Vec::with_capacity(buses.len() * BLOCK * prepared::FRAME);
            loop {
                let n = mix.read(&mut buses)?;
                if n == 0 {
                    return Ok(());
                }
                bytes.clear();
                let frames = (0..n).flat_map(|i| buses.iter().flat_map(move |bus| bus[i]));
                bytes.extend(frames.flat_map(f32::to_le_bytes));
                pipe.write_all(&bytes)?;
            }
        };
        let partial = Partial::create(&work, &name)?;
        let args = graph::finish_args(&duckings, music.as_deref(), graph.as_deref(), &partial.name);
        if let Some(path) = &music {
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
        is_unwanted(file) && file != name && levelled.as_deref() != Some(file)
    });
    progress(1.0);
    Ok(Some(heard))
}

fn heard_media(plan: &[Heard]) -> HashSet<SoundMedia> {
    let of = |heard: &Heard| match heard {
        Heard::Free(piece) => vec![piece.media],
        Heard::Tied(clip) => {
            let source = clip.sound.span.source;
            let tracks = clip.tracks.iter().map(|t| SoundMedia::Track {
                source,
                audio_index: t.audio_index,
            });
            tracks.collect()
        }
    };
    plan.iter().flat_map(of).collect()
}

fn length_of(heard: &Heard) -> i64 {
    match heard {
        Heard::Tied(clip) => clip.sound.samples,
        Heard::Free(_) => 0,
    }
}

/// All that `Mix` makes sound from, and no id: those change without a change of sound.
fn written(heard: &Heard, names: &HashMap<SoundMedia, &str>) -> String {
    let name = |media| names.get(&media).copied().unwrap_or_default();
    match heard {
        Heard::Tied(clip) => {
            let ClipSound {
                span,
                speed,
                samples,
                ..
            } = clip.sound;
            let (start, end) = (span.start.0, span.end.0);
            let mut text = format!("clip {start} {end} {} {samples}", speed.percent());
            for track in &clip.tracks {
                let media = SoundMedia::Track {
                    source: span.source,
                    audio_index: track.audio_index,
                };
                text += &format!(" {} {}", name(media), track.gain);
            }
            text
        }
        Heard::Free(p) => format!(
            "piece {} {} {} {} {} {} {} {} {} {} {} {} {} {} {:?}",
            name(p.media),
            p.start.0,
            p.end.0,
            p.speed.percent(),
            p.first_sample,
            p.samples,
            p.whole_samples,
            p.gain,
            p.fade_in,
            p.fade_out,
            p.repeats,
            p.plays_out,
            p.begins.0,
            p.then.0,
            p.ducking
        ),
    }
}
