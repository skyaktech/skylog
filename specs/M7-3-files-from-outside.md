---
id: M7-3
title: Files from the command line and by a drop, each in a tab
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/7
---

## Problem

`skylog a.log b.log` fails: only one file can be named. A file dragged from Finder onto the window does nothing. Both are how logs get to a viewer when they are not chosen in its own dialog.

## Goal

`skylog` takes any number of files and opens each in a tab. Files dropped on the window get tabs as if they were chosen with Cmd-O, and the window shows where they will land while they are dragged over it. However files are asked for, and however fast one after the other, their tabs come in the order asked, and no file gets two tabs.

This is spec 3 of 3 for milestone M7.

## Non-goals

- A second `skylog` that hands its files to one that runs already: spec M7-4. Until then each start is an app of its own.
- A double click on a file in Finder, and a drop on the icon in the Dock: they need the app bundle of M8.
- A drop on a pane that opens the file in that tab, and a drop on the bar that says where the tab goes.
- Folders, which get the dialog `Cannot open` as today, and patterns: the shell expands those.
- `-` for the standard input, and `FILE:LINE`.
- Dragging anything out of the window, or a tab to another place.
- One dialog for several files of Cmd-O or of a drop that cannot be opened: AC-9 of spec M7-1 stays.

## Acceptance criteria

Tabs, the **tab in front** and an **empty** tab are as in spec M7-1. The **session**, to **keep** it and a **start** are as in spec M7-2.

Files are **dragged over the window** from the event that tells they entered it until they are dropped or leave it. In a test these are `FileDropEvent::Entered` with the paths, `Pending`, and then `Submit` for a drop or `Exited`.

The command line:

- **AC-1**: `args::parse` takes any number of files. None is `Start::Empty` and one is `Start::File`, as before this spec. Two or more are `Start::Files` with all of them in the order given, also a path that is given twice. Options may stand before, between and after the files: `a.log --no-session b.log` has both files and `session` as `false`.
- **AC-2**: After an argument `--`, every argument is a file, also one that starts with `-`: `-- -x.log --help --no-session` is `Start::Files` with these three and `session` as `true`. A `--` with nothing after it changes nothing.
- **AC-3**: `--lines` and `--bench` with any number of files fail as with one, with the messages of today. The message `only one file can be opened` is gone. All other mistakes are explained as today.
- **AC-4**: The usage text is:

  ```text
  Usage: skylog [--no-session] [--] [FILE...]
         skylog [--lines N] [--bench SECONDS]

    FILE              a log file to open, each in a tab of its own
    --lines N         show a generated log of N lines (default 1000000000)
    --bench SECONDS   scroll a generated log by itself, print frame times, then quit
    --no-session      start without the tabs of last time, and keep none
    --                what follows is a file, also if it starts with '-'
    --help            show this text
  ```

A start with files:

- **AC-5**: A window that opens with `Start::Files`, in an app that keeps no session, has one tab for each file, in the order given, and the last one in front. Each tab is clean, as in AC-7 of spec M7-1. The order does not depend on which file is opened first: with the huge file of spec M1-2 first and a file of one line second, the tabs are in this order.
- **AC-6**: A file that is given twice gets one tab, at the place of its first. This holds also for another path to the same file, such as a link to it. If it is the last one given, its tab is in front.
- **AC-7**: A file that cannot be opened gets no tab, and the others get theirs. The tab in front is that of the last file given that could be opened. For one such file the window shows the dialog `Cannot open` of spec M2-1, and for more the one dialog `Cannot open 3 files` of AC-18 of spec M7-2, with their number and a line for each. If no file could be opened, the window has one empty tab.
- **AC-8**: In an app that keeps a session, a start with files has the tabs of the session, in their order, and after them a tab for each file given that the session does not have, in the order given. A file that the session has stays in its tab, with what that tab has. The tab in front is that of the last file given that could be opened, and the one the session had in front if none could. Files of both that cannot be opened are told in one dialog, as in AC-7, and are out of the session.
- **AC-9**: The session then has all these tabs, as in AC-6 of spec M7-2, and the next start without files brings them back.
- **AC-10**: After a start with files the keys are in the upper pane of the tab in front, and in the window if it has no tab with a file.

