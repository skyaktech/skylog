//! Opening a file to follow it. Spec M5-1, AC-1 to AC-3, AC-6, AC-15 and
//! AC-30.

mod follow_support;

use std::fmt::Debug;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use follow_support::*;
use proptest::prelude::*;
use skylog_core::file::{FileLog, FollowOptions, Following, OpenError, Progress};
use skylog_core::source::LineSource;

// AC-1

#[test]
fn ac1_follow_returns_while_the_file_is_indexed() {
    let huge = huge_file();
    for options in [by_hand(None), FollowOptions::default()] {
        let following = follow(&huge.path, options);
        assert_not_caught_up(&following);
        let snapshot = wait_for_601(&following);
        assert_huge_lines(&snapshot);
        assert_eq!(snapshot.line(0).as_deref(), Some("first 0"));
        assert_eq!(snapshot.line(600).as_deref(), Some("second 299"));
        // The gap that is being read is no line yet.
        assert_eq!(snapshot.line(SECOND_GAP), None);
        assert_huge_lines(&following.snapshot());
        assert_not_caught_up(&following);
    }
}

// AC-2

/// What `follow` refuses this path with. Checks that the callback is dropped
/// and was never called.
#[track_caller]
fn refused(path: &Path) -> Vec<OpenError> {
    [by_hand(Some(16)), FollowOptions::default()]
        .into_iter()
        .map(|options| {
            let calls = Arc::new(AtomicU64::new(0));
            let callback = Arc::clone(&calls);
            let path = path.to_owned();
            let (result, holders) = guarded("follow", {
                let calls = Arc::clone(&calls);
                move || {
                    let result = FileLog::follow(&path, options, move || {
                        callback.fetch_add(1, Ordering::SeqCst);
                    });
                    // The test and this thread hold one each.
                    let holders = Arc::strong_count(&calls) - 1;
                    (result, holders)
                }
            });
            assert_eq!(holders, 1, "the callback is not dropped");
            assert_eq!(calls.load(Ordering::SeqCst), 0, "the callback was called");
            match result {
                Err(error) => error,
                Ok(following) => panic!("not refused: {following:?}"),
            }
        })
        .collect()
}

#[test]
fn ac2_a_folder_is_not_a_file() {
    let dir = temp_dir();
    for error in refused(dir.path()) {
        assert!(matches!(error, OpenError::NotAFile), "{error:?}");
    }
}

#[test]
fn ac2_a_named_pipe_is_not_a_file_and_follow_returns() {
    let dir = temp_dir();
    let path = dir.path().join("pipe");
    let status = Command::new("mkfifo")
        .arg(&path)
        .status()
        .expect("run mkfifo");
    assert!(status.success(), "mkfifo failed");
    for error in refused(&path) {
        assert!(matches!(error, OpenError::NotAFile), "{error:?}");
    }
}

#[test]
fn ac2_utf16_byte_order_marks_are_refused() {
    let dir = temp_dir();
    let cases: [(&str, &[u8]); 4] = [
        ("le.log", b"\xFF\xFEa\x00\n\x00"),
        ("be.log", b"\xFE\xFF\x00a\x00\n"),
        ("le-only.log", b"\xFF\xFE"),
        ("be-only.log", b"\xFE\xFF"),
    ];
    for (name, bytes) in cases {
        for error in refused(&write_file(&dir, name, bytes)) {
            assert!(matches!(error, OpenError::Utf16), "{name}: {error:?}");
        }
    }
}

#[test]
fn ac2_a_missing_file_is_not_found() {
    let dir = temp_dir();
    for error in refused(&dir.path().join("missing.log")) {
        match error {
            OpenError::Io(error) => assert_eq!(error.kind(), ErrorKind::NotFound),
            other => panic!("expected Io(NotFound), got {other:?}"),
        }
    }
}

#[test]
fn ac2_a_file_without_read_permission_is_denied() {
    let dir = temp_dir();
    let path = write_file(&dir, "secret.log", b"a\nb\n");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    for error in refused(&path) {
        match error {
            OpenError::Io(error) => assert_eq!(error.kind(), ErrorKind::PermissionDenied),
            other => panic!("expected Io(PermissionDenied), got {other:?}"),
        }
    }
}

// AC-3

