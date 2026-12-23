---
id: M4-1
title: Search forward and back in skylog-core, and its benches
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/4
---

## Problem

Chips narrow a log to the lines that match, but nobody can jump from one place of a text to the next while the lines around it stay visible. `skylog-core` can tell which lines match in the whole log, and where a pattern matches in the columns on screen. It cannot find the next or the previous match from a place in the log.

## Goal

`skylog-core` finds the first match of a pattern after or before a place in a log: in the background, over the ends of the log, among all lines or only those that pass the chips, with progress and cancel. It stops at the first match.

This is spec 1 of 2 for milestone M4.

## Non-goals

- Any change to the app (`crates/skylog`). The find bar, its keys, searching while typing, selecting and scrolling to a hit, the highlight of visible hits and the notice that a search went over an end are spec 2.
- Counting hits, and a list of all hits.
- Going on with a search when more lines were indexed: a search covers the lines its log has when it starts.
- Hits after the first 4 MiB of a line, and hits over more than one line.
- Lookaround and backreferences: issue #18. Whole words, smart case, and any other option of a pattern.
- What `Pattern`, `Scan`, `Matches`, `Filtered` and `LineSource` do today.

## Acceptance criteria

Lines and columns count from 0. `4:5` is the `TextPosition` with line 4 and column 5, and `4:5..10` is a hit in line 4 with the columns 5 to 9. The interface is in the notes. The **text** of a line, and `LINE_LIMIT`, are as in spec M3-1.

The **hits** of a line are the matches that `Pattern::find` gives for the first `LINE_LIMIT` bytes of its text, each with the columns of every character that has at least one byte in it, as in AC-2 and AC-3 of spec M3-5. A match without columns is no hit. Matches that touch are hits of their own. Matches that have a column in common are one hit. The hits of a log are those of all its lines, in the order of lines and then of columns.

The examples use this file:

| Line | Text |
| --- | --- |
| 0 | `INFO start` |
| 1 | `ERROR disk a.b` |
| 2 | `DEBUG axb` |
| 3 | `WARN slow ERROR` |
| 4 | `INFO error disk` |
| 5 | `DEBUG idle` |

The text `error` in any case has the hits `1:0..5`, `3:10..15` and `4:5..10`. The text `slow` has only `3:5..9`.

Which hit is found:

- **AC-1**: `Direction::Forward` finds the first hit that starts at or after `from`. If there is none, it goes on from the start of the log and finds the first hit there, with `wrapped` set:

  | Text | `from` | Hit | `wrapped` |
  | --- | --- | --- | --- |
  | `error` | `0:0`, `1:0` | `1:0..5` | no |
  | `error` | `1:1`, `1:5`, `2:0` | `3:10..15` | no |
  | `error` | `4:5` | `4:5..10` | no |
  | `error` | `4:6`, `4:10`, `5:0` | `1:0..5` | yes |

- **AC-2**: `Direction::Backward` finds the last hit that ends at or before `from`. If there is none, it goes on from the end of the log and finds the last hit there, with `wrapped` set:

  | Text | `from` | Hit | `wrapped` |
  | --- | --- | --- | --- |
  | `error` | `5:0`, `4:10` | `4:5..10` | no |
  | `error` | `4:9`, `4:5`, `3:15` | `3:10..15` | no |
  | `error` | `3:12`, `1:5` | `1:0..5` | no |
  | `error` | `1:4`, `0:0` | `4:5..10` | yes |

- **AC-3**: The only hit of a log is found from every place, in both directions. `slow` is `wrapped` forward from `3:6` and `3:9`, and backward from `3:8` and `3:5`. It is not `wrapped` forward from `3:5`, nor backward from `3:9`.
- **AC-4**: A column past the end of its line stands for the end of the line, and a line at or past the line count for the end of the log. For `error`: forward from `3:u64::MAX` is `4:5..10`, and backward `3:10..15`. From `6:0` and from `u64::MAX:u64::MAX`, forward is `1:0..5` with `wrapped`, and backward is `4:5..10` without.
- **AC-5**: If the log has no hit, the search ends with `None`. This holds for a log without lines, for a file that is empty, and for patterns that match only empty places, such as `^$` and `z*` in the file above.
- **AC-6**: Several hits in one line are found one by one. In the line `aaaaa`, `aa` has the hits `0..2` and `2..4`: forward from `0:0` is `0..2`, from `0:1` and `0:2` is `2..4`, and backward from `0:4` is `2..4`, from `0:3` and `0:2` is `0..2`.
- **AC-7**: Going forward, each time from the end of the hit before, visits every hit of the log once and in order, and then the first one again with `wrapped`. Going backward, each time from the start of the hit before, visits them in the opposite order.
- **AC-8**: For any content of a file, any chunk size from 1 byte up, any pattern, any `from` and both directions, the result equals that of a naive search: all hits of the file, listed line by line, and the rules of AC-1 and AC-2 applied to the list.

