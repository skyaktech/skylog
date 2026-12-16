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
        let after = self
            .checkpoints
            .partition_point(|point| point.column <= column);
        self.checkpoints[after.max(1) - 1]
    }

    fn bytes(&self) -> usize {
        size_of::<Self>() + self.checkpoints.len() * size_of::<Checkpoint>()
    }
}

/// The maps of the long lines read last, by the offset where each line
/// starts. The least recently used goes first.
#[derive(Debug, Default)]
pub(super) struct LineMaps {
    maps: Mutex<Maps>,
}

#[derive(Debug, Default)]
struct Maps {
    /// Line start to the map and when it was last used.
    by_start: HashMap<u64, (Arc<LineMap>, u64)>,
    /// When each map was last used, to its line start.
    by_use: BTreeMap<u64, u64>,
    bytes: usize,
    clock: u64,
}

impl LineMaps {
    pub fn get(&self, start: u64) -> Option<Arc<LineMap>> {
        let mut guard = self.lock();
        let maps = &mut *guard;
        maps.clock += 1;
        let (map, used) = maps.by_start.get_mut(&start)?;
        maps.by_use.remove(used);
        *used = maps.clock;
        maps.by_use.insert(maps.clock, start);
        Some(Arc::clone(map))
    }

    pub fn insert(&self, start: u64, map: Arc<LineMap>) {
        let mut guard = self.lock();
        let maps = &mut *guard;
        maps.clock += 1;
        let now = maps.clock;
        maps.bytes += map.bytes();
        if let Some((old, used)) = maps.by_start.insert(start, (map, now)) {
            maps.bytes -= old.bytes();
            maps.by_use.remove(&used);
        }
        maps.by_use.insert(now, start);
        while maps.bytes > MAPS_BYTES && maps.by_start.len() > 1 {
            let Some((_, oldest)) = maps.by_use.pop_first() else {
                break;
            };
            if let Some((old, _)) = maps.by_start.remove(&oldest) {
                maps.bytes -= old.bytes();
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, Maps> {
        self.maps.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
