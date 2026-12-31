//! Whatever is done to the file, nothing crashes. Spec M5-3, AC-29.

use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    os::unix::fs::FileExt as _,
    panic,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Once,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use gpui_kit::{Modifiers, TestAppContext};

use crate::chip_ui::panes;
use crate::files::GUARD;
use crate::filter_ui::{Chip, Ui, keep_drop, keep_drop_line};
use crate::find_ui::Find as _;
use crate::follow_ui::{FOLLOW_KEY, Log, assert_as_fresh, on, random, watched};
use crate::scan_ui::Mode;
use crate::split_ui::Split as _;

const STEPS: u64 = 200;
/// How many things the window must have done before the writer may end. A
/// slow machine does fewer of them in the time of [`STEPS`] steps, and the
/// writer then goes on, as long as the window still does one now and then:
/// no test depends on how fast the window is.
const ACTS: u64 = 20;

/// Panics on the threads of the app and of the writer, which no test would
/// see otherwise.
static PANICS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn watch_for_panics() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let before = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let thread = thread::current();
            let name = thread.name().unwrap_or("unnamed");
            // A test runs on a thread with its own name, a path.
            if !name.contains("::") && name != "main" {
                PANICS
                    .lock()
                    .expect("the list of panics")
                    .push(format!("{name}: {info}"));
            }
            before(info);
        }));
    });
}

/// `count` lines from a random one on, the last one now and then without its
/// line ending.
fn lines(state: &mut u64, count: u64) -> String {
    let first = random(state, 100_000);
    let mut text: String = (first..first + count)
        .map(|index| format!("{}\n", keep_drop_line(index)))
        .collect();
    if random(state, 3) == 0 {
        text.pop();
    }
    text
}

/// One thing done to the file. Each works also when no file is at the path.
fn step(path: &Path, state: &mut u64) {
    let len = fs::metadata(path).map_or(0, |metadata| metadata.len());
    match random(state, 12) {
        0..6 => {
            if let Ok(mut file) = OpenOptions::new().append(true).open(path) {
                let count = 1 + random(state, 200);
                file.write_all(lines(state, count).as_bytes())
                    .expect("append");
            }
        }
        6 => {
            if let Ok(file) = OpenOptions::new().write(true).open(path) {
                file.set_len(random(state, len + 1)).expect("cut");
            }
        }
        7 => {
            if let Ok(file) = OpenOptions::new().write(true).open(path) {
                file.write_all_at(lines(state, 3).as_bytes(), 0)
                    .expect("write over the start");
            }
        }
        8 | 9 => {
            let other = path.with_file_name("other.log");
            let count = random(state, 1_000);
            fs::write(&other, lines(state, count)).expect("write another file");
            fs::rename(&other, path).expect("rename it over the path");
        }
        10 => {
            let _ = fs::remove_file(path);
        }
        _ => {
            let count = random(state, 1_000);
            fs::write(path, lines(state, count)).expect("write the file anew");
        }
    }
}

/// Does [`STEPS`] random steps, and more until the window has done over
/// [`ACTS`] things, which `acted` counts. Leaves a file at the path.
fn storm(path: PathBuf, seed: u64, acted: &AtomicU64, done: &AtomicBool) {
    let mut state = seed;
    let mut steps = 0;
    // A window that does nothing any more fails the test: the writer ends
    // when nothing new was done for half the guard. How long the window took
    // for all it did is not counted, so a slow machine is no failure.
    let mut last = (0, Instant::now());
    loop {
        let acts = acted.load(Ordering::Acquire);
        if acts != last.0 {
            last = (acts, Instant::now());
        }
        if steps >= STEPS && (acts > ACTS || last.1.elapsed() >= GUARD / 2) {
            break;
        }
        step(&path, &mut state);
        steps += 1;
        thread::sleep(Duration::from_millis(random(&mut state, 25)));
    }
    if !path.exists() {
        fs::write(&path, keep_drop(700)).expect("write the last file");
    }
    // Something passes the chips and something does not.
    let mut file = OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("open the last file");
    file.write_all(format!("\n{}", lines(&mut state, 200)).as_bytes())
        .expect("append to the last file");
    done.store(true, Ordering::Release);
}

/// Closes the dialog `Cannot copy`, if it came. No other alert may come.
async fn dismiss_alert(ui: &mut Ui) {
    let start = Instant::now();
    while let Some((title, _)) = ui.alert() {
        assert_eq!(title, "Cannot copy", "another dialog came");
        assert!(start.elapsed() < GUARD, "the dialog does not close");
        ui.press("escape");
        ui.idle(5).await;
    }
}

