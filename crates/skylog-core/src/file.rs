//! Lines of a UTF-8 log file of any size.
//!
//! The file is taken as it was when opened: bytes appended later are never
//! read, and a file deleted or renamed over keeps reading through its open
//! handle.

mod cache;
mod index;
mod indexing;
mod line_maps;
mod sys;

use std::fmt;
use std::fs::{self, File};
use std::io;
use std::num::NonZeroUsize;
use std::ops::{ControlFlow, Range};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::columns::{self, Collector, Counter, Decoder, Drawing, Unit};
use crate::source::{Character, LinePart, LineSource};
use cache::{Block, BlockCache};
use index::Index;
use indexing::Task;
pub use indexing::{IndexError, Indexing, Progress};
use line_maps::{LONG_LINE, LineMap, LineMaps, MAX_CHECKPOINTS, SPACING};

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// A log file, indexed when opened, or the lines of it found so far: a
/// snapshot of an `Indexing`. It never changes.
pub struct FileLog {
    shared: Arc<Shared>,
    line_count: u64,
    /// Where the bytes indexed end. Nothing at or after it is read.
    end: u64,
}

/// What all snapshots of one log share.
struct Shared {
    file: File,
    /// The length of the file when it was opened. Nothing at or after it is
    /// read.
    len: u64,
    chunk_size: u64,
    index: RwLock<Index>,
    cache: BlockCache,
    /// Of the long lines read last.
    line_maps: LineMaps,
    /// Where the line after the one read last starts, so that reading lines
    /// one after another needs no lookup.
    next_line: Mutex<Option<index::Checkpoint>>,
}

impl FileLog {
    pub const DEFAULT_CHUNK_SIZE: usize = 4 * 1024 * 1024;

    /// Opens and indexes the file. Returns when the index is complete.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, OpenError> {
        Self::open_with_chunk_size(path, Self::default_chunk_size())
    }

    /// Like `open`, reading `chunk_size` bytes at a time, for indexing and for
    /// looking up lines. Any size gives the same lines.
    pub fn open_with_chunk_size(
        path: impl AsRef<Path>,
        chunk_size: NonZeroUsize,
    ) -> Result<Self, OpenError> {
        let (shared, start) = Shared::open(path.as_ref(), chunk_size)?;
        let task = Task::new(shared, start);
        task.run();
        task.wait().map_err(|error| match error {
            IndexError::Io(error) => OpenError::Io(error),
            IndexError::Cancelled => unreachable!("nothing cancels `open`"),
        })
    }

    /// Opens the file and returns at once. It is indexed in the background.
    pub fn open_in_background(path: impl AsRef<Path>) -> Result<Indexing, OpenError> {
        Self::open_in_background_with_chunk_size(path, Self::default_chunk_size())
    }

    /// Like `open_in_background`, reading `chunk_size` bytes at a time.
    pub fn open_in_background_with_chunk_size(
        path: impl AsRef<Path>,
        chunk_size: NonZeroUsize,
    ) -> Result<Indexing, OpenError> {
        let (shared, start) = Shared::open(path.as_ref(), chunk_size)?;
        indexing::start(shared, start)
    }

    fn default_chunk_size() -> NonZeroUsize {
        NonZeroUsize::new(Self::DEFAULT_CHUNK_SIZE).expect("not 0")
    }

    /// The lines of `shared` indexed so far.
    fn snapshot(shared: &Arc<Shared>) -> Self {
        let index = shared.read_index();
        Self {
            shared: Arc::clone(shared),
            line_count: index.line_count,
            end: index.end,
        }
    }
}

impl Shared {
    /// Opens the file and checks that it can be indexed. Returns where its
    /// first line starts, after a byte order mark.
    fn open(path: &Path, chunk_size: NonZeroUsize) -> Result<(Arc<Self>, u64), OpenError> {
        // Checked before opening: opening a named pipe waits for a writer.
        if !fs::metadata(path)?.is_file() {
            return Err(OpenError::NotAFile);
        }
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(OpenError::NotAFile);
        }

