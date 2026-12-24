---
id: M5-1
title: Follow a file that grows, in skylog-core: watch it, index and filter only what is new
status: implemented  # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/5
---

## Problem

A log is taken as it was when it was opened: `skylog-core` never reads what is written to it later. Most logs are looked at while their program still writes them, so the newest lines, the ones that matter most, are never there.

## Goal

`skylog-core` follows a file: it notices when bytes are appended, indexes only those, and tells its caller. A scan for a pattern goes on from an earlier result and reads only the new lines, and the last line again if it had no line ending yet. After any series of appends, lines and matches equal those of the file opened anew.

This is spec 1 of 3 for milestone M5. Spec 2 is what happens when the file gets shorter, is replaced or deleted. Spec 3 is the app.

## Non-goals

- Any change to the app (`crates/skylog`). It still opens files with `open_in_background`, and shows nothing new after this spec.
- A file that gets shorter, is deleted, renamed, replaced by another one or rewritten in place: spec 2. Here they only must not crash anything (AC-28).
- Waiting for a file that is not there yet.
- A byte order mark written after the file was opened. Whether a file starts with one is decided when it is opened, from the bytes it has then. Later a UTF-8 mark is a character without a width in the first line, and UTF-16 is not refused.
- Reading a very long line faster while it grows: after each append it is read again from its start when it is shown.
- Going on with a search (`Search`) when lines were appended: a search covers the lines its log has when it starts.
- What `open`, `open_in_background`, `Indexing`, `Scan`, `combine`, `combine_after`, `Filtered` and `Search` do today. Bytes appended to a file opened with them are still never read.
- Making indexing or scanning faster.

## Acceptance criteria

Lines count from 0. `\n`, `\r` and `\xNN` stand for single bytes. The interface is in the notes.

A `Following` is what `FileLog::follow` returns. A **snapshot** is the `FileLog` that `Following::snapshot` returns.

The **open line** of a file is the text after its last `\n`, if there is any. It is a line, as it is since spec M1-1, but it has no line ending yet: what is appended next belongs to it. Every other line is **complete**.

A `Following` **looks** at the file when it reads its length: after an event of the system, at a poll, and in `check()`. It has **caught up** when `progress().indexed` equals `progress().total`.

**By hand** are the options `events: false, poll: None`: the file is looked at only when it is opened and in `check()`. To **settle** is to call `check()`, which returns the length of the file, and to wait until `progress().indexed` is that length.

A **fresh load** is `FileLog::open_with_chunk_size` of the file as it is at that moment, with the same chunk size. Two logs are **equal** when they have the same `line_count()` and `complete_lines()`, and the same `line`, `part` and `characters` for every line and any columns.

Opening:

- **AC-1**: `follow` returns while the file is still being indexed: for a file that takes minutes to index, `progress().indexed` is below `progress().total` after it returned, and lines can be read through a snapshot meanwhile, as in AC-3 and AC-4 of spec M1-2.
- **AC-2**: What `open` refuses, `follow` refuses itself with the same `OpenError`: `NotAFile` for a folder and for a named pipe, without waiting for a writer, `Utf16`, and `Io` with the kinds `NotFound` and `PermissionDenied`. The callback is then never called, and is dropped before `follow` returns.
- **AC-3**: Once it has caught up, a snapshot of a file that nobody wrote to equals a fresh load, for any content and any chunk size from 1 byte up. An empty file has no lines, and `progress()` is 0 of 0. A UTF-8 byte order mark is left out, as by `open`.

What is appended:

- **AC-4**: After bytes were appended and the `Following` has settled, a new snapshot equals a fresh load. By hand:

  | File when opened | Appended, one by one | Lines after each | `complete_lines()` after each |
  | --- | --- | --- | --- |
  | `a\n` | `b\n` | `a`, `b` | 2 |
  | `a\nb` | `c`, then `\n`, then `d` | `a`, `bc`. The same. `a`, `bc`, `d` | 1, 2, 2 |
  | empty | `a`, then `\r`, then `\n` | `a`. `a\r`. `a` | 0, 0, 1 |
  | `a\r` | `\nb` | `a`, `b` | 1 |
  | `a\n` | nothing, then `\n` | `a`. `a` and an empty line | 1, 2 |
  | `\xE6\x97` | `\xA5\n` | `日`, where one U+FFFD was before | 1 |

