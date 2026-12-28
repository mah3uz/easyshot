use crate::studio::with_images;
use crate::studio_check::{broken_from, one};
use es_model::studio::*;

fn ms(ms: i64) -> Ticks {
    Ticks::from_millis(ms)
}

fn broken(edit: impl FnOnce(&mut ImagePiece)) -> Vec<(String, Problem)> {
    broken_from(with_images(), |doc| edit(&mut doc.images[0]))
}

#[test]
fn an_image_has_a_time_in_the_video_and_lasts_as_long_as_the_shortest_clip() {
    let max = Ticks::MAX;
    for (path, value, min) in [
        ("images[0].at", Ticks(-1), Ticks::ZERO),
        ("images[0].at", max + Ticks(1), Ticks::ZERO),
        ("images[0].length", MIN_CLIP - Ticks(1), MIN_CLIP),
        ("images[0].length", Ticks(i64::MAX), MIN_CLIP),
    ] {
        let set = |image: &mut ImagePiece| match path {
            "images[0].at" => image.at = value,
            _ => image.length = value,
        };
        let problem = Problem::TimeOutOfRange { value, min, max };
        assert_eq!(broken(set), one(path, problem));
    }
}

#[test]
fn the_fades_of_an_image_fit_in_it() {
    let length = ms(3_000);
    let long = |fade_in, fade_out| {
        broken(|image| (image.fade_in, image.fade_out) = (ms(fade_in), ms(fade_out)))
    };
    let problem = || Problem::FadesTooLong { length };
    assert_eq!(long(3_001, 0), one("images[0].fade_in", problem()));
    assert_eq!(long(2_000, 1_001), one("images[0].fade_out", problem()));
}

#[test]
fn a_number_of_an_image_that_cannot_be_painted_is_refused() {
    type Edit = fn(&mut ImagePiece, f64);
    let numbers: [(&str, f64, f64, Edit); 5] = [
        ("opacity", 0.0, 1.0, |i, v| i.opacity = v),
        ("corners", 0.0, 0.5, |i, v| i.corners = v),
        ("place.x", 0.0, 1.0, |i, x| {
            let (y, width) = (0.5, 0.5);
            i.place = ImagePlace::Free { x, y, width };
        }),
        ("place.y", 0.0, 1.0, |i, y| {
            let (x, width) = (0.5, 0.5);
            i.place = ImagePlace::Free { x, y, width };
        }),
        ("place.width", 0.001, 4.0, |i, width| {
            let (x, y) = (0.5, 0.5);
            i.place = ImagePlace::Free { x, y, width };
        }),
    ];
    for (field, min, max, set) in numbers {
        for bad in [f64::NAN, f64::INFINITY, min - 0.001, max + 0.001] {
            let errors = broken(|image| set(image, bad));
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(errors[0].0, format!("images[0].{field}"));
        }
        let mut edges = with_images();
        for (image, edge) in edges.images.iter_mut().zip([min, max]) {
            set(image, edge);
        }
        assert_eq!(edges.check(), Ok(()), "{field}");
    }
    let (min, max) = (1.0, 32768.0);
    let problem = |value| Problem::NumberOutOfRange { value, min, max };
    assert_eq!(
        broken(|i| i.width = 0),
        one("images[0].width", problem(0.0))
    );
    assert_eq!(
        broken(|i| i.height = 32_769),
        one("images[0].height", problem(32_769.0))
    );
}

#[test]
fn an_image_of_any_shape_starts_out_sound() {
    for (width, height) in [(1, 32_768), (32_768, 1), (1080, 1920), (1920, 1080)] {
        for frame_ratio in [16.0 / 9.0, 9.0 / 16.0, 40.0, 0.025] {
            let mut doc = with_images();
            let id = doc.images[0].id;
            let size = (width, height);
            doc.images[0] = ImagePiece::new(id, "a.png".into(), size, ms(0), frame_ratio);
            assert_eq!(doc.check(), Ok(()), "{size:?} in {frame_ratio}");
        }
    }
}

#[test]
fn an_id_of_an_image_is_given_once() {
    let id = with_images().images[1].id;
    assert_eq!(
        broken_from(with_images(), |doc| doc.images[0].id = id),
        one("images[1].id", Problem::DuplicateId(id.to_string()))
    );
}