        let mut head = [0; UTF8_BOM.len()];
        let read = sys::read_at(&file, &mut head, 0)?;
        let head = &head[..read];
        if head.starts_with(b"\xFF\xFE") || head.starts_with(b"\xFE\xFF") {
            return Err(OpenError::Utf16);
        }
        let start = if head == UTF8_BOM {
            UTF8_BOM.len() as u64
        } else {
            0
        };

        let chunk_size = chunk_size.get() as u64;
        let shared = Self {
            file,
            len: metadata.len(),
            chunk_size,
            index: RwLock::new(Index::new(start)),
            cache: BlockCache::new(chunk_size as usize),
            line_maps: LineMaps::default(),
            next_line: Mutex::default(),
        };
        Ok((Arc::new(shared), start))
    }

    fn read_index(&self) -> RwLockReadGuard<'_, Index> {
        self.index.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_index(&self) -> RwLockWriteGuard<'_, Index> {
        self.index.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// Block `number`: `chunk_size` bytes from `number * chunk_size`, or fewer
    /// at the end. Shorter than that if the file was cut. `None` if reading
    /// failed.
    fn block(&self, number: u64) -> Option<Block> {
        self.cache.get_or_read(number, || {
            let start = number * self.chunk_size;
            let len = self.len.saturating_sub(start).min(self.chunk_size) as usize;
            let mut buf = vec![0; len];
            let read = sys::read_at(&self.file, &mut buf, start).ok()?;
            buf.truncate(read);
            Some(Arc::new(buf))
        })
    }
}

impl FileLog {
    /// Calls `visit` with the bytes of this log from `pos` up to `until`, a
    /// block at a time, with the offset of each, until it breaks. `None` if
    /// a block was cut short before.
    fn walk(
        &self,
        mut pos: u64,
        until: u64,
        mut visit: impl FnMut(u64, &[u8]) -> ControlFlow<()>,
    ) -> Option<()> {
        let chunk_size = self.shared.chunk_size;
        let until = until.min(self.end);
        while pos < until {
            let number = pos / chunk_size;
            let block_start = number * chunk_size;
            let block = self.shared.block(number)?;
            // A block may go on past the end of this log: never read that.
            let full_len = (until - block_start).min(chunk_size);
            let block = &block[..block.len().min(full_len as usize)];
            let data = block.get((pos - block_start) as usize..)?;
            if visit(pos, data).is_break() {
                return Some(());
            }
            // A block cut short holds no more of the log: never guess the rest.
            if (block.len() as u64) < full_len {
                return None;
            }
            pos = block_start + full_len;
        }
        Some(())
    }

    /// Like `walk`, from the start of line `index` to the end of the log.
    /// `None` also if the line was not found.
    fn walk_line(
        &self,
        index: u64,
        mut visit: impl FnMut(u64, &[u8]) -> ControlFlow<()>,
    ) -> Option<()> {
        let checkpoint = self.shared.read_index().checkpoint_before(index);
        let mut to_skip = index - checkpoint.line;
        self.walk(checkpoint.offset, self.end, |at, data| {
            let mut taken = 0;
            while to_skip > 0 {
                match memchr::memchr(b'\n', &data[taken..]) {
                    Some(newline) => {
                        taken += newline + 1;
                        to_skip -= 1;
                    }
                    None => return ControlFlow::Continue(()),
                }
            }
            visit(at + taken as u64, &data[taken..])
        })?;
        (to_skip == 0).then_some(())
    }

    /// Where line `index` starts. Below `line_count`.
    fn line_start(&self, index: u64) -> Option<u64> {
        let next = *self
            .shared
            .next_line
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(next) = next.filter(|next| next.line == index) {
            return Some(next.offset);
        }
        let checkpoint = self.shared.read_index().checkpoint_before(index);
        if checkpoint.line == index {
            return Some(checkpoint.offset);
        }
        let mut start = None;
        self.walk_line(index, |at, _| {
            start = Some(at);
            ControlFlow::Break(())
        })?;
        start
    }

