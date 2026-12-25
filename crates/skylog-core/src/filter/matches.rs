//! Sets of lines, compressed, that never change once made.
//!
//! A set is a list of parts in line order, each the lines of a stretch of
//! the log as offsets from where it starts. A scan adds parts at the end, so
//! that a snapshot shares every part with the ones before.

use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use roaring::RoaringTreemap;

/// A part is put together with the one before it once it has more than one
/// line for this many of that one. So a set that grows a little at a time
/// keeps few parts, and copies its large ones seldom.
const PART_RATIO: u64 = 8;
/// `combine_after` makes no parts of more lines than this by joining them:
/// what a scan of a large log finds comes in parts that are large anyway.
const JOINED_LIMIT: u64 = 64 * 1024;

/// Lines of a log, among the first `scanned()` of them. It never changes.
#[derive(Clone)]
pub struct Matches {
    parts: Arc<[Arc<Part>]>,
    len: u64,
    scanned: u64,
}

/// Lines from `from` on, before those of the next part.
#[derive(Debug)]
pub(super) struct Part {
    pub from: u64,
    /// Lines in the parts before.
    pub before: u64,
    /// Offsets from `from`.
    pub offsets: RoaringTreemap,
}

impl Part {
    fn lines(&self) -> impl Iterator<Item = u64> + '_ {
        self.offsets.iter().map(|offset| self.from + offset)
    }
}

impl Matches {
    pub fn new(lines: impl IntoIterator<Item = u64>, scanned: u64) -> Self {
        let offsets: RoaringTreemap = lines.into_iter().filter(|&line| line < scanned).collect();
        Self::from_treemap(offsets, scanned)
    }

    /// The lines of `lines`, all below `scanned`.
    fn from_treemap(lines: RoaringTreemap, scanned: u64) -> Self {
        Self::from_parts(
            vec![Arc::new(Part {
                from: 0,
                before: 0,
                offsets: lines,
            })],
            scanned,
        )
    }

    /// Parts in line order, each with the right `before`, all below
    /// `scanned`.
    pub(super) fn from_parts(parts: Vec<Arc<Part>>, scanned: u64) -> Self {
        let len = parts
            .last()
            .map_or(0, |part| part.before + part.offsets.len());
        Self {
            parts: parts.into(),
            len,
            scanned,
        }
    }

    pub(super) fn parts(&self) -> &[Arc<Part>] {
        &self.parts
    }

    /// The lines below `lines`, covering no more than them.
    pub fn first(&self, lines: u64) -> Self {
        if lines >= self.scanned {
            return self.clone();
        }
        let keep = self.parts.partition_point(|part| part.from < lines);
        let mut parts = self.parts[..keep].to_vec();
        // Most of the time the part ends before `lines`, and is not copied.
        if let Some(last) = parts.last_mut()
            && last
                .offsets
                .max()
                .is_some_and(|max| max >= lines - last.from)
        {
            let mut offsets = last.offsets.clone();
            offsets.remove_range(lines - last.from..);
            *last = Arc::new(Part {
                from: last.from,
                before: last.before,
                offsets,
            });
        }
        Self::from_parts(parts, lines)
    }

    pub fn scanned(&self) -> u64 {
        self.scanned
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The part that holds `line` if any does.
    fn part_of(&self, line: u64) -> Option<&Part> {
        let after = self.parts.partition_point(|part| part.from <= line);
        after.checked_sub(1).map(|index| &*self.parts[index])
    }

    pub fn contains(&self, line: u64) -> bool {
        line < self.scanned
            && self
                .part_of(line)
                .is_some_and(|part| part.offsets.contains(line - part.from))
    }

    /// The n-th line, counted from 0, in rising order.
    pub fn nth(&self, n: u64) -> Option<u64> {
        if n >= self.len {
            return None;
        }
        let after = self.parts.partition_point(|part| part.before <= n);
        let part = &self.parts[after.checked_sub(1)?];
        part.offsets
            .select(n - part.before)
            .map(|offset| part.from + offset)
    }

    /// How many lines are below `line`.
    pub fn rank(&self, line: u64) -> u64 {
        let after = self.parts.partition_point(|part| part.from < line);
        match after.checked_sub(1) {
            None => 0,
            Some(index) => {
                let part = &self.parts[index];
                part.before + part.offsets.rank(line - part.from - 1)
            }
        }
    }

    fn lines(&self) -> impl Iterator<Item = u64> + '_ {
        self.parts.iter().flat_map(|part| part.lines())
    }

