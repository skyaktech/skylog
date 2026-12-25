---
id: M6-2
title: Highlighters, rules that color matches or whole lines, edited in a dialog and saved
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/6
---

## Problem

Only chips give color, and a chip belongs to one window and filters. Nobody can say once that every line with `ERROR` is red, in every log, also after a restart.

## Goal

The user keeps a list of rules. A rule has a pattern and one of eight colors, and colors what it matches or the whole line, in every log of every window. Rules filter nothing. They are edited in a dialog `Highlighters`, show in the log as they are typed, and are saved to a file that is read at the next start.

This is spec 2 of 3 for milestone M6. The minimap follows.

## Non-goals

- Colors other than the eight, a color for the text itself, bold or italic.
- Sets of rules, rules for some files only, and rules that ship with skylog.
- Reading the file again when another program changes it while skylog runs. Two skylogs that run at once: the one that saves last wins.
- Rules on the scrollbar: the minimap. Jumping between colored lines.
- Undo in the dialog, a `Cancel` that takes changes back, and moving rules by a drag.
- Exact colors in a line that is longer than what is searched: as for chips, AC-4 of spec M3-5.
- More than 32 rules.

## Acceptance criteria

Lines have the numbers on screen, counted from 1, and columns count from 0. The **upper** and the **lower pane**, **split** and **in place** are as in spec M3-3.

A **rule** has a text, the toggles `Regex`, `Match case` and `Whole line`, a color, and is on or off. Its **pattern** is that of a chip with the same text and the same `Regex` and `Match case` (spec M3-1), with the text as it is typed, spaces included. A rule **counts** when it is on, its text is not empty and its pattern can be used. The **rules** are a list in an order, one for the whole app, with 32 rules at most. A rule is **earlier** than those after it in the list.

The eight **colors**, in this order: `Red`, `Orange`, `Yellow`, `Green`, `Teal`, `Blue`, `Purple`, `Pink`. In the file they are in small letters.

A rule **matches a line** when its pattern matches in the near part of the line, as AC-4 of spec M3-5 says for the columns on screen. For a line that is no longer than what is on screen and 1,000 columns more, that is the whole line.

The examples use the file of AC-10 of spec M3-2, `table.log`:

| Line | Text |
| --- | --- |
| 1 | `INFO start` |
| 2 | `ERROR disk a.b` |
| 3 | `DEBUG axb` |
| 4 | `WARN slow ERROR` |
| 5 | `INFO error disk` |
| 6 | `DEBUG idle` |

The rules as text, in `skylog-core`:

- **AC-1**: `rules::to_json` and `rules::from_json` give back what they got: for any list of at most 32 rules, with any texts, `from_json(&to_json(&rules))` is `Ok` with the same rules in the same order.
- **AC-2**: The text has this form, and `from_json` of exactly this gives the two rules it tells of:

  ```json
  {
    "version": 1,
    "rules": [
      { "text": "ERROR", "regex": false, "match_case": true, "whole_line": true, "color": "red", "on": true },
      { "text": "user=\\d+", "regex": true, "color": "teal" }
    ]
  }
  ```

  `regex`, `match_case` and `whole_line` are `false` when they are left out, and `on` is `true`. Names it does not know are passed over. `{"version": 1, "rules": []}` gives no rules.
- **AC-3**: `from_json` gives `Err` with a text for a person, and never panics, for: text that is not JSON, a `version` other than 1 or none, a rule without `text` or without `color`, a color that is not one of the eight, and a value of the wrong kind. The text for another version is `made by another version of skylog`.
- **AC-4**: Of more than 32 rules, `from_json` gives the first 32.
- **AC-5**: A rule whose regex cannot be used is kept as it is, by both functions: it is no error.

How rules color:

