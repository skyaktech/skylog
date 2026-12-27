---
id: M8-4
title: A README for users, and one name
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: PLAN.md, milestone M8
---

## Problem

README.md tells a developer how to run skylog with `cargo`. Someone who wants to look at a log finds no download, no word on what Mac is needed, no picture, and nothing on how fast it is. And the window says `skylog` under a menu bar that says `Skylog`.

## Goal

README.md is for a person who wants to use Skylog: what it is, how it looks, how fast it is, how to get it, and how to open logs with it. What a developer needs is in CONTRIBUTING.md. The app is named `Skylog` wherever it shows its name.

This is the fourth spec for milestone M8. It comes after spec M8-3 is on `main`. Skyed's README.md is the model: the repository `skyaktech/skyed`, which this Mac has beside this one as `../skyed`.

## Non-goals

- Homebrew in the README: spec M8-5 adds it to `Download it`.
- Publishing a release, making the repository public, and its description, topics and picture on GitHub: the user does that.
- What stays lowercase: the command `skylog`, its usage text, its messages on stderr that start with `skylog:`, and the folder `Application Support/skylog`.
- Writing the sections on tabs, the session, filter, find, marks, highlighters and follow anew. They stay, but for the name and the commands in them.
- A manual of its own, a web site, a video.
- A new bench, and making anything faster. If a number misses its limit, stop and say so.
- Any change to the icon.

## Acceptance criteria

A **section** of README.md is what follows a heading that starts with `## `, up to the next such heading. The **head** is what stands before the first one.

The name:

- **AC-1**: A window without a file has the title `Skylog`, and so has an empty tab. A generated log of 7 lines has the title `Skylog: 7 generated lines`.
- **AC-2**: The dialog for a file that is UTF-16 says `It is UTF-16, which Skylog cannot read yet.`

README.md:

- **AC-3**: The head starts with the picture `docs/icon.png`, shown 128 by 128, and then the heading `# Skylog`. The sections are these, in this order: `How fast it is`, `Download it`, `Open your logs`, `Use it`, `Tabs`, `Session`, `Filter`, `Find`, `Marks`, `Highlighters`, `Follow`, `Limits`, `Build it`, `Contributing`, `License`.
- **AC-4**: The head says in one sentence what Skylog is, has a list of at least five things it does, and shows a screenshot: a `<picture>` with `docs/screenshot-dark.png` for `(prefers-color-scheme: dark)` and `docs/screenshot-light.png` for everyone else.
- **AC-5**: In README.md and CONTRIBUTING.md, every link and picture that does not start with `https://` names a file of the repository. Every link of README.md that starts with `#` names one of its headings, as GitHub makes the address of a heading.
- **AC-6**: `How fast it is` has a table with the columns `What`, `Skylog` and `Limit`, and these eight rows with these limits, in this order. Each cell under `Skylog` is a number, a space and `ms` or `s`, and is not above its limit. The section says `Measured on`, with the date, the Mac and its macOS.

  | What | Limit |
  | --- | --- |
  | Open a log of 8 GB with 64 million lines, until its first 100 lines are read | 100 ms |
  | The same, until all of its lines are found | 0.5 s |
  | Filter it for a word that 24 million lines have | 1 s |
  | Filter it with a regular expression | 1 s |
  | Find the next match from any place in it | 8 ms |
  | Search all of it for what no line has | 1 s |
  | Draw one frame while scrolling, in a window of 2560 by 1440 | 8.3 ms |
  | Take in 100 lines that were added to a file of a million lines | 5 ms |

- **AC-7**: `Download it` says, before its first commands, that it takes a Mac with `Apple silicon` and `macOS 14` or newer, and names `https://github.com/skyaktech/skylog/releases`.
- **AC-8**: The commands of `Download it` give the command `skylog`. Run without `sudo`, with a folder of the test in place of `/usr/local/bin` and another in place of `/Applications`, where a bundle of `scripts/make-app.sh` is, they end with exit code 0, and `skylog --help` from the first folder then prints the usage text. In the README, every line that writes to `/usr/local/bin` starts with `sudo`, and no other line does.
- **AC-9**: `Open your logs` tells of `Open With`, of a drop on the icon in the Dock, and how Skylog becomes the app for every `.log`: with `Get Info` and `Change All`.
- **AC-10**: The word `cargo` is in README.md only in `Build it`. The commands of `Tabs` and `Session` start with `skylog`: `skylog server.log worker.log`, `skylog -- -odd-name.log` and `skylog --no-session server.log` are among them.
- **AC-11**: `Limits` has the six limits of `Limits in v0.1` of PLAN.md, each as an item of a list. They have these words: `UTF-16`, `lookaround`, `4 MiB`, `32`, `switched off`, `1,024`.
- **AC-12**: `Build it` says, before its first commands, what is needed: `Apple silicon`, `Xcode` and `rustup`. Its commands have `git clone https://github.com/skyaktech/skylog.git` and `scripts/make-app.sh`.
- **AC-13**: `Contributing` links to `CONTRIBUTING.md`. `License` links to `LICENSE` and to `THIRD-PARTY-LICENSES.txt`.

