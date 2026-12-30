---
id: M9-4
title: The release for Linux, its files in the draft, the README and the benches
status: implemented      # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: PLAN.md, milestone M9
---

## Problem

Since spec M9-3, CI builds a `.tar.gz` and an AppImage of Skylog for Linux, but they stay with the run that made them: a release has only the zip for the Mac. The README tells of the Mac alone, with Cmd for every key and paths under `~/Library`. Nobody has measured Skylog on Linux, and the licenses file leaves out a file of KDE that the Linux build has code from.

## Goal

`scripts/draft-release.sh` puts the four files for Linux into its draft, beside the zip. The README tells a person on Linux how to get Skylog and how to use it, with numbers measured on Linux.

This is the fourth and last spec for milestone M9. It comes after spec M9-3 is on `main`.

## Non-goals

- The AUR. The AUR takes no new accounts now, see Constraints and notes, so `skylog-bin` is a spec of its own, later. No page tells of it.
- `.deb`, `.rpm`, Flatpak, Snap, and Arch's own list of packages.
- Signing anything for Linux, and a file of checksums in the release.
- Any change to the app, to `scripts/make-linux.sh`, to `scripts/try-linux.sh`, or to the downloads themselves.
- Making anything faster, and a new bench. The one change to a bench is the font of that of `skylog` on Linux, see Constraints and notes. If one of the eight numbers of AC-9 misses its limit, stop and say so. Another number that misses a limit goes into PLAN.md and stops nothing.
- Publishing a release, and running `scripts/draft-release.sh`: the user does that.
- Whether the notice of AC-7 is all that the LGPL asks: the user judges that before 0.2.0 is published.

## Acceptance criteria

A **version** is as in spec M8-3: three numbers, such as 1.2.3. The **Linux files** of a version are these four: `Skylog-VERSION-linux-x86_64.tar.gz`, `Skylog-VERSION-linux-x86_64.AppImage`, `Skylog-VERSION-linux-aarch64.tar.gz` and `Skylog-VERSION-linux-aarch64.AppImage`. A **commit** is the full hash, 40 hex digits. A **section** and the **head** of README.md are as in spec M8-4. A **part** of a section is what follows a heading that starts with `### `, up to the next heading.

The workflow:

- **AC-1**: `workflow_dispatch` of `.github/workflows/linux-downloads.yml` has a second input, `commit`, which is not required. Every `actions/checkout` of the workflow has `ref: ${{ inputs.commit }}`, so a run with it builds and tries that commit, and one without it is as before. The workflow has a `run-name` with `inputs.version` and `inputs.commit` in it: a run that was given both has the title `Linux downloads VERSION COMMIT`. Only a run shows the title. AC-17 to AC-19 of spec M9-3 hold on.

Getting the Linux files, `scripts/get-linux-downloads.sh VERSION COMMIT FOLDER`. It runs on macOS and on Linux:

- **AC-2**: It refuses, with a message on stderr, without a call of `gh workflow run`, and with the folder as it was: any number of arguments but three, a first one that is no version (exit code 2, `three numbers`), a second one that is no commit (exit code 2, `commit`), and when `gh auth status` fails (exit code 1, `gh auth login`).
- **AC-3**: Otherwise it starts `linux-downloads.yml` for that version and commit, waits for the run it started, and gets the two artifacts of that run. When the run has passed and the artifacts have the four Linux files, these are in the folder, which it makes if it is not there. It ends with exit code 0, and the last four lines on stdout are the paths of the four files. What else the folder had stays. A run of the same title that was there before the script started is never taken for its own.
- **AC-4**: It ends with exit code 1, a message on stderr that has the text of the table, and a folder that has none of the four files of this version that it did not have before:

  | When | The message has |
  | --- | --- |
  | `gh workflow run` fails | `did not start` |
  | No run with that title comes within 60 looks | `did not start` |
  | The run fails | `failed`, and `https://github.com/skyaktech/skylog/actions/runs/` with the number of the run |
  | The artifacts cannot be downloaded | `artifacts` |
  | One of the four files is not in the artifacts | the name of that file |

The draft, `scripts/draft-release.sh VERSION`:

