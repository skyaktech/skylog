//! The session of a window: its tabs with what belongs to each, as the text
//! of a file, and whether a file is as it was when the session was written.

use std::{
    fs::{self, File},
    io::{self, Read as _},
    path::Path,
};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::json::{self, Object};

/// The version of the text that is written, and the only one that is read.
const VERSION: u64 = 1;
/// A stamp looks at this many bytes of a file at most.
const START_LEN: u64 = 1_024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    #[serde(
        default,
        deserialize_with = "object",
        skip_serializing_if = "Option::is_none"
    )]
    pub window: Option<WindowPlace>,
    /// Counted from 0.
    pub front: usize,
    #[serde(deserialize_with = "objects")]
    pub tabs: Vec<TabSession>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowPlace {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabSession {
    pub path: String,
    #[serde(flatten)]
    pub stamp: Stamp,
    #[serde(
        default,
        deserialize_with = "objects",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub chips: Vec<ChipSession>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub in_place: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub follow: bool,
    /// From the first to the last line of each range, counted from 1.
    #[serde(
        default,
        deserialize_with = "marks",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub marks: Vec<(u64, u64)>,
    /// Counted from 1.
    #[serde(default = "first_line")]
    pub top: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lower_top: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChipSession {
    pub text: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub exclude: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub regex: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub match_case: bool,
    #[serde(default = "on")]
    pub on: bool,
    pub color: usize,
}

/// The size of a file and a number made of its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub size: u64,
    #[serde(serialize_with = "to_hex", deserialize_with = "from_hex")]
    pub start: u64,
}

impl Stamp {
    /// Whether the file at `path` is as it was when the stamp was made: not
    /// shorter, and its first bytes are the same.
    pub fn holds(&self, path: &Path) -> bool {
        first_bytes(path, self.size)
            .is_ok_and(|(size, bytes)| size >= self.size && fnv_1a(&bytes) == self.start)
    }
}

/// The stamp of the file at `path`, as it is now.
pub fn stamp(path: &Path) -> io::Result<Stamp> {
    let (size, bytes) = first_bytes(path, START_LEN)?;
    Ok(Stamp {
        size,
        start: fnv_1a(&bytes),
    })
}

/// The size of the file, and as many of its first bytes as a stamp looks at,
/// but not more than `most`.
fn first_bytes(path: &Path, most: u64) -> io::Result<(u64, Vec<u8>)> {
    // To open something else, as a pipe, may wait for ever.
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    let len = size.min(most).min(START_LEN);
    let mut bytes = Vec::new();
    file.take(len).read_to_end(&mut bytes)?;
    if (bytes.len() as u64) < len {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok((size, bytes))
}

/// FNV-1a of 64 bits.
fn fnv_1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The text as it is written.
#[derive(Serialize)]
struct Written<'a> {
    version: u64,
    #[serde(flatten)]
    session: &'a Session,
}

/// The text of a file with this session.
pub fn to_json(session: &Session) -> String {
    let written = Written {
        version: VERSION,
        session,
    };
    let mut text =
        serde_json::to_string_pretty(&written).expect("texts, numbers and lists are always JSON");
    text.push('\n');
    text
}

/// The session in the text of a file. The error is a text for a person.
pub fn from_json(text: &str) -> Result<Session, String> {
    let mut session: Session = json::read(text, VERSION)?;
    session.front = session.front.min(session.tabs.len().saturating_sub(1));
    Ok(session)
}

/// `ChipSession::on` if the file does not tell.
fn on() -> bool {
    true
}

/// `TabSession::top` if the file does not tell.
fn first_line() -> u64 {
    1
}

fn is_false(value: &bool) -> bool {
    !value
}

fn object<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    let object = Option::<Object<T>>::deserialize(deserializer)?;
    Ok(object.map(|Object(value)| value))
}

fn objects<'de, T, D>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    let objects = Vec::<Object<T>>::deserialize(deserializer)?;
    Ok(objects.into_iter().map(|Object(value)| value).collect())
}

/// Without the ranges that are none.
fn marks<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<(u64, u64)>, D::Error> {
    let mut marks = Vec::<(u64, u64)>::deserialize(deserializer)?;
    marks.retain(|(first, last)| 0 < *first && first <= last);
    Ok(marks)
}

fn to_hex<S: Serializer>(start: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&format!("{start:016x}"))
}

fn from_hex<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    let text = String::deserialize(deserializer)?;
    let is_hex = text.len() == 16 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_hex
        .then(|| u64::from_str_radix(&text, 16).ok())
        .flatten()
        .ok_or_else(|| D::Error::custom(format!("`{text}` is not a number of 16 hex digits")))
}
