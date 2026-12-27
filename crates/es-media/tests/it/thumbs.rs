use crate::media::{X264, ffmpeg, trimmed, video};
use es_media::{LaneError, Thumb, Thumbs};
use es_model::studio::Ticks;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

fn open(program: &str, source: &Path, rotation: u16, cache: &Path) -> (Thumbs, Receiver<()>) {
    let (tx, rx) = channel();
    let ready = move || {
        let _ = tx.send(());
    };
    let thumbs = Thumbs::open_with(Path::new(program), source, rotation, cache, ready).unwrap();
    (thumbs, rx)
}

fn settled(thumbs: &Thumbs, ready: &Receiver<()>, seconds: &[f64], height: u32) -> Vec<Thumb> {
    let times: Vec<Ticks> = seconds
        .iter()
        .map(|&s| Ticks::from_seconds(s).unwrap())
        .collect();
    loop {
        let found = thumbs.want(&times, height);
        if found.iter().all(|t| t.as_ref().is_some_and(|t| t.settled)) {
            return found.into_iter().flatten().collect();
        }
        assert_eq!(thumbs.error(), None);
        ready.recv_timeout(Duration::from_secs(10)).unwrap();
    }
}

fn number(thumb: &Thumb) -> usize {
    let cell = thumb.height as usize / 27;
    let row = (cell + cell / 2) * thumb.width as usize;
    (0..9).fold(0, |n, bit| {
        let green = thumb.bgra[(row + cell + bit * cell + cell / 2) * 4 + 1];
        n | (usize::from(green > 128) << bit)
    })
}

fn names(folder: &Path) -> Vec<String> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn each_time_gets_the_picture_of_its_keyframe() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.mp4", "a.mkv"] {
        let clip = video(dir.path(), name, "30", 150, X264);
        let cache = dir.path().join(format!("cache-{name}"));
        let (thumbs, ready) = open("ffmpeg", &clip, 0, &cache);
        let got = settled(&thumbs, &ready, &[2.5, 0.0, 4.5, 60.0], 360);
        let numbers: Vec<usize> = got.iter().map(number).collect();
        assert_eq!(numbers, [60, 0, 120, 120], "{name}");
        assert_eq!(got[0].time, Ticks::from_millis(2000), "{name}");
        assert_eq!((got[0].width, got[0].height), (640, 360));
    }
}

#[test]
fn an_old_picture_stands_in_until_the_right_one_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path(), "a.mp4", "30", 150, X264);
    let (thumbs, ready) = open("ffmpeg", &clip, 0, dir.path());
    settled(&thumbs, &ready, &[0.0], 54);
    let now = thumbs.want(&[Ticks::from_millis(4500)], 54);
    let now = now[0].as_ref().unwrap();
    assert!(!now.settled);
    assert_eq!(number(now), 0);
}

#[test]
fn a_turned_source_is_upright_in_its_own_shape() {
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("corner.mp4");
    let source = "color=black:s=320x180:r=30,drawbox=w=160:h=90:color=white:t=fill";
    ffmpeg(
        &[
            "-f",
            "lavfi",
            "-i",
            source,
            "-frames:v",
            "30",
            "-pix_fmt",
            "yuv420p",
        ],
        &clip,
    );
    for (rotation, size, corner) in [
        (0, (160, 90), (0, 0)),
        (90, (90, 160), (1, 0)),
        (180, (160, 90), (1, 1)),
        (270, (90, 160), (0, 1)),
    ] {
        let cache = dir.path().join(rotation.to_string());
        let (thumbs, ready) = open("ffmpeg", &clip, rotation, &cache);
        let height = size.1;
        let got = settled(&thumbs, &ready, &[0.0], height).remove(0);
        assert_eq!((got.width, got.height), size, "{rotation}");
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let at = (got.height / 4 + y * got.height / 2) * got.width
                + got.width / 4
                + x * got.width / 2;
            let white = got.bgra[at as usize * 4 + 1] > 128;
            assert_eq!(white, (x, y) == corner, "{rotation} at {x},{y}");
        }
    }
}

