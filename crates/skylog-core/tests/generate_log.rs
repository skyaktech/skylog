//! The `generate-log` binary, run as a real process in temporary folders.
//!
//! Every run that should write gets a small `--lines`, so that a mistake in
//! the command never writes the default 8 GB.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use skylog_core::source::{LineSource, SyntheticLog};
use tempfile::TempDir;

const U64_MAX_PLUS_ONE: &str = "18446744073709551616";

fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

/// Runs `generate-log` with `args`, inside `dir`.
fn generate(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_generate-log"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run generate-log")
}

fn text(path: &Path) -> &str {
    path.to_str().expect("temporary paths are UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_success(output: &Output) {
    assert_eq!(
        output.status.code(),
        Some(0),
        "exit code; stderr: {}",
        stderr(output)
    );
}

/// Exit code 1, nothing on stdout, and every word in the first line of stderr.
fn assert_refused(output: &Output, words: &[&str]) {
    let message = stderr(output);
    assert_eq!(
        output.status.code(),
        Some(1),
        "exit code; stderr: {message}"
    );
    assert!(
        output.stdout.is_empty(),
        "stdout is not empty: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let first = message.lines().next().unwrap_or("");
    for word in words {
        assert!(
            first.contains(word),
            "first line of stderr {first:?} does not contain {word:?}"
        );
    }
}

fn assert_folder_empty(dir: &Path) {
    let entries: Vec<PathBuf> = fs::read_dir(dir)
        .expect("read the temporary folder")
        .map(|entry| entry.expect("read a folder entry").path())
        .collect();
    assert!(entries.is_empty(), "the folder is not empty: {entries:?}");
}

/// Line `index` as the spec says: the `SyntheticLog` text repeated with one
/// space between the copies, cut to `line_bytes - 1` bytes, then `\n`.
fn expected_line(index: u64, line_bytes: usize) -> Vec<u8> {
    let text = SyntheticLog::new(u64::MAX)
        .line(index)
        .expect("SyntheticLog has every line below its count");
    let mut line = Vec::with_capacity(line_bytes + text.len() + 1);
    while line.len() < line_bytes - 1 {
        if !line.is_empty() {
            line.push(b' ');
        }
        line.extend_from_slice(text.as_bytes());
    }
    line.truncate(line_bytes - 1);
    line.push(b'\n');
    line
}

/// Generates `lines` lines of `line_bytes` bytes and returns the file.
fn generate_file(dir: &TempDir, lines: u64, line_bytes: usize) -> Vec<u8> {
    let path = dir.path().join(format!("{lines}x{line_bytes}.log"));
    let output = generate(
        dir.path(),
        &[
            "--lines",
            &lines.to_string(),
            "--line-bytes",
            &line_bytes.to_string(),
            text(&path),
        ],
    );
    assert_success(&output);
    fs::read(&path).expect("read the generated file")
}

/// Compares every line of `bytes` with `expected_line`.
fn assert_synthetic(bytes: &[u8], lines: u64, line_bytes: usize) {
    assert_eq!(
        bytes.len() as u64,
        lines * line_bytes as u64,
        "file length for {lines} lines of {line_bytes} bytes"
    );
    for (index, line) in bytes.chunks(line_bytes).enumerate() {
        let expected = expected_line(index as u64, line_bytes);
        if line != expected.as_slice() {
            let shown = 200.min(line_bytes);
            panic!(
                "line {index} of {line_bytes} bytes differs\n   got (start): {:?}\nwanted (start): {:?}",
                String::from_utf8_lossy(&line[..shown]),
                String::from_utf8_lossy(&expected[..shown]),
            );
        }
    }
}

// The file

#[test]
fn ac1_lines_of_exactly_the_given_length() {
    let dir = temp_dir();
    let cases: [(u64, usize); 6] = [
        (1, 1),
        (7, 3),
        (1_000, 125),
        (150_000, 100), // 15 MB
        (3, 4_000_000), // 12 MB
        (2, 300),
    ];
    for (lines, line_bytes) in cases {
        let bytes = generate_file(&dir, lines, line_bytes);
        assert_eq!(
            bytes.len() as u64,
            lines * line_bytes as u64,
            "file length for {lines} lines of {line_bytes} bytes"
        );
        for (index, line) in bytes.chunks(line_bytes).enumerate() {
            assert_eq!(
                line.len(),
                line_bytes,
                "length of line {index} for {lines} lines of {line_bytes} bytes"
            );
            assert_eq!(
                line.last(),
                Some(&b'\n'),
                "line {index} for {lines} lines of {line_bytes} bytes does not end in \\n"
            );
            assert!(
                !line[..line_bytes - 1].contains(&b'\n'),
                "line {index} for {lines} lines of {line_bytes} bytes has a \\n inside"
            );
        }
    }
}

#[test]
fn ac2_line_0_of_one_byte_is_empty() {
    let dir = temp_dir();
    assert_eq!(generate_file(&dir, 1, 1), b"\n");
}

#[test]
fn ac2_line_0_of_30_bytes() {
    let dir = temp_dir();
    assert_eq!(
        String::from_utf8(generate_file(&dir, 1, 30)).unwrap(),
        "1767225600.000 ERROR [worker-\n"
    );
}

#[test]
fn ac2_line_0_of_95_bytes() {
    let dir = temp_dir();
    assert_eq!(
        String::from_utf8(generate_file(&dir, 1, 95)).unwrap(),
        "1767225600.000 ERROR [worker-13] http::server: request e220a8397b1dcdaf user=70205 took 4496ms\n"
    );
}

#[test]
fn ac2_line_0_of_125_bytes() {
    let dir = temp_dir();
    assert_eq!(
        String::from_utf8(generate_file(&dir, 1, 125)).unwrap(),
        "1767225600.000 ERROR [worker-13] http::server: request e220a8397b1dcdaf user=70205 took 4496ms 1767225600.000 ERROR [worker-\n"
    );
}

#[test]
fn ac2_every_line_below_at_and_above_the_text_length() {
    let dir = temp_dir();
    // The text is 88 to 94 bytes long, so B - 1 of 87 to 95 cuts some lines
    // and repeats others in the same file.
    for line_bytes in [2, 50, 88, 89, 90, 91, 92, 93, 94, 95, 96, 150, 300] {
        let bytes = generate_file(&dir, 2_000, line_bytes);
        assert_synthetic(&bytes, 2_000, line_bytes);
    }
}

#[test]
fn ac2_every_line_of_200_000() {
    let dir = temp_dir();
    let bytes = generate_file(&dir, 200_000, 92);
    assert_synthetic(&bytes, 200_000, 92);
}

#[test]
fn ac2_every_line_of_the_default_length() {
    let dir = temp_dir();
    let bytes = generate_file(&dir, 10_000, 125);
    assert_synthetic(&bytes, 10_000, 125);
}

#[test]
fn ac2_a_line_of_5_mb() {
    let dir = temp_dir();
    let bytes = generate_file(&dir, 2, 5_000_000);
    assert_synthetic(&bytes, 2, 5_000_000);
}

#[test]
fn ac3_no_lines_makes_an_empty_file() {
    let dir = temp_dir();
    let path = dir.path().join("empty.log");
    let output = generate(dir.path(), &["--lines", "0", text(&path)]);
    assert_success(&output);
    assert_eq!(fs::read(&path).expect("the empty file exists"), b"");
}

#[test]
fn ac3_no_lines_of_a_given_length_makes_an_empty_file() {
    let dir = temp_dir();
    let path = dir.path().join("empty.log");
    let output = generate(
        dir.path(),
        &["--lines", "0", "--line-bytes", "7", text(&path)],
    );
    assert_success(&output);
    assert_eq!(fs::read(&path).expect("the empty file exists"), b"");
}

#[test]
fn ac4_line_bytes_defaults_to_125() {
    let dir = temp_dir();
    let path = dir.path().join("default.log");
    let output = generate(dir.path(), &["--lines", "40", text(&path)]);
    assert_success(&output);
    let bytes = fs::read(&path).expect("read the generated file");
    assert_synthetic(&bytes, 40, 125);
}

#[test]
fn ac4_options_before_and_after_file_in_any_order() {
    let dir = temp_dir();
    let path = dir.path().join("order.log");
    let file = text(&path);
    let orders: [[&str; 5]; 6] = [
        ["--lines", "3", "--line-bytes", "10", file],
        ["--line-bytes", "10", "--lines", "3", file],
        [file, "--lines", "3", "--line-bytes", "10"],
        [file, "--line-bytes", "10", "--lines", "3"],
        ["--lines", "3", file, "--line-bytes", "10"],
        ["--line-bytes", "10", file, "--lines", "3"],
    ];
    for args in orders {
        let output = generate(dir.path(), &args);
        assert_success(&output);
        let bytes = fs::read(&path).expect("read the generated file");
        assert_synthetic(&bytes, 3, 10);
        fs::remove_file(&path).expect("remove the file for the next order");
    }
}

#[test]
fn ac4_lines_after_file_with_the_default_length() {
    let dir = temp_dir();
    let path = dir.path().join("after.log");
    let output = generate(dir.path(), &[text(&path), "--lines", "5"]);
    assert_success(&output);
    let bytes = fs::read(&path).expect("read the generated file");
    assert_synthetic(&bytes, 5, 125);
}

fn assert_usage(flag: &str) {
    let dir = temp_dir();
    let output = generate(dir.path(), &[flag]);
    assert_success(&output);
    let usage = String::from_utf8_lossy(&output.stdout);
    for word in ["--lines", "--line-bytes", "FILE", "64000000", "125"] {
        assert!(
            usage.contains(word),
            "usage for {flag} does not contain {word:?}:\n{usage}"
        );
    }
}

#[test]
fn ac5_long_help_prints_the_usage() {
    assert_usage("--help");
}

#[test]
fn ac5_short_help_prints_the_usage() {
    assert_usage("-h");
}

// Refusing

#[test]
fn ac6_an_existing_file_stays_as_it_was() {
    let dir = temp_dir();
    let path = dir.path().join("existing.log");
    fs::write(&path, b"keep me\n").unwrap();
    let output = generate(dir.path(), &["--lines", "2", text(&path)]);
    assert_refused(&output, &[text(&path)]);
    assert_eq!(fs::read(&path).unwrap(), b"keep me\n");
}

#[test]
fn ac6_an_existing_folder_stays_as_it_was() {
    let dir = temp_dir();
    let path = dir.path().join("folder");
    fs::create_dir(&path).unwrap();
    let output = generate(dir.path(), &["--lines", "2", text(&path)]);
    assert_refused(&output, &[text(&path)]);
    assert!(path.is_dir(), "the folder is gone");
    assert_folder_empty(&path);
}

#[test]
fn ac6_a_link_to_a_file_stays_as_it_was() {
    let dir = temp_dir();
    let target = dir.path().join("target.log");
    fs::write(&target, b"keep me\n").unwrap();
    let link = dir.path().join("link.log");
    symlink(&target, &link).unwrap();
    let output = generate(dir.path(), &["--lines", "2", text(&link)]);
    assert_refused(&output, &[text(&link)]);
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link is no longer a link"
    );
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert_eq!(fs::read(&target).unwrap(), b"keep me\n");
}

#[test]
fn ac6_a_link_to_nothing_stays_and_its_target_is_not_created() {
    let dir = temp_dir();
    let target = dir.path().join("missing.log");
    let link = dir.path().join("dangling.log");
    symlink(&target, &link).unwrap();
    let output = generate(dir.path(), &["--lines", "2", text(&link)]);
    assert_refused(&output, &[text(&link)]);
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link is no longer a link"
    );
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert!(
        fs::symlink_metadata(&target).is_err(),
        "the target of the link was created"
    );
}