- **AC-6**: For a rule that counts and has `Whole line` off, the columns it matches are colored in every row on screen, as a chip colors them in AC-2 to AC-5 of spec M3-5: a `Highlighted` with the hue, saturation and lightness of the rule's color, `highlighters::color`, and an opacity above 0 and below 1. With the rule `disk`, `Blue`: line 2 at `6..10` and line 5 at `11..15`.
- **AC-7**: For a rule that counts and has `Whole line` on, each row of a line it matches has `Row::tint`: the hue, saturation and lightness of the rule's color, and an opacity above 0 and below that of AC-6. Its matches get no `Highlighted` of their own. With the rule `error`, `Match case` off, `Red`: lines 2, 4 and 5 have the tint, and the others have none.
- **AC-8**: This holds in every pane, for all its lines: in the upper pane also for lines that do not pass the chips. It holds for a file, a watched file with the lines that come, and a generated log.
- **AC-9**: An earlier rule wins. Of the rules with `Whole line` on that match a line, the earliest gives the tint. Where matches of rules with `Whole line` off overlap, the column has the color of the earliest. A `Highlighted` of any rule shows on a tint of any other rule: with `error` as whole line in `Red` and then `disk` in `Blue`, line 5 has the red tint and is blue at `11..15`.
- **AC-10**: Chips and the find bar win over rules: where a chip or a hit colors a column, the column is as without rules. The tint of the row stays.
- **AC-11**: A rule that does not count colors nothing: one that is off, one with an empty text, and one whose regex cannot be used. Without rules that count, no row has a tint, and the rows are as before this spec.
- **AC-12**: Rules change nothing else: the line numbers, the pieces of the text and their places, the selection with its `Row::selected`, the strips, the dots of marks, what Cmd-C copies, the texts of the status bar, the numbers of the chips, the lines of the lower pane, and what the find bar and `Next Mark` go to.
- **AC-13**: The eight colors of `highlighters::color` differ from each other, and are the same in light and dark.
- **AC-14**: A change of the rules shows in the next frame of every window, in every pane, without a scan: no chip shows `…` and the right text is never `Filtering` because of it.
- **AC-15**: A line that can no longer be read has no tint and no colors, and nothing panics. In a line of 2,000,000 columns, scrolled sideways to column 1,000,000, a text that stands there gives the tint, and one that stands only at column 0 gives none.

Saving:

- **AC-16**: Without `app::keep_highlighters`, the rules are kept while the app runs and nowhere else, and there are none at first: every test of today passes as it is.
- **AC-17**: `app::keep_highlighters(path, cx)` takes the rules from the file at `path`, as `from_json` reads it. If there is no file there, there are no rules, and no file is made then.
- **AC-18**: From then on, after each change of the rules, the file at `path` has them, as `to_json` writes them, once the window has come to rest. Folders that are missing on the way are made. So an app that is started again with the same path has the same rules, in the same order.
- **AC-19**: If the file cannot be read, or `from_json` gives `Err`, there are no rules, and the next window that opens shows a dialog with the title `Cannot read the highlighters` and a text with the path and the reason. The file stays as it is until the rules change, and then gets the new rules.
- **AC-20**: If the file cannot be written, the rules count as changed anyway, and one window of the app shows a dialog with the title `Cannot save the highlighters` and a text with the path and the reason. It comes once, and again only after a save has worked in between.
- **AC-21**: The app that a user starts keeps them in `Library/Application Support/skylog/highlighters.json` of the home folder: `app::highlighters_path` gives that path, from `HOME`.

The dialog:

- **AC-22**: The window has a menu `View`, after `Edit`, with the item `Highlighters…`. It and Cmd-Shift-H show a dialog of the app with the title `Highlighters`, with and without a log, while a pane, the filter field or the find field has the keys. While a dialog of the app is open they do nothing.
- **AC-23**: The dialog shows each rule as a row, `highlighters::RULE` with its place in the list, in the order of the list. A row has: a switch `ON`, a text field `PATTERN` with the text of the rule, the toggles `REGEX`, `MATCH_CASE` and `WHOLE_LINE`, eight buttons `COLORS` with the names of the colors as accessible labels, and the buttons `UP`, `DOWN` and `REMOVE`. Each shows what its rule has: the switch and the toggles are on or off, and the button of the rule's color, and no other, is selected. Without rules it shows the text `No rules yet.`
- **AC-24**: The button `Add Rule`, `highlighters::ADD`, adds a rule at the end: on, with an empty text, all toggles off, and the first of the eight colors that the fewest rules have. Its text field has the keys. With 32 rules the button is disabled and does nothing.
- **AC-25**: What is typed in a text field is the text of its rule at once, with each key. The switch and the toggles switch what they name, and a color button gives the rule that color.
- **AC-26**: `UP` moves a rule one place earlier and `DOWN` one later. On the first and on the last rule they do nothing. `REMOVE` takes the rule out of the list. The rows then show the rules in their new order, each with its own text.
- **AC-27**: While the dialog is open, the log behind it shows every change in the next frame, as AC-14 says: after `Add Rule` and `disk` typed, the lines 2 and 5 are colored at once.
- **AC-28**: A rule that is on and whose regex cannot be used shows, in its row, `highlighters::MESSAGE` with `Invalid regex: ` and the reason, as the filter bar does in AC-6 of spec M3-2: `Invalid regex: unclosed group` for `(`. The message goes when the text or the toggle makes the pattern usable. The rule stays in the list, and is saved, as it is typed.
- **AC-29**: The button `Done` and Escape close the dialog. Nothing is taken back. Afterwards the keys are where they were before it opened.
- **AC-30**: In a window of 480 by 320 pixels with 32 rules, `Add Rule` and `Done` are inside the window, and every row can be scrolled into it. No part of a row that is inside the window is cut off at its sides.
- **AC-31**: Only one window shows the dialog: when it opens in one window, it closes in every other.

