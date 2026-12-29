use crate::export::{Done, Error, Job, Result, Step, run_with};
use crate::player::Records;
pub use crate::player::tests::support::{clip, cut, document, ffmpeg, gpu, source};
use es_media::Encoder;
use es_model::studio::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use tempfile::TempDir;

pub const SEEN: (usize, usize) = (640, 360);
const CELL: f64 = 13.0;

pub struct Rig {
    pub dir: TempDir,
    pub doc: EditDocument,
    pub records: Records,
    pub encoders: Vec<Encoder>,
    pub ffmpeg: PathBuf,
}

impl Rig {
    pub fn new(fps: FrameRate) -> Rig {
        let mut doc = document(fps);
        doc.export.fps = fps;
        doc.export.size = ExportSize::P720;
        doc.export.quality = ExportQuality::High;
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("out")).unwrap();
        Rig {
            dir,
            doc,
            records: Records::default(),
            encoders: vec![Encoder::X264],
            ffmpeg: "ffmpeg".into(),
        }
    }

    pub fn clip(&mut self, name: &str, rate: u32, frames: u32) -> SourceId {
        clip(self.dir.path(), name, rate, frames);
        source(&mut self.doc, name, rate, frames.into())
    }

    pub fn cut(&mut self, source: SourceId, start_ms: i64, end_ms: i64, speed: u32) {
        cut(&mut self.doc, source, start_ms, end_ms, speed);
    }

    pub fn range(&mut self, start: SourceTime, end: SourceTime) {
        self.doc.range = Some(EditRange { start, end });
    }

    pub fn mark(&mut self, time: SourceTime, name: &str) {
        let id = self.doc.next_id.mint();
        let name = name.to_owned();
        self.doc.markers.push(Marker { id, time, name });
    }

    pub fn target(&self, name: &str) -> PathBuf {
        self.dir.path().join("out").join(name)
    }

    pub fn export(&self, name: &str) -> Result<Done> {
        self.export_with(name, &mut |_, _| {}, &AtomicBool::new(false))
    }

    pub fn export_with(
        &self,
        name: &str,
        progress: &mut dyn FnMut(Step, f64),
        cancel: &AtomicBool,
    ) -> Result<Done> {
        self.export_next(name, None, progress, cancel)
    }

    pub fn export_next(
        &self,
        name: &str,
        next: Option<&dyn Fn() -> PathBuf>,
        progress: &mut dyn FnMut(Step, f64),
        cancel: &AtomicBool,
    ) -> Result<Done> {
        assert_eq!(self.doc.check(), Ok(()));
        let job = Job {
            doc: &self.doc,
            records: &self.records,
            folder: self.dir.path(),
            out: &self.target(name),
            next,
            work: &self.dir.path().join("work"),
            encoders: &self.encoders,
            first_chapter: "Start",
        };
        let ended = run_with(&self.ffmpeg, &job, progress, cancel);
        let left = names(&self.dir.path().join("work"));
        assert!(left.is_empty(), "left in the work folder: {left:?}");
        ended
    }

    pub fn left(&self, kept: &[&str]) -> Vec<String> {
        let mut names = names(&self.dir.path().join("out"));
        names.retain(|n| !kept.contains(&n.as_str()));
        names
    }
}

pub fn at(source: SourceId, ms: i64) -> SourceTime {
    SourceTime {
        source,
        at: Ticks::from_millis(ms),
    }
}

fn names(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten();
    entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect()
}

pub fn is_cancelled(ended: &Result<Done>) -> bool {
    matches!(ended, Err(Error::Cancelled))
}

fn output(program: &str, args: &[&str], input: &Path, more: &[&str]) -> Vec<u8> {
    let mut file = std::ffi::OsString::from("file:");
    file.push(input);
    let ran = Command::new(program)
        .args(["-v", "error"])
        .args(args)
        .arg("-i")
        .arg(file)
        .args(more)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    ran.stdout
}

pub fn probe(path: &Path, args: &[&str]) -> String {
    let compact = ["-of", "compact=p=0"];
    let text = output("ffprobe", &[&compact, args].concat(), path, &[]);
    String::from_utf8(text).unwrap().trim().to_owned()
}

pub fn raw(path: &Path, more: &[&str]) -> Vec<u8> {
    output("ffmpeg", &["-nostdin"], path, more)
}

pub fn pictures(path: &Path) -> Vec<Vec<u8>> {
    let scale = format!("scale={}:{}:flags=area", SEEN.0, SEEN.1);
    let args = ["-map", "0:V:0", "-vf", &scale, "-fps_mode", "passthrough"];
    let bytes = raw(
        path,
        &[&args[..], &["-f", "rawvideo", "-pix_fmt", "gray", "-"]].concat(),
    );
    bytes
        .as_chunks::<{ SEEN.0 * SEEN.1 }>()
        .0
        .iter()
        .map(|picture| picture.to_vec())
        .collect()
}

pub fn number_at(picture: &[u8], place: impl Fn(f64, f64) -> (f64, f64)) -> i64 {
    (0..9).fold(0, |n, bit| {
        let (x, y) = place(CELL * (1.5 + f64::from(bit)), CELL * 1.5);
        let white = picture[y as usize * SEEN.0 + x as usize] > 128;
        n | (i64::from(white) << bit)
    })
}

pub fn numbers(path: &Path) -> Vec<i64> {
    let pictures = pictures(path);
    pictures
        .iter()
        .map(|p| number_at(p, |x, y| (x, y)))
        .collect()
}

pub fn heard(path: &Path) -> Vec<f32> {
    let args = [
        "-map", "0:a:0", "-ac", "1", "-ar", "48000", "-f", "f32le", "-",
    ];
    let bytes = raw(path, &args);
    let (samples, _) = bytes.as_chunks::<4>();
    samples.iter().map(|b| f32::from_le_bytes(*b)).collect()
}
