use crate::{request, worker_program};
use std::io::{Read, Write, pipe};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn line(sound: &Path) -> Vec<u8> {
    let mut line = serde_json::to_vec(&request(sound, Path::new("/no/model"))).unwrap();
    line.push(b'\n');
    line
}

#[test]
fn only_replies_reach_the_client_whatever_a_library_prints() {
    let dir = tempfile::tempdir().unwrap();
    let sound = dir.path().join("sound");
    std::fs::write(&sound, [0; 64]).unwrap();
    for (request, kind) in [
        (line(&sound), "model"),
        (line(&dir.path().join("none")), "sound"),
        (line(dir.path()), "sound"),
        (b"nonsense\n".to_vec(), "request"),
    ] {
        let mut worker = Command::new(worker_program())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = worker.stdin.take().unwrap();
        stdin.write_all(&request).unwrap();
        let output = worker.wait_with_output().unwrap();
        drop(stdin);
        let replies = String::from_utf8(output.stdout).unwrap();
        assert_eq!(replies.lines().count(), 1, "{replies}");
        assert!(
            replies.contains(&format!(r#""kind":"{kind}""#)),
            "{replies}"
        );
        assert_eq!(output.stderr, b"printed by a library\n");
    }
}

#[test]
fn a_worker_whose_client_died_ends_in_the_middle_of_its_work() {
    // A full pipe holds the worker at its first reply, as if it were busy for ever.
    let (mut replies, mut full) = pipe().unwrap();
    full.write_all(&[b' '; 65536]).unwrap();
    let mut worker = Command::new(worker_program())
        .stdin(Stdio::piped())
        .stdout(full)
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = worker.stdin.take().unwrap();
    stdin.write_all(&line(Path::new("/no/sound"))).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(worker.try_wait().unwrap(), None);

    drop(stdin);
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = worker.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            worker.kill().unwrap();
            panic!("the worker outlived its client");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(status.signal(), Some(9));
    let mut left = Vec::new();
    replies.read_to_end(&mut left).unwrap();
    assert_eq!(left.len(), 65536);
}
