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
| App | `Skylog.app`, `tech.skyak.skylog`, for macOS 14.0 and newer on Apple Silicon. The command stays `skylog` |
| Releases | A zip, such as `Skylog-1.2.3.zip`, not a `.dmg`: it needs no more tools, and Homebrew takes it. Built on the maintainer's Mac, signed with the Developer ID and checked by Apple: the certificate and the password for Apple stay there. CI only tries the download, on a Mac that has never had Skylog |
| Homebrew | A cask in the tap of Skyak Tech, `skyaktech/homebrew-tap`, not in Homebrew's own list. The maintainer puts a published version there: no CI can write to the tap |
| File types | Default for `.log`, offered for any text and for any other file, so that `app.log.1` has it under `Open With` |
| Running twice | One app per session, by a socket in the folder of the session. A second start hands its files to the first |
| Word wrap | Scroll model supports it from the start, feature ships later |
| v0.2 | Linux, next to macOS: x86_64 and aarch64, Wayland and X11. Nothing else new |
| Linux menus | A menu bar in the window, as gpui shows no menus on Linux. Seven menus: there is none named Skylog, and `Quit` is in `File`. They are opened by the mouse only |
| Linux downloads | A `.tar.gz` and an AppImage for each architecture. `scripts/draft-release.sh`, on the maintainer's Mac, puts them into the draft of a release: those that CI built from its commit and tried, in one run. `skylog-bin` in the AUR waits until the AUR takes new accounts again. `.deb` and `.rpm` later. Built by CI, on a runner of each architecture: nothing in them is signed, so CI needs no secret. They bring the libraries that skylog links, eight on Ubuntu 24.04, with their licenses. Ubuntu 24.04, with glibc 2.39, is the oldest Linux they run on, and they are built there. The icons are those of the Mac, in six sizes, made on a Mac |
| Linux font | That of the system. DejaVu Sans and DejaVu Sans Mono come with the app, for a system that has none of the fonts that gpui falls back to, or none of those with a fixed width that gpui-kit looks for: gpui does not start without the first, and the log needs the second. Both are of version 2.37, unchanged. SHA-256 of `DejaVuSans.ttf`: `7da195a74c55bef988d0d48f9508bd5d849425c1770dba5d7bfc6ce9ed848954`, of `DejaVuSansMono.ttf`: `b4a6c3e4faab8773f4ff761d56451646409f29abedd68f05d38c2df667d3c582` |
| Linux by hand | Looked at in a Linux VM of Parallels on the maintainer's Mac. The frame benches ran on a real GPU, that of the maintainer's machine with Arch Linux, in a container of `scripts/bench-linux.sh` |
| Linux files | In the folders of XDG: the highlighters in `~/.config/skylog`, the session in `~/.local/state/skylog`, or where `XDG_CONFIG_HOME` and `XDG_STATE_HOME` say. The socket for a second start is with the session, as on macOS |
| Tests of macOS | Those that run a script or a tool for macOS are built and run only there |
| CI | No workflow runs the gates. One was tried with M9-1: on GitHub's machine for Linux they take about two hours, and that for macOS was stopped after 15 minutes. Machines of the maintainer take no jobs from GitHub: the repository is public, and a pull request from a fork would run its code there. So `scripts/confirm-gates.sh` runs them on a Mac and on a Linux machine, and tells GitHub from each, as the checks `gates/macos` and `gates/linux`. Neither is required for a merge |
| Later | ANSI colors, search all open files, JSON/columns view, Windows |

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

On screen (`cargo run --release -- --bench 10`, after M6-3, M4 Max, a display at 120 Hz, run by hand):

| Scroll per frame | Frames per second | Between frames: median, 99 %, most | Draw: median, 99 %, most |
|---|---|---|---|
| 3.5 px | 119.3 over 592 frames | 8.33, 8.43, 36.43 ms | 1.31, 1.61, 1.88 ms |
| Full page | 120.0 over 601 frames | 8.33, 8.37, 8.51 ms | 1.65, 2.83, 2.84 ms |

So scrolling holds 120 fps on screen. One wait of 36 ms in the first run is about three frames missed in a row. It is not from drawing, which never took over 2.9 ms.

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

After M3 and the specs of #23 (commit ef5d446, the same benches and machine). The same runs on the commits before M3-2, before M3-5 and before spec 23-1 are the columns before it. Median:

