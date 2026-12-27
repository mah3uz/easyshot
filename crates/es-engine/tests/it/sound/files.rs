use super::media::*;
use es_engine::sound::Error;
use std::fs::{self, File};
use std::io::{Write, stdout};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

fn inodes(p: &Project, end: &str) -> Vec<u64> {
    let work = p.work();
    let inode = |name: &String| fs::metadata(work.join(name)).unwrap().ino();
    p.files(end).iter().map(inode).collect()
}

#[test]
fn moving_a_cut_uses_the_premix_again_and_an_old_file_stays_readable() {
    let mut p = Project::of(sound(voice, 6));
    p.doc.audio.denoise = true;
    p.clip(0, 0..5000, 100);
    let first = p.render().unwrap().unwrap();
    let (premix, wav) = (inodes(&p, ".f32"), inodes(&p, ".wav"));
    assert_eq!((premix.len(), wav.len()), (1, 1));

    assert_eq!(p.render().unwrap(), Some(first.clone()));
    assert_eq!(inodes(&p, ".wav"), wav, "nothing changed");

    let playing = File::open(&first).unwrap();
    p.doc.clips.clear();
    p.clip(0, 1000..4500, 100);
    let second = p.render().unwrap().unwrap();
    assert_ne!(second, first);
    assert_eq!(inodes(&p, ".f32"), premix, "the premix was made again");
    assert_eq!(p.files(".wav").len(), 1, "the old one is gone");
    let mut four = [0; 4];
    playing.read_exact_at(&mut four, 0).unwrap();
    assert_eq!(&four, b"RIFF");
}

#[test]
fn whatever_changes_the_sound_makes_new_files() {
    let mut p = Project::of(sound(voice, 3));
    p.clip(0, 0..2500, 100);
    let mut seen = vec![p.files_after_render()];
    p.doc.audio.tracks[0].volume = 0.5;
    seen.push(p.files_after_render());
    p.doc.sources[0].offsets.mic = es_model::studio::Ticks::from_millis(10);
    seen.push(p.files_after_render());
    p.doc.audio.mono = true;
    seen.push(p.files_after_render());
    p.doc.audio.denoise = true;
    seen.push(p.files_after_render());
    let source = File::options()
        .append(true)
        .open(p.dir.path().join("0.mkv"))
        .unwrap();
    source.set_modified(std::time::SystemTime::now()).unwrap();
    seen.push(p.files_after_render());
    for (i, files) in seen.iter().enumerate() {
        assert_eq!(files.len(), 2, "{files:?}");
        assert!(!seen[..i].iter().flatten().any(|f| files.contains(f)));
    }
}

impl Project {
    fn files_after_render(&self) -> Vec<String> {
        self.render().unwrap();
        [self.files(".f32"), self.files(".wav")].concat()
    }
}

#[test]
fn leftovers_of_a_killed_run_go_and_other_files_stay() {
    let mut p = Project::of(sound(voice, 2));
    p.clip(0, 0..2000, 100);
    fs::create_dir_all(p.work()).unwrap();
    let left = format!("sound-{}.wav.123.part", "0a".repeat(16));
    let others = ["peaks.json", "sound-effects.wav", "sound-mine.part"];
    for name in [left.as_str()].iter().chain(&others) {
        fs::write(p.work().join(name), b"x").unwrap();
    }
    p.render().unwrap();
    assert!(!p.work().join(left).exists());
    assert!(others.iter().all(|name| p.work().join(name).exists()));
}

#[test]
fn two_renders_at_once_take_turns() {
    let mut p = Project::of(sound(voice, 5));
    p.clip(0, 0..5000, 50);
    let made = thread::scope(|s| {
        let runs = [0; 3].map(|_| s.spawn(|| p.render().unwrap()));
        runs.map(|r| r.join().unwrap())
    });
    assert!(made.iter().all(|m| m == &made[0]));
}

fn long(p: &mut Project) {
    let args = [
        "-f",
        "lavfi",
        "-i",
        "color=s=64x64:r=1:d=1800",
        "-f",
        "lavfi",
        "-i",
        "anoisesrc=r=48000:a=0.1:d=1800",
        "-c:v",
        "ffv1",
        "-c:a",
        "pcm_s16le",
    ];
    ffmpeg(&args, &p.dir.path().join("long.mkv"));
    p.add("long.mkv", 1_800_000, 1);
    p.clip(0, 0..1_800_000, 100);
}

