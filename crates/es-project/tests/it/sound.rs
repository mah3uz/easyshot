use crate::transcribe::Project;
use es_model::studio::Ticks;
use es_project::{Cancel, Error, HeardTrack, hear, heard_tracks, open, sound_levels};
use std::fs;
use std::ops::ControlFlow;
use std::process::Command;

const RATE: usize = 16_000;

fn ffmpeg(project: &Project, args: &[&str]) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y"])
        .args(args)
        .arg(project.dir().join("screen.mkv"))
        .status()
        .unwrap();
    assert!(status.success());
}

fn heard(project: &Project) -> Vec<f32> {
    let kept = project.recording.root.join("kept");
    let script = format!(
        r#"read -r request; sound=${{request#*'"sound":"'}}; cp "${{sound%%'"'*}}" {}
        echo '{{"reply":"done","transcript":{{"language":"en","segments":[]}}}}'"#,
        kept.display()
    );
    let source = "src_1".parse().unwrap();
    let options = project.options(&script);
    let cancel = Cancel::default();
    hear(project.dir(), source, &options, &cancel, &mut |_| {}).unwrap();
    let bytes = fs::read(kept).unwrap();
    let samples = bytes.as_chunks().0.iter();
    samples.map(|b| f32::from_ne_bytes(*b)).collect()
}

fn loud(samples: &[f32], from: f64, to: f64) -> bool {
    let at = |t: f64| (t * RATE as f64) as usize;
    let part = &samples[at(from)..at(to)];
    let power: f32 = part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32;
    power.sqrt() > 0.02
}

const PICTURE: [&str; 4] = ["-f", "lavfi", "-i", "testsrc2=s=160x90:r=30:d=2"];
const CODECS: [&str; 6] = ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "flac"];

fn two_tracks(project: &Project) {
    let args = [
        "-f",
        "lavfi",
        "-i",
        "sine=440:r=48000:d=2,volume='if(lt(t,1),1,0)':eval=frame",
        "-f",
        "lavfi",
        "-i",
        "sine=880:r=44100:d=2,volume='if(lt(t,1),0,1)':eval=frame",
        "-map",
        "0",
        "-map",
        "1",
        "-map",
        "2",
    ];
    ffmpeg(project, &[&PICTURE[..], &args, &CODECS].concat());
}

#[test]
fn the_microphone_is_heard_alone_when_it_is_known_and_all_tracks_when_not() {
    let project = Project::unsaved(2);
    two_tracks(&project);
    let microphone = heard(&project);
    assert!(microphone.len().abs_diff(2 * RATE) <= RATE / 20);
    assert!(!loud(&microphone, 0.1, 0.9) && loud(&microphone, 1.1, 1.9));

    let capture = project.recording.text("capture.json");
    let unknown = capture.replace(r#""audio_tracks": ["system", "mic"],"#, "");
    assert_ne!(unknown, capture);
    project.recording.put("capture.json", &unknown);
    let mixed = heard(&project);
    assert!(loud(&mixed, 0.1, 0.9) && loud(&mixed, 1.1, 1.9));
}

#[test]
fn sound_keeps_its_place_beside_the_picture() {
    let project = Project::unsaved(1);
    let tone = "sine=880:r=48000:d=1";
    let late_sound = ["-itsoffset", "0.7", "-f", "lavfi", "-i", tone];
    ffmpeg(&project, &[&PICTURE[..], &late_sound, &CODECS].concat());
    let samples = heard(&project);
    assert!(!loud(&samples, 0.0, 0.65) && loud(&samples, 0.75, 1.6));

    let tone = "sine=880:r=48000:d=3,volume='if(lt(t,1),1,0)':eval=frame";
    let late_picture = ["-f", "lavfi", "-i", tone, "-itsoffset", "0.7"];
    let maps = ["-map", "1", "-map", "0"];
    ffmpeg(
        &project,
        &[&late_picture[..], &PICTURE, &maps, &CODECS].concat(),
    );
    let samples = heard(&project);
    assert!(samples.len() <= 2 * RATE + RATE / 20);
    assert!(loud(&samples, 0.05, 0.25) && !loud(&samples, 0.35, 1.9));
}

#[test]
fn a_gap_in_the_sound_does_not_pull_later_words_forward() {
    let project = Project::unsaved(1);
    let tone = "sine=880:r=48000:d=2,aselect='lt(t,0.5)+gt(t,1.4)'";
    let sound = ["-f", "lavfi", "-i", tone];
    ffmpeg(&project, &[&PICTURE[..], &sound, &CODECS].concat());
    let samples = heard(&project);
    assert!(loud(&samples, 0.1, 0.4));
    assert!(!loud(&samples, 0.6, 1.3) && loud(&samples, 1.5, 1.9));
}

#[test]
fn levels_are_read_of_the_heard_tracks_and_reading_can_be_stopped() {
    let project = Project::unsaved(2);
    two_tracks(&project);
    let document = open(project.dir()).unwrap().editor.document().clone();
    let (tracks, without) = heard_tracks(&document);
    assert_eq!((tracks.len(), without.len()), (2, 0));
    let mut muted = document;
    muted.audio.tracks.iter_mut().for_each(|t| t.mute = true);
    let source = muted.sources[0].id;
    assert_eq!(heard_tracks(&muted), (vec![], vec![source]));

    let mut asked = 0;
    let stopped = sound_levels(project.dir(), &tracks, &mut |_| {
        asked += 1;
        ControlFlow::Break(())
    });
    assert!(matches!(stopped, Err(Error::Cancelled)), "{stopped:?}");
    assert_eq!(asked, 1);

    let mut done = Vec::new();
    let levels = sound_levels(project.dir(), &tracks, &mut |part| {
        done.push(part);
        ControlFlow::Continue(())
    });
    assert!(done.is_sorted() && done[0] == 0. && done.iter().all(|d| *d <= 1.));
    let levels = levels.unwrap();
    let loud = |track: usize, second: f64| {
        let at = second / levels[track].bucket.to_seconds();
        levels[track].peaks[at as usize] > 1000
    };
    let system = tracks.iter().position(|t| t.index == 0).unwrap();
    assert!(loud(system, 0.5) && !loud(system, 1.5));
    assert!(!loud(1 - system, 0.5) && loud(1 - system, 1.5));

    let gone = HeardTrack {
        path: "gone.mkv".into(),
        length: Ticks::ZERO,
        ..tracks[0].clone()
    };
    let gone = sound_levels(project.dir(), &[gone], &mut |_| ControlFlow::Continue(()));
    assert!(matches!(gone, Err(Error::MovieMissing(_))), "{gone:?}");
}