- **AC-5**: After its checks, which are those of AC-9 of spec M8-3, it gets the Linux files of the version, for the commit of `HEAD`, with `scripts/get-linux-downloads.sh`. `gh release create` then has the zip and the four Linux files, in one call. All else of AC-10 to AC-12 of spec M8-3 holds on, also for the version `0.0.0`.
- **AC-6**: If the Linux files cannot be got, it ends with an exit code that is not 0 and a message that has `Linux`, without a call of `gh release create`.

The licenses:

- **AC-7**: `THIRD-PARTY-LICENSES.txt` has a notice for the one file of `wayland-protocols-plasma` that the Linux build has code from. It names `wayland-protocols-plasma`, `blur.xml`, `Martin Gräßlin`, `Marco Martin` and `LGPL-2.1-or-later`, and after it stands the text of the GNU Lesser General Public License, version 2.1, with its lines `GNU LESSER GENERAL PUBLIC LICENSE` and `Version 2.1, February 1999`. `scripts/licenses.sh` writes it, as all of that file. The list of licenses that a crate may name, of spec M9-3, AC-4, stays as it is.

The benches:

- **AC-8**: `scripts/bench-linux.sh [ARGUMENT...]` runs `cargo bench` with its arguments in a container that has the GPU of the machine, and shows what that prints. Before the benches it prints one line that starts with `GPU: ` and has the name Vulkan gives the device. It refuses, with exit code 1 and without running a bench: a machine without `docker` in `PATH` (the message has `docker`), one without a file `/dev/dri/renderD*` (the message has `GPU`), and one where Vulkan in the container has only a device that draws in software (the message has `software`). It writes nothing that git sees. Only a run shows the last refusal and the benches.
- **AC-9**: `How fast it is` of README.md has two tables. The first is that of spec M8-4, AC-6, for the Mac, with its numbers as they are. The second has the same columns and the same eight rows with the same limits, for Linux: each cell under `Skylog` is a number, a space and `ms` or `s`, and is not above its limit. Before each table a line has `Measured on`, with a date and the machine: before the second it names `Linux`, the processor and the graphics.

The README:

- **AC-10**: The sentence of the head that says what Skylog is names the Mac and Linux. The sections are those of spec M8-4, AC-3, in that order. README.md has the word `cargo` only in `Build it`, and nowhere `AUR`.
- **AC-11**: `Download it` has two parts, `On a Mac` and then `On Linux`. The first has what the section had before. The second says, before its first commands, what it takes: `x86_64` or `aarch64`, `glibc 2.39` or newer, as `Ubuntu 24.04` has it, and Vulkan, with the packages of `skylog_needs` in `scripts/try/run.sh` that are no driver in software: `libvulkan1`, `vulkan-loader` and `vulkan-icd-loader`. It names `https://github.com/skyaktech/skylog/releases`. It then tells two ways, each with its commands in a block:
  - The `.tar.gz`: a line with `tar -xzf`, `-C ~/.local` and `--strip-components=1`. It says that Skylog is among the apps after the next login, and why: `~/.local/bin` has to be in `PATH`.
  - The AppImage: `chmod +x`. It says that a desktop shows no icon of Skylog for it unless a tool installs it, and names `--appimage-extract-and-run` for a system without FUSE.
- **AC-12**: `Open your logs` tells of Linux too: `Open With` in the file manager, and the command, which is the same. What it says of Finder and the Dock stays.
- **AC-13**: `Use it` says, after its table of keys, that on Linux `Ctrl` is where the table has `Cmd` and `Alt` where it has `Option`, that `F6` goes to the other pane, and that the menus are in the window and are opened by the mouse.
- **AC-14**: `Session` names `~/.local/state/skylog/session.json` and `XDG_STATE_HOME` for Linux. `Highlighters` names `~/.config/skylog/highlighters.json` and `XDG_CONFIG_HOME`. The paths of macOS stay.
- **AC-15**: `Limits` has the six limits of spec M8-4, AC-11, and one item more for each limit of `Limits on Linux` of PLAN.md: now one, with the words `No key opens the menus`.
- **AC-16**: `Build it` has two parts, `On a Mac` and then `On Linux`. The first has what the section had before. The second says, before its first commands, what is needed: the five packages that CONTRIBUTING.md names for Ubuntu, and `rustup`. Its commands have `git clone https://github.com/skyaktech/skylog.git` and `cargo build --release`.

The other words:

