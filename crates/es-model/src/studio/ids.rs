use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fmt;
use std::hash::Hash;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{text:?} is not an id like \"{prefix}_3\"")]
pub struct IdError {
    text: String,
    prefix: &'static str,
}

pub trait ItemId: Copy + Eq + Hash + fmt::Display {
    const PREFIX: &'static str;
    fn number(self) -> u64;
    fn from_number(number: u64) -> Self;
}

/// An undo must keep the newer counter: an older one would give an id out twice.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct IdCounter(u64);

impl IdCounter {
    /// Above this, JSON readers that keep numbers as doubles lose digits.
    pub const MAX: u64 = (1 << 53) - 1;

    pub fn mint<I: ItemId>(&mut self) -> I {
        let id = I::from_number(self.0);
        self.0 += 1;
        id
    }

    pub fn next_number(self) -> u64 {
        self.0
    }
}

impl Default for IdCounter {
    fn default() -> Self {
        Self(1)
    }
}

fn parse(text: &str, prefix: &'static str) -> Result<u64, IdError> {
    text.strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('_'))
        .filter(|n| !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| IdError {
            text: text.into(),
            prefix,
        })
}

macro_rules! ids {
    ($($name:ident, $prefix:literal;)*) => {$(
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(u64);

        impl ItemId for $name {
            const PREFIX: &'static str = $prefix;
            fn number(self) -> u64 {
                self.0
            }
            fn from_number(number: u64) -> Self {
                Self(number)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}_{}", $prefix, self.0)
            }
        }

        impl FromStr for $name {
            type Err = IdError;
            fn from_str(text: &str) -> Result<Self, IdError> {
                parse(text, $prefix).map(Self)
            }
        }

        impl TryFrom<String> for $name {
            type Error = IdError;
            fn try_from(text: String) -> Result<Self, IdError> {
                text.parse()
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> String {
                id.to_string()
            }
        }

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }
            fn json_schema(_: &mut SchemaGenerator) -> Schema {
                json_schema!({
                    "type": "string",
                    "pattern": concat!("^", $prefix, "_[1-9][0-9]*$"),
                })
            }
        }
    )*};
}

ids! {
    SourceId, "src";
    ClipId, "clip";
    ZoomId, "zoom";
    MaskId, "mask";
    AnnotationId, "ann";
    TitleId, "title";
    SceneId, "scene";
    MarkerId, "marker";
    WordId, "w";
    SoundId, "sound";
    SoundFileId, "file";
    ImageId, "image";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_of_every_kind_share_one_counter() {
        let mut ids = IdCounter::default();
        let (a, b): (ClipId, ZoomId) = (ids.mint(), ids.mint());
        assert_eq!(
            (a.to_string(), b.to_string()),
            ("clip_1".into(), "zoom_2".into())
        );
        assert_eq!(ids.next_number(), 3);
    }

    #[test]
    fn only_the_exact_written_form_parses() {
        assert_eq!("clip_3".parse::<ClipId>().map(ItemId::number), Ok(3));
        for bad in [
            "clip_03",
            "clip_0",
            "clip_",
            "clip_+3",
            "clip_-3",
            "clip_3 ",
            " clip_3",
            "Clip_3",
            "clip3",
            "clip__3",
            "zoom_3",
            "3",
            "",
            "clip_3a",
            "clip_٣",
            "clip_18446744073709551616",
        ] {
            assert!(bad.parse::<ClipId>().is_err(), "{bad:?}");
            assert!(serde_json::from_value::<ClipId>(bad.into()).is_err());
        }
        assert_eq!(
            "clip_03".parse::<ClipId>().unwrap_err().to_string(),
            r#""clip_03" is not an id like "clip_3""#
        );
    }
}
