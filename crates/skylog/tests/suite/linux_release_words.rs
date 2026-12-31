//! What a person on Linux reads: README.md, the notes of a release, and what
//! a maintainer does for it. Spec M9-4, AC-10 to AC-18.

use crate::{
    readme_parts::{
        before_commands, blocks, commands, head, items, one_line, part, parts, prose, readme,
        section, text_of,
    },
    readme_text::assert_has,
};

const MAC: &str = "On a Mac";
const LINUX: &str = "On Linux";

/// The paragraphs that are no code, each as one line.
fn paragraphs(text: &str) -> Vec<String> {
    let paragraphs = prose(text);
    let paragraphs = paragraphs.split("\n\n").map(one_line);
    paragraphs.filter(|text| !text.is_empty()).collect()
}

fn sentences(text: &str) -> Vec<String> {
    let split = |text: String| -> Vec<String> { text.split(". ").map(str::to_owned).collect() };
    paragraphs(text).into_iter().flat_map(split).collect()
}

/// Asserts that one of `texts` has all of `words`.
#[track_caller]
fn assert_one_has(texts: &[String], words: &[&str]) {
    let has_all = |text: &String| words.iter().all(|word| text.contains(word));
    assert!(
        texts.iter().any(has_all),
        "none with {words:?} in {texts:#?}"
    );
}

/// Asserts that the section has only these two parts, in their order.
#[track_caller]
fn assert_two_parts(name: &str) {
    let parts = parts(&section(&readme(), name));
    let names: Vec<&str> = parts.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, [MAC, LINUX], "{name}");
}

// AC-10

#[test]
fn m9_4_ac10_the_head_names_both_systems_and_nothing_tells_of_the_aur() {
    let readme = readme();
    let sentences = sentences(&head(&readme));
    let what = sentences
        .iter()
        .find(|sentence| sentence.starts_with("Skylog is"));
    let what = what.unwrap_or_else(|| panic!("no 'Skylog is' in {sentences:#?}"));
    assert_has(what, &["Mac", "Linux"]);
    assert!(!readme.contains("AUR"), "README.md has AUR");
}

// AC-11

#[test]
fn m9_4_ac11_the_download_has_two_parts() {
    assert_two_parts("Download it");
    let mac = part(&section(&readme(), "Download it"), MAC);
    let words = [
        "brew install skyaktech/tap/skylog",
        "brew upgrade",
        "Without Homebrew",
        "https://github.com/skyaktech/skylog/releases",
        "/usr/local/bin/skylog",
    ];
    assert_has(&mac, &words);
}

#[test]
fn m9_4_ac11_what_linux_it_takes() {
    let linux = part(&section(&readme(), "Download it"), LINUX);
    let words = [
        "x86_64",
        "aarch64",
        "glibc 2.39",
        "Ubuntu 24.04",
        "Vulkan",
        "libvulkan1",
        "vulkan-loader",
        "vulkan-icd-loader",
    ];
    assert_has(&before_commands(&linux), &words);
    assert_has(&linux, &["https://github.com/skyaktech/skylog/releases"]);
}

#[test]
fn m9_4_ac11_the_two_ways_and_their_commands() {
    let linux = part(&section(&readme(), "Download it"), LINUX);
    let blocks = blocks(&linux);
    let block_with = |words: &[&str]| {
        let has_line = |block: &String| {
            let mut lines = block.lines();
            lines.any(|line| words.iter().all(|word| line.contains(word)))
        };
        let found = blocks.iter().position(has_line);
        found.unwrap_or_else(|| panic!("no line with {words:?} in {blocks:#?}"))
    };
    let archive = block_with(&["tar -xzf", "-C ~/.local", "--strip-components=1"]);
    let app_image = block_with(&["chmod +x"]);
    assert!(archive < app_image, "{blocks:#?}");
}

#[test]
fn m9_4_ac11_what_to_know_of_the_two_ways() {
    let linux = one_line(&part(&section(&readme(), "Download it"), LINUX));
    let words = [
        "login",
        "~/.local/bin",
        "PATH",
        "icon",
        "FUSE",
        "--appimage-extract-and-run",
    ];
    assert_has(&linux, &words);
}

