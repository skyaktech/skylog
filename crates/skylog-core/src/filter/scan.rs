//! Scanning a log for a pattern in the background.
//!
//! One thread coordinates, as indexing does: it hands pieces of the log to
//! the `rayon` pool a few at a time, about in file order, and merges what
//! they found in order, so that matches grow steadily from the start. A
//! piece of a file is a chunk, read past the block cache, and holds the
//! lines that start in it. A piece of any other log is a run of lines, as
//! many as take about `JOB_TIME` to read, and a job of them stops between
//! any two lines once the scan is cancelled.

use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use roaring::RoaringTreemap;

use super::matches::{Matches, Part};
use super::{LINE_LIMIT, Pattern};
use crate::file::FileLog;
use crate::source::LineSource;

/// Most lines of a log other than a file that one job looks at.
pub(crate) const LINES_PER_JOB: u64 = 64 * 1024;
/// Lines of the first jobs, before it is known how long a line takes.
const FIRST_LINES_PER_JOB: u64 = 64;
/// About how long a job of lines takes, so that matches come steadily also
/// from a log whose lines are slow to read.
pub(crate) const JOB_TIME: Duration = Duration::from_millis(10);
/// Bytes of a line read at first past the end of its chunk. Doubles until
/// the line ends or `LINE_LIMIT` is reached.
const FIRST_READ: usize = 64 * 1024;

/// Matches of a job collected before they go into its bitmap.
const MATCHES_AT_ONCE: usize = 4096;

/// Matches of one job, in rising order.
#[derive(Default)]
struct Offsets {
    bitmap: RoaringTreemap,
    /// The last ones, not in `bitmap` yet.
    last: Vec<u64>,
}

impl Offsets {
    fn add(&mut self, offset: u64) {
        self.last.push(offset);
        if self.last.len() == MATCHES_AT_ONCE {
            self.flush();
        }
    }

    fn flush(&mut self) {
        // `extend`, not `try_push`: pushing to a bitmap container looks for
        // its largest value each time, through all of it.
        self.bitmap.extend(self.last.drain(..));
    }

    fn finish(mut self) -> RoaringTreemap {
        self.flush();
        self.bitmap
    }
}

/// What a job found.
struct Found {
    /// Lines it looked at.
    lines: u64,
    /// The matching ones, counted from the first it looked at.
    offsets: RoaringTreemap,
    /// How long a job of lines took.
    took: Duration,
}

/// A piece looked at, or `None` if it was skipped or stopped after a stop.
type Done = (u64, Option<Result<Found, ScanError>>);

/// What one job looks at.
enum Piece {
    /// The lines that start in chunk `number` of a file, the first of them
    /// at `start` if the chunk holds it.
    Chunk { number: u64, start: u64 },
    /// Lines of any other log.
    Lines(Range<u64>),
}

/// The pieces still to look at, in line order.
enum Plan {
    Chunks { chunks: Range<u64>, start: u64 },
    Lines { next: u64, size: u64 },
}

impl Plan {
    fn next(&mut self, line_count: u64) -> Option<Piece> {
        match self {
            Self::Chunks { chunks, start } => chunks.next().map(|number| Piece::Chunk {
                number,
                start: *start,
            }),
            Self::Lines { next, size } => (*next < line_count).then(|| {
                let from = *next;
                *next = from.saturating_add(*size).min(line_count);
                Piece::Lines(from..*next)
            }),
        }
    }
}

/// Lines of the next jobs, from how long a job of lines took.
fn next_size(found: &Found) -> u64 {
    let took = found.took.as_nanos().max(1);
    let size = u128::from(found.lines) * JOB_TIME.as_nanos() / took;
    size.clamp(1, u128::from(LINES_PER_JOB)) as u64
}

enum Source {
    File {
        log: FileLog,
        /// Chunk buffers of jobs, kept for the next ones.
        buffers: Mutex<Vec<Vec<u8>>>,
    },
    Lines(Arc<dyn LineSource + Send + Sync>),
}

