//! The numbers of the lines of a source that has none of its own. Spec 23-1,
//! AC-11.

use skylog_core::source::LineSource;

/// Only what the trait asks for.
struct Lines(u64);

impl LineSource for Lines {
    fn line_count(&self) -> u64 {
        self.0
    }

    fn line(&self, index: u64) -> Option<String> {
        (index < self.0).then(|| format!("line {index}"))
    }
}

#[test]
fn ac11_the_number_of_a_line_is_its_index_also_past_the_last_line() {
    for count in [0, 3, 10, u64::MAX] {
        let source = Lines(count);
        for index in [0, 5, u64::MAX] {
            assert_eq!(source.number(index), index, "{count} lines");
        }
    }
}

#[test]
fn ac11_the_number_count_is_the_line_count() {
    for count in [0, 3, 10, u64::MAX] {
        assert_eq!(Lines(count).number_count(), count);
    }
}
