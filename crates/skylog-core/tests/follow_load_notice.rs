//! Noticing that a followed file is cut, rewritten, removed or replaced, and
//! the callback. Spec M5-2, AC-13 to AC-16.

mod follow_load_support;
mod follow_support;

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::thread;
use std::time::Duration;

use follow_load_support::*;
use follow_support::*;
use skylog_core::file::{FollowOptions, Following, Status};

#[derive(Clone, Copy, Debug)]
enum Change {
    Cut,
    Rewrite,
    Delete,
    Rename,
    RenameOver,
    NewAfterDelete,
}

impl Change {
    /// Changes the file. Afterwards `writer` is that of the file that is
    /// followed then. Returns its generation and the status.
    fn apply(self, following: &Following, path: &Path, writer: &mut Writer) -> (u64, Status) {
        let rotated = path.with_file_name("app.log.1");
        match self {
            Self::Cut => {
                writer.cut(writer.bytes.len() / 2);
                (1, Status::Followed)
            }
            Self::Rewrite => {
                writer.write_at(0, b"X");
                (1, Status::Followed)
            }
            Self::Delete => {
                fs::remove_file(path).expect("delete the file");
                (0, Status::Missing)
            }
            Self::Rename => {
                fs::rename(path, rotated).expect("rename the file");
                (0, Status::Missing)
            }
            Self::RenameOver => {
                *writer = Writer::rename_over(path, b"another\nfile\n");
                (1, Status::Followed)
            }
            Self::NewAfterDelete => {
                fs::remove_file(path).expect("delete the file");
                let expected = Shown::new(0, Status::Missing, &writer.bytes);
                wait_for_shown(following, &expected, "the delete");
                *writer = Writer::create(path, b"a new\nfile\n");
                (1, Status::Followed)
            }
        }
    }
}

// AC-13 and AC-14

/// Changes a file of 300 lines, and appends 5 lines to the one that is
/// followed then. Waits for everything, without `check()`.
fn check_noticed(change: Change, options: FollowOptions) {
    guarded(&format!("noticing {change:?}"), move || {
        let (_dir, path, mut writer) = new_file(&varied_content(300));
        let following = follow(&path, options);
        // A first append is noticed, so whatever watches has started.
        writer.append(b"first\n");
        let at_first = Shown::new(0, Status::Followed, &writer.bytes);
        wait_for_shown(&following, &at_first, "the file and an append");

        let (generation, status) = change.apply(&following, &path, &mut writer);
        let changed = Shown::new(generation, status, &writer.bytes);
        wait_for_shown(&following, &changed, &format!("{change:?}"));
        for i in 0..5 {
            writer.append(format!("appended {i}\n").as_bytes());
            let longer = Shown::new(generation, status, &writer.bytes);
            wait_for_shown(&following, &longer, &format!("line {i} after {change:?}"));
        }
        assert_eq!(following.error(), None);
    });
}

fn polls() -> FollowOptions {
    polling_only(None, Duration::from_millis(10))
}

#[test]
fn ac13_with_events_only_a_cut_is_noticed() {
    check_noticed(Change::Cut, events_only(None));
}

#[test]
fn ac13_with_events_only_a_rewrite_that_keeps_the_length_is_noticed() {
    check_noticed(Change::Rewrite, events_only(None));
}

#[test]
fn ac13_with_events_only_a_delete_is_noticed() {
    check_noticed(Change::Delete, events_only(None));
}

#[test]
fn ac13_with_events_only_a_rename_is_noticed() {
    check_noticed(Change::Rename, events_only(None));
}

#[test]
fn ac13_with_events_only_a_rename_over_the_path_is_noticed() {
    check_noticed(Change::RenameOver, events_only(None));
}

#[test]
fn ac13_with_events_only_a_new_file_after_a_delete_is_noticed() {
    check_noticed(Change::NewAfterDelete, events_only(None));
}

#[test]
fn ac14_with_polling_only_a_cut_is_noticed() {
    check_noticed(Change::Cut, polls());
}

#[test]
fn ac14_with_polling_only_a_rewrite_that_keeps_the_length_is_noticed() {
    check_noticed(Change::Rewrite, polls());
}

#[test]
fn ac14_with_polling_only_a_delete_is_noticed() {
    check_noticed(Change::Delete, polls());
}

#[test]
fn ac14_with_polling_only_a_rename_is_noticed() {
    check_noticed(Change::Rename, polls());
}

#[test]
fn ac14_with_polling_only_a_rename_over_the_path_is_noticed() {
    check_noticed(Change::RenameOver, polls());
}

#[test]
fn ac14_with_polling_only_a_new_file_after_a_delete_is_noticed() {
    check_noticed(Change::NewAfterDelete, polls());
}

// AC-15

