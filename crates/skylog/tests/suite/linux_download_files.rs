//! What a desktop on Linux is told about Skylog. Spec M9-3, AC-1 to AC-3.

use std::{collections::BTreeMap, fs};

use skylog::app::APP_ID;

use crate::{bundle_app::repository, release_files::read};

// AC-1

#[test]
fn m9_3_ac1_the_desktop_entry() {
    let text = read("assets/linux/tech.skyak.skylog.desktop");
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    assert_eq!(lines.next(), Some("[Desktop Entry]"), "the first line");

    let mut keys = BTreeMap::new();
    for line in lines {
        assert!(!line.starts_with('['), "another group: {line}");
        let (key, value) = line
            .split_once('=')
            .unwrap_or_else(|| panic!("no key: {line}"));
        let before = keys.insert(key.trim_end(), value.trim_start());
        assert_eq!(before, None, "{key} is there twice");
    }
    for (key, value) in [
        ("Type", "Application"),
        ("Name", "Skylog"),
        ("GenericName", "Log Viewer"),
        ("Comment", "Fast viewer for huge log files"),
        ("Exec", "skylog %F"),
        ("Icon", "tech.skyak.skylog"),
        ("Terminal", "false"),
        ("Categories", "Development;Utility;"),
        ("MimeType", "text/x-log;text/plain;"),
        ("StartupWMClass", "tech.skyak.skylog"),
    ] {
        assert_eq!(keys.get(key), Some(&value), "{key}");
    }
}

// AC-2

#[test]
fn m9_3_ac2_the_icons_are_as_big_as_their_names_say() {
    for size in [32_u32, 48, 64, 128, 256, 512] {
        let path = repository().join(format!("assets/linux/icon-{size}.png"));
        let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "{path:?}: no PNG");
        // The first chunk: its length, `IHDR`, the width and the height.
        assert_eq!(&bytes[12..16], b"IHDR", "{path:?}");
        let number = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!((number(16), number(20)), (size, size), "{path:?}");
    }
}

// AC-3

/// That a window has it is seen only on a real display: by
/// `scripts/try-linux.sh`, and by hand.
#[test]
fn m9_3_ac3_the_app_id() {
    assert_eq!(APP_ID, "tech.skyak.skylog");
}
