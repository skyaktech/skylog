//! What the tests of spec 85 in the modules `copy_*.rs` share: a copy from a
//! log that is large enough to run while the next step comes, and what it did
//! once it has ended.
//!
//! A copy works only when the executor runs. From Cmd-C to the step that
//! should count, a test uses only what does not run it: `Ui::act`, `press`,
//! `type_text`, `read` and clicks, and never `settle`, `wait` or `idle`.

use gpui_kit::{Action, Focusable as _, TestAppContext};
use skylog_core::source::{LineSource as _, SyntheticLog};

use crate::filter_ui::{Ui, generated, grouped, menu_item};

/// The lines of the log of the large copy.
pub const LINES: u64 = 200_000;
/// What the clipboard has before Cmd-C.
pub const BEFORE: &str = "on the clipboard before";

/// The generated log of `lines` lines, which has the keys.
pub async fn log_of(lines: u64, cx: &mut TestAppContext) -> Ui {
    let mut ui = Ui::start(generated(lines), cx).await;
    ui.wait_for_status(&format!("{} lines", grouped(lines)))
        .await;
    ui.wait_for_log_focus().await;
    ui.settle();
    ui
}

/// The generated log of [`LINES`] lines, with the large copy just started.
pub async fn large_copy(cx: &mut TestAppContext) -> Ui {
    let mut ui = log_of(LINES, cx).await;
    ui.start_copy(LINES);
    ui
}

/// What the tests of spec 85 do and read.
pub trait Copies {
    /// Puts [`BEFORE`] on the clipboard, selects all `lines` lines of the log
    /// and presses Cmd-C. The copy has not worked yet.
    fn start_copy(&mut self, lines: u64);
    /// Asserts that the pane has the keys and all `lines` lines selected.
    fn assert_all_selected(&mut self, lines: u64, when: &str);
    /// Asserts that the copy has not written yet. Without it the step that
    /// comes next proves nothing.
    fn assert_still_runs(&mut self);
    /// Sends `action` to what has the keys, without a key.
    fn send(&mut self, action: impl Action);
    /// Sends what the item `Copy` of the menu `Edit` sends.
    fn send_edit_copy(&mut self);
    fn clipboard(&mut self) -> String;
    /// Lets the copies end, and asserts that the clipboard then has `text`.
    fn assert_dropped(&mut self, text: &str);
    /// Lets the copies end, and asserts that the clipboard then has the lines
    /// of the log.
    fn assert_lands(&mut self);
}

impl Copies for Ui {
    #[track_caller]
    fn start_copy(&mut self, lines: u64) {
        self.set_clipboard(BEFORE);
        self.press("secondary-a");
        self.assert_all_selected(lines, "after Cmd-A");
        self.press("secondary-c");
        self.assert_still_runs();
    }

    #[track_caller]
    fn assert_all_selected(&mut self, lines: u64, when: &str) {
        let view = self.view();
        let has_keys = self.read(|window, cx| view.read(cx).focus_handle(cx).is_focused(window));
        assert!(has_keys, "{when}: the pane does not have the keys");
        let selection = self.selection();
        let selected =
            selection.map(|range| (range.start.line, range.start.column, range.end.line));
        assert_eq!(
            selected,
            Some((0, 0, lines - 1)),
            "{when}: not all lines are selected"
        );
    }

    #[track_caller]
    fn assert_still_runs(&mut self) {
        assert_eq!(
            shortened(&self.clipboard()),
            BEFORE,
            "the copy is done already, so this proves nothing"
        );
    }

    fn send(&mut self, action: impl Action) {
        self.act(|window, cx| window.dispatch_action(Box::new(action), cx));
    }

    fn send_edit_copy(&mut self) {
        let copy = self.cx.update(|cx| menu_item("Edit", "Copy", cx));
        self.act(|window, cx| window.dispatch_action(copy, cx));
    }

    #[track_caller]
    fn clipboard(&mut self) -> String {
        self.cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .expect("text on the clipboard")
    }

    #[track_caller]
    fn assert_dropped(&mut self, text: &str) {
        self.settle();
        assert_eq!(
            shortened(&self.clipboard()),
            text,
            "the clipboard once the copy has ended"
        );
    }

    #[track_caller]
    fn assert_lands(&mut self) {
        self.settle();
        let clipboard = self.clipboard();
        let first = SyntheticLog::new(LINES).line(0).expect("a first line");
        assert!(
            clipboard.len() > 1_000_000 && clipboard.starts_with(&first),
            "the copy did not land: the clipboard has {:?}",
            shortened(&clipboard)
        );
    }
}

/// A text that a message can show: a copy that landed has many MB.
fn shortened(text: &str) -> String {
    if text.len() <= 100 {
        return text.to_string();
    }
    let start: String = text.chars().take(40).collect();
    format!("{start}… of {} bytes", text.len())
}
