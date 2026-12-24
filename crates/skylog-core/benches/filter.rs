//! Filtering the 8 GB log of 64M lines of the bench `file`, in the RAM
//! cache: scans to their end, the first matches of a scan, combining
//! results, complete ones and snapshots of running scans, and reading the
//! matching lines as a log. Also a scan of a generated log, and one that goes
//! on from an earlier result.
//!
//! Run with `cargo bench -p skylog-core --bench filter`. The file is what
//! `generate-log` writes without options, made if it is missing or of
//! another size.

use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use std::{fs, io, thread};

use criterion::{Criterion, SamplingMode, criterion_group, criterion_main};
use skylog_core::file::FileLog;
use skylog_core::filter::{Case, Filtered, Matches, Pattern, Role, Scan, combine, combine_after};
use skylog_core::source::{LineSource, SyntheticLog};

const LINES: u64 = 64_000_000;
const FILE_BYTES: u64 = 8_000_000_000;
/// Lines of the generated log.
const GENERATED_LINES: u64 = 16_000_000;
/// Lines that `combine_after` adds to an earlier result.
const LINES_MORE: u64 = 1_000_000;
/// Lines that `file_after` looks at after an earlier result.
const LINES_AFTER: u64 = 1_000;
/// Lines on one screen.
const SCREEN: u64 = 100;
/// How many places `jump` goes to before it starts over.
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

fn text(text: &str, case: Case) -> Pattern {
    Pattern::text(text, case).expect("a valid text")
}

fn regex(pattern: &str) -> Pattern {
    Pattern::regex(pattern, Case::Sensitive).expect("a valid regex")
}

fn scan(log: &FileLog, pattern: &Pattern) -> Matches {
    Scan::file(log, pattern).wait().expect("the scan completes")
}

/// Two snapshots of one running scan, as it leaves them, in many parts: one
/// once it has looked at half the lines, one at least `LINES_MORE` later.
fn snapshots(log: &FileLog, pattern: &Pattern) -> (Matches, Matches) {
    let scan = Scan::file(log, pattern);
    let once = |lines: u64| {
        while scan.scanned() < lines {
            assert!(!scan.is_finished(), "the scan ended early");
            thread::yield_now();
        }
        let matches = scan.matches();
        assert!(matches.scanned() < LINES, "the scan was already complete");
        matches
    };
    let half = once(LINES / 2);
    let later = once(half.scanned() + LINES_MORE);
    (half, later)
}

/// Reads `SCREEN` lines from `first` on.
fn read_screen(log: &impl LineSource, first: u64) -> usize {
    (first..first + SCREEN)
        .map(|index| log.line(index).expect("line exists").len())
        .sum()
}

