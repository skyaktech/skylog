//! The icon, the licenses and the signature of the bundle. Spec M8-2, AC-10
//! to AC-12.

#![cfg(target_os = "macos")]

use std::{ffi::OsStr, fs};

use crate::bundle_app::{Made, files_under, repository, tool};

// AC-10

/// Every file of the icon, with its bytes.
fn icon_source() -> Vec<(String, Vec<u8>)> {
    let folder = repository().join("assets/Skylog.icon");
    files_under(&folder)
        .into_iter()
        .map(|name| {
            let bytes = fs::read(folder.join(&name)).expect("read a file of the icon");
            (name, bytes)
        })
        .collect()
}

#[test]
fn m8_2_ac10_the_icon_for_older_and_for_newer_macos() {
    let before = icon_source();
    assert!(!before.is_empty(), "no icon in the repository");
    let made = Made::new();
    assert!(
        icon_source() == before,
        "the files of the icon have changed"
    );

    let icns = made.file("Contents/Resources/Skylog.icns");
    let args = ["-g", "pixelWidth"].map(OsStr::new);
    let output = tool("sips", args.into_iter().chain([icns.as_os_str()]));
    let told = String::from_utf8_lossy(&output.stdout);
    let width: u32 = told
        .lines()
        .find_map(|line| line.trim().strip_prefix("pixelWidth: "))
        .and_then(|width| width.parse().ok())
        .unwrap_or_else(|| panic!("no width: {told}"));
    assert!(width >= 256, "{width} pixels wide");

    let car = made.file("Contents/Resources/Assets.car");
    let args = ["assetutil", "--info"].map(OsStr::new);
    let output = tool("xcrun", args.into_iter().chain([car.as_os_str()]));
    // It is JSON, with `\/` for a slash.
    let info = String::from_utf8_lossy(&output.stdout).replace("\\/", "/");
    for layer in ["\"Skylog_Assets/mark\"", "\"Skylog_Assets/lines\""] {
        assert!(info.contains(layer), "no {layer} in {info}");
    }
}

// AC-11

#[test]
fn m8_2_ac11_the_licenses_are_those_of_the_repository() {
    let made = Made::new();
    for name in ["LICENSE", "THIRD-PARTY-LICENSES.txt"] {
        let read = |path| fs::read(path).unwrap_or_else(|error| panic!("{name}: {error}"));
        let expected = read(repository().join(name));
        let found = read(made.file("Contents/Resources").join(name));
        assert!(found == expected, "{name} is another one");
    }
}

// AC-12

#[test]
fn m8_2_ac12_the_bundle_is_signed_ad_hoc() {
    let made = Made::new();
    let bundle = made.path.as_os_str();
    let args = ["--verify", "--deep", "--strict"].map(OsStr::new);
    tool("codesign", args.into_iter().chain([bundle]));
    let output = tool("codesign", [OsStr::new("-dv"), bundle]);
    let told = String::from_utf8_lossy(&output.stderr);
    for line in ["Identifier=tech.skyak.skylog", "Signature=adhoc"] {
        assert!(told.lines().any(|found| found == line), "no {line}: {told}");
    }
}