- **AC-5**: For any content, cut at any places into pieces, of which the first is the file when it is opened and each other one is appended, and for any chunk size from 1 byte up: after each piece, once settled, a new snapshot equals a fresh load, and its lines are those of the naive reference in AC-7 of spec M1-1. A piece may be empty, and may end inside a character, and between `\r` and `\n`.
- **AC-6**: `complete_lines()` is how many lines of the log end with `\n`: `line_count()`, or one less if the last line is open. This holds for every `FileLog`, also one of `open`: 2 of 2 for `a\nb\n`, 1 of 2 for `a\nb`, 0 of 1 for `a\r`, 0 of 0 for an empty file. While a file is still being indexed, every line counted is complete: 601 of 601 in the huge file of spec M1-2.
- **AC-7**: A snapshot never changes. Its `line_count()`, `complete_lines()` and `file_len()`, and the text of every line, its open line included, stay what they were, whatever is appended later. So after `a\nb` was opened and `c\n` appended, the first snapshot still has the lines `a` and `b`.
- **AC-8**: A later snapshot has at least as many lines and as many complete lines as an earlier one, and the same text for every complete line of the earlier one.
- **AC-9**: A line longer than 16 KiB, which is read through a map since spec M2-2, grows as any other: `part`, `characters` and `matched` near its end equal those of a fresh load after each append. This holds for an open line that is long already, and for one that gets long by an append. A snapshot taken before still reads the line as it was then, with the columns it had then.
- **AC-10**: With the default chunk size, this holds for appends that end before, at and after the border of 4 MiB, and for `\r\n` with the border or the end of an append between the two bytes.
- **AC-11**: Lines appended more than 4 GiB into a file have the right numbers and texts.

Noticing what is appended:

- **AC-12**: With events only (`events: true, poll: None`), what is appended is in a snapshot soon, without `check()`. The writer keeps the file open and does not sync, as a program that logs does. This holds also for bytes appended right after `follow` returned.
- **AC-13**: With polling only (`events: false`, and `poll` of 10 ms), the same.
- **AC-14**: By hand, nothing is noticed until `check()`: for a second after an append, `line_count()` of a new snapshot and `progress()` are as before, and the callback is not called. `check()` returns the length of the file, and from then on `progress().total` is at least that.
- **AC-15**: `FollowOptions::default()` has the default chunk size, `events: true`, and `poll` of one second.

The callback:

- **AC-16**: After every change of what `snapshot()`, `progress()` or `error()` return, the callback is called at least once, when the change can be seen already: a snapshot taken in the last call has every line.
- **AC-17**: `snapshot()` and `progress()` can be called from the callback. It is never called on the thread that called `follow` or a method of `Following`, while that call runs.
- **AC-18**: While nothing changes, the callback is not called: for a second, with events on and a `poll` of 10 ms, after the `Following` has caught up. Nor is it when the times of the file are set, when another file in the same folder is written, or when nothing is written through a handle that is opened and closed.

Progress:

- **AC-19**: `progress().total` is the length of the file when it was looked at last, a byte order mark included. `progress().indexed` is never more than `total`, and neither goes down. After each settle both are the length of the file.
- **AC-20**: `file_len()` of a snapshot is the `total` of the moment it was taken: after a settle, the length of the file.

While it runs:

- **AC-21**: While a thread appends lines one after another to a file of some MB that was opened with a small chunk size, every snapshot taken has, as its complete lines, the first lines of the file as it is in the end. Once the writer is done and the `Following` has settled, a snapshot equals a fresh load.
- **AC-22**: Several threads can take snapshots and read lines meanwhile, and each gets, for every complete line, the text it has in the end.
- **AC-23**: Other work goes on next to a `Following` of the huge file, which never catches up: a second `Following` catches up with its file and shows what is appended to it, a scan of a file of some MB ends with all its matches, and a file of some MB is opened to its end.

Filters:

