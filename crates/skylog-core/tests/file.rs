use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Seek, SeekFrom, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Barrier, mpsc};
use std::thread;
use std::time::Duration;

use proptest::prelude::*;
use proptest::sample::Index;
#[cfg(target_os = "linux")]
use skylog_core::file::FollowOptions;
use skylog_core::file::{FileLog, OpenError};
use skylog_core::source::LineSource;
use tempfile::TempDir;

const MIB: usize = 1024 * 1024;
const GIB: u64 = 1024 * 1024 * 1024;

fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

fn write_file(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write the test file");
    path
}

fn chunk(size: usize) -> NonZeroUsize {
    NonZeroUsize::new(size).expect("chunk size is not 0")
}

fn open(path: &Path) -> FileLog {
    FileLog::open(path).expect("open the test file")
}

fn open_chunked(path: &Path, size: usize) -> FileLog {
    FileLog::open_with_chunk_size(path, chunk(size)).expect("open the test file")
}

/// The naive reference of AC-7.
fn reference(bytes: &[u8]) -> Vec<String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes
        .split_inclusive(|&byte| byte == b'\n')
        .map(|line| {
            let text = match line.strip_suffix(b"\n") {
                Some(text) => text.strip_suffix(b"\r").unwrap_or(text),
                None => line,
            };
            String::from_utf8_lossy(text).into_owned()
        })
        .collect()
}

/// Checks the count and every line, in order, and that nothing follows.
fn assert_lines(log: &FileLog, expected: &[&str]) {
    assert_eq!(log.line_count(), expected.len() as u64, "line count");
    for (index, text) in expected.iter().enumerate() {
        assert_eq!(
            log.line(index as u64).as_deref(),
            Some(*text),
            "line {index}"
        );
    }
    assert_eq!(log.line(expected.len() as u64), None, "past the last line");
}

fn assert_matches_reference(log: &FileLog, bytes: &[u8]) {
    let expected = reference(bytes);
    assert_eq!(log.line_count(), expected.len() as u64, "line count");
    for (index, text) in expected.iter().enumerate() {
        let line = log.line(index as u64);
        assert!(line.as_ref() == Some(text), "line {index} differs");
    }
}

