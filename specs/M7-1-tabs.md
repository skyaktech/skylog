---
id: M7-1
title: Tabs, one file in each
status: implemented  # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/7
---

## Problem

A window shows one file. Opening another throws the first away, with its place, its marks and what its chips found. Whoever compares two logs needs two windows, or opens the same files again and again.

## Goal

A window has tabs, one file in each, with chips, marks, mode and places of its own. Cmd-O opens a file in a new tab, Cmd-W closes the tab in front, and keys and a click switch between tabs. A tab that is not in front goes on: its file is indexed, followed and filtered meanwhile.

This is spec 1 of 3 for milestone M7. Restoring the session, and files from the command line and by drag and drop, follow.

## Non-goals

- Keeping tabs for the next start: spec 2 of M7.
- More than one path on the command line, and dropping files on the window: spec 3 of M7.
- Moving a tab by a drag, to another place or another window, and a new tab without a file.
- Telling two tabs apart that have files of the same name, and a sign on a tab that its file got lines or is still filtered.
- A limit on the number of tabs.
- Looking for a file in the tabs of other windows.
- A menu item for a new window.

## Acceptance criteria

A **tab** has what a window had before this spec: its log with both panes, their places and selections, the filter bar with its chips and the text of its field, the find bar, the mode, `Follow`, the marks and the border between the panes. The **tab in front** is the one the window shows. A tab is **empty** while it has no log, as a new window without a file.

The **title** of a tab is what the title of the window was for its log before this spec: the name of the file, and `skylog` for an empty tab.

A **fresh window** and **show the same** are as in spec M5-3.

Tabs and what they show:

- **AC-1**: A new window has one tab, the tab in front, with or without a file. While a window has one tab, it shows no bar of tabs, `main_view::TAB_BAR`, and every frame is as before this spec: every test of today that opens no second file passes as it is.
- **AC-2**: While a window has more than one tab, the bar of tabs is at its top, above the filter bar. It has one `main_view::TAB` for each tab, with its place in the list, in their order, each with the title of its tab as text and a button `main_view::TAB_CLOSE`. The tab in front is told as selected.
- **AC-3**: The title of the window is the title of the tab in front.
- **AC-4**: The public functions of `MainView` of before this spec tell of the tab in front, and change it: `log_view`, `matches_view`, `is_in_place`, `follows`, `chip_color`, `mark_count`, `is_marked`, `open_file`, `show_generated` and the others.
- **AC-5**: The menus tell of the tab in front of the window in front: the checkmarks of `Filter in Place` and `Follow`, and `Stop Filtering` with its name and whether it is grey. They follow when another tab comes to the front, and when another window does.

Opening:

- **AC-6**: `Open…` and Cmd-O ask for files, and more than one can be chosen. Each file gets a new tab at the end of the list, in the order they were chosen, and the last one is in front. If the tab in front is empty, the first file is opened in it instead.
- **AC-7**: A new tab is clean: no chips, an empty filter field, both toggles off, the find bar closed, split mode, `Follow` off, no marks. The tabs that were there stay as they are.
- **AC-8**: A file that a tab of the window already has gets no new tab: that tab comes to the front, as it is. This holds also for another path to the same file, such as a link to it. Of several such tabs, the first.
- **AC-9**: A file that cannot be opened gets no tab. The window shows the dialog `Cannot open` of spec M2-1 for it, and the other files of the same choice are opened. If several cannot be opened, it shows it for the first of them.
- **AC-10**: The item `Open in This Tab…` and Cmd-Shift-O ask for one file and open it in the tab in front, in place of its log. This is what `Open…` did before this spec, and every criterion of earlier specs about another file that is opened holds for it: the chips, the mode, the find bar and `Follow` stay, and the earlier file is closed. In an empty tab it opens the file there. It does not look for the file in other tabs.
- **AC-11**: The menu `File` has the items `Open…`, `Open in This Tab…` and `Close Tab`, in this order. All keys and items of this spec work while a pane, the filter field or the find field has the keys. While a dialog of the app is open they do nothing.

Switching:

