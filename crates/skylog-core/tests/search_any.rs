//! Any content, chunk size, pattern and place against the naive search, over
//! all lines and among some. Spec M4-1, AC-8, and AC-14 for any set.

mod search_support;

use proptest::prelude::*;
use proptest::sample::Index;
use search_support::*;
use skylog_core::filter::{Case, Matches};
use skylog_core::selection::TextPosition;

fn fragment() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        5 => Just(b"\n".to_vec()),
        2 => Just(b"\r".to_vec()),
        3 => Just(b"\r\n".to_vec()),
        2 => Just(b"\t".to_vec()),
        4 => "[abc ]{1,6}".prop_map(String::into_bytes),
        1 => "[ABCK]{1,3}".prop_map(String::into_bytes),
        3 => prop::sample::select(vec![
            "é", "É", "\u{212A}", "\u{FFFD}", "\u{FEFF}", "\u{200B}", "\u{301}", "日", "本", "😀",
        ])
        .prop_map(|text| text.as_bytes().to_vec()),
        1 => prop::sample::select(vec![&b"\xC3"[..], b"\xE2\x82", b"\xEF\xBB", b"\xE6\x97"])
            .prop_map(<[u8]>::to_vec),
        1 => prop::sample::select(vec![0x80u8, 0xBF, 0xC0, 0xFE, 0xFF])
            .prop_map(|byte| vec![byte]),
    ]
}

/// Small files, and files of well over 300 lines. None starts as UTF-16
/// does, which `open` refuses.
fn any_content() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        1 => Just(Vec::new()),
        8 => prop::collection::vec(fragment(), 0..40),
        8 => prop::collection::vec(fragment(), 1_100..2_000),
    ]
    .prop_map(|fragments| fragments.concat())
    .prop_filter("UTF-16", |bytes| {
        !bytes.starts_with(b"\xFF\xFE") && !bytes.starts_with(b"\xFE\xFF")
    })
}

/// Content with a chunk size from 1 byte to larger than the file. `None` is
/// the default chunk size.
fn content_and_chunk() -> impl Strategy<Value = (Vec<u8>, Option<usize>)> {
    any_content().prop_flat_map(|bytes| {
        let len = bytes.len();
        let chunk = prop_oneof![
            1 => Just(None),
            3 => (1..=8usize).prop_map(Some),
            3 => (1..=len + 1).prop_map(Some),
            3 => (len + 1..=2 * len + 2).prop_map(Some),
        ];
        (Just(bytes), chunk)
    })
}

const TEXTS: [&str; 15] = [
    "a", "b", "ab", "aa", "a b", "c", "é", "É", "A", "k", "\r", " ", "\t", "日", "\u{200B}",
];

const REGEXES: [&str; 23] = [
    "a.",
    "^a",
    "b$",
    "ab?",
    "[ab]+c",
    "a.*b",
    r"\s",
    r"\r",
    "^$",
    r"\Aa",
    r"b\z",
    ".",
    ".*",
    "z*",
    r"\bab?",
    "(?-u:a.b)",
    r"\x{FFFD}",
    "é$",
    "^k",
    r"(?-u)[\x80-\xBF]",
    r"(?-u)\xE6|\x97\xA5.?",
    r"(?-u)[\xC0-\xFF]",
    r"\t.",
];

fn some_pattern() -> impl Strategy<Value = What> {
    let case = prop_oneof![Just(Case::Sensitive), Just(Case::Insensitive)];
    let what = prop_oneof![
        prop::sample::select(TEXTS.to_vec()).prop_map(text),
        prop::sample::select(REGEXES.to_vec()).prop_map(regex),
    ];
    (what, case).prop_map(|(what, case)| What { case, ..what })
}

/// Any line up to two past the last, and any column up to two past the end
/// of the line. `None` is `u64::MAX`.
#[derive(Clone, Debug)]
struct Place {
    line: Option<Index>,
    column: Option<Index>,
}

impl Place {
    fn of(&self, lines: &[&[u8]]) -> TextPosition {
        // The last line is `line_count - 1`: two past it is one more index.
        let line = self.line.map(|line| line.index(lines.len() + 2));
        let width = line
            .and_then(|line| lines.get(line))
            .map_or(0, |text| width_of(text));
        let column = self.column.map(|column| column.index(width as usize + 3));
        at(
            line.map_or(u64::MAX, |line| line as u64),
            column.map_or(u64::MAX, |column| column as u64),
        )
    }
}