    /// The text of a line of no more than `LONG_LINE` bytes, or else the map
    /// of the line, learnt by reading all of it. With where the next line
    /// starts, if there is one.
    fn read_line(&self, start: u64) -> Option<(Read, Option<u64>)> {
        let mut text = Vec::new();
        let mut long: Option<LongLine> = None;
        let mut newline = false;
        let mut next = None;
        self.walk(start, self.end, |at, data| {
            let (piece, found) = match memchr::memchr(b'\n', data) {
                Some(end) => {
                    next = Some(at + end as u64 + 1);
                    (&data[..end], true)
                }
                None => (data, false),
            };
            newline = found;
            match &mut long {
                Some(long) => long.feed(at, piece, found),
                None => {
                    text.extend_from_slice(piece);
                    // Also a line that ends in the first block: else it
                    // would be read whole on every call.
                    if text.len() as u64 > LONG_LINE {
                        let mut line = LongLine::new(start);
                        line.feed(start, &text, found);
                        long = Some(line);
                    }
                }
            }
            if found {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })?;
        let read = match long {
            Some(long) => Read::Long(Arc::new(long.finish(newline))),
            None => {
                if newline && text.last() == Some(&b'\r') {
                    text.pop();
                }
                Read::Short(into_string(text))
            }
        };
        Some((read, next))
    }

    /// The map of line `index` if it is long, learnt now if it was not
    /// before, or else its text.
    fn long_or_short(&self, index: u64) -> Option<Read> {
        let start = self.line_start(index)?;
        if let Some(map) = self.shared.line_maps.get(start) {
            return Some(Read::Long(map));
        }
        let (read, next) = self.read_line(start)?;
        if let Some(offset) = next {
            *self
                .shared
                .next_line
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(index::Checkpoint {
                line: index + 1,
                offset,
            });
        }
        Some(match read {
            Read::Long(map) => {
                self.shared.line_maps.insert(start, Arc::clone(&map));
                Read::Long(map)
            }
            short => short,
        })
    }

    /// Goes through a long line from the checkpoint before `column`, until
    /// `text` or `char` break. Calls `start` with the column of the
    /// checkpoint first.
    fn decode_long_line<T>(
        &self,
        map: &LineMap,
        column: u64,
        start: impl FnOnce(u64) -> T,
        mut text: impl FnMut(&mut T, &str) -> ControlFlow<()>,
        mut char: impl FnMut(&mut T, char),
    ) -> Option<T> {
        let checkpoint = map.checkpoint_before(column);
        let mut state = start(checkpoint.column);
        let mut decoder = Decoder::default();
        let mut visit = |_, unit: Unit<'_>| match unit {
            Unit::Text(piece) => text(&mut state, piece),
            Unit::Invalid => {
                char(&mut state, char::REPLACEMENT_CHARACTER);
                ControlFlow::Continue(())
            }
        };
        let mut stopped = false;
        self.walk(checkpoint.offset, map.end, |at, data| {
            let flow = decoder.feed(at, data, &mut visit);
            stopped = flow.is_break();
            flow
        })?;
        if !stopped {
            let _ = decoder.finish(&mut visit);
        }
        Some(state)
    }

    /// Draws a part of a long line from the checkpoint before it.
    fn part_of_long_line(&self, map: &LineMap, columns: Range<u64>) -> Option<LinePart> {
        let line_columns = Some(map.columns);
        if columns.start >= columns.end.min(map.columns) {
            return Some(Drawing::new(columns, map.columns, line_columns).finish());
        }
        let drawing = self.decode_long_line(
            map,
            columns.start,
            |column| Drawing::new(columns.clone(), column, line_columns),
            |drawing, text| drawing.text(text),
            |drawing, c| drawing.char(c),
        )?;
        Some(drawing.finish())
    }

    /// The characters of a long line in `columns`, from the checkpoint before
    /// them.
    fn characters_of_long_line(
        &self,
        map: &LineMap,
        columns: Range<u64>,
    ) -> Option<Vec<Character>> {
        if columns.start >= columns.end.min(map.columns) {
            // Nothing there, also not characters without a width at the
            // start of a line that has others.
            if map.columns > 0 || columns.start > 0 || columns.is_empty() {
                return Some(Vec::new());
            }
        }
        let collector = self.decode_long_line(
            map,
            columns.start,
            |column| Collector::new(columns.clone(), column),
            |collector, text| collector.text(text),
            |collector, c| collector.char(c),
        )?;
        Some(collector.finish())
    }
}

/// What reading a line from its start gave.
enum Read {
    Short(String),
    Long(Arc<LineMap>),
}

