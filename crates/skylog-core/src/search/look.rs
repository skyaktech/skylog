//! Looking for a hit in the lines of one piece.

use std::ops::{ControlFlow, Range};
use std::time::Instant;

use super::plan::Piece;
use super::{Direction, Looked, Source, Task};
use crate::columns::ColumnWalk;
use crate::file::{FileLog, KnownLines};
use crate::filter::{LINE_LIMIT, Matches, Pattern, lock, without_return};
use crate::source::LineSource;

/// Bytes of a piece read at first. Doubles up to the chunk size.
const FIRST_READ: u64 = 64 * 1024;
/// Bytes of a line that are kept: what is matched, and enough after it to
/// know the character it ends in.
const KEPT: usize = LINE_LIMIT + 4;

/// Why a piece was not looked at to its end.
enum Stopped {
    /// Its result is not needed any more.
    Skipped,
    Unreadable,
}

/// The line and the columns of a hit.
type Found = (u64, Range<u64>);

/// One job.
struct Look<'a> {
    task: &'a Task,
    number: u64,
    /// A matcher of its own, so that threads do not wait for one another.
    pattern: Pattern,
    /// See `Looked::Nothing`.
    over: Option<Range<u64>>,
}

/// Looks at `piece`, the `number`-th of the search.
pub(super) fn look(task: &Task, number: u64, piece: &Piece) -> Looked {
    if task.is_skipped(number) {
        return Looked::Skipped;
    }
    let mut look = Look {
        task,
        number,
        pattern: task.pattern.clone(),
        over: None,
    };
    let began = Instant::now();
    let mut count = 0;
    let found = match (&task.source, &piece.known) {
        (Source::File { log, buffers }, Some(known)) => {
            let mut buf = lock(buffers).pop().unwrap_or_default();
            let found = look.file(log, &piece.lines, known, &mut buf);
            lock(buffers).push(buf);
            found
        }
        (Source::Lines(source), _) => look.lines(&**source, &piece.lines, &mut count),
        (Source::File { .. }, None) => unreachable!("pieces are planned for their source"),
    };
    match found {
        // The look at a line may have ended early, see `first_hit`.
        _ if task.is_skipped(number) => Looked::Skipped,
        Ok(Some((line, columns))) => Looked::Hit(line, columns),
        Ok(None) => Looked::Nothing {
            over: look.over,
            lines: count,
            took: began.elapsed(),
        },
        Err(Stopped::Skipped) => Looked::Skipped,
        Err(Stopped::Unreadable) => Looked::Unreadable,
    }
}

