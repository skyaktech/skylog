---
id: M1-2
title: Read lines while a file is being indexed, and cancel indexing
status: approved     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/1
---

## Problem

`FileLog::open` returns only when the whole file is indexed. That takes 0.1 s for 8 GB in the RAM cache, but many seconds for a large file on a slow disk. Until then nothing can be shown, there is no progress to show, and the work cannot be stopped.

## Goal

A log can be opened in the background. Its first lines can be read almost at once, more lines follow as they are found, the progress is known, and the work can be cancelled.

This is spec 2 of 3 for milestone M1, and the last one to be built.

## Non-goals

- Any change to the app (`crates/skylog`). It uses this in M2.
- Calling back when new lines are there. The app asks for a snapshot at most once per frame while indexing runs.
- Lines from the middle or the end of the file before everything in front of them is indexed.
- Pausing, or resuming after a cancel.
- Following a file that grows after it was opened: M5.
- Making indexing faster.

## Acceptance criteria

`Indexing` is what `FileLog::open_in_background` returns. A snapshot is the `FileLog` that `Indexing::snapshot` returns. The interface is in the notes.

Opening:

- **AC-1**: `open_in_background` returns while the file is still being indexed: for a file that takes minutes to index, `is_finished()` is `false` after it returned.
- **AC-2**: What `open` refuses, `open_in_background` refuses itself with the same `OpenError`, before any indexing: `NotAFile` for a folder and for a named pipe, without waiting for a writer, `Utf16` for a UTF-16 byte order mark, `Io` with the kinds `NotFound` and `PermissionDenied`.

While indexing runs:

- **AC-3**: Lines can be read before indexing ends. In a file with 300 lines, a gap of 1 GiB, 300 more lines and a gap of 16 TiB, both groups of lines can be read through a snapshot while `is_finished()` is `false`.
- **AC-4**: A line counts only when its `\n` has been found, or when the end of the file has been reached. In the file of AC-3, while the second gap is being read, `line_count()` is 601 (the first gap is one line) and `line(601)` is `None`.
- **AC-5**: A snapshot never changes. Its `line_count()` and the text of its lines stay the same while indexing goes on, after it ended and after it was cancelled.
- **AC-6**: A later snapshot has at least as many lines as an earlier one, and the same text for every line the earlier one has.
- **AC-7**: `progress().total` is the length of the file in bytes when it was opened. `progress().indexed` never goes down and is never more than `total`. After indexing ended without an error or a cancel, and the file was not cut meanwhile, both are equal. For an empty file both are 0.
- **AC-8**: Several threads can take snapshots and read lines while indexing runs, and each gets the right text for every line.
- **AC-9**: Another log can be opened while a huge one is being indexed, with `open` and with `open_in_background`, and is complete before the huge one is.

The end:

- **AC-10**: `wait` returns the complete log. For any content and any chunk size from 1 byte up, its `line_count()` and the text of every line equal those of `open`, and of the naive reference in AC-7 of spec M1-1.
- **AC-11**: Once indexing has ended, `is_finished()` is `true`, and a snapshot taken then has all lines.

Cancelling:

- **AC-12**: After `cancel()`, `wait` returns `IndexError::Cancelled` soon, not after the rest of the file was read, and `is_finished()` becomes `true`.
- **AC-13**: After `cancel()`, the lines found before it can still be read, through snapshots taken earlier and through a new one.
- **AC-14**: `cancel()` after indexing has ended changes nothing: `wait` returns the complete log.
- **AC-15**: Dropping `Indexing` cancels too. Snapshots taken before still read their lines. When they are dropped as well, the file is closed soon, not after the rest of it was read.

Files that change while they are being indexed:

- **AC-16**: Bytes appended after `open_in_background` returned are never part of the log, also when the file did not end with `\n`.
- **AC-17**: After the file is deleted, or another file is renamed over its path, indexing goes on, and `wait` returns the log of the file as it was opened.
- **AC-18**: After the file is cut shorter in place, nothing panics, and `wait` returns a log, soon if little of the file is left. It has at least as many lines as any snapshot taken before. Of the lines in those snapshots, the ones whose bytes, line ending included, all lie before the cut read as before, and every other one is either its original text or `None`.

## Test plan

All tests are integration tests in `crates/skylog-core/tests/`, in a new file.

**The huge file.** Tests that need indexing to be still running use a sparse file: 300 short lines, a gap of 1 GiB made by seeking, `\n`, 300 short lines, a gap of 16 TiB, `\nend\n`. It takes about 2 ms and less than 100 KB on disk to make. Indexing reads 13 to 25 GiB/s of it on an M4 Max, so it takes more than 10 minutes to the end. No test waits for that: each one cancels or drops its `Indexing`. Never ask for line 300 or line 601 of a complete index, which are the gaps. Of the second group, check only lines from 431 up.

