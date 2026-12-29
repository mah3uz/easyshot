use crate::canvas_pin::{go, on_picture, style};
use crate::canvas_placed::{corner, drag, frame, lines, middle, sits_on_what_is_painted};
use crate::inspector::{last_step, undo_steps};
use crate::inspector_picked_sounds::select;
use crate::recording::Recording;
use crate::sources::{beside, ffmpeg};
use crate::studio::{Studio, gpu};
use crate::timeline::{ALT, NONE, selected};
use crate::timeline_images::{images, shows};
use es_model::studio::{ImagePlace, VideoAspect, VideoFit};
use es_studio::ops::{ImageSet, Op};
use es_studio_ui::Item;
use gpui::FileDropEvent;
use std::path::PathBuf;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

const SEEN: i64 = 60;
const SHAPES: [VideoAspect; 2] = [VideoAspect::SixteenNine, VideoAspect::NineSixteen];

fn dark() -> Recording {
    let video = "color=black:s=640x360:r=30:d=8";
    Recording::made_of("demo.easyshot", &["-f", "lavfi", "-i", video, "-g", "30"])
}

fn white(recording: &Recording, name: &str, size: &str) -> PathBuf {
    let path = beside(recording, name);
    let picture = format!("color=white:s={size},format=rgb24");
    ffmpeg(&["-f", "lavfi", "-i", &picture, "-frames:v", "1"], &path);
    path
}

pub fn item(studio: &mut Studio, index: usize) -> Item {
    Item::Image(images(studio)[index].id)
}

pub fn put(studio: &mut Studio, index: usize, place: ImagePlace) {
    let id = images(studio)[index].id;
    let place = Some(place);
    studio.apply([Op::from(ImageSet {
        place,
        ..ImageSet::new(id)
    })]);
}

fn with_an_image(aspect: VideoAspect) -> (Recording, Studio) {
    let recording = dark();
    let logo = white(&recording, "logo.png", "160x90");
    let mut studio = Studio::open(&recording);
    studio.apply([style(0., aspect, VideoFit::Fit), shows(logo, 30, 120)]);
    let first = item(&mut studio, 0);
    select(&mut studio, &[first]);
    go(&mut studio, SEEN);
    (recording, studio)
}

pub fn is_near(studio: &mut Studio, index: usize, wanted: [f64; 3]) {
    let ImagePlace::Free { x, y, width } = images(studio)[index].place else {
        panic!("it is not free");
    };
    let got = [x, y, width];
    let is_near = got.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.004);
    assert!(is_near, "{got:?} is not {wanted:?}");
}

#[test]
fn an_image_moves_and_is_sized_with_its_shape_kept_in_every_shape_of_frame() {
    needs_gpu!("an_image_moves_and_is_sized_with_its_shape_kept_in_every_shape_of_frame");
    for aspect in SHAPES {
        let (_recording, mut studio) = with_an_image(aspect);
        sits_on_what_is_painted(&mut studio, SEEN + 1, "at first");
        let steps = undo_steps(&mut studio);
        let from = middle(&mut studio);
        drag(&mut studio, from, (0.1, -0.2), ALT);
        studio.release(from);
        is_near(&mut studio, 0, [0.6, 0.3, 0.5]);
        assert_eq!(undo_steps(&mut studio), steps + 1);
        assert_eq!(last_step(&mut studio).as_deref(), Some("Move Image"));

        let before = frame(&mut studio).unwrap();
        let along = before.size.height / before.size.width;
        let from = corner(&mut studio);
        let picture = on_picture(&mut studio, 1., 1.) - on_picture(&mut studio, 0., 0.);
        let down = 0.1 * picture.x * along / picture.y;
        drag(&mut studio, from, (-0.1, -down), ALT);
        studio.release(from);
        let after = frame(&mut studio).unwrap();
        assert!((after.origin - before.origin).magnitude() < 1., "{after:?}");
        assert!((after.size.height / after.size.width - along).abs() < 0.01);
        is_near(&mut studio, 0, [0.55, 0.3 - f64::from(down) / 2., 0.4]);
        assert_eq!(undo_steps(&mut studio), steps + 2);
        assert_eq!(last_step(&mut studio).as_deref(), Some("Resize Image"));
        sits_on_what_is_painted(&mut studio, SEEN + 2, "after the drags");
        studio.end();
    }
}

#[test]
fn an_image_snaps_to_the_middle_and_the_edges_unless_alt_is_down() {
    needs_gpu!("an_image_snaps_to_the_middle_and_the_edges_unless_alt_is_down");
    let (_recording, mut studio) = with_an_image(VideoAspect::Auto);
    let (x, y, width) = (0.5, 0.5, 0.3);
    put(&mut studio, 0, ImagePlace::Free { x, y, width });
    let from = middle(&mut studio);
    drag(&mut studio, from, (0.347, 0.004), NONE);
    assert_eq!(lines(&mut studio), [Some(1920.), Some(540.)]);
    let snapped = images(&mut studio)[0].place;
    let ImagePlace::Free { x, y, .. } = snapped else {
        panic!("{snapped:?}");
    };
    assert!((x - 0.85).abs() < 1e-9 && (y - 0.5).abs() < 1e-9);
    let by = on_picture(&mut studio, 0.347, 0.004) - on_picture(&mut studio, 0., 0.);
    studio.hold(from + by, ALT);
    assert_eq!(lines(&mut studio), [None, None]);
    is_near(&mut studio, 0, [0.847, 0.504, 0.3]);
    studio.release(from);
    studio.end();
}