Columns and long lines:

- **AC-9**: The columns of a hit are those on screen. In `a\tb` the text `b` is at `8..9` and the tab at `1..8`. In `日本x` the text `本` is at `2..4` and `x` at `4..5`. In a file with the line `\xFFb`, the text `b` is at `1..2` and the regex `(?-u)\xFF` at `0..1`. A match of only U+200B is no hit. In `日`, the regex `(?-u)[\x80-\xBF]`, which matches two bytes one by one, has one hit, `0..2`.
- **AC-10**: The hits of a long line are exact, also far from its start: in a line of 3,000,000 columns with `needle` at column 10, 1,500,000 and 2,999,994, all three are found from any place, in both directions. The regex `^\d+` in a line of 100,000 digits has the one hit `0..100000`.
- **AC-11**: Of a line longer than `LINE_LIMIT`, only the first `LINE_LIMIT` bytes are looked at. `needle` as the last 6 of them is found. One byte later it is not. `x$` is found when the last of them is an `x`, also when a `y` follows.
- **AC-12**: Lines that start more than 4 GiB into a file are found with the right line numbers, from a place before and from a place after the 4 GiB, in both directions, also over an end of the log.

Any log:

- **AC-13**: `Search::lines` finds in any `LineSource` what `Search::file` finds in a file with the same lines. For `SyntheticLog::new(100_000)` and the text `ERROR`, the results are those of the naive search on `line()`.

Only some lines:

- **AC-14**: With `among`, only hits in the lines of that set count. Lines keep their number in the whole log, for `from` and for the hit, and `from` may be in a line that is not in the set. For `error` in the file above:

  | `among` | `from` | Direction | Hit | `wrapped` |
  | --- | --- | --- | --- | --- |
  | {0, 3, 5} of 6 lines | `0:0` | forward | `3:10..15` | no |
  | {0, 3, 5} of 6 lines | `4:0` | forward | `3:10..15` | yes |
  | {1, 4} of 6 lines | `2:3` | forward | `4:5..10` | no |
  | {1, 4} of 6 lines | `4:0` | backward | `1:0..5` | no |
  | {1} of the first 4 lines | `2:0` | forward | `1:0..5` | yes |
  | {0, 2} of 6 lines | any | both | `None` | |
  | the empty set | any | both | `None` | |

  AC-8 holds with any set, for the hits of the lines in it. Lines of the set that the log does not have change nothing.
- **AC-15**: `Search::lines` never asks the source for a line that is not in `among`. So on the endless log, a search for a text that no line has, among 100 lines spread over all of it, ends with `None`.

In the background:

- **AC-16**: Starting a search returns while it runs: on the endless log and for a text that no line has, `is_finished()` is `false` and `result()` is `None` after `Search::lines` returned.
- **AC-17**: A search ends at its first hit: on the endless log, a search for `INFO` ends with a hit from `0:0` forward, from the middle in both directions, from `0:0` backward with a hit near line `u64::MAX - 1` and `wrapped`, and each is the hit that the naive search of the lines near it finds.
- **AC-18**: Once the search has ended, `is_finished()` is `true`, `result()` is `Some`, stays the same however often it is asked, and equals what `wait` returns.
- **AC-19**: `searched()` never goes down and is never more than the line count of the log. After a search that ended with `None`, it is the line count, also with `among`. On the endless log and for a text that no line has, it grows while the search runs.
- **AC-20**: Other work goes on next to a search that never ends: a second search ends with its hit, a scan of a file of some MB ends with all its matches, and a file of some MB is opened and indexed to its end.

Cancelling:

- **AC-21**: After `cancel()` on a search that would never end, `wait` returns `ScanError::Cancelled` soon, and `is_finished()` becomes `true`.
- **AC-22**: `cancel()` after the search has ended changes nothing.
- **AC-23**: Dropping `Search` cancels too, and the log is let go soon: the `Arc` given to `Search::lines` has no other owner, and a file is closed once every `FileLog` of it is dropped.

