---
id: M7-2
title: Bring back the tabs of last time, with chips, marks and places
status: implemented  # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/7
---

## Problem

Every start of skylog is an empty window. The files of yesterday must be opened again one by one, their chips typed again, and the marks are gone.

## Goal

skylog keeps the session of its window in a file, and a start brings it back: the tabs with their files, in their order, each with its chips, its mode, `Follow`, its marks and the place of its panes, and the window where it was. A file that is gone is left out and named, and a file that was cut or written anew comes back without marks. Nothing of this can keep the app from starting.

This is spec 2 of 3 for milestone M7. More than one path on the command line, and dropped files, follow.

## Non-goals

- The selection, the sideways place, the text in the filter field, the find bar, and the border between the panes.
- What the chips found: every chip scans again.
- More than one window: a session is that of one window. With several, it is that of one of them.
- Keeping a file in the session that is gone, for when it comes back.
- A way in the app to switch the session off, to clear it, or to name sessions.
- Reading the session file again while skylog runs. Two skylogs that run at once: the one that saves last wins.
- A window that would come back outside of every screen: where the system puts it.
- Starting each tab only when it is first shown.

## Acceptance criteria

Lines have the numbers on screen, counted from 1. Tabs, the **tab in front** and an **empty** tab are as in spec M7-1, the **upper** and the **lower pane**, **split** and **in place** as in spec M3-3. A **fresh window** and **show the same** are as in spec M5-3.

The **session** of a window is: its size and where it is on the screen, its tabs with a file, in their order, and which of them is in front. For each tab: the path of its file, its chips in their order, each with its text, whether it includes or excludes, `Regex`, `Match case`, on or off and its color, the mode, `Follow`, the marked lines, and for each pane on screen the **top line**: the number in the log of the line of its first row.

The app **keeps** the session once `app::keep_session` was called. The app that a user starts calls it before its window opens. A **start** is, in a test, a new app with `app::keep_session` on the same path and then `app::open`.

A file **is as it was** when it is at least as long as when the session was written, and its first 1,024 bytes, or all of them if it was shorter then, are the same. So a file that only got lines is as it was, and one that was cut, written anew or replaced by another is not.

The session as text, in `skylog-core`:

- **AC-1**: `session::to_json` and `session::from_json` give back what they got: for any session, with any paths that are text, any chips and any marks, `from_json(&to_json(&session))` is `Ok` with the same session.
- **AC-2**: The text has this form, and `from_json` of exactly this gives the session it tells of:

  ```json
  {
    "version": 1,
    "window": { "x": 100, "y": 80, "width": 1100, "height": 760 },
    "front": 1,
    "tabs": [
      { "path": "/var/log/app.log", "size": 648, "start": "9c1185a5c5e9fc54" },
      {
        "path": "/var/log/web.log", "size": 0, "start": "cbf29ce484222325",
        "chips": [
          { "text": "error", "color": 0 },
          { "text": "user=\\d+", "exclude": true, "regex": true, "match_case": true, "on": false, "color": 1 }
        ],
        "in_place": true, "follow": true,
        "marks": [[5, 5], [100, 180]],
        "top": 400, "lower_top": 371
      }
    ]
  }
  ```

  `front` counts the tabs from 0. `marks` are ranges of lines, from the first to the last, both counted from 1. `window`, `chips`, `marks`, `top` and `lower_top` may be left out: no place for the window, no chips, no marks, line 1 and no lower pane. `exclude`, `regex`, `match_case`, `in_place` and `follow` are `false` when left out, and `on` is `true`. Names it does not know are passed over.
- **AC-3**: `from_json` gives `Err` with a text for a person, and never panics, for: text that is not JSON, a `version` other than 1 or none, a tab without `path`, and a value of the wrong kind. A `front` past the last tab is the last tab. A range of marks whose last line is before its first, or that has a line 0, is passed over.
- **AC-4**: `session::stamp(path)` gives the size and the start of a file as the session has them, and `Stamp::holds(path)` tells whether the file is as it was: true after lines were appended, also to a file that was empty; false after it was cut, after its first byte was written over, after another file came to its path that begins otherwise, and when it cannot be read.

