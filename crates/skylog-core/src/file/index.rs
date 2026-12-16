//! Where lines start: one offset for about every 128 lines, found by a
//! parallel scan for `\n`.

use std::fs::File;
use std::io;
use std::ops::Range;

use rayon::prelude::*;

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

#[derive(Debug)]
pub(super) struct Index {
    pub line_count: u64,
    /// Sorted, and the first one is line 0.
    checkpoints: Vec<Checkpoint>,
}

impl Index {
    /// The last checkpoint at or before `line`.
    pub fn checkpoint_before(&self, line: u64) -> Checkpoint {
        let after = self.checkpoints.partition_point(|point| point.line <= line);
        self.checkpoints[after - 1]
    }
}

/// What one chunk holds.
struct ChunkScan {
    newlines: u64,
    /// Starts of the lines after every 128th newline of the chunk, counted
    /// from its first newline: (newlines before in the chunk, offset).
    starts: Vec<(u64, u64)>,
    ends_with_newline: bool,
}

enum ScanError {
    Io(io::Error),
    /// The file ends at this offset, before the expected end.
    Shorter(u64),
}

/// Indexes the bytes `start..end` of `file`, reading `chunk_size` bytes at a
/// time. A file that gets shorter meanwhile is indexed up to its new end,
/// which is returned with the index.
pub(super) fn build(
    file: &File,
    start: u64,
    mut end: u64,
    chunk_size: u64,
) -> io::Result<(Index, u64)> {
    loop {
        match scan(file, start, end, chunk_size) {
            Ok(chunks) => return Ok((assemble(&chunks, start, end), end)),
            Err(ScanError::Io(error)) => return Err(error),
            Err(ScanError::Shorter(new_end)) => end = new_end.max(start),
        }
    }
}

fn scan(file: &File, start: u64, end: u64, chunk_size: u64) -> Result<Vec<ChunkScan>, ScanError> {
    if end <= start {
        return Ok(Vec::new());
    }
    // Chunks are aligned to multiples of the chunk size, as lookups are.
    let first = start / chunk_size;
    let last = end.div_ceil(chunk_size);
    (first..last)
        .into_par_iter()
        .map_init(Vec::new, |buf, number| {
            let range = (number * chunk_size).max(start)
                ..number.saturating_add(1).saturating_mul(chunk_size).min(end);
            scan_chunk(file, buf, range)
        })
        .collect()
}

fn scan_chunk(file: &File, buf: &mut Vec<u8>, range: Range<u64>) -> Result<ChunkScan, ScanError> {
    let len = (range.end - range.start) as usize;
    buf.resize(len, 0);
    let read = sys::read_at(file, buf, range.start).map_err(ScanError::Io)?;
    if read < len {
        return Err(ScanError::Shorter(range.start + read as u64));
    }
    let mut scan = ChunkScan {
        newlines: 0,
        starts: Vec::new(),
        ends_with_newline: buf.last() == Some(&b'\n'),
    };
    for at in memchr::memchr_iter(b'\n', buf) {
        if scan.newlines.is_multiple_of(LINES_PER_CHECKPOINT) {
            scan.starts
                .push((scan.newlines, range.start + at as u64 + 1));
        }
        scan.newlines += 1;
    }
    Ok(scan)
}

fn assemble(chunks: &[ChunkScan], start: u64, end: u64) -> Index {
    let mut checkpoints = vec![Checkpoint {
        line: 0,
        offset: start,
    }];
    let mut lines_before = 0;
    for chunk in chunks {
        for &(newlines, offset) in &chunk.starts {
            let line = lines_before + newlines + 1;
            let last = checkpoints[checkpoints.len() - 1];
            // A newline at the very end starts no line.
            if offset < end
                && (line - last.line >= LINES_PER_CHECKPOINT
                    || offset - last.offset >= BYTES_PER_CHECKPOINT)
            {
                checkpoints.push(Checkpoint { line, offset });
            }
        }
        lines_before += chunk.newlines;
    }
    // Text after the last newline is one more line.
    let open_last = chunks.last().is_some_and(|chunk| !chunk.ends_with_newline);
    Index {
        line_count: lines_before + u64::from(open_last),
        checkpoints,
    }
}
