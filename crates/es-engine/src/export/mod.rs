mod canvas;
mod captions;
mod chapters;
mod encode;
mod error;
mod files;
mod pictures;
pub(crate) mod reels;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests;
pub(crate) mod wait;

pub use captions::captions;
pub use chapters::{Chapter, Chapters, chapters};
pub use error::{Error, Result};

use crate::player::Records;
use crate::sound;
use crate::tool;
use encode::{Codec, Extras};
use es_media::Encoder;
use es_model::studio::{EditDocument, ExportFormat, ExportSize, FrameRate, SourceTime, Ticks};
use es_studio::{Planner, TimeMap, frame_size};
use files::Held;
use pictures::Pictures;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use wait::apart;

const GIF_FPS: u32 = 15;
const NAMES_TRIED: u32 = 100;

pub struct Job<'a> {
    pub doc: &'a EditDocument,
    pub records: &'a Records,
    pub folder: &'a Path,
    pub out: &'a Path,
    pub next: Option<&'a dyn Fn() -> PathBuf>,
    pub work: &'a Path,
    pub encoders: &'a [Encoder],
    pub first_chapter: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Sound,
    Picture,
    Finishing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub path: PathBuf,
    pub length: Ticks,
    pub bytes: u64,
    pub encoder: Option<Encoder>,
    pub nvenc_failed: bool,
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftOut {
    ChapterOnSameFrame(Chapter),
    ChaptersNotInFormat,
    CoverNotInFormat,
    CoverNotInVideo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub length: Ticks,
    pub size: (u32, u32),
}

pub fn outcome(doc: &EditDocument) -> Result<Outcome> {
    let edit = Edit::new(doc, Path::new("/"))?;
    Ok(Outcome {
        length: edit.length(),
        size: edit.size,
    })
}

struct Edit {
    doc: EditDocument,
    folder: PathBuf,
    map: TimeMap,
    frames: Range<i64>,
    size: (u32, u32),
}

impl Edit {
    fn new(doc: &EditDocument, folder: &Path) -> Result<Edit> {
        doc.check().map_err(Error::Document)?;
        let mut doc = doc.clone();
        doc.fps = doc.export.fps;
        let mut short_side = doc.export.size.short_side();
        if doc.export.format == ExportFormat::Gif {
            short_side = short_side.min(ExportSize::P720.short_side());
            if doc.fps.as_f64() > f64::from(GIF_FPS) {
                doc.fps = FrameRate::new(GIF_FPS, 1).unwrap_or_default();
            }
        }
        let map = TimeMap::new(&doc);
        if map.frames() == 0 {
            return Err(Error::Empty);
        }
        let frames = match doc.range {
            Some(range) => map.range_of(range)?,
            None => 0..map.frames(),
        };
        Ok(Edit {
            size: frame_size(&doc, short_side),
            folder: std::path::absolute(folder)?,
            map,
            frames,
            doc,
        })
    }

    fn format(&self) -> ExportFormat {
        self.doc.export.format
    }

    fn planned(&self) -> i64 {
        self.frames.end - self.frames.start
    }

    fn length(&self) -> Ticks {
        self.doc.fps.frame_start(self.planned())
    }

    fn shown(&self, t: SourceTime) -> Option<i64> {
        self.map.frames_of(t).find(|f| self.frames.contains(f))
    }
}

pub fn run(
    job: &Job<'_>,
    progress: &mut dyn FnMut(Step, f64),
    cancel: &AtomicBool,
) -> Result<Done> {
    run_with(Path::new(tool::FFMPEG), job, progress, cancel)
}

fn run_with(
    ffmpeg: &Path,
    job: &Job<'_>,
    progress: &mut dyn FnMut(Step, f64),
    cancel: &AtomicBool,
) -> Result<Done> {
    tool::check(cancel)?;
    let edit = Edit::new(job.doc, job.folder)?;
    let codecs = encode::codecs(&edit, job.encoders)?;
    let out = std::path::absolute(job.out)?;
    let folder = match out.parent() {
        Some(folder) if folder.is_dir() => folder,
        folder => return Err(Error::NoFolder(folder.unwrap_or(&out).to_owned())),
    };
    if job.next.is_none() && fs::symlink_metadata(&out).is_ok() {
        return Err(Error::Exists(out));
    }
    let planner = job.records.planner(&edit.doc, edit.size, &edit.folder);
    check_pictures(&edit, &planner, cancel)?;
    let work = std::path::absolute(job.work)?;
    fs::create_dir_all(&work)?;
    files::sweep(&work);
    files::sweep(folder);
    let mut run = Run {
        ffmpeg,
        planner,
        part: Held::file(folder)?,
        work: Held::folder(&work)?,
        progress,
        cancel,
        edit: &edit,
    };
    let (extras, left_out) = run.extras(job.first_chapter)?;
    let codec = run.encode(&codecs, &extras)?;
    (run.progress)(Step::Finishing, 0.0);
    run.count()?;
    let bytes = run.flush()?;
    tool::check(cancel)?;
    let out = place(&run.part, out, job.next)?;
    (run.progress)(Step::Finishing, 1.0);
    Ok(Done {
        path: out,
        length: edit.length(),
        bytes,
        nvenc_failed: codec > 0,
        encoder: codecs.into_iter().nth(codec).map(|c| c.encoder),
        left_out,
    })
}

fn check_pictures(edit: &Edit, planner: &Planner, cancel: &AtomicBool) -> Result<()> {
    for (frame, path) in planner.pictures(edit.frames.clone()) {
        let path = path.to_owned();
        let checked = apart(cancel, move || es_compose::check_picture(&path))?;
        let at = edit.doc.fps.frame_start(frame);
        checked.map_err(|why| Error::Drawing { at, why })?;
    }
    Ok(())
}

