---
id: M1-1
title: Read and index real files in skylog-core
status: approved      # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/1
---

## Problem

skylog can only show lines it makes up itself (`SyntheticLog`). `skylog-core` has no way to open a file, count its lines or fetch one of them.

## Goal

`skylog-core` opens a UTF-8 log file of any size, knows how many lines it has, and returns any line by its number through the existing `LineSource` trait.

This is spec 1 of 3 for milestone M1. Opening blocks until the whole file is indexed.

## Non-goals

- Any change to the app (`crates/skylog`). It opens real files in M2.
- Reading lines before indexing ends, progress, and cancelling: spec 2 of M1.
- The large-file generator and benches: spec 3 of M1.
- Following a file that grows, shrinks or is replaced: M5. Here the file is taken as it was when opened.
- Reading UTF-16, and recognizing UTF-16 without a byte order mark: issue #17.
- Reading only a part of a very long line: M2.

## Acceptance criteria

In the examples, `\n`, `\r` and `\xNN` stand for single bytes. Line numbers count from 0, as in `LineSource`.

Lines:

- **AC-1**: An empty file opens without error. It has 0 lines and `line(0)` is `None`.
- **AC-2**: Every `\n` ends a line. Text after the last `\n` is one more line, and a file that ends with `\n` has no extra empty line after it.

  | File | Lines |
  | --- | --- |
  | `a\nb\n` | `a`, `b` |
  | `a\nb` | `a`, `b` |
  | `\n` | one empty line |
  | `a\n\nb` | `a`, empty, `b` |

- **AC-3**: One `\r` directly before a `\n` belongs to the line ending and is not part of the text. Every other `\r` stays. The file `a\r\nb\rc\r\r\nd\r` has the lines `a`, `b\rc\r` and `d\r`.
- **AC-4**: Bytes that are not valid UTF-8 become U+FFFD, for each line on its own, exactly as `String::from_utf8_lossy` does with the bytes of that line. The file `a\xFFb\n\xE2\x82\nc` has the lines `a\u{FFFD}b`, `\u{FFFD}` and `c`.
- **AC-5**: A UTF-8 byte order mark (`\xEF\xBB\xBF`) at the start of the file is not part of line 0. A file with nothing else in it has 0 lines. Anywhere else it stays in the text as U+FEFF.
- **AC-6**: `line(index)` is `None` for every index from `line_count()` up to and including `u64::MAX`.
- **AC-7**: For any content and any chunk size from 1 byte up, `line_count()` and the text of every line equal those of a naive reference: drop a leading UTF-8 byte order mark, split after every `\n`, remove the line ending as in AC-2 and AC-3, then apply `String::from_utf8_lossy`. This holds whatever the order in which lines are asked for. Content that starts like UTF-16 (AC-12) is left out.
- **AC-8**: With the default chunk size of 4 MiB, the same holds for a file with a 10 MiB line between two short ones, and for a file in which a `\r\n` is split by the 4 MiB border (`\r` is the last byte of the first chunk, `\n` the first byte of the second).
- **AC-9**: Lines that start more than 4 GiB into a file have the right number and text.

Opening:

- **AC-10**: A path that is not a regular file is refused with `OpenError::NotAFile`. This covers a folder and a named pipe. For a named pipe, `open` returns even though nothing ever writes to the pipe.
- **AC-11**: Errors of the operating system are passed on as `OpenError::Io` with their kind: `NotFound` for a missing file, `PermissionDenied` for a file without read permission.
- **AC-12**: A file that starts with `\xFF\xFE` or `\xFE\xFF` is refused with `OpenError::Utf16`, whose message contains `UTF-16`.
- **AC-13**: A symbolic link to a regular file opens like the file itself.

After opening:

- **AC-14**: Bytes appended to the file after opening change neither `line_count()` nor the text of any line, also when the file did not end with `\n`.
- **AC-15**: After the file is deleted, or another file is renamed over its path, every line still reads as it did when the file was opened.
- **AC-16**: After the file is cut shorter in place, no call panics. Lines whose bytes, line ending included, all lie before the cut read as before. Every other line is either its original text or `None`, never a part of it or other text.
- **AC-17**: Several threads can read from one opened log at the same time, and each gets the same text for a line as a single thread does.