/// The work of one scan, shared by its coordinator, its jobs and `Scan`.
struct Task {
    source: Source,
    pattern: Pattern,
    /// The first line to look at. The ones before come from an earlier
    /// result.
    first_line: u64,
    /// How many parts that result has.
    earlier_parts: usize,
    line_count: u64,
    /// Pieces not yet looked at are skipped once it is set.
    stop: AtomicBool,
    state: Mutex<State>,
    ended: Condvar,
}

/// What the scan found so far.
struct State {
    parts: Vec<Arc<Part>>,
    scanned: u64,
    /// The last snapshot taken, until more is found.
    snapshot: Option<Matches>,
    /// Set once, when the scan has ended.
    outcome: Option<Result<(), ScanError>>,
}

impl State {
    fn snapshot(&mut self) -> Matches {
        self.snapshot
            .get_or_insert_with(|| Matches::from_parts(self.parts.clone(), self.scanned))
            .clone()
    }
}

/// A scan that runs in the background. Dropping it cancels the work.
pub struct Scan {
    task: Arc<Task>,
}

impl Scan {
    /// Scans the lines of a file, as bytes.
    pub fn file(log: &FileLog, pattern: &Pattern) -> Self {
        Self::file_after(log, pattern, &Matches::new([], 0))
    }

    /// Like `file`, but takes the lines that `earlier` covers from it. When
    /// the file has grown since, cut `earlier` to the complete lines of its
    /// log first: `earlier.first(before.complete_lines())`.
    pub fn file_after(log: &FileLog, pattern: &Pattern, earlier: &Matches) -> Self {
        let source = Source::File {
            log: log.clone(),
            buffers: Mutex::default(),
        };
        Self::start(source, log.line_count(), pattern, earlier)
    }

    /// Scans the lines of any log, through `LineSource::line`.
    pub fn lines(source: Arc<dyn LineSource + Send + Sync>, pattern: &Pattern) -> Self {
        Self::lines_after(source, pattern, &Matches::new([], 0))
    }

    /// Like `lines`, but takes the lines that `earlier` covers from it.
    pub fn lines_after(
        source: Arc<dyn LineSource + Send + Sync>,
        pattern: &Pattern,
        earlier: &Matches,
    ) -> Self {
        let line_count = source.line_count();
        Self::start(Source::Lines(source), line_count, pattern, earlier)
    }

    fn start(source: Source, line_count: u64, pattern: &Pattern, earlier: &Matches) -> Self {
        let earlier = earlier.first(line_count);
        let first_line = earlier.scanned();
        let done = first_line >= line_count;
        let task = Arc::new(Task {
            source,
            pattern: pattern.clone(),
            first_line,
            earlier_parts: earlier.parts().len(),
            line_count,
            stop: AtomicBool::new(false),
            state: Mutex::new(State {
                parts: earlier.parts().to_vec(),
                scanned: first_line,
                snapshot: Some(earlier),
                outcome: done.then_some(Ok(())),
            }),
            ended: Condvar::new(),
        });
        if !done {
            let coordinator = Arc::clone(&task);
            thread::Builder::new()
                .name("skylog-filter".to_owned())
                .spawn(move || coordinator.run())
                .expect("start the thread of a scan");
        }
        Self { task }
    }

    /// The matches found so far.
    pub fn matches(&self) -> Matches {
        lock(&self.task.state).snapshot()
    }

    /// How many lines from the start of the log are scanned.
    pub fn scanned(&self) -> u64 {
        lock(&self.task.state).scanned
    }

    /// Whether the scan has ended: complete, cancelled or failed.
    pub fn is_finished(&self) -> bool {
        lock(&self.task.state).outcome.is_some()
    }

    /// Stops the work. Does not wait until it has stopped.
    pub fn cancel(&self) {
        self.task.stop.store(true, Ordering::Relaxed);
    }