/// SplitMix64, for repeatable random orders.
fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn shuffled(count: u64, seed: u64) -> Vec<u64> {
    let mut order: Vec<u64> = (0..count).collect();
    let mut state = seed;
    for i in (1..order.len()).rev() {
        let j = (mix(&mut state) % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    order
}

/// Lines of different lengths, with multi-byte characters, `\r\n` and lone `\r`.
fn varied_content(lines: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for i in 0..lines {
        let text = match i % 5 {
            0 => format!("line {i} plain"),
            1 => format!("line {i} é€😀 {}", "x".repeat(i % 37)),
            2 => format!("line {i}\rwith a lone carriage return"),
            3 => String::new(),
            _ => format!("line {i} {}", "long ".repeat(i % 23)),
        };
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend_from_slice(if i % 3 == 0 { b"\r\n" } else { b"\n" });
    }
    bytes
}

// Lines

#[test]
fn ac1_an_empty_file_has_no_lines() {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    let log = open(&path);
    assert_eq!(log.line_count(), 0);
    assert_eq!(log.line(0), None);
}

#[test]
fn ac2_lines_ending_in_newline() {
    let dir = temp_dir();
    let log = open(&write_file(&dir, "a.log", b"a\nb\n"));
    assert_lines(&log, &["a", "b"]);
}

#[test]
fn ac2_text_after_the_last_newline_is_a_line() {
    let dir = temp_dir();
    let log = open(&write_file(&dir, "a.log", b"a\nb"));
    assert_lines(&log, &["a", "b"]);
}

#[test]
fn ac2_a_lone_newline_is_one_empty_line() {
    let dir = temp_dir();
    let log = open(&write_file(&dir, "a.log", b"\n"));
    assert_lines(&log, &[""]);
}

#[test]
fn ac2_an_empty_line_between_two() {
    let dir = temp_dir();
    let log = open(&write_file(&dir, "a.log", b"a\n\nb"));
    assert_lines(&log, &["a", "", "b"]);
}

#[test]
fn ac3_only_a_carriage_return_before_a_newline_is_dropped() {
    let dir = temp_dir();
    let log = open(&write_file(&dir, "a.log", b"a\r\nb\rc\r\r\nd\r"));
    assert_lines(&log, &["a", "b\rc\r", "d\r"]);
}

#[test]
fn ac4_invalid_utf8_becomes_replacement_characters_per_line() {
    let dir = temp_dir();
    let log = open(&write_file(&dir, "a.log", b"a\xFFb\n\xE2\x82\nc"));
    assert_lines(&log, &["a\u{FFFD}b", "\u{FFFD}", "c"]);
}

#[test]
fn ac5_a_leading_byte_order_mark_is_not_part_of_line_0() {
    let dir = temp_dir();
    let log = open(&write_file(&dir, "a.log", b"\xEF\xBB\xBFa\nb"));
    assert_lines(&log, &["a", "b"]);
}

#[test]
fn ac5_a_file_of_only_a_byte_order_mark_has_no_lines() {
    let dir = temp_dir();
    let log = open(&write_file(&dir, "a.log", b"\xEF\xBB\xBF"));
    assert_eq!(log.line_count(), 0);
    assert_eq!(log.line(0), None);
}

#[test]
fn ac5_a_byte_order_mark_elsewhere_stays_as_text() {
    let dir = temp_dir();
    let log = open(&write_file(
        &dir,
        "a.log",
        b"a\xEF\xBB\xBF\n\xEF\xBB\xBFb\n\xEF\xBB\xBF",
    ));
    assert_lines(&log, &["a\u{FEFF}", "\u{FEFF}b", "\u{FEFF}"]);
}

#[test]
fn ac5_only_the_first_of_two_leading_byte_order_marks_is_dropped() {
    let dir = temp_dir();
    let log = open(&write_file(&dir, "a.log", b"\xEF\xBB\xBF\xEF\xBB\xBFa\n"));
    assert_lines(&log, &["\u{FEFF}a"]);
}

#[test]
fn ac6_no_line_from_the_count_up_to_u64_max() {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", b"one\ntwo\nthree\n");
    for log in [open(&path), open_chunked(&path, 1), open_chunked(&path, 5)] {
        assert_eq!(log.line_count(), 3);
        assert_eq!(log.line(2).as_deref(), Some("three"));
        for index in [
            3,
            4,
            1 << 32,
            u64::MAX / 2,
            i64::MAX as u64 + 1,
            u64::MAX - 1,
            u64::MAX,
        ] {
            assert_eq!(log.line(index), None, "line {index}");
        }
    }
}

#[test]
fn ac6_an_empty_file_has_no_line_up_to_u64_max() {
    let dir = temp_dir();
    let log = open(&write_file(&dir, "a.log", b""));
    for index in [0, 1, u64::MAX - 1, u64::MAX] {
        assert_eq!(log.line(index), None, "line {index}");
    }
}

fn fragment() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        5 => Just(b"\n".to_vec()),
        2 => Just(b"\r".to_vec()),
        3 => Just(b"\r\n".to_vec()),
        3 => "[a-z0-9 ]{1,6}".prop_map(String::into_bytes),
        2 => prop::sample::select(vec!["é", "€", "😀", "\u{FEFF}"])
            .prop_map(|text| text.as_bytes().to_vec()),
        1 => prop::sample::select(vec![
            &b"\xC3"[..],
            b"\xE2\x82",
            b"\xF0\x9F\x98",
            b"\xEF\xBB",
        ])
        .prop_map(<[u8]>::to_vec),
        1 => prop::sample::select(vec![0x80u8, 0xBF, 0xC0, 0xF8, 0xFE, 0xFF])
            .prop_map(|byte| vec![byte]),
    ]
}

/// Small files, and files of well over 300 lines. Never starts like UTF-16.
fn content() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        prop::collection::vec(fragment(), 0..40),
        prop::collection::vec(fragment(), 900..2_000),
    ]
    .prop_map(|fragments| fragments.concat())
    .prop_filter("starts like UTF-16", |bytes| {
        !bytes.starts_with(b"\xFF\xFE") && !bytes.starts_with(b"\xFE\xFF")
    })
}