- **AC-17**: `.github/release-notes.md` says what Linux it takes, with `glibc 2.39`, and names the two ways: the `.tar.gz` and the AppImage. What it says of the Mac stays.
- **AC-18**: `Make a release` of CONTRIBUTING.md says that the draft has the files for Linux, and that the script waits for CI to build and try them. `Before publishing a draft` asks to try a Linux file of the draft on a Linux. `Speed` of AGENTS.md names `scripts/bench-linux.sh`.

## Test plan

All tests are in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `linux_release_`, but for the changes to existing tests that this plan names. No test talks to GitHub, starts a container, or measures anything.

- **Stand-ins**: first in `PATH`, as in `release_stand_ins.rs` of spec M8-3, each notes its calls. One for `gh` answers the calls of "How the script talks to GitHub" below: its `run list` prints what the test has set for before and for after `workflow run`, its `run watch` ends with the code the test sets, and its `run download` copies files of the test into the folders of the two artifacts. `POLL_SECONDS=0` in every test.
- **A Linux file in a test**: any small file with that name. The script reads none of them.
- **The workflow, the scripts and the pages as text**: read as files.
- **Tests only for macOS**: those of `scripts/draft-release.sh`, in `release_draft.rs`, and those of `readme_command.rs`. They have `#[cfg(target_os = "macos")]`, as spec M9-1 asks, so the gates on Linux neither build nor run them: `scripts/confirm-gates.sh` on a Mac proves them before the merge. Every other test of this spec runs on both systems.
- **Changes to tests of spec M8-3**: the `gh` of the tests of `draft-release.sh` learns the calls below. `m8_3_ac10_a_draft_is_made_and_then_tried` asks for the five files in `gh release create`. Nothing else of them changes.
- **Changes to tests of spec M8-4**: the two of AC-6 hold for the first table, and new ones for the second. The two of AC-8, in `readme_command.rs`, run the blocks of the part `On a Mac` only, as before without the one that has `brew install`. Those of AC-7 and AC-12 look at the part `On a Mac`.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | unit | The input, that it is not required, `ref:` in each checkout, `run-name` with both inputs. The tests of spec M9-3, AC-17 to AC-19, pass as they are |
| AC-2 | integration | Each of them: the code, the text, no `workflow run` noted, the folder |
| AC-3 | integration | The call of `workflow run` with `--ref main`, `-f version=` and `-f commit=`. The four files and the four lines. A folder two levels down. A file that was there. A run of the same title from before, which is not watched |
| AC-4 | integration | Each row: the code, the text, the folder. For the second row a `run list` that never has the run: 61 calls of it are noted, one before the workflow is started and 60 after |
| AC-5 | integration, macOS | `get-linux-downloads.sh` is called with the version and the commit of `HEAD`. The five files in one `gh release create`. With `0.0.0` too |
| AC-6 | integration, macOS | A run that fails: the code, the text, no `gh release create` |
| AC-7 | unit | The five names and the two lines, in the file. The names stand before the text |
| AC-8 | integration, by hand | The first two refusals, with a `PATH` without `docker`, and with `DRI_FOLDER` as an empty folder of the test. `git status` after them. The rest: the coder, here |
| AC-9 | unit | Two tables. For each: the names, the eight rows, the limits, no number above its limit. `Measured on` before each, `Linux` before the second |
| AC-10 | unit | `Mac` and `Linux` in the sentence. No `AUR` in the file. The tests of spec M8-4, AC-3 and AC-10, pass as they are |
| AC-11 | unit | The two parts in their order. In `On Linux`: each word before the first block, the address, the two ways by their commands, `login`, `PATH`, `icon`, `--appimage-extract-and-run` |
| AC-12 | unit | `Open With` and `file manager` in a sentence that has `Linux`. The test of spec M8-4, AC-9, passes as it is |
| AC-13 | unit | After the table: a sentence with `Linux`, `Ctrl`, `Cmd`, `Alt` and `Option`. `F6`. `menus` and `mouse` |
| AC-14 | unit | The two paths and the two variables, each in its section. The two paths of macOS |
| AC-15 | unit | Seven items. The test of spec M8-4, AC-11, passes as it is or with the number of items changed |
| AC-16 | unit | The two parts in their order. In `On Linux`: the five packages and `rustup` before the first block, the two commands |
| AC-17 | unit | `glibc 2.39`, `.tar.gz`, `AppImage`. The test of spec M8-5 for the notes passes as it is |
| AC-18 | unit | `Linux` in `Make a release` and in `Before publishing a draft`. The sentence of AGENTS.md. The test of spec M8-5 for the place of `update-tap.sh` passes as it is |