    /// Waits until the scan has ended.
    ///
    /// Must not be called on a `rayon` worker when no other worker is free:
    /// the jobs of the scan need one, and this call does not run them, so it
    /// may never return.
    pub fn wait(self) -> Result<Matches, ScanError> {
        let mut state = lock(&self.task.state);
        loop {
            match state.outcome {
                Some(Ok(())) => return Ok(state.snapshot()),
                Some(Err(error)) => return Err(error),
                None => {
                    state = self
                        .task
                        .ended
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            }
        }
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl fmt::Debug for Scan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scan")
            .field("scanned", &self.scanned())
            .field("finished", &self.is_finished())
            .finish_non_exhaustive()
    }
}

impl Task {
    /// Scans to the end, a failed read or a stop, the pieces on the pool.
    fn run(self: &Arc<Self>) {
        let (sender, receiver) = mpsc::channel();
        let mut started = 0;
        let result = self.coordinate(&sender, &receiver, &mut started);
        // Every job started sends once: wait for them, so that none reads
        // after the end.
        self.stop.store(true, Ordering::Relaxed);
        for _ in 0..started {
            let _ = receiver.recv();
        }
        if let Source::File { buffers, .. } = &self.source {
            lock(buffers).clear();
        }
        // In few parts, so that combining it is fast. Made without the lock,
        // so that snapshots can be taken meanwhile.
        let compacted = if result.is_ok() {
            let snapshot = lock(&self.state).snapshot();
            Some(snapshot.compacted_after(self.earlier_parts))
        } else {
            None
        };
        let mut state = lock(&self.state);
        // The old parts are freed after the lock, which snapshots wait for.
        let old = compacted.map(|matches| {
            let parts = std::mem::replace(&mut state.parts, matches.parts().to_vec());
            (parts, state.snapshot.replace(matches))
        });
        state.outcome = Some(result);
        self.ended.notify_all();
        drop(state);
        drop(old);
    }

    /// Starts and merges pieces until the end, a failed read or a stop.
    /// `started` counts the jobs not yet received.
    fn coordinate(
        self: &Arc<Self>,
        sender: &Sender<Done>,
        receiver: &Receiver<Done>,
        started: &mut u64,
    ) -> Result<(), ScanError> {
        let mut plan = match &self.source {
            Source::File { log, .. } => {
                let start = self.line_start(log)?;
                let chunk_size = log.chunk_size();
                // No line starts after the end of the last complete one, and an
                // open line is not read further than needed.
                let end = log.end().min(log.complete_end().saturating_add(1));
                let chunks = if start < end {
                    start / chunk_size..end.div_ceil(chunk_size)
                } else {
                    0..0
                };
                Plan::Chunks { chunks, start }
            }
            Source::Lines(_) => Plan::Lines {
                next: self.first_line,
                size: FIRST_LINES_PER_JOB,
            },
        };
        // Enough pieces ahead to keep every thread busy, few enough that
        // what is read ahead takes little memory.
        let ahead = 4 * rayon::current_num_threads().max(1) as u64;
        let mut found = HashMap::new();
        let (mut next_start, mut next_merge) = (0, 0);
        let mut lines = self.first_line;
        let mut len = lock(&self.state)
            .parts
            .last()
            .map_or(0, |part| part.before + part.offsets.len());
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return Err(ScanError::Cancelled);
            }
            while next_start - next_merge < ahead {
                let Some(piece) = plan.next(self.line_count) else {
                    break;
                };
                self.spawn(next_start, piece, sender);
                next_start += 1;
                *started += 1;
            }
            if next_merge == next_start {
                return if lines >= self.line_count {
                    Ok(())
                } else {
                    // The file changed: fewer lines than were indexed.
                    Err(ScanError::Unreadable)
                };
            }
            let (number, piece) = receiver.recv().expect("the sender is alive");
            *started -= 1;
            if let (Plan::Lines { size, .. }, Some(Ok(piece))) = (&mut plan, &piece) {
                *size = next_size(piece);
            }
            found.insert(number, piece);

