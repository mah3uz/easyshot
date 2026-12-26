use crate::Transcript;
use crate::engine::EngineError;
use crate::worker::{Reply, Request};
use rustix::process::{Pid, Signal, kill_process_group};
use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const MAX_REPLY: u64 = 64 << 20;
const KEPT_ERRORS: usize = 4096;
const POLL: Duration = Duration::from_millis(100);
const GRACE: Duration = Duration::from_secs(2);

// Without its own variable, a library finds the display and the bus through XDG_RUNTIME_DIR.
const SESSION: [&str; 5] = [
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "WAYLAND_SOCKET",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_RUNTIME_DIR",
];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the transcription process did not start: {0}")]
    Start(#[source] io::Error),
    #[error("the transcription was cancelled")]
    Cancelled,
    #[error("the transcription ran out of memory")]
    OutOfMemory,
    #[error("the transcription process crashed ({status}): {stderr}")]
    Crashed { status: String, stderr: String },
    #[error("the transcription process gave no usable answer: {0}")]
    Nonsense(String),
    #[error(transparent)]
    Engine(#[from] EngineError),
}

struct Process {
    child: Mutex<Child>,
    cancelled: AtomicBool,
}

impl Process {
    fn child(&self) -> MutexGuard<'_, Child> {
        self.child.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The lock spans the check and the signal, so the id can't have passed to another process between them.
    fn kill(&self) {
        let mut child = self.child();
        if let Ok(None) = child.try_wait()
            && let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw)
        {
            let _ = kill_process_group(group, Signal::KILL);
        }
    }

    fn exited(&self) -> Option<ExitStatus> {
        self.child().try_wait().ok().flatten()
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

#[derive(Clone)]
pub struct Canceller(Arc<Process>);

impl Canceller {
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
        self.0.kill();
    }
}

enum Line {
    Reply(Vec<u8>),
    TooLong,
}

pub struct Client {
    process: Arc<Process>,
    lines: Receiver<Line>,
    errors: Receiver<Vec<u8>>,
    // The worker ends itself when this closes.
    _lifeline: Arc<ChildStdin>,
}

impl Client {
    pub fn start(
        program: &Path,
        args: &[impl AsRef<OsStr>],
        request: &Request,
    ) -> Result<Client, Error> {
        let mut line = serde_json::to_vec(request).map_err(|e| Error::Start(e.into()))?;
        line.push(b'\n');

        let mut command = Command::new(program);
        command
            .args(args)
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in SESSION {
            command.env_remove(name);
        }
        let mut child = command.spawn().map_err(Error::Start)?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(Error::Start(io::ErrorKind::BrokenPipe.into()));
        };

        let lifeline = Arc::new(stdin);
        let stdin = lifeline.clone();
        // On its own thread, since a child that never reads would hold a long request up for ever.
        std::thread::spawn(move || (&*stdin).write_all(&line));
        let (send_line, lines) = mpsc::sync_channel(16);
        std::thread::spawn(move || {
            read_lines(stdout, |line| send_line.send(line).is_ok());
        });
        let (send_errors, errors) = mpsc::channel();
        std::thread::spawn(move || send_errors.send(last_bytes(stderr)));

        Ok(Client {
            process: Arc::new(Process {
                child: Mutex::new(child),
                cancelled: AtomicBool::new(false),
            }),
            lines,
            errors,
            _lifeline: lifeline,
        })
    }

    pub fn canceller(&self) -> Canceller {
        Canceller(self.process.clone())
    }

    pub fn wait(self, mut on_progress: impl FnMut(u8)) -> Result<Transcript, Error> {
        let mut gone: Option<Instant> = None;
        loop {
            let line = self.lines.recv_timeout(POLL);
            if self.process.is_cancelled() {
                return Err(Error::Cancelled);
            }
            match line {
                Ok(Line::Reply(line)) => match serde_json::from_slice(&line) {
                    Ok(Reply::Progress { percent }) => on_progress(percent.min(100)),
                    Ok(Reply::Done { transcript }) => return Ok(transcript),
                    Ok(Reply::Failed { error }) => return Err(error.into()),
                    Err(e) => return Err(Error::Nonsense(e.to_string())),
                },
                Ok(Line::TooLong) => return Err(Error::Nonsense("a reply has no end".into())),
                Err(RecvTimeoutError::Disconnected) => return Err(self.ending()),
                // A process the child left behind can hold its output open.
                Err(RecvTimeoutError::Timeout) if self.process.exited().is_some() => {
                    if gone.get_or_insert_with(Instant::now).elapsed() > GRACE {
                        return Err(self.ending());
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn ending(&self) -> Error {
        let deadline = Instant::now() + GRACE;
        let status = loop {
            if let Some(status) = self.process.exited() {
                break status;
            }
            if Instant::now() > deadline {
                return Error::Nonsense("it closed its output and went on".into());
            }
            std::thread::sleep(POLL / 10);
        };
        if self.process.is_cancelled() {
            return Error::Cancelled;
        }
        let stderr = self.errors.recv_timeout(GRACE).unwrap_or_default();
        let stderr = String::from_utf8_lossy(&stderr).trim().to_owned();
        let out_of_memory = ["memory allocation of", "std::bad_alloc"]
            .iter()
            .any(|sign| stderr.contains(sign));
        // The kernel ends a process with SIGKILL when memory runs out, and nothing else here does.
        if status.signal() == Some(Signal::KILL.as_raw()) || out_of_memory {
            Error::OutOfMemory
        } else if status.success() {
            Error::Nonsense("it ended without a result".into())
        } else {
            Error::Crashed {
                status: status.to_string(),
                stderr,
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.process.kill();
        let _ = self.process.child().wait();
    }
}

fn read_lines(from: impl Read, mut send: impl FnMut(Line) -> bool) {
    let mut from = BufReader::new(from);
    loop {
        let mut line = Vec::new();
        let read = from.by_ref().take(MAX_REPLY).read_until(b'\n', &mut line);
        let whole = line.last() == Some(&b'\n');
        if read.is_err() || (!whole && (line.len() as u64) < MAX_REPLY) {
            return;
        }
        if !whole {
            send(Line::TooLong);
            return;
        }
        if !send(Line::Reply(line)) {
            return;
        }
    }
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
