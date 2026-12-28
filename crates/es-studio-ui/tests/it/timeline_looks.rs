use crate::recording::Recording;
use crate::studio::{Studio, gpu, marker_at};
use es_model::studio::{FrameRate, SourceKind, SpedAudio, Speed, Ticks};
use es_studio::ops::{ClipAdd, ClipSet, Cut, Op, OutputSpan, Ref, SourceAdd, Span, Split};
use es_ui::tokens::ThemeMode;
use gpui::{Modifiers, point, px};
use std::process::Command;

pub const MODES: [(&str, ThemeMode); 2] = [("dark", ThemeMode::Dark), ("light", ThemeMode::Light)];
const SPEECH: &str =
    "aevalsrc='0.7*sin(2*PI*190*t)*pow(abs(sin(2*PI*0.21*t)*sin(2*PI*1.7*t+sin(t))),1.5)':d=60";
const MUSIC: &str = "aevalsrc='0.35*sin(2*PI*330*t)*(0.6+0.4*sin(2*PI*2*t))*min(1,t/20)':d=60";

fn seconds(s: f64) -> Ticks {
    Ticks::from_seconds(s).unwrap()
}

pub fn recording() -> Recording {
    let video = "gradients=s=1280x720:r=30:d=60:speed=0.02:nb_colors=5:seed=3,\
                 drawtext=text='%{eif\\:t\\:d}':fontsize=300:x=(w-tw)/2:y=(h-th)/2:fontcolor=white";
    let inputs = ["-f", "lavfi", "-i", video, "-f", "lavfi", "-i", SPEECH];
    let more = ["-f", "lavfi", "-i", MUSIC];
    let maps = ["-map", "0:v", "-map", "1:a", "-map", "2:a", "-g", "30"];
    let recording = Recording::made_of(
        "Settings window.easyshotrec",
        &[&inputs[..], &more, &maps].concat(),
    );
    recording.set_tracks(&["mic", "system"]);
    recording
}

pub fn add_second_source(recording: &Recording, studio: &mut Studio) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i"])
        .arg("testsrc=s=1280x720:r=30:d=20")
        .args(["-f", "lavfi", "-i", "sine=d=20:f=400"])
        .args(["-g", "30", "-pix_fmt", "yuv420p"])
        .arg(recording.dir.join("Talk at the spring conference.mp4"))
        .status()
        .unwrap();
    assert!(status.success());
    let source = SourceAdd {
        kind: SourceKind::Imported,
        path: "Talk at the spring conference.mp4".into(),
        camera_path: None,
        duration: seconds(20.),
        width: 1280,
        height: 720,
        rotation: 0,
        fps: FrameRate::FPS_30,
        sound_tracks: vec![None],
        r#as: Some("talk".into()),
    };
    let part = |start, end, index| ClipAdd {
        range: Span {
            source: Ref::Name("talk".into()),
            start: seconds(start),
            end: seconds(end),
        },
        index,
        r#as: None,
    };
    studio.apply([
        source.into(),
        part(2., 9., Some(2)).into(),
        part(10., 16., None).into(),
    ]);
}

fn split(at: f64) -> Op {
    Split {
        output_at: Some(seconds(at)),
        ..Split::default()
    }
    .into()
}

fn cut(start: f64, end: f64) -> Op {
    Cut {
        output_range: Some(OutputSpan {
            start: seconds(start),
            end: seconds(end),
        }),
        ..Cut::default()
    }
    .into()
}

pub fn cut_up(studio: &mut Studio) {
    studio.apply([
        cut(50., 55.),
        cut(12., 16.),
        split(26.),
        split(36.),
        split(40.),
    ]);
    let clips = studio.session(|s, _| s.document().unwrap().clips.clone());
    let set = |index: usize, percent, sped_audio| {
        Op::from(ClipSet {
            speed_percent: Some(Speed::from_percent(percent).unwrap()),
            sped_audio,
            ..ClipSet::new(clips[index].id)
        })
    };
    studio.apply([
        set(1, 200, None),
        set(2, 150, Some(SpedAudio::Mute)),
        set(3, 50, None),
    ]);
}