A drop:

- **AC-11**: Files dropped on the window are opened as if they were chosen with `Open…`, in the order the drop gives them: AC-6 to AC-9 of spec M7-1 hold for them. So each gets a new clean tab at the end, the first one the tab in front if that is empty, the last one is in front, a file that a tab already has brings that tab to the front, and one that cannot be opened gets the dialog `Cannot open`.
- **AC-12**: It does not matter where in the window they are dropped: on a pane, on the bar of tabs, on the filter bar and its field, on the find bar, on the status bar, and in a window without a file. No field gets text from a drop.
- **AC-13**: While files are dragged over the window, it shows `main_view::DROP_ZONE` over all of its content, from edge to edge, with the text `Drop to open in new tabs`. It is gone in the frame after they are dropped or leave. It moves nothing: every pane has the same `Frame` with it as without.
- **AC-14**: While a dialog of the app is open, a drag shows no `DROP_ZONE`, and a drop opens nothing and changes nothing in the dialog.
- **AC-15**: After a drop the keys are where they are after `Open…` with the same files: in the upper pane of the tab in front, if a file was opened or a tab came to the front.
- **AC-16**: A dropped file is in the session as any other tab.

The order:

- **AC-17**: Files that are asked for while others are still being opened come after them: their tabs are in the order of the asking, and the last one asked for that could be opened is in front. This holds for every way to ask: `open_in_tab`, `Open…`, a drop and a start. Two calls of `open_in_tab` in the same frame, the first with the huge file and the second with a file of one line, give the tabs in this order with the second in front.
- **AC-18**: No file gets two tabs that way: two calls of `open_in_tab` with the same path in the same frame give one tab, and so do two drops of the same file with no frame between them.
- **AC-19**: Files asked for while the tabs of a session still come back, by a drop or by `open_in_tab`, get their tabs after those of the session, and the last of them is in front. One of them that the session has gets no second tab: its tab is in front, with what the session has for it.
- **AC-20**: A tab that closes, and a window that closes, while files are still being opened for it: nothing panics, and no tab comes for a window that is gone.

## Test plan

Tests of AC-1 to AC-4 are with the tests of the arguments, `args.rs` and `cli.rs` of the suite. All others are headless, in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `outside_`.

