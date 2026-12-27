#![allow(clippy::unwrap_used)]

use es_text::{FontFamily, TextEngine, TextStyle};
use kurbo::{Rect, Shape};

fn letter_and_mark(e: &mut TextEngine, text: &str, size: f64) -> (Rect, Rect) {
    let style = TextStyle {
        family: FontFamily::Pro,
        size,
        bold: false,
        ..TextStyle::default()
    };
    let layout = e.measure(text, &style, None);
    assert_eq!(layout.glyphs.len(), 2, "{text} must be a letter and a mark");
    let mut one = |i: usize| {
        let mut part = (*layout).clone();
        part.glyphs = vec![layout.glyphs[i].clone()];
        e.outline_part(&part, |_| true).bounding_box()
    };
    (one(0), one(1))
}

#[test]
fn a_combining_mark_is_centred_over_its_letter() {
    let mut e = TextEngine::bundled();
    for size in [24.0, 96.0] {
        for text in ["z\u{308}", "M\u{308}"] {
            let (letter, mark) = letter_and_mark(&mut e, text, size);
            let off = (mark.center().x - letter.center().x).abs();
            assert!(off < size * 0.03, "{text} at {size}: {off} px off centre");
        }
    }
}

#[test]
fn a_combining_mark_clears_the_top_of_a_tall_letter() {
    let mut e = TextEngine::bundled();
    for size in [24.0, 96.0] {
        for text in ["z\u{308}", "M\u{308}"] {
            let (letter, mark) = letter_and_mark(&mut e, text, size);
            assert!(mark.y1 < letter.y0, "{text} at {size}: {mark:?} {letter:?}");
        }
    }
}
