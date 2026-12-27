use es_anno::{BundledText, DrawItem, DrawList};
use es_geom::{BezPath, Cap, FillRule, Join, Point, Rgba, Size};
use es_model::background::Alignment;
use es_model::shape::{TextAlign, TextProps};
use es_model::studio::{Anchor, CaptionLayer, CaptionWord};
use es_text::TextLayout;
use kurbo::{RoundedRect, Shape};
use std::ops::Range;
use std::sync::Arc;

const PAD_X: f64 = 0.5;
const PAD_Y: f64 = 0.16;
const RADIUS: f64 = 0.28;
const OUTLINE: f64 = 0.13;
const OUTLINE_ALPHA: f32 = 0.85;
const WIDEST: f64 = 0.94;

pub(crate) struct Caption<'a> {
    layer: &'a CaptionLayer,
    spoken: Vec<Range<usize>>,
    layout: Arc<TextLayout>,
}

impl<'a> Caption<'a> {
    pub fn new(layer: &'a CaptionLayer, text: &BundledText) -> Self {
        let (words, spoken) = joined(&layer.lines);
        let layout = text.layout(&TextProps {
            text: words,
            font_size: layer.font_size,
            font_family: layer.font_family.clone(),
            align: TextAlign::Middle,
            ..TextProps::default()
        });
        Self {
            layer,
            spoken,
            layout,
        }
    }

    pub fn size(&self) -> Size {
        self.layout.size
    }

    pub fn padding(&self) -> (f64, f64) {
        (self.layer.font_size * PAD_X, self.layer.font_size * PAD_Y)
    }

    pub fn fit(&self, canvas_width: u32) -> f64 {
        let width = self.layout.size.width + 2.0 * self.padding().0;
        (f64::from(canvas_width) * WIDEST / width).min(1.0)
    }

    pub fn content(&self) -> CaptionLayer {
        CaptionLayer {
            anchor: Anchor {
                point: Point::ZERO,
                at: Alignment::Center,
            },
            opacity: 1.0,
            ..self.layer.clone()
        }
    }

    pub fn draw_list(&self, text: &BundledText) -> DrawList {
        let layer = self.layer;
        let glyphs = |keep: &dyn Fn(usize) -> bool| text.outline_part(&self.layout, keep);
        if self.layout.glyphs.is_empty() {
            return DrawList::default();
        }
        let behind = if layer.background.a > 0.0 {
            fill(self.panel(), layer.background)
        } else {
            DrawItem::Stroke {
                path: glyphs(&|_| true),
                color: outline_color(layer.color),
                width: layer.font_size * OUTLINE,
                cap: Cap::Round,
                join: Join::Round,
                dash: None,
            }
        };
        let is_spoken = |at: usize| self.spoken.iter().any(|word| word.contains(&at));
        DrawList {
            items: vec![
                behind,
                fill(glyphs(&|at| !is_spoken(at)), layer.color),
                fill(glyphs(&is_spoken), layer.spoken_color),
            ],
        }
    }

    fn panel(&self) -> BezPath {
        let (x, y) = self.padding();
        let panel = self.layout.size.to_rect().inflate(x, y);
        RoundedRect::from_rect(panel, self.layer.font_size * RADIUS).to_path(0.05)
    }
}

pub(crate) fn fill(path: BezPath, color: Rgba) -> DrawItem {
    DrawItem::Fill {
        path,
        color,
        rule: FillRule::NonZero,
    }
}

fn outline_color(text: Rgba) -> Rgba {
    let light = 0.2126 * text.r + 0.7152 * text.g + 0.0722 * text.b > 0.5;
    let shade = if light { 0.0 } else { 1.0 };
    Rgba::new(shade, shade, shade, OUTLINE_ALPHA * text.a)
}

fn joined(lines: &[Vec<CaptionWord>]) -> (String, Vec<Range<usize>>) {
    let mut text = String::new();
    let mut spoken = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            text.push('\n');
        }
        for (j, word) in line.iter().enumerate() {
            let unspaced = |c: Option<char>| c.is_some_and(is_unspaced);
            if j > 0 && !unspaced(text.chars().last()) && !unspaced(word.text.chars().next()) {
                text.push(' ');
            }
            let from = text.len();
            text.push_str(&word.text);
            if word.spoken {
                spoken.push(from..text.len());
            }
        }
    }
    (text, spoken)
}

/// Thai, Lao, Burmese, Khmer, Chinese and Japanese put no space between words.
fn is_unspaced(c: char) -> bool {
    matches!(u32::from(c),
        0x0E00..=0x0EFF | 0x1000..=0x109F | 0x1780..=0x17FF | 0x3000..=0x30FF
        | 0x31F0..=0x31FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
        | 0xFF01..=0xFF9F | 0x20000..=0x3FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(words: &[&str]) -> Vec<CaptionWord> {
        words
            .iter()
            .map(|w| CaptionWord {
                text: (*w).to_owned(),
                spoken: false,
            })
            .collect()
    }

    #[test]
    fn words_are_joined_as_their_script_writes_them() {
        for (words, text) in [
            (&["Hello", "again,", "world"][..], "Hello again, world"),
            (&["ভিডিওটি", "শেষ"], "ভিডিওটি শেষ"),
            (&["화면을", "녹화"], "화면을 녹화"),
            (&["画面", "を", "録画", "。"], "画面を録画。"),
            (&["บันทึก", "หน้าจอ"], "บันทึกหน้าจอ"),
            (&["GPU", "を", "使う"], "GPUを使う"),
        ] {
            assert_eq!(joined(&[line(words)]).0, text);
        }
    }

    #[test]
    fn the_spoken_word_is_found_on_its_own_line() {
        let mut lines = vec![line(&["one", "two"]), line(&["two", "three"])];
        lines[1][0].spoken = true;
        let (text, spoken) = joined(&lines);
        assert_eq!(text, "one two\ntwo three");
        assert_eq!(
            spoken,
            [text.rfind("two").map(|at| at..at + 3).expect("there")]
        );
    }
}
