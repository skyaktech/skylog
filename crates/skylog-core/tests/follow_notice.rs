//! Noticing what is appended, and the callback. Spec M5-1, AC-12 to AC-14
//! and AC-16 to AC-18.

mod follow_support;

use std::fs::{self, OpenOptions};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

use follow_support::*;
use skylog_core::file::{FileLog, FollowOptions};
use skylog_core::source::LineSource;

// AC-12 and AC-13

/// Appends 20 lines and waits for each, without `check()`.
fn check_each_line_is_noticed(options: FollowOptions) {
    let mut file = Growing::new(b"start\n");
    let following = follow(&file.path, options);
    for i in 1..=20 {
        let text = format!("line {i}");
        file.append(format!("{text}\n").as_bytes());
        poll_until(&text, || following.snapshot().line_count() == i + 1);
        let snapshot = following.snapshot();
        assert_eq!(snapshot.line(i), Some(text));
        assert_eq!(snapshot.complete_lines(), i + 1);
    }
    assert_holds(&following.snapshot(), &file.bytes, "at the end");
}

#[test]
fn ac12_with_events_only_each_line_is_noticed() {
    check_each_line_is_noticed(events_only(None));
}

#[test]
fn ac12_with_events_only_an_append_right_after_follow_is_noticed() {
    for i in 0..20 {
        let mut file = Growing::new(b"start\n");
        let following = follow(&file.path, events_only(None));
        file.append(b"right after\n");
        poll_until(&format!("the append to file {i}"), || {
            following.snapshot().line_count() == 2
        });
        assert_eq!(following.snapshot().line(1).as_deref(), Some("right after"));
    }
}

#[test]
fn ac13_with_polling_only_each_line_is_noticed() {
    check_each_line_is_noticed(polling_only(None, Duration::from_millis(10)));
}

// AC-14

#[test]
fn ac14_by_hand_nothing_is_noticed_until_check() {
    guarded("AC-14", check_nothing_is_noticed_until_check);
}

fn check_nothing_is_noticed_until_check() {
    let mut file = Growing::new(b"a\nb\n");
    let (following, calls) = follow_noted(&file.path, by_hand(None));
    wait_until_caught_up(&following);
    let count = calls.wait_until_quiet();
    let progress = following.progress();
    assert_eq!(progress.total, file.len());

    file.append(b"c\nd\n");
    thread::sleep(A_SECOND);
    assert_eq!(following.snapshot().line_count(), 2);
    assert_eq!(following.progress(), progress);
    assert_eq!(calls.count(), count, "calls without a look at the file");

    assert_eq!(following.check().expect("read the length"), file.len());
    assert!(following.progress().total >= file.len());
    settle(&following);
    assert_holds(&following.snapshot(), &file.bytes, "after check()");
    calls.wait_for(4, file.len());
}

// AC-16

/// Guarded as a whole: a callback that is called with a lock held may block
/// any call of the test.
fn check_the_last_call_sees_everything(options: FollowOptions) {
    guarded("AC-16", move || append_and_wait_for_calls(options));
}

fn append_and_wait_for_calls(options: FollowOptions) {
    let hand = !options.events && options.poll.is_none();
    let mut file = Growing::new(b"start\n");
    let (following, calls) = follow_noted(&file.path, options);
    for i in 0..50 {
        // Some appends change no count, only a text and the progress.
        file.append(if i % 5 == 4 { b"open " } else { b"a line\n" });
        if hand {
            following.check().expect("read the length");
        }
    }
    let lines = fresh_load(&file.path, None).line_count();
    calls.wait_for(lines, file.len());

    // One more of each kind, each after everything was seen.
    for piece in [&b"open"[..], b" and closed\n", b"last\n"] {
        file.append(piece);
        if hand {
            following.check().expect("read the length");
        }
        let lines = fresh_load(&file.path, None).line_count();
        calls.wait_for(lines, file.len());
    }
}

#[test]
fn ac16_by_hand_the_last_call_sees_everything() {
    check_the_last_call_sees_everything(by_hand(None));
}

#[test]
fn ac16_with_polling_only_the_last_call_sees_everything() {
    check_the_last_call_sees_everything(polling_only(None, Duration::from_millis(10)));
}

#[test]
fn ac16_with_events_only_the_last_call_sees_everything() {
    check_the_last_call_sees_everything(events_only(None));
}

// AC-17

#[test]
fn ac17_the_callback_is_never_called_on_the_thread_of_a_call() {
    guarded("AC-17", check_threads_of_calls);
}

fn check_threads_of_calls() {
    for options in [by_hand(Some(16)), events_and_polls(Some(16))] {
        let mut file = Growing::new(&varied_content(200));
        // `follow_noted` calls `follow` on a thread of its own, so another
        // one is followed from here.
        let here = thread::current().id();
        let direct = Arc::new(Mutex::new(Vec::new()));
        let threads = Arc::clone(&direct);
        let followed_here = FileLog::follow(&file.path, options.clone(), move || {
            threads.lock().unwrap().push(thread::current().id());
        })
        .expect("follow the test file");
        // Its callback calls `snapshot` and `progress`.
        let (following, calls) = follow_noted(&file.path, options);
        for i in 0..200 {
            file.append(format!("line {i}\n").as_bytes());
            for following in [&*following, &followed_here] {
                following.check().expect("read the length");
                following.snapshot();
                following.progress();
                following.error();
            }
        }
        settle(&followed_here);
        settle(&following);
        calls.wait_for(400, file.len());
        assert!(!calls.threads().contains(&here), "called on this thread");

        poll_until("a call", || !direct.lock().unwrap().is_empty());
        drop(followed_here);
        assert!(
            !direct.lock().unwrap().contains(&here),
            "called on the thread that called `follow`"
        );
    }
}

// AC-18

/// Checks that no call comes for a second after `act`.
fn check_no_call_after(act: impl FnOnce(&Growing) + Send + 'static) {
    guarded("AC-18", move || append_and_then(act));
}

fn append_and_then(act: impl FnOnce(&Growing)) {
    let mut file = Growing::new(b"a\nb\n");
    let (following, calls) = follow_noted(&file.path, events_and_polls(None));
    // An append that is noticed: both the events and the polls run, and a
    // call has seen all there is.
    file.append(b"c\n");
    calls.wait_for(3, file.len());
    let count = calls.wait_until_quiet();

    act(&file);
    thread::sleep(A_SECOND);
    assert_eq!(calls.count(), count, "calls while nothing changed");
    assert_holds(&following.snapshot(), &file.bytes, "at the end");
}

#[test]
fn ac18_no_call_while_nothing_happens() {
    check_no_call_after(|_| ());
}

#[test]
fn ac18_no_call_when_the_times_are_set() {
    check_no_call_after(|file| {
        let earlier = SystemTime::now() - Duration::from_secs(3_600);
        file.file.set_modified(earlier).expect("set the time");
    });
}

#[test]
fn ac18_no_call_when_another_file_in_the_folder_is_written() {
    check_no_call_after(|file| {
        let other = file.dir.path().join("other.log");
        fs::write(&other, b"something\n").expect("write the other file");
        fs::write(&other, b"something else\n").expect("write the other file");
    });
}

#[test]
fn ac18_no_call_when_a_handle_is_closed_that_wrote_nothing() {
    check_no_call_after(|file| {
        let handle = OpenOptions::new()
            .append(true)
            .open(&file.path)
            .expect("open the test file");
        drop(handle);
    });
}
