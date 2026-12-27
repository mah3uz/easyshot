use super::support::*;
use crate::export::{Edit, Step};
use crate::player::{Composer, Records, Upright};
use es_compose::FrameFormat;
use es_media::{Decoder, Encoder, working_encoders};
use es_model::background::{BackgroundColor, BackgroundStyle};
use es_model::studio::*;
use es_studio::Planner;
use std::sync::atomic::AtomicBool;

const FPS_60: FrameRate = FrameRate::FPS_60;
const FPS_30: FrameRate = FrameRate::FPS_30;

#[test]
fn every_frame_is_the_planned_one_over_cuts_speeds_and_sources() {
    let Some(()) = gpu("every_frame_is_the_planned_one_over_cuts_speeds_and_sources") else {
        return;
    };
    let mut rig = Rig::new(FPS_60);
    let a = rig.clip("a.mkv", 60, 480);
    let b = rig.clip("b.mp4", 30, 60);
    let turned = rig.clip("turned.mkv", 60, 60);
    let source = &mut rig.doc.sources[2];
    (source.width, source.height, source.rotation) = (360, 640, 90);
    rig.cut(a, 1000, 2000, 100);
    rig.cut(a, 4000, 5000, 200);
    rig.cut(b, 500, 1500, 100);
    rig.cut(turned, 0, 1000, 100);
    rig.cut(a, 0, 1000, 100);
    let mut parts = Vec::new();
    let done = rig
        .export_with(
            "video.mp4",
            &mut |step, part| parts.push((step, part)),
            &AtomicBool::new(false),
        )
        .unwrap();

    let upright = |k: i64| (150..210).contains(&k).then_some(());
    let seen: Vec<i64> = pictures(&done.path)
        .iter()
        .zip(0..)
        .map(|(picture, k)| match upright(k) {
            None => number_at(picture, |x, y| (x, y)),
            Some(()) => number_at(picture, |x, y| {
                let scale = 360.0 / 640.0;
                (320.0 + (180.0 - y) * scale, x * scale)
            }),
        })
        .collect();
    let want: Vec<i64> = (0..270)
        .map(|k| match k {
            0..60 => 60 + k,
            60..90 => 240 + 2 * (k - 60),
            // Between two pictures of a slower source, the later one.
            90..150 => 15 + (k - 90 + 1) / 2,
            150..210 => k - 150,
            _ => k - 210,
        })
        .collect();
    assert_eq!(seen, want);

    assert_eq!(done.encoder, Some(Encoder::X264));
    assert_eq!(done.length, Ticks::from_millis(4500));
    assert_eq!(done.bytes, done.path.metadata().unwrap().len());
    assert!(done.left_out.is_empty() && !done.nvenc_failed);
    assert_eq!(rig.left(&["video.mp4"]), [""; 0]);
    let of = |step| parts.iter().filter(move |p| p.0 == step).map(|p| p.1);
    for step in [Step::Sound, Step::Picture, Step::Finishing] {
        assert!(of(step).is_sorted() && of(step).all(|p| (0.0..=1.0).contains(&p)));
    }
    assert!(of(Step::Picture).any(|p| p > 0.9));
    let steps: Vec<Step> = parts.iter().map(|p| p.0).collect();
    assert!(steps.is_sorted_by_key(|s| *s as u8), "{steps:?}");
}

#[test]
fn the_file_says_its_frames_length_size_and_colours() {
    let Some(()) = gpu("the_file_says_its_frames_length_size_and_colours") else {
        return;
    };
    let mut rig = Rig::new(FrameRate::new(30_000, 1001).unwrap());
    rig.doc.export.size = ExportSize::P1080;
    let a = rig.clip("a.mkv", 30, 90);
    rig.cut(a, 0, 3000, 100);
    let mut encoders = vec![Encoder::X264];
    if working_encoders().contains(&Encoder::NvencH264) {
        encoders.push(Encoder::NvencH264);
    } else {
        eprintln!("skipped the_file_says_its_frames_length_size_and_colours: no NVENC here");
    }
    for encoder in encoders {
        rig.encoders = vec![encoder.clone()];
        let name = format!("{encoder:?}.mp4");
        let done = rig.export(&name).unwrap();
        assert_eq!(done.encoder, Some(encoder));
        let entries = "stream=codec_name,width,height,pix_fmt,color_range,color_space,\
                       color_transfer,color_primaries,r_frame_rate,duration,nb_read_packets";
        let said = probe(&done.path, &["-count_packets", "-show_entries", entries]);
        assert_eq!(said.lines().count(), 1, "one track, no sound: {said}");
        for part in [
            "codec_name=h264",
            "width=1920",
            "height=1080",
            "pix_fmt=yuv420p",
            "color_range=tv",
            "color_space=bt709",
            "color_transfer=bt709",
            "color_primaries=bt709",
            "r_frame_rate=30000/1001",
            "duration=3.003",
            "nb_read_packets=90",
        ] {
            assert!(said.contains(part), "{part} is not in {said}");
        }
        assert_eq!(numbers(&done.path), (0..90).collect::<Vec<_>>());
    }
}

