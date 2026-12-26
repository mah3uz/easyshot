use crate::{request, worker_program};
use es_whisper::client::Client;
use std::path::Path;
use std::process::Command;

/// Where each word of the clip begins and ends, in seconds.
const SPOKEN: [(&str, f64, f64); 19] = [
    ("they", 0.33, 0.52),
    ("ought", 0.52, 0.74),
    ("to", 0.74, 0.84),
    ("be", 0.84, 0.99),
    ("taken", 0.99, 1.36),
    ("up", 1.36, 1.54),
    ("in", 1.54, 1.73),
    ("the", 1.73, 1.82),
    ("autumn", 1.82, 2.23),
    ("and", 2.48, 2.73),
    ("when", 2.73, 2.88),
    ("dried", 2.88, 3.2),
    ("in", 3.2, 3.28),
    ("the", 3.28, 3.36),
    ("house", 3.36, 3.72),
    ("will", 3.72, 3.84),
    ("keep", 3.84, 4.13),
    ("till", 4.13, 4.33),
    ("spring", 4.33, 4.64),
];

#[test]
fn a_real_clip_gives_its_words_at_their_times() {
    let Some(model) = std::env::var_os("EASYSHOT_TEST_WHISPER_MODEL") else {
        eprintln!(
            "skipped a_real_clip_gives_its_words_at_their_times: EASYSHOT_TEST_WHISPER_MODEL names no model"
        );
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let sound = dir.path().join("sound");
    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/speech.opus"))
        .args(["-ac", "1", "-ar", "16000", "-f", "f32le"])
        .arg(&sound)
        .status();
    if !decoded.is_ok_and(|status| status.success()) {
        eprintln!(
            "skipped a_real_clip_gives_its_words_at_their_times: ffmpeg can't decode the clip"
        );
        return;
    }

    let request = request(&sound, Path::new(&model));
    let mut progress = Vec::new();
    let transcript = Client::start(&worker_program(), &[""; 0], &request)
        .unwrap()
        .wait(|p| progress.push(p))
        .unwrap();

    assert_eq!(transcript.language, "en");
    assert!(!progress.is_empty() && progress.is_sorted());
    let words: Vec<_> = transcript.segments.iter().flat_map(|s| &s.words).collect();
    let texts: Vec<String> = words
        .iter()
        .map(|w| {
            w.text
                .to_lowercase()
                .replace(|c: char| !c.is_alphabetic(), "")
        })
        .collect();
    assert_eq!(texts, SPOKEN.map(|(text, ..)| text));

    let median = |mut off: Vec<f64>| {
        off.sort_by(f64::total_cmp);
        off[off.len() / 2]
    };
    let pairs = || words.iter().zip(SPOKEN);
    let starts = median(
        pairs()
            .map(|(w, s)| (w.start.to_seconds() - s.1).abs())
            .collect(),
    );
    let ends = median(
        pairs()
            .map(|(w, s)| (w.end.to_seconds() - s.2).abs())
            .collect(),
    );
    assert!(
        starts <= 0.08 && ends <= 0.08,
        "starts {starts} s, ends {ends} s out"
    );
    assert!(
        words
            .iter()
            .all(|w| w.confidence > 0.0 && w.confidence <= 1.0)
    );
}