/// Follows a file that nobody writes to, and compares it with a fresh load.
fn check_unwritten(bytes: &[u8], size: Option<usize>, step: u64) {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    let following = follow(&path, by_hand(size));
    wait_until_caught_up(&following);
    let len = bytes.len() as u64;
    assert_eq!(
        following.progress(),
        Progress {
            indexed: len,
            total: len
        }
    );
    let snapshot = following.snapshot();
    let what = format!("chunk size {size:?}");
    assert_holds(&snapshot, bytes, &what);
    assert_equal_every(&snapshot, &fresh_load(&path, size), step, &what);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn ac3_any_content_and_chunk_size_equal_a_fresh_load(
        (bytes, size) in content().prop_flat_map(|bytes| {
            let size = chunk_for(bytes.len());
            (Just(bytes), size)
        }),
    ) {
        check_unwritten(&bytes, size, 1);
    }
}

#[test]
fn ac3_an_empty_file_has_no_lines_and_progress_is_0_of_0() {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    for size in [None, Some(1), Some(16)] {
        let following = follow(&path, by_hand(size));
        let none = Progress {
            indexed: 0,
            total: 0,
        };
        assert_eq!(following.progress(), none);
        assert_eq!(settle(&following), 0);
        assert_eq!(following.progress(), none);
        assert_eq!(following.snapshot().line_count(), 0);
        assert_eq!(following.snapshot().line(0), None);
    }
}

#[test]
fn ac3_a_utf8_byte_order_mark_is_left_out() {
    for size in [None, Some(1), Some(2), Some(3)] {
        check_unwritten(b"\xEF\xBB\xBFa\nb", size, 1);
        check_unwritten(b"\xEF\xBB\xBF", size, 1);
        let dir = temp_dir();
        let following = follow(
            &write_file(&dir, "bom.log", b"\xEF\xBB\xBFa\nb"),
            by_hand(size),
        );
        wait_until_caught_up(&following);
        assert_eq!(following.snapshot().line(0).as_deref(), Some("a"));
    }
}

#[test]
fn ac3_several_chunks_of_the_default_size() {
    let bytes = varied_content(300_000);
    assert!(bytes.len() > 2 * FileLog::DEFAULT_CHUNK_SIZE);
    check_unwritten(&bytes, None, 97);
}

// AC-6

#[test]
fn ac6_complete_lines_of_every_kind_of_log() {
    let cases: [(&[u8], u64, u64); 6] = [
        (b"a\nb\n", 2, 2),
        (b"a\nb", 1, 2),
        (b"a\r", 0, 1),
        (b"", 0, 0),
        // By the rule: an empty line, and a file of only a mark.
        (b"\n", 1, 1),
        (b"\xEF\xBB\xBF", 0, 0),
    ];
    let dir = temp_dir();
    for (number, (bytes, complete, lines)) in cases.into_iter().enumerate() {
        let path = write_file(&dir, &format!("{number}.log"), bytes);
        for size in [None, Some(1), Some(3)] {
            let indexing = FileLog::open_in_background_with_chunk_size(&path, chunk(size))
                .expect("open in the background");
            let following = follow(&path, by_hand(size));
            wait_until_caught_up(&following);
            let logs = [
                ("open", fresh_load(&path, size)),
                (
                    "open_in_background",
                    guarded("wait", move || indexing.wait()).expect("indexing completes"),
                ),
                ("follow", following.snapshot()),
            ];
            for (name, log) in logs {
                let what = format!("{name} of {bytes:?}, chunk size {size:?}");
                assert_eq!(log.line_count(), lines, "{what}");
                assert_eq!(log.complete_lines(), complete, "{what}");
            }
        }
    }
}

#[test]
fn ac6_every_line_counted_while_indexing_runs_is_complete() {
    let huge = huge_file();
    let following = follow(&huge.path, by_hand(None));
    let early = first_lines(&following);
    assert_eq!(early.complete_lines(), early.line_count());
    let snapshot = wait_for_601(&following);
    assert_eq!(snapshot.complete_lines(), SECOND_GAP);
    assert_eq!(snapshot.line_count(), SECOND_GAP);
    assert_not_caught_up(&following);
}

// AC-15

#[test]
fn ac15_the_default_options() {
    let options = FollowOptions::default();
    assert_eq!(options.chunk_size.get(), FileLog::DEFAULT_CHUNK_SIZE);
    assert!(options.events);
    assert_eq!(options.poll, Some(Duration::from_secs(1)));
}

// AC-30

#[test]
fn ac30_traits_of_following_and_its_options() {
    fn following<T: Debug + Send + Sync>() {}
    fn options<T: Clone + Debug>() {}
    following::<Following>();
    options::<FollowOptions>();
}
