---
id: M1-3
title: Generate large log files and bench skylog-core
status: approved     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/1
---

## Problem

Nothing in the repo measures how fast `FileLog` opens a file or reads lines, so a slower indexer would go unnoticed. There is also no way to make the 8 GB file the targets in PLAN.md are about, or a file with one 100 MB line, which M2 needs.

## Goal

A command, `generate-log`, writes a log file with a chosen number of lines of a chosen length. `cargo bench -p skylog-core` measures opening an 8 GB file with 64M lines and reading lines from it.

This is spec 3 of 3 for milestone M1. It is built before spec 2, which changes the indexer and needs numbers to compare with.

## Non-goals

- Making `FileLog` faster. It already meets the target, see the notes.
- Reading lines before indexing ends, progress, and cancelling: spec 2 of M1.
- Generating `\r\n`, invalid UTF-8, UTF-16 or lines of mixed length. Tests make those themselves.
- Benches for filtering: M3.
- Any change to what the app (`crates/skylog`) does.
- Replacing an existing file, a progress display, or a fast generator. 8 GB may take some seconds.

## Acceptance criteria

`N` is the value of `--lines`, `B` the value of `--line-bytes`. Lines count from 0.

The file:

- **AC-1**: `generate-log --lines N --line-bytes B FILE` creates `FILE` with `N` lines of exactly `B` bytes each, the `\n` at the end included, and exits with code 0. The file is `N × B` bytes long.
- **AC-2**: Take the text of line `i` of `SyntheticLog`, repeated without end, with one space between the copies. Line `i` of the file is the first `B − 1` bytes of that, then `\n`. Examples for line 0:

  | `B` | Line 0, without its `\n` |
  | --- | --- |
  | 1 | empty |
  | 30 | `1767225600.000 ERROR [worker-` |
  | 95 | `1767225600.000 ERROR [worker-13] http::server: request e220a8397b1dcdaf user=70205 took 4496ms` |
  | 125 | `1767225600.000 ERROR [worker-13] http::server: request e220a8397b1dcdaf user=70205 took 4496ms 1767225600.000 ERROR [worker-` |

- **AC-3**: `--lines 0` creates an empty file and exits with code 0.
- **AC-4**: Without `--line-bytes`, `B` is 125. Without `--lines`, `N` is 64000000. Both options can stand before or after `FILE`, in any order.
- **AC-5**: `generate-log --help` and `generate-log -h` print a usage text to stdout and exit with code 0. The text contains `--lines`, `--line-bytes`, `FILE` and both defaults, `64000000` and `125`.

Refusing. In each case the exit code is 1, stdout is empty, and the first line of stderr contains the words given here:

- **AC-6**: If `FILE` exists already, it stays as it was, and stderr contains its path. This covers a regular file, a folder, and a symbolic link, also one whose target does not exist. That target is not created.
- **AC-7**: Wrong arguments create no file:

  | Arguments | stderr contains |
  | --- | --- |
  | no `FILE` | `FILE` |
  | a second `FILE` | the second path |
  | an unknown option, `--size 5 FILE` | `--size` |
  | an option without its value, `FILE --lines` | `--lines` |
  | a value that is not a whole number: `1.5`, `-1`, `ten`, or more than `u64::MAX` | the option and the value |
  | `--line-bytes 0` | `--line-bytes` |
  | `N × B` is more than `u64::MAX` | `too large` |

- **AC-8**: If `FILE` cannot be created because its folder does not exist, stderr contains its path.

## Test plan

All tests are integration tests in `crates/skylog-core/tests/`, in a new file. They run the command through `env!("CARGO_BIN_EXE_generate-log")` and write into temporary folders.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | Several `N` and `B`, with files larger than 10 MB among them |
| AC-2 | integration | Every row of the table as literal text. Then compare every line of some files of 1,000 lines or more with `SyntheticLog`, with `B` below, at and above the length of the text (88 to 94 bytes in the first 200,000 lines). Also one line of 5 MB |
| AC-3 | integration | |
| AC-4 | integration | Default of `--line-bytes` through a small `--lines`. The default of `--lines` would write 8 GB: check it only through AC-5, the bench proves the rest |
| AC-5 | integration | |
| AC-6 | integration | All four cases: file, folder, link to a file, link to nothing |
| AC-7 | integration | Every row and every value. Check that the folder is still empty |
| AC-8 | integration | |

No test runs the benches or writes more than 100 MB.

## Constraints and notes

The command:

- It is a binary named `generate-log` in `crates/skylog-core`, for development only. It never becomes part of the app.
- Run it with `cargo run --release -p skylog-core -- FILE`.
- A second binary in the workspace makes a plain `cargo run` fail with "could not determine which binary to run". `default-run = "skylog"` in `crates/skylog/Cargo.toml` solves it. `cargo run -- --help` and `cargo run --features driver -- --help` from the repository root must still print the usage of skylog. Checked by hand.
- Everything public in `skylog-core` stays as it is, the text of `SyntheticLog` included.
- Its memory use does not grow with `N` or `B`.
- If writing fails halfway, for example on a full disk, it prints the error and exits with code 1. The unfinished file may stay.

The benches, checked in review and by hand, not by tests:

- They are in `crates/skylog-core/benches/`, use `criterion`, and run with `cargo bench -p skylog-core`.
- They use the file that `generate-log` writes without options: 64M lines, 8,000,000,000 bytes. It is kept in cargo's target folder (`CARGO_TARGET_TMPDIR`) for the next run, and made again if it is missing or has another size.
- Three measurements:
  1. `FileLog::open` on the whole file, with the file in the RAM cache.
  2. 100 lines in a row from a random place, like jumping to it. The places are the same in every run.
  3. The same 100 lines again and again, like redrawing a screen.
- `cargo bench -p skylog-core -- --save-baseline NAME` and `-- --baseline NAME` work, for comparing before and after spec 2. For this, switch off the default bench harness of the library and the binary (`bench = false`).
- `cargo test --workspace --locked` must not run them or make the 8 GB file.

Run `cargo bench -p skylog-core` once when the code is finished, on a machine with 10 GB of free disk space, and update the docs:

- PLAN.md, "Evidence": the three results.
- PLAN.md, "Line index": the index takes about 8 MB for 64M lines, not 4 MB, because each entry holds a line number and an offset. This is accepted: the limit for the whole app is 200 MB.
- AGENTS.md, "Speed": `cargo bench -p skylog-core`, its 0.5 s limit for opening, the 8 GB it leaves in `target/`, and `generate-log` with the two files M2 needs: the default, and `--lines 1 --line-bytes 100000000`.

Measured before this spec, with throwaway code in a release build on an M4 Max, on a cached file of 64M lines of 125 bytes: `open` took 0.10 s, 100 lines from a random place 0.27 ms, the same 100 lines again 0.05 ms. Results far from these mean that something is wrong with the bench.

Dependencies allowed:

- `criterion` 0.8 as a dev-dependency of `skylog-core`, with `default-features = false` and `cargo_bench_support`. It is already in `Cargo.lock` through gpui, so no new package is added. The coder adds it and updates `Cargo.lock`.
- Nothing else. Arguments are parsed by hand, as in the app.

## Open questions

None.
