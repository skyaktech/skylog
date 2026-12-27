//! The file that a URL names. Spec M8-1, AC-1 to AC-4.
//!
//! Paths are compared by their bytes: `Path` takes `/a/` and `//a` for `/a`.

use std::{ffi::OsStr, os::unix::ffi::OsStrExt as _};

use proptest::prelude::*;
use skylog_core::url::file_of_url;

/// The bytes of the path of `url`.
fn bytes_of(url: &str) -> Option<Vec<u8>> {
    file_of_url(url).map(|path| path.as_os_str().as_bytes().to_vec())
}

#[track_caller]
fn assert_file(url: &str, path: &[u8]) {
    let found = file_of_url(url);
    let found = found.as_ref().map(|path| path.as_os_str());
    assert_eq!(found, Some(OsStr::from_bytes(path)), "the file of {url:?}");
}

#[track_caller]
fn assert_none(urls: &[&str]) {
    for url in urls {
        assert_eq!(file_of_url(url), None, "the file of {url:?}");
    }
}

/// `file://` and then `path`, with the bytes that `plain` does not hold for
/// as escapes.
fn url_of(path: &[u8], lower: bool, plain: impl Fn(u8) -> bool) -> String {
    let mut url = "file://".to_string();
    for &byte in path {
        if plain(byte) {
            url.push(char::from(byte));
        } else if lower {
            url.push_str(&format!("%{byte:02x}"));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

fn is_plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte)
}

// AC-1

#[test]
fn ac1_a_url_of_a_file() {
    for (url, path) in [
        ("file:///var/log/app.log", "/var/log/app.log"),
        ("file://localhost/var/log/app.log", "/var/log/app.log"),
        ("FILE:///var/log/app.log", "/var/log/app.log"),
        ("File://localhost/var/log/app.log", "/var/log/app.log"),
        ("file:///var/log/", "/var/log/"),
    ] {
        assert_file(url, path.as_bytes());
    }
}

// AC-2

#[test]
fn ac2_an_escape_is_the_byte_it_names() {
    for (url, path) in [
        ("file:///tmp/a%20b.log", "/tmp/a b.log"),
        ("file:///tmp/caf%C3%A9.log", "/tmp/café.log"),
        ("file:///tmp/caf%c3%a9.log", "/tmp/café.log"),
        ("file:///tmp/100%25.log", "/tmp/100%.log"),
        ("file:///tmp/a%0Ab.log", "/tmp/a\nb.log"),
        // What an escape gives starts no other one.
        ("file:///tmp/a%2520b.log", "/tmp/a%20b.log"),
    ] {
        assert_file(url, path.as_bytes());
    }
}

#[test]
fn ac2_everything_else_stays_as_it_is() {
    for (url, path) in [
        ("file:///tmp/café.log", "/tmp/café.log"),
        ("file:///tmp/a+b.log", "/tmp/a+b.log"),
        ("file:///tmp/a?b.log", "/tmp/a?b.log"),
        ("file:///tmp/a#b.log", "/tmp/a#b.log"),
    ] {
        assert_file(url, path.as_bytes());
    }
}

#[test]
fn ac2_a_path_that_is_no_text() {
    assert_file("file:///tmp/%FF.log", b"/tmp/\xFF.log");
}

// AC-3

#[test]
fn ac3_another_scheme() {
    assert_none(&["https://example.com/app.log", "skylog://open"]);
}

#[test]
fn ac3_no_scheme() {
    assert_none(&["/var/log/app.log", "app.log", ""]);
}

#[test]
fn ac3_not_a_path_from_the_root_after_the_scheme() {
    assert_none(&[
        "file:/var/log/app.log",
        "file:app.log",
        "file://",
        "file://localhost",
        "file://%2Ftmp/app.log",
    ]);
}

#[test]
fn ac3_another_machine() {
    assert_none(&["file://server/share/app.log"]);
}

#[test]
fn ac3_a_percent_sign_that_starts_no_escape() {
    assert_none(&[
        "file:///tmp/a%2",
        "file:///tmp/a%zz.log",
        "file:///tmp/a%",
        // These are no hex digits, either.
        "file:///tmp/a%2z.log",
        "file:///tmp/a%+2.log",
        "file:///tmp/a%é.log",
        "file:///tmp/a%2é.log",
    ]);
}

#[test]
fn ac3_a_zero_byte() {
    assert_none(&["file:///tmp/a%00b.log"]);
}

proptest! {
    #[test]
    fn ac3_no_text_panics(
        url in "(file|FILE|filé|https)?(:|:/|://)?(localhost|server)?/?([%/0-9a-fé]|\\PC){0,12}"
    ) {
        if let Some(path) = bytes_of(&url) {
            prop_assert!(url.to_ascii_lowercase().starts_with("file://"), "{:?}", url);
            prop_assert!(path.starts_with(b"/"), "{:?} gives {:?}", url, path);
            prop_assert!(!path.contains(&0), "{:?} gives {:?}", url, path);
        }
    }
}

// AC-4

/// Paths from the root, of any bytes but zero.
fn paths() -> impl Strategy<Value = Vec<u8>> {
    let byte = prop_oneof![4 => 1..=u8::MAX, 1 => Just(b'/'), 1 => Just(b'%')];
    prop::collection::vec(byte, 0..60).prop_map(|mut path| {
        path.insert(0, b'/');
        path
    })
}

proptest! {
    #[test]
    fn ac4_a_path_comes_back_with_every_byte_as_an_escape(
        path in paths(),
        lower in any::<bool>(),
    ) {
        let url = url_of(&path, lower, |byte| byte == b'/');
        prop_assert_eq!(bytes_of(&url), Some(path), "{}", url);
    }

    #[test]
    fn ac4_a_path_comes_back_with_only_the_escapes_it_needs(
        path in paths(),
        lower in any::<bool>(),
    ) {
        let url = url_of(&path, lower, is_plain);
        prop_assert_eq!(bytes_of(&url), Some(path), "{}", url);
    }
}

#[test]
fn ac4_every_byte_comes_back() {
    let path: Vec<u8> = std::iter::once(b'/').chain(1..=u8::MAX).collect();
    for lower in [false, true] {
        assert_file(&url_of(&path, lower, |byte| byte == b'/'), &path);
        assert_file(&url_of(&path, lower, is_plain), &path);
    }
}
