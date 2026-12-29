use crate::window::SHORT_SIDE;
use es_model::Alignment;
use es_model::studio::{EditDocument, ImageId, ImagePiece, ImagePlace, UnitRect};
use es_studio::ops::{ImageSet, Op};
use es_studio::{frame_size, image_rect};

pub(crate) const LEAST_WIDTH: f64 = 0.02;
const HALF_A_PIXEL: f64 = 0.5 / 1080.;

/// The middles first: an image as wide as the frame is at the top, not in a corner of it.
const PLACES: [Alignment; 9] = [
    Alignment::Center,
    Alignment::Top,
    Alignment::Leading,
    Alignment::Trailing,
    Alignment::Bottom,
    Alignment::TopLeading,
    Alignment::TopTrailing,
    Alignment::BottomLeading,
    Alignment::BottomTrailing,
];

/// In parts of the frame, with what Fill cuts away: it goes on from there when it is moved or sized.
pub(crate) fn whole_of(image: &ImagePiece, doc: &EditDocument) -> UnitRect {
    let frame = frame_size(doc, SHORT_SIDE);
    let (seen, part) = image_rect(image, frame);
    let (width, height) = (f64::from(frame.0), f64::from(frame.1));
    let (w, h) = (
        seen.width() / width / part.w,
        seen.height() / height / part.h,
    );
    UnitRect {
        x: seen.x0 / width - part.x * w,
        y: seen.y0 / height - part.y * h,
        w,
        h,
    }
}

fn free(rect: UnitRect, width: f64) -> ImagePlace {
    ImagePlace::Free {
        x: rect.x + rect.w / 2.,
        y: rect.y + rect.h / 2.,
        width: width.clamp(ImagePlace::MIN_WIDTH, ImagePlace::MAX_WIDTH),
    }
}

pub(crate) fn put_in(rect: UnitRect) -> ImagePlace {
    free(rect, rect.w)
}

pub(crate) fn sized(image: &ImagePiece, doc: &EditDocument, width: f64) -> ImagePlace {
    free(whole_of(image, doc), width)
}

fn moved_to(rect: UnitRect, at: Alignment) -> UnitRect {
    UnitRect {
        x: (1. - rect.w) * at.x_factor(),
        y: (1. - rect.h) * at.y_factor(),
        ..rect
    }
}

fn is_there(rect: UnitRect, at: Alignment) -> bool {
    let there = moved_to(rect, at);
    (rect.x - there.x).abs() < HALF_A_PIXEL && (rect.y - there.y).abs() < HALF_A_PIXEL
}

pub(crate) fn aligned(image: &ImagePiece, doc: &EditDocument, at: Alignment) -> ImagePlace {
    let rect = whole_of(image, doc);
    match is_there(rect, at) {
        true => image.place,
        false => put_in(moved_to(rect, at)),
    }
}

pub(crate) fn alignment(image: &ImagePiece, doc: &EditDocument) -> Option<Alignment> {
    let rect = whole_of(image, doc);
    PLACES.into_iter().find(|at| is_there(rect, *at))
}

pub(crate) fn place_op(image: ImageId, place: ImagePlace) -> Op {
    let place = Some(place);
    ImageSet {
        place,
        ..ImageSet::new(image)
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use es_model::studio::{Ticks, VideoAspect};

    fn image((width, height): (u32, u32), place: ImagePlace) -> ImagePiece {
        let id: ImageId = "image_1".parse().unwrap_or_else(|_| panic!());
        let mut image = ImagePiece::new(id, "a.png".into(), (width, height), Ticks::ZERO, 1.);
        image.place = place;
        image
    }

    fn shaped(aspect: VideoAspect) -> EditDocument {
        let mut doc = EditDocument::default();
        doc.style.aspect = aspect;
        doc
    }

    fn is_near(got: UnitRect, [x, y, w, h]: [f64; 4]) {
        let away = [got.x - x, got.y - y, got.w - w, got.h - h];
        assert!(away.iter().all(|by| by.abs() < 0.002), "{got:?}");
    }

    #[test]
    fn a_filled_image_goes_on_with_all_of_it() {
        let square = image((400, 400), ImagePlace::Fill);
        let high = 16. / 9.;
        let wide = shaped(VideoAspect::SixteenNine);
        is_near(whole_of(&square, &wide), [0., (1. - high) / 2., 1., high]);
        let tall = shaped(VideoAspect::NineSixteen);
        is_near(whole_of(&square, &tall), [(1. - high) / 2., 0., high, 1.]);
        let left = image((400, 400), aligned(&square, &tall, Alignment::Leading));
        is_near(whole_of(&left, &tall), [0., 0., high, 1.]);
        assert_eq!(alignment(&left, &tall), Some(Alignment::Leading));
    }

    #[test]
    fn an_image_reads_back_the_place_it_was_put_in() {
        for aspect in [VideoAspect::SixteenNine, VideoAspect::NineSixteen] {
            let doc = shaped(aspect);
            for at in PLACES {
                let mut logo = image((300, 200), ImagePlace::Fit);
                logo.place = sized(&logo, &doc, 0.3);
                assert_eq!(alignment(&logo, &doc), Some(Alignment::Center));
                logo.place = aligned(&logo, &doc, at);
                assert_eq!(alignment(&logo, &doc), Some(at), "{aspect:?}");
                assert_eq!(aligned(&logo, &doc, at), logo.place);
            }
            let free = ImagePlace::Free {
                x: 0.4,
                y: 0.3,
                width: 0.3,
            };
            assert_eq!(alignment(&image((300, 200), free), &doc), None);
        }
        let fit = image((1600, 900), ImagePlace::Fit);
        let tall = shaped(VideoAspect::NineSixteen);
        assert_eq!(alignment(&fit, &tall), Some(Alignment::Center));
        let up = image((1600, 900), aligned(&fit, &tall, Alignment::TopLeading));
        assert_eq!(alignment(&up, &tall), Some(Alignment::Top));
    }
}
