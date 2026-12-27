use crate::media::{TONE, ffmpeg, trimmed};
use es_media::{LaneError, Peak, Peaks};
use es_model::studio::Ticks;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

fn open(program: &str, source: &Path, track: usize, cache: &Path) -> (Peaks, Receiver<()>) {
    let (tx, rx) = channel();
    let ready = move || {
        let _ = tx.send(());
    };
    let peaks = Peaks::open_with(Path::new(program), source, track, cache, ready).unwrap();
    (peaks, rx)
}

fn finish(peaks: &Peaks, ready: &Receiver<()>) -> Vec<Peak> {
    while !peaks.is_complete() {
        assert_eq!(peaks.error(), None);
        ready.recv_timeout(Duration::from_secs(10)).unwrap();
    }
    peaks.read(0, 0..usize::MAX)
}

fn tone(dir: &Path) -> PathBuf {
    let out = dir.join("tone.mka");
    let source = "aevalsrc='if(between(t,2,3),0.25*sin(2*PI*1000*t),0)':s=48000:d=4";
    ffmpeg(&["-f", "lavfi", "-i", source, "-c:a", "pcm_s16le"], &out);
    out
}

#[test]
fn a_tone_shows_at_its_time_and_height_at_every_level() {
    let dir = tempfile::tempdir().unwrap();
    let (peaks, ready) = open("ffmpeg", &tone(dir.path()), 0, dir.path());
    let got = finish(&peaks, &ready);
    assert_eq!(got.len(), 400);
    let loud = |p: &Peak| p.high > 100;
    assert_eq!(got.iter().position(loud), Some(200));
    assert_eq!(got.iter().rposition(loud), Some(299));
    let tone = got[250];
    assert!((8150..=8200).contains(&tone.high), "{tone:?}");
    assert!((-8200..=-8150).contains(&tone.low), "{tone:?}");
    let coarse = peaks.read(2, 0..usize::MAX);
    assert_eq!(coarse.len(), 25);
    assert_eq!(Peaks::span(2), Ticks::from_millis(160));
    assert_eq!(coarse.iter().position(loud), Some(12));
    assert_eq!(coarse[15], tone);
    assert_eq!(peaks.len(Peaks::LEVELS - 1), 1);
}

#[test]
fn sound_that_starts_late_in_the_file_keeps_its_time() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("late.mkv");
    let picture = "color=s=64x64:r=30:d=3";
    ffmpeg(
        &[
            "-f",
            "lavfi",
            "-i",
            picture,
            "-itsoffset",
            "1",
            "-f",
            "lavfi",
            "-i",
            "sine=f=1000:d=1",
            "-c:a",
            "pcm_s16le",
        ],
        &out,
    );
    let (peaks, ready) = open("ffmpeg", &out, 0, dir.path());
    let got = finish(&peaks, &ready);
    assert_eq!(got.iter().position(|p| p.high > 100), Some(100));
}

#[test]
fn a_second_open_reads_the_cache_and_a_changed_source_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let clip = tone(dir.path());
    let made = {
        let (peaks, ready) = open("ffmpeg", &clip, 0, dir.path());
        finish(&peaks, &ready)
    };
    let none = "/nonexistent/ffmpeg";
    let (peaks, ready) = open(none, &clip, 0, dir.path());
    assert_eq!(finish(&peaks, &ready), made);
    drop(peaks);
    ffmpeg(
        &["-f", "lavfi", "-i", "sine=d=1", "-c:a", "pcm_s16le"],
        &clip,
    );
    let (peaks, ready) = open(none, &clip, 0, dir.path());
    ready.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(peaks.error(), Some(LaneError::NoFfmpeg));
    let (peaks, ready) = open("ffmpeg", &clip, 0, dir.path());
    assert_eq!(finish(&peaks, &ready).len(), 100);
}

#[test]
fn a_track_the_file_lacks_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let (peaks, ready) = open("ffmpeg", &tone(dir.path()), 1, dir.path());
    ready.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(peaks.error(), Some(LaneError::NoTrack(1)));
}

#[test]
fn peaks_can_be_read_while_made_and_dropping_leaves_no_file_and_no_process() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let clip = tone(dir.path());
    let script = dir.path().join("slow-ffmpeg");
    let pid = dir.path().join("pid");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\necho $$ > '{}'\nhead -c 96000 /dev/zero\nexec sleep 30\n",
            pid.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let (peaks, _ready) = open(script.to_str().unwrap(), &clip, 0, &cache);
    let started = Instant::now();
    while peaks.len(0) < 100 {
        assert!(started.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!peaks.is_complete());
    let id = std::fs::read_to_string(&pid).unwrap().trim().to_owned();
    let dropped = Instant::now();
    drop(peaks);
    assert!(dropped.elapsed() < Duration::from_secs(1));
    assert!(!Path::new("/proc").join(id).exists());
    assert!(!cache.exists());
}

fn loud_from(source: &Path, cache: &Path) -> usize {
    let (peaks, ready) = open("ffmpeg", source, 0, cache);
    let got = finish(&peaks, &ready);
    got.iter().position(|p| p.high > 4000).unwrap()
}

#[test]
fn sound_is_placed_from_the_first_picture() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.mkv", "a.mp4"] {
        for (late, at) in [("picture", 150), ("sound", 250)] {
            let out = dir.path().join(format!("late-{late}-{name}"));
            let offset = |of| if of == late { "0.5" } else { "0" };
            let mut args = vec!["-itsoffset", offset("picture"), "-f", "lavfi", "-i"];
            args.extend(["color=s=64x64:r=30:d=4", "-itsoffset", offset("sound")]);
            args.extend(["-f", "lavfi", "-i", TONE, "-c:a", "aac"]);
            ffmpeg(&args, &out);
            let got = loud_from(&out, dir.path());
            assert!(got.abs_diff(at) <= 3, "{late} {name}: {got}");
        }
    }
    let got = loud_from(&trimmed(dir.path(), &[]), dir.path());
    assert!(got.abs_diff(130) <= 3, "trimmed: {got}");
}

#[test]
fn what_a_killed_run_left_goes_and_a_live_one_stays() {
    let dir = tempfile::tempdir().unwrap();
    let mut gone = std::process::Command::new("true").spawn().unwrap();
    gone.wait().unwrap();
    let left = dir.path().join(format!("aa.{}-0.part", gone.id()));
    let mut running = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let live = dir.path().join(format!("aa-0.{}-0.part", running.id()));
    std::fs::write(&left, b"half").unwrap();
    std::fs::write(&live, b"half").unwrap();
    let (peaks, ready) = open("ffmpeg", &tone(dir.path()), 0, dir.path());
    finish(&peaks, &ready);
    running.kill().unwrap();
    running.wait().unwrap();
    assert!(!left.exists());
    assert!(live.exists());
}

#[test]
fn a_linked_cache_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    let link = dir.path().join("cache");
    std::os::unix::fs::symlink(&elsewhere, &link).unwrap();
    let source = tone(dir.path());
    let peaks = Peaks::open(&source, 0, &link, || {});
    assert!(matches!(peaks.err(), Some(LaneError::Failed(_))));
    let thumbs = es_media::Thumbs::open(&source, 0, &link, || {});
    assert!(matches!(thumbs.err(), Some(LaneError::Failed(_))));
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}
