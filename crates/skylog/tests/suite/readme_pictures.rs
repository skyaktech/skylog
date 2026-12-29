//! The pictures of README.md. Spec M8-4, AC-14.

#![cfg(target_os = "macos")]

use std::ffi::OsStr;

use crate::bundle_app::{repository, tool};

/// The width and the height of a PNG of the repository, in pixels.
#[track_caller]
fn size_of_png(name: &str) -> (u32, u32) {
    let path = repository().join(name);
    assert!(path.is_file(), "no file {name}");
    let args = ["-g", "format", "-g", "pixelWidth", "-g", "pixelHeight"].map(OsStr::new);
    let output = tool("sips", args.into_iter().chain([path.as_os_str()]));
    let told = String::from_utf8_lossy(&output.stdout);
    let value = |key: &str| {
        let mut lines = told.lines();
        lines
            .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix(": "))
            .unwrap_or_else(|| panic!("no {key}: {told}"))
    };
    assert_eq!(value("format"), "png", "{name}");
    let pixels = |key| value(key).parse().expect("a number of pixels");
    (pixels("pixelWidth"), pixels("pixelHeight"))
}

#[test]
fn m8_4_ac14_the_icon() {
    assert_eq!(size_of_png("docs/icon.png"), (256, 256));
}

#[test]
fn m8_4_ac14_the_two_screenshots_have_one_size() {
    let light = size_of_png("docs/screenshot-light.png");
    let dark = size_of_png("docs/screenshot-dark.png");
    assert_eq!(light, dark);
    assert!(light.0 >= 1_600, "{} pixels wide", light.0);
}