Keeping:

- **AC-5**: Without `app::keep_session` nothing is read and nothing is written, and a new window is as before this spec: every test of today passes as it is.
- **AC-6**: After `app::keep_session(path, cx)`, the file at `path` has the session of the window, as `to_json` writes it, each time the window has come to rest after a change of it: a tab that opens, closes or comes to the front, a chip that is added, switched, changed or removed, the mode, `Follow`, a mark, a pane that scrolls, and a window that is moved or gets another size. Folders that are missing on the way are made.
- **AC-7**: A tab that closes is out of the session. But when the window closes, also by Cmd-W on its last tab, the session keeps the tabs it had then: the session file is the same as at rest before the window closed.
- **AC-8**: An empty tab and a generated log are not in the session. A window that has nothing else has a session without tabs.
- **AC-9**: While nothing of the session changes, the file is not written: after the window has come to rest, 30 more frames, lines that come to a watched file with `Follow` off, and a search leave it untouched.
- **AC-10**: Marks of more than 10,000 ranges are not kept: that tab has no marks in the session, and all else of it. A file whose path is not text is not in the session.
- **AC-11**: If the file cannot be written, nothing is said, and the app works as without it.

Bringing back:

- **AC-12**: At a start, the first window that opens without a file of its own has the tabs of the session, in their order, with the same tab in front, whichever file is opened first. Windows that open after it do not. Its size and its place on the screen are those of the session.
- **AC-13**: Each tab has its chips, in their order, each with its text, kind, toggles, on or off and color, its mode and `Follow`. They scan again: once the window has come to rest, the tab shows the same as a fresh window on its file with those chips and that mode.
- **AC-14**: A tab whose file is as it was has its marks again, on the same lines. A mark on a line that the file does not have is left out.
- **AC-15**: In a tab whose file is as it was, each pane has its top line in its first row again, at the top edge of the pane, or is as near to that as scrolling goes. A pane that shows only lines that pass has it by the number of the line in the log: in a log of 1,000 lines of which every tenth passes, with line 501 as the first row of the lower pane, it is so again. With `Follow` on, every pane is at its end instead.
- **AC-16**: A pane goes to its top line as soon as it has it: once the file is indexed that far, and for a pane of lines that pass once every chip that is on has looked that far. It goes there once. If the user has moved that pane before, it stays where they put it.
- **AC-17**: A tab whose file is not as it was has its chips, its mode and `Follow`, no marks, and every pane at its first line, or at its end with `Follow`.
- **AC-18**: A file of the session that cannot be opened gets no tab, and the others get theirs. If it was in front, the tab after it is, or the one before it. For one such file the window shows the dialog `Cannot open` of spec M2-1. For more it shows one dialog with the title `Cannot open 3 files`, with their number, and a text with one line for each: its path and why. These files are out of the session from then on.
- **AC-19**: A path that the session has twice gets one tab, with what the first of them has.
- **AC-20**: A start with a file, `Start::File`, has the tabs of the session too, and that file in front: in its tab if the session has it, with what that tab has, and else in a new tab at the end, as in AC-6 and AC-8 of spec M7-1. If it cannot be opened, it counts as one more file of AC-18.
- **AC-21**: A start with a generated log reads no session and writes none: the file is untouched, and the window has only that log.
- **AC-22**: A session file that cannot be read, or for which `from_json` gives `Err`, is as no session: an empty window, no dialog, and nothing panics. The next change of the session writes the file anew.
- **AC-23**: After a start, the keys are in the upper pane of the tab in front, as in a new window with a file, and in the window if it has no tab with a file.
- **AC-24**: The window works while the tabs come back: with the huge file of spec M1-2 in one tab of the session and a chip on it, another tab scrolls, takes clicks and gets chips while that one is indexed and filtered.
- **AC-25**: Once every tab is back and has scanned, the window comes to rest.

The command line:

