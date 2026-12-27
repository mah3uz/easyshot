use super::support::*;
use crate::export::{Error, Step};
use es_media::Encoder;
use es_model::studio::*;
use es_studio::RangeError;
use std::fs;
use std::io::{Write, stdout};
use std::os::unix::fs::PermissionsExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn one_clip(rate: u32, frames: u32) -> Rig {
    let mut rig = Rig::new(FrameRate::new(rate, 1).unwrap());
    let a = rig.clip("a.mkv", rate, frames);
    rig.cut(a, 0, i64::from(frames * 1000 / rate), 100);
    rig
}

fn with_sound(rig: &mut Rig, seconds: u32) {
    let tone = format!("anoisesrc=r=48000:a=0.1:d={seconds}");
    let args = ["-f", "lavfi", "-i", &tone, "-c:a", "pcm_s16le"];
    ffmpeg(&args, &rig.dir.path().join("music.wav"));
    rig.doc.audio.music = Some(Music::new("music.wav".into()));
}

fn cancelled_in(rig: &Rig, step: Step, from: f64) {
    let cancel = AtomicBool::new(false);
    let mut asked = None;
    let ended = rig.export_with(
        "video.mp4",
        &mut |now, part| {
            if now == step && part >= from && asked.is_none() {
                asked = Some(Instant::now());
                cancel.store(true, Ordering::Relaxed);
            }
        },
        &cancel,
    );
    let took = asked.expect("the step came").elapsed();
    assert!(is_cancelled(&ended), "{step:?}: {ended:?}");
    assert!(took < Duration::from_millis(500), "{step:?} took {took:?}");
    assert_eq!(rig.left(&[]), [""; 0]);
}

#[test]
fn a_cancel_in_any_step_is_quick_and_leaves_nothing() {
    let Some(()) = gpu("a_cancel_in_any_step_is_quick_and_leaves_nothing") else {
        return;
    };
    let mut rig = one_clip(60, 480);
    with_sound(&mut rig, 60);
    rig.doc.cover_frame = Some(at(rig.doc.sources[0].id, 4000));
    for (step, from) in [
        (Step::Sound, 0.0),
        (Step::Sound, 1.0),
        (Step::Picture, 0.0),
        (Step::Picture, 0.4),
        (Step::Finishing, 0.0),
    ] {
        cancelled_in(&rig, step, from);
    }
    rig.doc.export.format = ExportFormat::Gif;
    rig.doc.cover_frame = None;
    cancelled_in(&rig, Step::Picture, 0.6);
}

#[test]
fn a_crash_on_the_way_leaves_nothing() {
    let Some(()) = gpu("a_crash_on_the_way_leaves_nothing") else {
        return;
    };
    let rig = one_clip(60, 480);
    let crashed = catch_unwind(AssertUnwindSafe(|| {
        let mut progress = |step, part| assert!(step != Step::Picture || part < 0.3);
        rig.export_with("video.mp4", &mut progress, &AtomicBool::new(false))
    }));
    assert!(crashed.is_err());
    assert_eq!(rig.left(&[]), [""; 0]);
    let work = fs::read_dir(rig.dir.path().join("work")).unwrap();
    assert_eq!(work.count(), 0);
}

#[test]
fn a_file_already_there_is_never_replaced() {
    let Some(()) = gpu("a_file_already_there_is_never_replaced") else {
        return;
    };
    let rig = one_clip(30, 60);
    let target = rig.target("video.mp4");
    fs::write(&target, b"mine").unwrap();
    let mut steps = 0;
    let ended = rig.export_with("video.mp4", &mut |_, _| steps += 1, &AtomicBool::new(false));
    assert!(matches!(ended, Err(Error::Exists(ref path)) if *path == target));
    assert_eq!(steps, 0, "no work before the answer");

    fs::remove_file(&target).unwrap();
    let ended = rig.export_with(
        "video.mp4",
        &mut |step, _| {
            if step == Step::Finishing {
                fs::write(&target, b"mine").unwrap();
            }
        },
        &AtomicBool::new(false),
    );
    assert!(matches!(ended, Err(Error::Exists(ref path)) if *path == target));
    assert_eq!(fs::read(&target).unwrap(), b"mine");
    assert_eq!(rig.left(&["video.mp4"]), [""; 0]);
}

