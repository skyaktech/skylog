---
id: M3-1
title: Filter engine in skylog-core, and its benches
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/3
---

## Problem

skylog shows a log, but cannot narrow it to the lines that matter. `skylog-core` has no way to find the lines that match a pattern, to combine several such results, or to read the result as a log. And the risk named in PLAN.md is open: what a filter with millions of hits costs was never measured with line numbers.

## Goal

`skylog-core` finds the lines of a log that match a text or a regular expression: in the background, with the first matches almost at once, progress and cancel. The results of several patterns combine into includes and excludes without a new scan, and the result reads as a log of its own. Benches measure the filter targets on the 8 GB file.

This is spec 1 of 4 for milestone M3.

## Non-goals

- Any change to the app (`crates/skylog`). The chip bar is spec 2, the split pane spec 3, in-place mode with progress and cancel on screen spec 4.
- Whether a new chip is text or regex, its case, its color, and how a bad pattern is shown: spec 2.
- Where in a line a pattern matches, for coloring.
- Find next and previous: M4.
- Following a file that grows, and scanning its last line again: M5.
- Lookaround and backreferences: issue #18.
- Matches after the first 4 MiB of a line.
- Whole words, smart case, and any other option of a pattern.
- Making indexing or reading lines faster.

## Acceptance criteria

Lines count from 0, as in `LineSource`. `\n`, `\r` and `\xNN` stand for single bytes. The interface is in the notes.

The **text** of a line is, for a file, its bytes without the line ending (`\n`, or `\r\n`), as they are in the file: nothing becomes U+FFFD. For any other log it is the bytes of `LineSource::line`. A scan looks only at the first `LINE_LIMIT` bytes (4 MiB) of the text. A line **matches** a pattern when `Pattern::is_match` is true for those bytes.

Patterns:

- **AC-1**: A text pattern matches when the bytes contain the text as it is. No character has a special meaning, and spaces count.

  | Text | Matches | Does not match |
  | --- | --- | --- |
  | `a.b` | `xa.by` | `axb` |
  | `\d+` | `a\d+b` | `123` |
  | `(x` | `f(x)` | `x` |
  | ` a` | `b a` | `ba` |
  | `é` | `café` | `cafe` |

- **AC-2**: A regex pattern matches when `regex::bytes::Regex` of the crate `regex`, version 1, built from the pattern with its default options, finds a match in the bytes. So `^` and `\A` are the start of the line, `$` and `\z` its end, and `.` is any character.

  | Regex | Matches | Does not match |
  | --- | --- | --- |
  | `^ab` | `abc` | `cab` |
  | `ab$`, `ab\z` | `cab` | `abc` |
  | `\Aab` | `abc` | `cab` |
  | `a.c` | `abc`, `a\rc` | `ac` |
  | `took \d{4}ms` | `took 1234ms` | `took 123ms` |
  | `colou?r` | `color`, `colour` | `colr` |
  | `[ab]x` | `bx` | `cx` |
  | `^$` | an empty line | `a` |
  | `a*`, `^`, `$` | every line | |

- **AC-3**: With `Case::Insensitive`, letters match in any case, for text and regex, as with the option `case_insensitive` of that crate. With `Case::Sensitive` they do not.

  | Pattern | Insensitive: matches | Insensitive: does not match |
  | --- | --- | --- |
  | `error` | `ERROR`, `Error`, `error` | `eror` |
  | `straße` | `STRAẞE`, `straße` | `STRASSE` |
  | `k` | `K`, `k`, `\u{212A}` (Kelvin sign) | `c` |

- **AC-4**: No pattern matches across lines, and the line ending is not part of the text. In a file:

  | File | Pattern | Matching lines |
  | --- | --- | --- |
  | `a\nb\n` | `a\s+b`, `a[^x]+b`, `(?s)a.b`, `a\nb` | none |
  | `foo\r\nbar\nfoo\nxfoo` | `foo$` | 0, 2, 3 |
  | `a\n\nb\n\r\n` | `^$` | 1, 3 |
  | `a\r\nb\rc\n` | `\r` | 1 |
  | `a\r\nb\r\r\nc\n` | `\r$` | 1 |
  | `a\rb\nc\n` | `a.b`, `a\sb` | 0 |
  | `a\rb\nc\n` | `a$`, `^b` | none |