fn place(part: &Held, mut out: PathBuf, next: Option<&dyn Fn() -> PathBuf>) -> Result<PathBuf> {
    for _ in 0..NAMES_TRIED {
        match (part.place(&out), next) {
            (Err(Error::Exists(_)), Some(next)) => out = std::path::absolute(next())?,
            (placed, _) => return placed.map(|()| out),
        }
    }
    Err(Error::Exists(out))
}

struct Run<'a> {
    ffmpeg: &'a Path,
    edit: &'a Edit,
    planner: Planner,
    part: Held,
    work: Held,
    progress: &'a mut dyn FnMut(Step, f64),
    cancel: &'a AtomicBool,
}

impl Run<'_> {
    fn extras(&mut self, start: &str) -> Result<(Extras, Vec<LeftOut>)> {
        let (mut extras, mut left_out) = (Extras::default(), Vec::new());
        let (edit, format) = (self.edit, self.edit.format());
        (self.progress)(Step::Sound, 0.0);
        if format != ExportFormat::Gif {
            let mut progress = |part| (self.progress)(Step::Sound, part);
            let (folder, work) = (&edit.folder, &self.work.path);
            extras.sound = sound::render(&edit.doc, folder, work, &mut progress, self.cancel)?;
        }
        let (seen, same) = chapters::seen(edit, start);
        if edit.doc.export.chapters && !seen.is_empty() {
            if format == ExportFormat::Gif {
                left_out.push(LeftOut::ChaptersNotInFormat);
            } else {
                let path = self.work.path.join("chapters.txt");
                fs::write(&path, chapters::metadata(&seen, edit.length()))?;
                extras.chapters = Some(path);
                left_out.extend(same.into_iter().map(LeftOut::ChapterOnSameFrame));
            }
        }
        if let Some(cover) = edit.doc.cover_frame {
            match edit.shown(cover) {
                _ if format != ExportFormat::Mp4 => left_out.push(LeftOut::CoverNotInFormat),
                None => left_out.push(LeftOut::CoverNotInVideo),
                Some(frame) => {
                    let path = self.work.path.join("cover.jpg");
                    self.draw(&encode::cover(edit, &path), frame..frame + 1, 0.0)?;
                    extras.cover = Some(path);
                }
            }
        }
        Ok((extras, left_out))
    }

    fn encode(&mut self, codecs: &[Codec], extras: &Extras) -> Result<usize> {
        let edit = self.edit;
        if edit.format() == ExportFormat::Gif {
            self.gif()?;
            return Ok(0);
        }
        let mut n = 0;
        loop {
            let codec = codecs.get(n).ok_or(Error::Empty)?;
            let args = encode::video(edit, codec, extras, &self.part.path);
            match self.draw(&args, edit.frames.clone(), 1.0) {
                Err(Error::Tool(why)) if n + 1 < codecs.len() => {
                    tracing::warn!(%why, "NVENC failed, encoding again on the processor");
                    n += 1;
                }
                drawn => return drawn.map(|()| n),
            }
        }
    }

    fn gif(&mut self) -> Result<()> {
        let frames = self.work.path.join("frames.mkv");
        let palette = self.work.path.join("palette.png");
        let args = encode::gif_frames(self.edit, &frames, &palette);
        self.draw(&args, self.edit.frames.clone(), 0.5)?;
        let args = encode::gif(&frames, &palette, &self.part.path);
        let length = self.edit.length().to_seconds();
        tool::ffmpeg(
            self.ffmpeg,
            &self.work.path,
            &args,
            None,
            self.cancel,
            &mut |t| {
                (self.progress)(Step::Picture, 0.5 + (t / length).min(1.0) / 2.0);
            },
        )?;
        Ok(())
    }

    fn draw(&mut self, args: &[OsString], frames: Range<i64>, share: f64) -> Result<()> {
        let length = self.edit.length().to_seconds();
        let mut pictures = Pictures::new(self.edit, &self.planner, self.cancel);
        let mut failed = None;
        let mut feed = |pipe: &mut dyn Write| {
            pictures.write(frames.clone(), pipe).map_err(|e| match e {
                Error::Io(e) => e,
                e => {
                    failed = Some(e);
                    io::Error::other("no picture")
                }
            })
        };
        let ran = tool::ffmpeg(
            self.ffmpeg,
            &self.work.path,
            args,
            Some(&mut feed),
            self.cancel,
            &mut |t| (self.progress)(Step::Picture, (t / length).min(1.0) * share),
        )
        .map_err(Error::from);
        failed.map_or(ran, Err)
    }

    fn count(&self) -> Result<()> {
        let args = [
            "-count_packets",
            "-select_streams",
            "V:0",
            "-show_entries",
            "stream=nb_read_packets",
        ];
        let (mut written, planned) = (0, self.edit.planned());
        let work = &self.work.path;
        tool::ffprobe(&self.part.path, &args, work, self.cancel, &mut |line| {
            let count = line.trim().strip_prefix("nb_read_packets=");
            written = count.and_then(|n| n.parse().ok()).unwrap_or(written);
        })?;
        match written == planned {
            true => Ok(()),
            false => Err(Error::Frames { written, planned }),
        }
    }

    fn flush(&self) -> Result<u64> {
        let file = self.part.handle()?;
        let flushed = apart(self.cancel, move || {
            file.sync_all()?;
            Ok::<_, io::Error>(file.metadata()?.len())
        })?;
        Ok(flushed?)
    }
}
