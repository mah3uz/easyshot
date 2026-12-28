use crate::motion::{close, cue};
use crate::motion_zoom::document;
use es_geom::Rect;
use es_model::studio::*;
use es_studio::Planner;
use std::path::Path;

const WIDE: (u32, u32) = (1920, 1080);
const TALL: (u32, u32) = (1080, 1920);

/// A square of 3 s; the video of `document` has 60 frames a second.
pub fn image(doc: &mut EditDocument, at: i64, place: ImagePlace) -> &mut ImagePiece {
    let (id, at) = (doc.next_id.mint(), Ticks::from_millis(at));
    let new = ImagePiece::new(id, "assets/logo.png".into(), (500, 500), at, 1.0);
    doc.images.push(ImagePiece { place, ..new });
    doc.images.last_mut().expect("just added")
}

fn planner(doc: &EditDocument, size: (u32, u32)) -> Planner {
    Planner::new(doc, &[], size, Path::new("/project"))
}

fn only(planner: &Planner, frame: i64) -> Option<ImageLayer> {
    let mut images = planner.plan(frame).images;
    assert!(images.len() < 2);
    images.pop()
}

#[test]
fn an_image_is_never_stretched_and_a_filling_one_covers_the_frame() {
    let free = |width| ImagePlace::Free {
        x: 0.25,
        y: 0.5,
        width,
    };
    let full = UnitRect::FULL;
    let part = |x, y, w, h| UnitRect { x, y, w, h };
    let (tall, wide) = ((900, 1600), (1600, 900));
    let narrow = 81.0 / 256.0;
    for (frame, size, place, expected, crop) in [
        (WIDE, wide, free(0.5), (0.0, 270.0, 960.0, 810.0), full),
        (
            WIDE,
            tall,
            free(0.1),
            (384.0, 369.333, 576.0, 710.667),
            full,
        ),
        (TALL, wide, free(0.5), (0.0, 808.125, 540.0, 1111.875), full),
        (TALL, tall, free(0.5), (0.0, 480.0, 540.0, 1440.0), full),
        (
            WIDE,
            tall,
            ImagePlace::Fit,
            (656.25, 0.0, 1263.75, 1080.0),
            full,
        ),
        (
            TALL,
            wide,
            ImagePlace::Fit,
            (0.0, 656.25, 1080.0, 1263.75),
            full,
        ),
        (
            WIDE,
            tall,
            ImagePlace::Fill,
            (0.0, 0.0, 1920.0, 1080.0),
            part(0.0, (1.0 - narrow) / 2.0, 1.0, narrow),
        ),
        (
            TALL,
            wide,
            ImagePlace::Fill,
            (0.0, 0.0, 1080.0, 1920.0),
            part((1.0 - narrow) / 2.0, 0.0, narrow, 1.0),
        ),
        (
            WIDE,
            wide,
            ImagePlace::Fill,
            (0.0, 0.0, 1920.0, 1080.0),
            full,
        ),
    ] {
        let mut doc = document(5000);
        let added = image(&mut doc, 0, place);
        (added.width, added.height) = size;
        let layer = only(&planner(&doc, frame), 60).expect("an image");
        let (x0, y0, x1, y1) = expected;
        let got = layer.place;
        for (got, want) in [
            (got.x0, x0),
            (got.y0, y0),
            (got.x1, x1),
            (got.y1, y1),
            (layer.crop.x, crop.x),
            (layer.crop.y, crop.y),
            (layer.crop.w, crop.w),
            (layer.crop.h, crop.h),
        ] {
            close(got, want, 1e-3);
        }
        let across = f64::from(size.0) * layer.crop.w / layer.place.width();
        let down = f64::from(size.1) * layer.crop.h / layer.place.height();
        close(across, down, 1e-9);
    }
}

#[test]
fn an_image_is_there_from_its_first_frame_to_its_last_and_fades_at_both() {
    let mut doc = document(5000);
    let added = image(&mut doc, 1000, ImagePlace::Fit);
    added.opacity = 0.5;
    added.fade_out = Ticks::from_millis(400);
    let p = planner(&doc, WIDE);
    let opacity = |frame| only(&p, frame).map(|layer| layer.opacity);
    assert_eq!((opacity(59), opacity(240)), (None, None));
    assert_eq!((opacity(60), opacity(150)), (Some(0.0), Some(0.5)));
    close(opacity(66).expect("fading in"), 0.25, 1e-9);
    close(opacity(228).expect("fading out"), 0.25, 1e-9);
    let last = opacity(239).expect("the last frame");
    assert!(last > 0.0 && last < 0.05, "{last}");
}

#[test]
fn images_keep_the_documents_order_their_file_and_their_corners() {
    let mut doc = document(5000);
    let free = ImagePlace::Free {
        x: 0.5,
        y: 0.5,
        width: 0.1,
    };
    image(&mut doc, 1000, ImagePlace::Fill).corners = 0.1;
    image(&mut doc, 0, free).corners = 0.5;
    let images = planner(&doc, WIDE).plan(90).images;
    let ids: Vec<_> = images.iter().map(|i| i.id).collect();
    assert_eq!(ids, [doc.images[0].id, doc.images[1].id]);
    assert_eq!(images[0].image, Path::new("/project/assets/logo.png"));
    close(images[0].corner_radius, 108.0, 1e-9);
    close(images[1].corner_radius, 96.0, 1e-9);
    doc.images[1].path = "/pictures/logo.png".into();
    let images = planner(&doc, WIDE).plan(90).images;
    assert_eq!(images[1].image, Path::new("/pictures/logo.png"));
}

#[test]
fn an_image_stays_where_it_is_while_the_video_under_it_zooms() {
    let mut doc = document(5000);
    image(&mut doc, 0, ImagePlace::Fit);
    let place = |doc: &EditDocument| only(&planner(doc, WIDE), 90).map(|layer| layer.place);
    let before = place(&doc);
    assert_eq!(before, Some(Rect::new(420.0, 0.0, 1500.0, 1080.0)));
    let zoom = cue(&mut doc, 0, 5000, ZoomFocus::Pinned { x: 0.1, y: 0.1 });
    zoom.scale = 3.0;
    assert_eq!(place(&doc), before);
}

#[test]
fn each_picture_file_is_named_once_with_the_first_frame_that_shows_it() {
    let mut doc = document(10_000);
    let logo = "/project/assets/logo.png";
    image(&mut doc, 1000, ImagePlace::Fit);
    image(&mut doc, 0, ImagePlace::Fit).length = Ticks::from_millis(500);
    image(&mut doc, 0, ImagePlace::Fit).path = "/away.png".into();
    let hidden = image(&mut doc, 0, ImagePlace::Fit);
    (hidden.path, hidden.opacity) = ("/hidden.png".into(), 0.0);
    let files = |doc: &EditDocument, frames| {
        let planner = planner(doc, WIDE);
        let files = planner.pictures(frames).into_iter();
        let named = |(first, path): (i64, &Path)| (first, path.display().to_string());
        files.map(named).collect::<Vec<_>>()
    };
    let named = |first, path: &str| (first, path.to_owned());
    let both = [named(0, logo), named(0, "/away.png")];
    let mut found = files(&doc, 0..120);
    found.sort_by_key(|(_, path)| path != logo);
    assert_eq!(found, both);
    assert_eq!(
        files(&doc, 30..61),
        [named(30, "/away.png"), named(60, logo)]
    );
    assert_eq!(files(&doc, 30..60), [named(30, "/away.png")]);
    doc.style.watermark = Some(Watermark::new("assets/logo.png".into()));
    assert_eq!(files(&doc, 40..41)[0], named(40, logo));
}