impl Look<'_> {
    fn check_skipped(&self) -> Result<(), Stopped> {
        if self.task.is_skipped(self.number) {
            Err(Stopped::Skipped)
        } else {
            Ok(())
        }
    }

    /// Looks at `lines` of any log, and counts those it read.
    fn lines(
        &mut self,
        source: &dyn LineSource,
        lines: &Range<u64>,
        count: &mut u64,
    ) -> Result<Option<Found>, Stopped> {
        let task = self.task;
        let mut wanted = Wanted::new(task.among.as_ref(), lines.clone());
        while let Some(line) = wanted.next(task.direction) {
            // A line may take long to read: stop between any two.
            self.check_skipped()?;
            let text = source.line(line).ok_or(Stopped::Unreadable)?;
            *count += 1;
            if let Some(columns) = self.line(line, text.as_bytes()) {
                return Ok(Some((line, columns)));
            }
        }
        Ok(None)
    }

    /// Looks at `lines` of a file, which are among those in `known`. Reads
    /// from the start of `known`, a block at a time, also when searching
    /// back: then the last hit of the last block that has one counts.
    fn file(
        &mut self,
        log: &FileLog,
        lines: &Range<u64>,
        known: &KnownLines,
        buf: &mut Vec<u8>,
    ) -> Result<Option<Found>, Stopped> {
        let forward = self.task.direction == Direction::Forward;
        let mut found = None;
        // The line that `buf` starts with, and where it starts.
        let mut line = known.lines.start;
        let mut start = known.bytes.start;
        let mut size = FIRST_READ;
        buf.clear();
        while line < lines.end {
            self.check_skipped()?;
            let old = buf.len();
            let at = start + old as u64;
            let want = size
                .min(log.chunk_size())
                .min(known.bytes.end.saturating_sub(at)) as usize;
            size = size.saturating_mul(2);
            if want == 0 && old == 0 {
                // The file changed: fewer lines than were indexed.
                return Err(Stopped::Unreadable);
            }
            buf.resize(old + want, 0);
            let read = log
                .read_at(&mut buf[old..], at)
                .map_err(|_| Stopped::Unreadable)?;
            buf.truncate(old + read);

            if let Some(newline) = memchr::memrchr(b'\n', &buf[old..]) {
                let whole = old + newline + 1;
                let next = line + memchr::memchr_iter(b'\n', &buf[..whole]).count() as u64;
                if let Some(hit) = self.block(&buf[..whole], line..next, lines) {
                    found = Some(hit);
                    if forward {
                        return Ok(found);
                    }
                }
                line = next;
                start += whole as u64;
                buf.drain(..whole);
                if line >= lines.end {
                    break;
                }
            }
            if read < want {
                // The file was cut.
                return Err(Stopped::Unreadable);
            }
            // The rest has no `\n`: more of the line comes, unless the log
            // ends there or enough of the line was read.
            if want == 0 || buf.len() >= KEPT {
                if lines.contains(&line)
                    && self.task.is_among(line)
                    && let Some(columns) = self.line(line, buf)
                {
                    found = Some((line, columns));
                    if forward {
                        return Ok(found);
                    }
                }
                line += 1;
                start += buf.len() as u64;
                if want > 0 && line < lines.end {
                    start = self.next_start(log, line, start, known.bytes.end, buf)?;
                }
                buf.clear();
            }
        }
        Ok(found)
    }

    /// Where line `next` starts: after the first `\n` from `at` on.
    fn next_start(
        &self,
        log: &FileLog,
        next: u64,
        mut at: u64,
        end: u64,
        buf: &mut Vec<u8>,
    ) -> Result<u64, Stopped> {
        let (line, start) = log.known_start_before(next);
        if line == next {
            return Ok(start);
        }
        while at < end {
            self.check_skipped()?;
            let want = (KEPT as u64).min(log.chunk_size()).min(end - at) as usize;
            buf.resize(want, 0);
            let read = log.read_at(buf, at).map_err(|_| Stopped::Unreadable)?;
            if let Some(newline) = memchr::memchr(b'\n', &buf[..read]) {
                return Ok(at + newline as u64 + 1);
            }
            if read < want {
                break;
            }
            at += want as u64;
        }
        Err(Stopped::Unreadable)
    }

    /// The first hit, in the direction of the search, in those of `lines`
    /// that are in `block`: whole lines, each with its `\n`, with these
    /// numbers.
    fn block(&mut self, block: &[u8], numbers: Range<u64>, lines: &Range<u64>) -> Option<Found> {
        let task = self.task;
        let range = numbers.start.max(lines.start)..numbers.end.min(lines.end);
        let mut wanted = Wanted::new(task.among.as_ref(), range);
        match task.direction {
            Direction::Forward => {
                // Line `next` starts at `start`.
                let (mut next, mut start) = (numbers.start, 0);
                while let Some(line) = wanted.next(Direction::Forward) {
                    while next < line {
                        start += memchr::memchr(b'\n', &block[start..])? + 1;
                        next += 1;
                    }
                    let end = start + memchr::memchr(b'\n', &block[start..])?;
                    if let Some(columns) = self.line(line, without_return(&block[start..end])) {
                        return Some((line, columns));
                    }
                    start = end + 1;
                    next += 1;
                }
            }
            Direction::Backward => {
                let start_of = |end: usize| {
                    memchr::memrchr(b'\n', &block[..end - 1]).map_or(0, |newline| newline + 1)
                };
                // The line before line `next` ends at `end`, after its `\n`.
                let (mut next, mut end) = (numbers.end, block.len());
                while let Some(line) = wanted.next(Direction::Backward) {
                    while next - 1 > line {
                        end = start_of(end);
                        next -= 1;
                    }
                    let start = start_of(end);
                    if let Some(columns) = self.line(line, without_return(&block[start..end - 1])) {
                        return Some((line, columns));
                    }
                    end = start;
                    next -= 1;
                }
            }
        }
        None
    }

    /// The first hit of a line in the direction of the search. In the line
    /// where the search starts, only on the right side of that place: one on
    /// the other side is kept in `over`.
    fn line(&mut self, line: u64, text: &[u8]) -> Option<Range<u64>> {
        if !self.pattern.is_match(&text[..text.len().min(LINE_LIMIT)]) {
            return None;
        }
        let direction = self.task.direction;
        let from = self.task.from;
        let column = match direction {
            _ if from.line == line => from.column,
            Direction::Forward => 0,
            Direction::Backward => u64::MAX,
        };
        let is_skipped = || self.task.is_skipped(self.number);
        let (near, over) = first_hit(&self.pattern, text, direction, column, is_skipped);
        if near.is_none() && from.line == line {
            self.over = over;
        }
        near
    }
}

