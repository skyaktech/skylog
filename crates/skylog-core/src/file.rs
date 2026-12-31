//! Lines of a UTF-8 log file of any size.
//!
//! A file that is opened is taken as it was then: bytes appended later are
//! never read. A file that is followed (`FileLog::follow`) is read on as it
//! grows, and each snapshot of it is taken as the file was at that moment. When
//! it is cut, rewritten or replaced, it is loaded anew, as another log. A file
//! deleted or renamed over keeps reading through its open handle.

mod cache;
mod follow;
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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::columns::{self, Collector, Counter, Decoder, Drawing, NearPart, Unit};
use crate::filter::{LINE_LIMIT, Pattern};
use crate::source::{Character, LinePart, LineSource};
use cache::{Block, BlockCache};
pub use follow::{FollowOptions, Following, Status};
use index::Index;
use indexing::Task;
pub use indexing::{IndexError, Indexing, Progress};
use line_maps::{
    LONG_LINE, LineMap, LineMaps, MAX_CHECKPOINTS, MapKey, SPACING, checkpoint_before,
};

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";
/// Bytes of a long line read at a time when it is read only as far as
/// needed.
const READ_AT_ONCE: usize = 64 * 1024;

/// A log file, indexed when opened, or the lines of it found so far: a
/// snapshot of an `Indexing` or a `Following`. It never changes. A clone is the
/// same snapshot, and shares the file, the index and the cache.
#[derive(Clone)]
pub struct FileLog {
    shared: Arc<Shared>,
    line_count: u64,
    complete_lines: u64,
    /// Where the last complete line ends, or the first line starts.
    complete_end: u64,
    /// Where the bytes indexed end. Nothing at or after it is read.
    end: u64,
    /// The length of the file when this was taken.
    file_len: u64,
}

/// Opens a regular file. Never waits for the writer of a named pipe.
fn open_file(path: &Path) -> Result<File, OpenError> {
    // Checked before opening too, so that nothing else is opened, unless it
    // comes to the path in between.
    if !fs::metadata(path)?.is_file() {
        return Err(OpenError::NotAFile);
    }
    let file = sys::open_at_once(path)?;
    if !file.metadata()?.is_file() {
        return Err(OpenError::NotAFile);
    }
    Ok(file)
}

/// Checks that the lines of the file can be read.
fn check_text(file: &File) -> Result<(), OpenError> {
    if is_utf16(file)? {
        return Err(OpenError::Utf16);
    }
    if hides_its_length(file)? {
        return Err(OpenError::NoLength);
    }
    Ok(())
}

/// Whether the file has a byte though its length is 0, as those in `/proc` of
/// Linux do.
fn hides_its_length(file: &File) -> io::Result<bool> {
    let is_empty = || Ok::<_, io::Error>(file.metadata()?.len() == 0);
    // Asked again after the read: the byte may have been written since.
    Ok(is_empty()? && sys::read_at(file, &mut [0], 0)? > 0 && is_empty()?)
}

/// Whether the file starts with a UTF-16 byte order mark.
fn is_utf16(file: &File) -> io::Result<bool> {
    let mut head = [0; 2];
    let read = sys::read_at(file, &mut head, 0)?;
    Ok(matches!(&head[..read], b"\xFF\xFE" | b"\xFE\xFF"))
}

/// What all snapshots of one log share.
struct Shared {
    /// Another load of the same file shares it.
    file: Arc<File>,
    /// Which load of its `Following` this is, or else 0.
    generation: u64,
    /// The length of the file when it was opened, or looked at last if it is
    /// followed. Nothing at or after it is read. It never gets less.
    len: AtomicU64,
    /// Whether the file ends before `len`, as those in `/sys` of Linux do, and
    /// all that it has is indexed.
    ends_early: AtomicBool,
    chunk_size: u64,
    index: RwLock<Index>,
    cache: BlockCache,
    /// Of the long lines read last.
    line_maps: LineMaps,
    /// Where the line after the one read last starts, so that reading lines
    /// one after another needs no lookup.
    next_line: Mutex<Option<index::Checkpoint>>,
    /// Where the line looked up last starts, so that reading the same line
    /// again, as for its colors after its text, needs no lookup either.
    this_line: Mutex<Option<index::Checkpoint>>,
    /// The long line read last only as far as needed, to read on from there.
    reading: Mutex<Option<Reading>>,
    /// Whether some of what is indexed was not in the file when it was read,
    /// since that was noticed last.
    missed: AtomicBool,
    /// How often it was noticed, and the file was whole again.
    mended: AtomicU64,
}