pub fn keys(control: bool) -> Modifiers {
    Modifiers {
        control,
        ..Modifiers::default()
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn small_and_read_only_timelines() {
    if gpu("small_and_read_only_timelines").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = Studio::start(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        cut_up(&mut studio);
        add_second_source(&recording, &mut studio);
        studio.wait_for_lanes();
        let at = studio.timeline(|t, _| t.place(700));
        studio.click(at, keys(false));
        studio.wait_for_picture();
        studio.app.screenshot(&format!("7-smallest-{name}"));
        studio.key("ctrl-b");
        studio.key("ctrl-b");
        for _ in 0..40 {
            studio.key("tab");
            let is_there =
                studio.update(|this, window, cx| this.timeline().read(cx).is_focused(window));
            if is_there {
                break;
            }
        }
        studio.key("tab");
        studio.wait_for_lanes();
        studio
            .app
            .screenshot(&format!("8-refused-and-keyboard-focus-{name}"));
        studio.key("ctrl-s");
        studio.key("k");
        studio.end();

        let agent = recording.agent();
        let mut studio = Studio::start(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.wait_for_lanes();
        let at = studio.timeline(|t, _| t.clip_place(900));
        studio.click(at, keys(false));
        studio.app.screenshot(&format!("9-read-only-{name}"));
        studio.key("space");
        studio.until("some way in", |p| p.frame() > 45);
        studio.app.screenshot(&format!("10-playing-{name}"));
        studio.end();
        drop(agent);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn timelines() {
    if gpu("timelines").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = Studio::start(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        studio.wait_for_lanes();
        studio
            .app
            .screenshot(&format!("1-one-clip-two-sounds-{name}"));

        cut_up(&mut studio);
        add_second_source(&recording, &mut studio);
        studio.wait_for_picture();
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("2-many-clips-{name}"));

        let first = studio.timeline(|t, _| t.clip_place(60));
        studio.click(first, keys(false));
        let third = studio.timeline(|t, _| t.clip_place(560));
        studio.click(third, keys(true));
        studio.move_to(first + point(px(0.), px(300.)), false);
        studio.app.screenshot(&format!("3-selection-{name}"));

        studio.key("s");
        let at = studio.timeline(|t, _| t.clip_place(300));
        studio.move_to(at, false);
        studio.app.screenshot(&format!("4-split-tool-{name}"));
        studio.key("escape");
        studio.key("escape");

        let at = studio.timeline(|t, _| t.clip_place(420));
        for _ in 0..5 {
            studio.wheel(at, 3., keys(true));
        }
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("5-zoomed-in-{name}"));
        for _ in 0..12 {
            studio.wheel(at, 3., keys(true));
        }
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("6-closest-{name}"));
        studio.end();
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn timeline_edits() {
    if gpu("timeline_edits").is_none() {
        return;
    }
    for (name, mode) in MODES {
        let recording = recording();
        recording.keep_cursor_apart();
        let mut studio = Studio::start(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        cut_up(&mut studio);
        add_second_source(&recording, &mut studio);
        let clips = studio.session(|s, _| s.document().unwrap().clips.clone());
        let hide = |index: usize| {
            Op::from(ClipSet {
                hide_cursor: Some(true),
                ..ClipSet::new(clips[index].id)
            })
        };
        studio.apply([hide(1), hide(5), split(1.), split(1.5), split(2.6)]);
        studio.wait_for_lanes();
        let on_clip = |s: &mut Studio, second: f64| {
            let frame = (second * 30.) as i64;
            s.timeline(|t, _| t.clip_place(frame))
        };
        let keys = Modifiers::default();

        let at = on_clip(&mut studio, 15.);
        studio.click(at, keys);
        let over = on_clip(&mut studio, 28.);
        studio.move_to(over, false);
        studio
            .app
            .screenshot(&format!("1-handles-and-narrow-clips-{name}"));

        let end = on_clip(&mut studio, 18.98) - point(px(4.), px(0.));
        studio.press(end);
        studio.move_to(end - point(px(60.), px(0.)), true);
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("2-trim-end-{name}"));
        studio.key("escape");
        studio.release(end);

        let start = on_clip(&mut studio, 25.98) + point(px(5.), px(0.));
        studio.press(start);
        studio.move_to(start + point(px(70.), px(0.)), true);
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("3-trim-start-{name}"));
        studio.key("escape");
        studio.release(start);

        let from = on_clip(&mut studio, 35.);
        studio.press(from);
        let to = on_clip(&mut studio, 21.);
        studio.move_to(to, true);
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("4-move-{name}"));
        studio.key("escape");
        studio.release(to);

        let at = on_clip(&mut studio, 15.);
        studio.right_click(at);
        for key in ["down", "down", "down", "right"] {
            studio.key(key);
        }
        studio.app.screenshot(&format!("5-menu-with-speeds-{name}"));
        studio.key("escape");
        for _ in 0..4 {
            let at = on_clip(&mut studio, 1.2);
            studio.wheel(
                at,
                3.,
                Modifiers {
                    control: true,
                    ..keys
                },
            );
        }
        let at = on_clip(&mut studio, 1.25);
        studio.click(at, keys);
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("6-closer-{name}"));
        studio.key("ctrl-s");
        studio.end();

        recording.set("cursor_in_video", true.into());
        let agent = recording.agent();
        let mut studio = Studio::start(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        studio.wait_for_lanes();
        let at = on_clip(&mut studio, 30.);
        studio.right_click(at);
        studio
            .app
            .screenshot(&format!("7-read-only-menu-smallest-{name}"));
        studio.end();
        drop(agent);
    }
}

#[test]
#[ignore = "makes pictures to look at"]
fn timeline_marks() {
    if gpu("timeline_marks").is_none() {
        return;
    }
    let names = [
        (2., "Intro"),
        (
            9.,
            "Opening the settings window and choosing a theme that follows the desktop",
        ),
        (18., ""),
        (21., "Sound"),
        (24., "A name with no room for it"),
        (24.4, "Crowded"),
        (24.6, "Crowded too"),
        (24.8, "And one more"),
        (41., "Résumé – 設定"),
        (59., "The end"),
    ];
    for (name, mode) in MODES {
        let recording = recording();
        let mut studio = Studio::start(&recording, mode, 1440., 900.);
        studio.wait_for_picture();
        cut_up(&mut studio);
        add_second_source(&recording, &mut studio);
        studio.apply(names.map(|(second, name)| marker_at(second, name)));
        let place = |s: &mut Studio, second: f64| {
            let frame = (second * 30.) as i64;
            s.timeline(|t, _| t.place(frame))
        };
        let flag = |s: &mut Studio, name: &str| {
            s.timeline(|t, _| {
                let flags = &t.points().flags;
                let flag = flags.iter().find(|f| f.name == name).unwrap();
                t.flag_place(flag.frame) + point(px(2.), px(0.))
            })
        };
        let away = |s: &mut Studio| s.move_to(point(px(700.), px(300.)), false);
        studio.wait_for_lanes();
        away(&mut studio);
        studio.app.screenshot(&format!("1-markers-{name}"));

        for (second, key) in [(33., "o"), (7., "i")] {
            let at = place(&mut studio, second);
            studio.click(at, keys(false));
            studio.key(key);
        }
        studio.wait_for_picture();
        away(&mut studio);
        studio
            .app
            .screenshot(&format!("2-range-with-the-playhead-at-its-start-{name}"));

        let end = studio.timeline(|t, _| t.place(t.points().range.clone().unwrap().end));
        let end = end + point(px(5.), px(0.));
        studio.press(end);
        studio.move_to(end + point(px(120.), px(0.)), true);
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("3-dragging-the-end-{name}"));
        studio.key("escape");
        studio.release(end);

        let at = flag(&mut studio, "Intro");
        studio.press(at);
        studio.move_to(at + point(px(60.), px(0.)), true);
        studio.wait_for_lanes();
        studio
            .app
            .screenshot(&format!("4-dragging-a-marker-{name}"));
        studio.key("escape");
        studio.release(at);

        let at = flag(&mut studio, "Sound");
        studio.click(at, keys(false));
        studio.wait_for_picture();
        studio.key("m");
        studio.wait_for_picture();
        away(&mut studio);
        studio.app.screenshot(&format!("5-naming-{name}"));
        studio.key("escape");
        studio.app.screenshot(&format!("6-keyboard-focus-{name}"));
        studio.right_click(at);
        studio.key("down");
        studio.app.screenshot(&format!("7-menu-{name}"));
        studio.key("escape");
        let long = flag(&mut studio, names[1].1);
        studio.move_to(long, false);
        studio.pass(std::time::Duration::from_secs(2));
        studio.app.screenshot(&format!("8-tooltip-{name}"));
        studio.key("ctrl-s");
        studio.end();

        let mut studio = Studio::start(&recording, mode, 1100., 720.);
        studio.wait_for_picture();
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("9-smallest-{name}"));
        let start = place(&mut studio, 7.);
        studio.click(start, keys(false));
        let at = studio.timeline(|t, _| t.clip_place(200));
        studio.click(at, keys(false));
        studio.key("delete");
        studio.wait_for_picture();
        studio.wait_for_lanes();
        studio.app.screenshot(&format!("10-start-cut-away-{name}"));
        studio.end();
    }
}