- **AC-24**: `Matches::first(lines)` holds the lines of the set that are below `lines`, and covers `lines` lines, or as many as the set covers if those are fewer. `Matches::new([1, 4, 7], 10).first(5)` equals `Matches::new([1, 4], 5)`. `first(10)` and `first(99)` of it equal it. `first(0)` equals `Matches::new([], 0)`.
- **AC-25**: A scan and a search take a snapshot as it is, also when they start after bytes were appended. `a\nERR` is opened and the snapshot `before` taken, then `OR x\nb` is appended and the snapshot `later` taken once settled. For the regex `ERR$`, `Scan::file(&before)` ends with line 1, of 2 lines scanned. `Search::file(&before)` for the text `ERR` finds `1:0..3`, and for `x` nothing.
- **AC-26**: A scan that goes on from an earlier result reads the open line again when that result is cut to the complete lines. In the example of AC-25, with `earlier` the result of `Scan::file(&before)`: `Scan::file_after(&later, &pattern, &earlier.first(before.complete_lines()))` ends with no line, of 3 lines scanned, as `Scan::file(&later)` does.
- **AC-27**: For any content in pieces as in AC-5, any chunk size and any pattern: a scan of the first snapshot, carried on in this way over the snapshot after each piece, ends each time with the matches of a scan of a fresh load, which are those of the reference in AC-7 of spec M3-1. And for up to two includes and two excludes carried on like this, `combine_after(&sets, lines, &result.first(before.complete_lines()))`, with `result` what the step before gave, equals `combine(&sets, lines)` each time.

The end, and files that change in other ways:

- **AC-28**: Dropping a `Following` stops its work soon, also while the huge file is being indexed. Snapshots taken before still read their lines. When they are dropped as well, the file is closed soon. The callback is not called for what is appended after the drop, and is dropped soon itself.
- **AC-29**: After the file is deleted, renamed, has another file renamed over its path, or is cut shorter in place, nothing panics: `snapshot()`, `progress()`, `check()` and reading any snapshot return, and the `Following` can be dropped. Snapshots taken before a delete or a rename read as before. Of the lines of snapshots taken before a cut, each reads as its text or as `None`, as in AC-18 of spec M1-2. What a `Following` shows from then on is spec 2.
- **AC-30**: `Following` is `Debug + Send + Sync`. `FollowOptions` is `Clone + Debug`.

## Test plan

All tests are integration tests in `crates/skylog-core/tests/`, in new files whose names start with `follow_`. What they share may be a module `follow_support`, as `search_support` is. The tests of today stay as they are and pass.

