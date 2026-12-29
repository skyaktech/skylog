//! What the tests of spec M4-2 in the modules `find_*.rs` share: the find
//! bar, its notice, the hit that is selected, and the colors of hits.
//!
//! The window is the `Ui` of `filter_ui.rs`, in place or split. Lines have
//! the numbers on screen, counted from 1, and columns count from 0.
//!
//! Searches run on real threads. A test waits for the selection or the
//! notice, and never asserts that a search of a file still runs. The search
//! that never ends is one for [`NOTHING`] in the generated log of
//! `u64::MAX` lines. `Ui::settle`, and what calls it, must not be used
//! during it, and the test closes the window at its end.

use std::{collections::BTreeMap, fmt::Debug, ops::Range};

use gpui_kit::{ClipboardItem, Hsla, TestAppContext, component::Theme, component::ThemeMode};
use skylog::find_bar::{BAR, FIELD, MATCH_CASE, NOTICE, REGEX};
use skylog_core::{
    selection::TextPosition,
    source::{LineSource, SyntheticLog},
};

use crate::filter_ui::{Ui, generated, status_text};
use crate::match_ui::{Colors as _, Runs, left_of};
use crate::scan_ui::{Mode, open};
use crate::split_ui::{Pane, Split as _, State};

/// A text that no line of any log of the tests has.
pub const NOTHING: &str = "no such text";
pub const SEARCHING: &str = "Searching 0%";
pub const NOT_FOUND: &str = "Not found";
pub const NOT_FOUND_SO_FAR: &str = "Not found so far";
pub const FROM_START: &str = "Continued from the start";
pub const FROM_END: &str = "Continued from the end";
pub const UNREADABLE: &str = "Some lines can no longer be read";
pub const UNCLOSED: &str = "Invalid regex: unclosed group";
/// Frames a test watches to see that nothing comes.
pub const WATCH: usize = 30;
/// Frames that a hit or a notice may take. A guard against a hang, not a
/// speed limit.
const PATIENCE: usize = 20_000;

/// A hit: the number of its line and its columns.
pub type Hit = (u64, Range<u64>);
/// The color of each colored column on screen, by line number and column.
pub type Cells = BTreeMap<(u64, u64), Hsla>;

/// The selection of the columns `columns` in line `line`, counted from 0.
pub fn columns_of(line: u64, columns: Range<u64>) -> Range<TextPosition> {
    TextPosition {
        line,
        column: columns.start,
    }..TextPosition {
        line,
        column: columns.end,
    }
}

/// The places of `text`, which is ASCII, in the generated log from the line
/// numbered `first` on, one after the other.
pub fn generated_hits(text: &str, first: u64) -> impl Iterator<Item = Hit> {
    let log = SyntheticLog::new(u64::MAX);
    let text = text.to_string();
    (first..).flat_map(move |number| {
        let line = log.line(number - 1).expect("a generated line");
        line.match_indices(&text)
            .map(|(at, found)| (number, at as u64..(at + found.len()) as u64))
            .collect::<Vec<_>>()
    })
}

/// The colors of rows, column by column.
pub fn cells(painted: &[(u64, Runs)]) -> Cells {
    painted
        .iter()
        .flat_map(|(number, runs)| {
            runs.iter().flat_map(move |(columns, color)| {
                columns
                    .clone()
                    .map(move |column| ((*number, column), *color))
            })
        })
        .collect()
}

/// `below` with each of `hits` in `color` over it.
pub fn over(mut below: Cells, hits: &[Hit], color: Hsla) -> Cells {
    for (number, columns) in hits {
        for column in columns.clone() {
            below.insert((*number, column), color);
        }
    }
    below
}

