# skylog plan

Fast viewer for huge log files. Rust + gpui. Successor in spirit to glogg/klogg (klogg: last push Nov 2024).

## Decisions

| Topic | Choice |
|---|---|
| Name | skylog, by Skyak Tech. Free on crates.io and Homebrew on 2026-12-16, not reserved |
| Layout | Split (full log on top, matches below, synced) + hotkey to filter in place |
| Filters | Stacked include/exclude chips, each toggleable and colored |
| UI | gpui-kit 1.0 (gpui 0.3.0) + our own log view element |
| License | MIT. klogg is GPL-3: never copy its code |
| v0.1 | Open, scroll, filter, find, copy, themes, follow, highlighters, marks, tabs, session restore |
| v0.1 platform | macOS only |
| Word wrap | Scroll model supports it from the start, feature ships later |
| Later | ANSI colors, search all open files, JSON/columns view, Windows + Linux |

## Evidence

Measured on M4 Max, synthetic 8 GB log, 64M lines, file already in RAM cache, 16 threads:

| Operation | Time |
|---|---|
| Find all newlines, `pread` | 0.12 s |
| Count all newlines, `mmap` | 0.14 s |
| Filter, rare literal | 0.03 s |
| Filter, regex | 0.33 s |
| Filter, very common word (24M hits) | 0.6 s |

Filter times exclude mapping hits to line numbers. Cold files are limited by disk speed.

- Rust `regex` is fast enough. No Hyperscan, so no C++ build.
- gpui 0.3.0 `uniform_list` keeps scroll offset in f32 pixels: precision drops past ~800K lines. Fixed on gpui main, not released.
- gpui 0.3.0 does not compile on Rust 1.99.1. It does on 1.100.1.

Scrolling a billion lines (M0, `cargo bench -p skylog`, M4 Max, real GPU without a window). Median per frame, 8.3 ms allowed at 120 fps:

| Window | Scroll per frame | CPU | GPU |
|---|---|---|---|
| 1100x760 | Full page | 0.44 ms | 0.07 ms |
| 2560x1440 | 3.5 px | 0.41 ms | 0.21 ms |
| 2560x1440 | Full page | 0.80 ms | 0.21 ms |

Lines were computed, not read from disk.

Reading a file (M1, `cargo bench -p skylog-core`, M4 Max, release build). 8 GB of 64M lines of 125 bytes, written by `generate-log`, in the RAM cache. Median:

| Operation | Time |
|---|---|
| `FileLog::open`, whole index | 0.10 s |
| 100 lines from a random place | 0.26 ms |
| The same 100 lines again | 0.045 ms |
| `open_in_background`, then `wait` (M1-2) | 0.10 s |
| `open_in_background` until the first 100 lines are read (M1-2) | 4.2 ms |
| `snapshot()` of the complete index (M1-2) | 9 ns |

M1-2 left `open` as it was: 0.10 s, and the same for reading lines.

Scrolling sideways and lines of 100 MB (M2-2, M4 Max). `cargo bench -p skylog-core`, a line of 100 MB written by `generate-log --lines 1 --line-bytes 100000000`, in the RAM cache. Median:

| Operation | Time | Limit |
|---|---|---|
| 400 columns, the first `part` of a newly opened log: reads the whole line | 36 ms | 50 ms |
| 400 columns from a random place after that | 0.071 ms | 1 ms |

The 100 lines from a random place took 0.28 ms after M2-2, the same 100 lines again 0.056 ms: 1 % and 6 % more than before it.

`cargo bench -p skylog` at 2560x1440, 3.5 px sideways per frame. Median per frame:

| Log | CPU | GPU |
|---|---|---|
| Generated lines of 2,000 bytes | 1.79 ms | 0.30 ms |
| A line of 100 MB in a `FileLog` | 0.034 ms | 0.10 ms |

The bench sends the frames of the line of 100 MB faster than the GPU ends them, and so reports 1.06 ms of GPU time per frame. With a wait of 0.1 ms added to each frame, by hand, it reports 0.10 ms.

The scrolls down a billion lines got up to 10 % slower with M2-2, by these medians. Criterion's time per frame against the baseline `before-m2-2`: from 4 % less to 6 % more. CPU per frame, before and after:

| Window | Scroll per frame | Before | After |
|---|---|---|---|
| 1100x760 | 3.5 px | 0.22 ms | 0.24 ms |
| 1100x760 | Full page | 0.46 ms | 0.47 ms |
| 2560x1440 | 3.5 px | 0.42 ms | 0.45 ms |
| 2560x1440 | Full page | 0.87 ms | 0.87 ms |

Filtering (M3-1, `cargo bench -p skylog-core --bench filter`, M4 Max, 16 threads, release build). The 8 GB file of 64M lines, in the RAM cache. Median, line numbers and the bitmap included:

