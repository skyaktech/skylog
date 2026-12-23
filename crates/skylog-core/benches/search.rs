//! Searching the 8 GB log of 64M lines of the bench `filter`, in the RAM
//! cache: the next and the previous match near a random place, and searches
//! for what no line has, which go through the whole log.
//!
//! Run with `cargo bench -p skylog-core --bench search`. The file is what
//! `generate-log` writes without options, made if it is missing or of
//! another size.

use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use std::{fs, io};

use criterion::{Criterion, SamplingMode, criterion_group, criterion_main};
use skylog_core::file::FileLog;
use skylog_core::filter::{Case, Matches, Pattern, Scan};
use skylog_core::search::{Direction, Hit, Search};
use skylog_core::selection::TextPosition;
use skylog_core::source::LineSource;

const LINES: u64 = 64_000_000;
const FILE_BYTES: u64 = 8_000_000_000;
/// How many places the search for `INFO` starts at before it starts over.
const PLACES: usize = 4096;

/// The default file of `generate-log`, made if it is missing or wrong.
fn log_file() -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("generate-log-default.log");
    match fs::metadata(&path) {
        Ok(metadata) if metadata.len() == FILE_BYTES => return path,
        Ok(_) => fs::remove_file(&path).expect("remove the log of the wrong size"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot read {}: {error}", path.display()),
    }
    eprintln!("Writing {} ({FILE_BYTES} bytes)...", path.display());
    let status = Command::new(env!("CARGO_BIN_EXE_generate-log"))
        .arg(&path)
        .status()
        .expect("run generate-log");
    assert!(status.success(), "generate-log failed: {status}");
    path
}

/// `PLACES` numbers below `below`, spread evenly, the same in every run.
fn places(below: u64) -> Vec<u64> {
    // SplitMix64 from a fixed seed.
    let mut state: u64 = 0x5eed;
    (0..PLACES)
        .map(|_| {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            (z ^ (z >> 31)) % below
        })
        .collect()
}

fn text(text: &str) -> Pattern {
    Pattern::text(text, Case::Sensitive).expect("a valid text")
}

fn find(
    log: &FileLog,
    pattern: &Pattern,
    line: u64,
    direction: Direction,
    among: Option<&Matches>,
) -> Option<Hit> {
    let from = TextPosition { line, column: 0 };
    Search::file(log, pattern, from, direction, among)
        .wait()
        .expect("the search ends")
}

fn search(c: &mut Criterion) {
    let path = log_file();
    let log = FileLog::open(&path).expect("open the log");
    assert_eq!(log.line_count(), LINES, "lines in {}", path.display());
    let mut group = c.benchmark_group("search");

    let info = text("INFO");
    let places = places(LINES);
    for (name, direction) in [
        ("the next INFO from a random place", Direction::Forward),
        ("the INFO before a random place", Direction::Backward),
    ] {
        let mut next = 0;
        group.bench_function(name, |b| {
            b.iter(|| {
                let line = places[next % places.len()];
                next += 1;
                find(&log, black_box(&info), line, direction, None).expect("INFO is common")
            });
        });
    }

    // A few runs per sample are enough.
    group.sampling_mode(SamplingMode::Flat);
    group.sample_size(10);
    group.measurement_time(Duration::from_secs(20));
    let middle = LINES / 2;
    let nowhere = text("no such text");
    let worker = Pattern::regex(r"worker-0\d.*user=x", Case::Sensitive).expect("a valid regex");
    let info_lines = Scan::file(&log, &info).wait().expect("the scan completes");
    let one_line = Matches::new([middle], LINES);
    for (name, pattern, direction, among) in [
        (
            "a text of no line, forward",
            &nowhere,
            Direction::Forward,
            None,
        ),
        (
            "a text of no line, backward",
            &nowhere,
            Direction::Backward,
            None,
        ),
        (
            "worker regex of no line, forward",
            &worker,
            Direction::Forward,
            None,
        ),
        (
            "a text of no line, among the lines of INFO",
            &nowhere,
            Direction::Forward,
            Some(&info_lines),
        ),
        (
            "a text of no line, among one line",
            &nowhere,
            Direction::Forward,
            Some(&one_line),
        ),
    ] {
        group.bench_function(name, |b| {
            b.iter(|| {
                let hit = find(&log, black_box(pattern), middle, direction, among);
                assert_eq!(hit, None);
            });
        });
    }

    group.finish();
}

criterion_group!(benches, search);
criterion_main!(benches);
