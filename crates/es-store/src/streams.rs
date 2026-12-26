use crate::atomic::create_atomic;
use crate::error::{Error, Result, io};
use crate::json::parse_err;
use crate::recording;
use es_model::recording::{KeystrokeSample, RecordingInput};
use es_model::studio::Ticks;
use es_model::{
    ClickRecord, FormatKind, Header, KeyName, KeyRecord, Migrated, Modifier, PointerLevel,
    PointerRecord, StreamRecord, migrate,
};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

const BUFFER: usize = 64 * 1024;

fn push_line<T: serde::Serialize>(out: &mut Vec<u8>, value: &T) -> Result<()> {
    let line = serde_json::to_vec(value).map_err(|e| parse_err(&e))?;
    out.extend_from_slice(&line);
    out.push(b'\n');
    Ok(())
}

fn stream_bytes<R: StreamRecord>(records: &[R]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    push_line(&mut out, &Header::new(R::KIND))?;
    for record in records {
        record.check()?;
        push_line(&mut out, record)?;
    }
    Ok(out)
}

fn bad_line(line: usize, e: &serde_json::Error) -> Error {
    let text = e.to_string();
    let message = text.rsplit_once(" at line ").map_or(&*text, |(m, _)| m);
    Error::Parse {
        line,
        col: e.column(),
        message: message.into(),
    }
}

fn newer_version(kind: FormatKind, line: &[u8]) -> Result<Option<u32>> {
    let value: serde_json::Value = serde_json::from_slice(line).map_err(|e| bad_line(1, &e))?;
    let header: Header = serde_json::from_value(value.clone()).map_err(|e| bad_line(1, &e))?;
    if header.format != kind.name() {
        return Err(Error::WrongFormat {
            expected: kind.name().into(),
            found: header.format,
        });
    }
    Ok(match migrate(kind, header.version, value)? {
        Migrated::Current(_) => None,
        Migrated::NewerReadOnly { version } => Some(version),
    })
}

fn parse_record<R: StreamRecord>(line: usize, text: &[u8]) -> Result<R> {
    let record: R = serde_json::from_slice(text).map_err(|e| bad_line(line, &e))?;
    record.check().map_err(|e| Error::Parse {
        line,
        col: 1,
        message: e.to_string(),
    })?;
    Ok(record)
}

pub struct StreamReader<R> {
    path: PathBuf,
    lines: BufReader<File>,
    line: Vec<u8>,
    number: usize,
    newer: Option<u32>,
    cut_off: bool,
    done: bool,
    record: PhantomData<R>,
}

impl<R: StreamRecord> StreamReader<R> {
    pub fn open(dir: &Path) -> Result<Option<Self>> {
        let path = dir.join(R::FILE);
        let file = match File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(&path)(e)),
        };
        let mut lines = BufReader::with_capacity(BUFFER, file);
        let mut line = Vec::new();
        lines.read_until(b'\n', &mut line).map_err(io(&path))?;
        Ok(Some(Self {
            newer: newer_version(R::KIND, &line)?,
            path,
            lines,
            line,
            number: 1,
            cut_off: false,
            done: false,
            record: PhantomData,
        }))
    }

    pub fn newer_version(&self) -> Option<u32> {
        self.newer
    }

    /// Known once the reader has ended.
    pub fn cut_off(&self) -> bool {
        self.cut_off
    }
}

impl<R: StreamRecord> Iterator for StreamReader<R> {
    type Item = Result<R>;

    fn next(&mut self) -> Option<Result<R>> {
        if self.done {
            return None;
        }
        self.line.clear();
        self.number += 1;
        let next = match self.lines.read_until(b'\n', &mut self.line) {
            Ok(0) => None,
            Ok(_) => match parse_record(self.number, &self.line) {
                Err(_) if !self.line.ends_with(b"\n") => {
                    self.cut_off = true;
                    None
                }
                Err(e) => Some(Err(match self.newer {
                    Some(version) => Error::NewerVersion { version },
                    None => e,
                })),
                ok => Some(ok),
            },
            Err(e) => Some(Err(io(&self.path)(e))),
        };
        self.done = !matches!(next, Some(Ok(_)));
        next
    }
}

pub struct StreamWriter<R> {
    path: PathBuf,
    file: File,
    buffer: Vec<u8>,
    record: PhantomData<R>,
}

impl<R: StreamRecord> StreamWriter<R> {
    pub fn open(dir: &Path) -> Result<Self> {
        let path = dir.join(R::FILE);
        let open = || OpenOptions::new().read(true).append(true).open(&path);
        let file = match open() {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                create_atomic(&path, &stream_bytes::<R>(&[])?)?;
                open()
            }
            opened => opened,
        }
        .map_err(io(&path))?;
        if let Err(TryLockError::WouldBlock) = file.try_lock() {
            return Err(io(&path)(ErrorKind::WouldBlock.into()));
        }
        let buffer = mend_end::<R>(&path, &file)?;
        Ok(Self {
            path,
            file,
            buffer,
            record: PhantomData,
        })
    }

    pub fn append(&mut self, record: &R) -> Result<()> {
        record.check()?;
        if self.buffer.len() >= BUFFER {
            self.flush()?;
        }
        push_line(&mut self.buffer, record)
    }

    /// Keeps what a failed write left over: a `BufWriter` can lose the end of a long line there.
    pub fn flush(&mut self) -> Result<()> {
        let mut written = 0;
        let result = loop {
            if written == self.buffer.len() {
                break Ok(());
            }
            match self.file.write(&self.buffer[written..]) {
                Ok(0) => break Err(ErrorKind::WriteZero.into()),
                Ok(n) => written += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => break Err(e),
            }
        };
        self.buffer.drain(..written);
        result.map_err(io(&self.path))
    }

    pub fn finish(mut self) -> Result<()> {
        self.flush()?;
        self.file.sync_all().map_err(io(&self.path))
    }
}