/// Runs `args` in an empty folder, where `{}` stands for a path in it, and
/// checks that it is refused with `words` and that the folder stays empty.
fn assert_wrong_arguments(args: &[&str], words: &[&str]) {
    let dir = temp_dir();
    let file = dir.path().join("out.log");
    let args: Vec<&str> = args
        .iter()
        .map(|&arg| if arg == "{}" { text(&file) } else { arg })
        .collect();
    let output = generate(dir.path(), &args);
    assert_refused(&output, words);
    assert_folder_empty(dir.path());
}

#[test]
fn ac7_no_arguments_asks_for_file() {
    assert_wrong_arguments(&[], &["FILE"]);
}

#[test]
fn ac7_options_without_file_ask_for_file() {
    assert_wrong_arguments(&["--lines", "2", "--line-bytes", "10"], &["FILE"]);
}

#[test]
fn ac7_a_second_file_is_named() {
    let dir = temp_dir();
    let first = dir.path().join("first.log");
    let second = dir.path().join("second.log");
    let output = generate(dir.path(), &["--lines", "2", text(&first), text(&second)]);
    assert_refused(&output, &[text(&second)]);
    assert_folder_empty(dir.path());
}

#[test]
fn ac7_an_unknown_option_is_named() {
    assert_wrong_arguments(&["--lines", "2", "--size", "5", "{}"], &["--size"]);
}

