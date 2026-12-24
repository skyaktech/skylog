---
id: M5-2
title: Load a followed file again when it shrinks, is rewritten or replaced, and wait for one that is gone
status: approved     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/5
---

## Problem

Since spec M5-1 `skylog-core` follows a file that grows. But logs are rotated: renamed away, replaced by a new file, or cut to nothing and written again. A `Following` then goes on reading the old file, or shows other bytes at the places its lines were, and a file that is cut while it is indexed ends following with an error.

## Goal

A `Following` follows its path. When its file shrinks or is rewritten, it is loaded again from the start. When another file comes to the path, that one is loaded. When nothing readable is there, the lines stay, and the status tells why. Every snapshot tells which load it is of, so that a caller knows when lines and matches of before no longer count.

This is spec 2 of 3 for milestone M5. Spec 3 is the app.

## Non-goals

- Any change to the app (`crates/skylog`).
- A rewrite in place that keeps the length, or makes the file longer, and changes neither of the two places that are compared (AC-5): it is not noticed.
- Keeping lines, or the results of scans, over a load: a file that is loaded again is read from its start, also when only its last byte was cut off.
- Reading the rest of the old file when another one comes to the path.
- Waiting for a file that is not there when `follow` is called: that is still `OpenError`.
- A byte order mark written after a load began: as in spec M5-1, it is looked for when a load begins, in the bytes that are there then. And UTF-16 is not refused when the same file is loaded again (AC-12).
- What snapshots of an earlier load read after their file was cut or rewritten: other text, or nothing. It must only not crash (AC-21).
- What `open`, `open_in_background`, `Indexing`, `Scan`, `Search` and `Matches` do today.

## Acceptance criteria

Lines count from 0. `\n` and `\xNN` stand for single bytes. The interface is in the notes. **By hand**, to **look**, to **settle**, the **open line** and **equal** are as in spec M5-1.

The **path** is the one given to `follow`. The **followed file** is the file that a `Following` reads: at first the one at the path. It stays the followed file, also when it is renamed or deleted, until another one is loaded.

A **load** is the reading of a file from its start. The first load of a `Following` has the generation 0, each one after it one more. A file is **loaded** when a new load begins: from then on `snapshot()` gives snapshots with the new generation, which show that file as `follow` would show it, with no lines at first, and `progress()` is that of the new load. The followed file is **loaded again** when it is itself loaded anew.

A **fresh load** is `FileLog::open_with_chunk_size` of the followed file, with the same chunk size.

When the followed file shrinks:

- **AC-1**: When the followed file is shorter than at the last look, it is loaded again. Once settled, a new snapshot equals a fresh load. By hand:

  | File when opened | Then | Lines | `complete_lines()` | Generation |
  | --- | --- | --- | --- | --- |
  | `a\nb\nc\n` | cut to 3 bytes | `a`, `b` | 1 | 1 |
  | | `x\n` appended | `a`, `bx` | 2 | 1 |
  | | cut to 4 bytes | `a`, `bx` | 1 | 2 |
  | | cut to 0 bytes | none, and `progress()` is 0 of 0 | 0 | 3 |
  | | `d\n` appended | `d` | 1 | 3 |

- **AC-2**: This holds for a file that was cut and written to again before the next look, as long as it is shorter than before: `a\nb\nc\n`, cut to 0 bytes and `z\n` appended, has the line `z` and the generation 1.
- **AC-3**: A cut while the file is still being indexed is a cut like any other. `error()` stays `None`, and after the next look the file is loaded again: for the huge file of spec M1-2, cut in the first MiB of its second gap, a snapshot of generation 1 has at least 601 lines soon, with the texts they had.

When it is rewritten:

- **AC-4**: At each look, two places of the followed file are compared with what they held when they were indexed: its first 1,024 bytes, and the last 1,024 bytes of what is indexed, or all that is indexed if that is less. If one of them differs, the file is loaded again. By hand, each written in place, without a cut:

  | File when opened | Written over it | Lines | Generation |
  | --- | --- | --- | --- |
  | `aaa\nbbb\n` | `X` at byte 1 | `aXa`, `bbb` | 1 |
  | `aaa\nbbb\n` | `X` at byte 7, where the last `\n` is | `aaa`, `bbbX` | 1 |
  | `aaa\nbbb\n` | `ccc\nddd\neee\n` from byte 0 | `ccc`, `ddd`, `eee` | 1 |
  | 5,000 lines | `X` at the last byte, then 5 lines appended, then one look | those of a fresh load | 1 |

- **AC-5**: Nothing that is appended loads a file again: for any content in pieces as in AC-5 of spec M5-1, and any chunk size, every snapshot has the generation 0. And AC-18 of spec M5-1 holds as before: setting the times of the file changes nothing and calls nobody.

