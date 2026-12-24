//! The texts of the status bar.

use std::io::ErrorKind;

use skylog_core::file::{Progress, Status};

/// The number of lines, with a comma every three digits: `1,000 lines`.
pub fn lines(count: u64) -> String {
    let unit = if count == 1 { "line" } else { "lines" };
    format!("{} {unit}", grouped(count))
}

/// The size of a file, in units of 1000 as in the Finder, with two decimals
/// that are cut: `1.23 MB`.
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
    match bytes {
        1 => return "1 byte".to_string(),
        0..1000 => return format!("{bytes} bytes"),
        _ => {}
    }
    let mut unit = 1000;
    let mut name = UNITS[0];
    for next in &UNITS[1..] {
        if bytes / unit < 1000 {
            break;
        }
        unit *= 1000;
        name = next;
    }
    let hundredths = u128::from(bytes) * 100 / u128::from(unit);
    format!("{}.{:02} {name}", hundredths / 100, hundredths % 100)
}

/// The part of a file that is indexed, rounded down: `Indexing 42%`.
pub fn indexing(progress: Progress) -> String {
    format!("Indexing {}%", percent(progress.indexed, progress.total))
}

/// The right text for a file that is not at its path. `None` for
/// `Status::Followed`.
pub fn file_status(status: Status) -> Option<&'static str> {
    match status {
        Status::Followed => None,
        Status::Missing => Some("File is gone"),
        Status::NotAFile => Some("Not a file any more"),
        Status::Utf16 => Some("New file is UTF-16"),
        Status::Unreadable(ErrorKind::PermissionDenied) => Some("New file: no permission"),
        Status::Unreadable(_) => Some("New file cannot be read"),
    }
}

/// The right text once a followed file could not be read.
pub const FILE_UNREADABLE: &str = "File can no longer be read";

/// `Filtering stopped`
pub const FILTERING_STOPPED: &str = "Filtering stopped";

/// How far the chips are, rounded down: `Filtering 42%`. `done` of `total`,
/// in any unit. 0 of 0 is `Filtering 0%`, and more than `total` is
/// `Filtering 100%`.
pub fn filtering(done: u64, total: u64) -> String {
    format!("Filtering {}%", percent(done, total))
}

/// How far a search is, rounded down: `Searching 42%`. As `filtering`.
pub fn searching(done: u64, total: u64) -> String {
    format!("Searching {}%", percent(done, total))
}

/// `done` of `total` in percent, rounded down, at most 100. 0 of 0 is 0.
fn percent(done: u64, total: u64) -> u128 {
    if total == 0 {
        0
    } else {
        u128::from(done.min(total)) * 100 / u128::from(total)
    }
}

/// The lines shown by the filters, of the lines of the whole log found so
/// far: `1,234 of 64,000,000 lines`.
pub fn filtered(shown: u64, lines: u64) -> String {
    format!("{} of {}", grouped(shown), self::lines(lines))
}

/// A number with a comma every three digits: `1,234`.
pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() * 4 / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
