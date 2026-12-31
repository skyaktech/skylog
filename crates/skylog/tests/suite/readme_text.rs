//! What README.md says, section by section. Spec M8-4, AC-3, AC-4, AC-7 and
//! AC-9 to AC-13.

use crate::readme_parts::{
    attributes, before_commands, commands, head, items, links, one_line, part, prose, readme,
    section, section_names, text_of,
};

/// Asserts that `text` has each of `words`.
#[track_caller]
pub fn assert_has(text: &str, words: &[&str]) {
    for word in words {
        assert!(text.contains(word), "no '{word}' in: {text}");
    }
}

// AC-3

#[test]
fn m8_4_ac3_the_picture_and_the_name_come_first() {
    let head = head(&readme());
    let mut lines = head.lines().filter(|line| !line.trim().is_empty());
    let picture = lines.next().expect("an empty head");
    for (name, value) in [
        ("src", "docs/icon.png"),
        ("width", "128"),
        ("height", "128"),
    ] {
        assert_eq!(attributes(picture, name), [value], "{name} in {picture}");
    }
    assert_eq!(lines.next(), Some("# Skylog"));
}

#[test]
fn m8_4_ac3_the_sections_in_their_order() {
    let expected = [
        "How fast it is",
        "Download it",
        "Open your logs",
        "Use it",
        "Tabs",
        "Session",
        "Filter",
        "Find",
        "Marks",
        "Highlighters",
        "Follow",
        "Limits",
        "Build it",
        "Contributing",
        "License",
    ];
    assert_eq!(section_names(&readme()), expected);
}

// AC-4

#[test]
fn m8_4_ac4_a_sentence_and_then_a_list_of_what_it_does() {
    let head = head(&readme());
    let (_, after_name) = head.split_once("# Skylog\n").expect("no '# Skylog'");
    let (before_list, _) = after_name.split_once("\n- ").expect("no list");
    let has_sentence = before_list
        .split("\n\n")
        .map(str::trim)
        .any(|part| !part.starts_with(['<', '!', '[']) && part.ends_with('.'));
    assert!(has_sentence, "no sentence before the list: {before_list}");
    let items = items(&head);
    assert!(items.len() >= 5, "not five items: {items:#?}");
}

#[test]
fn m8_4_ac4_a_screenshot_for_light_and_for_dark() {
    let head = head(&readme());
    let (_, picture) = head.split_once("<picture>").expect("no <picture>");
    let (picture, _) = picture.split_once("</picture>").expect("no </picture>");
    let tags = |name: &str| -> Vec<&str> {
        let tags = picture.split('<').skip(1);
        tags.filter(|tag| tag.split_whitespace().next() == Some(name))
            .collect()
    };
    let dark: Vec<_> = tags("source")
        .into_iter()
        .filter(|tag| attributes(tag, "media") == ["(prefers-color-scheme: dark)"])
        .flat_map(|tag| attributes(tag, "srcset"))
        .collect();
    assert_eq!(dark, ["docs/screenshot-dark.png"], "{picture}");
    let others: Vec<_> = tags("img")
        .into_iter()
        .flat_map(|tag| attributes(tag, "src"))
        .collect();
    assert_eq!(others, ["docs/screenshot-light.png"], "{picture}");
}

// AC-7

#[test]
fn m8_4_ac7_what_mac_it_takes_and_where_the_download_is() {
    let before = before_commands(&part(&section(&readme(), "Download it"), "On a Mac"));
    let releases = "https://github.com/skyaktech/skylog/releases";
    assert_has(&before, &["Apple silicon", "macOS 14", releases]);
}

// AC-9

#[test]
fn m8_4_ac9_from_finder_and_from_the_dock() {
    let section = one_line(&prose(&section(&readme(), "Open your logs")));
    let words = ["Open With", "Dock", ".log", "Get Info", "Change All"];
    assert_has(&section, &words);
}

// AC-10

#[test]
fn m8_4_ac10_cargo_is_only_in_build_it() {
    let readme = readme();
    let count = |text: &str| text.to_lowercase().matches("cargo").count();
    let build = section(&readme, "Build it");
    assert_eq!(count(&readme), count(&build), "'cargo' is elsewhere too");
}

#[test]
fn m8_4_ac10_the_commands_of_tabs_and_session_are_those_of_skylog() {
    let readme = readme();
    let mut all = commands(&section(&readme, "Tabs"));
    all.extend(commands(&section(&readme, "Session")));
    for command in &all {
        let first = command.split_whitespace().next();
        assert_eq!(first, Some("skylog"), "{command}");
    }
    for expected in [
        "skylog server.log worker.log",
        "skylog -- -odd-name.log",
        "skylog --no-session server.log",
    ] {
        assert!(
            all.iter().any(|command| command == expected),
            "no '{expected}' in {all:#?}"
        );
    }
}

// AC-11

#[test]
fn m8_4_ac11_the_six_limits_of_the_plan() {
    let words = [
        "UTF-16",
        "lookaround",
        "4 MiB",
        "32",
        "switched off",
        "1,024",
    ];
    for (file, name, more) in [
        ("PLAN.md", "Limits in v0.1", &[][..]),
        // And those of Linux, since spec M9-4.
        (
            "README.md",
            "Limits",
            &["No key opens the menus", "not at its place"],
        ),
    ] {
        let words = [&words, more].concat();
        let items = items(&section(&text_of(file), name));
        assert_eq!(items.len(), words.len(), "{file}: {items:#?}");
        for word in &words {
            let has_word = items.iter().any(|item| item.contains(*word));
            assert!(has_word, "{file}: no '{word}' in {items:#?}");
        }
        for item in &items {
            let has_word = words.iter().any(|word| item.contains(*word));
            assert!(has_word, "{file}: another limit: {item}");
        }
    }
}

// AC-12

#[test]
fn m8_4_ac12_what_a_build_needs_and_its_commands() {
    let part = part(&section(&readme(), "Build it"), "On a Mac");
    let before = before_commands(&part);
    assert_has(&before, &["Apple silicon", "Xcode", "rustup"]);
    let commands = commands(&part);
    for expected in [
        "git clone https://github.com/skyaktech/skylog.git",
        "scripts/make-app.sh",
    ] {
        assert!(
            commands.iter().any(|command| command.contains(expected)),
            "no '{expected}' in {commands:#?}"
        );
    }
}

// AC-13

#[test]
fn m8_4_ac13_the_links_of_contributing_and_license() {
    let readme = readme();
    for (name, files) in [
        ("Contributing", &["CONTRIBUTING.md"][..]),
        ("License", &["LICENSE", "THIRD-PARTY-LICENSES.txt"]),
    ] {
        let links = links(&section(&readme, name));
        for file in files {
            assert!(
                links.iter().any(|link| link == file),
                "{name}: no link to {file} in {links:?}"
            );
        }
    }
}
