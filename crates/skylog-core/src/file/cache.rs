//! Blocks read for line lookups, kept so that the lines of one screen do not
//! each read the disk. The least recently used block goes first.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The most the blocks of one log take together, for the default chunk size.
/// One block is kept whatever its size, so larger chunks can take more. For
/// very small chunks only the data is counted, not what keeping each block
/// takes.
const CACHE_BYTES: usize = 64 * 1024 * 1024;

pub(super) type Block = Arc<Vec<u8>>;

#[derive(Debug)]
pub(super) struct BlockCache {
    blocks: Mutex<Blocks>,
    /// How many blocks fit.
    capacity: usize,
}

#[derive(Debug, Default)]
struct Blocks {
    /// Block number to the block and when it was last used.
    by_number: HashMap<u64, (Block, u64)>,
    /// When each block was last used, to its number.
    by_use: BTreeMap<u64, u64>,
    clock: u64,
}

impl BlockCache {
    pub fn new(block_size: usize) -> Self {
        Self {
            blocks: Mutex::default(),
            capacity: (CACHE_BYTES / block_size).max(1),
        }
    }

    /// The block `number`, from the cache or else from `read`. The one in the
    /// cache is not enough if it has fewer than `needed` bytes: the file has
    /// grown since, or was cut for a moment. The lock is not held while
    /// reading, so that other threads can look up meanwhile.
    pub fn get_or_read(
        &self,
        number: u64,
        needed: usize,
        read: impl FnOnce() -> Option<Block>,
    ) -> Option<Block> {
        if let Some(block) = self.lock().get(number)
            && block.len() >= needed
        {
            return Some(block);
        }
        let block = read()?;
        self.lock()
            .insert(number, Arc::clone(&block), self.capacity);
        Some(block)
    }

    fn lock(&self) -> MutexGuard<'_, Blocks> {
        self.blocks.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Blocks {
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn get(&mut self, number: u64) -> Option<Block> {
        let now = self.tick();
        let (block, used) = self.by_number.get_mut(&number)?;
        self.by_use.remove(used);
        *used = now;
        self.by_use.insert(now, number);
        Some(Arc::clone(block))
    }

    fn insert(&mut self, number: u64, block: Block, capacity: usize) {
        let now = self.tick();
        if let Some((_, used)) = self.by_number.insert(number, (block, now)) {
            self.by_use.remove(&used);
        }
        self.by_use.insert(now, number);
        while self.by_number.len() > capacity {
            let Some((_, oldest)) = self.by_use.pop_first() else {
                break;
            };
            self.by_number.remove(&oldest);
        }
    }
}
