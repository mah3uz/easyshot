#![allow(clippy::unwrap_used)]
use es_project::{Cancel, HeldBy, Keep, Options, Worker, import, transcribe, transcript};
use std::io::Write;
use std::ops::ControlFlow;
use std::path::Path;
use std::process::{Command, Stdio};

fn this_build() -> Worker {
    Worker {
        program: env!("CARGO_BIN_EXE_easyshot").into(),
        args: vec![Worker::COMMAND.into()],
    }
}

#[test]
fn the_worker_needs_no_home_no_display_and_no_bus_and_writes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let worker = this_build();
    let mut running = Command::new(worker.program)
        .args(worker.args)
        .env_clear()
        .env("HOME", home.path())
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // The worker ends without a reply once this closes.
    let mut stdin = running.stdin.take().unwrap();
    stdin.write_all(b"nonsense\n").unwrap();
    let out = running.wait_with_output().unwrap();
    let reply = String::from_utf8(out.stdout).unwrap();
    assert!(reply.contains(r#""kind":"request""#), "{reply}");
    assert_eq!(reply.lines().count(), 1);
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
}

#[test]
fn a_real_model_gives_a_project_its_transcript() {
    let name = "a_real_model_gives_a_project_its_transcript";
    let Some(model) = std::env::var_os("EASYSHOT_TEST_WHISPER_MODEL") else {
        eprintln!("skipped {name}: EASYSHOT_TEST_WHISPER_MODEL names no model");
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let video = root.path().join("speech.mkv");
    let speech = Path::new(env!("CARGO_MANIFEST_DIR")).join("../es-whisper/tests/speech.opus");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-f", "lavfi"])
        .args(["-i", "testsrc2=s=160x90:r=30:d=6", "-itsoffset", "1", "-i"])
        .arg(speech)
        .args(["-map", "0", "-map", "1", "-c:a", "copy"])
        .arg(&video)
        .status();
    assert!(made.unwrap().success());
    let go = &mut |_, _| ControlFlow::Continue(());
    let dir = import(&root.path().join("recordings"), &video, Keep::Link, go).unwrap();

    let options = Options {
        model: model.into(),
        language: None,
        worker: this_build(),
    };
    let mut progress = Vec::new();
    transcribe(
        &dir,
        HeldBy::Agent,
        "src_1".parse().unwrap(),
        &options,
        &Cancel::default(),
        &mut |p| progress.push(p),
    )
    .unwrap();
    assert!(progress.is_sorted() && progress.last() == Some(&100));

    let transcript = transcript(&dir).unwrap().unwrap();
    let source = &transcript.sources[0];
    assert_eq!(source.language, "en");
    let words: Vec<_> = source.segments.iter().flat_map(|s| &s.words).collect();
    let spoken = [
        ("they", 1.33),
        ("up", 2.36),
        ("dried", 3.88),
        ("house", 4.36),
        ("spring", 5.33),
    ];
    let mut off = spoken.map(|(text, at)| {
        let word = words.iter().find(|w| w.text.to_lowercase().contains(text));
        (word.unwrap().start.to_seconds() - at).abs()
    });
    off.sort_by(f64::total_cmp);
    eprintln!(
        "{}: words start {off:?} s from where they are spoken",
        source.model
    );
    assert!(off[2] <= 0.08);
}
