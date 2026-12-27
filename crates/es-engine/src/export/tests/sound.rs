use super::support::*;
use es_model::studio::*;

fn beeps(rig: &mut Rig, name: &str, seconds: u32, beeps: &[u32]) -> SourceId {
    let on = |t: &str| {
        let each: Vec<String> = beeps
            .iter()
            .map(|b| format!("between({t}\\,{b}\\,{b}.099)"))
            .collect();
        each.join("+")
    };
    let picture = format!("color=black:s=640x360:r=60:d={seconds}");
    let flash = format!("drawbox=color=white:t=fill:enable='{}'", on("t"));
    let tone = format!(
        "aevalsrc='0.5*sin(2*PI*1000*t)*({})':s=48000:d={seconds}",
        on("t")
    );
    let args = [
        "-f",
        "lavfi",
        "-i",
        &picture,
        "-f",
        "lavfi",
        "-i",
        &tone,
        "-vf",
        &flash,
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "pcm_s16le",
    ];
    ffmpeg(&args, &rig.dir.path().join(name));
    let id = source(&mut rig.doc, name, 60, i64::from(seconds) * 60);
    rig.doc.audio.tracks.push(SoundTrack::new(id, 0, None));
    id
}

fn starts(on: impl Iterator<Item = bool>, rate: f64, gap: usize) -> Vec<f64> {
    let mut last = None;
    let mut starts = Vec::new();
    for (i, _) in on.enumerate().filter(|(_, on)| *on) {
        if last.is_none_or(|last| i - last > gap) {
            starts.push(i as f64 / rate);
        }
        last = Some(i);
    }
    starts
}

fn seen_and_heard(path: &std::path::Path, fps: f64) -> (Vec<f64>, Vec<f64>) {
    let pictures = pictures(path);
    let white = pictures.iter().map(|p| p[640 * 180 + 320] > 128);
    let sound = heard(path);
    let loud = sound.iter().map(|s| s.abs() > 0.15);
    (starts(white, fps, 3), starts(loud, 48_000.0, 4800))
}

fn assert_together(path: &std::path::Path, fps: f64, want: &[f64]) {
    let (seen, heard) = seen_and_heard(path, fps);
    assert_eq!((seen.len(), heard.len()), (want.len(), want.len()));
    for ((seen, heard), want) in seen.iter().zip(&heard).zip(want) {
        let off = (seen - heard).abs();
        assert!(off < 1.0 / fps, "seen at {seen}, heard at {heard}");
        assert!(
            (seen - want).abs() < 1.0 / fps,
            "seen at {seen}, not {want}"
        );
    }
}

#[test]
fn sound_and_picture_stay_together_for_twenty_seconds() {
    let Some(()) = gpu("sound_and_picture_stay_together_for_twenty_seconds") else {
        return;
    };
    let mut rig = Rig::new(FrameRate::FPS_30);
    let a = beeps(&mut rig, "a.mkv", 25, &[0, 1, 12, 24]);
    rig.cut(a, 0, 11_500, 100);
    rig.cut(a, 11_500, 12_500, 100);
    rig.cut(a, 17_500, 25_000, 100);
    let done = rig.export("video.mp4").unwrap();
    assert_together(&done.path, 30.0, &[0.0, 1.0, 12.0, 19.0]);
    let said = probe(&done.path, &["-show_entries", "stream=codec_name,duration"]);
    let sound = said.lines().find(|l| l.contains("aac")).unwrap();
    let length: f64 = sound.split_once("duration=").unwrap().1.parse().unwrap();
    assert!((length - 20.0).abs() < 0.03, "{length}");
}

#[test]
fn a_range_takes_its_own_part_of_the_sound() {
    let Some(()) = gpu("a_range_takes_its_own_part_of_the_sound") else {
        return;
    };
    let mut rig = Rig::new(FrameRate::new(30_000, 1001).unwrap());
    let a = beeps(&mut rig, "a.mkv", 8, &[1, 3, 6]);
    rig.cut(a, 0, 4000, 100);
    rig.cut(a, 4000, 8000, 200);
    rig.range(at(a, 2500), at(a, 7000));
    let done = rig.export("video.mp4").unwrap();
    assert_together(&done.path, 30_000.0 / 1001.0, &[0.5, 2.5]);
}