/// One thing that the user does. Nothing here calls `Ui::settle`.
async fn act(ui: &mut Ui, chips: &mut Vec<Chip>, state: &mut u64, number: u64) {
    let on_screen = panes(ui);
    let pane = on_screen[random(state, on_screen.len() as u64) as usize];
    let number_in = |ui: &mut Ui, state: &mut u64| {
        let rows = ui.numbers_in(pane);
        (!rows.is_empty()).then(|| rows[random(state, rows.len() as u64) as usize])
    };
    match random(state, 12) {
        0 => {
            let keys = [
                "up", "down", "pageup", "pagedown", "home", "end", "left", "right",
            ];
            ui.press(keys[random(state, keys.len() as u64) as usize]);
        }
        1 => {
            let y = random(state, 2_000) as f32 - 1_000.0;
            ui.wheel_in(pane, 0.0, y);
        }
        2 => {
            // The row may go in the frame in which it is looked up.
            let at = row_middle(ui, pane, state);
            if let Some(at) = at {
                ui.click_at(at, 1 + random(state, 3) as usize, Modifiers::default());
            }
        }
        3 => {
            if let Some(at) = row_middle(ui, pane, state) {
                ui.click_at(
                    at,
                    1,
                    Modifiers {
                        shift: true,
                        ..Modifiers::default()
                    },
                );
            }
        }
        4 => {
            ui.press("secondary-a");
            ui.press("secondary-c");
        }
        5 => ui.press("secondary-c"),
        6 if chips.len() < 4 => {
            let chip = match number % 3 {
                0 => Chip::include(&format!("keep {}", number % 100)),
                1 => Chip::include(&format!("drop {}", number % 100)),
                _ => Chip::exclude(&format!("{}$", number % 100)).regex(),
            };
            if chips.iter().all(|other| other.label() != chip.label()) {
                ui.add_now(&chip);
                chips.push(chip);
                ui.press("escape");
            }
        }
        7 | 8 if chips.len() > 2 => {
            // The number on a chip may move the × from under a click.
            for _ in 0..50 {
                if ui.chip_count() == chips.len() {
                    ui.remove_chip_now(0);
                }
            }
            chips.remove(0);
            assert_eq!(ui.chip_count(), chips.len(), "removing a chip");
        }
        9 => {
            ui.paste_find(["keep", "drop 7", "zebra"][random(state, 3) as usize]);
            ui.press("enter");
            ui.press("shift-enter");
            ui.idle(3).await;
            ui.press("escape");
        }
        10 => {
            if let Some(line) = number_in(ui, state) {
                ui.press("secondary-l");
                ui.idle(2).await;
                ui.type_text(&(line + random(state, 50)).to_string());
                ui.press("enter");
                // The line may be gone or hidden, and the dialog says so.
                let start = Instant::now();
                while ui.dialogs() > 0 {
                    assert!(start.elapsed() < GUARD, "the dialog does not close");
                    ui.press("escape");
                    ui.idle(5).await;
                }
            }
        }
        11 => ui.press(FOLLOW_KEY),
        _ => {}
    }
}

/// The middle of the text of a random row of `pane`, from one frame.
fn row_middle(
    ui: &mut Ui,
    pane: crate::split_ui::Pane,
    state: &mut u64,
) -> Option<gpui_kit::Point<gpui_kit::Pixels>> {
    let view = ui.pane(pane);
    let pick = random(state, 1_000) as usize;
    ui.read(|_, cx| {
        let view = view.read(cx);
        let frame = view.frame()?;
        let row = frame.rows.get(pick.checked_rem(frame.rows.len())?)?;
        let y = row.top + gpui_kit::px(view.viewport().line_height / 2.0);
        Some(gpui_kit::point(
            frame.text.left() + frame.column_width * 2.5,
            y.max(frame.bounds.top()).min(frame.bounds.bottom()),
        ))
    })
}

async fn assert_survives(mode: Mode, seed: u64, cx: &mut TestAppContext) {
    watch_for_panics();
    let log = Log::new("app.log", &keep_drop(2_000));
    let mut chips = vec![Chip::include("keep"), Chip::include("drop 1")];
    let mut ui = watched(mode, &log.path, &chips, cx).await;
    let done = Arc::new(AtomicBool::new(false));
    let acted = Arc::new(AtomicU64::new(0));
    let writer = thread::spawn({
        let (path, done, acted) = (log.path.clone(), Arc::clone(&done), Arc::clone(&acted));
        move || storm(path, seed, &acted, &done)
    });

    let mut state = seed + 1;
    let mut number = 0;
    // Since when the window has done enough for the writer to end.
    let mut enough: Option<Instant> = None;
    while !done.load(Ordering::Acquire) {
        assert!(
            !writer.is_finished() || done.load(Ordering::Acquire),
            "the writer failed"
        );
        if let Some(since) = enough {
            assert!(since.elapsed() < GUARD, "the writer did not end");
        }
        dismiss_alert(&mut ui).await;
        act(&mut ui, &mut chips, &mut state, number).await;
        number += 1;
        acted.store(number, Ordering::Release);
        if number > ACTS && enough.is_none() {
            enough = Some(Instant::now());
        }
        ui.idle(1 + random(&mut state, 4) as usize).await;
    }
    writer.join().expect("the writer failed");
    assert!(number > ACTS, "only {number} things were done meanwhile");

    ui.idle(50).await;
    dismiss_alert(&mut ui).await;
    let labels: Vec<String> = chips.iter().map(Chip::label).collect();
    assert_eq!(ui.labels(), labels, "the chips");
    if ui.bar_open() {
        ui.open_find();
        ui.press("escape");
    }
    let when = format!("{mode:?}, after the storm");
    assert_as_fresh(&mut ui, &log.path, &on(&chips), &when).await;
    ui.close();
    let panics = PANICS.lock().expect("the list of panics");
    assert!(panics.is_empty(), "panics in the background: {panics:?}");
}

#[gpui_kit::test]
async fn ac29_a_storm_while_split(cx: &mut TestAppContext) {
    assert_survives(Mode::Split, 1, cx).await;
}

#[gpui_kit::test]
async fn ac29_a_storm_in_place(cx: &mut TestAppContext) {
    assert_survives(Mode::InPlace, 2, cx).await;
}
