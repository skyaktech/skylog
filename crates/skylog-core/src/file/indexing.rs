//! Indexing a log, in the background or while the caller waits.
//!
//! One thread coordinates: it hands chunks to the `rayon` pool a few at a
//! time, about in file order, and merges what they found in order, so that
//! the lines found grow steadily from the start. Each chunk is a job of its
//! own, so that other logs indexed meanwhile get their share of the pool.

use std::collections::HashMap;
use std::fmt;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rayon::Yield;

use super::index::{self, Assembler, ChunkScan};
use super::{FileLog, OpenError, Shared};

/// How long a `rayon` worker that waits sleeps when its pool has no job to
/// help with, before it looks for one again.
const LOOK_AGAIN: Duration = Duration::from_millis(1);

/// A chunk scanned, or `None` if it was skipped after a stop.
type Scanned = (u64, Option<io::Result<ChunkScan>>);

/// The work of indexing one log, shared by its coordinator, its chunk jobs
/// and `Indexing`.
pub(super) struct Task {
    shared: Arc<Shared>,
    /// Where the first line starts, after a byte order mark.
    start: u64,
    /// Chunks not yet read are skipped once it is set.
    stop: AtomicBool,
    /// Bytes indexed, from the start of the file.
    indexed: AtomicU64,
    /// Set once, when indexing has ended.
    outcome: Mutex<Option<Result<(), IndexError>>>,
    ended: Condvar,
    /// Buffers of chunk jobs, kept for the next ones.
    buffers: Mutex<Vec<Vec<u8>>>,
}

impl Task {
    pub fn new(shared: Arc<Shared>, start: u64) -> Arc<Self> {
        Arc::new(Self {
            shared,
            start,
            stop: AtomicBool::new(false),
            indexed: AtomicU64::new(start),
            outcome: Mutex::new(None),
            ended: Condvar::new(),
            buffers: Mutex::default(),
        })
    }

    /// Indexes the whole file on this thread, the scans on the pool.
    pub fn run(self: &Arc<Self>) {
        let (sender, receiver) = mpsc::channel();
        let mut started = 0;
        let result = self.coordinate(&sender, &receiver, &mut started);
        // Every chunk job started sends once: wait for them, so that none
        // reads after the end.
        self.stop.store(true, Ordering::Relaxed);
        for _ in 0..started {
            receive(&receiver);
        }
        lock(&self.buffers).clear();
        *lock(&self.outcome) = Some(result);
        self.ended.notify_all();
    }

    /// Starts and merges chunks until the end, a failed read or a stop.
    /// `started` counts the chunk jobs not yet received.
    fn coordinate(
        self: &Arc<Self>,
        sender: &Sender<Scanned>,
        receiver: &Receiver<Scanned>,
        started: &mut u64,
    ) -> Result<(), IndexError> {
        let shared = &self.shared;
        let (chunk_size, len) = (shared.chunk_size, shared.len);
        let (first, last) = if len > self.start {
            (self.start / chunk_size, len.div_ceil(chunk_size))
        } else {
            (0, 0)
        };
        // Enough chunks ahead to keep every thread busy, few enough that
        // what is scanned ahead takes little memory.
        let ahead = 4 * rayon::current_num_threads().max(1) as u64;
        let mut assembler = Assembler::new(self.start);
        let mut scanned = HashMap::new();
        let (mut next_read, mut next_merge) = (first, first);
        loop {
            if next_merge == last {
                self.publish(&mut assembler, len, true);
                return Ok(());
            }
            if self.stop.load(Ordering::Relaxed) {
                return Err(IndexError::Cancelled);
            }
            while next_read < last && next_read - next_merge < ahead {
                self.spawn_scan(next_read, sender);
                next_read += 1;
                *started += 1;
            }
            let (number, scan) = receive(receiver);
            *started -= 1;
            scanned.insert(number, scan);

            let mut merged = None;
            let mut ended = None;
            while let Some(scan) = scanned.remove(&next_merge) {
                let scan = match scan {
                    Some(Ok(scan)) => scan,
                    Some(Err(error)) => {
                        ended = Some(Err(IndexError::Io(error)));
                        break;
                    }
                    None => {
                        ended = Some(Err(IndexError::Cancelled));
                        break;
                    }
                };
                assembler.add(&scan);
                let range = self.chunk_range(next_merge);
                next_merge += 1;
                merged = Some(scan.end);
                if scan.end < range.end {
                    // The file was cut, in this chunk or before it: the log
                    // ends where the bytes read do.
                    self.publish(&mut assembler, scan.end, true);
                    return Ok(());
                }
            }
            // The lines found before a failed read can still be read.
            if let Some(end) = merged {
                self.publish(&mut assembler, end, false);
            }
            if let Some(result) = ended {
                return result;
            }
        }
    }

