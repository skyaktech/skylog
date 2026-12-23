//! Finding the next or the previous place of a log that matches a pattern,
//! in the background.
//!
//! One thread coordinates, as for a scan: it hands pieces of the log to the
//! `rayon` pool in the order of the search, and takes what they found in
//! that order, so that the first hit counts whichever job is first. It
//! starts with one small piece. The pieces, and how many are looked at at a
//! time, grow while nothing is found. The lines of a file are read past the
//! block cache, so that those on screen stay in it.

mod look;
mod plan;

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use crate::file::FileLog;
use crate::filter::{JOB_TIME, LINES_PER_JOB, Matches, Pattern, ScanError, lock};
use crate::selection::TextPosition;
use crate::source::LineSource;
use plan::{Piece, Plan};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

/// A place where a pattern matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Its number in the whole log.
    pub line: u64,
    pub columns: Range<u64>,
    /// Whether the search went over an end of the log to get there.
    pub wrapped: bool,
}

/// A search that runs in the background. Dropping it cancels the work.
///
/// It finds the first hit that starts at or after a place, or the last one
/// that ends at or before it. If there is none, it goes on from the other
/// end of the log. A hit is a match in the first `LINE_LIMIT` bytes of a
/// line that takes at least one column. Matches that have a column in common
/// are one hit.
pub struct Search {
    state: Arc<State>,
}

impl Search {
    /// Searches the lines of a file, as bytes. With `among`, only those.
    pub fn file(
        log: &FileLog,
        pattern: &Pattern,
        from: TextPosition,
        direction: Direction,
        among: Option<&Matches>,
    ) -> Self {
        let source = Source::File {
            log: log.clone(),
            buffers: Mutex::default(),
        };
        Self::start(source, log.line_count(), pattern, from, direction, among)
    }

    /// Searches the lines of any log, through `LineSource::line`. With
    /// `among`, only those.
    pub fn lines(
        source: Arc<dyn LineSource + Send + Sync>,
        pattern: &Pattern,
        from: TextPosition,
        direction: Direction,
        among: Option<&Matches>,
    ) -> Self {
        let line_count = source.line_count();
        let source = Source::Lines(source);
        Self::start(source, line_count, pattern, from, direction, among)
    }

    fn start(
        source: Source,
        line_count: u64,
        pattern: &Pattern,
        from: TextPosition,
        direction: Direction,
        among: Option<&Matches>,
    ) -> Self {
        let state = Arc::new(State::default());
        let task = Arc::new(Task {
            source,
            line_count,
            pattern: pattern.clone(),
            from,
            direction,
            among: among.cloned(),
            last_needed: AtomicU64::new(u64::MAX),
            state: Arc::clone(&state),
        });
        thread::Builder::new()
            .name("skylog-search".to_owned())
            .spawn(move || {
                let result = task.run();
                task.state.finish(result, task.line_count);
            })
            .expect("start the thread of a search");
        Self { state }
    }

    /// What the search found, once it has ended.
    pub fn result(&self) -> Option<Result<Option<Hit>, ScanError>> {
        lock(&self.state.progress).result.clone()
    }

    /// How many lines are known to have no hit, for showing progress.
    /// Lines that are not in `among` count once they are passed.
    pub fn searched(&self) -> u64 {
        lock(&self.state.progress).searched
    }

    /// Whether the search has ended: with a result, cancelled or failed.
    pub fn is_finished(&self) -> bool {
        lock(&self.state.progress).result.is_some()
    }

    /// Stops the work. Does not wait until it has stopped.
    pub fn cancel(&self) {
        self.state.stop.store(true, Ordering::Relaxed);
    }

