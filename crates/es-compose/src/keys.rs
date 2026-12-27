use crate::captions::fill;
use es_anno::{BundledText, DrawItem, DrawList};
use es_geom::{BezPath, FillRule, Rgba, Size};
use es_model::shape::TextProps;
use kurbo::{Affine, RoundedRect, Shape};

const FONT: f64 = 0.4;
const PAD: f64 = 0.34;
const GAP: f64 = 0.12;
const RADIUS: f64 = 0.24;
const EDGE: f64 = 0.02;
const WIDEST: f64 = 0.94;
const PANEL: Rgba = Rgba::new(0.07, 0.07, 0.08, 0.92);
const RIM: Rgba = Rgba::new(1.0, 1.0, 1.0, 0.2);
const INK: Rgba = Rgba::new(1.0, 1.0, 1.0, 0.96);

pub(crate) struct Keys {
    pub shown: Vec<String>,
    pub size: Size,
    height: f64,
    chips: Vec<(BezPath, f64)>,
    middle: f64,
}

impl Keys {
    pub fn new(keys: &[String], height: f64, canvas_width: u32, text: &BundledText) -> Self {
        let glyphs = |key: &str| {
            let layout = text.layout(&TextProps {
                text: key.to_owned(),
                font_size: height * FONT,
                is_bold: false,
                ..TextProps::default()
            });
            text.outline_part(&layout, |_| true)
        };
        let room = f64::from(canvas_width) * WIDEST;
        let mut width = -height * GAP;
        let mut chips = Vec::new();
        for key in keys.iter().rev() {
            let name = glyphs(key);
            let chip = (name.bounding_box().width() + 2.0 * PAD * height).max(height);
            let wider = width + height * GAP + chip;
            if wider > room && !chips.is_empty() {
                break;
            }
            width = wider;
            chips.push((name, chip));
        }
        chips.reverse();
        Self {
            shown: keys[keys.len() - chips.len()..].to_vec(),
            size: Size::new(width.max(0.0), height),
            height,
            chips,
            middle: glyphs("H").bounding_box().center().y,
        }
    }

    pub fn fit(&self, canvas_width: u32) -> f64 {
        (f64::from(canvas_width) * WIDEST / self.size.width).min(1.0)
    }

    pub fn draw_list(&self) -> DrawList {
        let h = self.height;
        let mut items = Vec::new();
        let mut x = 0.0;
        for (name, width) in &self.chips {
            let chip = RoundedRect::new(x, 0.0, x + width, h, h * RADIUS);
            let inner = RoundedRect::from_rect(
                chip.rect().inflate(-h * EDGE, -h * EDGE),
                h * (RADIUS - EDGE),
            );
            let ink = name.bounding_box().center().x;
            items.push(fill(chip.to_path(0.05), PANEL));
            let mut rim = chip.to_path(0.05);
            rim.extend(inner.path_elements(0.05));
            items.push(DrawItem::Fill {
                path: rim,
                color: RIM,
                rule: FillRule::EvenOdd,
            });
            let to_middle = Affine::translate((x + width / 2.0 - ink, h / 2.0 - self.middle));
            items.push(fill(to_middle * name.clone(), INK));
            x += width + h * GAP;
        }
        DrawList { items }
    }
}
