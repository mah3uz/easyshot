use crate::error::ComposeError;
use es_anno::{DrawItem, DrawList};
use es_geom::{BezPath, Cap, FillRule, Join, Point, Rgba};
use es_model::studio::SourceId;
use kurbo::{Line, RoundedRect, Shape, Stroke, StrokeOpts};

/// `pixels` are premultiplied RGBA in rows without padding.
#[derive(Debug, Clone, Copy)]
pub struct CursorPicture<'a> {
    pub source: SourceId,
    pub shape: &'a str,
    pub width: u32,
    pub height: u32,
    pub hotspot: Point,
    pub pixels: &'a [u8],
}

impl CursorPicture<'_> {
    pub(crate) fn check(&self, max_side: u32) -> Result<(), ComposeError> {
        if self.width == 0 || self.height == 0 {
            return Err(ComposeError::BadPicture("the cursor is empty"));
        }
        if self.width > max_side || self.height > max_side {
            return Err(ComposeError::BadPicture("the cursor is too large"));
        }
        if self.pixels.len() as u64 != u64::from(self.width) * u64::from(self.height) * 4 {
            return Err(ComposeError::BadPicture("the cursor has the wrong length"));
        }
        if !self.hotspot.is_finite() {
            return Err(ComposeError::NotFinite);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum BuiltIn {
    Arrow,
    Hand,
}

pub(crate) const GRID: f64 = 24.0;
const OUTLINE: f64 = 1.15;
const ROUNDING: f64 = 0.4;
const BLACK: Rgba = Rgba::new(0.0, 0.0, 0.0, 1.0);
const WHITE: Rgba = Rgba::new(1.0, 1.0, 1.0, 1.0);

impl BuiltIn {
    pub fn named(shape: &str) -> Self {
        match shape {
            "pointer" => Self::Hand,
            _ => Self::Arrow,
        }
    }

    pub fn draw_list(self) -> DrawList {
        let (parts, creases) = match self {
            Self::Arrow => (vec![arrow()], Vec::new()),
            Self::Hand => hand(),
        };
        let mut outline = BezPath::new();
        for part in &parts {
            let style = Stroke::new(2.0 * (ROUNDING + OUTLINE));
            outline.extend(kurbo::stroke(
                part.iter(),
                &style,
                &StrokeOpts::default(),
                0.01,
            ));
        }
        // Text is the one item the renderer gives a soft shadow, which keeps the outline on white.
        let mut items = vec![DrawItem::Text {
            glyphs: outline,
            color: WHITE,
            underline: Vec::new(),
        }];
        for path in parts {
            items.push(DrawItem::Fill {
                path: path.clone(),
                color: BLACK,
                rule: FillRule::NonZero,
            });
            items.push(stroke(path, BLACK, 2.0 * ROUNDING));
        }
        let creases = creases.into_iter().map(|line| line.to_path(0.01));
        items.extend(creases.map(|path| stroke(path, WHITE, 0.75)));
        DrawList { items }
    }
}

fn stroke(path: BezPath, color: Rgba, width: f64) -> DrawItem {
    DrawItem::Stroke {
        path,
        color,
        width,
        cap: Cap::Round,
        join: Join::Round,
        dash: None,
    }
}

fn arrow() -> BezPath {
    let points = [
        (0.3, 0.6),
        (0.3, 15.6),
        (3.8, 12.5),
        (6.2, 17.7),
        (8.2, 16.8),
        (5.9, 11.6),
        (10.6, 11.3),
    ];
    let mut path = BezPath::new();
    path.move_to(points[0]);
    for point in &points[1..] {
        path.line_to(*point);
    }
    path.close_path();
    path
}

fn hand() -> (Vec<BezPath>, Vec<Line>) {
    let finger =
        |x: f64, top: f64| RoundedRect::new(x - 1.2, top, x + 1.2, 13.0, 1.2).to_path(0.01);
    let palm = RoundedRect::new(-1.2, 9.5, 10.1, 17.2, (0.0, 0.0, 4.2, 3.8)).to_path(0.01);
    let thumb = {
        let along = Line::new((-3.7, 10.1), (0.4, 14.2));
        let style = Stroke::new(2.2);
        kurbo::stroke(
            along.path_elements(0.01),
            &style,
            &StrokeOpts::default(),
            0.01,
        )
    };
    let parts = vec![
        finger(0.0, 0.3),
        finger(3.0, 6.3),
        finger(6.0, 6.8),
        finger(8.9, 7.7),
        palm,
        thumb,
    ];
    let creases = [(1.5, 7.6), (4.5, 7.6), (7.45, 8.4)]
        .map(|(x, top)| Line::new((x, top), (x, 11.6)))
        .to_vec();
    (parts, creases)
}