/// Content with a chunk size from 1 byte to larger than the file.
fn content_and_chunk() -> impl Strategy<Value = (Vec<u8>, usize)> {
    content().prop_flat_map(|bytes| {
        let len = bytes.len();
        let chunk = prop_oneof![1..=8usize, 1..=len + 1, len + 1..=2 * len + 2];
        (Just(bytes), chunk)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn ac7_any_content_and_chunk_size_match_the_reference(
        (bytes, chunk_size) in content_and_chunk(),
        lookups in prop::collection::vec(any::<Index>(), 0..64),
        seed in any::<u64>(),
    ) {
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", &bytes);
        let expected = reference(&bytes);
        let count = expected.len() as u64;
        let log = open_chunked(&path, chunk_size);
        prop_assert_eq!(log.line_count(), count);

        // Random single lookups, repeats allowed, before anything else.
        if !expected.is_empty() {
            for lookup in &lookups {
                let index = lookup.index(expected.len());
                prop_assert_eq!(log.line(index as u64), Some(expected[index].clone()), "line {}", index);
            }
        }
        // Every line in a random order, then backwards.
        for index in shuffled(count, seed) {
            prop_assert_eq!(log.line(index), Some(expected[index as usize].clone()), "line {}", index);
        }
        for index in (0..count).rev() {
            prop_assert_eq!(log.line(index), Some(expected[index as usize].clone()), "line {}", index);
        }
        prop_assert_eq!(log.line(count), None);
    }

    #[test]
    fn ac7_a_fresh_log_read_in_random_order_matches_the_reference(
        (bytes, chunk_size) in content_and_chunk(),
        seed in any::<u64>(),
    ) {
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", &bytes);
        let expected = reference(&bytes);
        let log = open_chunked(&path, chunk_size);
        for index in shuffled(expected.len() as u64, seed) {
            prop_assert_eq!(log.line(index), Some(expected[index as usize].clone()), "line {}", index);
        }
        prop_assert_eq!(log.line_count(), expected.len() as u64);
    }
}

#[test]
fn ac7_many_lines_in_random_orders_with_small_chunks() {
    // The reference itself follows the examples of AC-2 to AC-5.
    assert_eq!(reference(b""), Vec::<String>::new());
    assert_eq!(reference(b"a\nb\n"), ["a", "b"]);
    assert_eq!(reference(b"a\nb"), ["a", "b"]);
    assert_eq!(reference(b"\n"), [""]);
    assert_eq!(reference(b"a\n\nb"), ["a", "", "b"]);
    assert_eq!(reference(b"a\r\nb\rc\r\r\nd\r"), ["a", "b\rc\r", "d\r"]);
    assert_eq!(
        reference(b"a\xFFb\n\xE2\x82\nc"),
        ["a\u{FFFD}b", "\u{FFFD}", "c"]
    );
    assert_eq!(reference(b"\xEF\xBB\xBF"), Vec::<String>::new());

    let bytes = varied_content(1_000);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let expected = reference(&bytes);
    for (chunk_size, seed) in [(1, 1), (3, 2), (64, 3), (bytes.len() + 1, 4)] {
        let log = open_chunked(&path, chunk_size);
        assert_eq!(log.line_count(), expected.len() as u64);
        for index in shuffled(expected.len() as u64, seed) {
            assert_eq!(
                log.line(index).as_ref(),
                Some(&expected[index as usize]),
                "chunk size {chunk_size}, line {index}"
            );
        }
    }
}

#[test]
fn ac8_the_default_chunk_size_is_4_mib() {
    assert_eq!(FileLog::DEFAULT_CHUNK_SIZE, 4 * MIB);
}

#[test]
fn ac8_a_10_mib_line_between_two_short_ones() {
    let mut bytes = b"first\n".to_vec();
    // 3-byte characters, so that chunk borders split some of them.
    bytes.extend_from_slice("€".repeat(10 * MIB / 3 + 1).as_bytes());
    bytes.extend_from_slice(b"\nlast\n");
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);

    let log = open(&path);
    assert_matches_reference(&log, &bytes);
    assert_eq!(log.line_count(), 3);
    assert_eq!(log.line(2).as_deref(), Some("last"));

    // Asked for in another order on a fresh log.
    let log = open(&path);
    assert_eq!(log.line(2).as_deref(), Some("last"));
    assert_eq!(log.line(0).as_deref(), Some("first"));
    assert_eq!(log.line(1), Some(reference(&bytes)[1].clone()));
}

#[test]
fn ac8_a_crlf_split_by_the_4_mib_border() {
    let border = FileLog::DEFAULT_CHUNK_SIZE;
    let mut bytes = Vec::with_capacity(border + 64);
    let mut i = 0;
    while bytes.len() < border - 200 {
        bytes.extend_from_slice(format!("line {i} some text\r\n").as_bytes());
        i += 1;
    }
    bytes.extend_from_slice(b"before the border ");
    bytes.resize(border - 1, b'x');
    bytes.push(b'\r');
    bytes.push(b'\n');
    bytes.extend_from_slice(b"after the border\r\nend");
    assert_eq!(bytes[border - 1], b'\r');
    assert_eq!(bytes[border], b'\n');

    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let expected = reference(&bytes);
    let crossing = expected.len() - 3;
    assert!(expected[crossing].starts_with("before the border"));
    assert!(expected[crossing].ends_with('x'));

    let log = open(&path);
    assert_matches_reference(&log, &bytes);

    // On a fresh log, the line at the border first.
    let log = open(&path);
    assert_eq!(
        log.line(crossing as u64).as_ref(),
        Some(&expected[crossing])
    );
    assert_eq!(
        log.line(crossing as u64 + 1).as_deref(),
        Some("after the border")
    );
    assert_eq!(log.line(crossing as u64 + 2).as_deref(), Some("end"));
}

#[test]
fn ac9_lines_more_than_4_gib_into_the_file() {
    let dir = temp_dir();
    let path = dir.path().join("sparse.log");
    {
        let mut file = File::create(&path).expect("create the sparse file");
        file.write_all(b"first\n").unwrap();
        file.seek(SeekFrom::Current(5 * GIB as i64)).unwrap();
        file.write_all(b"\n").unwrap();
        for i in 0..300 {
            file.write_all(format!("line {i}\n").as_bytes()).unwrap();
        }
    }

    let log = open(&path);
    assert_eq!(log.line_count(), 302);
    for index in 130..302u64 {
        assert_eq!(
            log.line(index),
            Some(format!("line {}", index - 2)),
            "line {index}"
        );
    }
    assert_eq!(log.line(302), None);
}

// Opening

#[test]
fn ac10_a_folder_is_not_a_file() {
    let dir = temp_dir();
    assert!(matches!(
        FileLog::open(dir.path()),
        Err(OpenError::NotAFile)
    ));
    assert!(matches!(
        FileLog::open_with_chunk_size(dir.path(), chunk(16)),
        Err(OpenError::NotAFile)
    ));
}

#[test]
fn ac10_a_named_pipe_is_not_a_file_and_open_returns() {
    let dir = temp_dir();
    let path = dir.path().join("pipe");
    let status = Command::new("mkfifo")
        .arg(&path)
        .status()
        .expect("run mkfifo");
    assert!(status.success(), "mkfifo failed");

    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let result = FileLog::open(&path);
        let _ = sender.send(matches!(result, Err(OpenError::NotAFile)));
    });
    // A guard against a hang, not a speed limit.
    let refused = receiver
        .recv_timeout(Duration::from_secs(60))
        .expect("open did not return for a named pipe");
    assert!(refused, "a named pipe was not refused with NotAFile");
}

