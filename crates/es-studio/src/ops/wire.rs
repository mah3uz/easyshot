use es_geom::Rgba;
use es_model::Swatch;
use es_model::background::BackgroundColor;
use es_model::studio::{FrameRate, ItemId, SourceId, SourceSpan, SourceTime, Ticks, UnitRect};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;
use std::str::FromStr;

pub trait Wire<T> {
    fn wire(value: &T) -> Self;
    fn value(self) -> T;
}

impl<T: Clone> Wire<T> for T {
    fn wire(value: &T) -> T {
        value.clone()
    }
    fn value(self) -> T {
        self
    }
}

macro_rules! adapters {
    ($($name:ident, $as:ident => $schema:ty;)*) => {$(
        pub struct $name<$as>(PhantomData<$as>);

        impl<$as: JsonSchema> JsonSchema for $name<$as> {
            fn inline_schema() -> bool {
                <$schema>::inline_schema()
            }
            fn schema_name() -> Cow<'static, str> {
                <$schema>::schema_name()
            }
            fn schema_id() -> Cow<'static, str> {
                <$schema>::schema_id()
            }
            fn json_schema(generator: &mut SchemaGenerator) -> Schema {
                <$schema>::json_schema(generator)
            }
        }
    )*};
}

adapters! {
    As, W => W;
    Given, W => W;
    OrNull, W => Option<W>;
    Nullable, W => Option<W>;
}

impl<W> As<W> {
    pub fn serialize<T, S: Serializer>(value: &T, s: S) -> Result<S::Ok, S::Error>
    where
        W: Wire<T> + Serialize,
    {
        W::wire(value).serialize(s)
    }

    pub fn deserialize<'de, T, D: Deserializer<'de>>(d: D) -> Result<T, D::Error>
    where
        W: Wire<T> + Deserialize<'de>,
    {
        W::deserialize(d).map(W::value)
    }
}

/// A field that may be left out, but not be null: null would look like a way to clear it.
impl<W> Given<W> {
    pub fn serialize<T, S: Serializer>(value: &Option<T>, s: S) -> Result<S::Ok, S::Error>
    where
        W: Wire<T> + Serialize,
    {
        value.as_ref().map(W::wire).serialize(s)
    }

    pub fn deserialize<'de, T, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error>
    where
        W: Wire<T> + Deserialize<'de>,
    {
        W::deserialize(d).map(|w| Some(w.value()))
    }
}

impl<W> OrNull<W> {
    pub fn serialize<T, S: Serializer>(value: &Option<T>, s: S) -> Result<S::Ok, S::Error>
    where
        W: Wire<T> + Serialize,
    {
        value.as_ref().map(W::wire).serialize(s)
    }

    pub fn deserialize<'de, T, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error>
    where
        W: Wire<T> + Deserialize<'de>,
    {
        Option::<W>::deserialize(d).map(|w| w.map(W::value))
    }
}

impl<W> Nullable<W> {
    pub fn serialize<T, S: Serializer>(value: &Option<Option<T>>, s: S) -> Result<S::Ok, S::Error>
    where
        W: Wire<T> + Serialize,
    {
        value.iter().flatten().next().map(W::wire).serialize(s)
    }

    pub fn deserialize<'de, T, D: Deserializer<'de>>(d: D) -> Result<Option<Option<T>>, D::Error>
    where
        W: Wire<T> + Deserialize<'de>,
    {
        OrNull::<W>::deserialize(d).map(Some)
    }
}

pub struct List<W>(Vec<W>);

impl<W: Serialize> Serialize for List<W> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

impl<'de, W: Deserialize<'de>> Deserialize<'de> for List<W> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Vec::deserialize(d).map(List)
    }
}

impl<W: JsonSchema> JsonSchema for List<W> {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        Vec::<W>::schema_name()
    }
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        Vec::<W>::json_schema(generator)
    }
}

impl<T, W: Wire<T>> Wire<Vec<T>> for List<W> {
    fn wire(value: &Vec<T>) -> Self {
        List(value.iter().map(W::wire).collect())
    }
    fn value(self) -> Vec<T> {
        self.0.into_iter().map(W::value).collect()
    }
}

pub struct Secs(Ticks);

impl Wire<Ticks> for Secs {
    fn wire(value: &Ticks) -> Self {
        Secs(*value)
    }
    fn value(self) -> Ticks {
        self.0
    }
}

impl Serialize for Secs {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.to_seconds().serialize(s)
    }
}

impl<'de> Deserialize<'de> for Secs {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let seconds = f64::deserialize(d)?;
        Ticks::from_seconds(seconds).map(Secs).ok_or_else(|| {
            let max = Ticks::MAX.to_seconds();
            D::Error::custom(format!(
                "{seconds} is too far away; use seconds, up to {max}"
            ))
        })
    }
}

impl JsonSchema for Secs {
    fn schema_name() -> Cow<'static, str> {
        "Seconds".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let max = Ticks::MAX.to_seconds();
        json_schema!({
            "type": "number",
            "description": "Seconds, rounded to three decimals.",
            "minimum": -max,
            "maximum": max,
        })
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "Rectangle")]
pub struct Rect([f64; 4]);