| Operation | Before M3-2 | After M3-2 | Before 23-1 | Now | Limit |
|---|---|---|---|---|---|
| New scan to its end, a text that one line has | 0.115 s | 0.115 s | 0.116 s | 0.117 s | 1 s |
| The same, `INFO` | 0.52 s | 0.69 s | 0.68 s | 0.46 s | 1 s |
| The same, `info` in any case | 0.57 s | 0.74 s | 0.73 s | 0.51 s | 1 s |
| The same, regex `worker-0\d.*user=7` | 0.24 s | 0.26 s | 0.26 s | 0.26 s | 1 s |
| The same, `request` in a generated log of 16M lines, which every line has (23-1) | | | | 0.29 s | 1 s |
| New scan of `INFO` until 100 matches, then those lines | 7.1 ms | 6.5 ms | 6.2 ms | 3.1 ms | 100 ms |
| `combine` of complete results, both cases | 1.3 ms, 0.42 ms | the same | the same | 1.3 ms, 0.41 ms | 50 ms |
| `combine` on snapshots of scans at half the lines: three chips, and `INFO` as the only exclude (23-1) | | | | 259 ms, 141 ms | In the background |
| `combine_after` for the three chips, 1M lines more (23-1) | | | | 9.1 ms | 50 ms |

- M3-2 made the scans of `INFO` about 30 % slower, and nobody ran the bench then. On their path it changed only how a complete scan is put into one part (`extend` where `append` was, in `matches.rs`); the two were not measured apart. Spec 23-1 collects the matches of a job 4,096 at a time, which made these scans about 30 % faster: they are 10 % faster now than before M3-2.
- `combine` on scans that are not complete takes 3 to 5 times the 50 ms of a complete one. The app runs it in the background, once for each new set of chips, and goes on with `combine_after`. So it has no limit of its own.
- M3-5 changed no result of `filter` by more than 4 %, and none of the scrolls of `cargo bench -p skylog` by more than 2 %. The benches of `file` are within 5 % of the commit before spec 23-1.

`cargo bench -p skylog` on the same commit, median per frame as criterion reports it. The scrolls of M0 and M2-2 are within 2 % of the commit before M3-2. The group `colored` (M3-5), at 2560x1440 with eight highlights that match in every line:

| Log | Scroll per frame | Before 23-1 | Now |
|---|---|---|---|
| A billion generated lines | 3.5 px | 0.84 ms | 0.76 ms |
| A billion generated lines | Full page | 1.26 ms | 1.16 ms |
| `FileLog`, 100,000 lines of 2,000 bytes | 3.5 px | 3.45 ms | 3.01 ms |
| `FileLog`, 100,000 lines of 2,000 bytes | Full page | 4.07 ms | 3.63 ms |
| A line of 100 MB, sideways from column 1,000,000 | 3.5 px | 0.14 ms | 0.10 ms |

The running app (the same commit, through the `driver` feature with debug assertions for gpui-kit only, window of 1400x900, the 8 GB file, split, about 22 rows in each pane). Layout and paint of both panes in one frame, timed apart and added. `draw_time` is not used for this: with two panes each one's value has part of the other's in it.

| What | Frames | Median | 99 % | Longest | Over 8.3 ms |
|---|---|---|---|---|---|
| Include `INFO` and exclude `took 4\d{3}ms`, while they scan | 108 | 1.1 ms | 3.1 ms | 3.7 ms | 0 |
| The same and include `worker-0\d.*user=7`, while they scan, three runs | 143 to 145 | 0.5 to 0.9 ms | 3.8 to 6.2 ms | 4.3 to 15 ms | 0, 1, 0 |
| Two chips, the lower pane down by a page per frame | 978 | 2.4 ms | 4.0 ms | 17 ms | 1 |
| Two chips, the upper pane down by a page per frame | 975 | 2.4 ms | 3.7 ms | 4.2 ms | 0 |
| Two chips, the lower pane up by a page per frame | 975 | 2.3 ms | 3.7 ms | 16 ms | 2 |
| Two chips, the upper pane down by 3.5 px per frame | 977 | 1.8 ms | 3.3 ms | 8.9 ms | 1 |

So 99 % of the frames take under half of 8.3 ms, and one or two in a thousand are over: a layout of 14 or 15 ms twice, a paint of 8 to 15 ms three times. In about as many frames more the panes are fast, but 10 to 28 ms pass between the layout of a pane and the end of its paint, in code that is not theirs.

Memory of the app (`footprint -p`, the same window and file) is not the same in every launch of the same build:

