use super::media::*;
use es_engine::sound::Error;
use es_model::AudioTrack;
use es_model::studio::*;
use es_studio::Frame;
use std::fs;

fn half(_: i64) -> f32 {
    0.5
}

fn quarter(_: i64) -> f32 {
    0.25
}

fn silence(_: i64) -> f32 {
    0.0
}

fn middle(sound: &[Frame]) -> [f32; 2] {
    sound[sound.len() / 2]
}

#[test]
fn volume_and_mute_belong_to_each_track() {
    let mut p = Project::new();
    p.source(&[sound(half, 3), sound(quarter, 3)]);
    p.clip(0, 0..3000, 100);
    assert_eq!(middle(&p.heard()), [0.75; 2]);
    p.doc.audio.tracks[0].volume = 0.5;
    p.doc.audio.tracks[1].volume = 2.0;
    assert_eq!(middle(&p.heard()), [0.75; 2]);
    p.doc.audio.tracks[0].volume = 0.25;
    assert_eq!(middle(&p.heard()), [0.625; 2]);
    p.doc.audio.tracks[1].mute = true;
    assert_eq!(middle(&p.heard()), [0.125; 2]);
}

#[test]
fn mono_puts_both_sides_in_the_middle_at_their_mean() {
    let mut p = Project::of(Sound {
        channels: 2,
        ..sound(|i| if i < 48_000 { 0.5 } else { 0.0 }, 2)
    });
    p.clip(0, 0..2000, 100);
    let sides = p.heard()[47_500];
    assert_eq!(sides, [0.5, 0.0]);
    p.doc.audio.mono = true;
    assert_eq!(p.heard()[47_500], [0.25; 2]);
}

#[test]
fn noise_reduction_cleans_speech_and_leaves_the_systems_sound() {
    let mut p = Project::of(sound(|i| 0.1 * noise(i), 6));
    p.clip(0, 0..6000, 100);
    let noisy = p.heard();
    p.doc.audio.denoise = true;
    let clean = p.heard();
    assert_eq!(clean.len(), noisy.len());
    assert!(level(&clean[96_000..]) < level(&noisy[96_000..]) / 4.0);
    p.doc.audio.tracks[0].role = Some(AudioTrack::System);
    assert!(p.heard() == noisy);
}

#[test]
fn a_cleaned_track_ends_in_silence_and_not_in_a_burst() {
    for ms in [3, 7, 9] {
        let mut p = Project::of(sound(|i| 0.1 * noise(i), 2));
        p.doc.sources[0].offsets.mic = Ticks::from_millis(-ms);
        p.clip(0, 0..2000, 100);
        p.doc.audio.denoise = true;
        let got = p.heard();
        let loudest = got.iter().fold(0f32, |most, f| most.max(f[0].abs()));
        assert!(got.iter().all(|f| f[0].is_finite()) && loudest < 0.2);
        fs::remove_dir_all(p.work()).unwrap();
        assert!(p.heard() == got, "a second run");
    }
}

#[test]
fn a_clip_has_its_own_volume_for_a_track_and_a_cut_there_is_smooth() {
    let mut p = Project::new();
    p.source(&[sound(half, 4), sound(quarter, 4)]);
    p.clip(0, 0..2000, 100);
    p.clip(0, 2000..4000, 100);
    p.doc.clips[1].sounds = vec![ClipTrack {
        volume: 0.5,
        ..ClipTrack::new(0)
    }];
    let got = p.heard();
    assert_eq!((got[96_000], got[96_120]), ([0.75; 2], [0.625; 2]));
    assert!(got[..96_000].iter().all(|f| *f == [0.75; 2]));
    assert!(got[96_240..].iter().all(|f| *f == [0.5; 2]));
    p.doc.clips[1].sounds[0].removed = true;
    assert!(p.heard()[96_240..].iter().all(|f| *f == [0.25; 2]));
    p.doc.audio.tracks[1].mute = true;
    let got = p.heard();
    assert_eq!((got[48_000], got[144_000]), ([0.5; 2], [0.0; 2]));
}

#[test]
fn sources_with_two_tracks_one_track_and_none_play_one_after_the_other() {
    let mut p = Project::new();
    p.source(&[sound(half, 2), sound(quarter, 2)]);
    p.source(&[sound(quarter, 2)]);
    p.source(&[]);
    for source in [0, 2, 1] {
        p.clip(source, 0..2000, 100);
    }
    let got = p.heard();
    assert_eq!(got.len(), 6 * 48_000);
    let middles = [48_000, 144_000, 240_000].map(|i| got[i][0]);
    assert_eq!(middles, [0.75, 0.0, 0.25]);
}

