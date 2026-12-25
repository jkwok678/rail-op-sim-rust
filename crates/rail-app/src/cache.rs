//! A byte-budgeted cache that drops what was used longest ago.

use std::collections::BTreeMap;

struct Entry<V> {
    value: V,
    bytes: usize,
    used: u64,
}

pub struct Cache<K, V> {
    entries: BTreeMap<K, Entry<V>>,
    budget: usize,
    bytes: usize,
    frame: u64,
}

impl<K: Ord + Clone, V: Clone> Cache<K, V> {
    pub fn new(budget: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            budget,
            bytes: 0,
            frame: 0,
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn begin_frame(&mut self) {
        self.frame += 1;
    }

    pub fn get(&mut self, key: &K) -> Option<V> {
        let entry = self.entries.get_mut(key)?;
        entry.used = self.frame;
        Some(entry.value.clone())
    }

    pub fn insert(&mut self, key: K, value: V, bytes: usize) {
        let entry = Entry {
            value,
            bytes,
            used: self.frame,
        };
        self.bytes += bytes;
        if let Some(old) = self.entries.insert(key, entry) {
            self.bytes -= old.bytes;
        }
    }

    /// Returns what was dropped to get back within the budget. What the current
    /// frame used is kept, even if that alone is over it.
    pub fn trim(&mut self) -> Vec<V> {
        let mut dropped = Vec::new();
        if self.bytes <= self.budget {
            return dropped;
        }
        let mut idle: Vec<(u64, K)> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.used < self.frame)
            .map(|(key, entry)| (entry.used, key.clone()))
            .collect();
        idle.sort_by_key(|a| a.0);
        for (_, key) in idle {
            if self.bytes <= self.budget {
                break;
            }
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes -= entry.bytes;
                dropped.push(entry.value);
            }
        }
        dropped
    }

    pub fn clear(&mut self) -> Vec<V> {
        self.bytes = 0;
        std::mem::take(&mut self.entries)
            .into_values()
            .map(|entry| entry.value)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_oldest_until_within_budget() {
        let mut cache = Cache::new(10);
        for key in 0..3 {
            cache.begin_frame();
            cache.insert(key, key, 4);
        }
        cache.begin_frame();
        assert_eq!(cache.get(&0), Some(0));
        assert_eq!(cache.trim(), [1]);
        assert_eq!((cache.len(), cache.bytes()), (2, 8));
    }

    #[test]
    fn keeps_what_this_frame_used_even_over_budget() {
        let mut cache = Cache::new(1);
        cache.begin_frame();
        cache.insert('a', 1, 5);
        cache.insert('b', 2, 5);
        assert!(cache.trim().is_empty());
        cache.begin_frame();
        assert_eq!(cache.trim(), [1, 2]);
        assert_eq!(cache.bytes(), 0);
    }

    #[test]
    fn replacing_an_entry_counts_it_once() {
        let mut cache = Cache::new(100);
        cache.insert(1, 'a', 4);
        cache.insert(1, 'b', 6);
        assert_eq!(cache.bytes(), 6);
        assert_eq!(cache.clear(), ['b']);
        assert!(cache.is_empty());
    }
}
