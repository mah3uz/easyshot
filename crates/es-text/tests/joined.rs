#![allow(clippy::unwrap_used)]

use es_text::{FontFamily, TextEngine, TextLayout, TextStyle};
use kurbo::{Affine, Shape};

const BENGALI: [&str; 9] = ["গ্র", "প্র", "ক্র", "ত্র", "শ্রী", "র্ক", "ক্ষ", "জ্ঞ", "ন্দ্র"];
const DEVANAGARI: [&str; 9] = ["ग्र", "प्र", "क्र", "त्र", "श्री", "र्क", "क्ष", "ज्ञ", "न्द्र"];
const TAMIL: [&str; 2] = ["க்ஷ", "ஸ்ரீ"];

fn style(family: &str) -> TextStyle {
    TextStyle {
        family: FontFamily::System(family.into()),
        bold: false,
        ..TextStyle::default()
    }
}

fn shapes(e: &mut TextEngine, layout: &TextLayout) -> Vec<String> {
    (0..layout.glyphs.len())
        .map(|i| {
            let mut one = layout.clone();
            one.glyphs = vec![layout.glyphs[i].clone()];
            let path = e.outline_part(&one, |_| true);
            let corner = path.bounding_box().origin().to_vec2();
            (Affine::translate(-corner) * path).to_svg()
        })
        .collect()
}

fn assert_joined(family: &str, words: &[&str], bare: &str) {
    let mut e = TextEngine::installed();
    if !e.has_family(&FontFamily::System(family.into())) {
        eprintln!("skipped: {family} is not installed");
        return;
    }
    let s = style(family);
    let layout = e.measure(bare, &s, None);
    let hasanta = shapes(&mut e, &layout).pop().unwrap();
    assert!(!hasanta.is_empty(), "{family}: no hasanta to look for");
    for word in words {
        let layout = e.measure(word, &s, None);
        assert!(!layout.has_missing_glyphs(), "{family}: {word}");
        assert!(
            !shapes(&mut e, &layout).contains(&hasanta),
            "{family}: {word} shows a separate hasanta"
        );
    }
}

#[test]
fn bengali_conjuncts_show_no_separate_hasanta() {
    for family in ["Noto Sans Bengali", "Noto Serif Bengali", "SolaimanLipi"] {
        assert_joined(family, &BENGALI, "ক্");
    }
}

#[test]
fn devanagari_conjuncts_show_no_separate_hasanta() {
    for family in ["Noto Sans Devanagari", "Noto Serif Devanagari"] {
        assert_joined(family, &DEVANAGARI, "क्");
    }
}

#[test]
fn tamil_conjuncts_show_no_separate_pulli() {
    assert_joined("Noto Sans Tamil", &TAMIL, "க்");
}