#[test]
fn a_video_without_any_sound_has_no_file() {
    let mut p = Project::of(sound(half, 2));
    p.source(&[]);
    p.clip(0, 0..2000, 100);
    assert!(p.render().unwrap().is_some());

    let sounding = p.doc.clone();
    p.doc.audio.tracks[0].mute = true;
    assert!(p.render().unwrap().is_none());
    p.doc = sounding.clone();
    p.doc.clips[0].sped_audio = SpedAudio::Mute;
    assert!(p.render().unwrap().is_none());
    p.doc = sounding;
    p.doc.clips.clear();
    p.clip(1, 0..2000, 100);
    assert!(p.render().unwrap().is_none());
    assert_eq!((p.files(".wav").len(), p.files(".f32").len()), (0, 1));
    p.doc.audio.tracks.clear();
    assert!(p.render().unwrap().is_none());
    assert_eq!(p.files("").len(), 1, "only the lock: {:?}", p.files(""));
}

fn with_music(at: fn(i64) -> f32, seconds: i64) -> Project {
    let mut p = Project::of(sound(at, seconds));
    wav(&p.dir.path().join("bed.wav"), &sound(|i| 0.2 * noise(i), 3));
    p.doc.audio.music = Some(Music::new("bed.wav".into()));
    p.clip(0, 0..seconds * 1000, 100);
    p
}

#[test]
fn music_loops_to_the_end_gives_way_to_speech_and_fades_out() {
    let speech = |i: i64| if i < 4 * 48_000 { 0.0 } else { voice(i) };
    let mut p = with_music(speech, 12);
    let ducked = p.heard();
    assert_eq!(ducked.len(), 12 * 48_000);
    assert!(p.heard() == ducked, "a second run");
    let bed = |got: &[Frame], seconds: std::ops::Range<usize>| {
        let range = seconds.start * 48_000..seconds.end * 48_000;
        let only: Vec<Frame> = range
            .clone()
            .zip(&got[range])
            .map(|(i, f)| [f[0] - speech(i as i64), 0.0])
            .collect();
        level(&only)
    };
    let alone = bed(&ducked, 1..4);
    assert!((alone / level_of_bed() - 1.0).abs() < 0.03, "{alone}");
    let under = bed(&ducked, 5..9);
    assert!(under < alone * 0.7, "{under} under {alone}");

    if let Some(music) = &mut p.doc.audio.music {
        music.ducking.enabled = false;
    }
    let steady = p.heard();
    assert!((bed(&steady, 5..9) / alone - 1.0).abs() < 0.03);
    assert!((bed(&steady, 10..11) / alone) > 0.6);
    assert!((bed(&steady, 11..12) / alone) < 0.4);
    assert!(
        steady[575_990..]
            .iter()
            .all(|f| f[0].abs() < 1e-3 + speech(576_000).abs())
    );
}

fn level_of_bed() -> f64 {
    let bed: Vec<Frame> = (0..48_000).map(|i| [0.06 * noise(i); 2]).collect();
    level(&bed)
}

#[test]
fn music_plays_alone_under_a_silent_video() {
    let mut p = with_music(silence, 5);
    p.doc.audio.tracks[0].mute = true;
    let got = p.heard();
    assert_eq!(got.len(), 5 * 48_000);
    assert!(level(&got[..96_000]) > 0.02);
    if let Some(music) = &mut p.doc.audio.music {
        music.volume = 0.0;
    }
    assert!(p.render().unwrap().is_none());
}

#[test]
fn music_without_a_sample_is_refused() {
    let mut p = with_music(half, 2);
    let args = ["-f", "lavfi", "-i", "anullsrc=d=0.000001"];
    ffmpeg(&args, &p.dir.path().join("empty.wav"));
    p.doc.audio.music = Some(Music::new("empty.wav".into()));
    assert!(matches!(p.render(), Err(Error::NoSound(path)) if path.ends_with("empty.wav")));
    p.doc.audio.music = Some(Music::new("gone.wav".into()));
    assert!(matches!(p.render(), Err(Error::Missing(path)) if path.ends_with("gone.wav")));
}
