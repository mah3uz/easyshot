use crate::media::{X264, clip, ffmpeg, number, trimmed, video};
use es_media::{ColorRange, Error, probe};
use es_model::studio::{FrameRate, Ticks};

#[test]
fn an_odd_rate_without_sound() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.mp4", "a.mkv"] {
        let path = video(dir.path(), name, "30000/1001", 60, X264);
        let info = probe(&path).unwrap();
        assert_eq!(info.fps, FrameRate::new(30_000, 1001).unwrap(), "{name}");
        assert!(!info.variable_rate, "{name}");
        assert_eq!((info.width, info.height, info.rotation), (640, 360, 0));
        assert!(info.audio.is_empty());
        assert_eq!(info.range, ColorRange::Limited);
        assert!((info.duration - Ticks(60 * 3003)).0.abs() <= 90, "{name}");
    }
}

#[test]
fn a_variable_rate_is_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let path = clip(
        dir.path(),
        "vfr.mkv",
        "60",
        60,
        X264,
        Some("lt(mod(n\\,7)\\,3)"),
    );
    assert!(probe(&path).unwrap().variable_rate);
}

#[test]
fn rotation_two_sound_tracks_and_full_range() {
    let dir = tempfile::tempdir().unwrap();
    let plain = video(dir.path(), "a.mp4", "30", 30, X264);
    let turned = dir.path().join("turned.mp4");
    ffmpeg(
        &[
            "-display_rotation",
            "90",
            "-i",
            plain.to_str().unwrap(),
            "-c",
            "copy",
        ],
        &turned,
    );
    assert_eq!(probe(&turned).unwrap().rotation, 270);

    let two = dir.path().join("two.mkv");
    let mut args = vec!["-f", "lavfi", "-i", "testsrc2=s=64x64:r=30:d=1"];
    args.extend(["-f", "lavfi", "-i", "sine=d=1:r=48000"]);
    args.extend(["-f", "lavfi", "-i", "sine=d=1:r=44100"]);
    args.extend(["-map", "0", "-map", "1", "-map", "2", "-c:a", "aac"]);
    args.extend(["-ac:a:1", "2", "-color_range", "pc"]);
    args.extend(X264);
    ffmpeg(&args, &two);
    let info = probe(&two).unwrap();
    let tracks: Vec<_> = info
        .audio
        .iter()
        .map(|a| (a.codec.as_str(), a.channels, a.sample_rate))
        .collect();
    assert_eq!(tracks, [("aac", 1, 48_000), ("aac", 2, 44_100)]);
    assert_eq!(info.range, ColorRange::Full);
}

#[test]
fn files_that_cannot_be_edited_give_typed_errors() {
    let dir = tempfile::tempdir().unwrap();
    let noise = dir.path().join("noise.mp4");
    std::fs::write(&noise, [7u8; 4096]).unwrap();
    assert!(matches!(probe(&noise), Err(Error::Damaged(_))));
    let sound = dir.path().join("sound.m4a");
    ffmpeg(&["-f", "lavfi", "-i", "sine=d=1"], &sound);
    assert_eq!(probe(&sound), Err(Error::NoVideo));
    let missing = dir.path().join("missing.mkv");
    assert_eq!(probe(&missing), Err(Error::NotFound(missing.clone())));
    assert!(es_media::Decoder::open(&noise).is_err());
}

#[test]
fn a_trimmed_file_is_as_long_as_what_it_shows() {
    let dir = tempfile::tempdir().unwrap();
    let path = trimmed(dir.path(), &[]);
    assert_eq!(probe(&path).unwrap().duration, Ticks::from_millis(3300));
    let decoder = es_media::Decoder::open(&path).unwrap();
    let index = decoder.index();
    assert_eq!((index.len(), index.time(0)), (99, Some(Ticks::ZERO)));
    assert_eq!(number(&decoder.frame_at(Ticks::ZERO).wait().unwrap()), 21);
    let both_ends = trimmed(dir.path(), &["-t", "2"]);
    assert_eq!(probe(&both_ends).unwrap().duration, Ticks(64 * 3000));
}