When another file is at the path, or none:

- **AC-6**: When a regular file other than the followed one is at the path, it is loaded: by a rename over the path, by a new file after a delete or a rename, or by a symbolic link at the path that is made to point to another file. Once settled, a new snapshot equals a fresh load of it, and `status()` is `Followed`.
- **AC-7**: When no file is at the path, after a delete or a rename, `status()` is `Missing`. Nothing is loaded: new snapshots keep their generation and their lines. What is appended to the followed file through a handle that is still open is shown as before.
- **AC-8**: So a rotation by hand goes like this:

  | Step | Lines | Generation | `status()` |
  | --- | --- | --- | --- |
  | `app.log` with `a\nb\n` is followed | `a`, `b` | 0 | `Followed` |
  | It is renamed to `app.log.1` | `a`, `b` | 0 | `Missing` |
  | `c\n` is appended through the handle of the writer | `a`, `b`, `c` | 0 | `Missing` |
  | A new `app.log` with `d\n` is written | `d` | 1 | `Followed` |
  | `e\n` is appended to `app.log.1` | `d` | 1 | `Followed` |
  | `f\n` is appended to `app.log` | `d`, `f` | 1 | `Followed` |

- **AC-9**: When what is at the path cannot be followed, nothing is loaded, the followed file stays as in AC-7, and `status()` tells why:

  | At the path | `status()` |
  | --- | --- |
  | a folder | `NotAFile` |
  | a named pipe, which is never opened: no look waits for a writer | `NotAFile` |
  | a file that starts with a UTF-16 byte order mark | `Utf16` |
  | a file that may not be read | `Unreadable(ErrorKind::PermissionDenied)` |

- **AC-10**: As soon as it can be followed, it is loaded at the next look: after the file of AC-9 may be read, after the folder is removed and a file written, after the UTF-16 file is replaced by another.
- **AC-11**: The followed file is loaded again when it shrinks or is rewritten, also while it is not at the path: in AC-8, a cut of `app.log.1` to 2 bytes before the new `app.log` is written gives the line `a`, the generation 1 and `Missing`.
- **AC-12**: A UTF-8 byte order mark at the start of a file is left out in every load, as by `open`, and counts in `progress()`: `a\n`, written over with `\xEF\xBB\xBFb\n`, has the line `b` and 5 of 5. When the followed file is loaded again and starts with a UTF-16 byte order mark, it is not refused, and its bytes are shown as they are.

Noticing:

- **AC-13**: With events only (`events: true, poll: None`), each of these is noticed soon, without `check()`: a cut, a rewrite in place that keeps the length, a delete, a rename, a rename of another file over the path, and a new file at the path after a delete. The file that is followed after that is watched as the first one was: what is appended to it is noticed soon.
- **AC-14**: With polling only (`events: false`, and `poll` of 10 ms), the same.
- **AC-15**: By hand, nothing is noticed until `check()`, for a file that has caught up: for a second after another file was renamed over the path, `status()`, and the generation and the lines of a new snapshot, are as before, and the callback is not called. `check()` does all of a look before it returns: the generation of a new snapshot, `status()` and `progress()` are then those after the look, and it returns the length of the file that is followed then.
- **AC-16**: After every load, and after every change of `status()`, the callback is called at least once, when the change can be seen already: a snapshot taken in the last call has the generation and every line of the end.

Snapshots:

- **AC-17**: `generation()` of a snapshot never changes. It is 0 for a log of `open` and of `open_in_background`. Snapshots of one generation keep AC-7 and AC-8 of spec M5-1 among themselves. A later snapshot never has a lower generation.
- **AC-18**: `progress()` starts anew with each load: `total` is the length of the file that is loaded, and both may be less than before. Within one load, AC-19 of spec M5-1 holds.
- **AC-19**: Snapshots of an earlier load whose file was not cut or rewritten read as before, for as long as they live: every line, `line_count()`, `complete_lines()` and `file_len()`. This holds after a delete, a rename, and after another file was loaded, also once the `Following` is dropped.
- **AC-20**: A scan and a search of such a snapshot, started before or after the other file was loaded, end with what they would have found before.
- **AC-21**: Nothing panics, whatever happens to the files: reading a snapshot of any load returns, a scan and a search of it end soon, with a result or with `ScanError::Unreadable`, and `snapshot()`, `progress()`, `status()`, `error()`, `check()` and dropping return.

Any series:

