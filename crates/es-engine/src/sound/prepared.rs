use super::files::{Key, Partial};
use super::graph::{self, Track};
use super::{MODEL, Result, VERSION};
use crate::tool;
use es_model::studio::{EditDocument, SoundMedia};
use es_studio::{Frame, SAMPLE_RATE};
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub(super) const FRAME: usize = size_of::<Frame>();
const BACK: i64 = 4096;
const AHEAD: usize = 1 << 14;

pub(super) struct Prepared {
    pub media: SoundMedia,
    pub name: String,
    pub is_heard: bool,
    track: Track,
}

/// What is made from one file is made together, so that the file is read once.
pub(super) struct Input {
    pub seconds: f64,
    pub sounds: Vec<Prepared>,
    path: PathBuf,
    is_recording: bool,
}

pub(super) fn inputs(
    doc: &EditDocument,
    folder: &Path,
    heard: &HashSet<SoundMedia>,
) -> Result<Vec<Input>> {
    let recordings = doc.sources.iter().map(|source| {
        let tracks = doc.audio.tracks.iter().filter(|t| t.source == source.id);
        let tracks = tracks.map(|t| {
            let media = SoundMedia::Track {
                source: source.id,
                audio_index: t.audio_index,
            };
            (media, Track::new(t, source.offsets, &doc.audio))
        });
        (&source.path, source.duration, true, tracks.collect())
    });
    let files = doc.audio.files.iter().map(|file| {
        let sound = (SoundMedia::File { file: file.id }, Track::of_file());
        (&file.path, file.duration, false, vec![sound])
    });
    let all = recordings.chain(files);
    all.map(|(path, duration, is_recording, sounds)| {
        let mut input = Input {
            seconds: duration.to_seconds(),
            sounds: Vec::new(),
            path: folder.join(path),
            is_recording,
        };
        for (media, track) in sounds {
            let is_heard = heard.contains(&media);
            let mut key = Key::new(VERSION);
            key.add(if is_recording { "recording" } else { "file" });
            key.add(graph::prepare(&track, 0, ""));
            match key.add_file(folder, path) {
                Err(_) if !is_heard => continue,
                added => added?,
            }
            input.sounds.push(Prepared {
                media,
                name: key.name("f32"),
                is_heard,
                track,
            });
        }
        Ok(input)
    })
    .collect()
}

impl Input {
    pub fn is_ready(&self, work: &Path) -> bool {
        self.missing(work).next().is_none()
    }

    fn missing(&self, work: &Path) -> impl Iterator<Item = &Prepared> {
        let heard = self.sounds.iter().filter(|s| s.is_heard);
        heard.filter(move |s| !work.join(&s.name).is_file())
    }

    pub fn make(
        &self,
        work: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f64),
    ) -> Result<()> {
        let missing: Vec<&Prepared> = self.missing(work).collect();
        let Some(first) = missing.first() else {
            return Ok(());
        };
        let start = match self.is_recording {
            true => tool::first_picture_seconds(&self.path, work, cancel)?,
            false => {
                tool::check_has_sound(&self.path, work, cancel)?;
                0.0
            }
        };
        let start = (start * f64::from(SAMPLE_RATE)).round() as i64;
        let model = match missing.iter().any(|s| s.track.denoises()) {
            true => Some(Partial::with(work, &format!("{}.rnnn", first.name), MODEL)?),
            false => None,
        };
        let model = model.as_ref().map_or("", |m| &m.name);
        let partials = missing.iter().map(|s| Partial::create(work, &s.name));
        let partials: Vec<Partial> = partials.collect::<Result<_>>()?;
        let outputs: Vec<(String, String)> = missing
            .iter()
            .zip(&partials)
            .map(|(s, p)| (graph::prepare(&s.track, start, model), p.name.clone()))
            .collect();
        tool::ffmpeg(
            Path::new(tool::FFMPEG),
            work,
            &graph::prepare_args(&self.path, self.is_recording, &outputs),
            None,
            cancel,
            &mut |t| {
                progress(t.min(self.seconds));
            },
        )?;
        for (sound, partial) in missing.iter().zip(partials) {
            partial.keep(&sound.name)?;
        }
        Ok(())
    }
}

pub(super) struct Reader {
    file: Arc<File>,
    first: i64,
    held: Vec<u8>,
}

impl Reader {
    pub fn new(file: Arc<File>) -> Reader {
        Reader {
            file,
            first: 0,
            held: Vec::new(),
        }
    }

    pub fn length(&self) -> io::Result<i64> {
        Ok(self.file.metadata()?.len() as i64 / FRAME as i64)
    }

    pub fn read(&mut self, first: i64, out: &mut [Frame]) -> io::Result<usize> {
        let end = self.first + (self.held.len() / FRAME) as i64;
        if first < self.first || first + out.len() as i64 > end {
            self.first = (first - BACK).max(0);
            self.held.clear();
            let length = BACK as usize + out.len().max(AHEAD);
            let mut file = &*self.file;
            // Readers share the place in the file, so each goes to its own every time.
            file.seek(SeekFrom::Start(self.first as u64 * FRAME as u64))?;
            let mut part = file.take((length * FRAME) as u64);
            part.read_to_end(&mut self.held)?;
        }
        let skip = (first - self.first) as usize * FRAME;
        let held = self.held.get(skip..).unwrap_or_default();
        let mut n = 0;
        for (frame, bytes) in out.iter_mut().zip(held.as_chunks::<FRAME>().0) {
            let [a, b, c, d, e, f, g, h] = *bytes;
            *frame = [
                f32::from_le_bytes([a, b, c, d]),
                f32::from_le_bytes([e, f, g, h]),
            ];
            n += 1;
        }
        Ok(n)
    }
}