#[test]
fn ac11_a_missing_file_is_not_found() {
    let dir = temp_dir();
    let path = dir.path().join("missing.log");
    match FileLog::open(&path) {
        Err(OpenError::Io(error)) => assert_eq!(error.kind(), ErrorKind::NotFound),
        other => panic!("expected OpenError::Io(NotFound), got {other:?}"),
    }
}

#[test]
fn ac11_a_file_without_read_permission_is_denied() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir();
    let path = write_file(&dir, "secret.log", b"a\nb\n");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let result = FileLog::open(&path);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    match result {
        Err(OpenError::Io(error)) => assert_eq!(error.kind(), ErrorKind::PermissionDenied),
        other => panic!("expected OpenError::Io(PermissionDenied), got {other:?}"),
    }
}

#[test]
fn ac12_utf16_byte_order_marks_are_refused() {
    let dir = temp_dir();
    let cases: [(&str, &[u8]); 4] = [
        ("le.log", b"\xFF\xFEa\x00\n\x00"),
        ("be.log", b"\xFE\xFF\x00a\x00\n"),
        ("le-only.log", b"\xFF\xFE"),
        ("be-only.log", b"\xFE\xFF"),
    ];
    for (name, bytes) in cases {
        let path = write_file(&dir, name, bytes);
        match FileLog::open(&path) {
            Err(error @ OpenError::Utf16) => {
                let error: &dyn std::error::Error = &error;
                assert!(
                    error.to_string().contains("UTF-16"),
                    "{name}: message {error:?} does not name UTF-16"
                );
            }
            other => panic!("{name}: expected OpenError::Utf16, got {other:?}"),
        }
        assert!(
            matches!(
                FileLog::open_with_chunk_size(&path, chunk(1)),
                Err(OpenError::Utf16)
            ),
            "{name} with chunk size 1"
        );
    }
}