            let mut parts = Vec::new();
            let mut ended = None;
            while let Some(piece) = found.remove(&next_merge) {
                let piece = match piece {
                    Some(Ok(piece)) => piece,
                    Some(Err(error)) => {
                        ended = Some(error);
                        break;
                    }
                    None => {
                        ended = Some(ScanError::Cancelled);
                        break;
                    }
                };
                next_merge += 1;
                let from = lines;
                lines = lines.saturating_add(piece.lines);
                let mut offsets = piece.offsets;
                if lines > self.line_count {
                    // Past the lines of the log: the line after the last
                    // `\n` of a snapshot that is still being indexed.
                    offsets.remove_range(self.line_count.saturating_sub(from)..);
                }
                if !offsets.is_empty() {
                    let before = len;
                    len += offsets.len();
                    parts.push(Arc::new(Part {
                        base: from,
                        from,
                        before,
                        offsets,
                    }));
                }
            }
            // The lines found before a failed read are kept.
            {
                let mut state = lock(&self.state);
                state.parts.append(&mut parts);
                state.scanned = lines.min(self.line_count);
                state.snapshot = None;
            }
            if let Some(error) = ended {
                return Err(error);
            }
        }
    }

    /// Looks at `piece`, the `number`-th in line order, on the pool, and
    /// sends what it found.
    fn spawn(self: &Arc<Self>, number: u64, piece: Piece, sender: &Sender<Done>) {
        let task = Arc::clone(self);
        let sender = sender.clone();
        rayon::spawn(move || {
            let found = if task.stop.load(Ordering::Relaxed) {
                None
            } else {
                task.piece(piece)
            };
            // Only fails if the coordinator is gone, which waits for this.
            let _ = sender.send((number, found));
        });
    }

    /// `None` if it stopped before the end of the piece.
    fn piece(&self, piece: Piece) -> Option<Result<Found, ScanError>> {
        // A matcher of its own, so that threads do not wait for one another.
        let pattern = self.pattern.clone();
        match (&self.source, piece) {
            (Source::File { log, buffers }, Piece::Chunk { number, start }) => {
                let mut buf = lock(buffers).pop().unwrap_or_default();
                let found = chunk(log, &pattern, &mut buf, number, start);
                lock(buffers).push(buf);
                Some(found)
            }
            (Source::Lines(source), Piece::Lines(range)) => {
                let began = Instant::now();
                let mut offsets = Offsets::default();
                for index in range.clone() {
                    // A line may take long to read: stop between any two.
                    if self.stop.load(Ordering::Relaxed) {
                        return None;
                    }
                    let Some(line) = source.line(index) else {
                        return Some(Err(ScanError::Unreadable));
                    };
                    if pattern.is_match(limit(line.as_bytes())) {
                        offsets.add(index - range.start);
                    }
                }
                Some(Ok(Found {
                    lines: range.end - range.start,
                    offsets: offsets.finish(),
                    took: began.elapsed(),
                }))
            }
            _ => unreachable!("pieces are planned for their source"),
        }
    }

    /// Where line `first_line` of the file starts.
    fn line_start(&self, log: &FileLog) -> Result<u64, ScanError> {
        let (line, mut at) = log.known_start_before(self.first_line);
        let mut to_skip = self.first_line - line;
        let end = log.end();
        let mut buf = vec![0; FIRST_READ];
        while to_skip > 0 {
            let want = (end.saturating_sub(at)).min(FIRST_READ as u64) as usize;
            if want == 0 {
                return Err(ScanError::Unreadable);
            }
            let read = log
                .read_at(&mut buf[..want], at)
                .map_err(|_| ScanError::Unreadable)?;
            if read < want {
                return Err(ScanError::Unreadable);
            }
            let mut taken = 0;
            while to_skip > 0 {
                match memchr::memchr(b'\n', &buf[taken..want]) {
                    Some(newline) => {
                        taken += newline + 1;
                        to_skip -= 1;
                    }
                    None => {
                        taken = want;
                        break;
                    }
                }
            }
            at += taken as u64;
        }
        Ok(at)
    }
}

