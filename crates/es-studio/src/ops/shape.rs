use super::change::Change;
use super::wire::{Given, Hex, List, Nullable};
use es_geom::PVec;
use es_model::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

changes! {
    PointChange of PVec {
        x: f64 = "Given::<f64>",
        y: f64 = "Given::<f64>",
        z: f64 = "Given::<f64>",
    }

    GeoChange of GeoProps {
        geo: GeoKind = "Given::<GeoKind>",
        w: f64 = "Given::<f64>",
        h: f64 = "Given::<f64>",
        #[serde(rename = "color")]
        swatch: Swatch = "Given::<Hex>",
        stroke_width: f64 = "Given::<f64>",
        fill: FillStyle = "Given::<FillStyle>",
        dash: DashStyle = "Given::<DashStyle>",
        corner_radius: f64 = "Given::<f64>",
    }

    DrawChange of DrawProps {
        points: Vec<PVec> = "Given::<List<PointChange>>",
        is_complete: bool = "Given::<bool>",
        is_pen: bool = "Given::<bool>",
        is_closed: bool = "Given::<bool>",
        #[serde(rename = "color")]
        swatch: Swatch = "Given::<Hex>",
        stroke_width: f64 = "Given::<f64>",
    }

    ArrowChange of ArrowProps {
        start: PointChange = "Given::<PointChange>",
        end: PointChange = "Given::<PointChange>",
        bend: f64 = "Given::<f64>",
        arrowhead_start: Arrowhead = "Given::<Arrowhead>",
        arrowhead_end: Arrowhead = "Given::<Arrowhead>",
        #[serde(rename = "color")]
        swatch: Swatch = "Given::<Hex>",
        stroke_width: f64 = "Given::<f64>",
        dash: DashStyle = "Given::<DashStyle>",
    }

    BorderChange of TextBorder {
        #[serde(rename = "color")]
        swatch: Swatch = "Given::<Hex>",
        width: f64 = "Given::<f64>",
    }

    TextChange of TextProps {
        text: String = "Given::<String>",
        #[serde(rename = "color")]
        swatch: Swatch = "Given::<Hex>",
        font_size: f64 = "Given::<f64>",
        font_family: FontFamily = "Given::<FontFamily>",
        is_bold: bool = "Given::<bool>",
        is_italic: bool = "Given::<bool>",
        is_underline: bool = "Given::<bool>",
        align: TextAlign = "Given::<TextAlign>",
        w: f64 = "Given::<f64>",
        auto_size: bool = "Given::<bool>",
        fill: Option<Swatch> = "Nullable::<Hex>",
        border: Option<TextBorder> = "Nullable::<BorderChange>",
        padding: f64 = "Given::<f64>",
    }

    RedactionChange of RedactionProps {
        kind: RedactionKind = "Given::<RedactionKind>",
        w: f64 = "Given::<f64>",
        h: f64 = "Given::<f64>",
        density: f64 = "Given::<f64>",
    }

    HighlightChange of HighlightProps {
        w: f64 = "Given::<f64>",
        h: f64 = "Given::<f64>",
    }

    HighlighterChange of HighlighterProps {
        points: Vec<PVec> = "Given::<List<PointChange>>",
        #[serde(rename = "color")]
        swatch: Swatch = "Given::<Hex>",
        stroke_width: f64 = "Given::<f64>",
    }

    NumberedChange of NumberedProps {
        value: u32 = "Given::<u32>",
        diameter: f64 = "Given::<f64>",
        #[serde(rename = "color")]
        swatch: Swatch = "Given::<Hex>",
    }

    ShapeChange of AnnoShape {
        id: AnnoShapeId = "Given::<AnnoShapeId>",
        x: f64 = "Given::<f64>",
        y: f64 = "Given::<f64>",
        rotation: f64 = "Given::<f64>",
        mirrored: bool = "Given::<bool>",
        opacity: f64 = "Given::<f64>",
        kind: KindChange = "Given::<KindChange>",
    }
}

from_default! {
    PointChange => PVec,
    BorderChange => TextBorder,
    TextChange => TextProps,
    ShapeChange => AnnoShape,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KindChange {
    Geo(GeoChange),
    Draw(DrawChange),
    Arrow(ArrowChange),
    Text(TextChange),
    Redaction(RedactionChange),
    Highlight(HighlightChange),
    Highlighter(HighlighterChange),
    Numbered(NumberedChange),
}

macro_rules! kinds {
    ($($kind:ident),*) => {
        impl Change<ShapeKind> for KindChange {
            fn apply(&self, to: &mut ShapeKind) {
                match self {$(
                    KindChange::$kind(change) => match to {
                        ShapeKind::$kind(props) => change.apply(props),
                        _ => {
                            let mut props = Default::default();
                            change.apply(&mut props);
                            *to = ShapeKind::$kind(props);
                        }
                    },
                )*}
            }
            fn of(value: &ShapeKind) -> Self {
                match value {
                    $(ShapeKind::$kind(props) => KindChange::$kind(Change::of(props)),)*
                }
            }
        }
    };
}

kinds!(
    Geo,
    Draw,
    Arrow,
    Text,
    Redaction,
    Highlight,
    Highlighter,
    Numbered
);
