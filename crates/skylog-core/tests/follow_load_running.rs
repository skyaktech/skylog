//! Loads that are given up, rotations while other threads read, and dropping
//! a `Following` in every state. Spec M5-2, AC-23 and AC-25 to AC-27. The
//! handles after many rotations are in `follow_load_handles.rs`.

mod follow_load_support;
mod follow_support;

use std::fmt::Debug;
use std::fs;
use std::io::ErrorKind;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use follow_load_support::*;
use follow_support::*;
use skylog_core::file::{FileLog, FollowOptions, Following, Status};
use skylog_core::source::LineSource;

// AC-23

#[test]
fn ac23_a_load_is_given_up_when_another_begins() {
    let huge = huge_file();
    let huge_metadata = fs::metadata(&huge.path).expect("stat the huge file");
    let following = follow(&huge.path, events_and_polls(None));
    let early = first_lines(&following);
    let later = wait_for_601(&following);
    assert_not_caught_up(&following);
    assert!(handles(&huge_metadata) > 0, "not open while followed");

    let mut small = Writer::rename_over(&huge.path, b"a small\nfile\n");
    let expected = Shown::new(1, Status::Followed, &small.bytes);
    wait_for_shown(&following, &expected, "the small file");
    wait_until_caught_up(&following);
    assert_eq!(following.progress().total, small.len());
    small.append(b"appended\n");
    let expected = Shown::new(1, Status::Followed, &small.bytes);
    wait_for_shown(&following, &expected, "the append to it");

    assert_huge_lines(&early);
    assert_huge_lines(&later);
    assert_eq!(later.line_count(), SECOND_GAP);
    drop(early);
    drop(later);
    poll_until("the huge file to be closed", || {
        handles(&huge_metadata) == 0
    });
    assert_eq!(following.error(), None);
}

// AC-25

const FILES: usize = 20;
const LINES: usize = 500;
/// How many lines of a file are written after it was renamed.
const AFTER_RENAME: usize = 5;

fn line(file: usize, number: usize) -> String {
    format!("file {file} line {number}")
}

/// Checks that the complete lines are the first ones of one file.
fn assert_first_lines(snapshot: &FileLog) {
    let complete = snapshot.complete_lines();
    if complete == 0 {
        return;
    }
    let first = snapshot.line(0).expect("the first line");
    let file = (0..=FILES)
        .find(|&file| line(file, 0) == first)
        .unwrap_or_else(|| panic!("the first line of no file: {first:?}"));
    assert!(complete <= LINES as u64);
    for index in 0..complete {
        let expected = line(file, index as usize);
        assert_eq!(snapshot.line(index), Some(expected), "line {index}");
    }
}

#[test]
fn ac25_snapshots_while_a_thread_writes_and_rotates() {
    let options = FollowOptions {
        chunk_size: chunk(Some(64)),
        events: true,
        poll: Some(Duration::from_millis(1)),
    };
    let (_dir, path, mut writer) = new_file(b"");
    let following = follow(&path, options);
    let done = AtomicBool::new(false);
    let highest = AtomicU64::new(0);
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                let start = Instant::now();
                loop {
                    let done = done.load(Ordering::SeqCst);
                    // Of any thread.
                    let before = highest.load(Ordering::SeqCst);
                    let snapshot = following.snapshot();
                    let generation = snapshot.generation();
                    assert!(generation >= before, "{generation} after {before}");
                    highest.fetch_max(generation, Ordering::SeqCst);
                    assert_first_lines(&snapshot);
                    if done {
                        break;
                    }
                    assert!(start.elapsed() < GUARD, "the writer did not end");
                }
            });
        }
        for file in 0..=FILES {
            for number in 0..LINES {
                if file < FILES && number == LINES - AFTER_RENAME {
                    let name = format!("app.log.{}", file + 1);
                    fs::rename(&path, path.with_file_name(name)).expect("rename");
                }
                writer.append(format!("{}\n", line(file, number)).as_bytes());
                if number % 50 == 0 {
                    // So that the readers and the looks come in between.
                    thread::sleep(Duration::from_millis(1));
                }
            }
            if file < FILES {
                writer = Writer::create(&path, b"");
            }
        }
        done.store(true, Ordering::SeqCst);
    });
    settle(&following);
    let snapshot = following.snapshot();
    assert_holds(&snapshot, &writer.bytes, "at the end");
    assert_equal(&snapshot, &fresh_load(&path, Some(64)), "at the end");
    assert_eq!(following.status(), Status::Followed);
    assert!(snapshot.generation() > 0);
}

// AC-26

/// Follows with a callback that counts its calls in the number returned.
fn follow_counted(world: &World, options: FollowOptions) -> (Following, Arc<AtomicU64>) {
    let calls = Arc::new(AtomicU64::new(0));
    let callback = Arc::clone(&calls);
    let following = follow_with(&world.path, options, move || {
        callback.fetch_add(1, Ordering::SeqCst);
    });
    (following, calls)
}