## Test plan

Tests of AC-1 to AC-5 are in `crates/skylog-core/tests/rules.rs`, without a window. All others are headless, in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `rules_`. Existing tests stay as they are: they never call `app::keep_highlighters` and have no rules.

- **Rules in a test**: `app::set_rules` puts a list in place of the rules, as a change. Tests of AC-6 to AC-21 use it. Tests of the dialog click and type.
- **In a row of the dialog**: `window.within((RULE, n))`, as the tests of the chips do with `(CHIP, n)`. A color button: `within((RULE, n))`, then the button with the accessible label of the color.
- **Colors of a row**: as `match_ui.rs` and `find_ui.rs` read them. The tint from `Row::tint`.
- **The file**: in a `TempDir`. Read it after `Ui::settle`, and compare what `from_json` gives, not the bytes.
- **A second start**: `app::keep_highlighters` once more with the same path, in a new test app.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | property | Texts with quotes, backslashes, line breaks, control characters and characters outside ASCII. 0 to 32 rules |
| AC-2 | unit | The text of the criterion, character by character. Each field left out. An unknown name in a rule and at the top |
| AC-3 | unit | Each of them. Version 2, version `"1"`, no version. `rules` that is no list |
| AC-4 | unit | 33 and 100 rules |
| AC-5 | unit | The rule `(` with `Regex` on |
| AC-6 | headless | The example. A regex. `Match case`. A tab and a wide character, as in spec M3-5 |
| AC-7 | headless | The example. Opacity against a `Highlighted` of the same color. No `Highlighted` in those rows |
| AC-8 | headless | Split with the include `disk`: both panes. In place. A watched file with a line that comes. A generated log with a rule that matches every line |
| AC-9 | headless | The example. Two whole line rules that both match line 5, in both orders. `error` and `or d` with `Whole line` off, in both orders |
| AC-10 | headless | The chip `disk` over the rule `disk a`. The find bar with `disk`. The tint under both |
| AC-11 | headless | Each of the three. A snapshot of the rows before and after rules that do not count |
| AC-12 | headless | Each of them, with three rules that color every line |
| AC-13 | unit | In light and in dark |
| AC-14 | headless | Two windows on the table file. A file of 20,000 lines with a chip that has scanned: frames in a loop after a change of the rules |
| AC-15 | headless | A file cut under a window that does not watch it. The line of 2,000,000 columns as in spec M3-5 |
| AC-16 | headless | `set_rules`, a second window in the same app has them, no file is written anywhere in the `TempDir` |
| AC-17 | headless | A file with two rules. No file: `app::rules` is empty, the folder is empty afterwards |
| AC-18 | headless | Add, change, move, remove. A path with two folders that are not there. A second start |
| AC-19 | headless | A file with `{`. A folder at the path. Version 2. The dialog, its text, the file unchanged. Then a change |
| AC-20 | headless | A folder at the path, or a folder with the mode `555`. Two changes that fail: one dialog. Then the path made writable, a change, the path blocked again, a change: the dialog comes again |
| AC-21 | unit | `highlighters_path` with `HOME` given to it as an argument, not from the environment of the test |
| AC-22 | headless | `menu_items("View", cx)`. The key from each place of the keys. Without a log. With `Go to Line` open, and with itself open |
| AC-23 | headless | Three rules set before. Every part of every row against its rule |
| AC-24 | headless | Four times in a row: the colors. Typing right after it. 32 rules |
| AC-25 | headless | Each of them, on the second of three rules. `app::rules` after each key of `disk` |
| AC-26 | headless | Each of them on the first, the middle and the last of three rules. The texts in the fields afterwards |
| AC-27 | headless | The example: `LogView::frame` of the pane behind the open dialog. A change of color, of `Whole line`, a remove |
| AC-28 | headless | The example. `Regex` off again. A rule that is off shows no message |
| AC-29 | headless | Both ways, with the keys in a pane, in the filter field and in the find field before |
| AC-30 | headless | The bounds of the two buttons and of the rows against the window, before and after scrolling to the last row |
| AC-31 | headless | Two windows. A change made in the second after that |

No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// skylog-core: rules.rs
pub const MAX_RULES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleColor { Red, Orange, Yellow, Green, Teal, Blue, Purple, Pink }

