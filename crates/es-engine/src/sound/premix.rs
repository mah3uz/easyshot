use super::files::{Key, Partial};
use super::graph::{self, Track};
use super::{MODEL, Result, VERSION};
use crate::tool;
use es_model::studio::SourceId;
use es_studio::{Frame, SAMPLE_RATE, SoundSource};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub(super) const FRAME: usize = size_of::<Frame>();
const BACK: i64 = 4096;
const AHEAD: usize = 1 << 16;

pub(super) struct Premix {
    pub name: String,
    pub seconds: f64,
    input: PathBuf,
    tracks: Vec<Track>,
}

impl Premix {
    pub fn new(folder: &Path, path: &Path, tracks: Vec<Track>, seconds: f64) -> Result<Premix> {
        let mut key = Key::new(VERSION);
        key.add(graph::premix(&tracks, 0, ""));
        key.add_file(folder, path)?;
        Ok(Premix {
            name: key.name("f32"),
            seconds,
            input: folder.join(path),
            tracks,
        })
    }

    pub fn make(
        &self,
        work: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(f64),
    ) -> Result<()> {
        let picture = tool::first_picture_seconds(&self.input, work, cancel)?;
        let picture = (picture * f64::from(SAMPLE_RATE)).round() as i64;
        let model = match self.tracks.iter().any(Track::denoises) {
            true => Some(Partial::with(work, &format!("{}.rnnn", self.name), MODEL)?),
            false => None,
        };
        let model = model.as_ref().map_or("", |m| &m.name);
        let graph = graph::premix(&self.tracks, picture, model);
        let partial = Partial::create(work, &self.name)?;
        let args = graph::premix_args(&self.input, graph, &partial.name);
        tool::ffmpeg(
            Path::new(tool::FFMPEG),
            work,
            &args,
            None,
            cancel,
            &mut |t| {
                progress(t.min(self.seconds));
            },
        )?;
        partial.keep(&self.name)
    }
}

pub(super) struct Premixes(HashMap<SourceId, Reader>);

impl Premixes {
    pub fn open(work: &Path, premixes: &HashMap<SourceId, Premix>) -> Result<Premixes> {
        let open = |(id, premix): (&SourceId, &Premix)| {
            let file = File::open(work.join(&premix.name))?;
            Ok((*id, Reader::new(file)))
        };
        Ok(Premixes(premixes.iter().map(open).collect::<Result<_>>()?))
    }
}

impl SoundSource for Premixes {
    fn read(&mut self, source: SourceId, first: i64, out: &mut [Frame]) -> io::Result<usize> {
        match self.0.get_mut(&source) {
            Some(reader) => reader.read(first, out),
            None => Ok(0),
        }
    }
}

struct Reader {
    file: File,
    first: i64,
    held: Vec<u8>,
}

impl Reader {
    fn new(file: File) -> Reader {
        Reader {
            file,
            first: 0,
            held: Vec::new(),
        }
    }

    fn read(&mut self, first: i64, out: &mut [Frame]) -> io::Result<usize> {
        let end = self.first + (self.held.len() / FRAME) as i64;
        if first < self.first || first + out.len() as i64 > end {
            self.first = (first - BACK).max(0);
            self.held.clear();
            let length = BACK as usize + out.len().max(AHEAD);
            self.file
                .seek(SeekFrom::Start(self.first as u64 * FRAME as u64))?;
            let mut part = (&mut self.file).take((length * FRAME) as u64);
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