fn filter(c: &mut Criterion) {
    let path = log_file();
    let log = FileLog::open(&path).expect("open the log");
    assert_eq!(log.line_count(), LINES, "lines in {}", path.display());
    let mut group = c.benchmark_group("filter");

    // Up to about a second each: a few runs per sample are enough.
    group.sampling_mode(SamplingMode::Flat);
    group.sample_size(10);
    group.measurement_time(Duration::from_secs(20));
    let middle = log.line(LINES / 2).expect("the middle line");
    let one_line = text(&middle, Case::Sensitive);
    assert_eq!(scan(&log, &one_line).len(), 1, "{middle:?} is in one line");
    let info = text("INFO", Case::Sensitive);
    let worker = regex(r"worker-0\d.*user=7");
    for (name, pattern) in [
        ("scan to the end, a text of one line", &one_line),
        ("scan to the end, INFO", &info),
        (
            "scan to the end, info in any case",
            &text("info", Case::Insensitive),
        ),
        ("scan to the end, worker regex", &worker),
    ] {
        group.bench_function(name, |b| b.iter(|| scan(&log, black_box(pattern))));
    }
    let generated = Arc::new(SyntheticLog::new(GENERATED_LINES));
    let request = text("request", Case::Sensitive);
    group.bench_function("scan to the end, request in a generated log", |b| {
        b.iter(|| {
            let matches = Scan::lines(generated.clone(), black_box(&request))
                .wait()
                .expect("the scan completes");
            assert_eq!(matches.len(), GENERATED_LINES);
            matches
        });
    });

    group.sampling_mode(SamplingMode::Auto);
    group.sample_size(100);
    group.measurement_time(Duration::from_secs(5));
    group.bench_function("INFO until 100 matches, then read them", |b| {
        b.iter(|| {
            let scan = Scan::file(&log, black_box(&info));
            let matches = loop {
                let matches = scan.matches();
                if matches.len() >= SCREEN {
                    break matches;
                }
                thread::yield_now();
            };
            read_screen(&Filtered::new(log.clone(), matches), 0)
        });
    });

    let info_matches = scan(&log, &info);
    let cut = info_matches.first(LINES - LINES_AFTER);
    group.bench_function("file_after INFO, the last 1,000 lines", |b| {
        b.iter(|| {
            Scan::file_after(&log, black_box(&info), black_box(&cut))
                .wait()
                .expect("the scan completes")
        });
    });
    assert_eq!(
        Scan::file_after(&log, &info, &cut).wait().as_ref(),
        Ok(&info_matches)
    );
    let worker_matches = scan(&log, &worker);
    let took = regex(r"took 4\d{3}ms");
    let took_matches = scan(&log, &took);
    group.bench_function("combine INFO and worker, without took 4xxx", |b| {
        b.iter(|| {
            combine(
                black_box(&[
                    (Role::Include, &info_matches),
                    (Role::Include, &worker_matches),
                    (Role::Exclude, &took_matches),
                ]),
                LINES,
            )
        });
    });
    group.bench_function("combine without INFO", |b| {
        b.iter(|| combine(black_box(&[(Role::Exclude, &info_matches)]), LINES));
    });

    let (info_half, info_later) = snapshots(&log, &info);
    let (worker_half, worker_later) = snapshots(&log, &worker);
    let (took_half, took_later) = snapshots(&log, &took);
    let half = [
        (Role::Include, &info_half),
        (Role::Include, &worker_half),
        (Role::Exclude, &took_half),
    ];
    let later = [
        (Role::Include, &info_later),
        (Role::Include, &worker_later),
        (Role::Exclude, &took_later),
    ];
    group.bench_function(
        "combine INFO and worker, without took 4xxx, snapshots at half",
        |b| b.iter(|| combine(black_box(&half), LINES)),
    );
    group.bench_function("combine without INFO, snapshot at half", |b| {
        b.iter(|| combine(black_box(&[(Role::Exclude, &info_half)]), LINES));
    });
    let earlier = combine(&half, LINES);
    // Exactly as many lines more, however late the snapshots were taken.
    let lines = earlier.scanned() + LINES_MORE;
    assert_eq!(combine_after(&later, lines, &earlier).scanned(), lines);
    group.bench_function(
        "combine_after INFO and worker, without took 4xxx, 1M lines more",
        |b| b.iter(|| combine_after(black_box(&later), lines, black_box(&earlier))),
    );

    let complete = Scan::file(&log, &info);
    while !complete.is_finished() {
        thread::sleep(Duration::from_millis(1));
    }
    group.bench_function("snapshot of the complete scan of INFO", |b| {
        b.iter(|| black_box(&complete).matches());
    });
    drop(complete);

    let filtered = Filtered::new(log.clone(), info_matches.clone());
    let places = places(filtered.line_count() - SCREEN);
    let mut next = 0;
    group.bench_function("100 lines of INFO from a random place", |b| {
        b.iter(|| {
            let first = places[next % places.len()];
            next += 1;
            read_screen(&filtered, black_box(first))
        });
    });

    let first = filtered.line_count() / 2;
    read_screen(&filtered, first);
    group.bench_function("the same 100 lines of INFO again", |b| {
        b.iter(|| read_screen(&filtered, black_box(first)));
    });

    group.finish();
}

criterion_group!(benches, filter);
criterion_main!(benches);
