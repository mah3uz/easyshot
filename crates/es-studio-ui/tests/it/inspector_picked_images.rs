use crate::canvas_images::{is_near, item, put};
use crate::inspector::{last_step, tall, undo_steps};
use crate::inspector_picked_sounds::{select, slide, words};
use crate::recording::Recording;
use crate::sources::beside;
use crate::studio::{Studio, gpu};
use crate::timeline::long;
use crate::timeline_images::{images, shows};
use es_model::studio::{ImageId, ImagePlace, Ticks};
use es_studio::ops::{ImageSet, Op};
use es_studio_ui::inspector::{PickedKnob, Tab};
use gpui::Focusable;

macro_rules! needs_gpu {
    ($name:literal) => {
        if gpu($name).is_none() {
            return;
        }
    };
}

fn two_images() -> (Recording, Studio) {
    let recording = long(8);
    let mut studio = tall(&recording);
    let file = |name| beside(&recording, name);
    studio.apply([shows(file("a.png"), 30, 60), shows(file("b.png"), 60, 90)]);
    choose(&mut studio, &[0]);
    studio.inspector(|i, _, cx| i.show(Tab::Image, cx));
    (recording, studio)
}

fn choose(studio: &mut Studio, chosen: &[usize]) {
    let items: Vec<_> = chosen.iter().map(|i| item(studio, *i)).collect();
    select(studio, &items);
}

/// Two stops are the slider and its number.
fn after_the_size(studio: &mut Studio, tabs: usize, key: &'static str) {
    studio.inspector(|i, window, cx| {
        let focus = i.picked_slider(PickedKnob::ImageSize).focus_handle(cx);
        window.focus(&focus, cx);
    });
    for _ in 0..tabs {
        studio.key("tab");
    }
    studio.key(key);
}

const POSITION: usize = 2;
const FIT: usize = 3;

#[test]
fn a_slide_of_an_images_size_keeps_its_middle_and_is_one_step() {
    needs_gpu!("a_slide_of_an_images_size_keeps_its_middle_and_is_one_step");
    let (_recording, mut studio) = two_images();
    let place = |x, width| ImagePlace::Free { x, y: 0.25, width };
    put(&mut studio, 0, place(0.3, 0.5));
    let steps = undo_steps(&mut studio);
    assert_eq!(words(&mut studio, PickedKnob::ImageSize), "50%");
    slide(&mut studio, PickedKnob::ImageSize, &[0.1, 0.4, 0.2]);
    let width = 0.02 + 0.2 * 0.98;
    is_near(&mut studio, 0, [0.3, 0.25, width]);
    assert_eq!(undo_steps(&mut studio), steps + 1);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Resize Image"));
    is_near(&mut studio, 1, [0.5, 0.5, 0.5]);
    put(&mut studio, 0, place(0.3, 3.));
    assert_eq!(words(&mut studio, PickedKnob::ImageSize), "300%");
    slide(&mut studio, PickedKnob::ImageSize, &[0.7, 0.5, 0.1]);
    is_near(&mut studio, 0, [0.3, 0.25, 0.02 + 0.1 * 3.98]);
    studio.end();
}

#[test]
fn images_that_differ_say_mixed_and_get_one_value() {
    needs_gpu!("images_that_differ_say_mixed_and_get_one_value");
    let (_recording, mut studio) = two_images();
    let set = |id: ImageId| ImageSet {
        opacity: Some(0.4),
        corners: Some(0.1),
        fade_in: Ticks::from_seconds(1.),
        place: Some(ImagePlace::Fit),
        ..ImageSet::new(id)
    };
    let first = images(&mut studio)[0].id;
    studio.apply([Op::from(set(first))]);
    assert_eq!(words(&mut studio, PickedKnob::ImageOpacity), "40%");
    choose(&mut studio, &[0, 1]);
    for knob in [
        PickedKnob::ImageSize,
        PickedKnob::ImageOpacity,
        PickedKnob::ImageCorners,
        PickedKnob::ImageFadeIn,
    ] {
        assert_eq!(words(&mut studio, knob), "Mixed", "{knob:?}");
    }
    assert_ne!(words(&mut studio, PickedKnob::ImageFadeOut), "Mixed");
    slide(&mut studio, PickedKnob::ImageOpacity, &[0.9, 0.5]);
    let half = |studio: &mut Studio| {
        images(studio)
            .iter()
            .all(|i| (i.opacity - 0.5).abs() < 0.02)
    };
    assert!(half(&mut studio));
    assert_ne!(words(&mut studio, PickedKnob::ImageOpacity), "Mixed");

    slide(&mut studio, PickedKnob::ImageFadeOut, &[0.2, 0.9]);
    let fades: Vec<f64> = images(&mut studio)
        .iter()
        .map(|i| i.fade_out.to_seconds())
        .collect();
    let room = [2. - 1., 3. - 0.2];
    let is_near = fades.iter().zip(room).all(|(a, b)| (a - b).abs() < 0.001);
    assert!(is_near, "each as far as it has room: {fades:?}");
    studio.end();
}

#[test]
fn chosen_images_are_put_in_a_place_and_fitted_in_the_frame() {
    needs_gpu!("chosen_images_are_put_in_a_place_and_fitted_in_the_frame");
    let (_recording, mut studio) = two_images();
    choose(&mut studio, &[0, 1]);
    let steps = undo_steps(&mut studio);
    after_the_size(&mut studio, POSITION, "up");
    is_near(&mut studio, 0, [0.5, 0.25, 0.5]);
    studio.key("left");
    is_near(&mut studio, 0, [0.25, 0.25, 0.5]);
    is_near(&mut studio, 1, [0.25, 0.25, 0.5]);
    assert_eq!(undo_steps(&mut studio), steps + 2);
    assert_eq!(last_step(&mut studio).as_deref(), Some("Move Image"));

    after_the_size(&mut studio, FIT, "right");
    let places = |studio: &mut Studio| images(studio).iter().map(|i| i.place).collect::<Vec<_>>();
    assert_eq!(places(&mut studio), [ImagePlace::Fit; 2]);
    studio.key("right");
    assert_eq!(places(&mut studio), [ImagePlace::Fill; 2]);
    studio.end();
}

#[test]
fn a_chosen_image_goes_over_another_from_the_panel() {
    needs_gpu!("a_chosen_image_goes_over_another_from_the_panel");
    let (_recording, mut studio) = two_images();
    let [first, second] = [0, 1].map(|i| images(&mut studio)[i].id);
    // The size, the position, the fit and four sliders with a number each.
    after_the_size(&mut studio, FIT + 9, "enter");
    let order: Vec<_> = images(&mut studio).iter().map(|i| i.id).collect();
    assert_eq!(order, [second, first]);
    let label = last_step(&mut studio);
    assert_eq!(label.as_deref(), Some("Bring Image Forward"));
    studio.end();
}
