//! Reads the files that skylog keeps: an object with a version.

use std::fmt;
use std::marker::PhantomData;

use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

#[derive(Deserialize)]
struct Version {
    version: u64,
}

/// What the text of a file of this version has. The error is a text for a
/// person.
pub(crate) fn read<'a, T: Deserialize<'a>>(text: &'a str, version: u64) -> Result<T, String> {
    // First the version alone: another one may have what this one cannot
    // read.
    let Object(found) = serde_json::from_str::<Object<Version>>(text).map_err(|e| e.to_string())?;
    if found.version != version {
        return Err("made by another version of skylog".into());
    }
    let Object(read) = serde_json::from_str(text).map_err(|e| e.to_string())?;
    Ok(read)
}

/// A `T` that is read from an object only. A struct alone is read from a list
/// of its values, too.
pub(crate) struct Object<T>(pub(crate) T);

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
