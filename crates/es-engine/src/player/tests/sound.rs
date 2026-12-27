use super::support::*;
use crate::player::Seek;
use crate::player::sound::{MakeSink, make};
use es_model::studio::*;
use gstreamer as gst;
use gstreamer::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;
const UNIT: f32 = (1 << 24) as f32;

fn counting_wav(dir: &Path, name: &str, seconds: u32) -> PathBuf {
    let samples = seconds * RATE;
    let mut wav = Vec::with_capacity(samples as usize * 8 + 44);
    let bytes = samples * 8;
    wav.extend(b"RIFF");
    wav.extend((bytes + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    for half in [3u16, 2] {
        wav.extend(half.to_le_bytes());
    }
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 8).to_le_bytes());
    for half in [8u16, 32] {
        wav.extend(half.to_le_bytes());
    }
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    for n in 0..samples {
        let value = (n as f32 / UNIT).to_le_bytes();
        wav.extend(value.into_iter().chain(value));
    }
    let path = dir.join(name);
    std::fs::write(&path, wav).unwrap();
    path
}

type Heard = Arc<Mutex<Vec<(Instant, f64)>>>;

fn listening(heard: &Heard) -> MakeSink {
    let heard = heard.clone();
    Arc::new(move || {
        let sink = make("fakesink")?;
        sink.set_property("sync", true);
        sink.set_property("signal-handoffs", true);
        let heard = heard.clone();
        sink.connect("handoff", false, move |values| {
            let at = Instant::now();
            let buffer = values[1].get::<gst::Buffer>().unwrap();
            let map = buffer.map_readable().unwrap();
            let first = f32::from_le_bytes(map[..4].try_into().unwrap());
            let second = f64::from(first * UNIT) / f64::from(RATE);
            heard.lock().unwrap().push((at, second));
            None
        });
        Ok(sink)
    })
}

fn one_long_clip(dir: &Path, seconds: i64) -> EditDocument {
    let frames = seconds * 60;
    clip(dir, "a.mkv", 60, frames as u32);
    let mut doc = document(FrameRate::FPS_60);
    let a = source(&mut doc, "a.mkv", 60, frames);
    cut(&mut doc, a, 0, seconds * 1000, 100);
    doc
}

fn sound_past(rig: &Rig, heard: &Heard, rate: f64) -> Vec<f64> {
    let heard = heard.lock().unwrap();
    rig.seen()
        .iter()
        .filter_map(|s| {
            let after = heard.partition_point(|h| h.0 <= s.at);
            let (at, second) = *heard.get(after.checked_sub(1)?)?;
            let since = (s.at - at).as_secs_f64();
            let start = s.shown.frame as f64 / 60.0;
            (since < 0.1).then_some((second + since * rate - start) * 1000.0)
        })
        .collect()
}

fn keeps_to_the_sound(seconds: i64, rate: u32) {
    let dir = tempfile::tempdir().unwrap();
    let doc = one_long_clip(dir.path(), seconds);
    let wav = counting_wav(dir.path(), "sound.wav", seconds as u32);
    let heard = Heard::default();
    let rig = Rig::with_sink(dir.path(), listening(&heard));
    rig.set(&doc);
    rig.player.set_sound(Some(wav));
    rig.player.set_rate(rate);
    rig.settled(0);
    heard.lock().unwrap().clear();
    rig.player.play();
    rig.until("playing", |state, _| state.playing);
    std::thread::sleep(Duration::from_secs_f64(seconds as f64 / f64::from(rate)));
    rig.until("at the end", |state, _| !state.playing);

    let past = sound_past(&rig, &heard, f64::from(rate));
    let (least, most) = past
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), &d| (a.min(d), b.max(d)));
    let shown = rig.seen().len();
    eprintln!(
        "{seconds} s at {rate}x: {shown} frames shown, the sound {least:.1} to {most:.1} ms past the start of the frame shown"
    );
    let frame = 1000.0 / 60.0 * f64::from(rate);
    let expected = seconds * 60 / i64::from(rate);
    assert!(
        past.len() as i64 > expected * 9 / 10,
        "{} compared",
        past.len()
    );
    // Keeping the pitch moves sound by up to the 30 ms pieces it is cut in.
    let pieces = f64::from(rate - 1) * 30.0;
    let together = |d: &&f64| (-1.0 - pieces..frame + pieces).contains(*d);
    let together = past.iter().filter(together).count();
    assert!(
        together * 100 >= past.len() * 95,
        "{together} of {} within a frame",
        past.len()
    );
}