- **AC-26**: `--no-session` gives `Options` with `session` as `false`, with and without a file, and `--help` tells of it: `--no-session      start without the tabs of last time, and keep none`. Without it `session` is `true`.
- **AC-27**: `app::session_path(&options, home)` gives where the app keeps the session: `Library/Application Support/skylog/session.json` of the home folder. It gives `None` with `--no-session`, with a generated log, with `--bench`, and without a home folder, and the app then keeps none.

## Test plan

Tests of AC-1 to AC-4 are in `crates/skylog-core/tests/session.rs`, without a window. Those of AC-26 are with the tests of the arguments. All others are headless, in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `session_`. Existing tests stay as they are: they never call `app::keep_session`.

- **A session to start from**: made by a first app in the same test, through the window: files opened, chips added, marks made, panes scrolled. Or written by the test with `to_json`, where that is shorter.
- **The session file**: in a `TempDir`. Read it after `Ui::settle`, and compare what `from_json` gives, not the bytes.
- **A start**: a new test app, as the tests of spec M6-2 do for a second start. `app::watch_files` in both where a criterion needs it.
- **The file between the two apps**: appended to, cut, written anew or removed by the test.
- **The size of the window**: as the tests of spec M2-4 give a window another size, and what the window tells of its bounds.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | property | Paths with spaces, quotes and characters outside ASCII. 0 to 20 tabs, 0 to 8 chips, marks as ranges that do not touch |
| AC-2 | unit | The text of the criterion. Each name that may be left out, left out. An unknown name in a tab, in a chip and at the top |
| AC-3 | unit | Each of them. `tabs` that is no list. `front` of 7 with two tabs. `[[9, 3]]` and `[[0, 4]]` |
| AC-4 | unit | Each of them. A file of 100 bytes and one of 5,000. A byte written over at 2,000 of 5,000: it holds, which is accepted |
| AC-5 | headless | A window, things done in it, a `TempDir` that stays empty |
| AC-6 | headless | Each change, and the file after it. A path with two folders that are not there |
| AC-7 | headless | Three tabs, the middle one closed: two in the file. Then the window closed: two. A window with one tab closed by Cmd-W: one |
| AC-8 | headless | An empty window. A generated log beside a file, through `show_generated` in a second window |
| AC-9 | headless | The time the file was changed, before and after each of them |
| AC-10 | headless | A start from a session with 10,000 ranges of marks, written by the test: after a chip was added, the file has them. Then one more line marked, apart from the others: that tab has no marks in the file, and its chips |
| AC-11 | headless | A folder at the path. Things done, no dialog |
| AC-12 | headless | Three files, the second in front, one of 20,000 lines and two small. A second window in the same app. A window of 900 by 600 moved before |
| AC-13 | headless | Two tabs with different chips: an exclude, a regex, one that is off, one that was changed. One tab in place, one with `Follow` |
| AC-14 | headless | Marks made by Cmd-D and by a press in the margin. 100 lines appended between the two apps. A session written by the test with a mark past the last line |
| AC-15 | headless | The example. A log of 1,000 lines with both panes scrolled, split, and in place. A top line near the end, with a window that is higher at the start. `Follow` |
| AC-16 | headless | The huge file with the top line 30,000,000: the pane is there once it is indexed that far. The wheel before that: it stays |
| AC-17 | headless | Cut to half, the first byte written over, another file renamed over the path. Marks and places before, chips after |
| AC-18 | headless | One of three removed, the one in front. Two of three removed, one of them made a folder: the title, a line for each. The file after the dialog. All three removed |
| AC-19 | headless | A session written by the test |
| AC-20 | headless | A file of the session, one that is not in it, and one that cannot be opened |
| AC-21 | headless | `Start::Generated` after `keep_session`: the tabs, the bytes of the file before and after |
| AC-22 | headless | `{`, version 2, a folder at the path, a file with the mode `000`. Then a tab opened: the file is a session |
| AC-23 | headless | Typing a key of the pane right after the start. A session without tabs: Cmd-O works |
| AC-24 | headless | Each action in the other tab, and what it does |
| AC-25 | headless | `Ui::settle` comes back, then 30 frames that change nothing |
| AC-26 | unit | `args::parse` with it alone, before and after a file, with `--lines`. `USAGE` has the line |
| AC-27 | unit | Each of them, with the home folder as an argument |