Logs that cannot be read:

- **AC-24**: A search takes the file as its `FileLog` has it: bytes appended later are never found, and after the file is deleted, or another file is renamed over its path, the search finds the same as before.
- **AC-25**: If a line that comes before the first hit, in the direction of the search, can no longer be read, the search ends with `ScanError::Unreadable`. A line that comes after the hit changes nothing. For a source of 100 lines with `None` for line 50, and hits only in lines 40 and 60:

  | `from` | Direction | Result |
  | --- | --- | --- |
  | `30:0` | forward | line 40 |
  | `45:0` | forward | `Unreadable` |
  | `61:0` | forward | line 40, `wrapped` |
  | `70:0` | backward | line 60 |
  | `55:0` | backward | `Unreadable` |
  | `39:0` | backward | line 60, `wrapped` |
  | `45:0`, `among` every line but 50 | forward | line 60 |

- **AC-26**: After a file is cut shorter in place, nothing panics and the search ends soon: with `ScanError::Unreadable`, or with what it would have found before the cut.

## Test plan

All tests are in `crates/skylog-core/tests/`, in new files whose names start with `search_`. The tests of today stay as they are and pass.

- **The endless log** is `SyntheticLog::new(u64::MAX)`, as in spec M3-1. Its last line has the number `u64::MAX - 1`. Each test on it cancels or drops a search that does not end. A text that no line has: `no such text`.
- **Waiting**: "soon" is checked by polling with a guard of 60 seconds, as in `filter_background.rs`. Never assert that the search of a file is still running.
- **The naive search** splits the file into lines as the tests of spec M3-1 do, takes the matches from the crate `regex` with `find_iter` (`regex::escape` for a text), leaves out the empty ones, and turns bytes into columns by a loop over the characters of the line with `columns::width` and tab stops of 8. It does not call `Search`, `LineSource::matched` or `Pattern::find`.
- `from` in property tests: any line up to two past the last, any column up to two past the end of the line, and `u64::MAX`.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | Every row, through `Search::file` and `Search::lines`. Small chunk size and the default |
| AC-2 | integration | The same |
| AC-3 | integration | Every place named, then every column of every line in both directions |
| AC-4 | integration | Every place named |
| AC-5 | integration | A text that no line has, both directions. An empty file, `SyntheticLog::new(0)` |
| AC-6 | integration | Every place named. Also in any case, and as a regex |
| AC-7 | integration | The file above, and a file of 1,000 lines with none to three hits per line |
| AC-8 | integration, proptest | Content, patterns and chunk sizes as for AC-7 of spec M3-1, with tabs and characters that are two columns wide. Files of more than 300 lines |
| AC-9 | integration | Every example, both directions |
| AC-10 | integration | Small chunk size and the default. `from` between the hits, on their edges and inside them |
| AC-11 | integration | Every case. The long line first in the file, and after short lines |
| AC-12 | integration | The sparse file of AC-10 of spec M3-1, with a hit in the first line and hits in some of the 300 |
| AC-13 | integration | At least 100 places, both directions |
| AC-14 | integration, proptest | Every row, through both constructors. The proptest of AC-8 with a random set, which may cover fewer lines than the log and hold lines past its end |
| AC-15 | integration | A source of the test that panics or notes it when asked for another line, and the endless log |
| AC-16 | integration | Endless log |
| AC-17 | integration | Endless log. Compare with `line()` of the lines between `from` and the hit |
| AC-18 | integration | With a hit, with `None`, cancelled and `Unreadable` |
| AC-19 | integration | Endless log, and a file of some MB with a small chunk size, from its middle in both directions |
| AC-20 | integration | Endless log for the search that never ends |
| AC-21 | integration | Endless log: right after the start, and once `searched()` is above 0. Both directions |
| AC-22 | integration | A small file, with a hit and with `None` |
| AC-23 | integration | As for AC-23 of spec M3-1 |
| AC-24 | integration | All three cases. Change the file after it was opened and before the search starts |
| AC-25 | integration | Every row |
| AC-26 | integration | Cut in the middle of a line, and to 0 bytes. Small chunk size and the default. From before and after the cut, both directions. Accept both outcomes |

A failure found by proptest becomes a plain test. No test writes more than 20 MB to disk. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree. It is new, in a module `search` of `skylog-core`:

