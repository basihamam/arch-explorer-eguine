// src/backend/du_cache.rs
// Klasör boyutu önbelleği — du -sb sonuçlarını saklar
// Stale süreleri: sığ dizinler 15dk, derin 5dk
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuEntry {
    pub size_bytes: u64,
    pub timestamp:  u64,  // unix seconds
}

fn cache_path() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("du_cache.json")
}

use std::sync::{OnceLock, RwLock};

static MEM_CACHE: OnceLock<RwLock<HashMap<String, DuEntry>>> = OnceLock::new();
static DIR_COUNTS: OnceLock<RwLock<HashMap<String, (usize, u64)>>> = OnceLock::new();
static DIR_HAS_SUBDIRS: OnceLock<RwLock<HashMap<String, bool>>> = OnceLock::new();
static PENDING_DIR_COUNTS: OnceLock<RwLock<std::collections::HashSet<String>>> = OnceLock::new();

fn load_cache() -> HashMap<String, DuEntry> {
    let p = cache_path();
    if !p.exists() { return HashMap::new(); }
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_cache(cache: &HashMap<String, DuEntry>) {
    let p = cache_path();
    if let Some(parent) = p.parent() { std::fs::create_dir_all(parent).ok(); }
    if let Ok(json) = serde_json::to_string(cache) {
        std::fs::write(&p, json).ok();
    }
    if let Ok(mut mem) = get_mem_cache().write() {
        *mem = cache.clone();
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn depth(path: &str) -> usize {
    Path::new(path).components().count()
}

fn stale_secs(path: &str) -> u64 {
    if depth(path) <= 3 { 900 } else { 300 }
}

fn get_mount_used_bytes(path: &str) -> Option<u64> {
    let out = std::process::Command::new("df")
        .args(["-B1", "--output=used", path])
        .output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().nth(1)?.trim().parse::<u64>().ok()
}

fn get_mem_cache() -> &'static RwLock<HashMap<String, DuEntry>> {
    MEM_CACHE.get_or_init(|| RwLock::new(load_cache()))
}

fn get_dir_counts() -> &'static RwLock<HashMap<String, (usize, u64)>> {
    DIR_COUNTS.get_or_init(|| RwLock::new(HashMap::new()))
}

fn get_dir_has_subdirs_map() -> &'static RwLock<HashMap<String, bool>> {
    DIR_HAS_SUBDIRS.get_or_init(|| RwLock::new(HashMap::new()))
}

fn get_pending_counts() -> &'static RwLock<std::collections::HashSet<String>> {
    PENDING_DIR_COUNTS.get_or_init(|| RwLock::new(std::collections::HashSet::new()))
}

/// Önbellekten boyut döner — bellekten anında, yoksa None (ASLA UI thread'i dondurmaz!)
pub fn get_cached_size(path: &str) -> Option<u64> {
    let cache_lock = get_mem_cache().read().ok()?;
    let entry = cache_lock.get(path)?;
    let age = now_secs().saturating_sub(entry.timestamp);
    if age < stale_secs(path) {
        Some(entry.size_bytes)
    } else {
        None
    }
}

/// Klasör içindeki öğe sayısını ve dosya boyutunu (count, bytes) önbellekten döner
pub fn get_dir_info(path: &str) -> Option<(usize, u64)> {
    get_dir_counts().read().ok().and_then(|c| c.get(path).copied())
}

/// Klasör içindeki öğe sayısını, sığ dosya boyutunu ve alt klasör olup olmadığını önbellekten döner
pub fn get_dir_info_full(path: &str) -> Option<(usize, u64, bool)> {
    let (cnt, sz) = get_dir_info(path)?;
    let has_sub = get_dir_has_subdirs_map()
        .read()
        .ok()
        .and_then(|m| m.get(path).copied())
        .unwrap_or(false);
    Some((cnt, sz, has_sub))
}

/// Klasör içindeki öğe sayısını önbellekten döner
pub fn get_dir_item_count(path: &str) -> Option<usize> {
    get_dir_info(path).map(|(cnt, _)| cnt)
}

/// Klasör boyutunun alt klasörler nedeniyle henüz sığ kalıp kalmadığını döner
pub fn dir_has_subdirs(path: &str) -> bool {
    get_dir_has_subdirs_map()
        .read()
        .ok()
        .and_then(|m| m.get(path).copied())
        .unwrap_or(false)
}

/// Klasör içindeki doğrudan dosyaların toplam boyutunu önbellekten döner
pub fn get_dir_shallow_size(path: &str) -> Option<u64> {
    get_dir_info(path).map(|(_, sz)| sz)
}

