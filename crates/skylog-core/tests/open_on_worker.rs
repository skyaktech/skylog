//! Opening a log on a worker of a `rayon` pool that has no other worker
//! free. Spec 23-1, AC-1 and AC-2.
//!
//! Each call runs on a thread of its own and is waited for with a guard, so
//! that a call that never returns fails its test. That is a guard against a
//! hang, not a speed limit. The global pool has its own file.

use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use rayon::prelude::*;
use rayon::{ThreadPool, ThreadPoolBuilder};
use skylog_core::file::FileLog;
use skylog_core::source::LineSource;
use tempfile::TempDir;

const MIB: usize = 1024 * 1024;

/// A guard against a hang, not a speed limit.
const GUARD: Duration = Duration::from_secs(60);

fn chunk() -> NonZeroUsize {
    NonZeroUsize::new(1024).expect("chunk size is not 0")
}

fn pool(threads: usize) -> ThreadPool {
    ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("make a pool")
}

/// Runs `work` on its own thread and returns what it returns. Fails the test
/// if that takes longer than the guard.
fn guarded<T: Send + 'static>(what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(work());
    });
    match receiver.recv_timeout(GUARD) {
        Ok(value) => value,
        Err(RecvTimeoutError::Timeout) => panic!("{what} did not return within {GUARD:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("{what} panicked"),
    }
}

/// Lines that together take 1 MiB, each with its `\n`: empty ones, short
/// ones, and some that go over several chunks. `seed` makes files differ.
fn some_lines(seed: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut left = MIB;
    for i in seed.. {
        let line = match i % 101 {
            0 => format!("{seed} line {i} {}", "far ".repeat(1_500)),
            n if n % 5 == 0 => String::new(),
            n if n % 5 == 1 => format!("{seed} line {i} é€😀"),
            n => format!("{seed} line {i} {}", "x".repeat(n)),
        };
        if line.len() + 1 >= left {
            break;
        }
        left -= line.len() + 1;
        lines.push(line);
    }
    lines.push("z".repeat(left - 1));
    lines
}

fn write_lines(dir: &TempDir, name: &str, lines: &[String]) -> PathBuf {
    let mut text = lines.join("\n");
    text.push('\n');
    assert_eq!(text.len(), MIB);
    let path = dir.path().join(name);
    fs::write(&path, text).expect("write the test file");
    path
}

/// Checks `log` against the lines written, and against what `open` gives
/// outside a pool.
#[track_caller]
fn assert_same_log(log: &FileLog, path: &Path, lines: &[String]) {
    let outside = FileLog::open(path).expect("open the test file outside a pool");
    assert_eq!(log.line_count(), lines.len() as u64, "line count");
    assert_eq!(log.line_count(), outside.line_count(), "line count");
    for (index, text) in (0..).zip(lines) {
        let line = log.line(index);
        assert!(line.as_ref() == Some(text), "line {index} differs");
        assert!(line == outside.line(index), "line {index} differs");
    }
    assert_eq!(log.line(log.line_count()), None, "past the last line");
}

// AC-1

#[test]
fn ac1_open_returns_on_the_only_thread_of_a_pool() {
    let dir = tempfile::tempdir().expect("make a temporary folder");
    let lines = some_lines(1);
    let path = write_lines(&dir, "one.log", &lines);
    let to_open = path.clone();
    let log = guarded("open_with_chunk_size in a pool of 1 thread", move || {
        pool(1).install(|| FileLog::open_with_chunk_size(&to_open, chunk()))
    })
    .expect("open the test file");
    assert_same_log(&log, &path, &lines);
}

#[test]
fn ac1_wait_returns_on_the_only_thread_of_a_pool() {
    let dir = tempfile::tempdir().expect("make a temporary folder");
    let lines = some_lines(2);
    let path = write_lines(&dir, "one.log", &lines);
    let to_open = path.clone();
    let log = guarded("wait in a pool of 1 thread", move || {
        pool(1).install(|| {
            FileLog::open_in_background_with_chunk_size(&to_open, chunk())
                .expect("open the test file in the background")
                .wait()
        })
    })
    .expect("index the test file");
    assert_same_log(&log, &path, &lines);
}

// AC-2

#[test]
fn ac2_eight_files_opened_at_once_in_a_pool_of_2_threads() {
    let dir = tempfile::tempdir().expect("make a temporary folder");
    let files: Vec<(PathBuf, Vec<String>)> = (0..8)
        .map(|n| {
            let lines = some_lines(n);
            (write_lines(&dir, &format!("{n}.log"), &lines), lines)
        })
        .collect();
    let paths: Vec<PathBuf> = files.iter().map(|(path, _)| path.clone()).collect();
    let logs: Vec<_> = guarded("opening 8 files in a pool of 2 threads", move || {
        pool(2).install(|| {
            paths
                .par_iter()
                .map(|path| FileLog::open_with_chunk_size(path, chunk()))
                .collect()
        })
    });
    assert_eq!(logs.len(), 8);
    for (log, (path, lines)) in logs.into_iter().zip(&files) {
        assert_same_log(&log.expect("open a test file"), path, lines);
    }
}