- **AC-12**: A press of the left button on a tab in the bar brings it to the front. So do `Show Next Tab` and Cmd-Shift-], and `Show Previous Tab` and Cmd-Shift-[, which go on from the last tab to the first and from the first to the last. Ctrl-Tab and Ctrl-Shift-Tab do the same as these two. Cmd-1 to Cmd-8 bring the tab at that place to the front, and Cmd-9 the last one. A key for a place that has no tab does nothing.
- **AC-13**: The two items are in a new menu `Window`, the last one, in this order.
- **AC-14**: A tab that comes to the front is as it was when it left: both panes at their places and sideways places, with their selections, the chips as they were switched, the text in the filter field, the find bar with its text and toggles, the mode, `Follow`, the marks and the border. But it has what its file got meanwhile.
- **AC-15**: The keys are then in the pane of that tab that had them last, or in its upper pane. In an empty tab the window has them, so that Cmd-O works.
- **AC-16**: Everything acts on the tab in front only: keys, items, clicks, `Go to Line`, the find bar, chips that are added. With two tabs on two copies of the table file of spec M3-2, a chip, a mark and a search in one change nothing in the other: after switching, the other is as before.
- **AC-17**: The rules of the highlighters are those of the app, and color in every tab.

Tabs that are not in front:

- **AC-18**: A tab that is not in front loses nothing: its file is indexed, watched and filtered as if it were in front. When it comes to the front, once the window has come to rest, it shows the same as a fresh window on its file with the same chips and the same mode. This holds after lines were appended to its file, after the file was loaded again, and for a chip that was still scanning when the tab left the front.
- **AC-19**: `Follow` holds for a tab that is not in front: when it comes to the front, the first frame has every pane at its end.
- **AC-20**: The window works while a tab that is not in front is busy: with the huge file of spec M1-2 still being indexed in one tab, and a chip scanning it, another tab scrolls, takes clicks, gets chips and is searched.
- **AC-21**: Once nothing changes in any file and nothing scans, the window comes to rest, with any number of tabs: it draws no more frames until something changes.

Closing:

- **AC-22**: `Close Tab` and Cmd-W close the tab in front. A press on `TAB_CLOSE` closes its tab, in front or not. A press on it does not bring its tab to the front first.
- **AC-23**: When the tab in front closes, the tab after it comes to the front, or the one before it if it was the last. When another tab closes, the tab in front stays in front.
- **AC-24**: A tab that closes is gone with all it had: its file is watched no longer and is closed soon, as in AC-30 of spec M5-3, and its scans and its search stop.
- **AC-25**: When the last tab closes, the window closes, also if that tab is empty. Closing the window closes all its tabs, as AC-24 says for each.

The bar:

- **AC-26**: In a window of 480 by 320 pixels with 30 tabs, the bar is one row: no higher than with two tabs. The tab in front is inside the window from its left edge to its right, also after the last tab was brought to the front, and after the first one was.
- **AC-27**: When the bar comes or goes, as the second tab opens or the second last closes, the panes keep their lines: the top line of each pane is the same before and after, and only the height of the panes changes.

## Test plan

All tests are headless, in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `tabs_`.

- **Tests of earlier specs**: they stay as they are, but for one thing. A helper that opens a file over a log that is on screen meant "in this window", and now presses Cmd-Shift-O where it pressed Cmd-O: `Ui::choose` in `filter_ui.rs`, and the like in `go_to_line.rs`, `main_view.rs` and `selection.rs`. In an empty tab both keys do the same, so one that opens the first file of a window may stay. Change nothing else in them.
- **Choosing files**: as `Ui::choose` does, with more than one path in the answer.
- **A tab**: `window.within((TAB, n))`, as the tests of the chips do with `(CHIP, n)`. `MainView::tab_count`, `front_tab` and `tab_titles` tell the rest.
- **What a tab shows**: through the helpers of today, which read the tab in front (AC-4).
- **The fresh window**: as the `follow_*` modules do.
- **Handles**: as `follow_end.rs` does.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | A window with a file, one without, a generated log: `tab_count`, no `TAB_BAR`. `Frame` of the pane and the bounds of the filter bar against fixed numbers of today |
| AC-2 | headless | Two and five tabs: the order, the texts, a `TAB_CLOSE` in each. `front_tab` after each switch, and what the bar tells as selected if the test platform gives it. The bar against the filter bar |
| AC-3 | headless | After opening, switching and closing. A window that gets its first file |
| AC-4 | headless | Each function named, with two tabs that differ in it, before and after a switch |
| AC-5 | headless | Two tabs: one in place with `Follow`, one not. A chip that scans without end in one. Two windows: the one that comes to the front |
| AC-6 | headless | One file, three files at once. An empty tab in front, and a tab with a log in front. The order of `tab_titles` |
| AC-7 | headless | From a tab with two chips, in place, `Follow` on, find bar open, three marks: each of them in the new tab, and all of them still in the first |
| AC-8 | headless | The same path, a symbolic link to it, a path with `..` in it. Scroll the first tab before: its place stays. Two files of which one is open |
| AC-9 | headless | A path that is not there, and a folder. Three files of which the second cannot be opened |
| AC-10 | headless | Item and key. Chips, mode and `Follow` afterwards. With a second tab that has that file: `tab_count` stays, and the tab in front has the file |
| AC-11 | headless | `menu_items("File", cx)`. Each key from each place of the keys. With `Go to Line` and with `Highlighters` open |
| AC-12 | headless | Each way, with four tabs. Around both ends. Cmd-9 with four tabs, Cmd-5 with four |
| AC-13 | headless | `menu_items("Window", cx)`, and that it is the last menu |
| AC-14 | headless | Each of them, set in the first of two tabs, after switching away and back. Lines appended to its watched file meanwhile |
| AC-15 | headless | The lower pane had the keys. The filter field had them: the pane has them. An empty first tab and a second one closed |
| AC-16 | headless | The example. `Go to Line` and Cmd-D in one tab |
| AC-17 | headless | `app::set_rules` with two tabs: rows of both |
| AC-18 | headless | Each of the three, with `app::watch_files`. The chip: a file of 20,000 lines, switch away in the frame after the chip was added |
| AC-19 | headless | A watched file with `Follow` on, 1,000 lines appended while the other tab is in front |
| AC-20 | headless | Each action, and what it does, in the other tab |
| AC-21 | headless | One, two and five tabs, with and without watched files. `Ui::settle`, then 30 frames that change nothing |
| AC-22 | headless | Each way. `TAB_CLOSE` of a tab that is not in front: `front_tab` tells the same tab as before |
| AC-23 | headless | The first, a middle and the last of four tabs, each as the tab in front and as another |
| AC-24 | headless | The handles of its file. Lines appended to it afterwards: nothing is drawn. A chip that scans without end |
| AC-25 | headless | Two tabs closed one after the other. A window with one empty tab. A window with three tabs that is closed: the handles of all three files |
| AC-26 | headless | The bounds of the bar and of the tab in front against the window |
| AC-27 | headless | Both panes scrolled to line 400 of 1,000, split. Open a second tab, close it |

No test has a timing limit. No test writes more than 20 MB.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// app.rs
actions!(skylog, [/* ... */ OpenInThisTab, CloseTab, NextTab, PreviousTab]);

// main_view.rs
pub const TAB_BAR: &str = "tab-bar";
pub const TAB: &str = "tab";               // with the place in the list: (TAB, n)
pub const TAB_CLOSE: &str = "tab-close";   // inside its tab

impl MainView {
    pub fn tab_count(&self) -> usize;
    /// The place of the tab in front, counted from 0.
    pub fn front_tab(&self) -> usize;
    /// The titles, in the order of the tabs.
    pub fn tab_titles(&self, cx: &App) -> Vec<String>;
    /// Opens the file in a new tab, or brings the tab to the front that has
    /// it: AC-6 and AC-8 for one file.
    pub fn open_in_tab(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>);
    /// As before this spec: in the tab in front.
    pub fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>);
}
```

- The keys: `cmd-shift-o`, `cmd-w`, `cmd-shift-]`, `cmd-shift-[`, `ctrl-tab`, `ctrl-shift-tab`, `cmd-1` to `cmd-9`. Check that the text fields of gpui-kit pass them on. How the nine keys with a number are bound is free, if it needs no new dependency.
- `app::open` gives a `MainView` as today, with the file of its options in the first tab.
- The tabs come from gpui-kit. `LogView` stays plain gpui.
- The menus `Edit`, `Filter`, `Go`, `Marks` and `View` keep their items: tests compare them.
- A new tab comes with its log, once the file is opened, not before.
- The same file: compare the paths after links are followed, `fs::canonicalize`. A file that is gone compares by the path as it was given.
- No new dependency.

Checked in review and not by tests:

- The UI thread never waits for a file, a scan or a tab: switching tabs costs a frame, also to a tab with an 8 GB file and eight chips.
- A tab that is not in front draws nothing and computes nothing for drawing. What its file and its scans do meanwhile costs what it would in a window that is hidden.
- A change in the file of a tab that is not in front does not draw the tab in front again and again: at most what is needed to keep AC-18.
- A closed tab frees what it held: its index, its matches and its views.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` against a baseline saved before the change. No bench may get more than 20 % slower.
- Look at the running app through the `driver` feature, with `HOME` set to a folder of its own. Screenshots in light and dark mode: three tabs with different chips, each in front once; 30 tabs in the smallest window; the 8 GB file of the benches, or a copy, in one tab while another is in front. Say so if the app could not be started.
- With that file in one tab and a chip scanning it: the time of a switch to the other tab and back, as frames that took over 8.3 ms.

Give the numbers in the final answer.

Then update the docs:

- README.md: a section about tabs: what a tab has of its own, the two ways to open, the keys, and that tabs go on while they are not in front. The keys in the list of keys.
- PLAN.md: the numbers. The row of M7: that tabs are done with this spec, and the note about the checkmark of `Filter in Place` with it.
- AGENTS.md, "Tests": that helpers open a file in the tab in front with Cmd-Shift-O, and that `MainView` tells of the tab in front.

## Open questions

None.
