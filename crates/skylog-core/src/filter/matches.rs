//! Sets of lines, compressed, that never change once made.
//!
//! A set is a list of parts in line order, each the lines of a stretch of
//! the log. A scan adds parts at the end, so that a snapshot shares every part
//! with the ones before. It keeps lines as offsets from where the part starts,
//! and combining makes parts that hold the lines as they are.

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
    /// What the offsets count from: `from`, or 0 if they are the lines.
    pub base: u64,
    /// Lines in the parts before.
    pub before: u64,
    /// Offsets from `base`.
    pub offsets: RoaringTreemap,
}

impl Part {
    fn lines(&self) -> impl Iterator<Item = u64> + '_ {
        self.offsets.iter().map(|offset| self.base + offset)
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
                base: 0,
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
                .is_some_and(|max| max >= lines - last.base)
        {
            let mut offsets = last.offsets.clone();
            offsets.remove_range(lines - last.base..);
            *last = Arc::new(Part {
                from: last.from,
                base: last.base,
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
                .is_some_and(|part| part.offsets.contains(line - part.base))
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
            .map(|offset| part.base + offset)
    }

    /// How many lines are below `line`.
    pub fn rank(&self, line: u64) -> u64 {
        let after = self.parts.partition_point(|part| part.from < line);
        match after.checked_sub(1) {
            None => 0,
            Some(index) => {
                let part = &self.parts[index];
                part.before + part.offsets.rank(line - part.base - 1)
            }
        }
    }

    /// The first line at or after `line`.
    pub(crate) fn first_from(&self, line: u64) -> Option<u64> {
        let first = self
            .parts
            .partition_point(|part| part.from <= line)
            .saturating_sub(1);
        self.parts[first..].iter().find_map(|part| {
            let offset = first_from(&part.offsets, line.saturating_sub(part.base))?;
            Some(part.base + offset)
        })
    }

    /// The last line at or before `line`.
    pub(crate) fn last_to(&self, line: u64) -> Option<u64> {
        let after = self.parts.partition_point(|part| part.from <= line);
        self.parts[..after].iter().rev().find_map(|part| {
            let offset = last_to(&part.offsets, line - part.base)?;
            Some(part.base + offset)
        })
    }

    /// How many lines are in `range`. Looks only at the parts that hold lines
    /// in it.
    pub(crate) fn count_in(&self, range: Range<u64>) -> u64 {
        let first = self
            .parts
            .partition_point(|part| part.from <= range.start)
            .saturating_sub(1);
        self.parts[first..]
            .iter()
            .take_while(|part| part.from < range.end)
            .map(|part| {
                let start = range.start.saturating_sub(part.base);
                part.offsets.range_cardinality(start..range.end - part.base)
            })
            .sum()
    }

    /// Whether it shares its lines with `other`, as a snapshot does with one
    /// before if nothing was found since. Looks at no line, so two sets that
    /// were made apart are never the same.
    pub fn is_same(&self, other: &Self) -> bool {
        let same = |(part, other): (&Arc<Part>, &Arc<Part>)| Arc::ptr_eq(part, other);
        self.parts.len() == other.parts.len() && self.parts.iter().zip(&*other.parts).all(same)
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
        let Range { start, end } = range;
        let after = self.parts.partition_point(|part| part.from < end);
        self.parts[first.min(after)..after]
            .iter()
            // Without a line before the end, `advance_to` below would undo
            // `advance_back_to`, and lines after the range would come.
            .filter(move |part| {
                let first = part.offsets.min();
                first.is_some_and(|first| part.base + first < end)
            })
            .flat_map(move |part| {
                let mut offsets = part.offsets.iter();
                // The end first. The other way round, `roaring` 0.11.5 loses
                // the lines after a multiple of 2^32, or gives some from
                // before the range. The part starts before the end.
                offsets.advance_back_to(end - part.base - 1);
                offsets.advance_to(start.saturating_sub(part.base));
                offsets.map(|offset| part.base + offset)
            })
    }

    /// The lines in `range` as one map. Looks only at the parts that hold
    /// lines in it, and only at those lines.
    fn treemap_in(&self, range: Range<u64>) -> RoaringTreemap {
        let mut found = RoaringTreemap::new();
        let first = self
            .parts
            .partition_point(|part| part.from <= range.start)
            .saturating_sub(1);
        for part in &self.parts[first..] {
            if part.from >= range.end {
                break;
            }
            let mut lines = part.offsets.iter();
            lines.advance_to(range.start.saturating_sub(part.base));
            let end = range.end - part.base;
            // `extend`, not `append`: appending to a bitmap container looks
            // for its largest value each time, through all of it.
            found.extend(
                lines
                    .take_while(|&offset| offset < end)
                    .map(|offset| part.base + offset),
            );
        }
        found
    }

    /// Those of `lines` that it holds too. Does not go through the lines one
    /// by one if it is a result of `combine` or `combine_after`.
    pub(crate) fn intersection(&self, lines: &RoaringTreemap) -> RoaringTreemap {
        let mut found = RoaringTreemap::new();
        let (Some(first), Some(last)) = (lines.min(), lines.max()) else {
            return found;
        };
        let start = self
            .parts
            .partition_point(|part| part.from <= first)
            .saturating_sub(1);
        let after = self.parts.partition_point(|part| part.from <= last);
        for part in &self.parts[start.min(after)..after] {
            if part.base == 0 {
                // `&` on two references copies the larger one first.
                let (small, large) = if part.offsets.len() < lines.len() {
                    (&part.offsets, lines)
                } else {
                    (lines, &part.offsets)
                };
                found |= small.clone() & large;
            } else {
                found.extend(part.lines().filter(|&line| lines.contains(line)));
            }
        }
        found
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
            [part] if part.base == 0 => part.offsets.clone(),
            parts => {
                // A first part that holds lines is taken as it is, which is most
                // of the lines when a scan goes on after an earlier result.
                let (mut lines, rest) = match parts {
                    [first, rest @ ..] if first.base == 0 => (first.offsets.clone(), rest),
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

/// The first of `lines` at or after `line`.
pub(crate) fn first_from(lines: &RoaringTreemap, line: u64) -> Option<u64> {
    let mut lines = lines.iter();
    lines.advance_to(line);
    lines.next()
}

/// The last of `lines` at or before `line`.
pub(crate) fn last_to(lines: &RoaringTreemap, line: u64) -> Option<u64> {
    let mut lines = lines.iter();
    lines.advance_back_to(line);
    lines.next_back()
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
        offsets.extend(part.lines().map(|line| line - head.base));
    }
    parts[first] = Arc::new(Part {
        from: head.from,
        base: head.base,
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
            if part.base == 0 {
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
    let mut found = match includes.next() {
        None => {
            let mut all = RoaringTreemap::new();
            all.insert_range(range.clone());
            all
        }
        Some((_, first)) => {
            let mut found = first.treemap_in(range.clone());
            for (_, set) in includes {
                found |= set.treemap_in(range.clone());
            }
            found
        }
    };
    for (_, set) in sets.iter().filter(|(role, _)| *role == Role::Exclude) {
        found -= set.treemap_in(range.clone());
    }
    let mut parts = earlier.parts().to_vec();
    if !found.is_empty() {
        parts.push(Arc::new(Part {
            from,
            base: 0,
            before: earlier.len(),
            offsets: found,
        }));
        let kept = parts.len() - 1;
        join_last(&mut parts, kept, JOINED_LIMIT);
    }
    Matches::from_parts(parts, scanned)
}