fn check_by_hand(change: Change) {
    guarded(&format!("{change:?} by hand"), move || {
        let (_dir, path, mut writer) = new_file(&varied_content(300));
        let (following, calls) = follow_noted(&path, by_hand(None));
        wait_until_caught_up(&following);
        let count = calls.wait_until_quiet();
        let before = Shown::of(&following);
        assert_eq!(before, Shown::new(0, Status::Followed, &writer.bytes));
        let snapshot = Kept::new(following.snapshot());
        let progress = following.progress();

        let (generation, status) = change.apply(&following, &path, &mut writer);
        thread::sleep(A_SECOND);
        assert_eq!(following.status(), Status::Followed, "before check()");
        let new = following.snapshot();
        assert_eq!(new.generation(), 0, "before check()");
        if !matches!(change, Change::Cut) {
            // Of a cut file, other lines may be read.
            assert!(Shown::of(&following) == before, "before check()");
            snapshot.assert_unchanged("before check()");
        }
        assert_eq!(following.progress(), progress, "before check()");
        assert_eq!(calls.count(), count, "calls without a look");

        let len = following.check().expect("look at the file");
        // All of this at once, without waiting.
        assert_eq!(following.snapshot().generation(), generation);
        assert_eq!(following.status(), status);
        assert_eq!(following.progress().total, writer.len());
        assert_eq!(len, writer.len());

        wait_until_caught_up(&following);
        let after = Shown::new(generation, status, &writer.bytes);
        assert!(Shown::of(&following) == after, "after check()");
        poll_until("a call", || calls.count() > count);
    });
}

#[test]
fn ac15_by_hand_a_rename_over_the_path_is_noticed_in_check() {
    check_by_hand(Change::RenameOver);
}

#[test]
fn ac15_by_hand_a_cut_is_noticed_in_check() {
    check_by_hand(Change::Cut);
}

#[test]
fn ac15_by_hand_a_delete_is_noticed_in_check() {
    check_by_hand(Change::Delete);
}

// AC-16

/// What the calls of a callback saw. It knows its `Following` only weakly.
#[derive(Default)]
struct Seen {
    /// Held during a call, so that the last note is that of the last call.
    calling: Mutex<()>,
    count: AtomicU64,
    last: Mutex<Option<Shown>>,
    following: OnceLock<Weak<Following>>,
}

impl Seen {
    fn call(&self) {
        let _calling = self.calling.lock().unwrap();
        self.count.fetch_add(1, Ordering::SeqCst);
        if let Some(following) = self.following.get().and_then(Weak::upgrade) {
            let shown = Shown::of(&following);
            *self.last.lock().unwrap() = Some(shown);
        }
    }

    #[track_caller]
    fn wait_for(&self, expected: &Shown, what: &str) {
        poll_until(&format!("a call that sees {what}"), || {
            self.last.lock().unwrap().as_ref() == Some(expected)
        });
    }
}

/// The steps of AC-8. After each, the last call has seen all of it.
fn check_calls(options: FollowOptions) {
    guarded("AC-16", move || {
        let hand = !options.events && options.poll.is_none();
        let (_dir, path, mut old) = new_file(b"a\nb\n");
        let seen = Arc::new(Seen::default());
        let callback = Arc::clone(&seen);
        let following = Arc::new(follow_with(&path, options, move || callback.call()));
        seen.following
            .set(Arc::downgrade(&following))
            .expect("set once");
        let wait = |generation, status, bytes: &[u8], what: &str| {
            if hand {
                following.check().expect("look at the file");
            }
            seen.wait_for(&Shown::new(generation, status, bytes), what);
        };
        wait_until_caught_up(&following);

        fs::rename(&path, path.with_file_name("app.log.1")).expect("rename the file");
        wait(0, Status::Missing, b"a\nb\n", "that the file is missing");
        old.append(b"c\n");
        wait(0, Status::Missing, b"a\nb\nc\n", "the append after it");
        let mut new = Writer::create(&path, b"d\n");
        wait(1, Status::Followed, b"d\n", "the new file");
        old.append(b"e\n");
        wait(1, Status::Followed, b"d\n", "the new file still");
        new.append(b"f\n");
        wait(1, Status::Followed, b"d\nf\n", "the append to it");

        // An empty file: nothing but the load is to be told.
        let _empty = Writer::rename_over(&path, b"");
        wait(2, Status::Followed, b"", "the empty file");
        assert!(seen.count.load(Ordering::SeqCst) >= 5);
    });
}

#[test]
fn ac16_by_hand_the_last_call_sees_every_load_and_status() {
    check_calls(by_hand(None));
}

#[test]
fn ac16_with_polling_only_the_last_call_sees_every_load_and_status() {
    check_calls(polls());
}

#[test]
fn ac16_with_events_only_the_last_call_sees_every_load_and_status() {
    check_calls(events_only(None));
}