#[test]
fn cancel_ends_within_a_second_and_leaves_no_partial_file() {
    let mut p = Project::new();
    long(&mut p);
    p.doc.audio.denoise = true;
    let stop_at = |from: f64| {
        let cancel = AtomicBool::new(false);
        let mut asked = None;
        let ended = p.render_with(
            &mut |done| {
                if done > from && asked.is_none() {
                    asked = Some(Instant::now());
                    cancel.store(true, Ordering::Relaxed);
                }
            },
            &cancel,
        );
        assert!(matches!(ended, Err(Error::Cancelled)), "{ended:?}");
        assert!(asked.unwrap().elapsed() < Duration::from_secs(1));
        assert_eq!(p.files(".part"), [""; 0]);
        assert_eq!(p.files(".wav"), [""; 0]);
        assert!(!runs_in(&p.work()));
    };
    stop_at(0.0);
    p.doc.audio.denoise = false;
    let stop_at = |from: f64| {
        let cancel = AtomicBool::new(false);
        let ended = p.render_with(
            &mut |done| cancel.store(done > from, Ordering::Relaxed),
            &cancel,
        );
        assert!(matches!(ended, Err(Error::Cancelled)), "{ended:?}");
        assert_eq!(p.files(".part"), [""; 0]);
        assert_eq!((p.files(".wav").len(), p.files(".f32").len()), (0, 1));
        assert!(!runs_in(&p.work()));
    };
    stop_at(0.5);
}

fn runs_in(folder: &Path) -> bool {
    let all = fs::read_dir("/proc").unwrap().flatten();
    all.filter_map(|e| fs::read_link(e.path().join("cwd")).ok())
        .any(|cwd| cwd == folder)
}

#[test]
fn a_failing_ffmpeg_says_why_and_leaves_no_partial_file() {
    let mut p = Project::of(sound(voice, 2));
    p.clip(0, 0..2000, 100);
    p.doc.audio.tracks[0].audio_index = 7;
    let failed = p.render();
    assert!(
        matches!(&failed, Err(Error::Failed { tool: "ffmpeg", why }) if why.contains("matches no streams")),
        "{failed:?}"
    );
    assert_eq!(p.files("").len(), 1, "only the lock: {:?}", p.files(""));

    p.doc.audio.tracks[0].audio_index = 0;
    fs::write(p.dir.path().join("0.mkv"), b"not a video").unwrap();
    let failed = p.render();
    assert!(matches!(&failed, Err(Error::Failed { tool: "ffprobe", why }) if !why.is_empty()));

    fs::remove_file(p.dir.path().join("0.mkv")).unwrap();
    assert!(matches!(p.render(), Err(Error::Missing(path)) if path.ends_with("0.mkv")));
}

#[test]
#[ignore = "a timing to read, run in release"]
fn an_hour() {
    let mut p = Project::new();
    let short = Project::of(Sound {
        channels: 2,
        ..sound(voice, 60)
    });
    let input = short.dir.path().join("0.mkv");
    let args = ["-stream_loop", "59", "-i", input.to_str().unwrap()];
    let codecs = ["-c:v", "copy", "-c:a", "aac"];
    ffmpeg(
        &[&args[..], &codecs].concat(),
        &p.dir.path().join("hour.mkv"),
    );
    p.add("hour.mkv", 3_600_000, 1);
    for from in (0..3600).step_by(60) {
        let percent = if from % 240 == 0 { 150 } else { 100 };
        p.clip(0, from * 1000..from * 1000 + 59_000, percent);
    }
    for denoise in [false, true] {
        p.doc.audio.denoise = denoise;
        for what in ["whole", "a cut moved"] {
            let began = Instant::now();
            p.render().unwrap();
            let _ = writeln!(stdout(), "denoise {denoise}, {what}: {:?}", began.elapsed());
            p.doc.clips[3].span.end = p.doc.clips[3].span.end - es_model::studio::Ticks(9000);
        }
    }
}
