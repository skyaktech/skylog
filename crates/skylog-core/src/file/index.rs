//! Where lines start: one offset for about every 128 lines, found by scanning
//! chunks for `\n` and merging them in file order.

use std::fs::File;
use std::io;
use std::ops::Range;

use super::sys;

/// Lines between two checkpoints, at least.
const LINES_PER_CHECKPOINT: u64 = 128;
/// Bytes after which a checkpoint is kept even if it is fewer lines on, so
/// that the lines after a very long one are found without reading it again.
const BYTES_PER_CHECKPOINT: u64 = 4 * 1024 * 1024;

/// A line and the offset of its first byte.
#[derive(Clone, Copy, Debug)]
pub(super) struct Checkpoint {
    pub line: u64,
    pub offset: u64,
}

/// The index as far as it is built. It only grows: lines, once counted, keep
/// their checkpoints, so that a snapshot can read it without a copy.
#[derive(Debug)]
pub(super) struct Index {
    pub line_count: u64,
    /// The lines that have their line ending.
    pub complete_lines: u64,
    /// Where the last of them ends, or the first line starts.
    pub complete_end: u64,
    /// Where the bytes indexed end.
    pub end: u64,
    /// Sorted, and the first one is line 0.
    checkpoints: Vec<Checkpoint>,
}

impl Index {
    /// An index of no lines, of the bytes from `start` on.
    pub fn new(start: u64) -> Self {
        Self {
            line_count: 0,
            complete_lines: 0,
            complete_end: start,
            end: start,
            checkpoints: vec![Checkpoint {
                line: 0,
                offset: start,
            }],
        }
    }

    /// The last checkpoint at or before `line`. Checkpoints added later are
    /// all after the lines counted before, so this is the same for them.
    pub fn checkpoint_before(&self, line: u64) -> Checkpoint {
        let after = self.checkpoints.partition_point(|point| point.line <= line);
        self.checkpoints[after - 1]
    }

    /// The first checkpoint after `line` that is at `offset` or later.
    pub fn checkpoint_after(&self, line: u64, offset: u64) -> Option<Checkpoint> {
        let before = self
            .checkpoints
            .partition_point(|point| point.line <= line || point.offset < offset);
        self.checkpoints.get(before).copied()
    }

    /// The last checkpoint at or before `line` that is at `offset` or
    /// earlier, or the first of all.
    pub fn checkpoint_before_both(&self, line: u64, offset: u64) -> Checkpoint {
        let after = self
            .checkpoints
            .partition_point(|point| point.line <= line && point.offset <= offset);
        self.checkpoints[after.max(1) - 1]
    }
}

/// What one chunk holds.
pub(super) struct ChunkScan {
    newlines: u64,
    /// Starts of the lines after every 128th newline of the chunk, counted
    /// from its first newline: (newlines before in the chunk, offset).
    starts: Vec<(u64, u64)>,
    /// Where the line after the last newline of the chunk starts.
    last_line_start: Option<u64>,
    /// Where the bytes read end. Before the end of the range if the file
    /// was cut.
    pub end: u64,
}

/// The bytes of chunk `number`, from `start` up to `end`.
pub(super) fn chunk_range(number: u64, chunk_size: u64, start: u64, end: u64) -> Range<u64> {
    // Chunks are aligned to multiples of the chunk size, as lookups are.
    (number * chunk_size).max(start)..number.saturating_add(1).saturating_mul(chunk_size).min(end)
}

/// Scans `range` of `file` for newlines, reading it into `buf`.
pub(super) fn scan_chunk(
    file: &File,
    buf: &mut Vec<u8>,
    range: Range<u64>,
) -> io::Result<ChunkScan> {
    let len = (range.end - range.start) as usize;
    buf.resize(len, 0);
    let read = sys::read_at(file, buf, range.start)?;
    let data = &buf[..read];
    let mut scan = ChunkScan {
        newlines: 0,
        starts: Vec::new(),
        last_line_start: None,
        end: range.start + read as u64,
    };
    for at in memchr::memchr_iter(b'\n', data) {
        let line_start = range.start + at as u64 + 1;
        if scan.newlines.is_multiple_of(LINES_PER_CHECKPOINT) {
            scan.starts.push((scan.newlines, line_start));
        }
        scan.newlines += 1;
        scan.last_line_start = Some(line_start);
    }
    Ok(scan)
}

/// Merges chunk scans, in file order, into checkpoints for the index. When
/// the file grows, it goes on where it was.
pub(super) struct Assembler {
    /// Newlines merged so far.
    newlines: u64,
    /// Where the line after the last newline starts.
    line_start: u64,
    last: Checkpoint,
    /// Checkpoints not yet added to the index.
    new: Vec<Checkpoint>,
}

impl Assembler {
    pub fn new(start: u64) -> Self {
        Self {
            newlines: 0,
            line_start: start,
            last: Checkpoint {
                line: 0,
                offset: start,
            },
            new: Vec::new(),
        }
    }

    /// Merges the chunk after the ones merged before.
    pub fn add(&mut self, scan: &ChunkScan) {
        for &(newlines, offset) in &scan.starts {
            let line = self.newlines + newlines + 1;
            if line - self.last.line >= LINES_PER_CHECKPOINT
                || offset - self.last.offset >= BYTES_PER_CHECKPOINT
            {
                self.last = Checkpoint { line, offset };
                self.new.push(self.last);
            }
        }
        self.newlines += scan.newlines;
        if let Some(line_start) = scan.last_line_start {
            self.line_start = line_start;
        }
    }

    /// Adds what was merged to `index`, which then covers the bytes up to
    /// `end`. Text after the last newline is a line only if `end` is the end
    /// of the file, or if it was one before: then more of it was appended.
    pub fn publish(&mut self, index: &mut Index, end: u64, file_end: bool) {
        index.checkpoints.append(&mut self.new);
        let counted = index.line_count > self.newlines;
        let open_last = (file_end || counted) && end > self.line_start;
        index.line_count = self.newlines + u64::from(open_last);
        index.complete_lines = self.newlines;
        index.complete_end = self.line_start;
        index.end = end;
    }
}
