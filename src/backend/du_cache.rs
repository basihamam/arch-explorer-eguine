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
    #[serde(default)]
    pub dir_mtime_secs: u64,
    #[serde(default)]
    pub dir_mtime_nanos: u32,
}

fn current_dir_mtime(path: &str) -> (u64, u32) {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| (d.as_secs(), d.subsec_nanos()))
        .unwrap_or((0, 0))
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
static PENDING_REC_SIZES: OnceLock<RwLock<std::collections::HashSet<String>>> = OnceLock::new();
static DU_WORKERS_SEM: OnceLock<(std::sync::Mutex<usize>, std::sync::Condvar)> = OnceLock::new();

fn load_cache() -> HashMap<String, DuEntry> {
    let p = cache_path();
    if !p.exists() { return HashMap::new(); }
    let mut map: HashMap<String, DuEntry> = std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    // Eski btrfs inline-extent hatasından kalmış 0 byte'lık bozuk kayıtları yoksay
    map.retain(|_, v| v.size_bytes > 0);
    map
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

fn get_pending_rec_sizes() -> &'static RwLock<std::collections::HashSet<String>> {
    PENDING_REC_SIZES.get_or_init(|| RwLock::new(std::collections::HashSet::new()))
}

fn get_du_semaphore() -> &'static (std::sync::Mutex<usize>, std::sync::Condvar) {
    DU_WORKERS_SEM.get_or_init(|| (std::sync::Mutex::new(0), std::sync::Condvar::new()))
}

/// Sanal veya kök sistem dizinlerinde ağır özyinelemeli du taramasını önler.
pub fn is_virtual_or_protected_dir(path: &str) -> bool {
    let trimmed = path.trim_end_matches('/');
    trimmed.is_empty()
        || trimmed == "/"
        || trimmed == "/proc"
        || trimmed.starts_with("/proc/")
        || trimmed == "/sys"
        || trimmed.starts_with("/sys/")
        || trimmed == "/dev"
        || trimmed.starts_with("/dev/")
        || trimmed == "/run"
        || trimmed.starts_with("/run/")
        || trimmed == "/snap"
        || trimmed.starts_with("/snap/")
}

/// Özyinelemeli klasör boyutu hesabı hâlen arka planda sürüyorsa true döner.
pub fn is_recursive_size_pending(path: &str) -> bool {
    get_pending_rec_sizes()
        .read()
        .ok()
        .map(|s| s.contains(path))
        .unwrap_or(false)
}

/// Eşzamanlı işçileri sınırlayarak arka planda özyinelemeli klasör boyutunu hesaplar.
pub fn request_recursive_size_bg(path: &str, ctx: egui::Context) {
    if path.is_empty() || is_virtual_or_protected_dir(path) || get_cached_size(path).is_some() {
        return;
    }
    if let Ok(pending) = get_pending_rec_sizes().read() {
        if pending.contains(path) {
            return;
        }
    }
    if let Ok(mut pending) = get_pending_rec_sizes().write() {
        if !pending.insert(path.to_string()) {
            return;
        }
    }
    let path_owned = path.to_string();
    std::thread::spawn(move || {
        struct PendingGuard(String);
        impl Drop for PendingGuard {
            fn drop(&mut self) {
                if let Ok(mut p) = get_pending_rec_sizes().write() {
                    p.remove(&self.0);
                }
            }
        }
        let _guard = PendingGuard(path_owned.clone());

        let (lock, cvar) = get_du_semaphore();
        if let Ok(mut active) = lock.lock() {
            while *active >= 4 {
                active = match cvar.wait(active) {
                    Ok(g) => g,
                    Err(e) => e.into_inner(),
                };
            }
            *active += 1;
        }
        struct SemGuard;
        impl Drop for SemGuard {
            fn drop(&mut self) {
                let (lock, cvar) = get_du_semaphore();
                if let Ok(mut active) = lock.lock() {
                    *active = active.saturating_sub(1);
                    cvar.notify_one();
                }
            }
        }
        let _sem_guard = SemGuard;

        if get_cached_size(&path_owned).is_none() {
            let _ = compute_and_cache(path_owned);
        }
        ctx.request_repaint();
    });
}