**Waiting.** "Soon" and "before" are checked by polling with a guard of 60 seconds, so that a hang or a full read fails the test. That is a guard, not a speed limit. Never assert that a small file is still being indexed: it may be done at any time.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | Huge file |
| AC-2 | integration | Every case. Make the pipe with the `mkfifo` command, and run the call on its own thread with the guard |
| AC-3 | integration | Huge file: poll until `line_count()` is 601, read lines of both groups, then check that `is_finished()` is `false` |
| AC-4 | integration | Huge file. Every count seen on the way is at most 601 |
| AC-5 | integration | Huge file: take a snapshot as soon as it has lines, compare it again after 601 lines were found and after a cancel. A file of some MB with a small chunk size for after the end |
| AC-6 | integration | A file of some MB with a small chunk size: take snapshots in a loop until the end, compare each with the reference |
| AC-7 | integration | The file of AC-6, the huge file, an empty file, and one that starts with a UTF-8 byte order mark, which counts in both numbers |
| AC-8 | integration | At least 8 threads, on the huge file and on the file of AC-6 |
| AC-9 | integration | Huge file as the first. The other one is larger than 64 MiB, so that it has many chunks |
| AC-10 | integration, proptest | Content and chunk sizes as for AC-7 of spec M1-1, plus an empty file and the default chunk size |
| AC-11 | integration | Poll `is_finished()`, then take the snapshot without calling `wait` |
| AC-12 | integration | Huge file. Cancel right after opening, and after 601 lines were found |
| AC-13 | integration | Huge file |
| AC-14 | integration | |
| AC-15 | integration | Huge file. Whether it is closed: no entry of `/dev/fd` has its inode any more (`fs::metadata` follows them, tried on macOS). Create no second handle to the file in the test |
| AC-16 | integration | A sparse file with one gap of 5 GiB, which takes 0.4 s in a debug build. Append right after opening. With and without a final `\n` |
| AC-17 | integration | The same file. Both cases |
| AC-18 | integration | Huge file, after 601 lines were found. Cut in the middle of a line of the first group, and in the middle of the second gap's first MiB |

The tests of spec M1-1 stay as they are and pass: `open` keeps its meaning.

## Constraints and notes

Interface, so that tests and code agree. It is new, in the module `file` of `skylog-core`:

```rust
impl FileLog {
    /// Opens the file and returns at once. It is indexed in the background.
    pub fn open_in_background(path: impl AsRef<Path>) -> Result<Indexing, OpenError>;

    /// Like `open_in_background`, reading `chunk_size` bytes at a time.
    pub fn open_in_background_with_chunk_size(
        path: impl AsRef<Path>,
        chunk_size: NonZeroUsize,
    ) -> Result<Indexing, OpenError>;
}

/// A log that is being indexed. Dropping it cancels the work.
pub struct Indexing { /* private */ }           // Debug + Send + Sync

impl Indexing {
    /// The lines found so far.
    pub fn snapshot(&self) -> FileLog;
    pub fn progress(&self) -> Progress;
    /// Whether indexing has ended: complete, cancelled or failed.
    pub fn is_finished(&self) -> bool;
    /// Stops the work. Does not wait until it has stopped.
    pub fn cancel(&self);
    /// Waits until indexing has ended.
    pub fn wait(self) -> Result<FileLog, IndexError>;
}

/// In bytes.
pub struct Progress {                            // Debug + Clone + Copy + PartialEq + Eq
    pub indexed: u64,
    pub total: u64,
}

pub enum IndexError {                            // Debug + Display + Error
    Cancelled,
    Io(std::io::Error),
}
```

- Everything public in `skylog-core` today stays as it is.

Checked in review and not by tests:

- The UI thread will call `snapshot`, `progress`, `is_finished` and `cancel`, and drop `Indexing`. None of them waits for the disk or for the work to stop.
- Taking a snapshot does not copy the index, so its cost does not grow with the file.
- All snapshots of one log share one file handle and one block cache of at most 64 MiB.
- Chunks are scanned about in file order, so that the lines found grow steadily from the start. Memory for chunks scanned ahead does not grow with the file.
- Scanning stays parallel, on a `rayon` pool, with positioned reads. No `mmap`, no `unsafe`, and no thread that spins while it waits.
- After a cancel, each thread finishes at most the chunk it is reading.
- If a read fails while indexing, `wait` returns `IndexError::Io`, `is_finished()` is `true`, and the lines found before can still be read.
- `open` and `open_in_background` share the code that scans and builds the index.

The benches, also checked by hand. Add to `crates/skylog-core/benches/file.rs`, on the same 8 GB file:

1. `open_in_background` until the first 100 lines have been read from a snapshot, then drop. It is part of the 100 ms for the first screen.
2. `open_in_background`, then `wait`. The limit is 0.5 s.
3. `snapshot()` of the complete index.

Before changing any code, run `cargo bench -p skylog-core -- --save-baseline before`. When the code is finished, run it with `-- --baseline before`. `open` took 0.10 s before this spec. If it is more than 20 % slower now, find out why, and say so in the final answer if it stays. The first run needs 10 GB of free disk space if the 8 GB file is not in `target/tmp/` any more.

Then update the docs:

- PLAN.md, "Evidence": the new results next to those of M1-3.
- AGENTS.md, "Speed": what the benches of `skylog-core` measure.

No new dependencies, test ones included.

## Open questions

None.
