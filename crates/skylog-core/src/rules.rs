//! The rules of the highlighters: what a rule looks for and which color it
//! gives, and a list of them as the text of a file.

use std::fmt;
use std::marker::PhantomData;

use serde::de::value::MapAccessDeserializer;
use serde::de::{Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::filter::{Pattern, PatternError};

/// The most rules there can be.
pub const MAX_RULES: usize = 32;

/// The version of the text that is written, and the only one that is read.
const VERSION: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleColor {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
}

impl RuleColor {
    /// All eight, in their order.
    pub const ALL: [RuleColor; 8] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Purple,
        Self::Pink,
    ];

    /// `Red`, `Orange` and so on.
    pub fn name(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Teal => "Teal",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
        }
    }

    /// The name in the file.
    fn key(self) -> String {
        self.name().to_ascii_lowercase()
    }
}

impl Serialize for RuleColor {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.key())
    }
}

impl<'de> Deserialize<'de> for RuleColor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;
        Self::ALL
            .into_iter()
            .find(|color| color.key() == key)
            .ok_or_else(|| {
                let keys = Self::ALL.map(Self::key).join(", ");
                D::Error::custom(format!("unknown color `{key}`, expected one of {keys}"))
            })
    }
}

/// What it matches gets a color, or the whole line does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub text: String,
    #[serde(default)]
    pub regex: bool,
    #[serde(default)]
    pub match_case: bool,
    #[serde(default)]
    pub whole_line: bool,
    pub color: RuleColor,
    #[serde(default = "on")]
    pub on: bool,
}

/// `Rule::on` if the file does not tell.
fn on() -> bool {
    true
}

impl Rule {
    /// The pattern, or why the text cannot be used. As for a chip.
    pub fn pattern(&self) -> Result<Pattern, PatternError> {
        Pattern::new(&self.text, self.regex, self.match_case)
    }
}

/// The text as it is written.
#[derive(Serialize)]
struct Written<'a> {
    version: u64,
    rules: &'a [Rule],
}

/// The text as it is read, once its version is known.
#[derive(Deserialize)]
struct Read {
    rules: Vec<Object<Rule>>,
}

#[derive(Deserialize)]
struct Version {
    version: u64,
}

/// A `T` that is read from an object only. A struct alone is read from a list
/// of its values, too.
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ObjectVisitor<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for ObjectVisitor<T> {
            type Value = T;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
                T::deserialize(MapAccessDeserializer::new(map))
            }
        }

        deserializer
            .deserialize_map(ObjectVisitor(PhantomData))
            .map(Self)
    }
}

/// The text of a file with these rules.
pub fn to_json(rules: &[Rule]) -> String {
    let written = Written {
        version: VERSION,
        rules,
    };
    let mut text =
        serde_json::to_string_pretty(&written).expect("texts, numbers and lists are always JSON");
    text.push('\n');
    text
}

/// The rules in the text of a file, the first [`MAX_RULES`] of them. A rule
/// whose pattern cannot be used is one of them. The error is a text for a
/// person.
pub fn from_json(text: &str) -> Result<Vec<Rule>, String> {
    // First the version alone: another one may have rules that this one
    // cannot read.
    let Object(Version { version }) = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if version != VERSION {
        return Err("made by another version of skylog".into());
    }
    let Object(Read { rules }) = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let rules = rules.into_iter().map(|Object(rule)| rule);
    Ok(rules.take(MAX_RULES).collect())
}