impl FileLog {
    pub const DEFAULT_CHUNK_SIZE: usize = 4 * 1024 * 1024;

    /// Opens and indexes the file. Returns when the index is complete. On a
    /// `rayon` worker, it runs other jobs of the pool meanwhile.
    ///
    /// If the file is cut shorter while it is indexed, the log may count lines
    /// past the new end. Those read as `None`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, OpenError> {
        Self::open_with_chunk_size(path, Self::default_chunk_size())
    }

    /// Like `open`, reading `chunk_size` bytes at a time, for indexing and for
    /// looking up lines. Any size gives the same lines.
    ///
    /// If the file is cut shorter while it is indexed, the log may count lines
    /// past the new end. Those read as `None`.
    ///
    /// The blocks kept for looking up lines stay within 64 MiB for the default
    /// chunk size. One block is kept whatever its size, and for very small
    /// chunks only the data is counted.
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
    ///
    /// The blocks kept for looking up lines stay within 64 MiB for the default
    /// chunk size. One block is kept whatever its size, and for very small
    /// chunks only the data is counted.
    pub fn open_in_background_with_chunk_size(
        path: impl AsRef<Path>,
        chunk_size: NonZeroUsize,
    ) -> Result<Indexing, OpenError> {
        let (shared, start) = Shared::open(path.as_ref(), chunk_size)?;
        indexing::start(shared, start)
    }

    /// Opens the file and returns at once. It is indexed in the background,
    /// and so is what is appended to it later, until the `Following` is
    /// dropped. A file that is cut or rewritten is loaded again, and so is
    /// another one that comes to the path. `on_change` is called after each
    /// change of what the `Following` tells, on a thread of its own.
    ///
    /// It may be called many times a second, and holds up the indexing
    /// meanwhile, so it should do next to nothing.
    pub fn follow(
        path: impl AsRef<Path>,
        options: FollowOptions,
        on_change: impl Fn() + Send + Sync + 'static,
    ) -> Result<Following, OpenError> {
        let path = path.as_ref();
        let (shared, start) = Shared::open(path, options.chunk_size)?;
        follow::start(shared, start, path, &options, on_change)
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
            complete_lines: index.complete_lines,
            complete_end: index.complete_end,
            end: index.end,
            // With the lock, so that it is not less than `end`.
            file_len: shared.len_for(&index),
        }
    }
}

impl Shared {
    /// Opens the file and checks that it can be indexed. Returns where its
    /// first line starts, after a byte order mark.
    fn open(path: &Path, chunk_size: NonZeroUsize) -> Result<(Arc<Self>, u64), OpenError> {
        let file = open_file(path)?;
        check_text(&file)?;
        Ok(Self::load(Arc::new(file), chunk_size, 0)?)
    }

    /// Begins a load of an open file as it is now. Returns where its first
    /// line starts, after a byte order mark.
    fn load(
        file: Arc<File>,
        chunk_size: NonZeroUsize,
        generation: u64,
    ) -> io::Result<(Arc<Self>, u64)> {
        let len = file.metadata()?.len();
        let mut head = [0; UTF8_BOM.len()];
        let read = sys::read_at(&file, &mut head, 0)?;
        let start = if head[..read] == *UTF8_BOM {
            UTF8_BOM.len() as u64
        } else {
            0
        };

        let chunk_size = chunk_size.get() as u64;
        let shared = Self {
            file,
            generation,
            // The byte order mark may have been written after the length was
            // read.
            len: AtomicU64::new(len.max(start)),
            ends_early: AtomicBool::new(false),
            chunk_size,
            index: RwLock::new(Index::new(start)),
            cache: BlockCache::new(chunk_size as usize),
            line_maps: LineMaps::default(),
            next_line: Mutex::default(),
            this_line: Mutex::default(),
            reading: Mutex::default(),
            missed: AtomicBool::new(false),
            mended: AtomicU64::new(0),
        };
        Ok((Arc::new(shared), start))
    }

