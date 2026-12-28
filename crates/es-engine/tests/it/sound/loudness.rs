use super::media::*;
use es_engine::sound::Error;
use es_model::studio::*;
use es_studio::Frame;
use std::f64::consts::TAU;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

fn measure(wav: &Path) -> (f64, f64) {
    let out = Command::new("ffmpeg")
        .args(["-nostdin", "-nostats", "-i"])
        .arg(wav)
        .args(["-af", "ebur128=peak=true:framelog=quiet", "-f", "null", "-"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    let text = text.split("Summary:").last().unwrap();
    let value = |key: &str| {
        let line = text.lines().find_map(|l| l.trim().strip_prefix(key));
        line.unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    (value("I:"), value("Peak:"))
}

fn levelled(p: &mut Project, target: f64) -> PathBuf {
    p.doc.audio.loudness = Loudness {
        enabled: true,
        target_lufs: target,
    };
    p.render().unwrap().unwrap()
}

fn quiet(i: i64) -> f32 {
    0.02 * noise(i)
}

fn loud(i: i64) -> f32 {
    0.9 * (TAU * 1000.0 * i as f64 / SR).sin() as f32
}

fn spiky(i: i64) -> f32 {
    match i % 12_000 < 48 {
        true => noise(i),
        false => 0.02 * noise(i),
    }
}

#[test]
fn quiet_and_loud_sound_land_on_the_target() {
    for at in [quiet, loud as fn(i64) -> f32] {
        let mut p = Project::of(sound(at, 6));
        p.clip(0, 0..6000, 100);
        for target in [-16.0, -24.0] {
            let (got, _) = measure(&levelled(&mut p, target));
            assert!((got - target).abs() <= 0.5, "{got} for {target}");
        }
    }
}

#[test]
fn spikes_stay_under_the_ceiling_and_nothing_moves() {
    let at = |i: i64| match (96_000..96_048).contains(&i) {
        true => 0.99,
        false => spiky(i),
    };
    let mut p = Project::of(sound(at, 6));
    p.clip(0, 0..5990, 100);
    let plain = p.heard();
    let wav = levelled(&mut p, -14.0);
    let (got, peak) = measure(&wav);
    assert!(peak <= -1.0, "{peak} dBFS at {got}");
    assert!(peak + 14.0 > 0.0 && got > -20.0, "{peak} {got}");
    let louder = frames(&wav);
    assert_eq!(louder.len(), plain.len());

    let mut p = Project::of(sound(clicks, 6));
    p.clip(0, 0..6000, 100);
    let plain = p.heard();
    let louder = frames(&levelled(&mut p, -16.0));
    assert_eq!(louder.len(), plain.len());
    let start = |sound: &[Frame]| {
        let loudest = sound.iter().fold(0f32, |most, f| most.max(f[0].abs()));
        sound.iter().position(|f| f[0].abs() > loudest / 2.0)
    };
    assert_eq!(start(&louder), start(&plain));
}

#[test]
fn silence_and_a_blink_of_sound_stay_as_they_are() {
    for (at, to) in [((|_| 0.0) as fn(i64) -> f32, 2000), (quiet, 200)] {
        let mut p = Project::of(sound(at, 2));
        p.clip(0, 0..to, 100);
        let mix = p.render().unwrap().unwrap();
        assert_eq!(levelled(&mut p, -16.0), mix);
        assert_eq!(p.files(".part"), [""; 0]);
    }
}

#[test]
fn a_nearly_empty_microphone_gets_30_db_and_no_more() {
    let mut p = Project::of(sound(|i| 0.0005 * noise(i), 4));
    p.clip(0, 0..4000, 100);
    let plain = level(&p.heard());
    let gain = 20.0 * (level(&frames(&levelled(&mut p, -16.0))) / plain).log10();
    assert!((gain - 30.0).abs() < 0.1, "{gain} dB");
}

#[test]
fn the_mix_is_kept_for_a_new_target_and_off_is_as_before() {
    let mut p = Project::of(sound(voice, 4));
    p.clip(0, 0..4000, 100);
    let mix = p.render().unwrap().unwrap();
    let (before, bytes) = (fs::metadata(&mix).unwrap(), fs::read(&mix).unwrap());

    let first = levelled(&mut p, -16.0);
    let second = levelled(&mut p, -20.0);
    assert_ne!(first, second);
    assert_eq!(fs::metadata(&mix).unwrap().ino(), before.ino());
    assert_eq!(p.files(".wav").len(), 2, "the old target is gone");
    let made = fs::metadata(&second).unwrap().ino();
    assert_eq!(levelled(&mut p, -20.0), second);
    assert_eq!(fs::metadata(&second).unwrap().ino(), made);

    p.doc.audio.loudness.enabled = false;
    assert_eq!(p.render().unwrap(), Some(mix.clone()));
    assert_eq!(fs::read(&mix).unwrap(), bytes);
    assert_eq!(p.files(".wav").len(), 1);
}

#[test]
fn cancel_while_measuring_leaves_no_partial_file() {
    let mut p = Project::of(sound(voice, 60));
    p.clip(0, 0..60_000, 100);
    p.render().unwrap();
    p.doc.audio.loudness.enabled = true;
    for from in [0.0, 0.34] {
        let cancel = AtomicBool::new(false);
        let ended = p.render_with(
            &mut |done| cancel.store(done > from, Ordering::Relaxed),
            &cancel,
        );
        assert!(matches!(ended, Err(Error::Cancelled)), "{ended:?}");
        assert_eq!(p.files(".part"), [""; 0]);
        assert_eq!(p.files(".wav").len(), 1);
    }
    let mut seen = vec![];
    p.render_with(&mut |done| seen.push(done), &AtomicBool::new(false))
        .unwrap();
    assert!(seen.is_sorted() && seen.last() == Some(&1.0), "{seen:?}");
}
