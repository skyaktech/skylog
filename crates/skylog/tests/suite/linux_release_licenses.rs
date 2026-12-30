//! The notice for the file of KDE that the build for Linux has code from.
//! Spec M9-4, AC-7. If it is missing, run `scripts/licenses.sh`.

use crate::readme_parts::{one_line, text_of};

#[test]
fn m9_4_ac7_the_notice_and_then_the_text_of_its_license() {
    let file = text_of("THIRD-PARTY-LICENSES.txt");
    let lines: Vec<&str> = file.lines().map(str::trim).collect();
    let place = |from: usize, text: &str| {
        let found = lines[from..].iter().position(|line| *line == text);
        from + found.unwrap_or_else(|| panic!("no line '{text}' after line {from}"))
    };

    let file_of_kde = lines.iter().position(|line| line.contains("blur.xml"));
    let file_of_kde = file_of_kde.expect("no blur.xml");
    // The list of crates has the first of these too, far from here.
    let around = &lines[file_of_kde.saturating_sub(15)..(file_of_kde + 15).min(lines.len())];
    let notice = one_line(&around.join(" "));
    for name in [
        "wayland-protocols-plasma",
        "Martin Gräßlin",
        "Marco Martin",
        "LGPL-2.1-or-later",
    ] {
        assert!(notice.contains(name), "no '{name}' in: {notice}");
    }

    let title = place(file_of_kde, "GNU LESSER GENERAL PUBLIC LICENSE");
    let version = place(title, "Version 2.1, February 1999");
    let text = one_line(&lines[version..].join(" "));
    for part in [
        "6. As an exception to the Sections above",
        "END OF TERMS AND CONDITIONS",
    ] {
        assert!(text.contains(part), "the text does not have: {part}");
    }
}
