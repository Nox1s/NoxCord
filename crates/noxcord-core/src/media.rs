use dashmap::{DashMap, DashSet};
use noxcord_storage::MediaDiskCache;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tracing::warn;

const MAX_RAM_ENTRIES: usize = 128;

/// Asynchronous media loader with in-memory LRU cache, disk cache, and request deduplication.
#[derive(Clone)]
pub struct MediaManager {
    http: reqwest::Client,
    ram_cache: Arc<DashMap<String, Vec<u8>>>,
    ram_order: Arc<Mutex<VecDeque<String>>>,
    in_flight: Arc<DashSet<String>>,
    disk_cache: Option<Arc<MediaDiskCache>>,
}

impl MediaManager {
    pub fn new(http: reqwest::Client, disk_cache: Option<MediaDiskCache>) -> Self {
        Self {
            http,
            ram_cache: Arc::new(DashMap::new()),
            ram_order: Arc::new(Mutex::new(VecDeque::new())),
            in_flight: Arc::new(DashSet::new()),
            disk_cache: disk_cache.map(Arc::new),
        }
    }

    pub fn get_cached(&self, url: &str) -> Option<Vec<u8>> {
        if let Some(bytes) = self.ram_cache.get(url) {
            return Some(bytes.clone());
        }
        if let Some(disk) = &self.disk_cache {
            if let Some(bytes) = disk.get(url) {
                self.insert_ram(url.to_string(), bytes.clone());
                return Some(bytes);
            }
        }
        None
    }

    /// Fetches URL bytes if not already cached or in-flight.
    pub async fn fetch(&self, url: &str) -> Option<Vec<u8>> {
        if let Some(cached) = self.get_cached(url) {
            return Some(cached);
        }

        if !self.in_flight.insert(url.to_string()) {
            return None;
        }

        let result = match self.http.get(url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                Ok(b) => {
                    let vec = b.to_vec();
                    self.insert_ram(url.to_string(), vec.clone());
                    if let Some(disk) = &self.disk_cache {
                        let _ = disk.put(url, &vec);
                    }
                    Some(vec)
                }
                Err(err) => {
                    warn!(url, error = %err, "failed reading media response bytes");
                    None
                }
            },
            Ok(resp) => {
                warn!(url, status = %resp.status(), "media fetch returned non-success status");
                None
            }
            Err(err) => {
                warn!(url, error = %err, "media fetch network error");
                None
            }
        };

        self.in_flight.remove(url);
        result
    }

    fn insert_ram(&self, url: String, bytes: Vec<u8>) {
        self.ram_cache.insert(url.clone(), bytes);
        if let Ok(mut order) = self.ram_order.lock() {
            order.push_back(url);
            while order.len() > MAX_RAM_ENTRIES {
                if let Some(oldest) = order.pop_front() {
                    self.ram_cache.remove(&oldest);
                }
            }
        }
    }
}
