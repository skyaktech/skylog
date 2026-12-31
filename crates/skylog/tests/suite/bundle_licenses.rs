//! The licenses of all that skylog is built from. Spec M8-2, AC-14 to AC-16,
//! and spec M9-3, AC-4: for the builds of macOS and of Linux.
//!
//! If AC-14 fails after a dependency has changed, run `scripts/licenses.sh`.
//! If AC-16 fails, a person has to look at the license.

use std::{collections::BTreeSet, fs, process::Command};

use crate::bundle_app::repository;

/// Each build of the app that people download.
const TARGETS: [&str; 3] = [
    "aarch64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
];

/// The one crate with a license that is not allowed, and the text its manifest
/// has to give for that. Skylog takes it under `Apache-2.0`.
const EXCEPTION: (&str, &str) = ("self_cell", "Apache-2.0 OR GPL-2.0-only");

/// A crate of the app, as `roaring 0.11.5`, and what its manifest gives as
/// its license.
type Crate = (String, String);

fn crates_of_the_app() -> BTreeSet<Crate> {
    TARGETS.into_iter().flat_map(crates_for).collect()
}

fn crates_for(target: &str) -> BTreeSet<Crate> {
    // Cargo tells the tests it runs where it is.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| env!("CARGO").into());
    let output = Command::new(cargo)
        .args(["tree", "-p", "skylog", "--edges", "normal"])
        .args(["--target", target, "--prefix", "none"])
        .args(["--format", "{p}|{l}", "--locked", "--offline"])
        .current_dir(repository())
        .output()
        .expect("start cargo");
    // Offline, cargo knows only the crates it has fetched before.
    assert!(
        output.status.success(),
        "if a crate is missing, run `cargo fetch --locked`: {output:?}"
    );
    let tree = String::from_utf8(output.stdout).expect("text of cargo");
    let crates: BTreeSet<Crate> = tree
        .lines()
        .map(|line| line.strip_suffix(" (*)").unwrap_or(line))
        .map(|line| {
            let (package, license) = line.split_once('|').expect("a license");
            // After the version may come ` (proc-macro)` or a path.
            let mut words = package.split(' ');
            let name = words.next().expect("a name");
            let version = words.next().and_then(|word| word.strip_prefix('v'));
            let version = version.unwrap_or_else(|| panic!("no version: {line}"));
            (name, format!("{name} {version}"), license.to_owned())
        })
        .filter(|(name, ..)| !["skylog", "skylog-core"].contains(name))
        .map(|(_, package, license)| (package, license))
        .collect();
    assert!(!crates.is_empty(), "no crates for {target} in {tree}");
    crates
}

fn licenses_file() -> String {
    let path = repository().join("THIRD-PARTY-LICENSES.txt");
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

// AC-14

#[test]
fn m8_2_ac14_m9_3_ac4_every_crate_of_the_app_has_a_line() {
    let file = licenses_file();
    let lines: BTreeSet<&str> = file.lines().collect();
    let crates = crates_of_the_app();
    let missing: Vec<_> = crates
        .iter()
        .map(|(package, _)| package.as_str())
        .filter(|package| !lines.contains(package))
        .collect();
    assert!(
        missing.is_empty(),
        "run scripts/licenses.sh, no line for {missing:?}"
    );
}

// AC-15

#[test]
fn m8_2_ac15_the_file_has_the_text_of_the_licenses() {
    let file = licenses_file();
    for text in [
        "Permission is hereby granted, free of charge, to any",
        "Version 2.0, January 2004",
        "Mozilla Public License Version 2.0",
    ] {
        assert!(file.contains(text), "the file does not have: {text}");
    }
}

/// The icons in the binary are those of Lucide. Both of their licenses ask for
/// their notice in every copy, and `gpui-kit-assets`, which brings them, only
/// says `Apache-2.0` in its manifest.
#[test]
fn the_icons_in_the_binary_have_their_notices() {
    let file = licenses_file();
    for text in [
        "Lucide Icons and Contributors",
        "Permission to use, copy, modify, and/or distribute this software for any",
        "The following Lucide icons are derived from the Feather project:",
        "Copyright (c) 2013-present Cole Bemis",
    ] {
        assert!(file.contains(text), "the file does not have: {text}");
    }
}

/// The table of colors in the binary is that of shadcn/ui, under MIT.
/// `gpui-component`, which brings it, only says `Apache-2.0` in its manifest
/// and has no license for it.
#[test]
fn the_colors_in_the_binary_have_their_notice() {
    let file = licenses_file();
    let notice = "Copyright (c) 2023 shadcn";
    let (_, after) = file
        .split_once(notice)
        .unwrap_or_else(|| panic!("the file does not have: {notice}"));
    let permission = "Permission is hereby granted, free of charge, to any";
    assert!(after.trim_start().starts_with(permission), "no license");
}

// AC-16

#[test]
fn m8_2_ac16_m9_3_ac4_every_license_is_one_of_those_allowed() {
    let allowed = [
        "0BSD",
        "Apache-2.0",
        "BSD-2-Clause",
        "BSD-3-Clause",
        "BSL-1.0",
        "CC0-1.0",
        "ISC",
        "LLVM-exception",
        "MIT",
        "MPL-2.0",
        "Unicode-3.0",
        "Unlicense",
        "Zlib",
    ];
    let mut others = Vec::new();
    for (package, license) in crates_of_the_app() {
        let (name, _version) = package.split_once(' ').expect("a version");
        if (name, license.as_str()) == EXCEPTION {
            continue;
        }
        let names = license
            .split([' ', '/', '(', ')'])
            .filter(|name| !["", "OR", "AND", "WITH"].contains(name));
        for name in names {
            if !allowed.contains(&name) {
                others.push(format!("{package}: {name}"));
            }
        }
    }
    assert!(others.is_empty(), "not on the list: {others:?}");
}