#[test]
fn what_cannot_be_exported_is_told_before_the_work() {
    let mut rig = Rig::new(FrameRate::FPS_30);
    assert!(matches!(rig.export("video.mp4"), Err(Error::Empty)));
    let a = source(&mut rig.doc, "a.mkv", 30, 300);
    rig.cut(a, 0, 2000, 100);
    let ended = rig.export("nowhere/video.mp4");
    assert!(matches!(ended, Err(Error::NoFolder(path)) if path == rig.target("nowhere")));
    rig.range(at(a, 5000), at(a, 6000));
    let ended = rig.export("video.mp4");
    assert!(matches!(ended, Err(Error::Range(RangeError::StartCutAway))));
    assert_eq!(rig.left(&[]), [""; 0]);
}

#[track_caller]
fn fails_on(
    rig: &Rig,
    name: &str,
    progress: &mut dyn FnMut(Step, f64),
) -> (Ticks, es_media::Error) {
    let ended = rig.export_with("video.mp4", progress, &AtomicBool::new(false));
    assert_eq!(rig.left(&[]), [""; 0]);
    match ended {
        Err(Error::Source { path, at, why }) if path == rig.dir.path().join(name) => (at, why),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_source_gone_during_the_export_ends_it() {
    let Some(()) = gpu("a_source_gone_during_the_export_ends_it") else {
        return;
    };
    let mut rig = one_clip(60, 480);
    let b = rig.clip("b.mkv", 30, 60);
    rig.cut(b, 500, 1500, 100);
    let path = rig.dir.path().join("b.mkv");
    let mut remove = |step, _| {
        if step == Step::Picture {
            let _ = fs::remove_file(&path);
        }
    };
    let (at, why) = fails_on(&rig, "b.mkv", &mut remove);
    assert_eq!(at, Ticks::from_millis(500));
    assert_eq!(why, es_media::Error::NotFound(path.clone()));
}

#[test]
fn a_damaged_source_ends_the_export() {
    let Some(()) = gpu("a_damaged_source_ends_the_export") else {
        return;
    };
    let rig = one_clip(30, 240);
    let path = rig.dir.path().join("a.mkv");
    let whole = fs::read(&path).unwrap();
    fs::write(&path, b"not a video").unwrap();
    fails_on(&rig, "a.mkv", &mut |_, _| {});
    fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    let (at, why) = fails_on(&rig, "a.mkv", &mut |_, _| {});
    assert!((3000..6000).contains(&(at.0 / 90)), "{at}");
    assert!(matches!(why, es_media::Error::Damaged(_)), "{why}");
}

#[test]
fn a_source_whose_last_picture_stays_is_not_a_damaged_one() {
    let Some(()) = gpu("a_source_whose_last_picture_stays_is_not_a_damaged_one") else {
        return;
    };
    let mut rig = Rig::new(FrameRate::FPS_30);
    clip(rig.dir.path(), "steady.mp4", 30, 60);
    let steady = rig.dir.path().join("steady.mp4");
    let long = "setts=pts=PTS:dts=DTS:duration=DURATION+2*eq(N\\,59)/TB";
    let args = [
        "-i",
        steady.to_str().unwrap(),
        "-c:v",
        "libx264",
        "-bf",
        "0",
        "-bsf:v",
        long,
    ];
    ffmpeg(&args, &rig.dir.path().join("a.mp4"));
    let duration = es_media::probe(&rig.dir.path().join("a.mp4"))
        .unwrap()
        .duration;
    let a = source(&mut rig.doc, "a.mp4", 30, 60);
    rig.doc.sources[0].duration = duration;
    rig.cut(a, 0, duration.0 / 90, 100);
    let done = rig.export("video.mp4").unwrap();
    let want: Vec<i64> = (0..60).chain([59; 60]).collect();
    assert_eq!(numbers(&done.path), want);
}

fn stand_in(rig: &Rig, on_nvenc: &str) -> PathBuf {
    let path = rig.dir.path().join("ffmpeg-stand-in");
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *h264_nvenc*) {on_nvenc}; echo 'no capable devices' >&2; exit 1;; esac\nexec ffmpeg \"$@\"\n"
    );
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn when_nvenc_fails_x264_does_all_of_it() {
    let Some(()) = gpu("when_nvenc_fails_x264_does_all_of_it") else {
        return;
    };
    for (name, on_nvenc) in [
        ("at once.mp4", "true"),
        ("later.mp4", "head -c 30000000 >/dev/null"),
    ] {
        let mut rig = one_clip(30, 60);
        rig.encoders = vec![Encoder::X264, Encoder::NvencH264];
        rig.ffmpeg = stand_in(&rig, on_nvenc);
        let done = rig.export(name).unwrap();
        assert_eq!(
            (done.encoder, done.nvenc_failed),
            (Some(Encoder::X264), true)
        );
        assert_eq!(numbers(&done.path), (0..60).collect::<Vec<_>>());
        rig.encoders = vec![Encoder::NvencH264];
        let ended = rig.export("again.mp4");
        assert!(ended.is_err_and(|e| e.to_string().contains("no capable devices")));
        assert_eq!(rig.left(&[name]), [""; 0]);
    }
}

#[test]
fn a_file_with_too_few_frames_is_not_kept() {
    let Some(()) = gpu("a_file_with_too_few_frames_is_not_kept") else {
        return;
    };
    let mut rig = one_clip(30, 60);
    let path = rig.dir.path().join("ffmpeg-short");
    let script = "#!/bin/sh\nfor last; do :; done\ncat >/dev/null\nexec ffmpeg -v error -y -f lavfi -i testsrc=d=1:r=30 -f mp4 \"$last\"\n";
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    rig.ffmpeg = path;
    let ended = rig.export("video.mp4");
    let short = |e: &Error| {
        matches!(
            e,
            Error::Frames {
                written: 30,
                planned: 60
            }
        )
    };
    assert!(ended.is_err_and(|e| short(&e)));
    assert_eq!(rig.left(&[]), [""; 0]);
}

#[test]
fn odd_names_are_only_names() {
    let Some(()) = gpu("odd_names_are_only_names") else {
        return;
    };
    let mut rig = Rig::new(FrameRate::FPS_30);
    let odd = "-y %03d:'pipe\\ \"$(x)\n;é.mp4";
    clip(rig.dir.path(), "a.mp4", 30, 30);
    fs::create_dir(rig.dir.path().join("-in:%d")).unwrap();
    let name = "-in:%d/-i %02d:a.mp4";
    fs::rename(rig.dir.path().join("a.mp4"), rig.dir.path().join(name)).unwrap();
    let a = source(&mut rig.doc, name, 30, 30);
    rig.cut(a, 0, 1000, 100);
    with_sound(&mut rig, 2);
    let music = "-in:%d/music:%d.wav";
    fs::rename(rig.dir.path().join("music.wav"), rig.dir.path().join(music)).unwrap();
    rig.doc.audio.music = Some(Music::new(music.into()));
    fs::create_dir(rig.target("-out:%d")).unwrap();
    let done = rig.export(&format!("-out:%d/{odd}")).unwrap();
    assert_eq!(done.path, rig.target("-out:%d").join(odd));
    assert_eq!(numbers(&done.path), (0..30).collect::<Vec<_>>());
    assert_eq!(fs::read_dir(rig.target("-out:%d")).unwrap().count(), 1);
}

#[test]
#[ignore = "a speed to read"]
fn a_minute_of_1080p60_to_1080p30() {
    let mut rig = Rig::new(FrameRate::FPS_30);
    rig.doc.export.size = ExportSize::P1080;
    rig.doc.export.quality = ExportQuality::Balanced;
    let picture = "testsrc2=s=1920x1080:r=60:d=60";
    let args = [
        "-f", "lavfi", "-i", picture, "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt",
        "yuv420p",
    ];
    ffmpeg(&args, &rig.dir.path().join("a.mp4"));
    let a = source(&mut rig.doc, "a.mp4", 60, 3600);
    let place = &mut rig.doc.sources[0];
    (place.width, place.height) = (1920, 1080);
    rig.cut(a, 0, 60_000, 100);
    with_sound(&mut rig, 20);
    for encoder in es_media::working_encoders() {
        if matches!(encoder, Encoder::X264 | Encoder::NvencH264) {
            rig.encoders = vec![encoder.clone()];
            let start = Instant::now();
            let done = rig.export(&format!("{encoder:?}.mp4")).unwrap();
            let took = start.elapsed();
            let _ = writeln!(stdout(), "{encoder:?}: {took:?}, {} bytes", done.bytes);
        }
    }
}
