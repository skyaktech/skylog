//! URLs of files, as macOS gives them to an app that it asks to open files.

use std::{ffi::OsString, os::unix::ffi::OsStringExt as _, path::PathBuf};

const SCHEME: &str = "file://";

/// The file a URL names, if it names one on this machine.
pub fn file_of_url(url: &str) -> Option<PathBuf> {
    let (scheme, rest) = url.split_at_checked(SCHEME.len())?;
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path.starts_with('/') {
        return None;
    }
    let path = without_escapes(path)?;
    // No path has a zero byte.
    (!path.contains(&0)).then(|| OsString::from_vec(path).into())
}

/// The bytes of `text`, each escape as the byte it names. `None` if a `%`
/// starts no escape.
fn without_escapes(text: &str) -> Option<Vec<u8>> {
    let mut bytes = text.bytes();
    let mut plain = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        plain.push(if byte == b'%' {
            hex_digit(bytes.next()?)? << 4 | hex_digit(bytes.next()?)?
        } else {
            byte
        });
    }
    Some(plain)
}

fn hex_digit(byte: u8) -> Option<u8> {
    let digit = char::from(byte).to_digit(16)?;
    u8::try_from(digit).ok()
}
