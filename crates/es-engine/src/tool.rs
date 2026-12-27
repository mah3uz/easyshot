use crate::sound::{Error, Result};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

pub(crate) const FFMPEG: &str = "ffmpeg";
const LAST_LINES: usize = 5;

pub(crate) type Feed<'a> = &'a mut (dyn FnMut(&mut dyn Write) -> io::Result<()> + Send);

pub(crate) fn check(cancel: &AtomicBool) -> Result<()> {
    match cancel.load(Ordering::Relaxed) {
        true => Err(Error::Cancelled),
        false => Ok(()),
    }
}

pub(crate) fn file(path: &Path) -> OsString {
    let mut url = OsString::from("file:");
    url.push(path);
    url
}

pub(crate) fn ffmpeg(
    program: &Path,
    work: &Path,
    args: &[OsString],
    feed: Option<Feed>,
    cancel: &AtomicBool,
    on_seconds: &mut dyn FnMut(f64),
) -> Result<()> {
    let mut command = Command::new(program);
    command.args(["-y", "-nostdin", "-v", "error", "-nostats"]);
    command.args(["-stats_period", "0.2", "-progress", "pipe:1"]);
    command.args(args);
    run("ffmpeg", command, work, feed, cancel, &mut |line| {
        let micros = line.strip_prefix("out_time_us=");
        if let Some(micros) = micros.and_then(|t| t.trim().parse::<f64>().ok()) {
            on_seconds((micros / 1e6).max(0.0));
        }
    })
}

pub(crate) fn ffprobe(
    input: &Path,
    args: &[&str],
    work: &Path,
    cancel: &AtomicBool,
    on_line: &mut dyn FnMut(&str),
) -> Result<()> {
    let mut command = Command::new("ffprobe");
    command.args(["-v", "error", "-of", "compact=p=0"]);
    command.args(args).arg("-i").arg(file(input));
    run("ffprobe", command, work, None, cancel, on_line)
}

pub(crate) fn first_picture_seconds(input: &Path, work: &Path, cancel: &AtomicBool) -> Result<f64> {
    let entries = "stream=start_time:packet=pts_time,dts_time";
    let args = [
        "-select_streams",
        "V:0",
        "-read_intervals",
        "%+#1",
        "-show_entries",
        entries,
    ];
    let (mut stream, mut packet) = (None, None);
    ffprobe(input, &args, work, cancel, &mut |line| {
        let field = |name: &str| {
            line.split('|')
                .find_map(|f| f.strip_prefix(name)?.parse::<f64>().ok())
        };
        stream = stream.or_else(|| field("start_time="));
        packet = packet
            .or_else(|| field("pts_time="))
            .or_else(|| field("dts_time="));
    })?;
    Ok(stream.or(packet).unwrap_or(0.0))
}

// ffmpeg would loop music without a single sample for ever.
pub(crate) fn check_has_sound(music: &Path, work: &Path, cancel: &AtomicBool) -> Result<()> {
    let args = [
        "-select_streams",
        "a:0",
        "-read_intervals",
        "%+#1",
        "-show_entries",
        "packet=size",
    ];
    let mut found = false;
    ffprobe(music, &args, work, cancel, &mut |line| {
        found |= line.starts_with("size=");
    })?;
    match found {
        true => Ok(()),
        false => Err(Error::NoSound(music.to_owned())),
    }
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn run(
    tool: &'static str,
    mut command: Command,
    work: &Path,
    feed: Option<Feed>,
    cancel: &AtomicBool,
    on_line: &mut dyn FnMut(&str),
) -> Result<()> {
    check(cancel)?;
    command
        .current_dir(work)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env("SVT_LOG", "1")
        .stdin(match feed {
            Some(_) => Stdio::piped(),
            None => Stdio::null(),
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = command.spawn().map_err(|e| match e.kind() {
        ErrorKind::NotFound => Error::NotInstalled(tool),
        _ => e.into(),
    })?;
    let mut child = Running(child);
    let (stdin, stdout, stderr) = (
        child.0.stdin.take(),
        child.0.stdout.take(),
        child.0.stderr.take(),
    );
    let (send, lines) = mpsc::channel();
    let gave_up = &AtomicBool::new(false);
    thread::scope(move |scope| {
        let errors = scope.spawn(|| stderr.map(last_lines).unwrap_or_default());
        scope.spawn(move || {
            let text = stdout.map(|out| BufReader::new(out).lines());
            for line in text.into_iter().flatten().map_while(io::Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        let fed = feed.zip(stdin).map(|(feed, mut pipe)| {
            scope.spawn(move || {
                let fed = feed(&mut pipe);
                // On a broken pipe ffmpeg is ending by itself, and has yet to say why.
                let own = |e: &io::Error| e.kind() != ErrorKind::BrokenPipe;
                gave_up.store(fed.as_ref().is_err_and(own), Ordering::Relaxed);
                fed
            })
        });
        loop {
            check(cancel)?;
            if gave_up.load(Ordering::Relaxed) {
                child.0.kill()?;
            }
            match lines.recv_timeout(Duration::from_millis(100)) {
                Ok(line) => on_line(&line),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        let ended = child.0.wait()?;
        let why = errors.join().unwrap_or_default();
        let fed = match fed.map(thread::ScopedJoinHandle::join) {
            None => Ok(()),
            Some(Ok(fed)) => fed,
            Some(Err(panic)) => std::panic::resume_unwind(panic),
        };
        match fed {
            Err(e) if e.kind() != ErrorKind::BrokenPipe => return Err(e.into()),
            Ok(()) if ended.success() => return Ok(()),
            _ => {}
        }
        Err(failure(tool, why))
    })
}

fn failure(tool: &'static str, why: String) -> Error {
    let full = ["No space left on device", "Disk quota exceeded"];
    match full.iter().any(|text| why.contains(text)) {
        true => Error::NoSpace,
        false => Error::Failed { tool, why },
    }
}

fn last_lines(pipe: impl Read) -> String {
    let mut last = VecDeque::new();
    for line in BufReader::new(pipe).split(b'\n').map_while(io::Result::ok) {
        if last.len() == LAST_LINES {
            last.pop_front();
        }
        last.push_back(String::from_utf8_lossy(&line).trim().to_owned());
    }
    Vec::from(last).join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_that_is_not_installed_is_named() {
        let command = Command::new("easyshot-has-no-such-tool");
        let (work, cancel) = (std::env::temp_dir(), AtomicBool::new(false));
        let ran = run("ffmpeg", command, &work, None, &cancel, &mut |_| {});
        assert!(matches!(ran, Err(Error::NotInstalled("ffmpeg"))));
    }

    #[test]
    fn a_full_disk_is_told_from_other_failures() {
        let full = "Error writing trailer: No space left on device".to_owned();
        assert!(matches!(failure("ffmpeg", full), Error::NoSpace));
        let other = failure("ffmpeg", "Invalid data".to_owned());
        assert!(matches!(other, Error::Failed { why, .. } if why == "Invalid data"));
        let written = Error::from(io::Error::from(ErrorKind::StorageFull));
        assert!(matches!(written, Error::NoSpace));
    }

    #[test]
    fn only_the_last_lines_are_kept() {
        let text = "1\n2\n3\n4\n5\n6\n7\n";
        assert_eq!(last_lines(text.as_bytes()), "3\n4\n5\n6\n7");
    }
}