#[test]
fn frames_keep_to_the_sound() {
    if gpu("the sound as the clock").is_some() {
        keeps_to_the_sound(4, 1);
    }
}

#[test]
fn frames_keep_to_the_sound_at_twice_the_speed() {
    if gpu("the sound as the clock at 2x").is_some() {
        keeps_to_the_sound(6, 2);
    }
}

#[test]
#[ignore = "plays for a minute"]
fn frames_keep_to_the_sound_for_a_minute() {
    if gpu("a minute of sound").is_some() {
        keeps_to_the_sound(60, 1);
    }
}

#[test]
fn a_seek_and_a_new_sound_while_playing_stay_together() {
    if gpu("a new sound while playing").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let doc = one_long_clip(dir.path(), 8);
    let heard = Heard::default();
    let rig = Rig::with_sink(dir.path(), listening(&heard));
    rig.set(&doc);
    rig.player
        .set_sound(Some(counting_wav(dir.path(), "one.wav", 8)));
    rig.player.play();
    let past = |frame: i64| {
        rig.until("further", |state, shown| {
            state.playing && shown.is_some_and(|s| s.frame > frame)
        });
    };
    past(30);
    rig.player.seek(200, Seek::Exact);
    past(230);
    rig.player
        .set_sound(Some(counting_wav(dir.path(), "two.wav", 5)));
    past(270);
    rig.player.seek(120, Seek::Exact);
    rig.until("back", |_, shown| shown.is_some_and(|s| s.frame < 130));
    past(160);

    let heard_now = heard.lock().unwrap().last().unwrap().1;
    assert!((2.0..3.5).contains(&heard_now), "heard {heard_now}");
    let recent = sound_past(&rig, &heard, 1.0);
    for past in &recent[recent.len() - 20..] {
        assert!((-17.0..34.0).contains(past), "{past} ms");
    }

    rig.player.seek(280, Seek::Exact);
    let state = rig.until("past the end of the sound", |state, _| state.frame > 330);
    assert!(state.playing && state.error.is_none());
}

#[test]
fn the_rendered_sound_of_a_timeline_is_the_clock() {
    if gpu("a rendered sound").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut doc = one_long_clip(dir.path(), 2);
    let video = dir.path().join("a.mkv");
    let beep = "sine=frequency=440:duration=2";
    ffmpeg(
        &[
            "-i",
            &video.to_string_lossy(),
            "-f",
            "lavfi",
            "-i",
            beep,
            "-c:v",
            "copy",
        ],
        &dir.path().join("b.mkv"),
    );
    doc.sources[0].path = "b.mkv".into();
    let track = SoundTrack::new(doc.sources[0].id, 0, None);
    doc.audio.tracks.push(track);
    let never = std::sync::atomic::AtomicBool::new(false);
    let work = dir.path().join("cache");
    let wav = crate::sound::render(&doc, dir.path(), &work, &mut |_| {}, &never).unwrap();
    assert!(wav.is_some(), "the clip has sound");

    let buffers = Heard::default();
    let rig = Rig::with_sink(dir.path(), listening(&buffers));
    rig.set(&doc);
    rig.player.set_sound(wav);
    rig.player.play();
    rig.until("playing", |state, _| state.playing && state.frame > 10);
    let end = rig.until("at the end", |state, _| !state.playing);
    assert_eq!((end.frame, end.error), (119, None));
    let buffers = buffers.lock().unwrap();
    let played = buffers[buffers.len() - 1].0 - buffers[0].0;
    assert!(played > Duration::from_millis(1800), "heard for {played:?}");
}
