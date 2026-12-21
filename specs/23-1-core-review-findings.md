---
id: 23-1
title: Fix the minor review findings in skylog-core
status: approved      # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/23
---

## Problem

The reviews of M1-1 to M3-5 left minor findings in `skylog-core`, collected in issue #23. `open` and `Indexing::wait` never return when they are called on a rayon worker and no other worker is free. A row of the log reads its line once per chip that is on. A scan adds each match to its bitmap in a way that gets slow where many lines match. The rest is missing tests, docs that say too little, and benches that do not exist.

## Goal

The findings of #23 that are in `skylog-core` are fixed, tested or documented, each as the table under Constraints and notes says.

This is spec 1 of 2 for issue #23. Spec 23-2 has the findings in the app.

## Non-goals

- The findings in the app: spec 23-2.
- What can only be measured or looked at by hand, findings 21, 22, 30 to 33 and 37 of #23: benches against baselines, screenshots, frame times, memory, and why the scans of `INFO` got slower. They stay open in #23.
- A cache that stays within 64 MiB for every chunk size (finding 4), and opening with `O_NONBLOCK` (finding 5): both are documented as they are, not changed.
- `Scan::wait` on a rayon worker: documented, not changed.
- Making `combine` faster on a scan that is not complete (finding 10): this spec adds the bench, and no more.

## Acceptance criteria

A **pool** is a `rayon::ThreadPool`. The **global pool** is the one `rayon::spawn` uses outside any pool. The **default source** is a `LineSource` of a test that has only `line_count` and `line`, and counts the calls of `line`.

Opening on a rayon worker (finding 1):

- **AC-1**: `FileLog::open` returns when it is called on the only thread of a pool: `pool.install(|| FileLog::open_with_chunk_size(path, chunk))` in a pool of 1 thread, for a file of 1 MiB and chunks of 1 KiB, gives a log with the same `line_count()` and the same text in every line as `open` gives outside a pool.
- **AC-2**: In a pool of 2 threads, 8 such files opened in one `par_iter` are all opened, each as AC-1 says.
- **AC-3**: `Indexing::wait` returns when it is called on the only thread of the global pool, with the log AC-1 describes. So does `FileLog::open` there.

One call for all patterns (finding 35):

- **AC-4**: `LineSource::matched_each(index, patterns, columns)` gives, for each pattern of `patterns` and in their order, what `matched(index, pattern, columns)` gives. It gives `None` when `matched` gives `None`: past the last line, and for a line that can no longer be read. With no patterns and a line that can be read, it gives an empty list. What it gives with no patterns for a line that can no longer be read is not specified.
- **AC-5**: AC-4 holds for a `FileLog`, a `SyntheticLog`, the default source and a `Filtered`: for lines of up to 16 KB, for longer ones, and for a line longer than `LINE_LIMIT`.
- **AC-6**: The default of `matched_each` reads the line once: with eight patterns, the default source counts one call of `line`. A `Filtered` over the default source counts one call too.
- **AC-7**: A `LogView` on the default source draws a frame with eight highlights with no more calls of `line` than the same frame with one highlight.

Tests for what has none (findings 11 and 19). These hold today:

- **AC-8**: A text in any case is a valid pattern however long it is: `Pattern::text(text, Case::Insensitive)` is `Ok` for a text so long that `Pattern::regex(&regex::escape(text), Case::Insensitive)` is refused for its size. It matches a line that holds the text in another case.
- **AC-9**: `combine_after(sets, lines, earlier)` equals `combine(sets, lines)`, whenever `earlier` is what `combine` or `combine_after` gave for the same sets when they covered fewer lines, or for a smaller `lines`. Equal means `==`, and the same `len()`, `scanned()`, and `nth`, `rank` and `contains` for every line.
- **AC-10**: AC-9 also holds when `lines` or a set covers fewer lines than `earlier` does.
- **AC-11**: For a source without its own `number` and `number_count`, `number(index)` is `index`, also past the last line, and `number_count()` is `line_count()`.

## Test plan

Unit tests are new files in `crates/skylog-core/tests/`. AC-7 is headless, in a new module of the one binary `crates/skylog/tests/suite`. Existing tests stay as they are.

How to see things:

