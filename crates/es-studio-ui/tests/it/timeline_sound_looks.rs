use crate::recording::Recording;
use crate::studio::{Studio, gpu};
use crate::timeline::{ids, on_clip};
use crate::timeline_looks::{MODES, add_second_source, cut_up, keys, recording};
use crate::timeline_sounds::{free, on_sound, tied};
use crate::timeline_zooms::zoom_over;
use es_model::studio::{ClipId, Ticks};
use es_studio::ops::{ClipSoundSet, Op, Ref, SoundAdd, SoundFree, SoundMove, SoundSet};
use es_studio_ui::Item;
use gpui::{point, px};
use std::process::Command;

fn seconds(s: f64) -> Ticks {
    Ticks::from_seconds(s).unwrap()
}

fn add_file(recording: &Recording, name: &str, length: f64, at: f64) -> Op {
    let wave = format!("sine=f=220:d={length},volume='0.2+0.8*abs(sin(t*2))':eval=frame");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i", &wave])
        .arg(recording.dir.join(name))
        .status()
        .unwrap();
    assert!(status.success());
    SoundAdd {
        path: name.into(),
        duration: seconds(length),
        at: seconds(at),
        start: None,
        end: None,
        r#as: None,
    }
    .into()
}

fn freed(clip: ClipId, audio_index: u32, at: f64) -> [Op; 2] {
    let name = format!("{clip}-{audio_index}-moved");
    let free = SoundFree {
        clip: clip.into(),
        audio_index,
        r#as: Some(name.clone()),
    };
    let to = SoundMove {
        id: Ref::Name(name),
        at: seconds(at),
    };
    [free.into(), to.into()]
}

fn own(clip: ClipId, audio_index: u32) -> ClipSoundSet {
    ClipSoundSet {
        clip: clip.into(),
        audio_index,
        volume: None,
        mute: None,
        removed: None,
    }
}

fn away(studio: &mut Studio) {
    studio.move_to(point(px(700.), px(300.)), false);
    studio.wait_for_lanes();
}

#[test]
#[ignore = "makes pictures to look at"]
fn timeline_sounds() {
    if gpu("timeline_sounds").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = Studio::start(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        cut_up(&mut studio);
        studio.wait_for_lanes();
        let shot = |studio: &mut Studio, title: &str| {
            studio.app.screenshot(&format!("{title}-{name}"));
        };
        let sound = tied(&mut studio, 0);
        let at = on_sound(&mut studio, sound, 200);
        studio.click(at, keys(false));
        away(&mut studio);
        shot(&mut studio, "1-tied-selected");
        let clip = on_clip(&mut studio, 200);
        studio.click(clip, keys(false));
        away(&mut studio);
        shot(&mut studio, "2-clip-selected-with-its-sounds");

        let clips = ids(&mut studio);
        studio.apply(freed(clips[1], 0, 14.));
        let piece = free(&mut studio, 0);
        let at = on_sound(&mut studio, piece, 480);
        studio.click(at, keys(false));
        away(&mut studio);
        shot(&mut studio, "3-free-selected-and-two-rows");

        studio.press(at);
        studio.move_to(at + point(px(-90.), px(0.)), true);
        studio.wait_for_lanes();
        shot(&mut studio, "4-moving");
        studio.key("escape");
        studio.release(at);
        let edge = on_sound(&mut studio, piece, 420) + point(px(3.), px(0.));
        studio.press(edge);
        studio.move_to(edge + point(px(60.), px(0.)), true);
        studio.wait_for_lanes();
        shot(&mut studio, "5-trimming");
        studio.key("escape");
        studio.release(edge);

        let removed = ClipSoundSet {
            removed: Some(true),
            ..own(clips[0], 1)
        };
        let quiet = ClipSoundSet {
            volume: Some(0.15),
            ..own(clips[0], 0)
        };
        let muted = ClipSoundSet {
            mute: Some(true),
            ..own(clips[4], 0)
        };
        studio.apply([removed.into(), quiet.into(), muted.into()]);
        studio.apply(freed(clips[4], 1, 41.));
        let mute = SoundSet {
            mute: Some(true),
            ..SoundSet::new(match piece {
                Item::FreeSound(id) => id,
                other => panic!("{other:?}"),
            })
        };
        studio.apply([mute.into()]);
        studio.click(point(px(1400.), px(890.)), keys(false));
        away(&mut studio);
        shot(&mut studio, "6-removed-muted-quiet-and-past-the-end");
        let clip = on_clip(&mut studio, 200);
        studio.right_click(clip);
        shot(&mut studio, "7-menu-of-a-clip-with-restore");
        studio.key("escape");
        let at = on_sound(&mut studio, piece, 480);
        studio.right_click(at);
        studio.key("down");
        shot(&mut studio, "8-menu-of-a-sound");
        studio.key("escape");
        studio.key("tab");
        studio.key("shift-tab");
        studio.wait_for_lanes();
        shot(&mut studio, "9-keyboard-focus");
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn small_timeline_sounds() {
    if gpu("small_timeline_sounds").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = Studio::start(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        cut_up(&mut studio);
        let clips = ids(&mut studio);
        studio.apply(freed(clips[1], 0, 14.));
        studio.wait_for_lanes();
        let piece = free(&mut studio, 0);
        let at = on_sound(&mut studio, piece, 480);
        studio.click(at, keys(false));
        away(&mut studio);
        studio.app.screenshot(&format!("10-smallest-{name}"));
        studio.apply([zoom_over(60..150)]);
        away(&mut studio);
        studio
            .app
            .screenshot(&format!("11-smallest-with-zooms-{name}"));
        studio.end();

        let recording = self::recording();
        let mut studio = Studio::start(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        cut_up(&mut studio);
        add_second_source(&recording, &mut studio);
        let clips = ids(&mut studio);
        studio.apply(freed(clips[0], 0, 3.));
        let files = [
            add_file(&recording, "Door bell.wav", 3., 2.),
            add_file(&recording, "Applause at the end of the talk.wav", 9., 20.),
            add_file(&recording, "Rain.wav", 12., 24.),
        ];
        studio.apply(files);
        let lower = studio.timeline(|t, _| t.place(0)) + point(px(0.), px(-140.));
        let edge = studio.timeline(|t, _| t.place(0)) - point(px(0.), px(78.));
        studio.press(edge);
        studio.move_to(lower, true);
        studio.release(lower);
        away(&mut studio);
        studio
            .app
            .screenshot(&format!("12-sound-files-and-two-videos-{name}"));
        studio.end();
    }
}
