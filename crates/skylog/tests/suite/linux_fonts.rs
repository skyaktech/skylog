//! The fonts that come with Skylog on Linux. Spec M9-2, AC-15 and AC-16.

use std::fs;

use skylog::app::{OWN_LOG_FONT, OWN_UI_FONT, own_log_font_needed, own_ui_font_needed};

use crate::bundle_app::repository;

/// Those that gpui falls back to.
const TEN: [&str; 10] = [
    "IBM Plex Sans",
    "Lilex",
    "Helvetica",
    "Segoe UI",
    "Ubuntu",
    "Adwaita Sans",
    "Cantarell",
    "Noto Sans",
    "DejaVu Sans",
    "Arial",
];

/// Those with a fixed width.
const FOUR: [&str; 4] = [
    "DejaVu Sans Mono",
    "Noto Sans Mono",
    "Liberation Mono",
    "Ubuntu Mono",
];

// AC-15

/// Whether Skylog loads its font for everything but the log, and that for the
/// log, on a system with these families.
fn loaded(families: &[&str]) -> (bool, bool) {
    let has = |name: &str| families.contains(&name);
    (own_ui_font_needed(&has), own_log_font_needed(&has))
}

#[test]
fn m9_2_ac15_the_names_of_the_two_fonts() {
    assert_eq!(
        (OWN_UI_FONT, OWN_LOG_FONT),
        ("DejaVu Sans", "DejaVu Sans Mono")
    );
    assert!(TEN.contains(&OWN_UI_FONT));
    assert_eq!(FOUR[0], OWN_LOG_FONT);
}

#[test]
fn m9_2_ac15_which_fonts_are_loaded() {
    let all = [&TEN[..], &FOUR].concat();
    for (families, expected) in [
        (&all[..], (false, false)),
        (&["Noto Sans", "Noto Sans Mono"], (false, false)),
        (&["Adwaita Sans"], (false, true)),
        (&["Liberation Mono"], (true, false)),
        (&["Lilex"], (false, true)),
        (&["Comic Neue"], (true, true)),
        (&[], (true, true)),
    ] {
        assert_eq!(loaded(families), expected, "with {families:?}");
    }
}

#[test]
fn m9_2_ac15_each_family_alone() {
    for family in TEN {
        assert_eq!(loaded(&[family]), (false, true), "only {family}");
    }
    for family in FOUR {
        assert_eq!(loaded(&[family]), (true, false), "only {family}");
    }
}

// AC-16

#[track_caller]
fn asset(name: &str) -> Vec<u8> {
    let path = repository().join("assets/fonts").join(name);
    fs::read(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

#[test]
fn m9_2_ac16_two_fonts_of_version_2_37() {
    for name in ["DejaVuSans.ttf", "DejaVuSansMono.ttf"] {
        let font = asset(name);
        assert_eq!(font[..4], [0, 1, 0, 0], "{name} is no TrueType file");
        assert!(font.len() < 1_000_000, "{name} has {} bytes", font.len());
        // A font has its texts in one byte for a letter, or in two.
        let version = b"Version 2.37";
        let wide: Vec<u8> = version.iter().flat_map(|&byte| [0, byte]).collect();
        let has = |text: &[u8]| font.windows(text.len()).any(|part| part == text);
        assert!(has(version) || has(&wide), "{name} is of another version");
    }
}

#[test]
fn m9_2_ac16_the_license_beside_them() {
    let license = String::from_utf8_lossy(&asset("LICENSE")).into_owned();
    for text in ["Bitstream Vera", "DejaVu"] {
        assert!(license.contains(text), "no '{text}' in the license");
    }
}
