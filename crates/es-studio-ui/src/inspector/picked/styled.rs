use super::{Item, PickedKnob};
use crate::timeline::kinds::PieceKind;
use crate::timeline::kinds::drawings::text_in;
use crate::window::{SHORT_SIDE, text_scale};
use es_anno::{StylePatch, Viewport};
use es_geom::Size;
use es_model::shape::FillStyle;
use es_model::studio::EditDocument;
use es_model::{
    AnnoShape, ArrowProps, HIGHLIGHTER_WIDTH_FACTOR, ShapeKind, Swatch, TextProps, Tool,
};
use es_studio::ops::{AnnotationSet, Op, TitleCardSet};

/// A drawing or the text of a title card. Sizes are given as on a page whose shorter side is 1080.
pub struct Styled {
    pub item: Item,
    page: Size,
    pub shape: AnnoShape,
}

#[derive(Debug, Clone)]
pub enum Patch {
    Style(StylePatch),
    Fill(FillStyle),
    Opacity(f64),
    Strength(f64),
}

pub fn chosen(kind: PieceKind, items: &[Item], doc: &EditDocument) -> Vec<Styled> {
    if kind == PieceKind::Titles {
        let side = f64::from(SHORT_SIDE);
        let cards = doc.title_cards.iter().map(|card| Styled {
            item: Item::TitleCard(card.id),
            page: Size::new(side, side),
            shape: AnnoShape::new(0., 0., ShapeKind::Text(card.text.clone())),
        });
        return cards.filter(|card| items.contains(&card.item)).collect();
    }
    let drawings = doc.annotations.iter();
    let drawings = drawings.filter(|a| items.contains(&Item::Annotation(a.id)));
    let drawings = drawings.filter_map(|a| {
        let source = doc.source(a.span.source)?;
        Some(Styled {
            item: Item::Annotation(a.id),
            page: Size::new(source.width.into(), source.height.into()),
            shape: a.shape.clone(),
        })
    });
    drawings.collect()
}

/// What all have that have any: `None` if none has it, `Some(None)` if they differ.
pub fn shared<T: PartialEq>(
    all: &[Styled],
    read: impl Fn(&Styled) -> Option<T>,
) -> Option<Option<T>> {
    let mut values = all.iter().filter_map(read);
    let first = values.next()?;
    Some(values.all(|value| value == first).then_some(first))
}

impl Styled {
    fn viewport(&self) -> Viewport {
        Viewport {
            image_size: self.page,
            ..Viewport::default()
        }
    }

    pub fn text(&self) -> Option<&TextProps> {
        text_in(&self.shape)
    }

    pub fn colour(&self) -> Option<Swatch> {
        self.shape.swatch().cloned()
    }

    pub fn fill(&self) -> Option<FillStyle> {
        match &self.shape.kind {
            ShapeKind::Geo(props) => Some(props.fill),
            _ => None,
        }
    }

    pub fn width(&self) -> Option<f64> {
        let is_line = self.shape.tool().supports_stroke_width();
        if !is_line || self.fill() == Some(FillStyle::Solid) {
            return None;
        }
        let width = match self.shape.tool() {
            Tool::Highlighter => self.shape.stroke_width() / HIGHLIGHTER_WIDTH_FACTOR,
            _ => self.shape.stroke_width(),
        };
        let width = self.viewport().slider_stroke_width(width);
        Some((width * 100.).round() / 100.)
    }

    pub fn line(&self) -> Option<&ArrowProps> {
        match &self.shape.kind {
            ShapeKind::Arrow(props) => Some(props),
            _ => None,
        }
    }

    pub fn arrow(&self) -> Option<&ArrowProps> {
        self.line().filter(|_| self.shape.tool() == Tool::Arrow)
    }

    pub fn text_size(&self) -> Option<f64> {
        let size = self.text()?.font_size / text_scale(self.page);
        Some((size * 100.).round() / 100.)
    }

    pub fn read(&self, knob: PickedKnob) -> Option<f64> {
        match knob {
            PickedKnob::DrawingOpacity => Some(self.shape.opacity),
            PickedKnob::TitleStrength => Some(self.text()?.fill.as_ref()?.alpha),
            _ => None,
        }
    }

    pub fn patched(&self, patch: &Patch) -> Option<Op> {
        let mut shape = self.shape.clone();
        match (patch, &mut shape.kind) {
            (Patch::Style(StylePatch::FontSize(size)), ShapeKind::Text(props)) => {
                props.font_size = size * text_scale(self.page);
            }
            (Patch::Style(style), _) => {
                let width = match style {
                    StylePatch::StrokeWidth(width) => self.viewport().page_stroke_width(*width),
                    _ => 0.,
                };
                style.apply_to_shape(&mut shape, width);
            }
            (Patch::Fill(fill), ShapeKind::Geo(props)) => props.fill = *fill,
            (Patch::Opacity(opacity), _) => shape.opacity = *opacity,
            (Patch::Strength(strength), ShapeKind::Text(props)) => {
                props.fill.as_mut()?.alpha = *strength;
            }
            _ => {}
        }
        if shape == self.shape {
            return None;
        }
        Some(match (self.item, &shape.kind) {
            (Item::TitleCard(id), ShapeKind::Text(props)) => TitleCardSet {
                text: Some(props.into()),
                ..TitleCardSet::new(id)
            }
            .into(),
            (Item::Annotation(id), _) => AnnotationSet {
                shape: Some((&shape).into()),
                ..AnnotationSet::new(id)
            }
            .into(),
            _ => return None,
        })
    }
}