- **By hand** is how most tests run: nothing depends on when the system tells. Only the tests of AC-12, AC-13, AC-16, AC-18, AC-21 to AC-23, AC-28 and AC-29 use events or polls.
- **Appending**: every test appends through one handle that it opens once in append mode and keeps open, without `sync_all` or `sync_data`. A handle that is closed after each write would hide a watcher that hears of a write only when the writer closes the file.
- **The huge file** is the sparse one of spec M1-2. Each test on it drops its `Following`. Never ask for its lines 300 and 601.
- **Waiting**: "soon" is checked by polling with a guard of 60 seconds, as in `indexing.rs`. That is a guard, not a speed limit. Where a criterion says that nothing happens for a second, the test sleeps a second and then looks: a right implementation never fails that. Never assert that a small file is still being indexed.
- **The callback in tests** counts its calls, or sends on a channel. Where it needs the `Following`, it gets it through a `OnceLock` that the test fills after `follow` returned, held weakly, so that AC-28 can see the callback dropped.
- **Reading everything**: after each step, tests read every line of the new snapshot before the next append, so that the block with the end of the file is cached when it grows.
- **Earlier snapshots**: the tests of AC-4, AC-5 and AC-9 keep every snapshot with the lines it had, and compare all of them again at the end.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | Huge file: poll until `line_count()` is 601, read lines of both groups, then check that it has not caught up |
| AC-2 | integration | Every case, as for AC-2 of spec M1-2. The callback holds an `Arc` of the test: its count is 1 after `follow` returned |
| AC-3 | integration, proptest | Content and chunk sizes as for AC-7 of spec M1-1. An empty file, a file with a byte order mark, the default chunk size |
| AC-4 | integration | Every row, with a chunk size of 1, of 3 and the default. After each step: the lines, `complete_lines()`, and the fresh load |
| AC-5 | integration, proptest | Content as for AC-7 of spec M1-1, of more than 300 lines in some cases, cut into 1 to 8 pieces at random bytes. Chunk sizes from 1 byte to larger than the file. The content does not start with `\xEF`, `\xFE` or `\xFF` |
| AC-6 | integration | Every example, through `open`, `open_in_background` then `wait`, and `follow`. The huge file through `follow` |
| AC-7 | integration | The example. Then with the tests of AC-4, AC-5 and AC-9 |
| AC-8 | integration | With the tests of AC-5 and AC-21: each snapshot against the one before |
| AC-9 | integration | A line of 10,000 characters of 3 bytes and 2 columns, appended in three pieces that end inside a character, to 60,000 characters, then `\n`. Columns near the start, the middle and the end. Then a line of 100 bytes that gets 20,000 more, and then 20,000 again. A small chunk size and the default |
| AC-10 | integration | A file that ends 10 bytes before the border: a first line, a gap made by seeking, and `\n`. Appends of 5, 5, 1 and 100 bytes, with line endings among them. Then again with `\r` as the last byte before the border and `\n` after it, and with `\r` as the last byte of an append |
| AC-11 | integration | The sparse file of AC-9 of spec M1-1, with a gap of 5 GiB. 300 lines appended in three steps |
| AC-12 | integration | 20 lines, one at a time, each waited for. Then 20 new files, each appended to right after `follow` returned |
| AC-13 | integration | 20 lines, one at a time, each waited for |
| AC-14 | integration | The second of waiting, then `check()` and settle |
| AC-15 | integration | The three fields |
| AC-16 | integration | By hand, with polling only and with events only. 50 appends. The callback notes `snapshot().line_count()` of each call. Wait until the last note is the count of the fresh load |
| AC-17 | integration | The thread ids of the calls, against that of the test, which calls `check()` in a loop meanwhile |
| AC-18 | integration | Each of the four. Times set with `File::set_modified` |
| AC-19 | integration | A file with a byte order mark and one without, 20 appends. Both numbers of every `progress()` seen against the one before |
| AC-20 | integration | After each of 5 settles. The earlier snapshots keep theirs |
| AC-21 | integration | Chunk size of 1,024 bytes. 20,000 lines appended, each with one `write_all`. Polling of 1 ms, and again with events only |
| AC-22 | integration | At least 8 threads, with the writer of AC-21 |
| AC-23 | integration | Huge file as the first |
| AC-24 | unit | The examples. Then against `Matches::new` for a set of some hundred lines and every `lines` from 0 to past its end, also for a set that a scan of a file gave in several parts |
| AC-25 | integration | The example. Both chunk sizes 1 and the default |
| AC-26 | integration | The example. Then the same with `ERROR` as the text, which the line matches only after the append |
| AC-27 | integration, proptest | With the pieces of AC-5 and the patterns of AC-7 of spec M3-1. By hand |
| AC-28 | integration | Huge file, and a small file that has caught up, with events and a poll of 10 ms. Whether the file is closed: as for AC-15 of spec M1-2. For the callback: 20 appends after the drop, a second of waiting, and `Arc::strong_count` |
| AC-29 | integration | Each of the four, with a small file that has caught up, by hand and with events and a poll of 10 ms. A cut in the middle of a line and to 0 bytes. The huge file, cut as in AC-18 of spec M1-2. After each: `check()`, an append through the handle of the test, `check()` again, and a second of waiting. Assert nothing about new snapshots but that reading them returns |
| AC-30 | integration | Trait bounds in a test that compiles |

A failure found by proptest becomes a plain test. No test writes more than 20 MB to disk. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree. It is new, in the modules `file` and `filter` of `skylog-core`:

```rust
impl FileLog {
    /// Opens the file and returns at once. It is indexed in the background,
    /// and so is what is appended to it later, until the `Following` is
    /// dropped. `on_change` is called after each change.
    pub fn follow(
        path: impl AsRef<Path>,
        options: FollowOptions,
        on_change: impl Fn() + Send + Sync + 'static,
    ) -> Result<Following, OpenError>;

    /// How many lines, from the first on, have their line ending. Their
    /// text is the same in every later snapshot.
    pub fn complete_lines(&self) -> u64;
}

pub struct FollowOptions {                        // Clone + Debug + Default
    pub chunk_size: NonZeroUsize,
    /// Whether the system is asked to tell when the file is written to.
    pub events: bool,
    /// How often the length of the file is read anyway. `None`: never.
    pub poll: Option<Duration>,
}

/// A log that is followed. Dropping it ends the work.
pub struct Following { /* private */ }            // Debug + Send + Sync

impl Following {
    /// The lines found so far.
    pub fn snapshot(&self) -> FileLog;
    /// Bytes indexed, and the length of the file when it was looked at last.
    pub fn progress(&self) -> Progress;
    /// Looks at the file now, on this thread, and returns its length. What
    /// is new is indexed in the background.
    pub fn check(&self) -> io::Result<u64>;
    /// Why following has ended, if a read failed. The lines found before
    /// can still be read.
    pub fn error(&self) -> Option<io::ErrorKind>;
}

impl Matches {
    /// The lines below `lines`, covering no more than them.
    pub fn first(&self, lines: u64) -> Matches;
}
```

