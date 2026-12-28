use crate::error::{Error, Result};
use crate::transcribe::Cancel;
use es_model::studio::Ticks;
use es_store::transcript::Sound;
use es_whisper::engine::SAMPLE_RATE;
use std::ffi::OsString;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

const POLL: Duration = Duration::from_millis(100);
const CHUNK: usize = 1 << 16;
const KEPT_ERRORS: usize = 4096;
const SAMPLE_BYTES: u64 = 4;

pub(crate) fn size(duration: Ticks) -> u64 {
    let samples = i128::from(duration.0) * SAMPLE_RATE as i128;
    let samples = samples.div_euclid(Ticks::PER_SECOND.into()) + 1;
    u64::try_from(samples).unwrap_or(0) * SAMPLE_BYTES
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub(crate) fn tool(name: &str, file: &Path) -> Command {
    let mut input = OsString::from("file:");
    input.push(file);
    let mut command = Command::new(name);
    command
        .args(["-v", "error", "-i"])
        .arg(input)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

pub(crate) fn not_run(name: &'static str, file: &Path) -> impl FnOnce(std::io::Error) -> Error {
    move |e| match e.kind() {
        ErrorKind::NotFound => Error::ToolMissing(name),
        _ => unreadable(file, e.to_string()),
    }
}

pub(crate) fn unreadable(file: &Path, problem: String) -> Error {
    Error::Sound {
        path: file.to_path_buf(),
        problem,
    }
}

fn picture_start(file: &Path) -> Result<f64> {
    let name = "ffprobe";
    let out = tool(name, file)
        .args(["-select_streams", "V:0", "-read_intervals", "%+#1"])
        .args(["-show_entries", "stream=start_time:packet=pts_time"])
        .args(["-of", "default=noprint_wrappers=1"])
        .output()
        .map_err(not_run(name, file))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(unreadable(file, why));
    }
    let found = String::from_utf8_lossy(&out.stdout);
    let field = |name: &str| {
        found
            .lines()
            .find_map(|l| l.strip_prefix(name)?.parse().ok())
    };
    Ok(field("start_time=")
        .or_else(|| field("pts_time="))
        .unwrap_or(0.0))
}

/// A source's time starts at its first picture, so a track that starts later needs silence before it.
fn graph(tracks: &[u32], picture_start: f64, duration: Ticks) -> String {
    let mut graph = String::new();
    for track in tracks {
        graph += &format!(
            "[0:a:{track}]asetpts=PTS-({picture_start:.6})/TB,\
             aresample={SAMPLE_RATE}:async=1:min_comp=0.00001:min_hard_comp=0.04:first_pts=0,\
             aformat=sample_fmts=flt:channel_layouts=mono[t{track}];"
        );
    }
    for track in tracks {
        graph += &format!("[t{track}]");
    }
    let seconds = duration.0 as f64 / Ticks::PER_SECOND as f64;
    graph += &format!(
        "amix=inputs={}:normalize=0:duration=longest,atrim=end={seconds:.6}[out]",
        tracks.len()
    );
    graph
}

pub(crate) fn extract(
    file: &Path,
    tracks: &[u32],
    duration: Ticks,
    sound: &mut Sound,
    cancel: &Cancel,
    on_progress: &mut dyn FnMut(u8),
) -> Result<()> {
    let name = "ffmpeg";
    let start = picture_start(file)?;
    cancel.check()?;
    let format = if cfg!(target_endian = "big") {
        "f32be"
    } else {
        "f32le"
    };
    let mut command = tool(name, file);
    command
        .args(["-nostdin", "-copyts", "-filter_complex"])
        .arg(graph(tracks, start, duration))
        .args(["-map", "[out]", "-f", format, "pipe:1"]);
    let mut running = Running(command.spawn().map_err(not_run(name, file))?);
    let pipes = (running.0.stdout.take(), running.0.stderr.take());
    let (Some(mut stdout), Some(stderr)) = pipes else {
        return Err(unreadable(file, format!("{name} has no output")));
    };
    let errors = std::thread::spawn(move || last_bytes(stderr));
    let (send, chunks) = mpsc::sync_channel(4);
    std::thread::spawn(move || {
        let mut chunk = vec![0; CHUNK];
        while let Ok(read @ 1..) = stdout.read(&mut chunk) {
            if send.send(chunk[..read].to_vec()).is_err() {
                return;
            }
        }
    });

    let whole = size(duration);
    loop {
        let chunk = chunks.recv_timeout(POLL);
        cancel.check()?;
        match chunk {
            Ok(bytes) => {
                sound.append(&bytes)?;
                on_progress((sound.written() * 100 / whole).min(100) as u8);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = running
        .0
        .wait()
        .map_err(|e| unreadable(file, e.to_string()))?;
    if status.success() {
        return Ok(());
    }
    let errors = errors.join().unwrap_or_default();
    let why = String::from_utf8_lossy(&errors).trim().to_owned();
    Err(unreadable(file, format!("{status}: {why}")))
}

fn last_bytes(mut from: impl Read) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut chunk = [0; KEPT_ERRORS];
    while let Ok(read @ 1..) = from.read(&mut chunk) {
        kept.extend_from_slice(&chunk[..read]);
        kept.drain(..kept.len().saturating_sub(KEPT_ERRORS));
    }
    kept
}