No test has a timing limit. No test writes more than 1 MB.

## Constraints and notes

How the scripts are called, so that tests and code agree:

```text
scripts/get-linux-downloads.sh VERSION COMMIT FOLDER

scripts/bench-linux.sh [ARGUMENT...]

  DRI_FOLDER   where the GPU is looked for, for tests (default: /dev/dri)
```

How the script talks to GitHub. `get-linux-downloads.sh` makes these calls of `gh`, and no others. Flags that are not named here are free:

| Call | For what |
| --- | --- |
| `gh auth status` | AC-2 |
| `gh run list --workflow linux-downloads.yml --json databaseId,displayTitle` | Before it starts the workflow, for the runs that are there already. After it, once every `POLL_SECONDS` seconds, 5 without the variable, until it prints a run with the title `Linux downloads VERSION COMMIT` and a `databaseId` that was not there before. It prints a JSON list, as `[{"databaseId":7,"displayTitle":"Linux downloads 1.2.3 0123…"}]` |
| `gh workflow run linux-downloads.yml --ref main -f version=VERSION -f commit=COMMIT` | It starts the workflow as `main` has it, for the commit |
| `gh run watch ID --exit-status` | It waits. The code is 0 only if the run passed |
| `gh run download ID --name linux-x86_64 --name linux-aarch64 --dir DIR` | Each artifact comes as a folder of its name in `DIR` |

What was found for this spec, at commit a555119, on 2026-12-30:

- **The AUR.** It takes no new accounts: `https://aur.archlinux.org/register` says that registration is paused for a wave of automated accounts. Arch's report for October 2026 says so first, and that for November says it opens again "when it's ready". Without an account nobody can push `skylog-bin`, and a name cannot be held. The name was free on that day, in the AUR and in Arch's own list. What was decided for it stays for the later spec: the package takes the `.tar.gz` of the release, leaves out `lib/skylog`, and uses the libraries of Arch.
- **The GPU of this machine.** It has Intel Graphics, of an Intel Core Ultra 7 265, as `/dev/dri/renderD128`, and no driver of Vulkan on the host. A container of `archlinux:latest` started with `--device /dev/dri`, with `vulkan-intel` and `vulkan-icd-loader`, sees it: `vulkaninfo` tells `Intel(R) Graphics (ARL)`, `PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU`. Whether `cargo bench -p skylog` runs there was not tried. If it takes a display, give it one that no screen shows, as `scripts/look-linux.sh` does.
- **The file of KDE.** gpui uses `wayland_protocols_plasma::blur` and no other part of that crate. Its code is made from `plasma-wayland-protocols/src/protocols/blur.xml`, which says `SPDX-FileCopyrightText: 2015 Martin Gräßlin`, `SPDX-FileCopyrightText: 2015 Marco Martin` and `SPDX-License-Identifier: LGPL-2.1-or-later`. The crate itself says MIT. Arch has the text of the license as `/usr/share/licenses/spdx/LGPL-2.1-or-later.txt`, in the package `licenses`. It goes into the repository as a file, so that `scripts/licenses.sh` needs no network for it and gives the same on a Mac.
- **By hand, with spec M9-3**, on Ubuntu 26.04 on aarch64: unpacked into `~/.local`, Skylog was among the apps only after a login. An AppImage had the icon of any program in the dock. On Debian and Fedora, Skylog did not start in the trial without the loader of Vulkan and a driver. The trial passes on `archlinux:latest` with both files.

Where the eight numbers of AC-9 come from: the table of spec M8-4, "Where the eight numbers come from", with `scripts/bench-linux.sh` in place of `cargo bench`, on this machine. Each is the median that the bench prints, rounded to two digits that count. The files of the benches are written to `target/tmp/` on the first run: 8 GB, and a line of 100 MB.