impl Wire<UnitRect> for Rect {
    fn wire(r: &UnitRect) -> Self {
        Rect([r.x, r.y, r.w, r.h])
    }
    fn value(self) -> UnitRect {
        let [x, y, w, h] = self.0;
        UnitRect { x, y, w, h }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Hex([u8; 4]);

impl Hex {
    fn of(channels: [f64; 4]) -> Hex {
        Hex(channels.map(|c| (c * 255.0).round() as u8))
    }

    fn channels(self) -> [f64; 4] {
        self.0.map(|c| f64::from(c) / 255.0)
    }
}

impl FromStr for Hex {
    type Err = String;
    fn from_str(text: &str) -> Result<Hex, String> {
        let digits = text
            .strip_prefix('#')
            .filter(|d| matches!(d.len(), 6 | 8) && d.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|d| Some((d.len(), u32::from_str_radix(d, 16).ok()?)));
        match digits {
            Some((6, rgb)) => Ok(Hex((rgb << 8 | 0xff).to_be_bytes())),
            Some((_, rgba)) => Ok(Hex(rgba.to_be_bytes())),
            None => Err(format!(
                "{text:?} is not a colour; use #rrggbb or #rrggbbaa"
            )),
        }
    }
}

impl fmt::Display for Hex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b, a] = self.0;
        write!(f, "#{r:02x}{g:02x}{b:02x}")?;
        if a == 255 {
            Ok(())
        } else {
            write!(f, "{a:02x}")
        }
    }
}

impl Serialize for Hex {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?.parse().map_err(D::Error::custom)
    }
}

impl JsonSchema for Hex {
    fn schema_name() -> Cow<'static, str> {
        "Colour".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "description": "#rrggbb or #rrggbbaa",
            "pattern": "^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$",
        })
    }
}

impl Wire<Rgba> for Hex {
    fn wire(c: &Rgba) -> Self {
        Hex::of([c.r, c.g, c.b, c.a].map(f64::from))
    }
    fn value(self) -> Rgba {
        let [r, g, b, a] = self.channels().map(|c| c as f32);
        Rgba::new(r, g, b, a)
    }
}

impl Wire<Swatch> for Hex {
    fn wire(c: &Swatch) -> Self {
        Hex::of([c.red, c.green, c.blue, c.alpha])
    }
    fn value(self) -> Swatch {
        let named = Swatch::palette().into_iter().find(|c| Hex::wire(c) == self);
        let [r, g, b, a] = self.0;
        named.unwrap_or_else(|| Swatch::custom(r, g, b, a))
    }
}

impl Wire<BackgroundColor> for Hex {
    fn wire(c: &BackgroundColor) -> Self {
        Hex::of([c.red, c.green, c.blue, c.alpha])
    }
    fn value(self) -> BackgroundColor {
        let named = BackgroundColor::plain_presets()
            .into_iter()
            .find(|c| Hex::wire(c) == self);
        let [r, g, b, alpha] = self.channels();
        named.unwrap_or_else(|| BackgroundColor {
            alpha,
            ..BackgroundColor::custom(r, g, b)
        })
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Fraction {
    num: u32,
    den: u32,
}

#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "Fraction", into = "Fraction")]
#[schemars(rename = "FrameRate")]
pub struct Fps(FrameRate);

impl TryFrom<Fraction> for Fps {
    type Error = es_model::studio::InvalidFrameRate;
    fn try_from(f: Fraction) -> Result<Self, Self::Error> {
        FrameRate::new(f.num, f.den).map(Fps)
    }
}

impl From<Fps> for Fraction {
    fn from(Fps(fps): Fps) -> Self {
        Fraction {
            num: fps.num(),
            den: fps.den(),
        }
    }
}

impl Wire<FrameRate> for Fps {
    fn wire(value: &FrameRate) -> Self {
        Fps(*value)
    }
    fn value(self) -> FrameRate {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ref<I> {
    Id(I),
    Name(String),
}

impl<I: ItemId> From<I> for Ref<I> {
    fn from(id: I) -> Self {
        Ref::Id(id)
    }
}

impl<I: ItemId> fmt::Display for Ref<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ref::Id(id) => id.fmt(f),
            Ref::Name(name) => f.write_str(name),
        }
    }
}

impl<I: ItemId> Serialize for Ref<I> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de, I: ItemId + FromStr> Deserialize<'de> for Ref<I> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Ok(text.parse().map_or(Ref::Name(text), Ref::Id))
    }
}

impl<I: ItemId> JsonSchema for Ref<I> {
    fn schema_name() -> Cow<'static, str> {
        format!("{}_ref", I::PREFIX).into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let description = format!(
            "An id like {}_3, or the \"as\" name given earlier in the batch.",
            I::PREFIX
        );
        json_schema!({ "type": "string", "description": description })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Moment {
    pub source: Ref<SourceId>,
    #[serde(with = "As::<Secs>")]
    pub at: Ticks,
}

impl From<SourceTime> for Moment {
    fn from(t: SourceTime) -> Self {
        Moment {
            source: t.source.into(),
            at: t.at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub source: Ref<SourceId>,
    #[serde(with = "As::<Secs>")]
    pub start: Ticks,
    #[serde(with = "As::<Secs>")]
    pub end: Ticks,
}

impl From<SourceSpan> for Span {
    fn from(s: SourceSpan) -> Self {
        Span {
            source: s.source.into(),
            start: s.start,
            end: s.end,
        }
    }
}

/// Times in the finished video, not in a source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OutputSpan {
    #[serde(with = "As::<Secs>")]
    pub start: Ticks,
    #[serde(with = "As::<Secs>")]
    pub end: Ticks,
}
