use super::support::*;
use crate::export::{Edit, Error, Step, encode, outcome};
use crate::player::Records;
use crate::still::{self, Still};
use es_media::Encoder;
use es_model::background::{BackgroundColor, BackgroundStyle};
use es_model::studio::*;
use std::fs;
use std::sync::atomic::AtomicBool;

#[test]
fn a_still_is_the_exported_frame() {
    let Some(()) = gpu("a_still_is_the_exported_frame") else {
        return;
    };
    let mut rig = Rig::new(FrameRate::FPS_30);
    let a = rig.clip("a.mkv", 30, 60);
    let b = rig.clip("b.mkv", 30, 30);
    rig.cut(a, 0, 1500, 100);
    rig.cut(b, 0, 1000, 100);
    rig.doc.style.padding = 0.1;
    rig.doc.style.shadow = 0.8;
    rig.doc.style.background = BackgroundStyle::Solid(BackgroundColor::custom(0.8, 0.3, 0.1));
    let done = rig.export("video.mp4").unwrap();

    let size = outcome(&rig.doc).unwrap().size;
    let mut still = Still::new(&rig.doc, &Records::default(), rig.dir.path(), size);
    for frame in [31, 60, 10] {
        let drawn = still.draw(frame, &AtomicBool::new(false)).unwrap();
        assert_eq!((drawn.width, drawn.height), size);
        let select =
            format!("select=eq(n\\,{frame}),scale=in_color_matrix=bt709:in_range=tv,format=rgba");
        let args = ["-map", "0:V:0", "-vf", &select, "-frames:v", "1"];
        let kind = ["-f", "rawvideo", "-pix_fmt", "rgba", "-"];
        let exported = raw(&done.path, &[&args[..], &kind].concat());
        assert_eq!(exported.len(), drawn.rgba.len());
        let off: u64 = exported
            .iter()
            .zip(&drawn.rgba)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        let mean = off as f64 / exported.len() as f64;
        assert!(mean < 3.0, "frame {frame} differs by {mean}");
    }
}

#[test]
fn a_still_of_a_missing_source_says_so() {
    let mut rig = Rig::new(FrameRate::FPS_30);
    let a = source(&mut rig.doc, "a.mkv", 30, 30);
    rig.cut(a, 0, 1000, 100);
    let mut still = Still::new(&rig.doc, &Records::default(), rig.dir.path(), (640, 360));
    let cancel = AtomicBool::new(false);
    let gone = still.draw(0, &cancel);
    assert!(
        matches!(&gone, Err(still::Error::Missing(path)) if *path == rig.dir.path().join("a.mkv"))
    );
    assert!(matches!(still.draw(90, &cancel), Err(still::Error::NoClip)));
}

#[test]
fn the_outcome_is_what_the_file_has() {
    let Some(()) = gpu("the_outcome_is_what_the_file_has") else {
        return;
    };
    for format in [ExportFormat::Mp4, ExportFormat::Gif] {
        let mut rig = Rig::new(FrameRate::FPS_60);
        rig.doc.export.format = format;
        rig.doc.export.size = ExportSize::P1080;
        let a = rig.clip("a.mkv", 60, 240);
        rig.cut(a, 0, 2000, 100);
        rig.cut(a, 2000, 4000, 200);
        rig.range(at(a, 1000), at(a, 3000));
        let said = outcome(&rig.doc).unwrap();
        let done = rig.export("video").unwrap();
        let entries = "stream=width,height:format=duration";
        let file = probe(&done.path, &["-show_entries", entries]);
        let (width, height) = said.size;
        let size = format!("width={width}|height={height}");
        assert!(file.contains(&size), "{size} is not in {file}");
        let duration: f64 = file.rsplit('=').next().unwrap().parse().unwrap();
        assert!(
            (duration - said.length.to_seconds()).abs() < 0.07,
            "{format:?}: {duration} and {:?}",
            said.length
        );
        assert_eq!(done.length, said.length);
    }
}

#[test]
fn a_name_taken_during_an_export_costs_no_second_one() {
    let Some(()) = gpu("a_name_taken_during_an_export_costs_no_second_one") else {
        return;
    };
    let mut rig = Rig::new(FrameRate::FPS_30);
    let a = rig.clip("a.mkv", 30, 30);
    rig.cut(a, 0, 1000, 100);
    let (first, second) = (rig.target("video.mp4"), rig.target("video-1.mp4"));
    let next = || second.clone();
    let mut starts = 0;
    let done = rig
        .export_next(
            "video.mp4",
            Some(&next),
            &mut |step, part| {
                starts += u32::from(step == Step::Sound && part == 0.0);
                if step == Step::Picture {
                    fs::write(&first, b"theirs").unwrap();
                }
            },
            &AtomicBool::new(false),
        )
        .unwrap();
    assert_eq!((done.path, starts), (second.clone(), 1));
    assert_eq!(fs::read(&first).unwrap(), b"theirs");
    assert!(matches!(rig.export("video.mp4"), Err(Error::Exists(_))));
}

#[test]
fn two_exports_to_one_name_both_survive() {
    let Some(()) = gpu("two_exports_to_one_name_both_survive") else {
        return;
    };
    let rigs: Vec<Rig> = (0..2)
        .map(|_| {
            let mut rig = Rig::new(FrameRate::FPS_30);
            let a = rig.clip("a.mkv", 30, 30);
            rig.cut(a, 0, 1000, 100);
            rig
        })
        .collect();
    let out = tempfile::tempdir().unwrap();
    let name = out.path().join("video.mp4");
    let both = std::sync::Barrier::new(2);
    let paths: Vec<_> = std::thread::scope(|scope| {
        let runs: Vec<_> = rigs
            .iter()
            .map(|rig| {
                let (name, out, both) = (&name, out.path(), &both);
                scope.spawn(move || {
                    let free = || {
                        let second = out.join("video-1.mp4");
                        if name.exists() { second } else { name.clone() }
                    };
                    let mut waited = false;
                    let mut wait = |step, _| {
                        if step == Step::Picture && !std::mem::replace(&mut waited, true) {
                            both.wait();
                        }
                    };
                    let cancel = AtomicBool::new(false);
                    let to = name.to_str().unwrap();
                    rig.export_next(to, Some(&free), &mut wait, &cancel)
                        .unwrap()
                        .path
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    assert_ne!(paths[0], paths[1]);
    assert!(paths.iter().all(|p| p.metadata().unwrap().len() > 0));
}

#[test]
fn the_widest_4k_export_still_fits_nvenc() {
    let mut rig = Rig::new(FrameRate::FPS_30);
    let a = source(&mut rig.doc, "a.mkv", 30, 30);
    (rig.doc.sources[0].width, rig.doc.sources[0].height) = (2100, 900);
    rig.cut(a, 0, 1000, 100);
    rig.doc.export.size = ExportSize::P2160;
    let edit = Edit::new(&rig.doc, rig.dir.path()).unwrap();
    assert_eq!(edit.size, (4096, 1756));
    let chosen = encode::codecs(&edit, &[Encoder::NvencH264]).unwrap();
    assert_eq!(chosen.len(), 1);
}
