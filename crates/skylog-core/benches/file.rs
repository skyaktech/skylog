//! Opening an 8 GB log of 64M lines and reading lines from it, with the file
//! in the RAM cache, at once and in the background.
//!
//! Run with `cargo bench -p skylog-core`. The file is what `generate-log`
//! writes without options. It stays in cargo's target folder for the next
//! run, and is made again if it is missing or has another size.

use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use std::{fs, io, thread};

use criterion::{Criterion, SamplingMode, criterion_group, criterion_main};
use skylog_core::file::{FileLog, Indexing};
use skylog_core::source::LineSource;

const LINES: u64 = 64_000_000;
const FILE_BYTES: u64 = 8_000_000_000;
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
    eprintln!("Writing {} (8 GB)...", path.display());
    let status = Command::new(env!("CARGO_BIN_EXE_generate-log"))
        .arg(&path)
        .status()
        .expect("run generate-log");
    assert!(status.success(), "generate-log failed: {status}");
    path
}

/// Where each screen of `jump` starts: spread over the whole file, the same
/// in every run.
fn places() -> Vec<u64> {
    // SplitMix64 from a fixed seed.
    let mut state: u64 = 0x5eed;
    (0..PLACES)
        .map(|_| {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            (z ^ (z >> 31)) % (LINES - SCREEN)
        })
        .collect()
}

/// Reads `SCREEN` lines from `first` on.
fn read_screen(log: &FileLog, first: u64) -> usize {
    (first..first + SCREEN)
        .map(|index| log.line(index).expect("line exists").len())
        .sum()
}

fn wait_until_finished(indexing: &Indexing) {
    while !indexing.is_finished() {
        thread::sleep(Duration::from_millis(1));
    }
}

fn file(c: &mut Criterion) {
    let path = log_file();
    let mut group = c.benchmark_group("file");

    // About 0.1 s each: a few runs per sample are enough.
    group.sampling_mode(SamplingMode::Flat);
    group.sample_size(10);
    group.measurement_time(Duration::from_secs(10));
    group.bench_function("open 64M lines", |b| {
        b.iter(|| FileLog::open(black_box(&path)).expect("open the log"));
    });
    group.bench_function("open in background, then wait", |b| {
        b.iter(|| {
            FileLog::open_in_background(black_box(&path))
                .expect("open the log")
                .wait()
                .expect("index the log")
        });
    });

    group.sampling_mode(SamplingMode::Auto);
    group.sample_size(100);
    group.measurement_time(Duration::from_secs(5));
    group.bench_function("open in background, first 100 lines", |b| {
        b.iter(|| {
            let indexing = FileLog::open_in_background(black_box(&path)).expect("open the log");
            let snapshot = loop {
                let snapshot = indexing.snapshot();
                if snapshot.line_count() >= SCREEN {
                    break snapshot;
                }
                thread::yield_now();
            };
            read_screen(&snapshot, 0)
        });
    });

    let indexing = FileLog::open_in_background(&path).expect("open the log");
    wait_until_finished(&indexing);
    group.bench_function("snapshot of the complete index", |b| {
        b.iter(|| black_box(&indexing).snapshot());
    });
    drop(indexing);

    let log = FileLog::open(&path).expect("open the log");
    assert_eq!(log.line_count(), LINES, "lines in {}", path.display());

    let places = places();
    let mut next = 0;
    group.bench_function("100 lines from a random place", |b| {
        b.iter(|| {
            let first = places[next % places.len()];
            next += 1;
            read_screen(&log, black_box(first))
        });
    });

    let first = LINES / 2;
    read_screen(&log, first);
    group.bench_function("the same 100 lines again", |b| {
        b.iter(|| read_screen(&log, black_box(first)));
    });

    group.finish();
}

criterion_group!(benches, file);
criterion_main!(benches);
