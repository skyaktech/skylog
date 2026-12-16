//! The texts of the status bar.

use skylog::status;
use skylog_core::file::Progress;

#[test]
fn ac14_the_number_of_lines() {
    for (count, text) in [
        (0, "0 lines"),
        (1, "1 line"),
        (2, "2 lines"),
        (999, "999 lines"),
        (1_000, "1,000 lines"),
        (1_234_567, "1,234,567 lines"),
        (64_000_000, "64,000,000 lines"),
    ] {
        assert_eq!(status::lines(count), text, "for {count}");
    }
}

#[test]
fn ac15_the_size_of_the_file() {
    for (bytes, text) in [
        (0, "0 bytes"),
        (1, "1 byte"),
        (999, "999 bytes"),
        (1000, "1.00 KB"),
        (999_999, "999.99 KB"),
        (1_234_567, "1.23 MB"),
        (999_999_999, "999.99 MB"),
        (8_000_000_000, "8.00 GB"),
        (17_592_186_044_416, "17.59 TB"),
    ] {
        assert_eq!(status::size(bytes), text, "for {bytes}");
    }
}

#[test]
fn ac16_the_part_that_is_indexed_rounded_down() {
    for (indexed, total, text) in [
        (0, 0, "Indexing 0%"),
        (0, 100, "Indexing 0%"),
        (42, 100, "Indexing 42%"),
        (1, 3, "Indexing 33%"),
        (2, 3, "Indexing 66%"),
        (999, 1000, "Indexing 99%"),
        (100, 100, "Indexing 100%"),
    ] {
        assert_eq!(
            status::indexing(Progress { indexed, total }),
            text,
            "for {indexed} of {total}"
        );
    }
}

#[test]
fn ac16_numbers_near_the_largest_do_not_overflow() {
    for (indexed, total, text) in [
        (u64::MAX / 2, u64::MAX, "Indexing 49%"),
        (u64::MAX - 1, u64::MAX, "Indexing 99%"),
        (u64::MAX, u64::MAX, "Indexing 100%"),
        (1, u64::MAX, "Indexing 0%"),
    ] {
        assert_eq!(
            status::indexing(Progress { indexed, total }),
            text,
            "for {indexed} of {total}"
        );
    }
}
