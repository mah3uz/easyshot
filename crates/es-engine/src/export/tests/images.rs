use super::support::*;
use crate::export::{Error, outcome};
use crate::player::Records;
use crate::still::{self, Still};
use es_compose::{ComposeError, PictureProblem};
use es_media::Encoder;
use es_model::studio::*;
use std::fs;
use std::io::{ErrorKind, Write, stdout};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn picture(rig: &Rig, name: &str, source: &str) -> PathBuf {
    let path = rig.dir.path().join(name);
    ffmpeg(&["-f", "lavfi", "-i", source, "-frames:v", "1"], &path);
    path
}

fn show(rig: &mut Rig, path: &str, at: i64, place: ImagePlace) -> ImageId {
    let (id, at) = (rig.doc.next_id.mint(), Ticks::from_millis(at));
    let mut image = ImagePiece::new(id, path.into(), (400, 300), at, 16.0 / 9.0);
    (image.length, image.place) = (Ticks::from_millis(1000), place);
    rig.doc.images.push(image);
    id
}

fn free(x: f64, y: f64, width: f64) -> ImagePlace {
    ImagePlace::Free { x, y, width }
}

fn rig(frames: u32) -> Rig {
    let mut rig = Rig::new(FrameRate::FPS_30);
    let a = rig.clip("a.mkv", 30, frames);
    rig.cut(a, 0, i64::from(frames) * 1000 / 30, 100);
    rig
}

#[test]
fn an_export_shows_the_images_that_a_still_does() {
    let Some(()) = gpu("an_export_shows_the_images") else {
        return;
    };
    let mut rig = rig(60);
    picture(&rig, "a.png", "testsrc=s=400x300");
    picture(&rig, "b.webp", "color=red:s=400x300");
    show(&mut rig, "a.png", 0, free(0.3, 0.5, 0.5));
    show(&mut rig, "b.webp", 500, free(0.9, 0.8, 0.4));
    let done = rig.export("video.mp4").unwrap();

    let size = outcome(&rig.doc).unwrap().size;
    let mut still = Still::new(&rig.doc, &Records::default(), rig.dir.path(), size);
    for frame in [3, 20, 40, 50] {
        let drawn = still.draw(frame, &AtomicBool::new(false)).unwrap();
        let select =
            format!("select=eq(n\\,{frame}),scale=in_color_matrix=bt709:in_range=tv,format=rgba");
        let args = ["-map", "0:V:0", "-vf", &select, "-frames:v", "1"];
        let kind = ["-f", "rawvideo", "-pix_fmt", "rgba", "-"];
        let exported = raw(&done.path, &[&args[..], &kind].concat());
        let pairs = exported.iter().zip(&drawn.rgba);
        let off: u64 = pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        let mean = off as f64 / exported.len() as f64;
        assert!(mean < 3.0, "frame {frame} differs by {mean}");
        let at = ((size.1 * 8 / 10) * size.0 + size.0 * 9 / 10) as usize * 4;
        let is_red = exported[at] > 200 && exported[at + 1] < 60;
        assert_eq!(is_red, frame > 15 && frame < 45, "frame {frame}");
    }
}

/// The names of the steps that an export got to, and how it ended.
fn ended(rig: &Rig) -> (usize, Error) {
    let mut steps = 0;
    let ended = rig.export_with("video.mp4", &mut |_, _| steps += 1, &AtomicBool::new(false));
    assert!(rig.left(&[]).is_empty());
    (steps, ended.unwrap_err())
}