/// Tüm görünümler (Izgara, Liste, Önizleme, Durum Çubuğu, İpucu) için
/// klasör öğe sayısını ve boyutunu tek merkezden çözer: `(öğe_sayısı, bayt_boyut, hesaplanıyor)`.
pub fn resolve_dir_display(
    path: &str,
    du_size_override: Option<u64>,
    ctx: &egui::Context,
    allow_bg_rec: bool,
) -> (Option<usize>, Option<u64>, bool) {
    let dir_full = get_dir_info_full(path);
    if dir_full.is_none() {
        request_dir_info(path, ctx.clone());
    }
    let cached_rec = du_size_override.or_else(|| get_cached_size(path));
    if cached_rec.is_some() {
        return (dir_full.map(|d| d.0), cached_rec, false);
    }
    if let Some((cnt, shallow_sz, has_subdirs)) = dir_full {
        if !has_subdirs {
            return (Some(cnt), Some(shallow_sz), false);
        }
        if !is_virtual_or_protected_dir(path) {
            if allow_bg_rec {
                request_recursive_size_bg(path, ctx.clone());
            }
            let pending = allow_bg_rec || is_recursive_size_pending(path);
            return (Some(cnt), None, pending);
        }
        let fallback_sz = if shallow_sz > 0 { Some(shallow_sz) } else { None };
        return (Some(cnt), fallback_sz, false);
    }
    (None, None, false)
}

/// Önbellekten boyut döner — klasör değişmediyse (`dir_mtime` eşleşiyorsa) yeniden taramadan anında verir
pub fn get_cached_size(path: &str) -> Option<u64> {
    let cache_lock = get_mem_cache().read().ok()?;
    let entry = cache_lock.get(path)?;
    if entry.dir_mtime_secs > 0 {
        let (cur_secs, cur_nanos) = current_dir_mtime(path);
        if cur_secs > 0 && cur_secs == entry.dir_mtime_secs && cur_nanos == entry.dir_mtime_nanos {
            return Some(entry.size_bytes);
        }
        return None;
    }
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

    let raw_size = if let Some(bsz) = btrfs_size.filter(|&v| v > 0) {
        bsz
    } else {
        // Btrfs inline-extent küçük dosyalar btrfs filesystem du'da 0 döner; du -sb gerçek boyutu verir
        let out = std::process::Command::new("du")
            .args(["-s", "-b", "-x", "--", &path])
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

    let (dir_mtime_secs, dir_mtime_nanos) = current_dir_mtime(&path);
    let du_entry = DuEntry {
        size_bytes: size,
        timestamp: now_secs(),
        dir_mtime_secs,
        dir_mtime_nanos,
    };

    let mem_snapshot = if let Ok(mut mem) = get_mem_cache().write() {
        mem.insert(path.clone(), du_entry.clone());
        Some(mem.clone())
    } else {
        None
    };
    if let Some(cache) = mem_snapshot {
        let p = cache_path();
        if let Some(parent) = p.parent() { std::fs::create_dir_all(parent).ok(); }
        if let Ok(json) = serde_json::to_string(&cache) {
            std::fs::write(&p, json).ok();
        }
    } else {
        let mut cache = load_cache();
        cache.insert(path, du_entry);
        save_cache(&cache);
    }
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
    if let Ok(mut rec_pending) = get_pending_rec_sizes().write() {
        rec_pending.remove(&p_owned);
        if let Some(ref parent) = parent_owned {
            rec_pending.remove(parent);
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
    if let Ok(mut rec_pending) = get_pending_rec_sizes().write() {
        rec_pending.clear();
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

    #[test]
    fn test_du_cache_mtime_persistence_ignores_old_timestamp_when_unchanged() {
        let temp_dir = std::env::temp_dir().join(format!(
            "aex_test_du_mtime_{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let dir_str = temp_dir.to_string_lossy().to_string();
        let (ms, mn) = current_dir_mtime(&dir_str);

        // Old timestamp (10 hours ago) should STILL hit cache if mtime matches!
        if let Ok(mut mem) = get_mem_cache().write() {
            mem.insert(
                dir_str.clone(),
                DuEntry {
                    size_bytes: 4242,
                    timestamp: now_secs().saturating_sub(36_000),
                    dir_mtime_secs: ms,
                    dir_mtime_nanos: mn,
                },
            );
        }
        assert_eq!(get_cached_size(&dir_str), Some(4242));

        // Modify mtime by adding a file -> cache must invalidate!
        std::thread::sleep(std::time::Duration::from_millis(15));
        std::fs::write(temp_dir.join("new_item.txt"), "abc").unwrap();
        assert_eq!(get_cached_size(&dir_str), None);

        invalidate(&dir_str);
        std::fs::remove_dir_all(temp_dir).ok();
    }
}