/// Linux gives 0 as the length of the files in `/proc`. macOS has no such file.
#[cfg(target_os = "linux")]
#[test]
fn a_file_with_a_text_whose_length_is_given_as_0_is_refused() {
    let path = Path::new("/proc/self/limits");
    assert_eq!(fs::metadata(path).expect("stat the file").len(), 0);
    assert!(!fs::read(path).expect("read the file").is_empty());
    match FileLog::open(path) {
        Err(OpenError::NoLength) => {}
        other => panic!("open: expected OpenError::NoLength, got {other:?}"),
    }
    match FileLog::open_in_background(path) {
        Err(OpenError::NoLength) => {}
        other => panic!("in the background: expected OpenError::NoLength, got {other:?}"),
    }
    match FileLog::follow(path, FollowOptions::default(), || {}) {
        Err(OpenError::NoLength) => {}
        other => panic!("follow: expected OpenError::NoLength, got {other:?}"),
    }
}

/// Its length may be 0 when it is asked for first, and its first byte there
/// when that is read.
#[test]
fn an_empty_file_that_is_written_while_it_is_opened_is_not_refused() {
    let dir = temp_dir();
    let path = write_file(&dir, "app.log", b"");
    let both = Barrier::new(2);
    thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..2_000 {
                both.wait();
                append(&path, b"a line\n");
                both.wait();
            }
        });
        let mut refused = None;
        for _ in 0..2_000 {
            fs::write(&path, b"").expect("empty the file");
            both.wait();
            let result = FileLog::open(&path);
            both.wait();
            refused = refused.or(result.err());
        }
        assert!(refused.is_none(), "refused: {refused:?}");
    });
}

#[test]
fn ac13_a_symbolic_link_opens_like_the_file() {
    let bytes = varied_content(50);
    let dir = temp_dir();
    let target = write_file(&dir, "target.log", &bytes);
    let link = dir.path().join("link.log");
    std::os::unix::fs::symlink(&target, &link).expect("make a symbolic link");

    let log = open(&link);
    assert_matches_reference(&log, &bytes);
    let log = open_chunked(&link, 7);
    assert_matches_reference(&log, &bytes);
}

// After opening

fn append(path: &Path, bytes: &[u8]) {
    let mut file = OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(bytes).unwrap();
}

#[test]
fn ac14_appended_bytes_do_not_change_a_file_without_final_newline() {
    let bytes = b"one\ntwo\r\nthree\nfour\nfive six seven".to_vec();
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = open_chunked(&path, 4);
    assert_eq!(log.line(1).as_deref(), Some("two"));

    append(&path, b" eight\nnine\nten\n");
    assert_lines(&log, &["one", "two", "three", "four", "five six seven"]);
}

#[test]
fn ac14_appended_bytes_do_not_change_a_file_with_final_newline() {
    let bytes = varied_content(60);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = open_chunked(&path, 16);

    append(&path, b"more\nand more\nno newline");
    assert_matches_reference(&log, &bytes);
    assert_eq!(log.line(log.line_count()), None);
}

#[test]
fn ac14_appended_bytes_do_not_change_lines_never_read_before() {
    let bytes = b"alpha\nbeta\ngamma\ndelta\nepsilon".to_vec();
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = open_chunked(&path, 3);

    append(&path, b"\r\nzeta\n");
    assert_eq!(log.line(4).as_deref(), Some("epsilon"));
    assert_eq!(log.line_count(), 5);
    assert_eq!(log.line(5), None);
}

#[test]
fn ac15_lines_still_read_after_the_file_is_deleted() {
    let bytes = varied_content(400);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = open_chunked(&path, 16);
    let expected = reference(&bytes);
    assert_eq!(log.line(0).as_ref(), Some(&expected[0]));

    fs::remove_file(&path).unwrap();
    for index in shuffled(expected.len() as u64, 15) {
        assert_eq!(
            log.line(index).as_ref(),
            Some(&expected[index as usize]),
            "line {index}"
        );
    }
    assert_eq!(log.line_count(), expected.len() as u64);
}