#[test]
fn ac7_lines_without_its_value_is_named() {
    assert_wrong_arguments(&["--line-bytes", "1", "{}", "--lines"], &["--lines"]);
}

#[test]
fn ac7_line_bytes_without_its_value_is_named() {
    assert_wrong_arguments(&["--lines", "2", "{}", "--line-bytes"], &["--line-bytes"]);
}

const NOT_WHOLE_NUMBERS: [&str; 4] = ["1.5", "-1", "ten", U64_MAX_PLUS_ONE];

#[test]
fn ac7_lines_that_is_not_a_whole_number_is_named_with_its_value() {
    for value in NOT_WHOLE_NUMBERS {
        assert_wrong_arguments(
            &["--line-bytes", "1", "--lines", value, "{}"],
            &["--lines", value],
        );
    }
}

#[test]
fn ac7_line_bytes_that_is_not_a_whole_number_is_named_with_its_value() {
    for value in NOT_WHOLE_NUMBERS {
        assert_wrong_arguments(
            &["--lines", "2", "--line-bytes", value, "{}"],
            &["--line-bytes", value],
        );
    }
}

#[test]
fn ac7_line_bytes_of_0_is_named() {
    assert_wrong_arguments(
        &["--lines", "2", "--line-bytes", "0", "{}"],
        &["--line-bytes"],
    );
}

#[test]
fn ac7_a_file_larger_than_u64_max_is_too_large() {
    let cases: [&[&str]; 3] = [
        // 2^64 exactly.
        &["--lines", "4294967296", "--line-bytes", "4294967296", "{}"],
        &["--lines", "18446744073709551615", "--line-bytes", "2", "{}"],
        // With the default of 64000000 lines.
        &["--line-bytes", "18446744073709551615", "{}"],
    ];
    for args in cases {
        assert_wrong_arguments(args, &["too large"]);
    }
}

#[test]
fn ac8_a_missing_folder_is_named() {
    let dir = temp_dir();
    let missing = dir.path().join("missing");
    let path = missing.join("out.log");
    let output = generate(dir.path(), &["--lines", "2", text(&path)]);
    assert_refused(&output, &[text(&path)]);
    assert!(
        fs::symlink_metadata(&missing).is_err(),
        "the missing folder was created"
    );
    assert_folder_empty(dir.path());
}
