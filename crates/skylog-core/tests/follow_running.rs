//! Snapshots while another thread writes, and other work next to a file that
//! is being indexed. Spec M5-1, AC-8 and AC-21 to AC-23.

mod follow_support;

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use follow_support::*;
use skylog_core::file::{FileLog, FollowOptions, Following};
use skylog_core::filter::{Case, Matches, Pattern, Scan};
use skylog_core::source::LineSource;

/// The lines that the writer appends.
fn appended() -> Vec<String> {
    (0..20_000)
        .map(|i| match i % 4 {
            0 => format!("appended {i}\r\n"),
            1 => format!("appended {i} é日😀\n"),
            2 => "\n".to_owned(),
            _ => format!("appended {i} {}\n", "more ".repeat(i % 7)),
        })
        .collect()
}

/// Runs `read` while a thread appends to a file of some MB. `read` gets the
/// lines the file has in the end, and whether the writer is done and
/// everything is indexed. At the end, compares with a fresh load.
fn while_writing(
    options: FollowOptions,
    readers: u64,
    read: impl Fn(&Following, &[String], &AtomicBool, u64) + Sync,
) {
    let mut file = Growing::new(&some_mb());
    let lines = appended();
    let mut all = file.bytes.clone();
    all.extend_from_slice(lines.concat().as_bytes());
    let expected = reference(&all);
    let following = follow(&file.path, options);
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        for number in 0..readers {
            let (following, expected, done, read) = (&following, &expected, &done, &read);
            scope.spawn(move || read(following, expected, done, number));
        }
        for line in &lines {
            file.append(line.as_bytes());
        }
        assert_eq!(settle(&following), all.len() as u64);
        done.store(true, Ordering::SeqCst);
    });
    assert!(file.bytes == all);
    let snapshot = following.snapshot();
    assert_holds(&snapshot, &all, "at the end");
    let fresh = fresh_load(&file.path, Some(SMALL_CHUNK));
    assert_equal_every(&snapshot, &fresh, 53, "at the end");
}

#[track_caller]
fn assert_line(snapshot: &FileLog, index: u64, expected: &[String]) {
    assert!(
        snapshot.line(index).as_ref() == Some(&expected[index as usize]),
        "line {index} of a snapshot of {} lines",
        snapshot.line_count()
    );
}

// AC-21, with AC-8

fn check_every_snapshot(options: FollowOptions) {
    while_writing(options, 1, |following, expected, done, _| {
        let start = Instant::now();
        let (mut count, mut complete) = (0, 0);
        for round in 0.. {
            let done = done.load(Ordering::SeqCst);
            let snapshot = following.snapshot();
            assert!(snapshot.line_count() >= count, "fewer lines than before");
            assert!(
                snapshot.complete_lines() >= complete,
                "fewer complete lines than before"
            );
            assert!(snapshot.complete_lines() <= snapshot.line_count());
            assert!(snapshot.complete_lines() <= expected.len() as u64);
            // The new lines all, the earlier ones a different sample each
            // round.
            let old = (round % 997..complete).step_by(997);
            for index in old.chain(complete..snapshot.complete_lines()) {
                assert_line(&snapshot, index, expected);
            }
            count = snapshot.line_count();
            complete = snapshot.complete_lines();
            if done {
                assert_eq!(complete, expected.len() as u64);
                break;
            }
            assert!(start.elapsed() < GUARD, "the writer did not end");
        }
    });
}

#[test]
fn ac21_ac8_every_snapshot_while_a_thread_writes_with_polling() {
    check_every_snapshot(polling_only(Some(SMALL_CHUNK), Duration::from_millis(1)));
}

#[test]
fn ac21_ac8_every_snapshot_while_a_thread_writes_with_events() {
    check_every_snapshot(events_only(Some(SMALL_CHUNK)));
}

// AC-22

fn check_many_readers(options: FollowOptions) {
    while_writing(options, 8, |following, expected, done, number| {
        let start = Instant::now();
        let mut state = number;
        loop {
            let done = done.load(Ordering::SeqCst);
            let snapshot = following.snapshot();
            let complete = snapshot.complete_lines();
            if done {
                assert_eq!(complete, expected.len() as u64);
            }
            for _ in 0..complete.min(300) {
                assert_line(&snapshot, mix(&mut state) % complete, expected);
            }
            // The newest ones, whose block is the one that grows.
            for index in complete.saturating_sub(20)..complete {
                assert_line(&snapshot, index, expected);
            }
            if done {
                break;
            }
            assert!(start.elapsed() < GUARD, "the writer did not end");
        }
    });
}

#[test]
fn ac22_many_threads_read_while_a_thread_writes_with_polling() {
    check_many_readers(polling_only(Some(SMALL_CHUNK), Duration::from_millis(1)));
}

#[test]
fn ac22_many_threads_read_while_a_thread_writes_with_events() {
    check_many_readers(events_only(Some(SMALL_CHUNK)));
}

// AC-23

#[test]
fn ac23_other_work_goes_on_next_to_the_huge_file() {
    let huge = huge_file();
    let first = follow(&huge.path, FollowOptions::default());
    first_lines(&first);

    let mut file = Growing::new(&some_mb());
    let second = follow(&file.path, events_and_polls(None));
    wait_until_caught_up(&second);
    assert_not_caught_up(&first);
    let count = second.snapshot().line_count();
    assert_eq!(count, reference(&file.bytes).len() as u64);
    file.append(b"appended\n");
    poll_until("the appended line", || {
        second.snapshot().line_count() == count + 1
    });
    assert_eq!(second.snapshot().line(count).as_deref(), Some("appended"));
    assert_not_caught_up(&first);

    let log = second.snapshot();
    let expected = reference(&file.bytes);
    let plain: Vec<u64> = (0..)
        .zip(&expected)
        .filter(|(_, line)| line.contains("plain"))
        .map(|(index, _)| index)
        .collect();
    assert!(plain.len() > 10_000);
    let matches = guarded("the scan", move || {
        let pattern = Pattern::text("plain", Case::Sensitive).expect("a valid text");
        Scan::file(&log, &pattern).wait()
    })
    .expect("the scan completes");
    assert_eq!(matches, Matches::new(plain, expected.len() as u64));
    assert_not_caught_up(&first);

    let path = file.path.clone();
    let opened = guarded("open", move || FileLog::open(&path)).expect("open the other file");
    assert_eq!(opened.line_count(), expected.len() as u64);
    assert_eq!(opened.line(count).as_deref(), Some("appended"));
    assert_not_caught_up(&first);
}
