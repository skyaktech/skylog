//! Lines of a UTF-8 log file of any size.
//!
//! The file is taken as it was when opened: bytes appended later are never
//! read, and a file deleted or renamed over keeps reading through its open
//! handle.

mod cache;
mod index;
mod indexing;
mod sys;

use std::fmt;
use std::fs::{self, File};
use std::io;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::source::LineSource;
use cache::{Block, BlockCache};
use index::Index;
use indexing::Task;
pub use indexing::{IndexError, Indexing, Progress};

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

impl LineSource for FileLog {
    fn line_count(&self) -> u64 {
        self.line_count
    }

    fn line(&self, index: u64) -> Option<String> {
        if index >= self.line_count {
            return None;
        }
        let chunk_size = self.shared.chunk_size;
        let checkpoint = self.shared.read_index().checkpoint_before(index);
        let mut to_skip = index - checkpoint.line;
        let mut pos = checkpoint.offset;
        let mut text = Vec::new();
        while pos < self.end {
            let number = pos / chunk_size;
            let block_start = number * chunk_size;
            let block = self.shared.block(number)?;
            // A block may go on past the end of this log: never read that.
            let full_len = (self.end - block_start).min(chunk_size);
            let block = &block[..block.len().min(full_len as usize)];
            let data = block.get((pos - block_start) as usize..)?;

            let mut taken = 0;
            while to_skip > 0 {
                match memchr::memchr(b'\n', &data[taken..]) {
                    Some(at) => {
                        taken += at + 1;
                        to_skip -= 1;
                    }
                    None => {
                        taken = data.len();
                        break;
                    }
                }
            }
            if to_skip == 0 {
                let rest = &data[taken..];
                if let Some(at) = memchr::memchr(b'\n', rest) {
                    text.extend_from_slice(&rest[..at]);
                    if text.last() == Some(&b'\r') {
                        text.pop();
                    }
                    return Some(into_string(text));
                }
                text.extend_from_slice(rest);
            }

            // A block cut short holds no more of the line: never guess the rest.
            if (block.len() as u64) < full_len {
                return None;
            }
            pos = block_start + full_len;
        }
        // The last line, with no `\n` after it.
        (to_skip == 0).then(|| into_string(text))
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
