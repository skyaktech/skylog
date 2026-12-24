//! Snapshots of earlier loads. Spec M5-2, AC-19 to AC-21.

mod follow_load_support;
mod follow_support;

use std::fs;
use std::path::Path;

use follow_load_support::*;
use follow_support::*;
use skylog_core::file::{FileLog, Status};
use skylog_core::filter::{Case, Matches, Pattern, Scan};
use skylog_core::search::{Direction, Hit, Search};
use skylog_core::selection::TextPosition;
use skylog_core::source::LineSource;

// AC-19

/// How the file goes away from the path. A new one comes after it.
#[derive(Clone, Copy, Debug)]
enum Gone {
    Delete,
    Rename,
    RenameOver,
}

impl Gone {
    /// Takes the file away. Not for a rename over the path, which does both.
    fn remove(self, path: &Path) {
        match self {
            Self::Delete => fs::remove_file(path).expect("delete the file"),
            Self::Rename => {
                fs::rename(path, path.with_file_name("app.log.1")).expect("rename the file");
            }
            Self::RenameOver => {}
        }
    }

    fn bring(self, path: &Path, bytes: &[u8]) -> Writer {
        match self {
            Self::Delete | Self::Rename => Writer::create(path, bytes),
            Self::RenameOver => Writer::rename_over(path, bytes),
        }
    }
}

/// 300 lines, one of 40,000 bytes, and an open line.
fn with_long_line() -> Vec<u8> {
    let long = "é日 0123456789".repeat(2_500);
    assert_eq!(long.len(), 40_000);
    [
        &varied_content(300)[..],
        long.as_bytes(),
        b"\nthe open line",
    ]
    .concat()
}

fn check_earlier(gone: Gone) {
    let bytes = with_long_line();
    for size in [Some(64), None] {
        for read_before in [true, false] {
            let what = format!("{gone:?}, chunk size {size:?}, read before: {read_before}");
            let (_dir, path, writer) = new_file(&bytes);
            let following = follow(&path, by_hand(size));
            settle(&following);
            let snapshot = following.snapshot();
            let fresh = writer.fresh(size);
            let check = |when: &str| {
                let what = format!("{what}, {when}");
                assert_holds(&snapshot, &bytes, &what);
                assert_equal(&snapshot, &fresh, &what);
                assert_eq!(snapshot.file_len(), bytes.len() as u64, "{what}");
                assert_eq!(snapshot.generation(), 0, "{what}");
            };
            if read_before {
                check("at first");
            }

            gone.remove(&path);
            settle(&following);
            if read_before {
                check("with nothing at the path");
            }
            let other = gone.bring(&path, &varied_content(500));
            check_settled(&following, &other, size, 1, Status::Followed, &what);
            check("after the other file was loaded");
            // Nothing of the old file is shown in the new one either.
            check_settled(&following, &other, size, 1, Status::Followed, &what);
            drop(following);
            check("after the drop");
        }
    }
}

#[test]
fn ac19_snapshots_read_as_before_after_a_delete() {
    check_earlier(Gone::Delete);
}

#[test]
fn ac19_snapshots_read_as_before_after_a_rename() {
    check_earlier(Gone::Rename);
}

#[test]
fn ac19_snapshots_read_as_before_after_a_rename_over_the_path() {
    check_earlier(Gone::RenameOver);
}

// AC-20

fn text(source: &str) -> Pattern {
    Pattern::text(source, Case::Sensitive).expect("a valid text")
}

/// A scan and searches of a file of some MB. `None` of what is found is
/// expected where nothing matches.
struct Work {
    scan: Scan,
    searches: Vec<(Search, Option<Hit>)>,
}

/// The only line that has this text is number 40,000.
const ONCE: &str = "line 40000 plain";

impl Work {
    fn start(log: &FileLog) -> Self {
        let last = TextPosition {
            line: log.line_count() - 1,
            column: 0,
        };
        let first = TextPosition { line: 0, column: 0 };
        let hit = Some(Hit {
            line: 40_000,
            columns: 0..ONCE.len() as u64,
            wrapped: false,
        });
        let search =
            |source: &str, from, direction| Search::file(log, &text(source), from, direction, None);
        Self {
            scan: Scan::file(log, &text("plain")),
            searches: vec![
                (search(ONCE, first, Direction::Forward), hit.clone()),
                (search(ONCE, last, Direction::Backward), hit),
                (search("in no line", first, Direction::Forward), None),
                (search("in no line", last, Direction::Backward), None),
            ],
        }
    }

    fn check(self, expected: &Matches, when: &str) {
        let scan = self.scan;
        let found = guarded("the scan", move || scan.wait()).expect("the scan completes");
        assert_eq!(found, *expected, "started {when}");
        for (search, hit) in self.searches {
            let found = guarded("the search", move || search.wait());
            assert_eq!(found.expect("the search ends"), hit, "started {when}");
        }
    }
}