/// The generated log of `u64::MAX` lines in `mode`, with the search for
/// [`NOTHING`] running.
pub async fn endless_search(mode: Mode, cx: &mut TestAppContext) -> Ui {
    let mut ui = open(mode, generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.wait_for_log_focus().await;
    ui.open_find();
    ui.paste_find(NOTHING);
    ui.wait_notice(SEARCHING, "a search that never ends").await;
    ui
}

/// What the tests of spec M4-2 do and read.
pub trait Find {
    fn bar_open(&mut self) -> bool;
    /// Shows the bar with Cmd-F.
    fn open_find(&mut self);
    /// The text in the find field.
    fn find_text(&mut self) -> String;
    fn find_focused(&mut self) -> bool;
    /// `Regex` and `Match case` of the find bar.
    fn find_toggles(&mut self) -> (bool, bool);
    fn set_find_toggles(&mut self, regex: bool, case: bool);
    /// Types `text` in place of the text in the field, key by key. Opens
    /// the bar if the field has no keys.
    fn type_find(&mut self, text: &str);
    /// As [`Self::type_find`], but in one change.
    fn paste_find(&mut self, text: &str);
    fn empty_find(&mut self);
    fn notice(&mut self) -> String;
    fn hit_in(&mut self, pane: Pane) -> Option<Hit>;
    async fn wait_until<T: PartialEq + Debug>(
        &mut self,
        what: &str,
        expected: T,
        observe: impl FnMut(&mut Self) -> T,
    );
    async fn wait_hit(&mut self, pane: Pane, number: u64, columns: Range<u64>, when: &str);
    async fn wait_notice(&mut self, notice: &str, when: &str);
    /// The states of the panes on screen.
    fn states(&mut self) -> Vec<State>;
    /// Asserts for [`WATCH`] frames that the panes stay as `states`.
    async fn assert_states_stay(&mut self, states: &[State], when: &str);
    /// The colors of hits and of the current hit.
    fn find_colors(&mut self) -> (Hsla, Hsla);
    fn cells_in(&mut self, pane: Pane) -> Cells;
    /// Asserts that all columns of a hit are on screen, sideways.
    fn assert_visible_sideways(&mut self, pane: Pane, columns: Range<u64>, when: &str);
    fn change_theme(&mut self, mode: ThemeMode);
}

impl Find for Ui {
    fn bar_open(&mut self) -> bool {
        self.has(BAR)
    }

    #[track_caller]
    fn open_find(&mut self) {
        self.press("secondary-f");
        assert!(self.bar_open(), "Cmd-F shows no find bar");
        assert!(self.find_focused(), "Cmd-F gave the find field no keys");
    }

    #[track_caller]
    fn find_text(&mut self) -> String {
        self.read(|window, _| window_text(window))
    }

    fn find_focused(&mut self) -> bool {
        use gpui_kit::test::TestWindowExt as _;
        self.read(|window, _| {
            window
                .try_find(FIELD)
                .is_some_and(|field| field.focused() == Some(true))
        })
    }

    #[track_caller]
    fn find_toggles(&mut self) -> (bool, bool) {
        use gpui_kit::test::TestWindowExt as _;
        self.read(|window, _| {
            let checked = |id| window.find(id).checked() == Some(true);
            (checked(REGEX), checked(MATCH_CASE))
        })
    }

    #[track_caller]
    fn set_find_toggles(&mut self, regex: bool, case: bool) {
        let (now_regex, now_case) = self.find_toggles();
        if now_regex != regex {
            self.click(REGEX);
        }
        if now_case != case {
            self.click(MATCH_CASE);
        }
        assert_eq!(
            self.find_toggles(),
            (regex, case),
            "the toggles of the find bar did not switch"
        );
    }

    #[track_caller]
    fn type_find(&mut self, text: &str) {
        if !self.find_focused() {
            self.open_find();
        }
        self.press("secondary-a");
        for key in text.chars() {
            self.type_text(&key.to_string());
        }
        assert_eq!(self.find_text(), text, "typed into the find field");
    }

    #[track_caller]
    fn paste_find(&mut self, text: &str) {
        if !self.find_focused() {
            self.open_find();
        }
        self.cx
            .write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        self.press("secondary-a");
        self.press("secondary-v");
        assert_eq!(self.find_text(), text, "pasted into the find field");
    }

    #[track_caller]
    fn empty_find(&mut self) {
        if !self.find_focused() {
            self.open_find();
        }
        self.press("secondary-a");
        self.press("backspace");
        assert_eq!(self.find_text(), "", "the find field was not emptied");
    }

    fn notice(&mut self) -> String {
        self.read(|window, _| status_text(window, NOTICE))
    }

    fn hit_in(&mut self, pane: Pane) -> Option<Hit> {
        let view = self.pane(pane);
        self.read(|_, cx| {
            let view = view.read(cx);
            let range = view.selection()?;
            assert_eq!(
                range.start.line, range.end.line,
                "more than one line is selected in the {pane:?} pane"
            );
            let number = view.source().number(range.start.line) + 1;
            Some((number, range.start.column..range.end.column))
        })
    }

    async fn wait_until<T: PartialEq + Debug>(
        &mut self,
        what: &str,
        expected: T,
        mut observe: impl FnMut(&mut Self) -> T,
    ) {
        for _ in 0..PATIENCE {
            if observe(self) == expected {
                return;
            }
            self.idle(1).await;
        }
        assert_eq!(observe(self), expected, "{what}");
    }

    async fn wait_hit(&mut self, pane: Pane, number: u64, columns: Range<u64>, when: &str) {
        let what = format!("{when}: the hit in the {pane:?} pane");
        self.wait_until(&what, Some((number, columns)), |ui| ui.hit_in(pane))
            .await;
    }

    async fn wait_notice(&mut self, notice: &str, when: &str) {
        let what = format!("{when}: the notice");
        self.wait_until(&what, notice.to_string(), Self::notice)
            .await;
    }

    fn states(&mut self) -> Vec<State> {
        crate::chip_ui::panes(self)
            .into_iter()
            .map(|pane| self.state(pane))
            .collect()
    }

    async fn assert_states_stay(&mut self, states: &[State], when: &str) {
        for frame in 0..WATCH {
            assert_eq!(self.states(), states, "{when}: the panes in frame {frame}");
            self.idle(1).await;
        }
    }

    fn find_colors(&mut self) -> (Hsla, Hsla) {
        let main = self.main.clone();
        self.read(|_, cx| {
            let main = main.read(cx);
            (main.find_color(cx), main.current_hit_color(cx))
        })
    }

    fn cells_in(&mut self, pane: Pane) -> Cells {
        cells(&self.painted_in(pane))
    }

    #[track_caller]
    fn assert_visible_sideways(&mut self, pane: Pane, columns: Range<u64>, when: &str) {
        let view = self.pane(pane);
        self.read(|_, cx| {
            let view = view.read(cx);
            let text = view.frame().expect("no frame yet").text;
            let (left, right) = (left_of(view, columns.start), left_of(view, columns.end));
            let tolerance = gpui_kit::px(0.5);
            assert!(
                left >= text.left() - tolerance && right <= text.right() + tolerance,
                "{when}: the columns {columns:?} are at {left:?} to {right:?}, outside the \
                 text at {:?} to {:?}",
                text.left(),
                text.right()
            );
        });
    }

    /// Without `Ui::settle`.
    fn change_theme(&mut self, mode: ThemeMode) {
        self.cx.update(|cx| Theme::change(mode, None, cx));
        self.act(|_, _| {});
        self.act(|_, _| {});
    }
}

#[track_caller]
fn window_text(window: &gpui_kit::Window) -> String {
    use gpui_kit::test::TestWindowExt as _;
    window.find(FIELD).value().unwrap_or_default().to_string()
}