- **AC-22**: For any series of these steps, by hand, with a settle after each: bytes appended to the followed file, the followed file cut to any length, its first byte written over with another, another file renamed over the path, the file at the path deleted, a new file written at the path when none is there. After each step a new snapshot equals a fresh load of the followed file, its generation is the number of loads that the rules above give, `status()` is `Followed` or `Missing` as they give, and `Scan::file` of it ends with the matches of a scan of the fresh load.

While it runs:

- **AC-23**: A load that runs is given up when another begins: while the huge file is being indexed, a small file renamed over its path is loaded and has caught up soon, and the huge file is closed soon after the snapshots of it are dropped.
- **AC-24**: A file that is no longer followed is closed soon after its snapshots are dropped: after 50 rotations as in AC-8, with every snapshot dropped, the process has no more than a few handles more than before, and none of a file that was rotated away.
- **AC-25**: While one thread appends lines and rotates the file as in AC-8, 20 times, and others take snapshots, the complete lines of every snapshot are the first lines of one of the files that were at the path, and no generation is lower than one seen before. Once the writer is done and the `Following` has settled, a snapshot equals a fresh load of the file at the path, and `status()` is `Followed`.
- **AC-26**: Dropping a `Following` ends its work soon in every state: while `status()` is `Missing`, after several loads, and while a load runs. The callback is dropped soon, and every file is closed soon after its snapshots are dropped.
- **AC-27**: `Status` is `Clone + Copy + Debug + PartialEq + Eq`.

## Test plan

All tests are integration tests in `crates/skylog-core/tests/`, in new files whose names start with `follow_`. They may add to the module `follow_support`, and change nothing that is there. The tests of today stay as they are and pass: those of AC-29 of spec M5-1 assert about earlier snapshots only what AC-19 and AC-21 say.

- **By hand** is how most tests run. Only the tests of AC-9, AC-13, AC-14, AC-16, AC-21, AC-23, AC-25 and AC-26 use events or polls.
- **Writing**: appends go through one handle that stays open, as in spec M5-1. A rewrite in place goes through a handle opened for writing without `truncate`, with `write_all_at`. Another file is written beside the path, in the same folder, and renamed over it.
- **Waiting**: as in spec M5-1, with the guard of 60 seconds, and a second of sleep where nothing may happen. With events or polls a look may come between two writes of the test: wait for the generation, the lines and the status together. Assert a generation exactly only where the test makes one change and waits for it, as in AC-13 and AC-14.
- **The huge file**: macOS takes some 20 seconds to cut 16 TiB off it. Only the test of AC-3 does that, once, in a file of its own. AC-23 renames over it, which takes no time.
- **Handles**: as `handles` in `follow_end.rs`, which counts the entries of `/dev/fd` that are a given file. An entry that cannot be read is no file: the kqueue of a watcher is one.
- **Permissions**: a file that may not be read is made with the mode `000`, as for AC-2 of spec M1-2. Tests do not run as root.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | Every row in a row, with a chunk size of 1, of 3 and the default. Then a file of 300 lines: cut in the middle of a line, at the end of a line, and by one byte |
| AC-2 | integration | The example. Then the same file cut to 0 and written to 5 bytes |
| AC-3 | integration | Huge file, after 601 lines were found. By hand: cut, `check()`, then wait. `error()` after it. Never ask for lines 300 and 601 |
| AC-4 | integration | Every row. Then a file of 5,000 bytes: its byte 0, its byte 1,023, its last byte, and the byte 1,024 before its end. A file of 100 bytes: every byte, one per test run. Chunk sizes of 16 and the default |
| AC-5 | integration, proptest | The pieces of AC-5 of spec M5-1. Then 200 appends of one line each to a file that starts with 10 bytes, and to one of 5,000 lines, with a look after each. Set times: `File::set_modified`, then `check()`, with a callback that counts |
| AC-6 | integration | Each of the four ways. The other file is shorter, equally long and longer than the first, and once has the same first 2,000 bytes |
| AC-7 | integration | Delete and rename. 20 appends through the handle after it, a settle after each |
| AC-8 | integration | Every row in a row, by hand |
| AC-9 | integration | Every row, each after a delete. The pipe: made with `mkfifo`, `check()` runs under the guard, and with a poll of 10 ms a second passes and `status()` still returns |
| AC-10 | integration | Each of the three, and the pipe removed and a file written |
| AC-11 | integration | The example. Then a first byte written over, while `Missing` |
| AC-12 | integration | The example. A cut to 0 and `\xFF\xFEa\x00\n\x00` written before the look: `status()` is `Followed`, and reading returns |
| AC-13 | integration | Each of the six, each on a new file of 300 lines. After each: 5 lines appended to the file that is followed then, each waited for |
| AC-14 | integration | The same |
| AC-15 | integration | The second of waiting. Then `check()`, and everything right after it returned, without waiting. The same for a cut and for a delete |
| AC-16 | integration | By hand, with polling only and with events only. The steps of AC-8. The callback notes generation, lines and status of each call |
| AC-17 | integration | Snapshots kept over the steps of AC-1 and AC-8, looked at again at the end. `open` and `open_in_background` |
| AC-18 | integration | The steps of AC-1 and AC-8: `progress()` after each settle. A file with a byte order mark replaced by one without |
| AC-19 | integration | Delete, rename, rename over. A snapshot with an open line. Also with a line of 40,000 bytes, read first only after the other file was loaded |
| AC-20 | integration | A file of some MB with a small chunk size. A scan started before the rename over the path and one after it. A search in both directions |
| AC-21 | integration | With the panic watch of `follow_support`. Snapshots of every load of AC-1 and AC-4, read at the end, each scanned for a text and searched. With events and a poll of 10 ms, 50 steps at random of those of AC-22, without waiting between them |
| AC-22 | integration, proptest | Up to 12 steps. The test keeps what the followed file holds, what is at the path, and the count of loads. A step that changes nothing counts no load and may be left out: a cut to the length the file has, a first byte of an empty file, a delete when nothing is at the path. No content starts with `\xEF`, `\xFE` or `\xFF`. Chunk sizes from 1 byte up |
| AC-23 | integration | Huge file. `handles` of the huge file is 0 soon after its snapshots are dropped |
| AC-24 | integration | By hand. Count the entries of `/dev/fd` that are files, before and after. At most 3 more |
| AC-25 | integration | Events and a poll of 1 ms. 8 threads. Each file gets 500 lines that name it |
| AC-26 | integration | Each of the three. As for AC-28 of spec M5-1 |
| AC-27 | integration | Trait bounds in a test that compiles |