- **AC-5**: Bytes that are not UTF-8 are matched as bytes, not as the U+FFFD that is shown for them. In a file:

  | File | Regex | Matching lines |
  | --- | --- | --- |
  | `\xFF\na\n\xE2\x82\n` | `.` | 1 |
  | `a\xFFb\nab\n` | `a.b` | none |
  | `a\xFFb\nab\n` | `(?-u:a.b)` | 0 |
  | `a\xFFb\n\xEF\xBF\xBD\n` | `\x{FFFD}` | 1 |

- **AC-6**: A pattern that cannot be used is refused when it is made, with a message of one line, without a line break:

  | Pattern | Error | Message contains |
  | --- | --- | --- |
  | the empty string, as text or regex | `PatternError::Empty` | |
  | regex `(` | `PatternError::Invalid` | `unclosed group` |
  | regex `(?=a)` | `PatternError::Invalid` | `look-around` |
  | regex `(a)\1` | `PatternError::Invalid` | `backreferences` |
  | regex `a{1000}{1000}` | `PatternError::Invalid` | `size limit` |

  Any other text is a valid text pattern, also one of only spaces.

What a scan finds:

- **AC-7**: For any content of a file, any chunk size from 1 byte up and any pattern, the matches that `wait` returns are exactly the matching lines, in the order of the file, and `scanned()` is the line count. The naive reference: split the content into lines as in AC-7 of spec M1-1, without `from_utf8_lossy`, and ask the crate `regex` for each line.
- **AC-8**: With the default chunk size of 4 MiB this holds for a text that lies across the 4 MiB border, for `x$` on a line whose `\r\n` is split by that border, and for a file whose last line has no `\n`.
- **AC-9**: Of a line longer than `LINE_LIMIT`, only the first `LINE_LIMIT` bytes are looked at, wherever the line starts in its chunk:

  | In the line | Found |
  | --- | --- |
  | `needle` is the last 6 of the first `LINE_LIMIT` bytes | yes |
  | `needle` starts one byte later, so that its last byte is cut off | no |
  | `needle` starts after the first `LINE_LIMIT` bytes | no |
  | `x$`, and the last of the first `LINE_LIMIT` bytes is `x`, followed by `y` | yes |

  A line of exactly `LINE_LIMIT` bytes is looked at as a whole.
- **AC-10**: Lines that start more than 4 GiB into a file are found with the right line numbers.
- **AC-11**: A scan of a log without lines ends with no matches, and `scanned()` is 0.
- **AC-12**: `Scan::lines` finds the matching lines of any `LineSource`. For `SyntheticLog::new(100_000)` and the text `INFO`, they are the lines whose `line()` contains `INFO`. The limit of AC-9 holds here too.

While a scan runs:

- **AC-13**: Starting a scan returns while it runs: for a scan that takes more than minutes, `is_finished()` is `false` after `Scan::lines` returned.
- **AC-14**: A snapshot (`Scan::matches`) of a scan started with `Scan::file` or `Scan::lines` holds exactly the matching lines among the first `scanned()` lines of the log, and no line from there on. This is true at any time: while the scan runs, after it ended, was cancelled or failed.
- **AC-15**: A snapshot never changes. A later snapshot covers at least as many lines as an earlier one, and has the same match at every position the earlier one has: new matches are added only after the last one.
- **AC-16**: Matches can be read before the scan ends: a scan that takes more than minutes has 100 matches in a snapshot while `is_finished()` is `false`.
- **AC-17**: `Scan::scanned()` never goes down and is never more than the line count of the log. It is at least that of any snapshot taken before.
- **AC-18**: Several threads can take snapshots and read them while the scan runs, and each one sees what AC-14 says.
- **AC-19**: Other work goes on next to a scan that takes more than minutes: a second such scan finds matches too, a scan of a file of some MB ends with all its matches, and a file of some MB is opened and indexed to its end.

The end:

- **AC-20**: `wait` returns the complete matches. Once the scan has ended, `is_finished()` is `true`, and a snapshot taken then equals what `wait` returns.

Cancelling:

