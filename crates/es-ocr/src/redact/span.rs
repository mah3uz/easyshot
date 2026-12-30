use std::ops::Range;

/// How far an estimated edge moves outwards, in letters of average width: more than the
/// estimates below miss by in common fonts.
const MARGIN_LETTERS: f64 = 1.0;

/// Where the bytes `hit` of `word` lie across its width, from 0 to 1. The font is unknown, so an
/// edge inside the word is the outer of a fixed-width and a proportional estimate, plus a margin.
pub(super) fn across(word: &str, hit: &Range<usize>) -> (f64, f64) {
    let margin = MARGIN_LETTERS / word.chars().count().max(1) as f64;
    let from = if hit.start == 0 {
        0.0
    } else {
        let (fixed, proportional) = share_before(word, hit.start);
        (fixed.min(proportional) - margin).max(0.0)
    };
    let to = if hit.end >= word.len() {
        1.0
    } else {
        let (fixed, proportional) = share_before(word, hit.end);
        (fixed.max(proportional) + margin).min(1.0)
    };
    (from, to)
}

fn share_before(word: &str, at: usize) -> (f64, f64) {
    let letters = |s: &str| s.chars().count() as f64;
    let width = |s: &str| s.chars().map(typical_width).sum::<f64>();
    (
        letters(&word[..at]) / letters(word),
        width(&word[..at]) / width(word),
    )
}

/// Advance in ems of a letter in a typical proportional font.
fn typical_width(c: char) -> f64 {
    match c {
        'i' | 'l' | 'j' | 'I' | '|' | '!' | '.' | ',' | ':' | ';' | '\'' | '`' => 0.28,
        'f' | 't' | 'r' | '(' | ')' | '[' | ']' | '{' | '}' | '/' | '\\' | '-' | '"' => 0.37,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 0.88,
        c if c.is_uppercase() => 0.68,
        _ => 0.56,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edges(before: &str, secret: &str, after: &str) -> (f64, f64) {
        let word = format!("{before}{secret}{after}");
        across(&word, &(before.len()..before.len() + secret.len()))
    }

    #[test]
    fn a_wide_value_after_a_narrow_label_is_covered_from_its_first_letter() {
        // Measured in Liberation Sans.
        let (from, to) = edges("token=", "kf9Q2xT7bLm4Zr8WcVn3", "");
        assert!(from < 0.208, "{from}");
        assert!(from > 0.208 - 0.12, "the label stays readable: {from}");
        assert_eq!(to, 1.0);
    }

    #[test]
    fn a_wide_value_before_narrow_text_is_covered_to_its_last_letter() {
        // Measured in Liberation Sans.
        let (from, to) = edges("", "WMQ7WMGO", ",till");
        assert_eq!(from, 0.0);
        assert!(to > 0.841, "{to}");
    }

    #[test]
    fn a_fixed_width_font_is_covered_too() {
        let (from, to) = edges("WWWW=", "illicit1", ")");
        assert!(from < 5.0 / 14.0, "{from}");
        assert!(to > 13.0 / 14.0, "{to}");
    }

    #[test]
    fn a_whole_word_is_covered_exactly() {
        assert_eq!(edges("", "hunter2", ""), (0.0, 1.0));
    }
}