A failure found by proptest becomes a plain test. No test writes more than 20 MB to disk. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree. It is new, in the module `file` of `skylog-core`:

```rust
impl FileLog {
    /// Which load of its `Following` this is a snapshot of: 0 for the
    /// first, one more for each one after it. 0 for every other log.
    pub fn generation(&self) -> u64;
}

impl Following {
    /// Whether the followed file is at the path, or why not.
    pub fn status(&self) -> Status;
}

pub enum Status {                 // Clone + Copy + Debug + PartialEq + Eq
    /// The followed file is at the path.
    Followed,
    /// Nothing is at the path.
    Missing,
    /// What is at the path is no regular file.
    NotAFile,
    /// The file at the path starts with a UTF-16 byte order mark.
    Utf16,
    /// The file at the path cannot be opened or read.
    Unreadable(io::ErrorKind),
}
```

- `Following::check` now does all of a look on its thread: it may open another file. It returns the length of the file that is followed when it returns.
- `Following::error` keeps its meaning: a read that failed has ended following. A file that got shorter is no failed read.
- Everything else that is public in `skylog-core` stays as it is.
- A file is another one than the followed file when its device or its inode differ. The followed file is held open while they are compared, so that its inode is not given to a new file.
- A caller must not carry results over a load: `Scan::file_after` and `combine_after` with an `earlier` of another generation give wrong lines, and nothing in core can tell. The app drops them in spec 3.
- No new dependency. No `unsafe`, no `mmap`.

Checked in review and not by tests:

- A look at a file that has not changed costs little: the state of the path and of the followed file, and at most the two places of AC-4, which are read and not the file. What is compared against is kept in memory.
- After another file was loaded, the watcher watches that one, and the old one no more. The folder of the path is watched too, so that a new file at the path is noticed without a poll. Many events in a row still cost one look.
- A load that is given up stops reading soon, and what it held is freed once its snapshots are dropped.
- The UI thread will call `snapshot`, `progress`, `status` and `error`, and drop `Following`. None of them waits for the disk or for work to end.
- While `status()` is not `Followed`, a look does not read a file that it has refused again and again when nothing about it changed.
- The callback is called without a lock held.

The benches, checked by hand. Before changing any code, run `cargo bench -p skylog-core --bench file -- --save-baseline before-m5-2`, and the same with `--bench filter`. When the code is finished, run both with `--baseline before-m5-2`: no bench may get more than 20 % slower. The two that tell what a look costs now are `follow` of 100 appended lines by hand, and of one line with events only. `follow` until the first 100 lines drifts: run it three times. Give the results in the final answer.

Then update the docs:

- PLAN.md, "Architecture", under Follow: what is there after this spec, what is compared to notice a rewrite, and what is not noticed. "Limits in v0.1": a rewrite in place that changes neither place. The row of M5: that reloading is done in core with this spec.
- The module docs of `file/follow.rs`.

## Open questions

None.
