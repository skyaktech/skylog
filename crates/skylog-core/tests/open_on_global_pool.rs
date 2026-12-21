//! Opening a log on the only thread of the global `rayon` pool. Spec 23-1,
//! AC-3.
//!
//! The global pool is one per process, so these tests are a file of their
//! own. Each sets it to 1 thread before it does anything else, and nothing
//! but the calls under test runs on it. Waiting for them is guarded, so that
//! a call that never returns fails its test. That is not a speed limit.

use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::mpsc;
use std::time::Duration;

use rayon::ThreadPoolBuilder;
use skylog_core::file::FileLog;
use skylog_core::source::LineSource;
use tempfile::TempDir;

const MIB: usize = 1024 * 1024;

/// A guard against a hang, not a speed limit.
const GUARD: Duration = Duration::from_secs(60);

static ONE_THREAD: LazyLock<()> = LazyLock::new(|| {
    ThreadPoolBuilder::new()
        .num_threads(1)
        .build_global()
        .expect("nothing used the global pool before");
});

fn chunk() -> NonZeroUsize {
    NonZeroUsize::new(1024).expect("chunk size is not 0")
}

/// Runs `work` as a job of the global pool, whose only thread it takes.
/// Fails the test if it does not return within the guard. `work` must not
/// panic: that would end the process.
fn on_the_only_thread<T: Send + 'static>(
    what: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    LazyLock::force(&ONE_THREAD);
    let (sender, receiver) = mpsc::channel();
    rayon::spawn(move || {
        let threads = rayon::current_num_threads();
        let _ = sender.send((threads, work()));
    });
    let (threads, value) = receiver
        .recv_timeout(GUARD)
        .unwrap_or_else(|error| panic!("{what} did not return within {GUARD:?}: {error}"));
    assert_eq!(threads, 1, "threads of the global pool");
    value
}

/// Lines that together take 1 MiB, each with its `\n`: empty ones, short
/// ones, and some that go over several chunks.
fn some_lines() -> Vec<String> {
    let mut lines = Vec::new();
    let mut left = MIB;
    for i in 0.. {
        let line = match i % 101 {
            0 => format!("line {i} {}", "far ".repeat(1_500)),
            n if n % 5 == 0 => String::new(),
            n if n % 5 == 1 => format!("line {i} é€😀"),
            n => format!("line {i} {}", "x".repeat(n)),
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

fn write_lines(dir: &TempDir, lines: &[String]) -> PathBuf {
    let mut text = lines.join("\n");
    text.push('\n');
    assert_eq!(text.len(), MIB);
    let path = dir.path().join("one.log");
    fs::write(&path, text).expect("write the test file");
    path
}

/// Compares with the lines written: a log opened here for comparison would
/// need the global pool too.
#[track_caller]
fn assert_lines(log: &FileLog, lines: &[String]) {
    assert_eq!(log.line_count(), lines.len() as u64, "line count");
    for (index, text) in (0..).zip(lines) {
        assert!(
            log.line(index).as_ref() == Some(text),
            "line {index} differs"
        );
    }
    assert_eq!(log.line(log.line_count()), None, "past the last line");
}

fn check(what: &str, open: impl FnOnce(&Path) -> Result<FileLog, String> + Send + 'static) {
    let dir = tempfile::tempdir().expect("make a temporary folder");
    let lines = some_lines();
    let path = write_lines(&dir, &lines);
    let log = on_the_only_thread(what, move || open(&path))
        .unwrap_or_else(|error| panic!("{what}: {error}"));
    assert_lines(&log, &lines);
}

// AC-3

#[test]
fn ac3_wait_returns_on_the_only_thread_of_the_global_pool() {
    check("wait", |path| {
        FileLog::open_in_background_with_chunk_size(path, chunk())
            .map_err(|error| error.to_string())?
            .wait()
            .map_err(|error| error.to_string())
    });
}

#[test]
fn ac3_open_with_chunk_size_returns_on_the_only_thread_of_the_global_pool() {
    check("open_with_chunk_size", |path| {
        FileLog::open_with_chunk_size(path, chunk()).map_err(|error| error.to_string())
    });
}

#[test]
fn ac3_open_returns_on_the_only_thread_of_the_global_pool() {
    check("open", |path| {
        FileLog::open(path).map_err(|error| error.to_string())
    });
}
