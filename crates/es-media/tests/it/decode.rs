use crate::media::{X264, clip, number, video};
use es_media::{ColorRange, Decoder, Error};
use es_model::studio::Ticks;
use std::path::Path;
use std::time::Instant;

fn decoders(path: &Path) -> Vec<Decoder> {
    let first = Decoder::open(path).unwrap();
    if first.uses_hardware() {
        vec![first, Decoder::open_software(path).unwrap()]
    } else {
        println!("no NVIDIA decoder for this file: software only");
        vec![first]
    }
}

fn scattered(count: usize, end: Ticks) -> impl Iterator<Item = Ticks> {
    let mut x = 0x2545_f491_4f6c_dd1d_u64;
    (0..count).map(move |_| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        Ticks((x % end.0 as u64) as i64)
    })
}

fn assert_exact(path: &Path, source: &[usize]) {
    for decoder in decoders(path) {
        let hardware = decoder.uses_hardware();
        let index = decoder.index().clone();
        assert_eq!(index.len(), source.len());
        let end = index.time(index.len() - 1).unwrap() + Ticks(3000);
        let edges = (40..46).flat_map(|i| {
            let t = index.time(i).unwrap();
            [t, t - Ticks(1)]
        });
        let times = scattered(30, end)
            .chain(edges)
            .chain([Ticks::ZERO, Ticks(-90)]);
        for t in times {
            let want = index.at_or_before(t);
            let frame = decoder.frame_at(t).wait().unwrap();
            assert_eq!(
                (frame.index, number(&frame), Some(frame.time)),
                (want, source[want], index.time(want)),
                "{t} hardware={hardware} {}",
                path.display()
            );
        }
        assert_eq!(decoder.uses_hardware(), hardware, "fell back");
    }
}

#[test]
fn exact_seeks_at_a_constant_rate() {
    let dir = tempfile::tempdir().unwrap();
    let all: Vec<usize> = (0..150).collect();
    for name in ["a.mkv", "a.mp4"] {
        assert_exact(&video(dir.path(), name, "60", 150, X264), &all);
    }
}

#[test]
fn exact_seeks_at_a_variable_rate() {
    let dir = tempfile::tempdir().unwrap();
    let kept: Vec<usize> = (0..240).filter(|n| n % 7 < 3 || n % 120 > 100).collect();
    let select = "lt(mod(n\\,7)\\,3)+gt(mod(n\\,120)\\,100)";
    let path = clip(
        dir.path(),
        "vfr.mkv",
        "60",
        kept.len() as u32,
        X264,
        Some(select),
    );
    assert_exact(&path, &kept);
}

#[test]
fn vp9_goes_through_the_generic_chain() {
    let dir = tempfile::tempdir().unwrap();
    let codec = ["-c:v", "libvpx-vp9", "-g", "30", "-deadline", "realtime"];
    let path = video(dir.path(), "a.webm", "30", 90, &codec);
    assert_exact(&path, &(0..90).collect::<Vec<_>>());
}

#[test]
fn sound_tracks_do_not_stop_the_video() {
    let dir = tempfile::tempdir().unwrap();
    let vp9: &[&str] = &["-c:v", "libvpx-vp9", "-g", "30", "-deadline", "realtime"];
    for (name, codec) in [("a.mkv", X264), ("a.webm", vp9)] {
        let silent = video(dir.path(), &format!("silent-{name}"), "30", 90, codec);
        let path = dir.path().join(name);
        let mut args = vec!["-i", silent.to_str().unwrap()];
        args.extend([
            "-f", "lavfi", "-i", "sine=d=3", "-f", "lavfi", "-i", "sine=d=3",
        ]);
        args.extend(["-map", "0", "-map", "1", "-map", "2", "-c:v", "copy"]);
        crate::media::ffmpeg(&args, &path);
        assert_exact(&path, &(0..90).collect::<Vec<_>>());
    }
}

#[test]
fn a_file_the_hardware_cannot_decode_falls_back_to_software() {
    let dir = tempfile::tempdir().unwrap();
    let codec = [X264, &["-pix_fmt", "yuv444p"]].concat();
    let path = video(dir.path(), "444.mkv", "30", 60, &codec);
    let decoder = Decoder::open(&path).unwrap();
    let frame = decoder.frame_at(Ticks::from_millis(1000)).wait().unwrap();
    assert_eq!(number(&frame), 30);
    assert!(!decoder.uses_hardware());
}

#[test]
fn the_nearest_frame_and_keyframe() {
    let dir = tempfile::tempdir().unwrap();
    let path = video(dir.path(), "a.mp4", "30", 100, X264);
    for decoder in decoders(&path) {
        let index = decoder.index().clone();
        let at = |ms| Ticks::from_millis(ms);
        assert_eq!((index.nearest(at(16)), index.nearest(at(17))), (0, 1));
        assert_eq!(index.nearest(Ticks(1500)), 1);
        assert_eq!((index.nearest(at(-5)), index.nearest(at(60_000))), (0, 99));
        assert_eq!(index.at_or_before(Ticks(2999)), 0);
        for (ms, key) in [(1900, 60), (1400, 30), (100, 0), (9000, 90), (2100, 60)] {
            let frame = decoder.keyframe_near(at(ms)).wait().unwrap();
            assert_eq!((frame.index, number(&frame)), (key, key), "{ms} ms");
        }
        let after = decoder.frame_at(index.time(62).unwrap()).wait().unwrap();
        assert_eq!(number(&after), 62);
    }
}