    /// Waits until the search has ended.
    ///
    /// Must not be called on a `rayon` worker when no other worker is free:
    /// the jobs of the search need one, and this call does not run them, so
    /// it may never return.
    pub fn wait(self) -> Result<Option<Hit>, ScanError> {
        let mut progress = lock(&self.state.progress);
        loop {
            if let Some(result) = &progress.result {
                return result.clone();
            }
            progress = self
                .state
                .ended
                .wait(progress)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl fmt::Debug for Search {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Search")
            .field("searched", &self.searched())
            .field("result", &self.result())
            .finish_non_exhaustive()
    }
}

/// What `Search` shares with the work. It does not hold the log, which is let
/// go once the work has stopped.
#[derive(Default)]
struct State {
    /// Pieces not yet looked at are skipped once it is set.
    stop: AtomicBool,
    progress: Mutex<Progress>,
    ended: Condvar,
}

#[derive(Default)]
struct Progress {
    searched: u64,
    /// Set once, when the search has ended.
    result: Option<Result<Option<Hit>, ScanError>>,
}

impl State {
    fn finish(&self, result: Result<Option<Hit>, ScanError>, line_count: u64) {
        let mut progress = lock(&self.progress);
        if result == Ok(None) {
            progress.searched = line_count;
        }
        progress.result = Some(result);
        self.ended.notify_all();
    }
}

enum Source {
    File {
        log: FileLog,
        /// Buffers of jobs, kept for the next ones.
        buffers: Mutex<Vec<Vec<u8>>>,
    },
    Lines(Arc<dyn LineSource + Send + Sync>),
}

/// The work of one search, shared by its coordinator and its jobs.
struct Task {
    source: Source,
    line_count: u64,
    pattern: Pattern,
    from: TextPosition,
    direction: Direction,
    among: Option<Matches>,
    /// The first piece known to end the search. Those after it are skipped.
    last_needed: AtomicU64,
    state: Arc<State>,
}

/// What a job found in its piece.
enum Looked {
    /// The first hit in the direction of the search: its line and columns.
    Hit(u64, Range<u64>),
    Nothing {
        /// In the line where the search starts, the hit that comes first if
        /// the search gets there again, over an end of the log.
        over: Option<Range<u64>>,
        /// For a log other than a file: how many lines it read.
        lines: u64,
        took: Duration,
    },
    /// A line before the first hit could not be read.
    Unreadable,
    /// It was not needed any more, or the search was cancelled.
    Skipped,
}

impl Task {
    fn is_skipped(&self, number: u64) -> bool {
        self.state.stop.load(Ordering::Relaxed) || number > self.last_needed.load(Ordering::Relaxed)
    }

    fn is_among(&self, line: u64) -> bool {
        self.among.as_ref().is_none_or(|set| set.contains(line))
    }

    /// Starts pieces and takes what they found until a hit, the end, a
    /// failed read or a stop. Jobs still running then end on their own soon.
    fn run(self: &Arc<Self>) -> Result<Option<Hit>, ScanError> {
        let (sender, receiver) = mpsc::channel();
        let file = match &self.source {
            Source::File { log, .. } => Some(log),
            Source::Lines(_) => None,
        };
        let among = self.among.as_ref();
        let mut plan = Plan::new(file, among, self.from, self.direction, self.line_count);
        // As many pieces as a scan has at a time, but only after a few: a
        // hit is often near.
        let most_ahead = 4 * rayon::current_num_threads().max(1);
        let mut ahead = 1;
        // `passed` and `wrapped` of the pieces started and not merged yet.
        let mut started = VecDeque::new();
        let (mut next_start, mut next_merge) = (0, 0);
        let mut looked = HashMap::new();
        let mut over = None;
        loop {
            if self.state.stop.load(Ordering::Relaxed) {
                return Err(ScanError::Cancelled);
            }
            while started.len() < ahead {
                let Some(piece) = plan.next() else {
                    break;
                };
                started.push_back((piece.passed, piece.wrapped));
                self.spawn(next_start, piece, &sender);
                next_start += 1;
            }
            if started.is_empty() {
                // Back where it started.
                return Ok(over.map(|columns| Hit {
                    line: self.from.line,
                    columns,
                    wrapped: true,
                }));
            }
            let (number, piece) = receiver.recv().expect("the sender is alive");
            if let Looked::Nothing { lines, took, .. } = &piece {
                plan.resize(lines_per_job(*lines, *took));
            }
            looked.insert(number, piece);

            while let Some(piece) = looked.remove(&next_merge) {
                next_merge += 1;
                let (passed, wrapped) = started.pop_front().expect("it was started");
                match piece {
                    Looked::Hit(line, columns) => {
                        return Ok(Some(Hit {
                            line,
                            columns,
                            wrapped,
                        }));
                    }
                    Looked::Nothing { over: found, .. } => over = over.or(found),
                    Looked::Unreadable => return Err(ScanError::Unreadable),
                    Looked::Skipped => return Err(ScanError::Cancelled),
                }
                // The line where the search started may have a hit.
                lock(&self.state.progress).searched = passed - u64::from(over.is_some());
                ahead = (2 * ahead).min(most_ahead);
            }
        }
    }

    /// Looks at `piece`, the `number`-th of the search, on the pool, and
    /// sends what it found.
    fn spawn(self: &Arc<Self>, number: u64, piece: Piece, sender: &Sender<(u64, Looked)>) {
        let task = Arc::clone(self);
        let sender = sender.clone();
        rayon::spawn(move || {
            let looked = look::look(&task, number, &piece);
            if matches!(looked, Looked::Hit(..) | Looked::Unreadable) {
                task.last_needed.fetch_min(number, Ordering::Relaxed);
            }
            // Fails if the search ended meanwhile.
            let _ = sender.send((number, looked));
        });
    }
}

/// Lines that take a job about `JOB_TIME`, if `lines` took `took`.
fn lines_per_job(lines: u64, took: Duration) -> u64 {
    let size = u128::from(lines) * JOB_TIME.as_nanos() / took.as_nanos().max(1);
    size.clamp(1, u128::from(LINES_PER_JOB)) as u64
}