fn place() -> impl Strategy<Value = Place> {
    let index = || prop::option::weighted(0.9, any::<Index>());
    (index(), index()).prop_map(|(line, column)| Place { line, column })
}

/// Lines among the first `covered` of a log, which may be fewer than it has
/// or more.
#[derive(Clone, Debug)]
struct Set {
    covered: Index,
    /// Of 100 lines, about how many are in it.
    percent: u64,
    seed: u64,
}

impl Set {
    fn of(&self, line_count: usize) -> Matches {
        let covered = self.covered.index(line_count + 6) as u64;
        let mut state = self.seed;
        let lines: Vec<u64> = (0..covered)
            .filter(|_| mix(&mut state) % 100 < self.percent)
            .collect();
        Matches::new(lines, covered)
    }
}

fn some_set() -> impl Strategy<Value = Set> {
    let percent = prop::sample::select(vec![1u64, 10, 50, 90, 100]);
    (any::<Index>(), percent, any::<u64>()).prop_map(|(covered, percent, seed)| Set {
        covered,
        percent,
        seed,
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn ac8_any_content_chunk_size_pattern_and_place(
        (bytes, chunk_size) in content_and_chunk(),
        patterns in prop::collection::vec(some_pattern(), 1..4),
        places in prop::collection::vec(place(), 1..5),
    ) {
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", &bytes);
        let log = Log::File(open(&path, chunk_size));
        let lines = split_lines(&bytes);
        for what in patterns {
            let hits = hits_of_file(&bytes, what);
            let pattern = what.pattern();
            for from in places.iter().map(|place| place.of(&lines)) {
                for direction in BOTH {
                    prop_assert_eq!(
                        log.find(&pattern, from, direction, None),
                        rule(&hits, from, direction),
                        "{:?}, {:?} from {:?}", what, direction, from
                    );
                }
            }
        }
    }

    #[test]
    fn ac14_any_content_chunk_size_pattern_and_place_among_any_set(
        (bytes, chunk_size) in content_and_chunk(),
        what in some_pattern(),
        sets in prop::collection::vec(some_set(), 1..4),
        places in prop::collection::vec(place(), 1..5),
    ) {
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", &bytes);
        let lines = split_lines(&bytes);
        let texts: Vec<String> = lines
            .iter()
            .map(|line| String::from_utf8_lossy(line).into_owned())
            .collect();
        let pattern = what.pattern();
        let logs = [
            (Log::File(open(&path, chunk_size)), hits_of_file(&bytes, what)),
            (Log::lines(Lines::new(&texts)), hits_of_lines(&texts, what)),
        ];
        for set in &sets {
            let among = set.of(lines.len());
            for (log, hits) in &logs {
                let hits: Vec<Found> = hits
                    .iter()
                    .filter(|(line, _)| among.contains(*line))
                    .cloned()
                    .collect();
                for from in places.iter().map(|place| place.of(&lines)) {
                    for direction in BOTH {
                        prop_assert_eq!(
                            log.find(&pattern, from, direction, Some(&among)),
                            rule(&hits, from, direction),
                            "{:?}, {:?} from {:?} in {}", what, direction, from, log.name()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn ac8_many_lines_with_every_pattern() {
    let mut bytes = Vec::new();
    for i in 0..500usize {
        let text = match i % 8 {
            0 => "a b c".to_string(),
            1 => format!("ab{}c\r", "b".repeat(i % 5)),
            2 => String::new(),
            3 => "É k \u{212A} a\u{FFFD}b".to_string(),
            4 => "b\ra\u{200B}aa".to_string(),
            5 => "AB\tab日本".to_string(),
            6 => "日\ta".to_string(),
            _ => "cab".to_string(),
        };
        bytes.extend_from_slice(text.as_bytes());
        if i % 5 == 0 {
            bytes.push(0xFF);
        }
        bytes.extend_from_slice(if i % 3 == 0 { b"\r\n" } else { b"\n" });
    }
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let places = [
        at(0, 0),
        at(101, 2),
        at(250, u64::MAX),
        at(333, 9),
        at(500, 0),
    ];
    for chunk_size in [Some(1), Some(64), None] {
        let log = Log::File(open(&path, chunk_size));
        for case in [Case::Sensitive, Case::Insensitive] {
            let all = TEXTS.into_iter().map(text).chain(REGEXES.map(regex));
            for what in all.map(|what| What { case, ..what }) {
                check(&log, what, &hits_of_file(&bytes, what), &places);
            }
        }
    }
}