    fn read_index(&self) -> RwLockReadGuard<'_, Index> {
        self.index.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_index(&self) -> RwLockWriteGuard<'_, Index> {
        self.index.write().unwrap_or_else(PoisonError::into_inner)
    }

    fn len(&self) -> u64 {
        self.len.load(Ordering::Acquire)
    }

    /// The length to tell of, with the index as it is now: that of what the
    /// file has, if it ends before the one that the system gives.
    fn len_for(&self, index: &Index) -> u64 {
        if self.ends_early.load(Ordering::Acquire) {
            index.end
        } else {
            self.len()
        }
    }

    /// Notes a new length of the file. Returns whether it is longer than
    /// before.
    fn grow(&self, len: u64) -> bool {
        self.len.fetch_max(len, Ordering::AcqRel) < len
    }

    /// Whether the file has a byte after what is indexed.
    fn has_more(&self) -> io::Result<bool> {
        let end = self.read_index().end;
        Ok(sys::read_at(&self.file, &mut [0], end)? > 0)
    }

    /// Whether the first or the last bytes of what is indexed are not what
    /// they were then. Reads no more than those.
    fn is_rewritten(&self) -> io::Result<bool> {
        let (ends, end) = {
            let index = self.read_index();
            (index.ends.clone(), index.end)
        };
        let differs = |before: &[u8], offset| {
            let mut now = vec![0; before.len()];
            let read = sys::read_at(&self.file, &mut now, offset)?;
            Ok::<_, io::Error>(now[..read] != *before)
        };
        Ok(differs(&ends.first, 0)? || differs(&ends.last, end - ends.last.len() as u64)?)
    }

    /// Tells once that something could not be read before, now that the file is
    /// whole. Returns whether that is so.
    fn mend(&self) -> bool {
        let missed = self.missed.swap(false, Ordering::AcqRel);
        if missed {
            self.mended.fetch_add(1, Ordering::AcqRel);
        }
        missed
    }

    /// Block `number`: `chunk_size` bytes from `number * chunk_size`, or fewer
    /// at the end, but `needed` at least, which are before it. Shorter than
    /// that if the file was cut. `None` if reading failed.
    fn block(&self, number: u64, needed: usize) -> Option<Block> {
        let start = number * self.chunk_size;
        let len = self.len().saturating_sub(start).min(self.chunk_size) as usize;
        self.cache.get_or_read(number, needed, || {
            let mut buf = vec![0; len];
            let read = sys::read_at(&self.file, &mut buf, start).ok()?;
            buf.truncate(read);
            if read < needed {
                self.missed.store(true, Ordering::Release);
            }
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
            // A block may go on past the end of this log: never read that.
            let full_len = (until - block_start).min(chunk_size);
            let block = self.shared.block(number, full_len as usize)?;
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
        let known = |line: &Mutex<Option<index::Checkpoint>>| {
            line.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .filter(|known| known.line == index)
                .map(|known| known.offset)
        };
        let start = match known(&self.shared.this_line).or_else(|| known(&self.shared.next_line)) {
            Some(start) => start,
            None => {
                let checkpoint = self.shared.read_index().checkpoint_before(index);
                if checkpoint.line == index {
                    checkpoint.offset
                } else {
                    let mut start = None;
                    self.walk_line(index, |at, _| {
                        start = Some(at);
                        ControlFlow::Break(())
                    })?;
                    start?
                }
            }
        };
        *self
            .shared
            .this_line
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(index::Checkpoint {
            line: index,
            offset: start,
        });
        Some(start)
    }

    /// The map of line `index`, which starts at `start`, is kept by this.
    fn map_key(&self, index: u64, start: u64) -> MapKey {
        MapKey {
            start,
            open_end: (index >= self.complete_lines).then_some(self.end),
        }
    }

    /// The line `key` tells of: its text if it has no more than
    /// `LONG_LINE` bytes, or else its map. With `columns`, a long line is read
    /// only as far as needed for the characters in them, and a map of what
    /// was read is enough. With where the next line starts, once known.
    fn read_line(&self, key: MapKey, columns: Option<&Range<u64>>) -> Option<(Read, Option<u64>)> {
        let start = key.start;
        // Another line leaves it as it is, so that reading on in it does not
        // start over. One that a later snapshot has read past the end of this
        // one is of no use here.
        let resumed = {
            let mut stored = self
                .shared
                .reading
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if stored
                .as_ref()
                .is_some_and(|reading| reading.start == start && reading.next <= self.end)
            {
                stored.take()
            } else {
                None
            }
        };
        let mut reading = match resumed {
            Some(reading) => reading,
            None => match self.read_start(start)? {
                Started::Short(bytes, next) => return Some((Read::Short(bytes), next)),
                Started::Long(reading) => reading,
            },
        };
        let until = columns.map_or(u64::MAX, |columns| columns.end);
        let mut newline = false;
        self.walk(reading.next, self.end, |at, data| {
            let (text, found) = match memchr::memchr(b'\n', data) {
                Some(end) => (&data[..end], true),
                None => (data, false),
            };
            let mut fed = 0;
            loop {
                if reading.reached(until) {
                    return ControlFlow::Break(());
                }
                let piece = &text[fed..text.len().min(fed + READ_AT_ONCE)];
                fed += piece.len();
                let last = fed == text.len();
                reading.feed(at + (fed - piece.len()) as u64, piece, found && last);
                if last {
                    break;
                }
            }
            if found {
                newline = true;
                reading.next += 1;
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })?;
        if let Some(columns) = columns.filter(|_| !newline && reading.next < self.end) {
            let map = reading.map_from(columns.start);
            *self
                .shared
                .reading
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(reading);
            return Some((Read::Long(Arc::new(map)), None));
        }
        let next = newline.then_some(reading.next);
        let map = Arc::new(reading.line.finish(newline));
        self.shared.line_maps.insert(key, Arc::clone(&map));
        Some((Read::Long(map), next))
    }

    /// Reads a line from its start, until it ends or turns out to be long.
    fn read_start(&self, start: u64) -> Option<Started> {
        let mut text = Vec::new();
        let mut next = None;
        let mut long = None;
        self.walk(start, self.end, |at, data| {
            let (piece, found) = match memchr::memchr(b'\n', data) {
                Some(end) => (&data[..end], true),
                None => (data, false),
            };
            // Up to one byte more than a short line has.
            let room = (LONG_LINE as usize + 1) - text.len();
            if piece.len() >= room {
                text.extend_from_slice(&piece[..room]);
                let mut line = LongLine::new(start);
                line.feed(start, &text, false);
                long = Some(Reading {
                    start,
                    line,
                    next: at + room as u64,
                    before: 0,
                });
                return ControlFlow::Break(());
            }
            text.extend_from_slice(piece);
            if found {
                next = Some(at + piece.len() as u64 + 1);
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })?;
        if let Some(reading) = long {
            return Some(Started::Long(reading));
        }
        if next.is_some() && text.last() == Some(&b'\r') {
            text.pop();
        }
        Some(Started::Short(text, next))
    }

    /// The map of line `index` if it is long, learnt now if it was not
    /// before, or else its text. With `columns`, as `read_line`.
    fn long_or_short(&self, index: u64, columns: Option<&Range<u64>>) -> Option<Read> {
        let start = self.line_start(index)?;
        let key = self.map_key(index, start);
        if let Some(map) = self.shared.line_maps.get(key) {
            return Some(Read::Long(map));
        }
        let (read, next) = self.read_line(key, columns)?;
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
        Some(read)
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

    /// The near part of a long line, from the checkpoint before it: its bytes
    /// with a few bytes around it, where in them it is, and the column where
    /// it starts. No other bytes are read.
    fn near_part_of_long_line(
        &self,
        index: u64,
        map: &LineMap,
        columns: &Range<u64>,
    ) -> Option<(Vec<u8>, Range<usize>, u64)> {
        let start = self.line_start(index)?;
        let limit = map.end.min(start.saturating_add(LINE_LIMIT as u64));
        let near = columns::near_columns(columns);
        let checkpoint = map.checkpoint_before(near.start);
        let mut part = NearPart::new(near, checkpoint.column);
        let mut decoder = Decoder::default();
        let mut visit = |at, unit: Unit<'_>| match unit {
            Unit::Text(text) => part.text(at, text),
            Unit::Invalid => part.invalid(at),
        };
        let mut stopped = false;
        self.walk(checkpoint.offset, limit, |at, data| {
            let flow = decoder.feed(at, data, &mut visit);
            stopped = flow.is_break();
            flow
        })?;
        if !stopped {
            let _ = decoder.finish(&mut visit);
        }
        let (bytes, column) = part.finish(limit);
        // Enough for the character before and the one after, for `\b`, and
        // at least one byte before unless it is the start of the line, for `^`.
        let from = bytes.start.saturating_sub(4).max(start);
        let until = bytes.end.saturating_add(4).min(limit);
        let mut text = Vec::with_capacity((until - from) as usize);
        let mut complete = false;
        self.walk(from, until, |at, data| {
            let take = data.len().min((until - at) as usize);
            text.extend_from_slice(&data[..take]);
            complete = at + take as u64 >= until;
            if complete {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })?;
        if !complete && from < until {
            return None;
        }
        let near = (bytes.start - from) as usize..(bytes.end - from) as usize;
        Some((text, near, column))
    }

    /// The text of line `index`, or its map if it is long, read as far as the
    /// first character after the near part of `columns`.
    fn read_near(&self, index: u64, columns: &Range<u64>) -> Option<Read> {
        if index >= self.line_count {
            return None;
        }
        let near = columns::near_columns(columns);
        self.long_or_short(index, Some(&(near.start..near.end.saturating_add(1))))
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
    /// The bytes of a short line, without its line ending.
    Short(Vec<u8>),
    /// The map of a long line, or of as much of it as was asked for.
    Long(Arc<LineMap>),
}

/// How reading a line from its start began.
enum Started {
    /// The bytes of a short line, and where the next line starts, if there
    /// is one.
    Short(Vec<u8>, Option<u64>),
    Long(Reading),
}

/// A long line read from its start as far as was needed.
struct Reading {
    /// Where the line starts.
    start: u64,
    line: LongLine,
    /// Where the bytes not read yet start.
    next: u64,
    /// The columns before the bytes read last.
    before: u64,
}

impl Reading {
    /// Feeds the bytes at `next`. `newline` tells that a `\n` follows them.
    fn feed(&mut self, at: u64, bytes: &[u8], newline: bool) {
        self.before = self.line.counter.column;
        self.line.feed(at, bytes, newline);
        self.next = at + bytes.len() as u64;
    }

    /// Whether every character that starts before `column` was read, and a
    /// character with a width after them, so that those without a width
    /// that follow them were read too.
    fn reached(&self, column: u64) -> bool {
        self.before >= column && self.line.counter.column > self.before
    }

    /// A map of the part read so far, enough for the characters from
    /// `column` up to where `reached` is true.
    fn map_from(&self, column: u64) -> LineMap {
        let checkpoints = &self.line.counter.checkpoints;
        LineMap {
            end: self.line.end,
            columns: self.line.counter.column,
            checkpoints: vec![checkpoint_before(checkpoints, column)],
        }
    }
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
        match self.long_or_short(index, None)? {
            Read::Short(bytes) => Some(columns::part_of_line(&into_string(bytes), columns)),
            Read::Long(map) => self.part_of_long_line(&map, columns),
        }
    }

    fn characters(&self, index: u64, columns: Range<u64>) -> Option<Vec<Character>> {
        if index >= self.line_count {
            return None;
        }
        match self.long_or_short(index, Some(&columns))? {
            Read::Short(bytes) => Some(columns::characters_of_line(&into_string(bytes), columns)),
            Read::Long(map) => self.characters_of_long_line(&map, columns),
        }
    }

    fn matched(
        &self,
        index: u64,
        pattern: &Pattern,
        columns: Range<u64>,
    ) -> Option<Vec<Range<u64>>> {
        self.matched_each(index, &[pattern], columns)?.pop()
    }

    fn matched_each(
        &self,
        index: u64,
        patterns: &[&Pattern],
        columns: Range<u64>,
    ) -> Option<Vec<Vec<Range<u64>>>> {
        match self.read_near(index, &columns)? {
            Read::Short(bytes) => Some(columns::matched_in_line(&bytes, patterns, columns)),
            Read::Long(_) if columns.is_empty() => Some(vec![Vec::new(); patterns.len()]),
            Read::Long(map) => {
                let (text, near, column) = self.near_part_of_long_line(index, &map, &columns)?;
                let matched = patterns
                    .iter()
                    .map(|pattern| {
                        columns::matched_in(&text, near.clone(), column, pattern, &columns)
                    })
                    .collect();
                Some(matched)
            }
        }
    }

    fn first_match(&self, index: u64, patterns: &[&Pattern], columns: Range<u64>) -> Option<usize> {
        match self.read_near(index, &columns)? {
            Read::Short(bytes) => columns::first_match_in_line(&bytes, patterns, columns),
            Read::Long(_) if columns.is_empty() => None,
            Read::Long(map) => {
                let (text, near, _) = self.near_part_of_long_line(index, &map, &columns)?;
                patterns
                    .iter()
                    .position(|pattern| pattern.is_match_in(&text, near.clone()))
            }
        }
    }
}

/// What is known of the lines without reading the file.
impl FileLog {
    /// How many lines, from the first on, have their line ending. Their
    /// text is the same in every later snapshot of the same generation.
    pub fn complete_lines(&self) -> u64 {
        self.complete_lines
    }

    /// Which load of its `Following` this is a snapshot of: 0 for the
    /// first, one more for each one after it. 0 for every other log.
    ///
    /// Lines, and matches found in them, are only good for snapshots of the
    /// same generation.
    pub fn generation(&self) -> u64 {
        self.shared.generation
    }

    /// How often the file was whole again after some of what is indexed could
    /// not be read: it was cut only for a moment, as when a program saves it.
    /// Unlike the rest of a snapshot, this goes on. What failed before it got
    /// more may be tried again. Always 0 for a log that is not followed.
    pub fn mended(&self) -> u64 {
        self.shared.mended.load(Ordering::Acquire)
    }

    /// The length of the file when it was opened. For a snapshot of a
    /// `Following`: when it was looked at last before the snapshot, or how
    /// many bytes it has if they are fewer than its length tells.
    pub fn file_len(&self) -> u64 {
        self.file_len
    }

    /// How far it was indexed when it was taken, of `file_len`.
    pub fn progress(&self) -> Progress {
        Progress {
            indexed: self.end,
            total: self.file_len,
        }
    }

    /// Where line `line` starts, or a little before: where the last line
    /// at or before it whose start is known starts. Never gets less for a
    /// later line, also in a later snapshot of the same generation.
    pub fn position_before(&self, line: u64) -> u64 {
        self.known_start_before(line).1
    }
}

/// What a scan or a search of the file needs, past the block cache.
impl FileLog {
    pub(crate) fn chunk_size(&self) -> u64 {
        self.shared.chunk_size
    }

    /// Where the bytes of this log end.
    pub(crate) fn end(&self) -> u64 {
        self.end
    }

    /// Where the last complete line ends: the last line starts there if it
    /// is open.
    pub(crate) fn complete_end(&self) -> u64 {
        self.complete_end
    }

    /// The last line at or before `line` whose start is known, and that
    /// start.
    pub(crate) fn known_start_before(&self, line: u64) -> (u64, u64) {
        let checkpoint = self.shared.read_index().checkpoint_before(line);
        (checkpoint.line, checkpoint.offset)
    }

    /// Lines from the last known start at or before `line` on, to past
    /// `line`: at least `bytes` bytes, or up to the end of the log.
    pub(crate) fn known_lines_from(&self, line: u64, bytes: u64) -> KnownLines {
        let index = self.shared.read_index();
        let start = index.checkpoint_before(line);
        let end = self.known_end(&index, line, start.offset.saturating_add(bytes));
        KnownLines::between(start, end)
    }

    /// Lines up to the first known start after `line`: at least `bytes`
    /// bytes and from `line` or before it, or from the start of the log.
    pub(crate) fn known_lines_to(&self, line: u64, bytes: u64) -> KnownLines {
        let index = self.shared.read_index();
        let end = self.known_end(&index, line, 0);
        let start = index.checkpoint_before_both(line, end.offset.saturating_sub(bytes));
        KnownLines::between(start, end)
    }

    /// The first known start after `line` and not before `offset`, or the
    /// end of this log. The index may have grown past it.
    fn known_end(&self, index: &Index, line: u64, offset: u64) -> index::Checkpoint {
        index
            .checkpoint_after(line, offset)
            .filter(|end| end.line < self.line_count)
            .unwrap_or(index::Checkpoint {
                line: self.line_count,
                offset: self.end,
            })
    }

    /// Reads bytes of this log at `offset` until `buf` is full or the file
    /// ends, which is before that only if it was cut. Returns how many bytes
    /// were read.
    pub(crate) fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
        let read = sys::read_at(&self.shared.file, buf, offset)?;
        if read < buf.len() {
            self.shared.missed.store(true, Ordering::Release);
        }
        Ok(read)
    }
}

/// Whole lines whose first and last byte are known without reading the file.
pub(crate) struct KnownLines {
    pub lines: Range<u64>,
    pub bytes: Range<u64>,
}

impl KnownLines {
    fn between(start: index::Checkpoint, end: index::Checkpoint) -> Self {
        Self {
            lines: start.line..end.line,
            bytes: start.offset..end.offset,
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
    /// The system gives its length as 0, but it has a text, as the files in
    /// `/proc` of Linux do.
    NoLength,
    Io(io::Error),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAFile => f.write_str("not a regular file"),
            Self::Utf16 => f.write_str("the file is UTF-16, which cannot be read yet"),
            Self::NoLength => f.write_str("the file is not empty, but its length is given as 0"),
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