// AC-12

#[test]
fn m9_4_ac12_from_the_file_manager() {
    let sentences = sentences(&section(&readme(), "Open your logs"));
    assert_one_has(&sentences, &["Linux", "Open With", "file manager"]);
}

// AC-13

#[test]
fn m9_4_ac13_the_keys_on_linux() {
    let text = prose(&section(&readme(), "Use it"));
    let after: Vec<&str> = text
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .skip_while(|line| line.starts_with('|'))
        .filter(|line| !line.starts_with('|'))
        .collect();
    let after = after.join("\n");
    let words = ["Linux", "Ctrl", "Cmd", "Alt", "Option"];
    assert_one_has(&sentences(&after), &words);
    assert_one_has(&paragraphs(&after), &["F6", "pane"]);
    assert_one_has(&paragraphs(&after), &["menus", "window", "mouse"]);
}

// AC-14

#[test]
fn m9_4_ac14_where_the_session_and_the_highlighters_are() {
    let readme = readme();
    for (name, words) in [
        (
            "Session",
            [
                "~/.local/state/skylog/session.json",
                "XDG_STATE_HOME",
                "~/Library/Application Support/skylog/session.json",
                "Linux",
            ],
        ),
        (
            "Highlighters",
            [
                "~/.config/skylog/highlighters.json",
                "XDG_CONFIG_HOME",
                "~/Library/Application Support/skylog/highlighters.json",
                "Linux",
            ],
        ),
    ] {
        assert_has(&prose(&section(&readme, name)), &words);
    }
}

// AC-15

#[test]
fn m9_4_ac15_the_limits_on_linux_are_among_the_limits() {
    let plan = items(&section(&text_of("PLAN.md"), "Limits on Linux"));
    let limits = items(&section(&readme(), "Limits"));
    assert_eq!(limits.len(), 6 + plan.len(), "{limits:#?}");
    for words in [["No key opens the menus"], ["not at its place"]] {
        assert_one_has(&plan, &words);
        assert_one_has(&limits, &words);
    }
}

// AC-16

#[test]
fn m9_4_ac16_the_build_has_two_parts() {
    assert_two_parts("Build it");
}

#[test]
fn m9_4_ac16_what_a_build_on_linux_needs_and_its_commands() {
    let linux = part(&section(&readme(), "Build it"), LINUX);
    let words = [
        "pkg-config",
        "libfontconfig-dev",
        "libxcb1-dev",
        "libxkbcommon-dev",
        "libxkbcommon-x11-dev",
        "rustup",
    ];
    assert_has(&before_commands(&linux), &words);
    let commands = commands(&linux);
    for command in [
        "git clone https://github.com/skyaktech/skylog.git",
        "cargo build --release",
    ] {
        assert_one_has(&commands, &[command]);
    }
}

// AC-17

#[test]
fn m9_4_ac17_the_notes_of_a_release_tell_of_linux() {
    let notes = text_of(".github/release-notes.md");
    assert_has(&notes, &["Linux", "glibc 2.39", ".tar.gz", "AppImage"]);
}

// AC-18

#[test]
fn m9_4_ac18_a_maintainer_reads_of_the_files_for_linux() {
    let release = section(&text_of("CONTRIBUTING.md"), "Make a release");
    let steps = release.split("\n### ").next().unwrap_or_default();
    let linux: Vec<&str> = steps
        .lines()
        .filter(|line| line.contains("Linux"))
        .collect();
    assert_has(&linux.join("\n"), &["draft", "CI"]);

    let checks = items(&part(&release, "Before publishing a draft"));
    assert_one_has(&checks, &["Linux"]);
}

#[test]
fn m9_4_ac18_agents_md_names_the_script_for_the_benches() {
    let speed = section(&text_of("AGENTS.md"), "Speed");
    assert_has(&speed, &["scripts/bench-linux.sh"]);
}
