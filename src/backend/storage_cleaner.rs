// src/backend/storage_cleaner.rs
// Depolama Analizi (Treemap), Birebir Yinelenen Dosya Bulucu (3 aşamalı sıfır yanlış-pozitif),
// ve Güvenli Temizlik / Boyut Açma motoru — tüm ağır G/Ç arka plan iş parçacıklarında koşar.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct StorageNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub bytes: u64,
    pub file_count: usize,
    pub fraction: f32,
}

#[derive(Debug, Clone)]
pub struct LargeFileEntry {
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub modified_secs: u64,
}

#[derive(Debug, Clone, Default)]
pub struct StorageAnalysisResult {
    pub root_path: String,
    pub total_bytes: u64,
    pub total_files: usize,
    pub children: Vec<StorageNode>,
    pub largest_files: Vec<LargeFileEntry>,
    pub cancelled: bool,
}

#[derive(Debug, Clone)]
pub struct DuplicateFileItem {
    pub name: String,
    pub path: String,
    pub modified_secs: u64,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    pub file_size: u64,
    pub files: Vec<DuplicateFileItem>,
}

impl DuplicateGroup {
    pub fn reclaimable_bytes(&self) -> u64 {
        let sel = self.files.iter().filter(|f| f.selected).count() as u64;
        sel * self.file_size
    }

    pub fn max_reclaimable_bytes(&self) -> u64 {
        (self.files.len().saturating_sub(1) as u64) * self.file_size
    }
}