| State | Footprint | Of that |
|---|---|---|
| File open, no chips | 104 to 123 MB | Malloc Large 68 to 76 MB, Malloc Small 14 to 21 MB |
| Two chips, after the scans | 350 to 480 MB | Malloc Large 9 to 140 MB, Malloc Small 64 to 88 MB, and 226 MB of the GPU in every launch of this build. The build of the commit before M3-5 had none in three launches of four: 155 MB |
| Three chips, after the scans | 288 to 302 MB, or 340 MB | Three launches each. Without the 226 MB of the GPU, Malloc Large is 203 MB. With them it is 14 MB. Malloc Small 61 to 79 MB |
| Peak, while opening the file | 332 to 349 MB | |

- The 226 MB are `Owned physical footprint (unmapped) (graphics)`: memory of the renderer. Every launch has them while the file opens, which is the peak. After that, most launches count them again as soon as a frame is drawn, and some never do. The builds of the commits before M3-5 and before spec 23-1 do the same, and so does a small file. The renderer does not log that its instance buffer grew.
- Malloc Large is mostly memory that the app has freed and the allocator of macOS still keeps: `vmmap` calls it `Malloc Large (empty)`. After opening the file that is 64 MB in 16 regions of 4 MiB, the buffers of the 16 threads that indexed. It differs from launch to launch after the same scans, and gets less with time. The launches with 140 and 203 MB were not looked at with `vmmap`.
- What the app really holds (`ALLOCATED` of the default zone in `vmmap`) is 30 MB with the file open and 59 MB with three chips after the scans.
- So the target of 200 MB holds for what the app holds, and not for the footprint. The target is for the first since then. What the 226 MB of the renderer are is not known.

Searching (M4-1, `cargo bench -p skylog-core --bench search`, M4 Max, 16 threads, release build). The same 8 GB file, in the RAM cache. Each search starts a thread of its own, which is part of the time. Median:

| Operation | Time | Limit |
|---|---|---|
| The next `INFO` from a random place, forward | 0.033 ms | 8 ms |
| The same, backward | 0.035 ms | 8 ms |
| A text that no line has, from the middle, forward | 0.098 s | 1 s |
| The same, backward | 0.10 s | 1 s |
| The regex `worker-0\d.*user=x`, which no line has, forward | 0.24 s | 1 s |
| A text that no line has, among the 24M lines of `INFO`, forward | 0.10 s | 1 s |
| The same, among one line in the middle of the file | 0.032 ms | 1 s |

Against the baseline `before-m4-1`, no bench of `filter` got slower by more than 1 %. Those of `file` are within 6 %, but for `snapshot()` of the complete index: 8.8 ns where it was 8.0 ns.

Following a file (M5-1, `cargo bench -p skylog-core`, M4 Max, 16 threads, release build). The 8 GB file, in the RAM cache, and for what is appended a file of 1M lines. Median:

| Operation | Time | Limit |
|---|---|---|
| `follow` until it has caught up | 0.091 s | 0.5 s |
| `follow` until the first 100 lines are read | 3.9 to 4.9 ms | 20 % more than `open_in_background` |
| By hand: 100 lines appended, `check()`, until they are indexed | 0.024 ms | 5 ms |
| Events only: one line appended, until a snapshot in the callback has it | 6.0 ms | 100 ms |
| `Scan::file_after` of `INFO`, the last 1,000 lines after an earlier result | 0.23 ms | 10 ms |

- The first 100 lines: four runs of the benches of opening took 33 %, 13 %, 2 % and 5 % more than `open_in_background`, which itself took 3.5 to 4.6 ms in them. Run alone, three times, with and without events, the two were within 4 % of each other. So the 33 % of the first run was the drift between two benches, not the watcher.
- Most of the 6 ms after an event is a pause on purpose: events cause a look at the file every 5 ms at most.
- Against the baseline `before-m5-1`, no bench of `file`, `filter` or `search` got slower by more than 3 %.
- On macOS 27, FSEvents told of no write in 3 s while the writer kept the file open, only once it was closed. kqueue told of each write within 0.2 ms. So `notify` is built with `macos_kqueue`.

Following in the app (M5-3), on another machine than all the numbers above: an M1 Max. Compare only within this section.