```rust
pub enum Direction { Forward, Backward }          // Clone + Copy + Debug + PartialEq + Eq

/// A place where a pattern matches.
pub struct Hit {                                  // Clone + Debug + PartialEq + Eq
    /// Its number in the whole log.
    pub line: u64,
    pub columns: Range<u64>,
    /// Whether the search went over an end of the log to get there.
    pub wrapped: bool,
}

/// A search that runs in the background. Dropping it cancels the work.
pub struct Search { /* private */ }               // Debug + Send + Sync

impl Search {
    /// Searches the lines of a file, as bytes. With `among`, only those.
    pub fn file(
        log: &FileLog,
        pattern: &Pattern,
        from: TextPosition,
        direction: Direction,
        among: Option<&Matches>,
    ) -> Self;
    /// Searches the lines of any log, through `LineSource::line`.
    pub fn lines(
        source: Arc<dyn LineSource + Send + Sync>,
        pattern: &Pattern,
        from: TextPosition,
        direction: Direction,
        among: Option<&Matches>,
    ) -> Self;

    /// What the search found, once it has ended.
    pub fn result(&self) -> Option<Result<Option<Hit>, ScanError>>;
    /// How many lines are known to have no hit, for showing progress.
    /// Lines that are not in `among` count once they are passed.
    pub fn searched(&self) -> u64;
    /// Whether the search has ended: with a result, cancelled or failed.
    pub fn is_finished(&self) -> bool;
    /// Stops the work. Does not wait until it has stopped.
    pub fn cancel(&self);
    /// Waits until the search has ended.
    pub fn wait(self) -> Result<Option<Hit>, ScanError>;
}
```

- `TextPosition` is the one of the module `selection`, `Matches` and `ScanError` those of `filter`.
- Everything public in `skylog-core` stays as it is. Private code of `filter` may move or be shared, if what it does stays the same.
- A line can match a filter and have no hit: `^$` matches an empty line, and there is nothing in it to show.
- The highlight on screen (`LineSource::matched`) looks only at the near part of a line, and may differ from the hits of a very long line. That is accepted.
- `Search::file` reads the file in pieces that follow the chunk size the log was opened with, so that tests with small chunks hit every border.

Checked in review and not by tests:

- The UI thread will start searches, call `result`, `searched`, `is_finished` and `cancel`, and drop `Search`. None of them waits for the disk or for the work to stop. Finding where the line of `from` starts is part of the work in the background.
- A hit near `from` costs little: the first piece looked at is small, far below 4 MiB, and pieces grow while nothing is found. The search does not start a full set of chunks for a hit that is a few lines away.
- A search for something far away uses all threads of the `rayon` pool, each piece as a job of its own with a matcher of its own, about in the order of the search. After a hit, a cancel or a failed read, pieces not started yet are skipped.
- The memory of a search does not grow with the file: per thread, a piece and one line of at most `LINE_LIMIT`. With `among`, the set is shared and not copied into a list of lines.
- A search does not go through the block cache of the log: the lines on screen stay cached.
- No thread spins while it waits. No `mmap`, no `unsafe`.
- The docs of `Search::wait` say, as those of `Scan::wait`, that it must not be called on a `rayon` worker when no other worker is free.

The benches, checked by hand. They are new, in `crates/skylog-core/benches/search.rs`, on the 8 GB file of the bench `filter`, cached:

| Bench | Limit |
| --- | --- |
| The next `INFO` from a random place, forward | 8 ms |
| The same, backward | 8 ms |
| A text that no line has, from the middle, forward | 1 s |
| The same, backward | 1 s |
| The regex `worker-0\d.*user=x`, which no line has, from the middle, forward | 1 s |
| A text that no line has, among the 24M lines of `INFO`, from the middle, forward | 1 s |
| The same, among one line in the middle of the file | 1 s |

Before changing any code, run `cargo bench -p skylog-core --bench file -- --save-baseline before-m4-1`, and the same with `--bench filter`. When the code is finished, run both with `--baseline before-m4-1`: no bench may get more than 20 % slower. Give the results of the new benches in the final answer. If one misses its limit, find out why, and say so if it stays.

Then update the docs:

- PLAN.md, "Evidence": the results. "Architecture", under Find: that a search goes over the ends of the log, and that it can be kept to the lines of a set. The row of M4: that the search in core is done with this spec.
- AGENTS.md, "Speed": what the bench `search` measures.

No new dependency, in any crate. The coder adds the bench `search` to `crates/skylog-core/Cargo.toml`. Nothing else changes there.

## Open questions

None.
