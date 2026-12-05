#![forbid(unsafe_code)]

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use bytes::Bytes;

pub const DEFAULT_CACHE_BYTES: usize = 16 * 1024 * 1024; // 16 MiB

#[derive(Default)]
struct CacheInner {
    map: HashMap<String, Bytes>,
    order: VecDeque<String>,
    current_bytes: usize,
}

/// Thread-safe, strictly bounded LRU resource cache in pure Rust.
pub struct BoundedResourceCache {
    max_bytes: usize,
    inner: Mutex<CacheInner>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl Default for BoundedResourceCache {
    fn default() -> Self {
        Self::new(DEFAULT_CACHE_BYTES)
    }
}

impl BoundedResourceCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            inner: Mutex::new(CacheInner::default()),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    pub fn get(&self, key: &str) -> Option<Bytes> {
        let mut inner = self.inner.lock().expect("cache lock poisoned");
        if let Some(val) = inner.map.get(key).cloned() {
            if let Some(pos) = inner.order.iter().position(|k| k == key) {
                inner.order.remove(pos);
            }
            inner.order.push_back(key.to_string());
            self.hits.fetch_add(1, Ordering::Relaxed);
            Some(val)
        } else {
            self.misses.fetch_add(1, Ordering::Relaxed);
            None
        }
    }

    pub fn insert(&self, key: String, value: Bytes) {
        let max_single = self.max_bytes / 4;
        if self.max_bytes == 0 || value.len() > max_single {
            return;
        }

        let mut inner = self.inner.lock().expect("cache lock poisoned");
        if let Some(old) = inner.map.remove(&key) {
            inner.current_bytes = inner.current_bytes.saturating_sub(old.len());
            if let Some(pos) = inner.order.iter().position(|k| k == &key) {
                inner.order.remove(pos);
            }
        }

        while inner.current_bytes + value.len() > self.max_bytes {
            let Some(evict_key) = inner.order.pop_front() else {
                break;
            };
            if let Some(evicted) = inner.map.remove(&evict_key) {
                inner.current_bytes = inner.current_bytes.saturating_sub(evicted.len());
            }
        }

        inner.current_bytes += value.len();
        inner.order.push_back(key.clone());
        inner.map.insert(key, value);
    }

    pub fn current_bytes(&self) -> usize {
        self.inner
            .lock()
            .map(|inner| inner.current_bytes)
            .unwrap_or(0)
    }

    pub fn entry_count(&self) -> usize {
        self.inner.lock().map(|inner| inner.map.len()).unwrap_or(0)
    }

    pub fn hits(&self) -> u64 {
        self.hits.load(Ordering::Relaxed)
    }

    pub fn misses(&self) -> u64 {
        self.misses.load(Ordering::Relaxed)
    }

    pub fn clear(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.map.clear();
            inner.order.clear();
            inner.current_bytes = 0;
        }
    }
}