#[test]
fn a_second_open_reads_the_cache_and_a_changed_or_damaged_one_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let clip = video(dir.path(), "a.mp4", "30", 90, X264);
    let made = {
        let (thumbs, ready) = open("ffmpeg", &clip, 0, &cache);
        settled(&thumbs, &ready, &[1.5], 54).remove(0)
    };
    let none = "/nonexistent/ffmpeg";
    let (thumbs, ready) = open(none, &clip, 0, &cache);
    let read = settled(&thumbs, &ready, &[1.5], 54).remove(0);
    assert_eq!((read.time, read.bgra), (made.time, made.bgra));
    assert_eq!(thumbs.error(), None);
    drop(thumbs);

    let fails = |why: &str| {
        let (thumbs, ready) = open(none, &clip, 0, &cache);
        assert!(thumbs.want(&[Ticks::from_millis(1500)], 54)[0].is_none());
        ready.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(thumbs.error(), Some(LaneError::NoFfmpeg), "{why}");
    };
    let file = cache.join(&names(&cache)[0]);
    let good = std::fs::read(&file).unwrap();
    std::fs::write(&file, &good[..good.len() - 1]).unwrap();
    fails("cut short");
    std::fs::write(&file, &good).unwrap();
    video(dir.path(), "a.mp4", "30", 120, X264);
    fails("the source changed");
    let (thumbs, ready) = open("ffmpeg", &clip, 0, &cache);
    settled(&thumbs, &ready, &[3.5], 54);
}

#[test]
fn a_missing_source_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone.mp4");
    let opened = Thumbs::open(&gone, 0, dir.path(), || {});
    assert_eq!(opened.err(), Some(LaneError::NotFound(gone)));
}

#[test]
fn dropping_in_the_middle_leaves_no_partial_file_and_no_process() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let clip = video(dir.path(), "a.mp4", "30", 150, X264);
    let script = dir.path().join("slow-ffmpeg");
    let pid = dir.path().join("pid");
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho $$ > '{}'\nexec sleep 30\n", pid.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let (thumbs, _ready) = open(script.to_str().unwrap(), &clip, 0, &cache);
    thumbs.want(&[Ticks::ZERO], 54);
    let started = Instant::now();
    let id = loop {
        match std::fs::read_to_string(&pid) {
            Ok(text) if text.ends_with('\n') => break text.trim().to_owned(),
            _ => assert!(started.elapsed() < Duration::from_secs(5)),
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let dropped = Instant::now();
    drop(thumbs);
    assert!(dropped.elapsed() < Duration::from_secs(1));
    assert!(!Path::new("/proc").join(id).exists());
    assert_eq!(names(&cache), Vec::<String>::new());
}

#[test]
fn a_trimmed_file_starts_at_its_first_shown_picture() {
    let dir = tempfile::tempdir().unwrap();
    let (thumbs, ready) = open("ffmpeg", &trimmed(dir.path(), &[]), 0, dir.path());
    let got = settled(&thumbs, &ready, &[0.0, 0.2, 0.5], 360);
    let numbers: Vec<usize> = got.iter().map(number).collect();
    assert_eq!(numbers, [21, 21, 30]);
    assert_eq!(got[0].time, Ticks::ZERO);
}

#[test]
fn sound_before_the_picture_does_not_shift_the_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let clip = video(dir.path(), "a.mp4", "30", 90, X264);
    for name in ["late.mp4", "late.mkv"] {
        let late = dir.path().join(name);
        let mut args = vec!["-itsoffset", "0.5", "-i", clip.to_str().unwrap()];
        args.extend(["-f", "lavfi", "-i", "sine=d=4", "-c:v", "copy"]);
        ffmpeg(&args, &late);
        let cache = dir.path().join(format!("cache-{name}"));
        let (thumbs, ready) = open("ffmpeg", &late, 0, &cache);
        let got = settled(&thumbs, &ready, &[0.0, 1.2], 360);
        let numbers: Vec<usize> = got.iter().map(number).collect();
        assert_eq!(numbers, [0, 30], "{name}");
        assert_eq!(got[1].time, Ticks::from_millis(1000), "{name}");
    }
}