## Test plan

All tests are integration tests in `crates/skylog-core/tests/`, in a new file. They write real files into temporary folders.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | |
| AC-2 | integration | Every row of the table |
| AC-3 | integration | |
| AC-4 | integration | |
| AC-5 | integration | |
| AC-6 | integration | Include `line_count()` itself and `u64::MAX` |
| AC-7 | integration, proptest | Build content mostly from `\n`, `\r`, `\r\n`, short text, multi-byte characters, parts of them and invalid bytes, so that borders are hit often. Include files of more than 300 lines, chunk sizes from 1 byte to larger than the file, and lookups in random order |
| AC-8 | integration | Plain tests, compare against the same reference |
| AC-9 | integration | Sparse file: a short line, a gap of 5 GiB made by seeking, then `\n` and 300 short lines. Takes 8 KB on disk, and scanning it took 0.4 s in a debug build. Never ask for line 1, which is the gap. Check only lines from 130 up |
| AC-10 | integration | Make the pipe with the `mkfifo` command. Run `open` on its own thread and give up after a generous wait, so that a hang fails the test. That is a guard, not a speed limit |
| AC-11 | integration | File mode `000` for the second case |
| AC-12 | integration | Both byte orders, and a file of only those two bytes |
| AC-13 | integration | |
| AC-14 | integration | Small chunk size and more content than one chunk |
| AC-15 | integration | Small chunk size, read lines not asked for before. Both cases: deleted, and renamed over |
| AC-16 | integration | Small chunk size, cut in the middle of a line, with some lines read before the cut and some not |
| AC-17 | integration | At least 8 threads, different random orders, small chunk size |

## Constraints and notes

Interface, so that tests and code agree. It is new, in a module `file` of `skylog-core`:

```rust
pub struct FileLog { /* private */ }            // Debug + Send + Sync

impl FileLog {
    pub const DEFAULT_CHUNK_SIZE: usize = 4 * 1024 * 1024;

    /// Opens and indexes the file. Returns when the index is complete.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, OpenError>;

    /// Like `open`, reading `chunk_size` bytes at a time, for indexing and for
    /// looking up lines. Any size gives the same lines.
    pub fn open_with_chunk_size(
        path: impl AsRef<Path>,
        chunk_size: NonZeroUsize,
    ) -> Result<Self, OpenError>;
}

impl LineSource for FileLog { /* ... */ }

pub enum OpenError {                             // Debug + Display + Error
    NotAFile,
    Utf16,
    Io(std::io::Error),
}
```

- `LineSource` and everything else public in `skylog-core` stays as it is.
- Spec 2 adds reading during indexing and cancelling next to `open`. `open` keeps its meaning then.

Decided in PLAN.md, checked in review and not by tests:

- Read with positioned reads (`pread`), never `mmap`. `unsafe` stays forbidden.
- The index is built by a parallel scan for `\n` on a `rayon` pool. It stores about one offset per 128 lines, not one per line.
- Memory does not grow with the file, apart from the index. Blocks read for lookups are kept in a cache of at most 64 MiB, so that the lines of one screen do not each read the disk.
- A read that fails, or finds the file shorter than expected, makes `line` return `None`. While opening, a failed read is `OpenError::Io`, and a file that gets shorter is indexed up to its new end.
- Only macOS is built and tested now. Keep calls that exist only on Unix in one place, because Linux and Windows follow.

Dependencies allowed:

- `rayon` and `memchr` for `skylog-core`.
- `tempfile` as a dev-dependency of `skylog-core`. `proptest` is there already.
- All of them are already in `Cargo.lock` through gpui. The coder adds them to the `Cargo.toml` files and updates `Cargo.lock`, because the gates run with `--locked`.
- The test writer uses `tempfile` without adding it. Until the coder does, the new tests do not compile. That is expected.

Speed is not an acceptance criterion. The target is 8 GB with 64M lines in under 0.5 s (cached, M4 Max). Spec 3 adds the bench for it. Until then, time `FileLog::open` on a large file by hand in a release build.

## Open questions

None.
