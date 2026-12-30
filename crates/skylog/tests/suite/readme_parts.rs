//! README.md and the other texts of the repository, taken apart: sections,
//! commands, lists, tables and links. Spec M8-4.

use std::fs;

use crate::bundle_app::repository;

/// The text of a file of the repository.
#[track_caller]
pub fn text_of(name: &str) -> String {
    let path = repository().join(name);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

#[track_caller]
pub fn readme() -> String {
    text_of("README.md")
}

/// Every line, and whether it is of a block of code. The lines that start and
/// end a block are.
fn lines(text: &str) -> Vec<(&str, bool)> {
    let mut is_code = false;
    text.lines()
        .map(|line| {
            let is_fence = line.trim_start().starts_with("```");
            let of_code = is_code || is_fence;
            is_code ^= is_fence;
            (line, of_code)
        })
        .collect()
}

/// The text without its blocks of code.
pub fn prose(text: &str) -> String {
    let lines = lines(text).into_iter();
    let kept: Vec<&str> = lines
        .filter(|(_, is_code)| !is_code)
        .map(|(line, _)| line)
        .collect();
    kept.join("\n")
}

/// Every heading, of any level.
pub fn headings(text: &str) -> Vec<String> {
    prose(text)
        .lines()
        .filter_map(|line| {
            let title = line.trim_start_matches('#');
            let is_heading = title.len() < line.len() && title.starts_with(' ');
            is_heading.then(|| title.trim().to_owned())
        })
        .collect()
}

/// What stands before the first heading that starts with `## `, and then each
/// of these with what follows it.
fn split(text: &str) -> (String, Vec<(String, String)>) {
    let mut head = String::new();
    let mut sections: Vec<(String, String)> = Vec::new();
    for (line, is_code) in lines(text) {
        match line.strip_prefix("## ") {
            Some(title) if !is_code => sections.push((title.trim().to_owned(), String::new())),
            _ => {
                let part = sections.last_mut().map_or(&mut head, |(_, body)| body);
                part.push_str(line);
                part.push('\n');
            }
        }
    }
    (head, sections)
}

pub fn head(text: &str) -> String {
    split(text).0
}

/// The headings that start with `## `.
pub fn section_names(text: &str) -> Vec<String> {
    let sections = split(text).1.into_iter();
    sections.map(|(name, _)| name).collect()
}

/// What follows the heading `name`, up to the next one that starts with `## `.
#[track_caller]
pub fn section(text: &str, name: &str) -> String {
    let mut sections = split(text).1.into_iter();
    let found = sections.find(|(title, _)| title == name);
    found.unwrap_or_else(|| panic!("no section '{name}'")).1
}

/// Each heading that starts with `### `, with what follows it, up to the next
/// heading of any level.
pub fn parts(section: &str) -> Vec<(String, String)> {
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut is_open = false;
    for (line, is_code) in lines(section) {
        if let Some(title) = line.strip_prefix("### ").filter(|_| !is_code) {
            parts.push((title.trim().to_owned(), String::new()));
            is_open = true;
        } else if !is_code && !headings(line).is_empty() {
            is_open = false;
        } else if is_open {
            let (_, body) = parts.last_mut().expect("a part");
            body.push_str(line);
            body.push('\n');
        }
    }
    parts
}

/// What follows the heading `name` that starts with `### `.
#[track_caller]
pub fn part(section: &str, name: &str) -> String {
    let mut parts = parts(section).into_iter();
    let found = parts.find(|(title, _)| title == name);
    found.unwrap_or_else(|| panic!("no part '{name}'")).1
}

fn starts_commands(line: &str) -> bool {
    line.trim() == "```sh"
}

/// The blocks that start with "```sh". A block in a list is indented, and its
/// lines lose that here.
pub fn blocks(text: &str) -> Vec<String> {
    let mut blocks: Vec<String> = Vec::new();
    let mut indent = None;
    for (line, is_code) in lines(text) {
        match indent {
            None if is_code && starts_commands(line) => {
                indent = Some(line.len() - line.trim_start().len());
                blocks.push(String::new());
            }
            Some(_) if line.trim_start().starts_with("```") => indent = None,
            Some(indent) => {
                let blank = line.len() - line.trim_start().len();
                let block = blocks.last_mut().expect("a block");
                block.push_str(&line[blank.min(indent)..]);
                block.push('\n');
            }
            None => {}
        }
    }
    blocks
}

/// These blocks, as one script.
pub fn script(text: &str) -> String {
    blocks(text).concat()
}

/// The commands of these blocks, without comments. One that goes on after a
/// `\` is one command.
pub fn commands(text: &str) -> Vec<String> {
    script(text)
        .replace("\\\n", " ")
        .lines()
        .map(|line| line.split(" #").next().unwrap_or_default().trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// What stands before the first command, with single spaces.
#[track_caller]
pub fn before_commands(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.iter().position(|line| starts_commands(line));
    let first = first.unwrap_or_else(|| panic!("no commands in: {text}"));
    one_line(&lines[..first].join("\n"))
}

pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The items of its lists that start with `- `, each with the lines that go on
/// with it. Items below an item belong to that.
pub fn items(text: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    let mut goes_on = false;
    for line in prose(text).lines() {
        if let Some(item) = line.strip_prefix("- ") {
            items.push(item.to_owned());
            goes_on = true;
        } else if goes_on && line.starts_with(' ') {
            let item = items.last_mut().expect("an item");
            item.push(' ');
            item.push_str(line.trim());
        } else {
            goes_on = false;
        }
    }
    items
}

/// The cells of every line of its tables.
pub fn rows(text: &str) -> Vec<Vec<String>> {
    prose(text)
        .lines()
        .filter_map(|line| line.trim().strip_prefix('|')?.strip_suffix('|'))
        .map(|line| line.split('|').map(|cell| cell.trim().to_owned()).collect())
        .collect()
}

/// Its tables, each with the text that stands before it, from the end of the
/// table before.
pub fn tables(text: &str) -> Vec<(String, Vec<Vec<String>>)> {
    let mut tables: Vec<(String, Vec<Vec<String>>)> = Vec::new();
    let mut before = String::new();
    let mut goes_on = false;
    for line in prose(text).lines() {
        let row = rows(line);
        if row.is_empty() {
            before.push_str(line);
            before.push('\n');
            goes_on = false;
            continue;
        }
        if !goes_on {
            tables.push((std::mem::take(&mut before), Vec::new()));
            goes_on = true;
        }
        tables.last_mut().expect("a table").1.extend(row);
    }
    tables
}

/// The values of the attribute `name` in the HTML of the text.
pub fn attributes(text: &str, name: &str) -> Vec<String> {
    let start = format!("{name}=\"");
    text.match_indices(&start)
        .filter(|&(at, _)| text[..at].ends_with(char::is_whitespace))
        .filter_map(|(at, _)| text[at + start.len()..].split('"').next())
        .map(str::to_owned)
        .collect()
}

/// Where every link and every picture goes, in Markdown and in HTML. What is
/// in code is no link.
pub fn links(text: &str) -> Vec<String> {
    let prose: Vec<String> = prose(text)
        .lines()
        .map(|line| line.split('`').step_by(2).collect())
        .collect();
    let mut links: Vec<String> = prose
        .iter()
        // `[name]: target`, which links by name use.
        .filter_map(|line| line.trim().strip_prefix('[')?.split_once("]: "))
        .map(|(_, target)| target.to_owned())
        .collect();
    let prose = prose.join("\n");
    links.extend(
        prose
            .split("](")
            .skip(1)
            .filter_map(|rest| rest.split(')').next())
            .map(str::to_owned),
    );
    for name in ["src", "srcset", "href"] {
        links.extend(attributes(&prose, name));
    }
    links
        .iter()
        // A title may follow.
        .filter_map(|link| link.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}