#[test]
fn a_lost_or_damaged_picture_ends_an_export_before_the_work_with_its_name_and_time() {
    let mut rig = rig(60);
    let whole = fs::read(picture(&rig, "logo.png", "testsrc=s=400x300")).unwrap();
    let path = rig.dir.path().join("logo.png");
    show(&mut rig, "logo.png", 500, ImagePlace::Fit);
    let blamed = |rig: &Rig, first: i64| {
        let (steps, error) = ended(rig);
        assert_eq!(steps, 0, "{error}");
        let Error::Drawing {
            at,
            why: ComposeError::Picture { path: named, why },
        } = error
        else {
            panic!("{error}");
        };
        assert_eq!((named, at), (path.clone(), Ticks::from_millis(first)));
        why
    };
    fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    assert_eq!(blamed(&rig, 500), PictureProblem::Damaged);
    fs::remove_file(&path).unwrap();
    let gone = PictureProblem::File(ErrorKind::NotFound);
    assert_eq!(blamed(&rig, 500), gone);

    let mut still = Still::new(&rig.doc, &Records::default(), rig.dir.path(), (640, 360));
    if gpu("a_lost_or_damaged_picture").is_some() {
        let drawn = still.draw(20, &AtomicBool::new(false));
        let named = matches!(&drawn, Err(still::Error::Drawing(ComposeError::Picture { path: p, .. })) if *p == path);
        assert!(named);
    }

    rig.doc.images.clear();
    let mut mark = Watermark::new("logo.png".into());
    mark.opacity = 0.5;
    rig.doc.style.watermark = Some(mark);
    assert_eq!(blamed(&rig, 0), gone);
}

#[test]
fn a_lost_picture_outside_the_exported_part_does_not_matter() {
    let Some(()) = gpu("a_lost_picture_outside") else {
        return;
    };
    let mut rig = rig(60);
    show(&mut rig, "gone.png", 1000, ImagePlace::Fill);
    let source = rig.doc.sources[0].id;
    rig.range(at(source, 0), at(source, 1000));
    rig.export("video.mp4").unwrap();
    rig.range(at(source, 0), at(source, 1500));
    assert!(rig.export("more.mp4").is_err());
}

#[test]
#[ignore = "a speed to read"]
fn a_minute_of_1080p_with_three_images_and_with_none() {
    let mut rig = Rig::new(FrameRate::FPS_30);
    rig.doc.export.size = ExportSize::P1080;
    rig.doc.export.quality = ExportQuality::Balanced;
    let source_of = "testsrc2=s=1920x1080:r=30:d=60";
    let args = [
        "-f", "lavfi", "-i", source_of, "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt",
        "yuv420p",
    ];
    ffmpeg(&args, &rig.dir.path().join("a.mp4"));
    let a = source(&mut rig.doc, "a.mp4", 30, 1800);
    let first = &mut rig.doc.sources[0];
    (first.width, first.height) = (1920, 1080);
    rig.cut(a, 0, 60_000, 100);
    picture(&rig, "photo.jpg", "testsrc2=s=6000x4000");
    picture(&rig, "logo.png", "testsrc=s=2000x1500");
    picture(&rig, "card.webp", "testsrc=s=1600x1200");
    let mut images = Vec::new();
    for (path, place) in [
        ("photo.jpg", ImagePlace::Fill),
        ("logo.png", free(0.3, 0.4, 0.3)),
        ("card.webp", free(0.8, 0.8, 0.4)),
    ] {
        show(&mut rig, path, 0, place);
        let mut image = rig.doc.images.pop().unwrap();
        (image.length, image.opacity) = (Ticks::from_millis(60_000), 0.9);
        image.corners = 0.05;
        images.push(image);
    }
    for encoder in es_media::working_encoders() {
        if !matches!(encoder, Encoder::X264 | Encoder::NvencH264) {
            continue;
        }
        rig.encoders = vec![encoder.clone()];
        for turn in 0..3 {
            for shown in [Vec::new(), images.clone()] {
                let count = shown.len();
                rig.doc.images = shown;
                let start = Instant::now();
                rig.export(&format!("{encoder:?}{turn}{count}.mp4"))
                    .unwrap();
                let took = start.elapsed();
                let _ = writeln!(stdout(), "{encoder:?}, {count} images: {took:?}");
            }
        }
    }
}