The font of the bench of `skylog`. `crates/skylog/benches/scroll.rs` asks for `Menlo`, which Linux does not have, so gpui draws with `DejaVu Sans`. That font is not of a fixed width, as the app's font always is, and row 7 then took 9.0 and 8.8 ms on this machine, against 8.3 ms. With `DejaVu Sans Mono` it took 3.2 ms, in one run. So on Linux the bench asks for `DejaVu Sans Mono`, in all its groups. On macOS it stays `Menlo`, and the numbers of the Mac hold. The image of `scripts/bench-linux.sh` has that font. This is the one change to a bench.

Measured by the user on another machine, as a second look, and not for the README: on 2026-12-30, at commit a555119, with `cargo bench` and `DejaVu Sans Mono` in place of `Menlo`. AMD Ryzen 9 7900X, NVIDIA GeForce RTX 3090 Ti, Ubuntu 24.04 in a container of Docker.

| Row | There | Limit |
| --- | --- | --- |
| 1 | 19 ms | 100 ms |
| 2 | 0.34 s | 0.5 s |
| 3 | 0.82 s | 1 s |
| 4 | 0.40 s | 1 s |
| 5 | 0.052 ms | 8 ms |
| 6 | 0.16 s | 1 s |
| 7 | 2.4 ms (CPU 1.79 ms and GPU 0.59 ms) | 8.3 ms |
| 8 | 0.020 ms | 5 ms |

Over a limit there, and no row of the README: `colored`, the file of 2 KB lines by a page, 10.0 ms against 8.3 ms, and the first 400 columns of the line of 100 MB in a newly opened log, 62 ms against 50 ms.

Notes:

- The workflow as `main` has it starts the run, and the run checks out the commit. So a release needs this spec on `main` first, and a trial with `0.0.0` from a branch uses the scripts of that branch with the workflow of `main`.
- `inputs.commit` goes only into `with:` of a step and into `run-name`, never into a line of a shell.
- The Linux files of a draft are those that CI has tried in the containers of five systems, in the same run: `get-linux-downloads.sh` takes them from that run and no other.
- The same three actions at the same commits as in spec M9-3. No other action. No new dependency of any crate. All new scripts are bash and pass `bash -n`. What runs only in a container may be another language, as `scripts/try/picture.py`.

Checked in review and not by tests:

- No workflow can write to a release: only a person can, from their Mac.
- The messages tell a person what to do next.
- The README reads as one page for both systems, and says nothing of Linux that was not seen.

When the code is finished, the coder does this, on this machine, and gives what was seen in the final answer:

- **The numbers.** With nothing else busy on the machine: the three benches of `skylog-core` and that of `skylog`, through `scripts/bench-linux.sh`. Those of `skylog-core` are done, and their numbers hold. That of `skylog` runs again, with the new font. Write the eight numbers into the second table, with the date, the processor, the graphics and the Linux. Give all eight beside their limits. If one of the eight is above its limit, or the bench of `skylog` cannot use the GPU, stop and say so: the README does not get a number that was not measured. A number that is no row of the README and is above its limit goes into PLAN.md and into the final answer, and stops nothing.
- **The licenses.** `scripts/licenses.sh`, in a container if the Mac's tools are missing here, as for spec M9-3.
- Never run `scripts/draft-release.sh`.

Then update the docs:

- README.md, `.github/release-notes.md`, CONTRIBUTING.md and AGENTS.md: as AC-9 to AC-18 tell. `Report a bug` of CONTRIBUTING.md asks for the Linux and its desktop too. `Where things are` names the new scripts.
- PLAN.md: under "Evidence", what was measured on Linux: every median of the four benches, the machine, the commit, and how it was run. After it the eight numbers of the other machine, with the two that are over a limit there. `Speed` of AGENTS.md says which font the bench of `skylog` has on Linux. The row of M9: that the release is done with this spec, without the AUR, and what is left for the user, below. The decision `Linux by hand`: where the frame benches ran. The decision `Linux downloads`: that the Mac puts the Linux files into the draft, and that `skylog-bin` waits until the AUR takes accounts again.

Left for the user, and the final answer says so. The day of the release of 0.2.0:

1. The version 0.2.0 in `Cargo.toml`, by a pull request.
2. `scripts/draft-release.sh 0.2.0` on the Mac. It waits for CI to build and try the Linux files.
3. Try a Linux file of the draft in the VM. Publish the draft.
4. `scripts/update-tap.sh 0.2.0`. Wait until CI has installed it.

## Open questions

None.