- **AC-21**: After `cancel()`, `wait` returns `ScanError::Cancelled` soon, not after the rest of the log was scanned, and `is_finished()` becomes `true`. Snapshots taken before and after still hold what AC-14 says.
- **AC-22**: `cancel()` after the scan has ended changes nothing: `wait` returns the complete matches.
- **AC-23**: Dropping `Scan` cancels too. Snapshots taken before can still be read. When they are dropped as well, the log is let go soon, not after the rest of it was scanned: the `Arc` given to `Scan::lines` has no other owner, and a file is closed once every `FileLog` of it is dropped.

Logs that cannot be read:

- **AC-24**: A scan takes the file as its `FileLog` has it: bytes appended later are never matched, and after the file is deleted, or another file is renamed over its path, the scan finds the same lines as before.
- **AC-25**: After the file is cut shorter in place, nothing panics and the scan ends soon. `wait` returns the complete matches or `ScanError::Unreadable`. In both cases AC-14 holds for the content the file had when it was opened: a line that can no longer be read is never counted in `scanned()`.
- **AC-26**: If `LineSource::line` returns `None` for a line below `line_count()`, `Scan::lines` ends with `ScanError::Unreadable`, and that line is not counted in `scanned()`.

Going on with more lines:

- **AC-27**: `Scan::file_after` takes the first `earlier.scanned()` lines from `earlier` as they are, also if they are not what the pattern matches, and scans only the lines after them. Its first snapshot already covers those lines. For the lines after them, AC-14 to AC-26 hold as for `Scan::file`.
- **AC-28**: While a file is being indexed, a scan of an early snapshot of it, carried on with `file_after` over each later snapshot up to the complete log, ends with the same matches as one scan of the complete log.
- **AC-29**: If `earlier` covers at least as many lines as the log has, the scan ends at once with the matches of `earlier` among the lines of the log, and `scanned()` is the line count of the log.

Sets of lines (`Matches`):

- **AC-30**: `Matches::new(lines, scanned)` holds the given lines below `scanned`, each one once, whatever their order. `len()` is how many they are, `contains(line)` whether a line is one of them, `nth(n)` the n-th of them in rising order and `None` from `len()` on, `rank(line)` how many of them are below `line`. This holds for lines up to `u64::MAX - 1`.
- **AC-31**: Two `Matches` are equal when they hold the same lines and cover the same number of lines.

Combining:

- **AC-32**: `combine` returns the lines that are in at least one `Include`, without the lines that are in any `Exclude`. For lines 0 to 9:

  | Include | Exclude | Result |
  | --- | --- | --- |
  | {1, 2, 3} | | {1, 2, 3} |
  | {1, 2, 3}, {3, 4} | | {1, 2, 3, 4} |
  | {1, 2, 3}, {3, 4} | {2}, {4, 9} | {1, 3} |
  | | {2}, {4, 9} | {0, 1, 3, 5, 6, 7, 8} |
  | | | {0, 1, …, 9} |

- **AC-33**: The result covers the lines that every given set covers, and never more than `lines`: its `scanned()` is the smallest `scanned()` of them and `lines`. It holds no line from there on. Without any set it holds all lines below `lines`.
- **AC-34**: For any sets, the result equals the same rule applied line by line. It works for `lines` of 2^33 without any set: `len()` is 2^33 and `nth(2^32 + 5)` is 2^32 + 5.

The result as a log:

- **AC-35**: `Filtered` is a `LineSource` of the matching lines: `line_count()` is `matches.len()`, and `line(n)`, `part(n, columns)` and `characters(n, columns)` are those of line `matches.nth(n)` of the log behind it. This holds for a generated log, and for a file with a line of 1 MB among short ones.
- **AC-36**: They are `None` from `line_count()` on, and for a match that the log behind it does not have.

## Test plan

All tests are in `crates/skylog-core/tests/`, in new files, also the ones of the level "unit", which call one function and need no file. The others write real files into temporary folders. The tests of today stay as they are and pass.

**The endless log.** Tests that need a scan to be still running use `Scan::lines` on `SyntheticLog::new(u64::MAX)`. It takes no disk and never ends: each test cancels or drops its scan. With the text `INFO`, about 3 of 8 lines match. Compare snapshots with `line()` of the first lines they cover, not with all of them. No file gives this: a scan covers only indexed lines, and a file large enough to scan for minutes would take as long to index.

**Waiting.** "Soon" and "before" are checked by polling with a guard of 60 seconds, as in spec M1-2. That is a guard, not a speed limit. Never assert that the scan of a file is still running: it may be done at any time.

