//! What `Info.plist` of the bundle says. Spec M8-2, AC-8 and AC-9.

#![cfg(target_os = "macos")]

use std::ffi::OsStr;

use crate::bundle_app::{Made, tool};

/// The value at `key`, which has to be of the type `kind`.
#[track_caller]
fn value(made: &Made, key: &str, kind: &str) -> String {
    let plist = made.file("Contents/Info.plist");
    let args = ["-extract", key, "raw", "-expect", kind].map(OsStr::new);
    let output = tool("plutil", args.into_iter().chain([plist.as_os_str()]));
    let text = String::from_utf8(output.stdout).expect("text of plutil");
    text.trim_end_matches('\n').to_owned()
}

// AC-8

#[test]
fn m8_2_ac8_the_plist_is_valid_and_has_the_keys() {
    let made = Made::new();
    let plist = made.file("Contents/Info.plist");
    tool("plutil", [OsStr::new("-lint"), plist.as_os_str()]);
    let version = env!("CARGO_PKG_VERSION");
    let strings = [
        ("CFBundleExecutable", "skylog"),
        ("CFBundleIdentifier", "tech.skyak.skylog"),
        ("CFBundleName", "Skylog"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleInfoDictionaryVersion", "6.0"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version),
        ("CFBundleIconFile", "Skylog"),
        ("CFBundleIconName", "Skylog"),
        ("LSMinimumSystemVersion", "14.0"),
        (
            "LSApplicationCategoryType",
            "public.app-category.developer-tools",
        ),
        ("NSPrincipalClass", "NSApplication"),
        (
            "NSHumanReadableCopyright",
            "Copyright (c) 2026 Skyak Tech. MIT License.",
        ),
    ];
    for (key, expected) in strings {
        assert_eq!(value(&made, key, "string"), expected, "{key}");
    }
    assert_eq!(value(&made, "NSHighResolutionCapable", "bool"), "true");
}

// AC-9

#[test]
fn m8_2_ac9_the_document_types() {
    const TYPES: &str = "CFBundleDocumentTypes";
    let expected = [
        ["Log File", "Viewer", "Default", "com.apple.log"],
        ["Text", "Viewer", "Alternate", "public.text"],
        ["File", "Viewer", "Alternate", "public.data"],
    ];
    let made = Made::new();
    // Of an array, `plutil` tells how many it has.
    assert_eq!(value(&made, TYPES, "array"), expected.len().to_string());
    for (at, expected) in expected.into_iter().enumerate() {
        let content = format!("{TYPES}.{at}.LSItemContentTypes");
        assert_eq!(value(&made, &content, "array"), "1", "{content}");
        let found = [
            format!("{TYPES}.{at}.CFBundleTypeName"),
            format!("{TYPES}.{at}.CFBundleTypeRole"),
            format!("{TYPES}.{at}.LSHandlerRank"),
            format!("{content}.0"),
        ]
        .map(|key| value(&made, &key, "string"));
        assert_eq!(found, expected, "type {at}");
    }
}