/// The first hit of a line from `column` on, in this direction, and the
/// first from the end of the line where the search comes in. The second is
/// only sure to be there if there is no first. Ends early, and may give any of
/// the hits, once the piece `is_skipped`, which it then is for good: `look`
/// gives none of them.
fn first_hit(
    pattern: &Pattern,
    text: &[u8],
    direction: Direction,
    column: u64,
    is_skipped: impl Fn() -> bool,
) -> (Option<Range<u64>>, Option<Range<u64>>) {
    let (mut near, mut over) = (None, None);
    let mut take = |hit: Range<u64>| match direction {
        Direction::Forward => {
            if hit.start >= column {
                near = Some(hit);
                return ControlFlow::Break(());
            }
            over.get_or_insert(hit);
            ControlFlow::Continue(())
        }
        Direction::Backward => {
            if hit.end <= column {
                near = Some(hit.clone());
            }
            over = Some(hit);
            ControlFlow::Continue(())
        }
    };
    let mut walk = ColumnWalk::new(&text[..text.len().min(KEPT)]);
    let text = &text[..text.len().min(LINE_LIMIT)];
    // A hit that the next match may still have a column in common with.
    let mut open: Option<Range<u64>> = None;
    let flow = pattern.find_each(text, 0..text.len(), |found| {
        // Each match may take a look at all the rest of a long line.
        if is_skipped() {
            return ControlFlow::Break(());
        }
        if found.is_empty() {
            return ControlFlow::Continue(());
        }
        let Some(columns) = walk.columns(found) else {
            return ControlFlow::Continue(());
        };
        match &mut open {
            Some(hit) if columns.start < hit.end => hit.end = hit.end.max(columns.end),
            _ => {
                if let Some(hit) = open.replace(columns) {
                    take(hit)?;
                }
            }
        }
        ControlFlow::Continue(())
    });
    if let (ControlFlow::Continue(()), Some(hit)) = (flow, open) {
        let _ = take(hit);
    }
    (near, over)
}

/// The lines of a range to look at, from either end: all, or those in a set.
enum Wanted<'a> {
    All(Range<u64>),
    Among(Box<dyn DoubleEndedIterator<Item = u64> + 'a>),
}

impl<'a> Wanted<'a> {
    fn new(among: Option<&'a Matches>, lines: Range<u64>) -> Self {
        match among {
            None => Self::All(lines),
            Some(_) if lines.is_empty() => Self::All(0..0),
            Some(set) => Self::Among(Box::new(set.lines_in(lines))),
        }
    }

    fn next(&mut self, direction: Direction) -> Option<u64> {
        match (self, direction) {
            (Self::All(lines), Direction::Forward) => lines.next(),
            (Self::All(lines), Direction::Backward) => lines.next_back(),
            (Self::Among(lines), Direction::Forward) => lines.next(),
            (Self::Among(lines), Direction::Backward) => lines.next_back(),
        }
    }
}