/// Looks at the lines that start in chunk `number` of the file: after each
/// `\n` in it, and at `start` if it holds it.
fn chunk(
    log: &FileLog,
    pattern: &Pattern,
    buf: &mut Vec<u8>,
    number: u64,
    start: u64,
) -> Result<Found, ScanError> {
    let chunk_size = log.chunk_size();
    let end = log.end();
    let range_start = number.saturating_mul(chunk_size).max(start);
    let range_end = number.saturating_add(1).saturating_mul(chunk_size).min(end);
    let len = (range_end - range_start) as usize;
    buf.resize(len, 0);
    let read = log
        .read_at(buf, range_start)
        .map_err(|_| ScanError::Unreadable)?;
    if read < len {
        // The file was cut.
        return Err(ScanError::Unreadable);
    }
    let data = &buf[..];
    let mut lines = 0;
    let mut offsets = Offsets::default();
    let mut next = if range_start == start {
        Some(0)
    } else {
        memchr::memchr(b'\n', data).map(|newline| newline + 1)
    };
    while let Some(line_start) = next {
        let at = range_start + line_start as u64;
        if at >= end {
            break;
        }
        let rest = &data[line_start..];
        let matches = match memchr::memchr(b'\n', rest) {
            Some(newline) => {
                next = Some(line_start + newline + 1);
                pattern.is_match(limit(without_return(&rest[..newline])))
            }
            None => {
                next = None;
                open_line(log, pattern, at, rest)?
            }
        };
        if matches {
            offsets.add(lines);
        }
        lines += 1;
    }
    Ok(Found {
        lines,
        offsets: offsets.finish(),
        took: Duration::ZERO,
    })
}

/// Whether the line at `at` matches, of which the bytes `head` have no
/// `\n`: it goes on after them, or the log ends.
fn open_line(log: &FileLog, pattern: &Pattern, at: u64, head: &[u8]) -> Result<bool, ScanError> {
    let end = log.end();
    if head.len() > LINE_LIMIT || at + head.len() as u64 == end {
        return Ok(pattern.is_match(limit(head)));
    }
    let mut line = head.to_vec();
    let mut piece = FIRST_READ;
    loop {
        let pos = at + line.len() as u64;
        let want = (LINE_LIMIT + 1 - line.len())
            .min(piece)
            .min(end.saturating_sub(pos).try_into().unwrap_or(usize::MAX));
        if want == 0 {
            // No `\n`: the text goes on past the limit, or the log ends.
            return Ok(pattern.is_match(limit(&line)));
        }
        let old = line.len();
        line.resize(old + want, 0);
        let read = log
            .read_at(&mut line[old..], pos)
            .map_err(|_| ScanError::Unreadable)?;
        if read < want {
            return Err(ScanError::Unreadable);
        }
        if let Some(newline) = memchr::memchr(b'\n', &line[old..]) {
            let text = &line[..old + newline];
            return Ok(pattern.is_match(limit(without_return(text))));
        }
        piece = piece.saturating_mul(2);
    }
}

/// The text of a line that ended with `\n`.
pub(crate) fn without_return(text: &[u8]) -> &[u8] {
    text.strip_suffix(b"\r").unwrap_or(text)
}

/// The bytes of a line that a scan looks at.
fn limit(text: &[u8]) -> &[u8] {
    &text[..text.len().min(LINE_LIMIT)]
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why a scan ended before the end of the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanError {
    Cancelled,
    /// A line could no longer be read.
    Unreadable,
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("the scan was cancelled"),
            Self::Unreadable => f.write_str("a line of the log could no longer be read"),
        }
    }
}

impl std::error::Error for ScanError {}
