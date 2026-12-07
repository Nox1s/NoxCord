use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

/// Simple disk-backed media cache with size limit and LRU eviction based on modification time.
#[derive(Debug, Clone)]
pub struct MediaDiskCache {
    dir: PathBuf,
    max_bytes: u64,
}

impl MediaDiskCache {
    pub fn new(dir: PathBuf, max_bytes: u64) -> std::io::Result<Self> {
        fs::create_dir_all(&dir)?;
        Ok(Self { dir, max_bytes })
    }

    fn key_path(&self, url: &str) -> PathBuf {
        let hash = fnv1a_64(url.as_bytes());
        self.dir.join(format!("{hash:016x}.bin"))
    }

    pub fn get(&self, url: &str) -> Option<Vec<u8>> {
        let path = self.key_path(url);
        fs::read(path).ok()
    }

    pub fn put(&self, url: &str, bytes: &[u8]) -> std::io::Result<()> {
        let path = self.key_path(url);
        fs::write(&path, bytes)?;
        self.evict_if_needed()?;
        Ok(())
    }

    fn evict_if_needed(&self) -> std::io::Result<()> {
        let mut entries: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
        let mut total_size: u64 = 0;

        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let meta = entry.metadata()?;
            if meta.is_file() {
                let len = meta.len();
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                total_size = total_size.saturating_add(len);
                entries.push((entry.path(), len, modified));
            }
        }

        if total_size <= self.max_bytes {
            return Ok(());
        }

        entries.sort_by_key(|(_, _, modified)| *modified);
        for (path, len, _) in entries {
            if total_size <= self.max_bytes {
                break;
            }
            if fs::remove_file(path).is_ok() {
                total_size = total_size.saturating_sub(len);
            }
        }
        Ok(())
    }
}

fn fnv1a_64(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &byte in data {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn disk_cache_stores_and_evicts() {
        let dir = tempdir().expect("tempdir");
        let cache = MediaDiskCache::new(dir.path().to_path_buf(), 10).expect("init cache");

        cache.put("https://cdn/1", b"123456").expect("put 1");
        assert_eq!(cache.get("https://cdn/1").as_deref(), Some(&b"123456"[..]));

        cache.put("https://cdn/2", b"abcdef").expect("put 2");
        // Total would be 12 > 10, so oldest entry should be evicted.
        assert_eq!(cache.get("https://cdn/2").as_deref(), Some(&b"abcdef"[..]));
    }
}