impl RuleColor {
    /// All eight, in their order.
    pub const ALL: [RuleColor; 8];
    /// `Red`, `Orange` and so on.
    pub fn name(self) -> &'static str;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub text: String,
    pub regex: bool,
    pub match_case: bool,
    pub whole_line: bool,
    pub color: RuleColor,
    pub on: bool,
}

impl Rule {
    /// The pattern, or why the text cannot be used. As for a chip.
    pub fn pattern(&self) -> Result<Pattern, PatternError>;
}

pub fn to_json(rules: &[Rule]) -> String;
/// The error is a text for a person.
pub fn from_json(text: &str) -> Result<Vec<Rule>, String>;

// skylog: app.rs
actions!(skylog, [/* ... */ Highlighters]);

/// The rules of the app, in their order.
pub fn rules(cx: &App) -> Vec<Rule>;
/// Puts `rules` in place of the rules, as a change by the user: every
/// window shows them, and they are saved. Of more than 32, the first 32.
pub fn set_rules(rules: Vec<Rule>, cx: &mut App);
/// Reads the rules from the file at `path`, and saves them there from now on.
pub fn keep_highlighters(path: PathBuf, cx: &mut App);
/// Where the app keeps them, for a home folder.
pub fn highlighters_path(home: &Path) -> PathBuf;

// skylog: highlighters.rs
pub const TITLE: &str = "Highlighters";
pub const RULE: &str = "highlight-rule";       // with the place in the list: (RULE, n)
pub const ON: &str = "on";
pub const PATTERN: &str = "pattern";
pub const REGEX: &str = "regex";
pub const MATCH_CASE: &str = "match-case";
pub const WHOLE_LINE: &str = "whole-line";
pub const COLORS: &str = "colors";             // around the eight buttons
pub const UP: &str = "up";
pub const DOWN: &str = "down";
pub const REMOVE: &str = "remove";
pub const MESSAGE: &str = "message";
pub const ADD: &str = "highlight-add";
pub const DONE: &str = "highlight-done";

/// The color of a rule, without opacity.
pub fn color(color: RuleColor) -> Hsla;

// skylog: log_view.rs
pub struct Row {
    /// The color behind the row of a line that a rule with `Whole line`
    /// matches.
    pub tint: Option<Hsla>,
    // ...
}
```

- New dependencies: `serde` with the feature `derive`, and `serde_json`, both in `skylog-core`. Both are in the build already, through gpui-kit. No other.
- The key: `cmd-shift-h`.
- The tint is painted behind the text area of the row, under the selection and under every `Highlighted`. Not behind the line numbers and the margin.
- The file is written by a new file next to it that is renamed over it, so that a crash leaves the old or the new one.
- `LogView` stays plain gpui. It is told the rules, as it is told the highlights of chips.
- The menus `Edit`, `Filter`, `Go` and `Marks` keep their items: tests compare them.
- klogg has highlighters too. Do not look at its code.

Checked in review and not by tests:

- The UI thread never waits for the file: it is read once at the start, before a window is there, and written in the background. A change made right before the app quits is still saved.
- Rules are matched only for the rows on screen, in the near part of each line. Nothing is scanned, and nothing grows with the log.
- A frame without rules that count costs what it cost before this spec.
- Text on every tint and every color can be read, in light and in dark. See the screenshots.

When the code is finished:

- Add a group `rules` to `cargo bench -p skylog`: at 2560x1440, the log of `scroll` with 16 rules that match in every line, 8 of them with `Whole line`, down by 3.5 px and by a page. 8.3 ms per frame is the limit. Describe it in AGENTS.md, "Speed".
- Run `cargo bench -p skylog --bench scroll` against a baseline saved before the change. No bench of before may get more than 20 % slower.
- Look at the running app through the `driver` feature, with `HOME` set to a folder of its own, so that the rules of the user stay. Screenshots in light and dark mode: all eight colors as whole lines and as matches, a tint with a chip color, a hit and a selection on it, the dialog with 5 rules and with an invalid regex, and the dialog in the smallest window. Say so if the app could not be started.
- Start it twice with that `HOME`: the rules of the first run are there in the second.

Give the numbers in the final answer.

Then update the docs:

- README.md: a section about highlighters: the dialog, what `Whole line` does, which rule wins, that chips and the find bar win over rules, where the file is and its form. The key.
- PLAN.md: the numbers. The row of M6: that highlighters are done with this spec. "Limits in v0.1": 32 rules, eight colors.
- AGENTS.md, "Tests": that tests have rules only through `app::set_rules`, and a file only after `app::keep_highlighters`.

## Open questions

None.