    /// The lines in `range`, from either end. Looks only at the parts that
    /// hold lines in it.
    pub(crate) fn lines_in(&self, range: Range<u64>) -> impl DoubleEndedIterator<Item = u64> + '_ {
        let first = self
            .parts
            .partition_point(|part| part.from <= range.start)
            .saturating_sub(1);
        let after = self.parts.partition_point(|part| part.from < range.end);
        self.parts[first.min(after)..after]
            .iter()
            .flat_map(move |part| {
                let mut offsets = part.offsets.iter();
                offsets.advance_to(range.start.saturating_sub(part.from));
                // The part starts before the end of the range.
                offsets.advance_back_to(range.end - part.from - 1);
                offsets.map(|offset| part.from + offset)
            })
    }

    /// The lines in `range`, as offsets from its start. Looks only at the
    /// parts that hold lines in it, and only at those lines.
    fn offsets_in(&self, range: Range<u64>) -> RoaringTreemap {
        let mut offsets = RoaringTreemap::new();
        let first = self
            .parts
            .partition_point(|part| part.from <= range.start)
            .saturating_sub(1);
        for part in &self.parts[first..] {
            if part.from >= range.end {
                break;
            }
            let mut lines = part.offsets.iter();
            lines.advance_to(range.start.saturating_sub(part.from));
            let end = range.end - part.from;
            // `extend`, not `append`: appending to a bitmap container looks
            // for its largest value each time, through all of it.
            offsets.extend(
                lines
                    .take_while(|&offset| offset < end)
                    .map(|offset| part.from + offset - range.start),
            );
        }
        offsets
    }

    /// The same lines in few parts, which `combine` reads fastest: in one if
    /// all were just found. `kept` parts are from an earlier result, and are
    /// copied only if they are not much larger than what came after them.
    pub(super) fn compacted_after(&self, kept: usize) -> Self {
        let mut parts = self.parts.to_vec();
        join_last(&mut parts, kept, u64::MAX);
        Self::from_parts(parts, self.scanned)
    }

    /// The lines as one map.
    fn to_treemap(&self) -> RoaringTreemap {
        match &*self.parts {
            [part] if part.from == 0 => part.offsets.clone(),
            parts => {
                // A first part from line 0 is taken as it is, which is most
                // of the lines when a scan goes on after an earlier result.
                let (mut lines, rest) = match parts {
                    [first, rest @ ..] if first.from == 0 => (first.offsets.clone(), rest),
                    _ => (RoaringTreemap::new(), parts),
                };
                // Not `append`, which is slow on bitmap containers.
                for part in rest {
                    lines.extend(part.lines());
                }
                lines
            }
        }
    }
}

/// Joins the parts from `kept` on, and with them those before that are not
/// much larger, as long as the joined part has at most `limit` lines.
fn join_last(parts: &mut Vec<Arc<Part>>, kept: usize, limit: u64) {
    let len = |parts: &[Arc<Part>]| parts.iter().map(|part| part.offsets.len()).sum::<u64>();
    let mut first = kept.min(parts.len());
    let mut size = len(&parts[first..]);
    while let Some(before) = first.checked_sub(1)
        && size.saturating_mul(PART_RATIO) >= parts[before].offsets.len()
        && size + parts[before].offsets.len() <= limit
    {
        size += parts[before].offsets.len();
        first = before;
    }
    if parts.len() - first < 2 {
        return;
    }
    let rest = parts.split_off(first + 1);
    let head = &parts[first];
    let mut offsets = head.offsets.clone();
    // Not `append`, which is slow on bitmap containers.
    for part in &rest {
        offsets.extend(part.lines().map(|line| line - head.from));
    }
    parts[first] = Arc::new(Part {
        from: head.from,
        before: head.before,
        offsets,
    });
}

impl PartialEq for Matches {
    fn eq(&self, other: &Self) -> bool {
        self.scanned == other.scanned && self.len == other.len && self.lines().eq(other.lines())
    }
}

impl Eq for Matches {}

impl fmt::Debug for Matches {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Matches")
            .field("len", &self.len)
            .field("scanned", &self.scanned)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Include,
    Exclude,
}

/// The lines in at least one `Include`, or all lines if there is none,
/// without those in any `Exclude`. It covers the lines that every set
/// covers, and no more than `lines`, the line count of the log.
pub fn combine(sets: &[(Role, &Matches)], lines: u64) -> Matches {
    let scanned = sets
        .iter()
        .map(|(_, set)| set.scanned())
        .fold(lines, u64::min);
    let mut includes = sets.iter().filter(|(role, _)| *role == Role::Include);
    let mut result = match includes.next() {
        None => {
            let mut all = RoaringTreemap::new();
            all.insert_range(0..scanned);
            all
        }
        Some((_, first)) => {
            let mut result = first.to_treemap();
            for (_, set) in includes {
                result |= set.to_treemap();
            }
            result.remove_range(scanned..);
            result
        }
    };
    for (_, set) in sets.iter().filter(|(role, _)| *role == Role::Exclude) {
        for part in set.parts() {
            if part.from == 0 {
                result -= &part.offsets;
            } else {
                let shifted: RoaringTreemap = part.lines().collect();
                result -= shifted;
            }
        }
    }
    Matches::from_treemap(result, scanned)
}

/// Like [`combine`], but takes the lines below `earlier.scanned()` from
/// `earlier`, an earlier result of `combine` or `combine_after` for the same
/// sets. It looks only at the lines after them, so that sets that grow are
/// combined in a time that grows with what was found since. For a log that
/// is followed, cut `earlier` to its complete lines first.
pub fn combine_after(sets: &[(Role, &Matches)], lines: u64, earlier: &Matches) -> Matches {
    let scanned = sets
        .iter()
        .map(|(_, set)| set.scanned())
        .fold(lines, u64::min);
    let from = earlier.scanned();
    if scanned <= from {
        return earlier.first(scanned);
    }
    let range = from..scanned;
    let mut includes = sets.iter().filter(|(role, _)| *role == Role::Include);
    let mut offsets = match includes.next() {
        None => {
            let mut all = RoaringTreemap::new();
            all.insert_range(0..scanned - from);
            all
        }
        Some((_, first)) => {
            let mut offsets = first.offsets_in(range.clone());
            for (_, set) in includes {
                offsets |= set.offsets_in(range.clone());
            }
            offsets
        }
    };
    for (_, set) in sets.iter().filter(|(role, _)| *role == Role::Exclude) {
        offsets -= set.offsets_in(range.clone());
    }
    let mut parts = earlier.parts().to_vec();
    if !offsets.is_empty() {
        parts.push(Arc::new(Part {
            from,
            before: earlier.len(),
            offsets,
        }));
        let kept = parts.len() - 1;
        join_last(&mut parts, kept, JOINED_LIMIT);
    }
    Matches::from_parts(parts, scanned)
}
