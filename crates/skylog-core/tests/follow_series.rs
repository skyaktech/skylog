//! Any series of appends, cuts, rewrites and other files. Spec M5-2, AC-22.
//! By hand, with a settle after each step.

mod follow_load_support;
mod follow_support;

use follow_load_support::*;
use follow_support::*;
use proptest::prelude::*;
use skylog_core::file::FileLog;
use skylog_core::filter::{Case, Matches, Pattern, Scan};

fn matches(log: &FileLog, pattern: &Pattern) -> Matches {
    let scan = Scan::file(log, pattern);
    guarded("the scan", move || scan.wait()).expect("the scan completes")
}

fn check_series(opened: &[u8], steps: &[Step], size: Option<usize>) {
    let patterns = [
        Pattern::text("a", Case::Insensitive).expect("a valid text"),
        Pattern::regex("^$", Case::Sensitive).expect("a valid regex"),
    ];
    let mut world = World::new(opened);
    let following = follow(&world.path, by_hand(size));
    let check = |world: &World, what: &str| {
        let (writer, loads) = (&world.writer, world.loads);
        let snapshot = check_settled(&following, writer, size, loads, world.status(), what);
        let fresh = writer.fresh(size);
        for pattern in &patterns {
            let found = matches(&snapshot, pattern);
            assert_eq!(found, matches(&fresh, pattern), "{what}: {pattern:?}");
        }
    };
    check(&world, "at first");
    for (number, step) in steps.iter().enumerate() {
        world.apply(step);
        check(&world, &format!("step {number}, chunk size {size:?}"));
    }
}

proptest! {
    #![proptest_config(small_cases())]

    #[test]
    fn ac22_any_series_of_steps(
        opened in unmarked_content(),
        steps in prop::collection::vec(some_step(), 0..=12),
        size in chunk_for(2_000),
    ) {
        check_series(&opened, &steps, size);
    }
}

#[test]
fn ac22_every_step_after_every_other() {
    let steps = || {
        let new = varied_content(20);
        [
            Step::Append(b"a\nopen".to_vec()),
            Step::Cut(9),
            Step::First(b'\n'),
            Step::RenameOver(new.clone()),
            Step::Delete,
            Step::New(new),
        ]
    };
    for size in [Some(1), Some(7), None] {
        let mut series = Vec::new();
        for first in steps() {
            for second in steps() {
                series.extend([first.clone(), second]);
            }
        }
        check_series(&varied_content(10), &series, size);
    }
}

#[test]
fn ac22_a_file_that_is_emptied_and_filled() {
    let steps = [
        Step::Cut(0),
        Step::Append(b"b\n".to_vec()),
        Step::Delete,
        Step::Cut(0),
        Step::Append(b"a".to_vec()),
        Step::First(b'b'),
        Step::New(Vec::new()),
        Step::Append(b"a\n\nb".to_vec()),
    ];
    for size in [Some(1), None] {
        check_series(b"", &steps, size);
    }
}