/// A long line read from its start, a piece at a time.
struct LongLine {
    decoder: Decoder,
    counter: Counter,
    /// Where the bytes fed end.
    end: u64,
    /// A `\r` at the end of the bytes fed, held back: it is not part of the
    /// text if a `\n` comes next.
    held_return: bool,
}

impl LongLine {
    fn new(start: u64) -> Self {
        Self {
            decoder: Decoder::default(),
            counter: Counter::new(start, SPACING, MAX_CHECKPOINTS),
            end: start,
            held_return: false,
        }
    }

    /// Feeds the bytes at `at`, right after those fed before. `newline` tells
    /// that a `\n` follows them.
    fn feed(&mut self, at: u64, bytes: &[u8], newline: bool) {
        if self.held_return {
            self.held_return = false;
            if newline && bytes.is_empty() {
                // It was the `\r` of `\r\n`: the text ended before it.
                return;
            }
            self.decode(at - 1, b"\r");
        }
        let bytes = match bytes.strip_suffix(b"\r") {
            Some(text) => {
                self.held_return = !newline;
                text
            }
            None => bytes,
        };
        self.decode(at, bytes);
        self.end = at + bytes.len() as u64;
    }

    fn decode(&mut self, at: u64, bytes: &[u8]) {
        let counter = &mut self.counter;
        let _ = self.decoder.feed(at, bytes, &mut |at, unit| {
            counter.unit(at, unit);
            ControlFlow::Continue(())
        });
    }

    /// Ends the line, at a `\n` or at the end of the log.
    fn finish(mut self, newline: bool) -> LineMap {
        if self.held_return && !newline {
            self.decode(self.end, b"\r");
            self.end += 1;
        }
        let counter = &mut self.counter;
        let _ = self.decoder.finish(&mut |at, unit| {
            counter.unit(at, unit);
            ControlFlow::Continue(())
        });
        LineMap {
            end: self.end,
            columns: self.counter.column,
            checkpoints: std::mem::take(&mut self.counter.checkpoints),
        }
    }
}

impl LineSource for FileLog {
    fn line_count(&self) -> u64 {
        self.line_count
    }

    fn line(&self, index: u64) -> Option<String> {
        if index >= self.line_count {
            return None;
        }
        let mut text = Vec::new();
        let mut newline = false;
        self.walk_line(index, |_, data| match memchr::memchr(b'\n', data) {
            Some(end) => {
                text.extend_from_slice(&data[..end]);
                newline = true;
                ControlFlow::Break(())
            }
            None => {
                text.extend_from_slice(data);
                ControlFlow::Continue(())
            }
        })?;
        if newline && text.last() == Some(&b'\r') {
            text.pop();
        }
        Some(into_string(text))
    }

    fn part(&self, index: u64, columns: Range<u64>) -> Option<LinePart> {
        if index >= self.line_count {
            return None;
        }
        match self.long_or_short(index)? {
            Read::Short(text) => Some(columns::part_of_line(&text, columns)),
            Read::Long(map) => self.part_of_long_line(&map, columns),
        }
    }

    fn characters(&self, index: u64, columns: Range<u64>) -> Option<Vec<Character>> {
        if index >= self.line_count {
            return None;
        }
        match self.long_or_short(index)? {
            Read::Short(text) => Some(columns::characters_of_line(&text, columns)),
            Read::Long(map) => self.characters_of_long_line(&map, columns),
        }
    }
}

impl fmt::Debug for FileLog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileLog")
            .field("line_count", &self.line_count)
            .field("end", &self.end)
            .field("chunk_size", &self.shared.chunk_size)
            .finish_non_exhaustive()
    }
}

/// Bytes that are not valid UTF-8 become U+FFFD.
fn into_string(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

/// Why a file could not be opened.
#[derive(Debug)]
pub enum OpenError {
    /// A folder, a named pipe or anything else that is not a regular file.
    NotAFile,
    /// The file starts with a UTF-16 byte order mark.
    Utf16,
    Io(io::Error),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAFile => f.write_str("not a regular file"),
            Self::Utf16 => f.write_str("the file is UTF-16, which cannot be read yet"),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for OpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for OpenError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