- `cargo bench -p skylog --bench scroll`: no bench got slower by more than 2 % against the baseline `before-m5-3`.
- `cargo bench -p skylog-core --bench filter`, the commit before and now: `Scan::file_after` of `INFO` for the last 1,000 lines 0.35 ms and 0.077 ms, as what was found before is no longer copied. All others are within 3 %.
- Two chips, split, `Follow` on, a copy of the 8 GB file, and 10,000 lines appended per second for 30 seconds: layout and paint of both panes per frame 0.50 ms in the median, 2.3 ms for 99 %, 4.3 ms at most, in 9,188 frames. This is a release build of a headless test, with the text system of the tests and without a GPU, so it is not what the running app takes.
- The same in the running app, later, on an M4 Max, through the `driver` feature with `GPUI_KIT_DRIVER_FOREGROUND=1`: without it the window is hidden, and a hidden window draws only when a command comes, so chips and panes look as if they lag. A copy of the 8 GB file, two chips, split, `Follow` on, 10,000 lines appended per second for 15 seconds, and no command meanwhile: afterwards both chips, the left text and both panes are at the last line. The app takes 53 % of one core meanwhile, all threads, in a release build with debug assertions, which the driver needs. Without chips and `Follow` it takes 6 %.
- CPU while nothing is written: 0.1 % of one core, and 1.3 % while the filter field has the keys and its caret blinks.
- By hand: the file renamed, appended to through the open handle, and written anew: `File is gone`, the new line, then the new file with the chips counted anew. Cut to nothing at `Indexing 51%`: `0 lines`, `0 bytes`, then the lines appended after it.
- Not measured: layout and paint per frame in the running app. Nothing in the app tells it.

Highlighters (M6-2, `cargo bench -p skylog --bench scroll`), on an M1 Max. Compare only within this section. The group `rules`: the log of `scroll` at 2560x1440 with 16 rules that match in every line, 8 of them with `Whole line`. Median per frame as criterion reports it, 8.3 ms is the limit:

| Scroll per frame | Without rules | With 16 rules |
|---|---|---|
| 3.5 px | 0.72 ms | 1.11 ms |
| Full page | 1.36 ms | 1.78 ms |

Against the baseline `before-m6-2`, no bench of before got slower by more than 1 %.

Minimap (M6-3, `cargo bench -p skylog --bench scroll`), on an M1 Max. Compare only within this section. The group `minimap`: the log of `scroll` at 2560x1440 with a mark on every 1,000th line and a strip for every 100th. Median per frame as criterion reports it, 8.3 ms is the limit:

| Scroll per frame | Without marks and strips | With them | With new strips before each frame, as while a scan runs |
|---|---|---|---|
| 3.5 px | 0.71 ms | 0.72 ms | 0.92 ms |
| Full page | 1.35 ms | 1.36 ms | 1.57 ms |

- Against the baseline `before-m63`, no bench of before got slower by more than 1.1 %.
- The ticks alone, for a track of 1,400 px, measured once by hand: under 0.1 ms for the lines that pass or all marks among 64M and 1,000M lines. Where a pane shows only the lines that pass, the marks among them are found first, which looks at the compressed sets block by block, not at lines: 0.006 ms for five marks and 24M of 64M lines, 1.7 ms if all 64M lines are marked, and 25 ms for 1,000M lines that are all marked. This is only for a frame in which the marks or the lines of the pane changed.

Tabs (M7-1), on an M1 Max:

- `cargo bench -p skylog --bench scroll` against the commit before: from 1.4 % less to 4.2 % more.
- A switch between a tab with the 8 GB file, while a chip scans it, and a tab with 1,000 lines, there and back, 1100x760: the switch and the draw of its frame take 2.1 ms in the median and 8.9 ms at most, and 2 of 30 switches took over 8.3 ms. None of the 240 frames between them did, 4.8 ms at most. This is a release build without a window, with the fonts of macOS and without the time of the GPU, so it is not what the running app takes.
- Not measured: the same in the running app. It could not be started where this was built, in a session without a screen.

Session (M7-2), on an M1 Max:

- `cargo bench -p skylog --bench scroll` against the commit before: from 0.8 % less to 3.2 % more. These benches scroll a `LogView` alone. The look at the session is not in them: it runs at most about three times a second while something changes.
- From the start of the app to the first frame with the lines of the tab in front, with a session of three tabs, one of them the 8 GB file, in front at its middle, with a chip and marks: 25 ms in the median of 15 starts, 64 ms at most. Without a session, the 8 GB file as the argument: 15 ms, 35 ms at most. Without a session and a file, until the empty window: 1.6 ms, 2.5 ms at most. These are release builds without a window, without the start of the process and the opening of a window by macOS, so it is not what the running app takes.
- Not measured or seen: the running app. It could not be started where this was built, in a session without a screen. The tabs were looked at in frames drawn without a window. To be seen on a screen: that the window comes back with the same size and at the same place.

