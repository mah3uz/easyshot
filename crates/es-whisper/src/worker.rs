use crate::Transcript;
use crate::engine::{self, EngineError, Options};
use rustix::process::{Signal, getpid, kill_process};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// 32-bit floats in this machine's byte order, mono at [`engine::SAMPLE_RATE`].
    pub sound: PathBuf,
    pub options: Options,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub(crate) enum Reply {
    Progress { percent: u8 },
    Done { transcript: Transcript },
    Failed { error: EngineError },
}

fn send(replies: &mut File, reply: &Reply) -> io::Result<()> {
    let mut line = serde_json::to_vec(reply)?;
    line.push(b'\n');
    replies.write_all(&line)
}

/// Kills the process if `stdin` closes first: the client is gone, and whisper.cpp can't be interrupted safely.
pub fn run(stdin: impl AsFd, stdout: impl AsFd) -> io::Result<()> {
    let mut requests = BufReader::new(File::from(stdin.as_fd().try_clone_to_owned()?));
    let mut replies = File::from(stdout.as_fd().try_clone_to_owned()?);
    // whisper.cpp prints to the process's own stdout, which must not reach the client as a reply.
    rustix::stdio::dup2_stdout(io::stderr())?;

    let mut line = Vec::new();
    requests.read_until(b'\n', &mut line)?;
    std::thread::Builder::new().spawn(move || {
        let _ = io::copy(&mut requests, &mut io::sink());
        let _ = kill_process(getpid(), Signal::KILL);
    })?;

    let mut progress = replies.try_clone()?;
    let result = serde_json::from_slice::<Request>(&line)
        .map_err(|e| EngineError::Request(e.to_string()))
        .and_then(|request| {
            let samples = read_sound(&request.sound)?;
            engine::transcribe(&samples, &request.options, move |percent| {
                let _ = send(&mut progress, &Reply::Progress { percent });
            })
        });
    let reply = match result {
        Ok(transcript) => Reply::Done { transcript },
        Err(error) => Reply::Failed { error },
    };
    send(&mut replies, &reply)
}

fn read_sound(path: &Path) -> Result<Vec<f32>, EngineError> {
    let unreadable = |e: io::Error| EngineError::Sound(e.to_string());
    let about = std::fs::metadata(path).map_err(unreadable)?;
    // Opening a pipe would wait for a writer.
    if !about.is_file() || about.len() % 4 != 0 {
        return Err(EngineError::Sound("it is not a file of samples".into()));
    }
    let count = usize::try_from(about.len() / 4).unwrap_or(usize::MAX);
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(count)
        .map_err(|e| EngineError::Sound(e.to_string()))?;
    let mut file = BufReader::new(File::open(path).map_err(unreadable)?);
    let mut sample = [0; 4];
    for _ in 0..count {
        file.read_exact(&mut sample).map_err(unreadable)?;
        samples.push(f32::from_ne_bytes(sample));
    }
    Ok(samples)
}