- `Progress` and `OpenError` are those of today. `FileLog::file_len` gets the meaning of AC-20 for snapshots of a `Following`, and keeps its own for every other log.
- Everything else that is public in `skylog-core` stays as it is. Private code may change and be shared: the index, the block cache, the maps of long lines, the scan.
- The callback may be called many times a second while a large file is indexed. It should do next to nothing: the app will wake its window with it and show at most one snapshot per frame.
- One new dependency: `notify`, version 9, in the workspace and in `skylog-core`. Its features are the coder's choice. A program that logs keeps its file open, so an event must come for each write, not only when the writer closes the file: AC-12 fails otherwise. On macOS the kernel is said to tell FSEvents of a write only at the close, and kqueue (feature `macos_kqueue`) at each write. That is from memory, not tried: try it before choosing. Nothing else is added to any `Cargo.toml`, but the benches below.
- No `unsafe`, no `mmap`.
- The polls stay on next to the events because nobody can tell whether events come: on a network disk they may not.

Checked in review and not by tests:

- After an append, only the new bytes are read for the index, wherever the file is long: the work does not grow with the file. The index after many small appends takes about what the index of a fresh load takes, not a checkpoint per append.
- `Scan::file_after` reads only the lines after those it takes from `earlier`, and the open line no further than `LINE_LIMIT`.
- No append is missed between the opening and the start of watching: the file is looked at once more when watching has started. `follow` does not wait for the watcher, and the first lines are there as fast as with `open_in_background`.
- Many events in a row cost one look and one read of what is new, not one each.
- While nothing is written, no thread works but for the poll, which reads the length of the file and nothing else. Nothing spins.
- The UI thread will call `snapshot`, `progress` and `error`, and drop `Following`. None of them waits for the disk or for work to end. `check` reads the length on its thread, and is not for the UI thread.
- A read that fails ends following: `error()` tells why, the callback is called, and the lines found before can still be read.
- The callback is called without a lock held.

The benches, checked by hand. Before changing any code, run `cargo bench -p skylog-core --bench file -- --save-baseline before-m5-1`, and the same with `--bench filter` and `--bench search`. When the code is finished, run all three with `--baseline before-m5-1`, or `--baseline-lenient` for `file` and `filter`, which get new benches: no bench of today may get more than 20 % slower.

New benches. Those that append use a file of their own of 1,000,000 lines in `target/tmp/`, written for the run and removed after it, and keep what they append below 1 GB in all. Never append to the 8 GB file: the other benches need it as it is.

| Bench | In | Limit |
| --- | --- | --- |
| `follow` of the 8 GB file until it has caught up | `file` | 0.5 s |
| `follow` of it until the first 100 lines are read from a snapshot | `file` | Part of the 100 ms for the first screen. Not slower than the same with `open_in_background` by more than 20 % |
| By hand: 100 lines appended, `check()`, until `indexed` is the length | `file` | 5 ms |
| Events only: one line appended, until a snapshot taken in the callback has it | `file` | 100 ms |
| `Scan::file_after` of `INFO` on the 8 GB file, to its end, from the complete result cut by `first` to all but the last 1,000 lines | `filter` | 10 ms |

Give the results in the final answer. If one misses its limit, find out why, and say so if it stays.

Then update the docs:

- PLAN.md, "Evidence": the results. "Architecture", under Follow: what is there after this spec, and that the polls stay on next to the events. The row of M5: that following a file that grows is done in core with this spec.
- AGENTS.md, "Speed": what the new benches measure.
- The module docs of `file.rs`, which say that appended bytes are never read.

## Open questions

None.