No test has a timing limit. No test writes more than 20 MB.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// skylog-core: session.rs
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub window: Option<WindowPlace>,
    /// Counted from 0.
    pub front: usize,
    pub tabs: Vec<TabSession>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowPlace { pub x: f32, pub y: f32, pub width: f32, pub height: f32 }

#[derive(Clone, Debug, PartialEq)]
pub struct TabSession {
    pub path: String,
    pub stamp: Stamp,
    pub chips: Vec<ChipSession>,
    pub in_place: bool,
    pub follow: bool,
    /// From the first to the last line of each range, counted from 1.
    pub marks: Vec<(u64, u64)>,
    /// Counted from 1.
    pub top: u64,
    pub lower_top: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChipSession {
    pub text: String,
    pub exclude: bool,
    pub regex: bool,
    pub match_case: bool,
    pub on: bool,
    pub color: usize,
}

/// The size of a file and a number made of its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp { pub size: u64, pub start: u64 }

impl Stamp {
    /// Whether the file at `path` is as it was when the stamp was made.
    pub fn holds(&self, path: &Path) -> bool;
}

pub fn stamp(path: &Path) -> io::Result<Stamp>;
pub fn to_json(session: &Session) -> String;
/// The error is a text for a person.
pub fn from_json(text: &str) -> Result<Session, String>;

// skylog: app.rs
/// Reads the session from the file at `path`, and keeps it there from now on.
pub fn keep_session(path: PathBuf, cx: &mut App);
/// Where the app keeps it, if it does.
pub fn session_path(options: &Options, home: Option<&Path>) -> Option<PathBuf>;

// skylog: args.rs
pub struct Options {
    /// Whether the tabs of last time come back, and those of this time are kept.
    pub session: bool,
    // ...
}
```

- `start` of a stamp is in the file as 16 hex digits. It is a number computed from the bytes, by a function written here, so that the session file holds no text of a log. `cbf29ce484222325` in AC-2 is that of no bytes with FNV-1a of 64 bits, which is a good choice. The property of AC-1 does not depend on it.
- `serde` and `serde_json` are in `skylog-core` since spec M6-2. No new dependency.
- The file is written by a new file next to it that is renamed over it.
- Paths are kept in full, from the root, as the file was opened. The stamp of each tab is made anew each time the session is written.
- `Options` gets a field: every place that builds one must give it, also in tests of earlier specs, and that is all that changes in them. `Options::default()` has `session` as `true`.
- A finding of the review of spec M7-1: files opened by two calls in a row can come as tabs in the order they finish, and the same file can get two tabs. The tabs of a session, and the file of the start, come in their order and never twice.
- A color of a chip is its place among the colors of the filter bar. One that the bar does not have is replaced as for a new chip.
- klogg keeps sessions too. Do not look at its code.

Checked in review and not by tests:

- The UI thread never waits for the session file: it is read once at the start, before a window is there, and written in the background. What changed right before the app quits is still saved.
- Scrolling costs what it cost: while a pane scrolls, the file is written at most a few times a second, and no frame builds the text of the session.
- `run` calls `keep_session` with what `session_path` gives, and not at all for `None`.
- Stamps read at most 1,024 bytes of a file, off the UI thread.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` against a baseline saved before the change. No bench may get more than 20 % slower.
- Look at the running app through the `driver` feature, with `HOME` set to a folder of its own, so that the session of the user stays. Two starts: three tabs with chips and marks, one of them the 8 GB file of the benches or a copy, scrolled to its middle, then quit and start again: screenshots of each tab before and after, in light and dark. Then one of the files removed, and one cut, and a third start. Say so if the app could not be started.
- The time from the start to the first frame with the tab in front on screen, with that session, against a start without a session.

Give the numbers in the final answer.

Then update the docs:

- README.md: a section about the session: what comes back, what does not, what happens to files that are gone or changed, where the file is, and `--no-session`.
- PLAN.md: the numbers. The row of M7: that the session is done with this spec.
- AGENTS.md, "Tests": that a test has a session only after `app::keep_session`.

## Open questions

None.