#[test]
fn steps_and_jumps_after_a_seek_land_on_their_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = video(dir.path(), "a.mkv", "60", 150, X264);
    for decoder in decoders(&path) {
        for i in [50, 51, 52, 52, 60, 69, 3, 4, 149, 148] {
            let t = decoder.index().time(i).unwrap();
            let frame = decoder.frame_at(t).wait().unwrap();
            assert_eq!((frame.index, number(&frame)), (i, i));
        }
    }
}

#[test]
fn a_drag_burst_answers_only_the_last() {
    let dir = tempfile::tempdir().unwrap();
    let path = video(dir.path(), "a.mkv", "60", 150, X264);
    let decoder = Decoder::open(&path).unwrap();
    // The pipeline is still being built, so no request has been taken when the last one is made.
    let burst: Vec<_> = (0..50)
        .map(|i| decoder.frame_at(decoder.index().time(i * 2).unwrap()))
        .collect();
    let mut answers: Vec<_> = burst.into_iter().map(|p| p.wait()).collect();
    assert_eq!(number(&answers.pop().unwrap().unwrap()), 98);
    for answer in answers {
        assert_eq!(answer.unwrap_err(), Error::Superseded);
    }
}

#[test]
fn playback_runs_in_order_to_the_end_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = video(dir.path(), "a.mp4", "30", 75, X264);
    for decoder in decoders(&path) {
        let start = decoder.index().time(20).unwrap();
        decoder.frame_at(start).wait().unwrap();
        decoder.frame_at(Ticks::ZERO).wait().unwrap();
        decoder.frame_at(start).wait().unwrap();
        let playing = decoder.play(start);
        let numbers: Vec<_> = std::iter::from_fn(|| playing.next_blocking())
            .map(|f| number(&f.unwrap()))
            .collect();
        assert_eq!(numbers, (20..75).collect::<Vec<_>>());

        let last = decoder.frame_at(Ticks::from_millis(60_000)).wait().unwrap();
        assert_eq!((last.index, number(&last)), (74, 74));
        let tail: Vec<_> = {
            let playing = decoder.play(Ticks::from_millis(60_000));
            std::iter::from_fn(|| playing.next_blocking())
                .map(|f| number(&f.unwrap()))
                .collect()
        };
        assert_eq!(tail, [74]);
    }
}

#[test]
fn a_later_request_ends_playback() {
    let dir = tempfile::tempdir().unwrap();
    let path = video(dir.path(), "a.mkv", "60", 150, X264);
    let decoder = Decoder::open(&path).unwrap();
    let playing = decoder.play(Ticks::ZERO);
    assert_eq!(number(&playing.next_blocking().unwrap().unwrap()), 0);
    let frame = decoder
        .frame_at(decoder.index().time(100).unwrap())
        .wait()
        .unwrap();
    assert_eq!(number(&frame), 100);
    let left = std::iter::from_fn(|| playing.next_blocking()).count();
    assert!(left <= 8, "{left} frames after the ring was closed");
}

#[test]
fn frames_carry_their_range_and_planes() {
    let dir = tempfile::tempdir().unwrap();
    for (name, range, want, white) in [
        ("tv.mkv", "tv", ColorRange::Limited, 235),
        ("pc.mkv", "pc", ColorRange::Full, 255),
    ] {
        let convert = format!("scale=out_range={range}");
        let path = dir.path().join(name);
        let source = "color=white:s=642x362:r=30";
        let mut args = vec!["-f", "lavfi", "-i", source, "-vf", &convert];
        args.extend(["-frames:v", "5", "-color_range", range]);
        args.extend(X264);
        args.extend(["-pix_fmt", "yuv420p"]);
        crate::media::ffmpeg(&args, &path);
        for decoder in decoders(&path) {
            let f = decoder.frame_at(Ticks::ZERO).wait().unwrap();
            assert_eq!((f.width(), f.height(), f.range), (642, 362, want));
            assert!(f.y_stride() >= 642 && f.uv_stride() >= 642);
            assert!(f.y().len() >= f.y_stride() * 362);
            assert!(f.uv().len() >= f.uv_stride() * 181);
            assert!(f.y()[0].abs_diff(white) <= 2, "{name}: {}", f.y()[0]);
        }
    }
}

#[test]
#[ignore = "prints seek times"]
fn seek_times() {
    let dir = tempfile::tempdir().unwrap();
    for size in ["1920x1080", "3840x2160"] {
        let path = dir.path().join(format!("{size}.mkv"));
        let source = format!("testsrc2=s={size}:r=60:d=20");
        let mut args = vec!["-f", "lavfi", "-i", &source, "-c:v", "libx264"];
        args.extend(["-preset", "veryfast", "-g", "60", "-pix_fmt", "yuv420p"]);
        crate::media::ffmpeg(&args, &path);
        for decoder in decoders(&path) {
            let end = decoder.index().time(decoder.index().len() - 1).unwrap();
            for keyframe in [false, true] {
                let mut ms: Vec<f64> = scattered(100, end)
                    .map(|t| {
                        let start = Instant::now();
                        let pending = if keyframe {
                            decoder.keyframe_near(t)
                        } else {
                            decoder.frame_at(t)
                        };
                        pending.wait().unwrap();
                        start.elapsed().as_secs_f64() * 1e3
                    })
                    .collect();
                ms.sort_by(f64::total_cmp);
                println!(
                    "{size} hardware={} keyframe={keyframe} p50={:.1} p99={:.1} ms",
                    decoder.uses_hardware(),
                    ms[49],
                    ms[98]
                );
            }
        }
    }
}