| Operation | Time | Limit |
|---|---|---|
| New scan to its end, a text that one line has | 0.12 s | 1 s |
| The same, `INFO`, 24M matching lines | 0.52 s | 1 s |
| The same, `info` in any case | 0.58 s | 1 s |
| The same, regex `worker-0\d.*user=7` | 0.24 s | 1 s |
| New scan of `INFO` until a snapshot has 100 matches, then those 100 lines through `Filtered` | 6.3 ms | 100 ms |
| `combine`: `INFO` and the regex as includes, `took 4\d{3}ms` as exclude | 1.3 ms | 50 ms |
| `combine`: `INFO` as the only exclude | 0.41 ms | 50 ms |
| A snapshot of the complete scan of `INFO` | 7 ns | |
| 100 lines of `INFO` from a random place of `Filtered` | 0.31 ms | |
| The same 100 lines again | 0.12 ms | |

The 24M matches of `INFO` take about 8 MB as a `roaring` bitmap. The bench process took at most 149 MB while it scanned for `INFO` (`/usr/bin/time -l`), the index of the log included. The benches of `file` stayed within 5 % of the baseline `before-m3-1`.

## Targets (8 GB file, M4 Max, cached)

- First screen: < 100 ms, before indexing ends
- Full index: < 0.5 s
- New filter: < 1 s, first hits < 100 ms
- Toggle a filter: < 50 ms, no rescan
- Scroll: 120 fps
- App memory: < 200 MB

## Architecture

Two crates: `skylog-core` (no UI, fully testable) and `skylog` (app).

### Core

- **Reading**: `pread` in 4 MiB chunks. Not `mmap`: a log truncated while mapped crashes the app (SIGBUS), and it is no faster.
- **Line index**: parallel newline scan. Stores one line number and offset per 128 lines: ~8 MB for 64M lines, versus 512 MB for one offset per line. Accepted: the whole app may take 200 MB. Published progressively.
- **Filter**: each chip scans once and caches its matching lines as a compressed bitmap (`roaring`). Result = any include matches, minus all excludes. No includes = all lines. Toggling only recombines bitmaps.
- **Matching**: line by line with `regex::bytes`, a matcher of its own per job, on the bytes of the line without its line ending. Exact where `grep-regex` over whole chunks is not (`\A`, `\z`, `\r`, `$` before `\r\n`), and as fast. Each chunk of 4 MiB is a job on the pool and holds the lines that start in it; matches are merged in file order, so they grow from the start. No lookaround or backreferences.
- **Find**: separate from filter. Searches forward/back from the cursor, stops at first hit.
- **Follow**: file events + polling fallback. Append: index and filter only the new bytes, redo the last partial line. Shrunk or replaced file: reload.
- **Threads**: work on a `rayon` pool, every job cancellable. UI receives immutable snapshots, at most one per frame.

### UI

- **LogView element**: scroll position = line number + small pixel offset, never total pixels. Fixes the precision limit and allows wrap later.
- Shapes only visible rows and visible columns, so a 100 MB single-line file stays usable.
- Same element for both panes. Selecting a match moves the main pane.
- Own scrollbar, by line, with minimap of matches and marks.
- Tabs, chip bar, dialogs and themes from gpui-kit.

## Milestones

Riskiest first. Each ends in something runnable. From M1 on, built with skymill, 2 to 4 specs per milestone.

| # | Build | Done when |
|---|---|---|
| M0 | Workspace, pinned toolchain and deps, LogView on 1 billion fake lines | 120 fps, exact scroll at the last line. Built; the on-screen look at 120 Hz is still open |
| M1 | Core: reader, index, line lookup | Matches naive implementation in property tests, index target met |
| M2 | Open real files, select, copy, go to line, horizontal scroll, themes | 8 GB file usable while indexing |
| M3 | Chips, split pane, sync, in-place toggle, progress, cancel. Coloring what a chip matches is a spec of its own after the in-place toggle. Chips, split pane, sync and the in-place toggle are done (M3-1 to M3-3), progress and cancel with M3-4, coloring what a chip matches with M3-5, and with it M3 | Filter targets met, UI never blocks |
| M4 | Find with highlight, next/previous | Works in both panes |
| M5 | Follow, rotation, truncation | Survives append, truncate and replace tests |
| M6 | Highlighters, marks, minimap | Rules saved and reloaded |
| M7 | Tabs, session restore, CLI args, drag and drop. One path as argument works since M2; dropping files and more than one path are still to do | Restart restores files, filters, marks, position |
| M8 | `.app`/`.dmg`, `.log` association, README, licenses | Clean Mac installs and runs it |

## After v0.1 (proposed order)

1. v0.2: Windows + Linux, word wrap, ANSI colors
2. v0.3: search all open files, JSON/columns view
3. Not chosen, backlog: gz/zst/xz, timestamps + merge

## Limits in v0.1

- UTF-8 only, invalid bytes shown as replacement characters. UTF-16 gets a clear error.
- No lookaround in regex.
- A filter looks at the first 4 MiB of a line.

## Risks

- **gpui is pre-1.0**: pin exact versions, commit `Cargo.lock`, upgrade deliberately.
- **gpui-kit is days old at 1.0**: LogView uses only plain gpui, so the kit stays replaceable.
- **Common-word filters**: measured in M3-1 with line numbers: 24M hits of `INFO` in 0.52 s, within the 1 s target.

## Open

- Apple Developer ID for signing? Without it macOS warns users on first launch. Needed by M8.