/// Klasör öğe sayısını ve boyutunu arka planda tek seferlik hesaplatır (flood engellemeli)
pub fn request_dir_info(path: &str, ctx: egui::Context) {
    if get_dir_info(path).is_some() {
        return;
    }
    let is_already_pending = {
        if let Ok(mut pending) = get_pending_counts().write() {
            if pending.contains(path) {
                true
            } else {
                pending.insert(path.to_string());
                false
            }
        } else {
            true
        }
    };

    if !is_already_pending {
        let p = path.to_string();
        std::thread::spawn(move || {
            let mut count = 0usize;
            let mut total_size = 0u64;
            let mut has_subdirs = false;

            match std::fs::read_dir(&p) {
                Ok(rd) => {
                    for entry in rd.flatten() {
                        count += 1;
                        if let Ok(m) = entry.metadata() {
                            if m.is_dir() {
                                has_subdirs = true;
                            } else {
                                total_size += m.len();
                            }
                        }
                    }
                }
                Err(_) => {
                    if let Some(pw) = crate::backend::fs_ops::get_root_password_for_path(&p) {
                        count = crate::backend::fs_ops::count_directory_items_with_sudo(&p, &pw).unwrap_or(0);
                        has_subdirs = count > 0;
                    }
                }
            }

            if let Ok(mut map) = get_dir_counts().write() {
                map.insert(p.clone(), (count, total_size));
            }
            if let Ok(mut sub_map) = get_dir_has_subdirs_map().write() {
                sub_map.insert(p.clone(), has_subdirs);
            }
            if let Ok(mut pending) = get_pending_counts().write() {
                pending.remove(&p);
            }
            ctx.request_repaint();
        });
    }
}

pub fn request_dir_item_count(path: &str, ctx: egui::Context) {
    request_dir_info(path, ctx);
}

/// du ve btrfs ile gerçek disk kullanımını hesapla ve cache'e yaz
pub fn compute_and_cache(path: String) -> u64 {
    // 1. Önce btrfs filesystem du dene (CoW, reflink, snapshot katlarını engellemek için)
    let btrfs_size = std::process::Command::new("btrfs")
        .args(["filesystem", "du", "-s", "--raw", "--", &path])
        .output()
        .ok()
        .and_then(|o| {
            if !o.status.success() { return None; }
            let s = String::from_utf8_lossy(&o.stdout);
            let line = s.lines().nth(1)?;
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                let excl = parts[1].parse::<u64>().unwrap_or(0);
                let shared = parts[2].parse::<u64>().unwrap_or(0);
                if excl + shared > 0 {
                    return Some(excl + shared);
                }
                parts[0].parse::<u64>().ok()
            } else {
                None
            }
        });

    let raw_size = if let Some(bsz) = btrfs_size {
        bsz
    } else {
        let out = std::process::Command::new("du")
            .args(["-s", "-B1", "-x", "--", &path])
            .output();

        out.ok()
            .and_then(|o| {
                let s = String::from_utf8_lossy(&o.stdout);
                s.split_whitespace().next()
                    .and_then(|n| n.parse::<u64>().ok())
            })
            .unwrap_or(0)
    };

    // 2. Mantıksal sınır: Bir klasör, bulunduğu diskin toplam kullanılan alanından (df used) daha büyük olamaz!
    let size = if let Some(mount_used) = get_mount_used_bytes(&path) {
        if mount_used > 0 && raw_size > mount_used {
            mount_used
        } else {
            raw_size
        }
    } else {
        raw_size
    };

    let mut cache = load_cache();
    cache.insert(path, DuEntry { size_bytes: size, timestamp: now_secs() });
    save_cache(&cache);
    size
}

/// Önbellekten anında ve gecikmesiz invalidate et (inotify ve dosya aktarımlarında)
pub fn invalidate(path: &str) {
    let p_owned = path.to_string();
    let parent_owned = Path::new(path).parent().map(|p| p.to_string_lossy().to_string());

    if let Ok(mut mem) = get_mem_cache().write() {
        mem.remove(&p_owned);
        if let Some(ref parent) = parent_owned {
            mem.remove(parent);
        }
    }
    if let Ok(mut dc) = get_dir_counts().write() {
        dc.remove(&p_owned);
        if let Some(ref parent) = parent_owned {
            dc.remove(parent);
        }
    }
    if let Ok(mut sub_map) = get_dir_has_subdirs_map().write() {
        sub_map.remove(&p_owned);
        if let Some(ref parent) = parent_owned {
            sub_map.remove(parent);
        }
    }
    if let Ok(mut pending) = get_pending_counts().write() {
        pending.remove(&p_owned);
        if let Some(ref parent) = parent_owned {
            pending.remove(parent);
        }
    }
}

/// Tüm cache'i temizle
pub fn clear_all() {
    if let Ok(mut mem) = get_mem_cache().write() {
        mem.clear();
    }
    if let Ok(mut dc) = get_dir_counts().write() {
        dc.clear();
    }
    if let Ok(mut sub_map) = get_dir_has_subdirs_map().write() {
        sub_map.clear();
    }
    if let Ok(mut pending) = get_pending_counts().write() {
        pending.clear();
    }
    let p = cache_path();
    std::fs::remove_file(p).ok();
}

pub fn cache_entry_count() -> usize {
    load_cache().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_du_cache_and_dir_info_invalidation() {
        let temp_dir = std::env::temp_dir().join(format!("aex_test_du_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let sub_file = temp_dir.join("test.txt");
        std::fs::write(&sub_file, "hello world").unwrap();

        let dir_str = temp_dir.to_string_lossy().to_string();

        // 1. Manually insert info into DIR_COUNTS
        if let Ok(mut dc) = get_dir_counts().write() {
            dc.insert(dir_str.clone(), (1, 11));
        }
        assert_eq!(get_dir_item_count(&dir_str), Some(1));
        assert_eq!(get_dir_shallow_size(&dir_str), Some(11));

        // 2. Invalidate should remove it from memory immediately
        invalidate(&dir_str);
        assert_eq!(get_dir_info(&dir_str), None);

        // Cleanup
        std::fs::remove_dir_all(temp_dir).ok();
    }
}
