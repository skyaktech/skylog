//! Where the links of README.md and CONTRIBUTING.md go. Spec M8-4, AC-5.

use crate::{
    bundle_app::{repository, tool},
    readme_parts::{headings, links, readme, text_of},
};

/// The files of the repository, also those that are not committed yet, but
/// none that git ignores. With their names in upper and lower case, which
/// GitHub tells apart and a Mac does not.
fn files() -> Vec<String> {
    let root = repository();
    let args = ["--no-optional-locks", "-C", root.to_str().unwrap()];
    let list = [
        "ls-files",
        "--cached",
        "--others",
        "--exclude-standard",
        "-z",
    ];
    let output = tool("git", args.into_iter().chain(list));
    String::from_utf8(output.stdout)
        .expect("names in UTF-8")
        .split_terminator('\0')
        // One that is deleted is listed until that is committed.
        .filter(|name| root.join(name).is_file())
        .map(str::to_owned)
        .collect()
}

/// The addresses that GitHub makes of the headings: in lower case, without
/// punctuation, with `-` for a space, and with a number if there was the same
/// one before.
fn addresses(text: &str) -> Vec<String> {
    let mut plain: Vec<String> = Vec::new();
    let mut addresses = Vec::new();
    for heading in headings(text) {
        let address: String = heading
            .to_lowercase()
            .chars()
            .filter(|&c| c.is_alphanumeric() || " -_".contains(c))
            .map(|c| if c == ' ' { '-' } else { c })
            .collect();
        let before = plain.iter().filter(|other| **other == address).count();
        addresses.push(match before {
            0 => address.clone(),
            _ => format!("{address}-{before}"),
        });
        plain.push(address);
    }
    addresses
}

#[test]
fn m8_4_ac5_every_link_to_a_file_names_one_of_the_repository() {
    let files = files();
    for (page, some) in [
        (
            "README.md",
            &[
                "docs/icon.png",
                "docs/screenshot-dark.png",
                "docs/screenshot-light.png",
                "CONTRIBUTING.md",
            ][..],
        ),
        ("CONTRIBUTING.md", &[]),
    ] {
        let links = links(&text_of(page));
        for link in some {
            assert!(links.iter().any(|found| found == link), "{page}: no {link}");
        }
        let elsewhere = |link: &&String| link.starts_with("https://") || link.starts_with('#');
        for link in links.iter().filter(|link| !elsewhere(link)) {
            // It may go to a heading of that file.
            let name = link.split('#').next().unwrap_or_default();
            assert!(
                files.iter().any(|file| file == name),
                "{page}: no file for {link}"
            );
        }
    }
}

#[test]
fn m8_4_ac5_every_link_to_a_heading_names_one() {
    let readme = readme();
    let addresses = addresses(&readme);
    // One word, and two.
    for expected in ["tabs", "use-it"] {
        assert!(
            addresses.iter().any(|address| address == expected),
            "no heading for #{expected} in {addresses:?}"
        );
    }
    for link in links(&readme) {
        if let Some(address) = link.strip_prefix('#') {
            assert!(
                addresses.iter().any(|found| found == address),
                "no heading for {link} in {addresses:?}"
            );
        }
    }
}