**The reference.** For regex patterns, and for text without case, it uses the crate `regex` itself: `regex::bytes::RegexBuilder` with `case_insensitive`, and `regex::escape` for text. For text with case it searches the bytes without that crate. The tables of AC-1 to AC-5 are written out as plain tests, so that they do not depend on it.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | unit, `Pattern::is_match` | Every row, with both cases |
| AC-2 | unit, `Pattern::is_match` | Every row |
| AC-3 | unit, `Pattern::is_match` | Every row, as text and as regex, and the same with `Case::Sensitive` |
| AC-4 | integration | Every row, through `Scan::file`. Small chunk size and the default |
| AC-5 | integration | Every row, through `Scan::file` |
| AC-6 | unit | Every row. `Display` of the error has no `\n` |
| AC-7 | integration, proptest | Content as for AC-7 of spec M1-1. Patterns over the same few characters, so that matches are common: short texts, and regexes such as `a.`, `^a`, `b$`, `ab?`, `[ab]+c`, `a.*b`, `\s`, `\r`, `^$`, `\Aa`, `b\z`, in both cases. Chunk sizes from 1 byte to larger than the file. Files of more than 300 lines |
| AC-8 | integration | Plain tests against the same reference |
| AC-9 | integration | Every row. The long line at the start of the file, and after short lines so that it starts in the middle of a chunk. Sparse files keep them small on disk |
| AC-10 | integration | The sparse file of AC-9 of spec M1-1: a short line, a gap of 5 GiB, then `\n` and 300 short lines. A text that only some of the 300 lines have |
| AC-11 | integration | An empty file, and `SyntheticLog::new(0)` |
| AC-12 | integration | Also a `LineSource` of the test with one line of 5 MB, for the limit |
| AC-13 | integration | Endless log |
| AC-14 | integration | Endless log, while it runs and after a cancel. A file of some MB with a small chunk size: snapshots in a loop until the end, each against the reference |
| AC-15 | integration | Endless log, and the file of AC-14 |
| AC-16 | integration | Endless log, text `INFO` |
| AC-17 | integration | Endless log, and the file of AC-14 to its end |
| AC-18 | integration | At least 8 threads, endless log |
| AC-19 | integration | Endless log for both long scans. The file is larger than 64 MiB only if it is sparse |
| AC-20 | integration | Poll `is_finished()`, take the snapshot, then `wait` |
| AC-21 | integration | Endless log: cancel right after the start, and after 100 matches were found |
| AC-22 | integration | A small file |
| AC-23 | integration | Endless log: keep a clone of the `Arc` and poll `Arc::strong_count`. A file: no entry of `/dev/fd` has its inode any more, as for AC-15 of spec M1-2 |
| AC-24 | integration | All three cases. Change the file after it was opened and before the scan starts |
| AC-25 | integration | Open the file to its end, cut it in the middle of a line, then scan. Small chunk size, and the default with a file of some MB. Accept both outcomes |
| AC-26 | integration | A `LineSource` of the test: 100 lines, `None` for line 50 |
| AC-27 | integration | `earlier` made with `Matches::new` from lines that do not match, covering half of the file |
| AC-28 | integration | A sparse file with a gap of 5 GiB and lines after it, opened in the background. Start with the first snapshot that has lines. However many snapshots there are, the end must equal the reference |
| AC-29 | integration | `earlier` covers exactly the log, and more than it, with a match past its end |
| AC-30 | unit | Against a sorted list. Empty, one line, lines in falling order, duplicates, lines at and past `scanned`, `u64::MAX - 1`, and lines on both sides of 2^32 |
| AC-31 | unit | Same lines with another `scanned` are not equal |
| AC-32 | unit | Every row |
| AC-33 | unit | Sets that cover 4, 7 and 10 lines, as includes and as excludes. `lines` smaller than every set |
| AC-34 | unit, proptest | Up to 4 includes and 4 excludes over some hundred lines, with different `scanned()` |
| AC-35 | integration | `SyntheticLog`, and a file. For the file, compare `part` and `characters` of the long line with those of the `FileLog` itself |
| AC-36 | unit | A match past the end of the log behind it |

A failure found by proptest becomes a plain test. No test writes more than 20 MB to disk. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree. It is new, in a module `filter` of `skylog-core`:

