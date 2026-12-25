//! The earlier file is watched no longer, and closed. Spec M5-3, AC-30.

use std::thread;

use gpui_kit::TestAppContext;

use crate::files::file_id;
use crate::filter_ui::{Chip, keep_drop};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    A_SECOND, Log, WATCH, init, on, rest, wait_for_handles, wait_until_shown, watched, window_on,
};
use crate::scan_ui::Mode;
use crate::split_ui::Split as _;

#[gpui_kit::test]
async fn ac30_another_file_is_opened(cx: &mut TestAppContext) {
    let mut first = Log::new("first.log", &keep_drop(1_000));
    let mut second = Log::table();
    let chips = [Chip::include("i")];
    let mut ui = watched(Mode::Split, &first.path, &chips, cx).await;
    first.append("keep late\n");
    wait_until_shown(&mut ui, &first.path, &on(&chips)).await;

    ui.choose(&second.path);
    wait_until_shown(&mut ui, &second.path, &on(&chips)).await;
    rest(&mut ui).await;
    let before = (ui.status(), ui.chips(), ui.states());
    // Only the handle of the test is left.
    wait_for_handles(&mut ui.cx, file_id(&first.path), 1);
    first.append("i am late\n");
    thread::sleep(A_SECOND);
    ui.assert_states_stay(&before.2, "after an append to the first file")
        .await;
    assert_eq!((ui.status(), ui.chips(), ui.states()), before);

    second.append("INFO late\n");
    ui.wait_until("the second file", 7, |ui| {
        ui.count_in(crate::split_ui::Pane::Upper)
    })
    .await;
    assert_eq!(handles_of(&first), 1, "the first file was opened again");
}

fn handles_of(log: &Log) -> usize {
    for _ in 0..1_000 {
        if let Some(count) = crate::follow_ui::handles(file_id(&log.path)) {
            return count;
        }
        thread::yield_now();
    }
    panic!("no complete look at /dev/fd");
}

/// A row of files, each opened while the one before is still written to.
#[gpui_kit::test]
async fn ac30_files_opened_in_a_row(cx: &mut TestAppContext) {
    let mut logs: Vec<Log> = (0..5)
        .map(|n| Log::new("keep.log", &keep_drop(1_000 + n * 100)))
        .collect();
    let chips = [Chip::include("keep")];
    let mut ui = watched(Mode::Split, &logs[0].path, &chips, cx).await;
    for n in 1..logs.len() {
        logs[n - 1].append("keep late\n");
        ui.choose(&logs[n].path);
        logs[n - 1].append("keep later\n");
        ui.idle(n).await;
    }
    let last = logs.last().expect("a log").path.clone();
    wait_until_shown(&mut ui, &last, &on(&chips)).await;
    for log in &logs[..4] {
        wait_for_handles(&mut ui.cx, file_id(&log.path), 1);
    }
    logs[4].append("keep late\n");
    logs[0].append("keep even later\n");
    ui.wait_for_status("468 of 1,401 lines").await;
    ui.idle(WATCH).await;
    assert_eq!(ui.left_status(), "468 of 1,401 lines", "later");
}

#[gpui_kit::test]
async fn ac30_the_window_is_closed(cx: &mut TestAppContext) {
    let mut log = Log::new("keep.log", &keep_drop(1_000));
    let other = Log::table();
    init(cx);
    let chips = [Chip::include("keep")];
    let mut stays = window_on(Mode::Split, &other.path, &[], cx).await;
    let mut ui = window_on(Mode::Split, &log.path, &chips, cx).await;
    log.append("keep late\n");
    wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
    ui.close();
    log.append("keep later\n");
    wait_for_handles(&mut stays.cx, file_id(&log.path), 1);
    assert_eq!(stays.left_status(), "6 lines", "the other window");
}