/// Drops it, and waits until the callback is dropped too.
fn drop_all(following: Following, calls: &Arc<AtomicU64>) {
    guarded("dropping a `Following`", move || drop(following));
    poll_until("the callback to be dropped", || {
        Arc::strong_count(calls) == 1
    });
}

fn hand_and_both() -> [FollowOptions; 2] {
    [by_hand(Some(64)), events_and_polls(Some(64))]
}

/// The handles of the test itself.
const OWN: usize = 2;

/// Looks, and waits for what the world tells.
fn wait_for_world(following: &Following, world: &World, what: &str) {
    following.check().expect("look at the file");
    let expected = Shown::new(world.loads, world.status(), &world.writer.bytes);
    wait_for_shown(following, &expected, what);
}

#[test]
fn ac26_dropping_while_the_file_is_missing() {
    for options in hand_and_both() {
        let mut world = World::new(&varied_content(300));
        let (following, calls) = follow_counted(&world, options);
        world.apply(&Step::Delete);
        wait_for_world(&following, &world, "the delete");
        assert_eq!(following.status(), Status::Missing);
        let kept = Kept::new(following.snapshot());
        assert!(handles(&world.writer.metadata()) > OWN, "not open");

        drop_all(following, &calls);
        kept.assert_unchanged("after the drop");
        let count = calls.load(Ordering::SeqCst);
        world.writer.append(b"after the drop\n");
        world.apply(&Step::New(b"a new file\n".to_vec()));
        thread::sleep(A_SECOND);
        assert_eq!(calls.load(Ordering::SeqCst), count, "calls after the drop");
        drop(kept);
        poll_until("the new file not to be open", || {
            handles(&world.writer.metadata()) == OWN
        });
    }
}

#[test]
fn ac26_dropping_closes_a_file_that_was_deleted() {
    for options in hand_and_both() {
        let mut world = World::new(&varied_content(300));
        let (following, calls) = follow_counted(&world, options);
        world.apply(&Step::Delete);
        wait_for_world(&following, &world, "the delete");
        let kept = Kept::new(following.snapshot());
        drop_all(following, &calls);
        kept.assert_unchanged("after the drop");
        drop(kept);
        poll_until("the deleted file to be closed", || {
            handles(&world.writer.metadata()) == OWN
        });
    }
}

#[test]
fn ac26_dropping_after_several_loads() {
    for options in hand_and_both() {
        let mut world = World::new(&varied_content(300));
        let (following, calls) = follow_counted(&world, options);
        wait_for_world(&following, &world, "the first file");
        let mut kept = vec![Kept::new(following.snapshot())];
        let mut files = vec![world.writer.metadata()];
        for i in 1..=5 {
            let bytes = varied_content(300 + 10 * i);
            // The handles of the test to the file before go here.
            world.apply(&Step::RenameOver(bytes));
            wait_for_world(&following, &world, "another file");
            kept.push(Kept::new(following.snapshot()));
            files.push(world.writer.metadata());
        }
        for file in &files {
            assert!(handles(file) > 0, "closed while a snapshot reads it");
        }

        drop_all(following, &calls);
        for snapshot in &kept {
            snapshot.assert_unchanged("after the drop");
        }
        drop(kept);
        drop(world);
        for file in &files {
            poll_until("every file to be closed", || handles(file) == 0);
        }
    }
}

#[test]
fn ac26_dropping_while_a_load_runs() {
    for options in [by_hand(None), events_and_polls(None)] {
        let world = World::new(&varied_content(300));
        let (following, calls) = follow_counted(&world, options);
        wait_for_world(&following, &world, "the first file");
        let first = Kept::new(following.snapshot());

        let huge = huge_file();
        let huge_metadata = fs::metadata(&huge.path).expect("stat the huge file");
        fs::rename(&huge.path, &world.path).expect("rename the huge file over the path");
        following.check().expect("look at the file");
        let early = first_lines(&following);
        let later = wait_for_601(&following);
        assert_eq!((early.generation(), later.generation()), (1, 1));
        assert_not_caught_up(&following);

        drop_all(following, &calls);
        first.assert_unchanged("after the drop");
        assert_huge_lines(&early);
        assert_huge_lines(&later);
        drop((first, early, later));
        poll_until("the huge file to be closed", || {
            handles(&huge_metadata) == 0
        });
        poll_until("the first file to be closed", || {
            handles(&world.writer.metadata()) == OWN
        });
    }
}

// AC-27

#[test]
fn ac27_traits_of_status() {
    fn check<T: Clone + Copy + Debug + PartialEq + Eq>(_: T) {}
    let all = [
        Status::Followed,
        Status::Missing,
        Status::NotAFile,
        Status::Utf16,
        Status::Unreadable(ErrorKind::PermissionDenied),
        Status::Unreadable(ErrorKind::Other),
    ];
    for (i, one) in all.iter().enumerate() {
        check(*one);
        for (j, other) in all.iter().enumerate() {
            assert_eq!(one == other, i == j, "{one:?} and {other:?}");
        }
    }
}