#[derive(Debug, Clone, Default)]
pub struct DuplicateScanResult {
    pub root_path: String,
    pub scanned_files: usize,
    pub groups: Vec<DuplicateGroup>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanupKind {
    Trash,
    Thumbnails,
    UserCacheDir,
    DevBuildArtifact,
    PacmanCache,
}

#[derive(Debug, Clone)]
pub struct CleanupTarget {
    pub id: String,
    pub label: String,
    pub subtitle: String,
    pub path: String,
    pub bytes: u64,
    pub item_count: usize,
    pub kind: CleanupKind,
    pub selected: bool,
    pub needs_root: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CleanupScanResult {
    pub scope_path: String,
    pub targets: Vec<CleanupTarget>,
    pub cancelled: bool,
}

#[derive(Debug, Clone)]
pub enum StorageAsyncResult {
    TreeDone(StorageAnalysisResult),
    DuplicatesDone(DuplicateScanResult),
    DuplicatesTrashed {
        removed_paths: Vec<String>,
        freed_bytes: u64,
        errors: Vec<String>,
    },
    CleanupScanDone(CleanupScanResult),
    CleanupExecDone {
        freed_bytes: u64,
        errors: Vec<String>,
    },
    DisksLoaded(Vec<crate::backend::disk_tools::PhysicalDiskInfo>),
    DiskActionDone {
        title: String,
        success: bool,
        output: String,
    },
    SmartTelemetryLoaded(crate::backend::disk_tools::SmartTelemetry),
    FstabToggled {
        uuid: String,
        enabled: bool,
        success: bool,
        message: String,
    },
    BtrfsSubvolsLoaded {
        device: String,
        mount_point: String,
        subvols: Vec<crate::backend::disk_tools::BtrfsSubvolEntry>,
        error: Option<String>,
    },
    BtrfsActionDone {
        mount_point: String,
        success: bool,
        message: String,
        refreshed: Option<Vec<crate::backend::disk_tools::BtrfsSubvolEntry>>,
    },
    PickedScopePath(String),
    PickedIsoPath(String),
}

/// Seçilen duplicate dosya yollarını güvenle çöp kutusuna taşır ve boyut önbelleğini temizler.
pub fn trash_duplicate_paths(items: &[(String, u64)]) -> (Vec<String>, u64, Vec<String>) {
    let mut removed = Vec::new();
    let mut freed = 0u64;
    let mut errors = Vec::new();

    for (path, size) in items {
        let p = Path::new(path);
        if !p.exists() {
            continue;
        }
        match crate::backend::fs_ops::delete_item(path.clone(), false) {
            Ok(()) => {
                crate::backend::du_cache::invalidate(path);
                if let Some(parent) = p.parent() {
                    crate::backend::du_cache::invalidate(&parent.to_string_lossy());
                }
                removed.push(path.clone());
                freed = freed.saturating_add(*size);
            }
            Err(e) => errors.push(format!("{}: {}", path, e)),
        }
    }

    (removed, freed, errors)
}

#[derive(Debug, Clone)]
pub struct ScanProgress {
    pub files_seen: Arc<AtomicUsize>,
    pub bytes_seen: Arc<AtomicU64>,
    pub cancel: Arc<AtomicBool>,
}

impl ScanProgress {
    pub fn new() -> Self {
        Self {
            files_seen: Arc::new(AtomicUsize::new(0)),
            bytes_seen: Arc::new(AtomicU64::new(0)),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

fn should_skip_virtual_or_mount(path: &Path, root_dev: Option<u64>, same_fs: bool) -> bool {
    let s = path.to_string_lossy();
    if s == "/proc" || s.starts_with("/proc/")
        || s == "/sys" || s.starts_with("/sys/")
        || s == "/dev" || s.starts_with("/dev/")
        || s == "/run" || s.starts_with("/run/")
        || s == "/snap" || s.starts_with("/snap/")
    {
        return true;
    }
    if same_fs {
        if let (Some(rdev), Ok(meta)) = (root_dev, std::fs::symlink_metadata(path)) {
            if meta.dev() != rdev {
                return true;
            }
        }
    }
    false
}

/// Seçili klasör veya disk bağlama noktası için alt öğe boyut dağılımını ve en büyük dosyaları hesaplar.
pub fn analyze_storage_tree(root_path: &str, progress: &ScanProgress) -> StorageAnalysisResult {
    let root = Path::new(root_path);
    let root_dev = std::fs::symlink_metadata(root).ok().map(|m| m.dev());

    let Ok(read_dir) = std::fs::read_dir(root) else {
        return StorageAnalysisResult {
            root_path: root_path.to_string(),
            ..Default::default()
        };
    };

    let mut nodes: Vec<StorageNode> = Vec::new();
    let mut largest: Vec<LargeFileEntry> = Vec::new();
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;

    for entry in read_dir.flatten() {
        if progress.cancel.load(Ordering::Relaxed) {
            return StorageAnalysisResult {
                root_path: root_path.to_string(),
                total_bytes,
                total_files,
                children: nodes,
                largest_files: largest,
                cancelled: true,
            };
        }

        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() && should_skip_virtual_or_mount(&path, root_dev, true) {
            continue;
        }

        let p_str = path.to_string_lossy().to_string();
        if meta.is_file() {
            let sz = meta.len();
            total_bytes = total_bytes.saturating_add(sz);
            total_files += 1;
            progress.files_seen.fetch_add(1, Ordering::Relaxed);
            progress.bytes_seen.fetch_add(sz, Ordering::Relaxed);
            let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            push_top_large_file(&mut largest, LargeFileEntry {
                name: name.clone(),
                path: p_str.clone(),
                bytes: sz,
                modified_secs: mtime,
            });
            nodes.push(StorageNode {
                name,
                path: p_str,
                is_dir: false,
                bytes: sz,
                file_count: 1,
                fraction: 0.0,
            });
        } else if meta.is_dir() {
            let mut dir_bytes = 0u64;
            let mut dir_files = 0usize;
            for sub in WalkDir::new(&path)
                .follow_links(false)
                .same_file_system(true)
                .into_iter()
                .filter_entry(|e| !should_skip_virtual_or_mount(e.path(), root_dev, true))
                .flatten()
            {
                if progress.cancel.load(Ordering::Relaxed) {
                    break;
                }
                if sub.file_type().is_file() {
                    if let Ok(sm) = sub.metadata() {
                        let sz = sm.len();
                        dir_bytes = dir_bytes.saturating_add(sz);
                        dir_files += 1;
                        total_bytes = total_bytes.saturating_add(sz);
                        total_files += 1;
                        progress.files_seen.fetch_add(1, Ordering::Relaxed);
                        progress.bytes_seen.fetch_add(sz, Ordering::Relaxed);
                        let mtime = sm.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
                        push_top_large_file(&mut largest, LargeFileEntry {
                            name: sub.file_name().to_string_lossy().to_string(),
                            path: sub.path().to_string_lossy().to_string(),
                            bytes: sz,
                            modified_secs: mtime,
                        });
                    }
                }
            }
            nodes.push(StorageNode {
                name,
                path: p_str,
                is_dir: true,
                bytes: dir_bytes,
                file_count: dir_files,
                fraction: 0.0,
            });
        }
    }

    nodes.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    if total_bytes > 0 {
        for n in &mut nodes {
            n.fraction = (n.bytes as f64 / total_bytes as f64) as f32;
        }
    }
    largest.sort_by(|a, b| b.bytes.cmp(&a.bytes));

    StorageAnalysisResult {
        root_path: root_path.to_string(),
        total_bytes,
        total_files,
        children: nodes,
        largest_files: largest,
        cancelled: progress.cancel.load(Ordering::Relaxed),
    }
}

fn push_top_large_file(top: &mut Vec<LargeFileEntry>, item: LargeFileEntry) {
    const LIMIT: usize = 25;
    if top.len() < LIMIT {
        top.push(item);
        if top.len() == LIMIT {
            top.sort_by(|a, b| b.bytes.cmp(&a.bytes));
        }
    } else if let Some(last) = top.last() {
        if item.bytes > last.bytes {
            top.pop();
            top.push(item);
            top.sort_by(|a, b| b.bytes.cmp(&a.bytes));
        }
    }
}

/// 1. aşama -> 2. aşama (baş + orta + son örnek hash) -> 3. aşama (tam akış bayt karşılaştırma):
/// Büyük benzersiz dosyaları okumadan sıfır yanlış-pozitif ile yinelenen dosyaları bulur.
pub fn find_duplicates(root_path: &str, min_size_bytes: u64, progress: &ScanProgress) -> DuplicateScanResult {
    let root = Path::new(root_path);
    let root_dev = std::fs::symlink_metadata(root).ok().map(|m| m.dev());
    let floor = min_size_bytes.max(1);

    let mut by_size: HashMap<u64, Vec<(PathBuf, u64)>> = HashMap::new();
    let mut scanned = 0usize;

    for entry in WalkDir::new(root)
        .follow_links(false)
        .same_file_system(true)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(name.as_ref(), ".git" | "node_modules")
                && !should_skip_virtual_or_mount(e.path(), root_dev, true)
        })
        .flatten()
    {
        if progress.cancel.load(Ordering::Relaxed) {
            return DuplicateScanResult {
                root_path: root_path.to_string(),
                scanned_files: scanned,
                groups: Vec::new(),
                cancelled: true,
            };
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let sz = meta.len();
        scanned += 1;
        progress.files_seen.fetch_add(1, Ordering::Relaxed);
        if sz < floor {
            continue;
        }
        let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        by_size.entry(sz).or_default().push((entry.path().to_path_buf(), mtime));
    }

    let mut groups: Vec<DuplicateGroup> = Vec::new();

    for (sz, candidates) in by_size {
        if candidates.len() < 2 {
            continue;
        }
        if progress.cancel.load(Ordering::Relaxed) {
            break;
        }
        // Aşama 2: Baş + orta + son dilim FNV-1a parmak izi
        let mut by_sample: HashMap<u64, Vec<(PathBuf, u64)>> = HashMap::new();
        for (p, mtime) in candidates {
            if let Some(fp) = sample_fingerprint(&p, sz) {
                by_sample.entry(fp).or_default().push((p, mtime));
            }
        }
        // Aşama 3: Tam akış bayt eşitliği kümeleri (kesin sıfır çakışma)
        for (_, bucket) in by_sample {
            if bucket.len() < 2 {
                continue;
            }
            let exact_clusters = partition_exact_equal(&bucket, sz, &progress.cancel);
            for cluster in exact_clusters {
                if cluster.len() < 2 {
                    continue;
                }
                let mut items: Vec<DuplicateFileItem> = cluster
                    .into_iter()
                    .map(|(p, mtime)| {
                        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        DuplicateFileItem {
                            name,
                            path: p.to_string_lossy().to_string(),
                            modified_secs: mtime,
                            selected: false,
                        }
                    })
                    .collect();
                items.sort_by(|a, b| a.modified_secs.cmp(&b.modified_secs).then_with(|| a.path.cmp(&b.path)));
                // Varsayılan akıllı seçim: ilk öğeyi koru, diğer kopyaları silme önerisi olarak işaretle
                for (i, item) in items.iter_mut().enumerate() {
                    item.selected = i > 0;
                }
                groups.push(DuplicateGroup {
                    file_size: sz,
                    files: items,
                });
            }
        }
    }

    groups.sort_by(|a, b| b.max_reclaimable_bytes().cmp(&a.max_reclaimable_bytes()));

    DuplicateScanResult {
        root_path: root_path.to_string(),
        scanned_files: scanned,
        groups,
        cancelled: progress.cancel.load(Ordering::Relaxed),
    }
}

fn fnv1a_step(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn sample_fingerprint(path: &Path, size: u64) -> Option<u64> {
    let mut f = File::open(path).ok()?;
    let mut h = 0xcbf29ce484222325_u64;
    let mut buf = [0u8; 4096];

    let n = f.read(&mut buf).ok()?;
    h = fnv1a_step(h, &buf[..n]);

    if size > 8192 {
        f.seek(SeekFrom::Start(size / 2)).ok()?;
        let n2 = f.read(&mut buf).ok()?;
        h = fnv1a_step(h, &buf[..n2]);

        let tail_off = size.saturating_sub(4096);
        f.seek(SeekFrom::Start(tail_off)).ok()?;
        let n3 = f.read(&mut buf).ok()?;
        h = fnv1a_step(h, &buf[..n3]);
    }
    Some(h)
}

fn files_byte_equal(a: &Path, b: &Path, size: u64, cancel: &AtomicBool) -> bool {
    if a == b {
        return true;
    }
    let (Ok(fa), Ok(fb)) = (File::open(a), File::open(b)) else {
        return false;
    };
    let mut ra = BufReader::with_capacity(65536, fa);
    let mut rb = BufReader::with_capacity(65536, fb);
    let mut ba = vec![0u8; 65536];
    let mut bb = vec![0u8; 65536];
    let mut rem = size;

    while rem > 0 {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let na = match ra.read(&mut ba) {
            Ok(n) => n,
            Err(_) => return false,
        };
        if na == 0 {
            return rem == 0 && rb.read(&mut bb).map(|n| n == 0).unwrap_or(false);
        }
        let mut filled = 0;
        while filled < na {
            match rb.read(&mut bb[filled..na]) {
                Ok(0) => return false,
                Ok(n) => filled += n,
                Err(_) => return false,
            }
        }
        if ba[..na] != bb[..na] {
            return false;
        }
        rem = rem.saturating_sub(na as u64);
    }
    true
}

fn partition_exact_equal(
    bucket: &[(PathBuf, u64)],
    size: u64,
    cancel: &AtomicBool,
) -> Vec<Vec<(PathBuf, u64)>> {
    let mut clusters: Vec<Vec<(PathBuf, u64)>> = Vec::new();
    for item in bucket {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let mut placed = false;
        for cl in &mut clusters {
            if files_byte_equal(&cl[0].0, &item.0, size, cancel) {
                cl.push(item.clone());
                placed = true;
                break;
            }
        }
        if !placed {
            clusters.push(vec![item.clone()]);
        }
    }
    clusters
}

/// Çöp kutusu, küçük resim önbelleği, `~/.cache` alt dizinleri, pacman önbelleği ve
/// seçili yol altındaki yeniden üretilebilir geliştirici derleme (`target/`, `node_modules/`) klasörlerini tarar.
pub fn scan_cleanup_targets(scope_path: &str, progress: &ScanProgress) -> CleanupScanResult {
    let mut targets: Vec<CleanupTarget> = Vec::new();

    // 1. Çöp Kutusu
    let trash_dir = crate::backend::fs_ops::resolve_trash_dir();
    let trash_files = trash_dir.join("files");
    if trash_files.exists() {
        let (bytes, count) = dir_bytes_and_files(&trash_files, progress);
        if bytes > 0 || count > 0 {
            targets.push(CleanupTarget {
                id: "trash".into(),
                label: "Çöp Kutusu (Trash)".into(),
                subtitle: trash_dir.to_string_lossy().to_string(),
                path: trash_dir.to_string_lossy().to_string(),
                bytes,
                item_count: count,
                kind: CleanupKind::Trash,
                selected: true,
                needs_root: false,
            });
        }
    }

    // 2. Sistem & Arch Explorer Thumbnail Önbelleği
    if let Some(cache_root) = dirs::cache_dir() {
        let thumbs = cache_root.join("thumbnails");
        if thumbs.exists() {
            let (bytes, count) = dir_bytes_and_files(&thumbs, progress);
            if bytes > 1024 {
                targets.push(CleanupTarget {
                    id: "thumbnails".into(),
                    label: "Küçük Resim Önbelleği (~/.cache/thumbnails)".into(),
                    subtitle: "Gerektiğinde otomatik yeniden oluşturulur".into(),
                    path: thumbs.to_string_lossy().to_string(),
                    bytes,
                    item_count: count,
                    kind: CleanupKind::Thumbnails,
                    selected: false,
                    needs_root: false,
                });
            }
        }

        // 3. Kullanıcı ~/.cache içindeki en büyük önbellek klasörleri (> 25 MB)
        if let Ok(rd) = std::fs::read_dir(&cache_root) {
            let mut cache_subs: Vec<CleanupTarget> = Vec::new();
            for entry in rd.flatten() {
                if progress.cancel.load(Ordering::Relaxed) {
                    break;
                }
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let fname = entry.file_name().to_string_lossy().to_string();
                if fname == "thumbnails" || fname == "fontconfig" {
                    continue;
                }
                let (bytes, count) = dir_bytes_and_files(&p, progress);
                if bytes >= 25 * 1024 * 1024 {
                    cache_subs.push(CleanupTarget {
                        id: format!("cache_{}", fname),
                        label: format!("Uygulama Önbelleği: {}", fname),
                        subtitle: p.to_string_lossy().to_string(),
                        path: p.to_string_lossy().to_string(),
                        bytes,
                        item_count: count,
                        kind: CleanupKind::UserCacheDir,
                        selected: false,
                        needs_root: false,
                    });
                }
            }
            cache_subs.sort_by(|a, b| b.bytes.cmp(&a.bytes));
            cache_subs.truncate(8);
            targets.extend(cache_subs);
        }
    }

    // 4. Seçili yol altındaki güvenli geliştirici build artıkları (`target/` yanında `Cargo.toml`, `node_modules/` yanında `package.json`)
    let scope = Path::new(scope_path);
    if scope.exists() && scope_path != "/" {
        let root_dev = std::fs::symlink_metadata(scope).ok().map(|m| m.dev());
        let mut dev_seen = HashSet::new();
        for entry in WalkDir::new(scope)
            .max_depth(5)
            .follow_links(false)
            .same_file_system(true)
            .into_iter()
            .filter_entry(|e| !should_skip_virtual_or_mount(e.path(), root_dev, true))
            .flatten()
        {
            if progress.cancel.load(Ordering::Relaxed) {
                break;
            }
            if !entry.file_type().is_dir() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy();
            let p = entry.path();
            let is_rust_target = fname == "target" && p.parent().map_or(false, |par| par.join("Cargo.toml").exists());
            let is_node_mods = fname == "node_modules" && p.parent().map_or(false, |par| par.join("package.json").exists());
            if is_rust_target || is_node_mods {
                let p_str = p.to_string_lossy().to_string();
                if dev_seen.insert(p_str.clone()) {
                    let (bytes, count) = dir_bytes_and_files(p, progress);
                    if bytes >= 20 * 1024 * 1024 {
                        let tag = if is_rust_target { "Rust target/" } else { "node_modules/" };
                        targets.push(CleanupTarget {
                            id: format!("dev_{}", p_str),
                            label: format!("Build Artığı ({}): {}", tag, p.parent().and_then(|x| x.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
                            subtitle: p_str.clone(),
                            path: p_str,
                            bytes,
                            item_count: count,
                            kind: CleanupKind::DevBuildArtifact,
                            selected: false,
                            needs_root: false,
                        });
                    }
                }
            }
        }
    }

    // 5. Arch Linux Pacman önbelleği (salt okunur boyut tahmini, temizlik gerekirse yetki ister)
    let pacman_pkg = Path::new("/var/cache/pacman/pkg");
    if pacman_pkg.exists() {
        let (bytes, count) = dir_bytes_and_files(pacman_pkg, progress);
        if bytes >= 50 * 1024 * 1024 {
            targets.push(CleanupTarget {
                id: "pacman_cache".into(),
                label: "Pacman Paket Önbelleği (/var/cache/pacman/pkg)".into(),
                subtitle: "Yalnızca eski/kaldırılmış sürümleri temizler (Root gerektirir)".into(),
                path: pacman_pkg.to_string_lossy().to_string(),
                bytes,
                item_count: count,
                kind: CleanupKind::PacmanCache,
                selected: false,
                needs_root: true,
            });
        }
    }

    CleanupScanResult {
        scope_path: scope_path.to_string(),
        targets,
        cancelled: progress.cancel.load(Ordering::Relaxed),
    }
}

fn dir_bytes_and_files(dir: &Path, progress: &ScanProgress) -> (u64, usize) {
    let mut bytes = 0u64;
    let mut files = 0usize;
    for entry in WalkDir::new(dir).follow_links(false).into_iter().flatten() {
        if progress.cancel.load(Ordering::Relaxed) {
            break;
        }
        if entry.file_type().is_file() {
            if let Ok(m) = entry.metadata() {
                bytes = bytes.saturating_add(m.len());
                files += 1;
            }
        }
    }
    (bytes, files)
}

/// Seçili temizlik hedeflerini güvenle temizler ve açılan bayt + varsa hata listesini döner.
pub fn execute_cleanup_targets(selected: &[CleanupTarget]) -> (u64, Vec<String>) {
    let mut freed = 0u64;
    let mut errors = Vec::new();

    for t in selected {
        match t.kind {
            CleanupKind::Trash => {
                match crate::backend::fs_ops::empty_trash() {
                    Ok(()) => freed = freed.saturating_add(t.bytes),
                    Err(e) => errors.push(format!("{}: {}", t.label, e)),
                }
            }
            CleanupKind::Thumbnails | CleanupKind::UserCacheDir => {
                let p = Path::new(&t.path);
                if p.exists() {
                    match clear_dir_children(p) {
                        Ok(()) => freed = freed.saturating_add(t.bytes),
                        Err(e) => errors.push(format!("{}: {}", t.label, e)),
                    }
                }
            }
            CleanupKind::DevBuildArtifact => {
                let p = Path::new(&t.path);
                if p.exists() {
                    match std::fs::remove_dir_all(p) {
                        Ok(()) => freed = freed.saturating_add(t.bytes),
                        Err(e) => errors.push(format!("{}: {}", t.label, e)),
                    }
                }
            }
            CleanupKind::PacmanCache => {
                // `paccache -rk1` veya `pacman -Sc --noconfirm`
                let has_paccache = std::process::Command::new("which")
                    .arg("paccache")
                    .output()
                    .map(|o| o.status.success())
                    .unwrap_or(false);
                let res = if has_paccache {
                    crate::backend::fs_ops::run_elevated_3tier("paccache", &["-rk1"])
                } else {
                    crate::backend::fs_ops::run_elevated_3tier("pacman", &["-Sc", "--noconfirm"])
                };
                match res {
                    Ok(()) => freed = freed.saturating_add(t.bytes),
                    Err(e) => errors.push(format!("{}: {}", t.label, e)),
                }
            }
        }
    }

    (freed, errors)
}

fn clear_dir_children(dir: &Path) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            std::fs::remove_dir_all(&p).map_err(|e| e.to_string())?;
        } else {
            std::fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Akıllı duplicate seçimi uygular: mode `"newest"`, `"oldest"`, `"shortest"`
pub fn apply_duplicate_keep_policy(groups: &mut [DuplicateGroup], mode: &str) {
    for g in groups {
        if g.files.is_empty() {
            continue;
        }
        let keep_idx = match mode {
            "newest" => g
                .files
                .iter()
                .enumerate()
                .max_by_key(|(_, f)| (f.modified_secs, std::cmp::Reverse(f.path.len())))
                .map(|(i, _)| i)
                .unwrap_or(0),
            "shortest" => g
                .files
                .iter()
                .enumerate()
                .min_by_key(|(_, f)| (f.path.len(), &f.path))
                .map(|(i, _)| i)
                .unwrap_or(0),
            _ => 0, // oldest (sorted asc)
        };
        for (i, f) in g.files.iter_mut().enumerate() {
            f.selected = i != keep_idx;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_duplicate_finder_zero_false_positives_and_policy() {
        let uniq = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("aex_dup_test_{}", uniq));
        std::fs::create_dir_all(dir.join("sub")).unwrap();

        let same_payload = b"arch-explorer-exact-duplicate-content-1234567890".repeat(40);
        let diff_mid = {
            let mut v = same_payload.clone();
            v[same_payload.len() / 2] ^= 0x55;
            v
        };

        std::fs::write(dir.join("orig.bin"), &same_payload).unwrap();
        std::fs::write(dir.join("sub").join("copy.bin"), &same_payload).unwrap();
        std::fs::write(dir.join("different_same_size.bin"), &diff_mid).unwrap();
        std::fs::write(dir.join("tiny_unique.txt"), b"unique").unwrap();

        let prog = ScanProgress::new();
        let mut res = find_duplicates(&dir.to_string_lossy(), 100, &prog);
        assert_eq!(res.groups.len(), 1, "Yalnızca birebir aynı 2 dosya gruplanmalı!");
        assert_eq!(res.groups[0].files.len(), 2);
        assert_eq!(res.groups[0].max_reclaimable_bytes(), same_payload.len() as u64);

        apply_duplicate_keep_policy(&mut res.groups, "shortest");
        let kept: Vec<&str> = res.groups[0].files.iter().filter(|f| !f.selected).map(|f| f.name.as_str()).collect();
        assert_eq!(kept, vec!["orig.bin"], "En kısa yol (orig.bin) korunmalı!");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_storage_tree_analyzer_counts_subfolders_and_largest_files() {
        let uniq = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("aex_tree_test_{}", uniq));
        std::fs::create_dir_all(dir.join("heavy_sub")).unwrap();
        std::fs::create_dir_all(dir.join("light_sub")).unwrap();
        std::fs::write(dir.join("heavy_sub").join("big.bin"), vec![1u8; 8192]).unwrap();
        std::fs::write(dir.join("light_sub").join("small.txt"), vec![2u8; 256]).unwrap();
        std::fs::write(dir.join("root.log"), vec![3u8; 1024]).unwrap();

        let prog = ScanProgress::new();
        let tree = analyze_storage_tree(&dir.to_string_lossy(), &prog);
        assert_eq!(tree.total_files, 3);
        assert_eq!(tree.total_bytes, 8192 + 256 + 1024);
        assert_eq!(tree.children[0].name, "heavy_sub");
        assert_eq!(tree.largest_files[0].name, "big.bin");
        assert_eq!(tree.largest_files[0].bytes, 8192);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