Linux before M9 (commit cf2d945, 2026-12-28, Arch Linux on x86_64, a machine without a screen, a desktop or fonts):

- `cargo build --workspace --locked` passes as it is, with the `driver` feature too.
- All tests of `skylog-core` pass, those that follow a file included: `notify` uses inotify there.
- Of the 1,431 tests of the app, 1,281 pass, 149 fail and 1 is ignored. 36 of the failures test the scripts for macOS, which call `cp -X`, `sips`, `shasum`, `ruby` and `codesign`. The other 113 are UI tests. At least 106 of them fail after `cmd-a` or `cmd-v` in an input field of gpui-kit, which has these on Ctrl on Linux.
- One of the UI tests, `ac21_a_generated_log_with_a_chip_that_scans`, did not end within 20 minutes on 20 threads, with 17 GB held. In a test, gpui runs the background work on the one thread of the test, so that thread combines, in a debug build, what all threads of the scan find. It fell ever further behind. That was part of the cause. The rest: the test waited until the app had no task left. In a test, a changed window is drawn at once, the drawing takes what the scan has found since, and that is combined again. Only a round without newly scanned lines ends this, which is luck in a log without an end. Since M9-1 the chip matches one line in 256 instead of three in eight, and the test lets the app run one task between two frames. The app has no such rounds: it has a thread of its own for `combine`, and draws once in a frame of the display.
- The binary links only libc, libxcb and libxkbcommon. Wayland and the graphics driver are loaded when it runs.
- The app does not start there: gpui panics when it finds none of its fonts, `DejaVu Sans Mono` first.
- gpui keeps the menus on Linux and shows none.
- Not measured: any bench, and the app on a screen.

Linux (M9-4, 2026-12-30, the benches of `skylog-core` at commit 30cc5a6, that of `skylog` at 1f0bc30 with the font below), on an Intel Core Ultra 7 265 with 20 cores, its Intel Graphics and 62 GB of memory, under Arch Linux with kernel 6.18.57. Run with `scripts/bench-linux.sh -p skylog` and `scripts/bench-linux.sh -p skylog-core`, one after the other, in a container of Debian 13 with Mesa 25.0.7. Vulkan calls the device `Intel(R) Graphics (ARL)`. The files were in the cache. Median, as criterion reports it:

| Bench of `skylog-core` | Time | Limit |
|---|---|---|
| `open`, the 8 GB file | 0.243 s | 0.5 s |
| `open_in_background`, then `wait` | 0.244 s | 0.5 s |
| `follow` until it has caught up | 0.245 s | 0.5 s |
| `open_in_background` until the first 100 lines are read | 6.4 ms | 100 ms |
| `follow` until the first 100 lines are read | 6.3 ms | 20 % more than `open_in_background` |
| `snapshot()` of the complete index | 16 ns | |
| 100 lines from a random place, the same again | 0.51 ms, 0.037 ms | |
| Line of 100 MB: 400 columns, the first `part` of a newly opened log | 52 ms | 50 ms |
| Line of 100 MB: 400 columns from a random place after that | 0.17 ms | 1 ms |
| 100 lines appended, `check()` until they are indexed | 0.012 ms | 5 ms |
| Events only: one line appended, until a snapshot in the callback has it | 5.1 ms | 100 ms |
| New scan to its end: a text that one line has | 0.25 s | 1 s |
| The same, `INFO`, and `info` in any case | 0.68 s, 0.68 s | 1 s |
| The same, regex `worker-0\d.*user=7` | 0.32 s | 1 s |
| The same, `request` in a generated log of 16M lines | 0.31 s | 1 s |
| New scan of `INFO` until 100 matches, then those lines | 5.2 ms | 100 ms |
| `Scan::file_after` of `INFO`, the last 1,000 lines | 0.053 ms | 10 ms |
| `combine` of complete results: three chips, and `INFO` as the only exclude | 3.7 ms, 0.97 ms | 50 ms |
| `combine` on snapshots of scans at half the lines, the same two | 275 ms, 116 ms | In the background |
| `combine_after` for the three chips, 1M lines more | 6.2 ms | 50 ms |
| A snapshot of the complete scan of `INFO` | 18 ns | |
| 100 lines of `INFO` from a random place of `Filtered`, the same again | 0.59 ms, 0.10 ms | |
| The next `INFO` from a random place, forward and back | 0.036 ms, 0.038 ms | 8 ms |
| A text that no line has, from the middle, forward and back | 0.18 s, 0.18 s | 1 s |
| The regex `worker-0\d.*user=x`, which no line has | 0.26 s | 1 s |
| A text that no line has, among the lines of `INFO`, and among one line | 0.19 s, 0.032 ms | 1 s |