#[test]
fn arrows_move_an_image_a_little_and_with_shift_more() {
    needs_gpu!("arrows_move_an_image_a_little_and_with_shift_more");
    let (_recording, mut studio) = with_an_image(VideoAspect::Auto);
    let steps = undo_steps(&mut studio);
    let at = middle(&mut studio);
    studio.click(at, NONE);
    let across = |studio: &mut Studio| match images(studio)[0].place {
        ImagePlace::Free { x, .. } => (x - 0.5) * 1920.,
        other => panic!("{other:?}"),
    };
    studio.key("right");
    let little = across(&mut studio);
    studio.key("shift-right");
    let more = across(&mut studio) - little;
    assert!(
        (little - 2.).abs() < 0.01 && (more - 20.).abs() < 0.01,
        "{little} {more}"
    );
    assert_eq!(undo_steps(&mut studio), steps + 1);
    assert_eq!(studio.playback(|p, _| p.frame()), SEEN);
    studio.end();
}

#[test]
fn a_click_on_the_picture_picks_the_top_image_that_is_seen() {
    needs_gpu!("a_click_on_the_picture_picks_the_top_image_that_is_seen");
    let (recording, mut studio) = with_an_image(VideoAspect::Auto);
    let logo = beside(&recording, "logo.png");
    studio.apply([shows(logo.clone(), 30, 120), shows(logo, 100, 60)]);
    put(
        &mut studio,
        1,
        ImagePlace::Free {
            x: 0.75,
            y: 0.75,
            width: 0.5,
        },
    );
    let [under, over] = [0, 1].map(|i| item(&mut studio, i));
    select(&mut studio, &[]);
    let nothing = on_picture(&mut studio, 0.1, 0.9);
    studio.click(nothing, NONE);
    assert_eq!(selected(&mut studio), []);
    let both = on_picture(&mut studio, 0.6, 0.6);
    studio.click(both, NONE);
    assert_eq!(selected(&mut studio), [over], "not the one seen later");
    let one = on_picture(&mut studio, 0.3, 0.3);
    studio.click(one, NONE);
    assert_eq!(selected(&mut studio), [under]);
    assert_eq!(studio.playback(|p, _| p.frame()), SEEN, "it stays there");
    studio.end();
}

#[test]
fn an_image_that_fills_the_frame_goes_on_from_there() {
    needs_gpu!("an_image_that_fills_the_frame_goes_on_from_there");
    let (recording, mut studio) = with_an_image(VideoAspect::Auto);
    let square = white(&recording, "square.png", "90x90");
    studio.apply([shows(square, 30, 120)]);
    let id = item(&mut studio, 1);
    let sized = es_studio::ops::ImageReplace {
        id: images(&mut studio)[1].id.into(),
        path: beside(&recording, "square.png"),
        width: Some(90),
        height: Some(90),
    };
    studio.apply([Op::from(sized)]);
    put(&mut studio, 1, ImagePlace::Fill);
    select(&mut studio, &[id]);
    let from = on_picture(&mut studio, 0.5, 0.5);
    drag(&mut studio, from, (0., 0.2), ALT);
    studio.release(from);
    is_near(&mut studio, 1, [0.5, 0.7, 1.]);
    studio.key("ctrl-z");
    assert_eq!(images(&mut studio)[1].place, ImagePlace::Fill);

    // Its own corner is far under the picture, so the handle is at the edge of the pane.
    let from = on_picture(&mut studio, 1., 1.);
    drag(&mut studio, from, (-0.25, -0.4), ALT);
    studio.release(from);
    let ImagePlace::Free { width, .. } = images(&mut studio)[1].place else {
        panic!("it was not sized");
    };
    assert!(width < 0.9, "{width}");
    studio.end();
}

#[test]
fn an_image_dropped_on_the_picture_is_centred_where_it_falls() {
    needs_gpu!("an_image_dropped_on_the_picture_is_centred_where_it_falls");
    for aspect in SHAPES {
        let recording = dark();
        let logo = white(&recording, "logo.png", "160x90");
        let square = white(&recording, "square.webp", "90x90");
        let mut studio = Studio::open(&recording);
        studio.apply([style(0., aspect, VideoFit::Fit)]);
        go(&mut studio, 45);
        let steps = undo_steps(&mut studio);
        let position = on_picture(&mut studio, 0.3, 0.7);
        studio.move_to(position, false);
        studio.hold_files(position, &[logo, square]);
        studio.files(FileDropEvent::Submit { position });
        studio.until_added();
        assert_eq!(images(&mut studio)[0].at, crate::timeline_marks::frames(45));
        is_near(&mut studio, 0, [0.3, 0.7, 0.5]);
        is_near(&mut studio, 1, [0.3, 0.7, 0.5]);
        assert_eq!(undo_steps(&mut studio), steps + 1);
        assert_eq!(selected(&mut studio).len(), 2);
        studio.end();
    }
}
