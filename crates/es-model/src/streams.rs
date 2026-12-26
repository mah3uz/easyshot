use crate::format::FormatKind;
use crate::recording::PressPhase;
use crate::studio::{Ticks, UnitRect};
use serde::de::value::{Error as LabelError, StrDeserializer};
use serde::de::{DeserializeOwned, IntoDeserializer};
use serde::{Deserialize, Serialize};

pub trait StreamRecord: Serialize + DeserializeOwned {
    const FILE: &'static str;
    const KIND: FormatKind;

    fn check(&self) -> Result<(), BadRecord>;
}

#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum BadRecord {
    #[error("{0} is outside any recording")]
    Time(Ticks),
    #[error("x and y must both be from 0 to 1")]
    Position,
    #[error("the window rectangle has no size")]
    WindowRect,
    #[error("a key that types text is stored only with Ctrl, Alt or Super held")]
    TypedText,
}

fn check_time(t: Ticks) -> Result<(), BadRecord> {
    if (Ticks::ZERO..=Ticks::MAX).contains(&t) {
        Ok(())
    } else {
        Err(BadRecord::Time(t))
    }
}

fn check_position(x: f64, y: f64) -> Result<(), BadRecord> {
    if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) {
        Ok(())
    } else {
        Err(BadRecord::Position)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointerRecord {
    pub t: Ticks,
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
}

impl StreamRecord for PointerRecord {
    const FILE: &'static str = "pointer.jsonl";
    const KIND: FormatKind = FormatKind::Pointer;

    fn check(&self) -> Result<(), BadRecord> {
        check_time(self.t)?;
        check_position(self.x, self.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClickRecord {
    pub t: Ticks,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    /// 0 left, 1 right, 2 middle, then the side buttons, as in `input.json`.
    pub button: u32,
    pub phase: PressPhase,
}

impl StreamRecord for ClickRecord {
    const FILE: &'static str = "clicks.jsonl";
    const KIND: FormatKind = FormatKind::Clicks;

    fn check(&self) -> Result<(), BadRecord> {
        check_time(self.t)?;
        match (self.x, self.y) {
            (None, None) => Ok(()),
            (Some(x), Some(y)) => check_position(x, y),
            _ => Err(BadRecord::Position),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Super,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[rustfmt::skip]
pub enum KeyName {
    Esc, Backspace, Tab, Enter, Insert, Delete,
    Home, End, PageUp, PageDown, Up, Down, Left, Right,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    #[serde(rename = "0")] Digit0,
    #[serde(rename = "1")] Digit1,
    #[serde(rename = "2")] Digit2,
    #[serde(rename = "3")] Digit3,
    #[serde(rename = "4")] Digit4,
    #[serde(rename = "5")] Digit5,
    #[serde(rename = "6")] Digit6,
    #[serde(rename = "7")] Digit7,
    #[serde(rename = "8")] Digit8,
    #[serde(rename = "9")] Digit9,
    Space,
    #[serde(rename = "-")] Minus,
    #[serde(rename = "=")] Equal,
    #[serde(rename = "[")] BracketLeft,
    #[serde(rename = "]")] BracketRight,
    #[serde(rename = "\\")] Backslash,
    #[serde(rename = ";")] Semicolon,
    #[serde(rename = "'")] Quote,
    #[serde(rename = "`")] Backquote,
    #[serde(rename = ",")] Comma,
    #[serde(rename = ".")] Period,
    #[serde(rename = "/")] Slash,
}

impl KeyName {
    pub fn from_label(label: &str) -> Option<KeyName> {
        let label: StrDeserializer<LabelError> = label.into_deserializer();
        KeyName::deserialize(label).ok()
    }

    #[rustfmt::skip]
    fn types_text(self) -> bool {
        use KeyName::*;
        !matches!(
            self,
            Esc | Backspace | Tab | Enter | Insert | Delete
                | Home | End | PageUp | PageDown | Up | Down | Left | Right
                | F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12
        )
    }
}

/// The fields are private so that no code and no file can make one that holds typed text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "AnyKey")]
pub struct KeyRecord {
    t: Ticks,
    mods: Vec<Modifier>,
    key: KeyName,
}

#[derive(Deserialize)]
struct AnyKey {
    t: Ticks,
    mods: Vec<Modifier>,
    key: KeyName,
}

impl KeyRecord {
    pub fn new(t: Ticks, mods: Vec<Modifier>, key: KeyName) -> Result<KeyRecord, BadRecord> {
        if key.types_text() && mods.iter().all(|m| *m == Modifier::Shift) {
            return Err(BadRecord::TypedText);
        }
        Ok(KeyRecord { t, mods, key })
    }

    pub fn t(&self) -> Ticks {
        self.t
    }

    pub fn mods(&self) -> &[Modifier] {
        &self.mods
    }

    pub fn key(&self) -> KeyName {
        self.key
    }
}

impl TryFrom<AnyKey> for KeyRecord {
    type Error = BadRecord;
    fn try_from(k: AnyKey) -> Result<Self, Self::Error> {
        KeyRecord::new(k.t, k.mods, k.key)
    }
}

impl StreamRecord for KeyRecord {
    const FILE: &'static str = "keys.jsonl";
    const KIND: FormatKind = FormatKind::Keys;

    fn check(&self) -> Result<(), BadRecord> {
        check_time(self.t)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FocusRecord {
    pub t: Ticks,
    pub app_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<UnitRect>,
}

impl StreamRecord for FocusRecord {
    const FILE: &'static str = "focus.jsonl";
    const KIND: FormatKind = FormatKind::Focus;

    fn check(&self) -> Result<(), BadRecord> {
        check_time(self.t)?;
        let sized = |r: UnitRect| {
            [r.x, r.y, r.w, r.h].iter().all(|n| n.is_finite()) && r.w > 0.0 && r.h > 0.0
        };
        if self.rect.is_none_or(sized) {
            Ok(())
        } else {
            Err(BadRecord::WindowRect)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkerRecord {
    pub t: Ticks,
}

impl StreamRecord for MarkerRecord {
    const FILE: &'static str = "markers.jsonl";
    const KIND: FormatKind = FormatKind::Markers;

    fn check(&self) -> Result<(), BadRecord> {
        check_time(self.t)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointerLevel {
    Full,
    ClicksOnly,
    None,
}