The first `part` of the line of 100 MB is over its limit by 2 ms.

`cargo bench -p skylog`, median per frame: the CPU is `window draw`, the GPU `GPU frame time`. 8.3 ms is the limit for both added. The font is `DejaVu Sans Mono`:

| Group, at 2560x1440 but for the first two | CPU | GPU |
|---|---|---|
| `scroll`, 1100x760, 3.5 px | 0.28 ms | 0.45 ms |
| `scroll`, 1100x760, full page | 0.89 ms | 0.64 ms |
| `scroll`, 3.5 px | 0.52 ms | 1.56 ms |
| `scroll`, full page | 1.69 ms | 1.55 ms |
| `sideways`, generated lines of 2,000 bytes | 4.83 ms | 2.55 ms |
| `sideways`, the line of 100 MB | 0.08 ms | 1.28 ms |
| `colored`, 3.5 px | 0.76 ms | 1.89 ms |
| `colored`, full page | 1.97 ms | 1.86 ms |
| `colored`, a file of 2 KB lines, 3.5 px | 2.86 ms | 3.45 ms |
| `colored`, a file of 2 KB lines, full page | 6.36 ms | 4.74 ms |
| `colored`, the line of 100 MB | 0.12 ms | 1.29 ms |
| `rules`, 3.5 px | 0.79 ms | 3.36 ms |
| `rules`, full page | 2.00 ms | 3.22 ms |
| `minimap`, 3.5 px | 0.52 ms | 1.57 ms |
| `minimap`, full page | 1.69 ms | 1.55 ms |
| `minimap`, 3.5 px, with new strips before each frame | 0.63 ms | 1.57 ms |
| `minimap`, full page, with new strips before each frame | 1.81 ms | 1.55 ms |

- `colored` down the file of 2 KB lines by a page takes 11.1 ms, over the limit. All others are within it.
- The bench asked for `Menlo` at first, which only macOS has. gpui then takes `DejaVu Sans`, which has no fixed width. The font of the app always has one. `scroll` by a page took 9.0 ms with it, and 8.8 ms when it was run once more. So the bench asks for `DejaVu Sans Mono` on Linux.

The numbers of the README on another machine of the user, as a second look: 2026-12-30, commit a555119, with `cargo bench` and `DejaVu Sans Mono` in place of `Menlo`. An AMD Ryzen 9 7900X and an NVIDIA GeForce RTX 3090 Ti, Ubuntu 24.04 in a container of Docker:

| What | Time | Limit |
|---|---|---|
| `open_in_background` until the first 100 lines are read | 19 ms | 100 ms |
| `open_in_background`, then `wait` | 0.34 s | 0.5 s |
| New scan of `INFO` to its end | 0.82 s | 1 s |
| The same, regex `worker-0\d.*user=7` | 0.40 s | 1 s |
| The next `INFO` from a random place, forward | 0.052 ms | 8 ms |
| A text that no line has, forward | 0.16 s | 1 s |
| `scroll`, 2560x1440, full page: 1.79 ms of the CPU and 0.59 ms of the GPU | 2.4 ms | 8.3 ms |
| 100 lines appended, `check()` until they are indexed | 0.020 ms | 5 ms |

Two others are over their limit there: `colored` down the file of 2 KB lines by a page, 10.0 ms against 8.3 ms, and the first `part` of the line of 100 MB in a newly opened log, 62 ms against 50 ms.

## Targets (8 GB file, M4 Max, cached)

- First screen: < 100 ms, before indexing ends
- Full index: < 0.5 s
- New filter: < 1 s, first hits < 100 ms
- Toggle a filter: < 50 ms, no rescan. This is for scans that are complete. While scans run, the first `combine` for a new set of chips may take longer, in the background: no frame waits for it.
- Scroll: 120 fps. 99 % of the frames within 8.3 ms. One or two in a thousand were measured over it after M3, and are accepted.
- App memory: < 200 MB of what the app holds, `ALLOCATED` of the default zone in `vmmap`. The footprint is more: memory that the app has freed and macOS keeps, and memory of the renderer.