- **A call that never returns**: run it on a thread of its own and wait for its answer with `recv_timeout(GUARD)`, as `tests/indexing.rs` does with its `GUARD` of 60 seconds. That is a guard against a hang, not a timing limit.
- **The global pool** is one per process. The tests of AC-3 are a file of their own, which sets the global pool to 1 thread with `ThreadPoolBuilder::build_global` before anything else uses it. Every test in that file must be right with that pool.
- **Sets with several parts**: `Matches::new` gives one part. A result of `combine_after` has one part more than its `earlier`, and a snapshot of a running scan has many.
- AC-8 to AC-11 pass before any code changes. The reviewer checks that each would fail without the code it names in #23.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | unit | Lines of several lengths. Also `open_in_background` then `wait` in that pool, which works today |
| AC-2 | unit | `par_iter` over the 8 paths, `collect` into a `Vec` |
| AC-3 | unit | From a job of `rayon::spawn`. `wait` after `open_in_background_with_chunk_size`, and `open_with_chunk_size` |
| AC-4 | unit | The file of AC-2 of spec M3-5, three patterns that match in different columns, one that matches nothing. Index `line_count()`. A file cut to 0 bytes. No patterns |
| AC-5 | unit | Each kind of source on the same lines. A line of 100,000 columns from `0..400` and from `50000..50400`. A `FileLog` with a line of 4 MB and 1,000 bytes, as for AC-5 of spec M3-5 |
| AC-6 | unit | Eight different patterns, a text and a regex among them |
| AC-7 | headless | A `LogView` on a source of the test, as in `log_view.rs`, with `set_highlights`. Count the calls of one frame with one highlight, then with eight, at the same place |
| AC-8 | unit | Find the length by doubling until the regex is refused. Both `is_match` and `find` |
| AC-9 | unit, proptest | Up to four sets of each role over 10,000 lines, taken in up to five steps of growing `scanned`. Sets that are results of `combine_after` themselves. A snapshot of a running `Scan::lines` as a set |
| AC-10 | unit | `lines` below `earlier.scanned()`. A set that covers fewer lines than `earlier` |
| AC-11 | unit | Indexes 0, 5 and `u64::MAX` |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// skylog-core: source.rs
pub trait LineSource {
    /// For each of `patterns`, in their order, what `matched` gives for it.
    /// The default takes the line from `line`, once.
    fn matched_each(&self, index: u64, patterns: &[&Pattern], columns: Range<u64>)
        -> Option<Vec<Vec<Range<u64>>>>;
}
```

What each finding of #23 gets here:

| Finding | In this spec |
| --- | --- |
| 1 | Fixed: AC-1 to AC-3 |
| 2, 3, 4, 5 | Checked in review, see below |
| 9 | Done in M3-2: nothing to do |
| 10 | The benches below |
| 11 | AC-8 |
| 19 | AC-9 to AC-11. `offsets_in` is private: it is tested through `combine_after` with sets of several parts |
| 20 | Checked in review, and the bench below |
| 35 | AC-4 to AC-7 |
| 36 | Checked in review |

Checked in review and not by tests:

- Finding 1: off a rayon worker, `open` and `wait` wait as today, without spinning. On a worker, the caller helps with the jobs of its pool while it waits. `Scan::wait` is not changed: its docs say that it must not be called on a rayon worker when no other worker is free.
- Finding 2: `progress().indexed` is never more than `progress().total`, also when the file got a byte order mark between the two reads of `Shared::open`.
- Finding 3: the docs of `open` and `open_with_chunk_size` say what the log is when the file is cut shorter while it is indexed: it may count lines past the new end, and those read as `None`. The comment `it ends here now` in `indexing.rs` is right also when the cut lies before the chunk.
- Finding 4: the docs of `open_with_chunk_size` and `open_in_background_with_chunk_size`, and of `CACHE_BYTES`, say that the limit of 64 MiB holds for the default chunk size: one block is kept whatever its size, and for very small chunks only the data is counted.
- Finding 5: the comment in `Shared::open` says that a path replaced by a named pipe between the check and the opening makes the call wait for a writer, and that this is accepted.
- Finding 20: neither kind of scan adds its matches to a `RoaringTreemap` one by one with `try_push` or `push`. In roaring 0.11 that looks for the largest value of a bitmap container at every call. The scan of a file has the same call as the scan of other logs, and both change. Matches are collected as `matches.rs` does since M3-2. How is up to the coder.
- Finding 35: a `FileLog` reads a line once for one `matched_each`, however many patterns there are. `highlighted` in `crates/skylog/src/log_view.rs` asks with `matched_each`, once per row. Nothing else changes in the app.
- Finding 36: `regex-automata` in `Cargo.toml` names the features that the bounded search needs to match as `regex` does with its default features, `unicode` among them. `cargo tree -e features -p skylog-core` shows them without those of `regex`.
- `skylog-core` never depends on gpui. What is public in it today stays.

The coder adds these cases to the bench `filter` of `skylog-core`, and AGENTS.md names them:

- A new scan to its end of a generated log of 16,000,000 lines, for the text `request`, which every line has.
- Snapshots of the scans of `INFO`, `worker-0\d.*user=7` and `took 4\d{3}ms`, each taken once it has looked at half the lines: `combine` of the three as the bench does with complete results, and `combine` with `INFO` as the only exclude.
- `combine_after` for the same three: from the result for those snapshots to snapshots that cover 1,000,000 lines more.

When the code is finished, the coder runs `cargo clippy --workspace --all-targets -- -D warnings`, which builds the benches too, and updates AGENTS.md under Speed.

By hand after the run, not by the coder: `cargo bench -p skylog-core --bench file`, `--bench filter` and `cargo bench -p skylog --bench scroll` against baselines of `main`, and the numbers of the new cases into PLAN.md. `combine` and `combine_after` on snapshots should stay under 50 ms.

No new dependency, in any crate. `rayon` is a dependency of `skylog-core` already, and its tests may use it.

Spec 23-2 changes `show_at` in `log_view.rs`. Run the two specs one after the other, each from `main` with the other merged or not started.

## Open questions

None.