impl<R> Drop for StreamWriter<R> {
    fn drop(&mut self) {
        if let Err(e) = self.file.write_all(&self.buffer) {
            tracing::warn!(path = %self.path.display(), error = %e, "the end of a stream was not written");
        }
    }
}

fn mend_end<R: StreamRecord>(path: &Path, file: &File) -> Result<Vec<u8>> {
    let mut lines = BufReader::with_capacity(BUFFER, file);
    let mut line = Vec::new();
    lines.read_until(b'\n', &mut line).map_err(io(path))?;
    if let Some(version) = newer_version(R::KIND, &line)? {
        return Err(Error::NewerVersion { version });
    }
    if !line.ends_with(b"\n") {
        return Ok(b"\n".to_vec());
    }
    let mut whole = 0;
    while line.ends_with(b"\n") {
        whole += line.len() as u64;
        line.clear();
        lines.read_until(b'\n', &mut line).map_err(io(path))?;
    }
    if line.is_empty() {
        return Ok(Vec::new());
    }
    if parse_record::<R>(0, &line).is_ok() {
        return Ok(b"\n".to_vec());
    }
    tracing::warn!(path = %path.display(), bytes = line.len(), "removed a cut-off last line");
    file.set_len(whole).map_err(io(path))?;
    Ok(Vec::new())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputMigration {
    pub pointer: PointerLevel,
    pub dropped_keys: usize,
}

/// Each stream appears whole or not at all, so a second run finishes what a stopped one did not.
pub fn migrate_input(dir: &Path) -> Result<InputMigration> {
    let mut dropped_keys = 0;
    if let Some(file) = recording::read::<RecordingInput>(dir)? {
        if let Some(version) = file.newer_version() {
            return Err(Error::NewerVersion { version });
        }
        let input = file.value;
        let pointer: Vec<PointerRecord> = input
            .travel
            .iter()
            .map(|p| PointerRecord {
                t: movie_ticks(p.time),
                x: p.x.clamp(0.0, 1.0),
                y: p.y.clamp(0.0, 1.0),
                shape: None,
            })
            .collect();
        let clicks: Vec<ClickRecord> = input
            .presses
            .iter()
            .map(|p| {
                let at = p.x.zip(p.y);
                ClickRecord {
                    t: movie_ticks(p.time),
                    x: at.map(|(x, _)| x.clamp(0.0, 1.0)),
                    y: at.map(|(_, y)| y.clamp(0.0, 1.0)),
                    button: p.button,
                    phase: p.phase,
                }
            })
            .collect();
        let keys: Vec<KeyRecord> = input.keystrokes.iter().filter_map(key_record).collect();
        dropped_keys = input.keystrokes.len() - keys.len();
        if !pointer.is_empty() {
            create_stream(dir, &pointer)?;
        }
        create_stream(dir, &clicks)?;
        create_stream(dir, &keys)?;
    }
    Ok(InputMigration {
        pointer: pointer_level(dir)?,
        dropped_keys,
    })
}

fn create_stream<R: StreamRecord>(dir: &Path, records: &[R]) -> Result<()> {
    let path = dir.join(R::FILE);
    if path.symlink_metadata().is_ok() {
        return Ok(());
    }
    create_atomic(&path, &stream_bytes(records)?)
}

fn movie_ticks(seconds: f64) -> Ticks {
    Ticks::from_seconds(seconds.max(0.0)).unwrap_or(Ticks::MAX)
}

fn key_record(k: &KeystrokeSample) -> Option<KeyRecord> {
    let mods = k
        .modifiers
        .iter()
        .map(|m| modifier(m))
        .collect::<Option<_>>()?;
    KeyRecord::new(movie_ticks(k.time), mods, KeyName::from_label(&k.key)?).ok()
}

fn modifier(label: &str) -> Option<Modifier> {
    Some(match label {
        "⌃" | "ctrl" => Modifier::Ctrl,
        "⌥" | "alt" => Modifier::Alt,
        "⇧" | "shift" => Modifier::Shift,
        "⌘" | "super" => Modifier::Super,
        _ => return None,
    })
}

/// Clicks without a position say nothing about where the pointer was.
fn pointer_level(dir: &Path) -> Result<PointerLevel> {
    if let Some(mut pointer) = StreamReader::<PointerRecord>::open(dir)?
        && pointer.next().transpose()?.is_some()
    {
        return Ok(PointerLevel::Full);
    }
    for click in StreamReader::<ClickRecord>::open(dir)?
        .into_iter()
        .flatten()
    {
        if click?.x.is_some() {
            return Ok(PointerLevel::ClicksOnly);
        }
    }
    Ok(PointerLevel::None)
}