#[test]
fn a_slow_source_repeats_in_a_fast_export() {
    let Some(()) = gpu("a_slow_source_repeats_in_a_fast_export") else {
        return;
    };
    let mut rig = Rig::new(FPS_30);
    rig.doc.export.fps = FPS_60;
    let a = rig.clip("a.mp4", 30, 60);
    rig.cut(a, 0, 2000, 100);
    let done = rig.export("video.mp4").unwrap();
    let want: Vec<i64> = (0..120).map(|k| ((k + 1) / 2).min(59)).collect();
    assert_eq!(numbers(&done.path), want);
}

#[test]
fn a_fast_source_skips_in_a_slow_export() {
    let Some(()) = gpu("a_fast_source_skips_in_a_slow_export") else {
        return;
    };
    let mut rig = Rig::new(FPS_60);
    rig.doc.export.fps = FPS_30;
    let a = rig.clip("a.mp4", 60, 240);
    rig.cut(a, 0, 1000, 100);
    rig.cut(a, 1000, 4000, 800);
    let done = rig.export("video.mp4").unwrap();
    let want: Vec<i64> = (0..30)
        .map(|k| 2 * k)
        .chain((0..11).map(|k| 60 + 16 * k))
        .collect();
    assert_eq!(numbers(&done.path), want);
}

#[test]
fn only_the_range_is_exported() {
    let Some(()) = gpu("only_the_range_is_exported") else {
        return;
    };
    let mut rig = Rig::new(FPS_60);
    let a = rig.clip("a.mkv", 60, 480);
    let b = rig.clip("b.mkv", 60, 120);
    rig.cut(a, 4000, 5000, 100);
    rig.cut(b, 0, 2000, 100);
    rig.range(at(a, 4500), at(b, 1000));
    let done = rig.export("video.mp4").unwrap();
    let want: Vec<i64> = (270..300).chain(0..60).collect();
    assert_eq!(numbers(&done.path), want);
    assert_eq!(done.length, Ticks::from_millis(1500));
}

#[test]
fn a_frame_is_the_one_the_preview_draws() {
    let Some(()) = gpu("a_frame_is_the_one_the_preview_draws") else {
        return;
    };
    let mut rig = Rig::new(FPS_30);
    let a = rig.clip("a.mkv", 30, 60);
    rig.cut(a, 0, 1500, 100);
    rig.doc.style.padding = 0.1;
    rig.doc.style.corner_radius = 0.05;
    rig.doc.style.shadow = 0.8;
    rig.doc.style.background = BackgroundStyle::Solid(BackgroundColor::custom(0.8, 0.3, 0.1));
    let done = rig.export("video.mp4").unwrap();

    let frame = 31;
    let edit = Edit::new(&rig.doc, rig.dir.path()).unwrap();
    let records = Records::default();
    let planner = Planner::new(&edit.doc, &records.borrowed(), edit.size, rig.dir.path());
    let decoder = Decoder::open_software(&rig.dir.path().join("a.mkv")).unwrap();
    let (_, moment) = edit.map.source_at(frame).unwrap();
    let time = decoder.index().time(decoder.index().nearest(moment.at));
    let picture = Upright::new(decoder.frame_at(time.unwrap()).wait().unwrap(), 0);
    let drawn = Composer::default()
        .draw(&planner.plan(frame), &[(a, &picture)], FrameFormat::Nv12)
        .unwrap();

    let select = format!("select=eq(n\\,{frame})");
    let args = ["-map", "0:V:0", "-vf", &select, "-frames:v", "1"];
    let kind = ["-f", "rawvideo", "-pix_fmt", "nv12", "-"];
    let exported = raw(&done.path, &[&args[..], &kind].concat());
    assert_eq!(exported.len(), drawn.data.len());
    let luma = (drawn.width * drawn.height) as usize;
    for plane in [0..luma, luma..exported.len()] {
        let far: u64 = exported[plane.clone()]
            .iter()
            .zip(&drawn.data[plane.clone()])
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        let mean = far as f64 / plane.len() as f64;
        assert!(mean < 1.5, "{mean} away on average");
    }
}