#[test]
fn ac15_lines_still_read_after_another_file_is_renamed_over_the_path() {
    let bytes = varied_content(400);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = open_chunked(&path, 16);
    let expected = reference(&bytes);
    assert_eq!(log.line(5).as_ref(), Some(&expected[5]));

    let other = write_file(&dir, "other.log", b"something else\nentirely\n");
    fs::rename(&other, &path).unwrap();
    for index in shuffled(expected.len() as u64, 16) {
        assert_eq!(
            log.line(index).as_ref(),
            Some(&expected[index as usize]),
            "line {index}"
        );
    }
    assert_eq!(log.line_count(), expected.len() as u64);
}

/// Truncates the file at `cut`, then checks AC-16 on every line.
fn check_cut(bytes: &[u8], cut: usize, chunk_size: usize, read_before: impl Fn(u64) -> bool) {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    let expected = reference(bytes);
    let count = expected.len() as u64;
    let log = open_chunked(&path, chunk_size);
    for index in (0..count).filter(|&index| read_before(index)) {
        assert_eq!(log.line(index).as_ref(), Some(&expected[index as usize]));
    }

    OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(cut as u64)
        .unwrap();

    // Where each line ends, its line ending included.
    let mut ends = Vec::new();
    for (offset, &byte) in bytes.iter().enumerate() {
        if byte == b'\n' {
            ends.push(offset + 1);
        }
    }
    if bytes.last() != Some(&b'\n') {
        ends.push(bytes.len());
    }
    assert_eq!(ends.len(), expected.len());

    let _ = log.line_count();
    for index in (0..count).rev().chain(0..count) {
        let line = log.line(index);
        let original = &expected[index as usize];
        if ends[index as usize] <= cut {
            assert_eq!(line.as_ref(), Some(original), "line {index} before the cut");
        } else {
            assert!(
                line.is_none() || line.as_ref() == Some(original),
                "line {index} after the cut reads {line:?}, not {original:?} or None"
            );
        }
    }
    let _ = log.line(count);
    let _ = log.line(u64::MAX);
}

#[test]
fn ac16_cut_in_the_middle_of_a_line() {
    let bytes = varied_content(300);
    // In the middle of a line that is well inside the file.
    let start = bytes
        .windows(9)
        .position(|window| window == b"line 151 ")
        .unwrap();
    let cut = start + 6;
    check_cut(&bytes, cut, 16, |index| index % 3 == 0);
}

#[test]
fn ac16_cut_between_carriage_return_and_newline() {
    let mut bytes = Vec::new();
    for i in 0..200 {
        bytes.extend_from_slice(format!("row {i:03} text\r\n").as_bytes());
    }
    let start = bytes
        .windows(8)
        .position(|window| window == b"row 120 ")
        .unwrap();
    // Just after the `\r` of line 120.
    let cut = start + "row 120 text\r".len();
    assert_eq!(bytes[cut - 1], b'\r');
    assert_eq!(bytes[cut], b'\n');
    check_cut(&bytes, cut, 8, |index| index % 2 == 1);
}

#[test]
fn ac16_cut_with_a_file_without_final_newline() {
    let mut bytes = varied_content(120);
    bytes.extend_from_slice(b"the last line has no newline");
    let cut = bytes.len() - 10;
    check_cut(&bytes, cut, 5, |index| index > 100);
}

#[test]
fn ac17_many_threads_read_the_same_lines() {
    fn assert_shareable<T: std::fmt::Debug + Send + Sync>() {}
    assert_shareable::<FileLog>();

    let bytes = varied_content(3_000);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);

    // What a single thread reads.
    let single = open_chunked(&path, 64);
    let expected: Vec<Option<String>> = (0..single.line_count())
        .map(|index| single.line(index))
        .collect();
    assert_eq!(
        expected,
        reference(&bytes).into_iter().map(Some).collect::<Vec<_>>()
    );

    let log = Arc::new(open_chunked(&path, 64));
    let count = log.line_count();
    assert_eq!(count, expected.len() as u64);
    let threads: Vec<_> = (0..12u64)
        .map(|seed| {
            let log = Arc::clone(&log);
            thread::spawn(move || {
                let mut seen = vec![None; count as usize];
                for index in shuffled(count, seed + 100) {
                    seen[index as usize] = log.line(index);
                }
                seen
            })
        })
        .collect();
    for (number, thread) in threads.into_iter().enumerate() {
        let seen = thread.join().expect("a reading thread panicked");
        assert!(seen == expected, "thread {number} read different lines");
    }
}