    fn chunk_range(&self, number: u64) -> std::ops::Range<u64> {
        index::chunk_range(number, self.shared.chunk_size, self.start, self.shared.len)
    }

    /// Scans chunk `number` on the pool, and sends what it found.
    fn spawn_scan(self: &Arc<Self>, number: u64, sender: &Sender<Scanned>) {
        let task = Arc::clone(self);
        let sender = sender.clone();
        rayon::spawn(move || {
            let scan = task.scan(number);
            // Only fails if the coordinator is gone, which waits for this.
            let _ = sender.send((number, scan));
        });
    }

    fn scan(&self, number: u64) -> Option<io::Result<ChunkScan>> {
        if self.stop.load(Ordering::Relaxed) {
            return None;
        }
        let mut buf = lock(&self.buffers).pop().unwrap_or_default();
        let scan = index::scan_chunk(&self.shared.file, &mut buf, self.chunk_range(number));
        lock(&self.buffers).push(buf);
        Some(scan)
    }

    /// Makes what was merged readable through new snapshots.
    fn publish(&self, assembler: &mut Assembler, end: u64, file_end: bool) {
        assembler.publish(&mut self.shared.write_index(), end, file_end);
        self.indexed.fetch_max(end, Ordering::Release);
    }

    fn is_finished(&self) -> bool {
        lock(&self.outcome).is_some()
    }

    /// Waits until indexing has ended, and takes how it ended. On a `rayon`
    /// worker, helps with the jobs of its pool meanwhile.
    pub fn wait(&self) -> Result<FileLog, IndexError> {
        loop {
            if let Some(result) = lock(&self.outcome).take() {
                return result.map(|()| FileLog::snapshot(&self.shared));
            }
            // Without the lock: a job may take long.
            let helped = rayon::yield_now();
            let outcome = lock(&self.outcome);
            if outcome.is_some() {
                continue;
            }
            match helped {
                Some(Yield::Executed) => {}
                Some(Yield::Idle) => drop(self.ended.wait_timeout(outcome, LOOK_AGAIN)),
                None => drop(self.ended.wait(outcome)),
            }
        }
    }
}

/// Waits for the next chunk. On a `rayon` worker, helps with the jobs of its
/// pool meanwhile: no other worker may be free to scan the chunks.
fn receive(receiver: &Receiver<Scanned>) -> Scanned {
    loop {
        if let Ok(scanned) = receiver.try_recv() {
            return scanned;
        }
        match rayon::yield_now() {
            Some(Yield::Executed) => {}
            Some(Yield::Idle) => {
                if let Ok(scanned) = receiver.recv_timeout(LOOK_AGAIN) {
                    return scanned;
                }
            }
            None => return receiver.recv().expect("the sender is alive"),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts indexing on a thread of its own.
pub(super) fn start(shared: Arc<Shared>, start: u64) -> Result<Indexing, OpenError> {
    let task = Task::new(shared, start);
    let coordinator = Arc::clone(&task);
    thread::Builder::new()
        .name("skylog-index".to_owned())
        .spawn(move || coordinator.run())?;
    Ok(Indexing { task })
}

/// A log that is being indexed. Dropping it cancels the work.
pub struct Indexing {
    task: Arc<Task>,
}

impl Indexing {
    /// The lines found so far.
    pub fn snapshot(&self) -> FileLog {
        FileLog::snapshot(&self.task.shared)
    }

    pub fn progress(&self) -> Progress {
        Progress {
            indexed: self.task.indexed.load(Ordering::Acquire),
            total: self.task.shared.len,
        }
    }

    /// Whether indexing has ended: complete, cancelled or failed.
    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }

    /// Stops the work. Does not wait until it has stopped.
    pub fn cancel(&self) {
        self.task.stop.store(true, Ordering::Relaxed);
    }

    /// Waits until indexing has ended. On a `rayon` worker, it runs other
    /// jobs of the pool meanwhile.
    pub fn wait(self) -> Result<FileLog, IndexError> {
        self.task.wait()
    }
}

impl Drop for Indexing {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl fmt::Debug for Indexing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Indexing")
            .field("progress", &self.progress())
            .field("finished", &self.is_finished())
            .finish_non_exhaustive()
    }
}

/// How far indexing is, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub indexed: u64,
    pub total: u64,
}

/// Why indexing ended before the end of the file.
#[derive(Debug)]
pub enum IndexError {
    Cancelled,
    Io(io::Error),
}

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("indexing was cancelled"),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for IndexError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Cancelled => None,
        }
    }
}