The pictures:

- **AC-14**: `docs/icon.png` is a PNG of 256 by 256 pixels. `docs/screenshot-light.png` and `docs/screenshot-dark.png` are PNGs of the same size, at least 1,600 pixels wide.

CONTRIBUTING.md:

- **AC-15**: It has these headings that start with `## `, in this order: `Report a bug`, `Build and check`, `How a change is made`, `Rules`, `Where things are`, `Make a release`. `Build and check` has the four commands of the table "Checks" of AGENTS.md, and `.skymill/gates.sh`. `Make a release` is as spec M8-3 left it.

## Test plan

All new tests are in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `readme_`.

- **Tests of earlier specs**: 18 lines in 11 files of the suite expect `skylog` as the title of a window or a tab, or at the start of `skylog: 7 generated lines` and `skylog: 1000 generated lines`. Change `skylog` to `Skylog` in these lines and nothing else: `main_view.rs` (4), `outside_order.rs` (1), `outside_start.rs` (2), `session_gone.rs` (1), `session_start.rs` (1), `session_ui.rs` (1), `tabs_bar.rs` (3), `tabs_close.rs` (1), `tabs_front.rs` (1), `tabs_open.rs` (1), `tabs_switch.rs` (2). One more line of `main_view.rs` expects the text of the dialog for UTF-16: there too, `skylog` becomes `Skylog`, as AC-2 says. The lines of `cli.rs` with `skylog: ` are messages of the command and stay.
- **The texts**: README.md, CONTRIBUTING.md, PLAN.md and AGENTS.md are read as files of the repository.
- **A section**: by its heading, as the criteria define it.
- **The commands of a section**: what stands in its blocks that start with ```` ```sh ````.
- **The size of a picture**: `sips -g pixelWidth -g pixelHeight`.
- **AC-8**: the bundle is made with `SKYLOG_BINARY` as `env!("CARGO_BIN_EXE_skylog")`. It is the only test of this spec that writes more than 1 MB: about 120 MB.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | A start without a file: `ui.title()` and the title of the tab. `--lines 7` |
| AC-2 | headless | A file that starts with the bytes `FF FE`: the text of the dialog |
| AC-3 | unit | The first two lines that are not empty. The list of sections against the headings found |
| AC-4 | unit | A sentence that ends with a period before the list. Five lines that start with `- `. The two files and the media query in the `<picture>` |
| AC-5 | unit | Both files. A link to `#tabs`, and one to a heading of two words |
| AC-6 | unit | The eight names and limits. The form of each number. Each number against its limit, with `s` as 1,000 `ms`. `Measured on` |
| AC-7 | unit | The three texts, before the first block of commands |
| AC-8 | integration | The example. Which lines start with `sudo` |
| AC-9 | unit | The four texts |
| AC-10 | unit | Every line with `cargo`. The three commands, and the first word of every command of the two sections |
| AC-11 | unit | Six items, and the six words |
| AC-12 | unit | The three needs before the first block, the two commands |
| AC-13 | unit | The three links |
| AC-14 | unit | The three files |
| AC-15 | unit | The headings. The four commands and the script |

No test has a timing limit. No test measures speed: the numbers of AC-6 are read, not measured.

## Constraints and notes

Decisions of the user, on 2026-12-27:

- The window and an empty tab say `Skylog`.
- The README has a table of measured numbers beside their limits, as Skyed's.
- The README shows a screenshot, in light and in dark.

What the README has, section by section:

- **The head**: the icon, the name, one sentence, the list, the screenshot. The list tells of: files of any size, usable while they are still read; filters as chips, with the lines that pass in a pane of their own; find; follow; marks, highlighters and the strip beside the scrollbar; tabs that come back at the next start; that it never changes a file.
- **`How fast it is`**: the table, how it was measured, and that the file was in the cache of macOS.
- **`Download it`**: what Mac it takes. The zip of the newest version from Releases, to open and move to Applications. That macOS asks once whether to open it, and that Apple has checked every release. Then the commands for `skylog`.
- **`Open your logs`**: from Finder, from the Dock, and from a terminal with `skylog a.log b.log`.
- **`Use it`**: the tables of keys and of the mouse of today, and what follows them.
- **`Tabs` to `Follow`**: as today. `cargo run --release --` becomes `skylog`, and `skylog` as the name of the app becomes `Skylog`.
- **`Limits`**: from PLAN.md.
- **`Build it`**: what is needed, then `git clone`, `scripts/make-app.sh`, and how to put the app into Applications.
- **`Contributing`** and **`License`**: one line each.

What is in `Develop` today, and what a developer needs else, goes to CONTRIBUTING.md.

Where the eight numbers come from. Each is the median that the bench prints, rounded to two digits that count:

| Row | Bench | What it prints |
| --- | --- | --- |
| 1 | `cargo bench -p skylog-core --bench file` | `open_in_background` until the first 100 lines are read |
| 2 | the same | `open_in_background`, then `wait` |
| 3 | `cargo bench -p skylog-core --bench filter` | A new scan of `INFO` to its end |
| 4 | the same | A new scan of the regex `worker-0\d.*user=7` to its end |
| 5 | `cargo bench -p skylog-core --bench search` | The next `INFO` from a random place, forward |
| 6 | the same | A text that no line has, forward through the whole log |
| 7 | `cargo bench -p skylog` | Group `scroll`, down by a page at 2560x1440: the time of the CPU and that of the GPU, added |
| 8 | `cargo bench -p skylog-core --bench file` | 100 lines appended, and `check()` until they are indexed |

Notes:

- The limits are those of AGENTS.md, "Speed". The files of the benches are in `target/tmp/` already: 8 GB, and a line of 100 MB.
- A window without a file, an empty tab and a generated log have their name from `TITLE` in `main_view.rs`. `app.rs` gives a new window the same word, until `MainView` names it.
- A test of spec M8-3 reads README.md too, and stays as it is: the README has none of `System Settings`, `right-click` and `Control-click`, in any case, with a hyphen or with a space. `Open With` and `Get Info` are in the `File` menu of Finder, and the README names them there.
- `docs/icon.png` is made with `ictool`, which comes with Xcode: `--export-image --platform macOS --rendition Default --width 256 --height 256 --scale 1`.
- No new dependency of any crate.

Checked in review and not by tests:

- The README promises nothing that Skylog does not do, and names no key that is not bound.
- No picture shows a path, a name or a file of the user's Mac.
- A person who has never seen the repository can follow `Download it` and `Build it` without a guess.

When the code is finished:

- **The numbers.** Close what else uses the Mac, run the three benches of `skylog-core` and that of `skylog`, and write the eight numbers into the table, with the date, the Mac and its macOS. Give all eight beside their limits in the final answer. If one is above its limit, stop and say so: the README does not get it.
- **The screenshots.** Through the `driver` feature, with a `HOME` of its own. A log made by `generate-log` at `/tmp/skylog-demo/server.log`, so that no path of the user shows. A window of 1,600 by 1,000 points with two tabs, a chip that includes and one that excludes, the lower pane with the lines that pass, a rule of the highlighters, and a mark. Once in light, once in dark. Look at both before they are committed.
- **The command.** With the bundle of `scripts/make-app.sh` in a folder that stands for Applications, make the command as the README says, and start `skylog a.log` through it. Then `open -a` that bundle with `b.log`. Say whether `b.log` came to the one that runs. If macOS started a second one, a start through a link is not the app to macOS: the README then gives a script of two lines that starts the binary by its full path, in place of the link, and the final answer says so. AC-8 holds for both.
- **Left for the user**, and the final answer says so: the description, the topics and the picture of the repository on GitHub, and making it public.

Then update the docs:

- PLAN.md: the row of M8: that the README and the name are done with this spec, and that Homebrew is left for spec M8-5.
- AGENTS.md, under "Layout" or in a section of its own: README.md is for users and has `cargo` only in `Build it`. What a developer needs goes to CONTRIBUTING.md or to AGENTS.md. A spec that changes what a user sees updates README.md with `skylog` as the command and `Skylog` as the name.

## Open questions

None.