#[test]
fn ac20_scans_and_searches_of_an_earlier_load_find_what_they_would_have() {
    let bytes = some_mb();
    let lines = reference(&bytes);
    let plain = (0..)
        .zip(&lines)
        .filter(|(_, line)| line.contains("plain"))
        .map(|(index, _)| index);
    let expected = Matches::new(plain, lines.len() as u64);
    assert!(expected.len() > 10_000);

    let (_dir, path, _writer) = new_file(&bytes);
    let following = follow(&path, by_hand(Some(SMALL_CHUNK)));
    settle(&following);
    let snapshot = following.snapshot();
    let before = Work::start(&snapshot);
    let other = Writer::rename_over(&path, b"plain\nanother file\n");
    following.check().expect("look at the file");
    let meanwhile = Work::start(&snapshot);
    let size = Some(SMALL_CHUNK);
    check_settled(&following, &other, size, 1, Status::Followed, "the other");
    let after = Work::start(&snapshot);

    before.check(&expected, "before the rename");
    meanwhile.check(&expected, "right after the look");
    after.check(&expected, "after the load");
    drop(following);
    Work::start(&snapshot).check(&expected, "after the drop");
}

// AC-21

/// Runs `work`, and fails if anything panics or does not return.
fn without_panics(work: impl FnOnce() + Send + 'static) {
    watch_for_panics();
    guarded("AC-21", work);
    assert_no_panics();
}

#[test]
fn ac21_snapshots_of_every_load_of_a_file_that_is_cut() {
    without_panics(|| {
        for size in [Some(1), Some(3), None] {
            for bytes in [b"a\nb\nc\n".to_vec(), varied_content(300)] {
                let (_dir, path, mut writer) = new_file(&bytes);
                let following = follow(&path, by_hand(size));
                settle(&following);
                // Some are never read before the file is cut.
                let mut kept = vec![following.snapshot()];
                let half = bytes.len() / 2;
                for (cut, append) in [(half, "x\n"), (half - 1, "line x\n"), (0, "d\n")] {
                    writer.cut(cut);
                    settle(&following);
                    kept.push(following.snapshot());
                    writer.append(append.as_bytes());
                    settle(&following);
                    kept.push(following.snapshot());
                }
                assert_eq!(kept.last().map(FileLog::generation), Some(3));
                kept.iter().for_each(read_scan_and_search);
                drop(following);
                kept.iter().for_each(read_scan_and_search);
            }
        }
    });
}

#[test]
fn ac21_snapshots_of_every_load_of_a_file_that_is_rewritten() {
    without_panics(|| {
        for size in [Some(16), None] {
            for bytes in [b"aaa\nbbb\n".to_vec(), varied_content(5_000)] {
                let (_dir, path, mut writer) = new_file(&bytes);
                let following = follow(&path, by_hand(size));
                settle(&following);
                let first = following.snapshot();
                // Its long lines and its blocks are partly cached.
                for index in (0..first.line_count()).step_by(3) {
                    assert!(first.line(index).is_some());
                }
                let mut kept = vec![first];
                let last = bytes.len() - 1;
                let other = [b"line without an end ".repeat(3), b"\n\n\n".to_vec()].concat();
                for (at, piece) in [(1, &b"X"[..]), (last, b"X"), (0, &other)] {
                    writer.write_at(at, piece);
                    settle(&following);
                    kept.push(following.snapshot());
                }
                assert_eq!(kept.last().map(FileLog::generation), Some(3));
                kept.iter().for_each(read_scan_and_search);
                drop(following);
            }
        }
    });
}

/// A step at random.
fn random_step(state: &mut u64) -> Step {
    let bytes = varied_content((mix(state) % 200) as usize);
    match mix(state) % 6 {
        0 => Step::Append(bytes),
        1 => Step::Cut(mix(state) as usize),
        2 => Step::First(b'X'),
        3 => Step::RenameOver(bytes),
        4 => Step::Delete,
        _ => Step::New(bytes),
    }
}

#[test]
fn ac21_50_steps_at_random_without_waiting() {
    without_panics(|| {
        for seed in 0..10 {
            let mut state = seed;
            let mut world = World::new(&varied_content(300));
            let size = [Some(16), None][seed as usize % 2];
            let following = follow(&world.path, events_and_polls(size));
            let mut kept = vec![following.snapshot()];
            for number in 0..50 {
                world.apply(&random_step(&mut state));
                let _ = (following.progress(), following.status(), following.error());
                if number % 5 == 0 {
                    let _ = following.check();
                }
                let snapshot = following.snapshot();
                let _ = snapshot.line(snapshot.line_count() / 2);
                kept.push(snapshot);
            }
            kept.iter().step_by(4).for_each(read_scan_and_search);
            let _ = following.check();
            read_scan_and_search(&following.snapshot());
            drop(following);
        }
    });
}