```rust
/// Bytes of a line that a scan looks at.
pub const LINE_LIMIT: usize = 4 * 1024 * 1024;

pub enum Case { Sensitive, Insensitive }          // Clone + Copy + Debug + PartialEq + Eq

/// What to look for in a line.
pub struct Pattern { /* private */ }              // Clone + Debug + Send + Sync

impl Pattern {
    pub fn text(text: &str, case: Case) -> Result<Self, PatternError>;
    pub fn regex(pattern: &str, case: Case) -> Result<Self, PatternError>;
    /// Whether it matches these bytes, all of them.
    pub fn is_match(&self, text: &[u8]) -> bool;
}

pub enum PatternError {                           // Clone + Debug + PartialEq + Eq + Display + Error
    Empty,
    /// With the reason, in one line.
    Invalid(String),
}

/// A scan that runs in the background. Dropping it cancels the work.
pub struct Scan { /* private */ }                 // Debug + Send + Sync

impl Scan {
    /// Scans the lines of a file, as bytes.
    pub fn file(log: &FileLog, pattern: &Pattern) -> Self;
    /// Like `file`, but takes the lines that `earlier` covers from it.
    pub fn file_after(log: &FileLog, pattern: &Pattern, earlier: &Matches) -> Self;
    /// Scans the lines of any log, through `LineSource::line`.
    pub fn lines(source: Arc<dyn LineSource + Send + Sync>, pattern: &Pattern) -> Self;

    /// The matches found so far.
    pub fn matches(&self) -> Matches;
    /// How many lines from the start of the log are scanned.
    pub fn scanned(&self) -> u64;
    /// Whether the scan has ended: complete, cancelled or failed.
    pub fn is_finished(&self) -> bool;
    /// Stops the work. Does not wait until it has stopped.
    pub fn cancel(&self);
    /// Waits until the scan has ended.
    pub fn wait(self) -> Result<Matches, ScanError>;
}

pub enum ScanError {                              // Debug + Display + Error
    Cancelled,
    /// A line could no longer be read.
    Unreadable,
}

/// Lines of a log, among the first `scanned()` of them. It never changes.
pub struct Matches { /* private */ }              // Clone + Debug + PartialEq + Eq + Send + Sync

impl Matches {
    pub fn new(lines: impl IntoIterator<Item = u64>, scanned: u64) -> Self;
    pub fn scanned(&self) -> u64;
    pub fn len(&self) -> u64;
    pub fn is_empty(&self) -> bool;
    pub fn contains(&self, line: u64) -> bool;
    pub fn nth(&self, n: u64) -> Option<u64>;
    pub fn rank(&self, line: u64) -> u64;
}

pub enum Role { Include, Exclude }                // Clone + Copy + Debug + PartialEq + Eq

/// `lines` is the line count of the log.
pub fn combine(sets: &[(Role, &Matches)], lines: u64) -> Matches;

/// The matching lines of a log, as a log.
pub struct Filtered<S> { /* private */ }

impl<S: LineSource> Filtered<S> {
    pub fn new(source: S, matches: Matches) -> Self;
    pub fn matches(&self) -> &Matches;
}

impl<S: LineSource> LineSource for Filtered<S> { /* ... */ }
```

And in the module `file`: `FileLog` becomes `Clone`. A clone is the same snapshot and shares the file, the index and the cache.

- Everything else public in `skylog-core` stays as it is.
- A scan of a file reads it in pieces of the chunk size the log was opened with, so that tests with small chunks hit every border.
- `Scan::file_after` trusts the caller that `earlier` comes from the same file and the same pattern.
- A chip that is switched off is not given to `combine`.
- `combine` without any set takes memory for each 65,536 lines, not for each line. `roaring` 0.11 has run containers for that. It is not meant for a log of `u64::MAX` lines: without chips, the app will show the log itself.

Tried with a throwaway program on the 8 GB file of the benches (M4 Max, 16 threads, cached, release build). It found the lines of each chunk, counted line numbers and filled a `roaring` bitmap. Lines across chunk borders and merging in order were left out:

