//! What reading a long line once tells about it, so that a part of it can be
//! drawn from a place near its columns, not from the start of the line.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::columns::Checkpoint;

/// Lines longer than this get a map. Shorter ones are read whole.
pub(super) const LONG_LINE: u64 = 16 * 1024;
/// Bytes between two checkpoints of a map, at first.
pub(super) const SPACING: u64 = 16 * 1024;
/// Checkpoints of one map, at most. A longer line gets them further apart.
pub(super) const MAX_CHECKPOINTS: usize = 64 * 1024;
/// The most the maps of one log take together, about.
const MAPS_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug)]
pub(super) struct LineMap {
    /// Where the text of the line ends, before `\r\n` or `\n`.
    pub end: u64,
    /// How many columns the line takes.
    pub columns: u64,
    /// In order, and the first is the start of the line at column 0.
    pub checkpoints: Vec<Checkpoint>,
}

impl LineMap {
    /// The last checkpoint at or before `column`.
    pub fn checkpoint_before(&self, column: u64) -> Checkpoint {
        checkpoint_before(&self.checkpoints, column)
    }

    fn bytes(&self) -> usize {
        size_of::<Self>() + self.checkpoints.len() * size_of::<Checkpoint>()
    }
}

/// The last of the `checkpoints` of a line at or before `column`. For column 0
/// it is the start of the line, though there can be later ones at column 0:
/// the characters without a width before them would be lost.
pub(super) fn checkpoint_before(checkpoints: &[Checkpoint], column: u64) -> Checkpoint {
    if column == 0 {
        return checkpoints[0];
    }
    let after = checkpoints.partition_point(|point| point.column <= column);
    checkpoints[after.max(1) - 1]
}

/// Which line a map is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct MapKey {
    /// Where the line starts.
    pub start: u64,
    /// Where the log ends, if that is in the line. It may grow, and then
    /// has another map.
    pub open_end: Option<u64>,
}

/// The maps of the long lines read last. The least recently used goes first.
#[derive(Debug, Default)]
pub(super) struct LineMaps {
    maps: Mutex<Maps>,
}

#[derive(Debug, Default)]
struct Maps {
    /// Line to the map and when it was last used.
    by_line: HashMap<MapKey, (Arc<LineMap>, u64)>,
    /// When each map was last used, to its line.
    by_use: BTreeMap<u64, MapKey>,
    bytes: usize,
    clock: u64,
}

impl LineMaps {
    pub fn get(&self, line: MapKey) -> Option<Arc<LineMap>> {
        let mut guard = self.lock();
        let maps = &mut *guard;
        maps.clock += 1;
        let (map, used) = maps.by_line.get_mut(&line)?;
        maps.by_use.remove(used);
        *used = maps.clock;
        maps.by_use.insert(maps.clock, line);
        Some(Arc::clone(map))
    }

    pub fn insert(&self, line: MapKey, map: Arc<LineMap>) {
        let mut guard = self.lock();
        let maps = &mut *guard;
        maps.clock += 1;
        let now = maps.clock;
        maps.bytes += map.bytes();
        if let Some((old, used)) = maps.by_line.insert(line, (map, now)) {
            maps.bytes -= old.bytes();
            maps.by_use.remove(&used);
        }
        maps.by_use.insert(now, line);
        while maps.bytes > MAPS_BYTES && maps.by_line.len() > 1 {
            let Some((_, oldest)) = maps.by_use.pop_first() else {
                break;
            };
            if let Some((old, _)) = maps.by_line.remove(&oldest) {
                maps.bytes -= old.bytes();
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, Maps> {
        self.maps.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