- **Tests of earlier specs**: they stay as they are, but for two that tell of what this spec takes away, AC-2 of spec M2-1: `cli::ac2_a_second_file_fails_and_says_why`, and the line `a.log b.log` in `args::ac2_new_mistakes_are_explained`. Remove these two. Change nothing else in them.
- **A start**: `app::open` with `Options` that have `Start::Files`, as the `session_*` modules do with `Start::File`. `app::keep_session` only where a criterion names a session.
- **A drop**: the three events through `window.dispatch_event`, as `Ui::click_at` sends a press, with a frame between them where the criterion does not say otherwise. `ExternalPaths` is made from the paths by `collect`.
- **The same frame**: both calls in one `update` of the window.
- **What a tab shows**: through the helpers of today, which read the tab in front.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | unit | Two and five files. The same path twice. `--no-session` at each place among three files |
| AC-2 | unit | The example. `a.log -- -b.log`. `--` alone, and after one file: `Start::Empty` and `Start::File` |
| AC-3 | unit | `a.log b.log --lines 5`, `--bench 3 a.log b.log`. The real binary with `--follow a.log b.log`: exit code 1 and the message of today |
| AC-4 | unit | `USAGE` against the text, and what the real binary prints for `--help` |
| AC-5 | headless | Three files: `tab_titles`, `front_tab`, no chips and no marks in each. The example |
| AC-6 | headless | `a b a`: two tabs, the first in front. `a link-to-a b`: two tabs, `b` in front |
| AC-7 | headless | The second of three is not there. The last of three is a folder: the second is in front. Two of three: the title and the lines. All three |
| AC-8 | headless | A session of `a b c` with `b` in front and chips on `a`. A start with `d a`: tabs `a b c d`, `a` in front with its chips. A start with `d` and one that is not there, and `c` removed meanwhile: one dialog with two lines, `d` in front |
| AC-9 | headless | The session file after AC-8. A third start without files |
| AC-10 | headless | A key of the pane right after the start. All files missing: Cmd-O works once the dialog is closed |
| AC-11 | headless | One file on an empty window. Three files on a window with a tab that has chips: those stay. A file that a tab has, scrolled before. A path that is not there among two |
| AC-12 | headless | A drop at the middle of each of them. The text of the filter field and of the find field after it |
| AC-13 | headless | The bounds of the zone against the window, its text. After `Exited`, and after `Submit`. `Frame` of both panes of a split log, before and with it |
| AC-14 | headless | `Go to Line`, `Highlighters` and a `Cannot open` dialog: `tab_count`, the dialog still there with its text |
| AC-15 | headless | The keys were in the filter field: a key of the pane after the drop. One path that is not there, by a drop and by Cmd-O, the dialog closed: the same has the keys |
| AC-16 | headless | `app::keep_session`, a drop, the file after `Ui::settle` |
| AC-17 | headless | The example. Three calls. A drop of two files and Cmd-O with one before the next frame |
| AC-18 | headless | Each of the two. The same file by its path and by a link |
| AC-19 | headless | A session of three files, one of 20,000 lines. A fourth file and the second: by `open_in_tab` in the update that follows `app::open`, and by a drop in the first frame, while `tab_count` is still 1 |
| AC-20 | headless | `open_in_tab` with the huge file and Cmd-W in the same frame. `remove_window` right after a drop of three files |

No test has a timing limit. No test writes more than 20 MB.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// args.rs
pub enum Start {
    Empty,
    File(PathBuf),
    /// Two files or more, in the order they were given.
    Files(Vec<PathBuf>),
    Generated { lines: u64 },
}

// main_view.rs
pub const DROP_ZONE: &str = "drop-zone";
```

- `Start::File` stays for one file, so that what builds it today stays as it is. `args::parse` never gives `Start::Files` with fewer than two, and `app::open` takes one with one path as `Start::File` and with none as `Start::Empty`.
- `FileDropEvent` and `ExternalPaths` are those of gpui, which `gpui_kit` gives on. No new dependency.
- Paths that are not absolute are those of the folder skylog was started in, as today.
- The two findings of the review of spec M7-1 end here: tabs in the order the files finished, and two tabs for one file from two calls.
- Check that the text fields of gpui-kit take no drop of files for themselves.
- `LogView` stays plain gpui and knows nothing of drops.
- The menus keep their items.

Checked in review and not by tests:

- The UI thread never waits for a file: files are opened in the background also when their order is kept. A file that takes long to open holds back the tabs after it, not the window.
- While files are dragged over the window, a frame costs what it cost: the zone is drawn once per frame, and the panes are not laid out anew for it.
- After a drop, skylog is the app in front.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` against a baseline saved before the change. No bench may get more than 20 % slower.
- Look at the running app, with `HOME` set to a folder of its own. `skylog a.log b.log c.log` through the `driver` feature: a screenshot of the three tabs, in light and dark. Then with a session of two other files, and with one path that is not there.
- A drop needs a hand and a window on screen: drag two files from Finder onto the window, once on a pane and once on the bar of tabs, and look at the zone in light and dark. Say so if this could not be done: it is then left for the user.

Give what was seen in the final answer.

Then update the docs:

- README.md: the command line with several files and `--`. That files can be dropped on the window. Both in the section about tabs.
- PLAN.md: the row of M7: that the command line and the drop are done with this spec, and that a second `skylog` that hands its files to the first is left for spec M7-4.
- AGENTS.md, "Tests": how a test drops files.

## Open questions

None.