## Architecture

Two crates: `skylog-core` (no UI, fully testable) and `skylog` (app).

### Core

- **Reading**: `pread` in 4 MiB chunks. Not `mmap`: a log truncated while mapped crashes the app (SIGBUS), and it is no faster.
- **Line index**: parallel newline scan. Stores one line number and offset per 128 lines: ~8 MB for 64M lines, versus 512 MB for one offset per line. Accepted: the whole app may take 200 MB. Published progressively.
- **Filter**: each chip scans once and caches its matching lines as a compressed bitmap (`roaring`). Result = any include matches, minus all excludes. No includes = all lines. Toggling only recombines bitmaps.
- **Matching**: line by line with `regex::bytes`, a matcher of its own per job, on the bytes of the line without its line ending. Exact where `grep-regex` over whole chunks is not (`\A`, `\z`, `\r`, `$` before `\r\n`), and as fast. Each chunk of 4 MiB is a job on the pool and holds the lines that start in it; matches are merged in file order, so they grow from the start. No lookaround or backreferences.
- **Find**: separate from filter. Searches forward/back from the cursor, stops at first hit. If there is none up to the end of the log, it goes on from the other end, back to where it started, and the hit tells so. It can be kept to the lines of a set, such as those that pass the chips. Pieces start small and one at a time, and grow while nothing is found.
- **Follow**: `FileLog::follow` (M5-1) indexes a file in the background and then only what is appended to it, and calls back after each change. It hears of writes through file events (kqueue on macOS) and reads the length once a second anyway: the polls stay on next to the events, because nobody can tell whether events come, as on a network disk. Snapshots never change. `Scan::file_after` goes on from an earlier result cut to the complete lines, and so reads the last line again if it was open. It follows the path (M5-2): when another file comes to it, by a rename, a new file or a symbolic link, that one is loaded, and when nothing that can be followed is there, the lines stay and `status()` tells why. The followed file is loaded again from its start when it is shorter than at the last look, or when its first 1,024 bytes, or the last 1,024 of what is indexed, are not what they were when they were indexed. While a file is indexed, the 1,024 bytes before each chunk are read again and compared with the end of the chunk before: if they differ, the file was cut and written anew meanwhile, and the next look loads it again. Not noticed: a rewrite in place that changes neither of these places and does not make the file shorter. Each load is a log of its own, and `generation()` of a snapshot tells which one: lines and matches of another generation do not count. The folder of the path is watched too, and the followed file through its open handle, so that events also come while it is at no path.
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
| M0 | Workspace, pinned toolchain and deps, LogView on 1 billion fake lines | 120 fps, exact scroll at the last line. Built, and seen on screen at 120 Hz after M6-3 |
| M1 | Core: reader, index, line lookup | Matches naive implementation in property tests, index target met |
| M2 | Open real files, select, copy, go to line, horizontal scroll, themes | 8 GB file usable while indexing |
| M3 | Chips, split pane, sync, in-place toggle, progress, cancel. Coloring what a chip matches is a spec of its own after the in-place toggle. Chips, split pane, sync and the in-place toggle are done (M3-1 to M3-3), progress and cancel with M3-4, coloring what a chip matches with M3-5, and with it M3 | Filter targets met, UI never blocks |
| M4 | Find with highlight, next/previous. The search in core is done (M4-1), the find bar in the app with M4-2, and with it M4 | Works in both panes |
| M5 | Follow, rotation, truncation. Following a file that grows is done in core with M5-1, loading one again that is cut, rewritten or replaced with M5-2, the app with M5-3, and with it M5 | Survives append, truncate and replace tests |
| M6 | Highlighters, marks, minimap. Done: marks with M6-1, highlighters with M6-2, the minimap with M6-3 | Rules saved and reloaded |
| M7 | Tabs, session restore, CLI args, drag and drop. Done: tabs with M7-1, and with them the menus tell of the tab in front of the window in front (finding 23 of #23), and session restore with M7-2. Several files on the command line, and files dropped on the window, with M7-3. A second `skylog` hands its files to the one that runs with M7-4, and with it M7 | Restart restores files, filters, marks, position |
| M8 | `.app` in a zip, `.log` association, README, licenses. Done: files that macOS hands to skylog, as at a double click in Finder, get tabs with M8-1. The bundle, which macOS needs for that, with its icon, its file types and the licenses, with M8-2. The signed download, its draft release and the workflow that tries it on a clean Mac with M8-3. The README for users, and `Skylog` as the name wherever the app shows it, with M8-4. Homebrew, from the tap of Skyak Tech, with M8-5, and with it the specs of M8. Released as 0.1.0 on 2026-12-27, from a repository that is public since then: the zip is on GitHub Releases, and the tap has the cask. For that version, CI opened the download on a Mac that never had Skylog, and installed it on another with Homebrew, from the tap | Clean Mac installs and runs it |
| M9 | Linux, as 0.2.0. The gates pass on Linux and macOS, with M9-1: Ctrl where the Mac has Cmd, the tests of the scripts for macOS only there, the files of the app in the XDG folders. The gates on Linux, and the script that confirms them on each machine, are done with M9-1. The window is done with M9-2: a menu bar in it, a title bar where the desktop draws none, a message where the desktop has no dialog to open files, fonts for a system without, F6 between the panes, and `scripts/look-linux.sh` to look at the app in Docker without a screen. The user still looks in the VM: that the window is drawn there, the title bar under the mouse, drops from the file manager, the size of a window that comes back, and which keys the desktop takes. The downloads are done with M9-3: built by CI for both architectures, with a `.desktop` file that offers Skylog for `.log`, icons, licenses and the libraries skylog links, and tried in containers of five systems that never had Skylog. The user still looks in the VM: that the AppImage starts by a double click, that the `.tar.gz` in `~/.local` puts Skylog among the apps, that the dock has its icon and name, and that `Open With` offers it for a `.log`. The release with M9-4, without the AUR: the Linux files in the draft, the README for both systems, the notice for a file of KDE, and `scripts/bench-linux.sh`, with the numbers it measured in the README. With it the specs of M9 are done. Released as 0.2.0 on 2026-12-30: the zip and the four files for Linux, a `.tar.gz` and an AppImage for each architecture, are on GitHub Releases, and the tap has the cask. For that version, CI built the files for Linux and tried them in containers of five systems, opened the download on a Mac that never had Skylog, and installed it on another with Homebrew, from the tap. Before it was published, the user tried the zip on a Mac and a file of the draft on a Linux, and judged the notice for the file of KDE to be all that the LGPL asks | A clean Linux installs and runs it, on both architectures |

## After v0.1 (proposed order)

1. v0.2: Linux (M9)
2. v0.3: Windows, word wrap, ANSI colors
3. v0.4: search all open files, JSON/columns view
4. Not chosen, backlog: gz/zst/xz, timestamps + merge, `.deb` and `.rpm`

## Limits in v0.1

- UTF-8 only, invalid bytes shown as replacement characters. UTF-16 gets a clear error.
- No lookaround in regex.
- Filters, the find bar and highlighters look only at the first 4 MiB of a line.
- 32 highlighter rules, in eight colors.
- Watching a file cannot be switched off, and how often it is polled cannot be set.
- A followed file that is rewritten in place is loaded again only if it gets shorter, or if its first 1,024 bytes or the last 1,024 of what is indexed change, or if it is cut and written anew while it is indexed.

## Limits on Linux

- No key opens the menus.
- The window comes back with its size, but not at its place. On Wayland no app can place its window, and on X11 gpui 0.3.0 gives the window no hint of its place.

## Risks

- **gpui is pre-1.0**: pin exact versions, commit `Cargo.lock`, upgrade deliberately.
- **gpui-kit is days old at 1.0**: LogView uses only plain gpui, so the kit stays replaceable.
- **Common-word filters**: measured in M3-1 with line numbers: 24M hits of `INFO` in 0.52 s, within the 1 s target. 0.46 s after #23.

## Open

- Drawing without a GPU: it works. In the container of `scripts/look-linux.sh` (M9-2, Debian 13 on x86_64), gpui draws with lavapipe, the Vulkan of Mesa in software, on Wayland (weston) and on X11 (Xvfb). gpui does not start on a Wayland compositor without a `wl_seat`, as weston without a screen: there weston runs in the X server. How fast it draws was not measured.
- Whether gpui draws on the virtual GPU of Parallels. The user looks at it in the VM, before M9-2 is merged. If it does not, the window is looked at on a rented machine too.

The Apple Developer ID for signing is there, the one that Skyed uses.