| Pattern | Matching lines | `regex`, line by line | `grep-regex` 0.1.15, whole chunk |
| --- | --- | --- | --- |
| A text that one line has | 1 | 0.10 s | 0.09 s |
| `INFO` | 24.0M | 0.37 s | 0.37 s |
| `info`, any case | 24.0M | 0.42 s | 0.46 s |
| `took 4\d{3}ms` | 12.8M | 0.25 s | 0.22 s |
| `worker-0\d.*user=7` | 1.1M | 0.27 s | 0.21 s |
| `^\d+\.\d+ ERROR` | 8.0M | 0.19 s | 0.13 s |
| `.`, every line | 64M | 1.20 s | 1.12 s |
| Only counting `\n` | | 0.09 s | |

- These times need a matcher of its own for each thread: a clone. One matcher shared by 16 threads took 1.4 to 2.2 s line by line, for every pattern, because the threads wait for its cache.
- So matching line by line is fast enough, and it is exact. `grep-regex` over whole chunks is not: `\A` and `\z` are the ends of the chunk, a `\r` or `\n` in the pattern is refused, with `crlf` a `\r` inside a line acts as a line end, and without it `foo$` misses a line that ends with `\r\n`. Whichever way is built, the criteria decide.

Checked in review and not by tests:

- The UI thread will start scans, call `matches`, `scanned`, `is_finished` and `cancel`, and drop `Scan`. None of them waits for the disk or for the work to stop.
- Taking a snapshot costs little, also with millions of matches, because the app takes one per frame while a scan runs. The bench says how much.
- Matches are kept compressed (`roaring`). Say in the final answer how many bytes the 24M matches of `INFO` take.
- The memory of a scan does not grow with the file, apart from its matches: per thread, a chunk and one line of at most `LINE_LIMIT`.
- Chunks are scanned on the `rayon` pool, each as a job of its own, about in file order, so that matches grow steadily from the start and other scans and indexing get their share. After a cancel, each thread finishes at most the chunk it is reading. No thread spins while it waits. No `mmap`, no `unsafe`.
- A scan of a file does not go through the block cache of the log: the lines on screen stay cached.
- `combine` reads no file and scans nothing.
- `Filtered` reads a part of a long line of a file as the `FileLog` does, without reading the whole line.

The benches, checked by hand. They are new, in `crates/skylog-core/benches/filter.rs`, on the 8 GB file of the bench `file`:

| Bench | Limit |
| --- | --- |
| New scan to its end: a text that one line in the middle of the file has | 1 s |
| The same: `INFO`, 24M matching lines | 1 s |
| The same: `info`, any case | 1 s |
| The same: the regex `worker-0\d.*user=7` | 1 s |
| New scan of `INFO` until a snapshot has 100 matches, then read those 100 lines through `Filtered` | 100 ms |
| `combine` of three complete results: `INFO` and the regex as includes, `took 4\d{3}ms` as exclude | 50 ms |
| `combine` of `INFO` as the only exclude | 50 ms |
| A snapshot of the complete scan of `INFO` | |
| 100 lines from a random place of `Filtered` with the matches of `INFO` | |
| The same 100 lines again | |

Before changing any code, run `cargo bench -p skylog-core -- --save-baseline before-m3-1`. When the code is finished, run it with `-- --baseline-lenient before-m3-1`: no bench of `file` may get more than 20 % slower. Give the results of the new benches in the final answer. If one misses its limit, find out why, and say so if it stays.

Also by hand: the most memory the bench process takes while it scans for `INFO` (`/usr/bin/time -l` on the bench binary, with a filter for that bench). Give the number.

Then update the docs:

- PLAN.md, "Evidence": the results. "Architecture": how lines are matched, if it is not `grep-regex` over whole chunks, and that results come in file order. "Limits in v0.1": a filter looks at the first 4 MiB of a line. "Risks": common-word filters are measured.
- AGENTS.md, "Speed": what the bench `filter` measures.

Dependencies allowed:

- `roaring` and `regex` for `skylog-core`. `regex` 1.13 is already in `Cargo.lock` through gpui, `roaring` is new.
- `grep-regex` and `grep-matcher` for `skylog-core`, only if whole chunks are scanned with them.
- The tests use `regex`, so it is a dependency of `skylog-core` in any case. Until the coder adds it, the new tests do not compile. That is expected.
- The coder adds them to the `Cargo.toml` files, with the bench `filter`, and updates `Cargo.lock`, because the gates run with `--locked`. Nothing else.

## Open questions

None.
