//! Bounded in-memory asset cache with deterministic LRU-style eviction.
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

#[derive(Debug, Clone)]
struct Entry {
    data: Arc<Vec<u8>>,
    generation: u64,
}

/// Bounded byte/entry cache. Oldest inserted entries are evicted first once either
/// limit would be exceeded; reads and writes are O(1) amortized.
pub struct BoundedAssetCache {
    max_entries: usize,
    max_bytes: usize,
    bytes: usize,
    generation: u64,
    entries: HashMap<String, Entry>,
    order: VecDeque<(String, u64)>,
    evictions: u64,
}

impl BoundedAssetCache {
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            max_entries,
            max_bytes,
            bytes: 0,
            generation: 0,
            entries: HashMap::new(),
            order: VecDeque::new(),
            evictions: 0,
        }
    }

    pub fn insert(&mut self, key: impl Into<String>, data: Vec<u8>) -> bool {
        let key = key.into();
        if data.len() > self.max_bytes || self.max_entries == 0 {
            return false;
        }
        if let Some(old) = self.entries.remove(&key) {
            self.bytes -= old.data.len();
        }
        self.generation += 1;
        let generation = self.generation;
        self.bytes += data.len();
        self.entries.insert(
            key.clone(),
            Entry {
                data: Arc::new(data),
                generation,
            },
        );
        self.order.push_back((key, generation));
        self.evict();
        true
    }

    pub fn get(&self, key: &str) -> Option<Arc<Vec<u8>>> {
        self.entries.get(key).map(|e| Arc::clone(&e.data))
    }

    pub fn remove(&mut self, key: &str) -> bool {
        if let Some(entry) = self.entries.remove(key) {
            self.bytes -= entry.data.len();
            true
        } else {
            false
        }
    }

    fn evict(&mut self) {
        while self.entries.len() > self.max_entries || self.bytes > self.max_bytes {
            let Some((key, generation)) = self.order.pop_front() else {
                break;
            };
            let stale = self
                .entries
                .get(&key)
                .map(|entry| entry.generation != generation)
                .unwrap_or(true);
            if stale {
                continue;
            }
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes -= entry.data.len();
                self.evictions += 1;
            }
        }
    }

    /// Drops every cached entry; callers invoke this on source revocation/expiry.
    pub fn purge(&mut self) -> usize {
        let removed = self.entries.len();
        self.entries.clear();
        self.order.clear();
        self.bytes = 0;
        removed
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn evictions(&self) -> u64 {
        self.evictions
    }
}
