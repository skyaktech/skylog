//! The text of a search that runs. Spec M4-2, AC-24.

use skylog::status;

#[test]
fn ac24_the_part_that_is_searched_rounded_down() {
    for (done, total, text) in [
        (0, 0, "Searching 0%"),
        (0, 100, "Searching 0%"),
        (42, 100, "Searching 42%"),
        (1, 3, "Searching 33%"),
        (2, 3, "Searching 66%"),
        (999, 1_000, "Searching 99%"),
        (100, 100, "Searching 100%"),
        (101, 100, "Searching 100%"),
    ] {
        assert_eq!(
            status::searching(done, total),
            text,
            "for {done} of {total}"
        );
    }
}

#[test]
fn ac24_numbers_near_the_largest_do_not_overflow() {
    for (done, total, text) in [
        (1, u64::MAX, "Searching 0%"),
        (u64::MAX / 2, u64::MAX, "Searching 49%"),
        (u64::MAX - 1, u64::MAX, "Searching 99%"),
        (u64::MAX, u64::MAX, "Searching 100%"),
    ] {
        assert_eq!(
            status::searching(done, total),
            text,
            "for {done} of {total}"
        );
    }
}
