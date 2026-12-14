// mounts.rs — Full mount chain + akıllı fallback state + label-based mount points
//   Log: ~/.local/share/arch-explorer/mount_debug.log
//   State: ~/.local/share/arch-explorer/fallback_state.json
//
// Fallback mantığı:
//   - udisks2 VEYA pkexec 3+ kez başarısız olursa → 30 gün atla, direkt sudo şifresi iste
//   - 30 gün sonra sıfırla ve yeniden dene
//   - Her karar diske yazılır, uygulama yeniden başlayınca devam eder

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{OnceLock, RwLock};
use std::time::Duration;
use tokio::time::timeout;
use zbus::proxy;
use zbus::zvariant::Value;
use zbus::Connection;

const ZBUS_TIMEOUT: u64 = 20;

fn windows_sys_uuids_path() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("windows_sys_uuids.txt")
}

static WINDOWS_SYS_UUIDS: OnceLock<RwLock<HashSet<String>>> = OnceLock::new();

fn windows_sys_uuid_set() -> &'static RwLock<HashSet<String>> {
    WINDOWS_SYS_UUIDS.get_or_init(|| {
        let mut set = HashSet::new();
        if let Ok(text) = fs::read_to_string(windows_sys_uuids_path()) {
            for line in text.lines() {
                let u = line.trim();
                if !u.is_empty() {
                    set.insert(u.to_string());
                }
            }
        }
        RwLock::new(set)
    })
}

/// Bağlı bir bölüm kökünün Windows C: sistem sürücüsü (`Windows` + `Users` / `Program Files`) olup olmadığını denetler.
pub fn is_windows_os_mount_dir(mount_point: &str) -> bool {
    let mp = mount_point.trim();
    if mp.is_empty() || mp == "/" || mp == "/home" || mp.starts_with("/boot") || mp.starts_with("/var") {
        return false;
    }
    let root = Path::new(mp);
    root.join("Windows").is_dir()
        && (root.join("Users").is_dir()
            || root.join("Program Files").is_dir()
            || root.join("Program Files (x86)").is_dir())
}

pub fn remember_windows_os_uuid(uuid: &str) {
    let u = uuid.trim();
    if u.is_empty() {
        return;
    }
    let lock = windows_sys_uuid_set();
    let already = lock.read().map(|g| g.contains(u)).unwrap_or(false);
    if already {
        return;
    }
    if let Ok(mut w) = lock.write() {
        if w.insert(u.to_string()) {
            let p = windows_sys_uuids_path();
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let content = w.iter().cloned().collect::<Vec<_>>().join("\n");
            let _ = fs::write(p, content);
        }
    }
}

pub fn is_known_windows_os_uuid(uuid: &str) -> bool {
    let u = uuid.trim();
    if u.is_empty() {
        return false;
    }
    windows_sys_uuid_set().read().map(|g| g.contains(u)).unwrap_or(false)
}

// ---- Log ----

fn log_path() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("mount_debug.log")
}

fn mlog(step: &str, msg: &str) {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("[{}] [{}] {}\n", now, step, msg);
    eprint!("{}", line);
    let path = log_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = f.write_all(line.as_bytes());
    }
}

// ---- Akıllı Fallback State ----
// udisks2 ve pkexec kaç kez başarısız oldu, ne zamana kadar atlayacağız

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct MethodAttempts {
    pub failures: u32,
    /// Unix timestamp — bu zamana kadar bu metodu atla
    pub skip_until: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct FallbackState {
    pub udisks2: MethodAttempts,
    pub pkexec:  MethodAttempts,
}

fn fallback_state_path() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("fallback_state.json")
}

fn load_fallback_state() -> FallbackState {
    let path = fallback_state_path();
    if !path.exists() { return FallbackState::default(); }
    let data = fs::read_to_string(&path).unwrap_or_default();
    serde_json::from_str(&data).unwrap_or_default()
}

fn save_fallback_state(state: &FallbackState) {
    let path = fallback_state_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ok();
    }
    if let Ok(data) = serde_json::to_string_pretty(state) {
        fs::write(&path, data).ok();
    }
}

fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Bu metod şu an atlanmalı mı?
pub fn reset_mount_fallback_state() {
    let path = fallback_state_path();
    let _ = fs::remove_file(path);
}

pub fn storage_polkit_installed() -> bool {
    Path::new("/etc/polkit-1/rules.d/49-arch-explorer-udisks2.rules").exists()
}

pub fn setup_storage_script_path() -> &'static str {
    "/home/aiuser/arch-explorer(euguine)/scripts/setup_storage_and_filemanager.sh"
}

fn should_skip(attempts: &MethodAttempts) -> bool {
    if attempts.failures < 3 { return false; }
    if let Some(until) = attempts.skip_until {
        return now_unix() < until;
    }
    false
}

/// 30 günlük süre dolmuşsa sıfırla
fn reset_if_expired(attempts: &mut MethodAttempts, name: &str) {
    if attempts.failures < 3 { return; }
    if let Some(until) = attempts.skip_until {
        if now_unix() >= until {
            mlog("FALLBACK", &format!("{}: 30 günlük bekleme doldu — sıfırlanıyor, yeniden denenecek", name));
            *attempts = MethodAttempts::default();
        }
    }
}

/// Başarısız → sayacı artır, 3'e ulaşınca 30 gün atla
fn record_failure(attempts: &mut MethodAttempts, name: &str) {
    attempts.failures += 1;
    mlog("FALLBACK", &format!("{}: başarısız sayısı = {}", name, attempts.failures));
    if attempts.failures >= 3 {
        let until = now_unix() + 30 * 24 * 3600;
        attempts.skip_until = Some(until);
        let until_dt = chrono::DateTime::from_timestamp(until, 0)
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_else(|| "30 gün sonra".to_string());
        mlog("FALLBACK", &format!(
            "{}: 3+ başarısız — {} tarihine kadar atlıyoruz, direkt sudo şifresi isteyeceğiz",
            name, until_dt
        ));
    }
}

// ---- Mount Point Adlandırma ----

/// Disk label'ından temiz bir mount point adı üret
/// "Windows 11" → "Windows_11"
/// "" (boş) veya tamamen özel karakter → "disk1", "disk2" ...
fn make_mount_name(label: &str) -> String {
    // Alphanumeric + tire + alt çizgi + boşluk→alt çizgi
    let clean: String = label
        .chars()
        .map(|c| if c == ' ' { '_' } else { c })
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();

    if clean.is_empty() {
        // Boş veya sadece özel karakter → disk1, disk2 ...
        next_disk_name()
    } else {
        clean
    }
}

/// /run/media/ içinde olmayan ilk diskN adını bul
fn next_disk_name() -> String {
    for i in 1..=99 {
        let path = format!("/run/media/disk{}", i);
        if !std::path::Path::new(&path).exists() {
            return format!("disk{}", i);
        }
    }
    "disk_misc".to_string()
}

fn make_mount_point(device: &str, label: &str) -> String {
    let name = if label.trim().is_empty() {
        // Label yok → device adından türet, olmuyorsa diskN
        let dev_suffix = device.trim_start_matches("/dev/");
        let clean: String = dev_suffix.chars()
            .filter(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if clean.is_empty() { next_disk_name() } else { clean }
    } else {
        make_mount_name(label)
    };
    format!("/run/media/{}", name)
}

// ---- Structs ----

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BlockDevice {
    pub name:        String,
    pub device:      String,
    pub size:        String,
    pub fs_type:     String,
    pub label:       String,
    #[serde(default)]
    pub model:       String,
    #[serde(default)]
    pub part_label:  String,
    #[serde(default)]
    pub is_system:   bool,
    pub mount_point: Option<String>,
    pub is_mounted:  bool,
    pub is_windows:  bool,
    pub uuid:        String,
    pub is_removable: bool,
}

impl BlockDevice {
    /// Boyut metnini okunur hale getirir ("95.5G" -> "95.5 GB", "1.8T" -> "1.8 TB")
    pub fn pretty_size(&self) -> String {
        let s = self.size.trim();
        if s.is_empty() || s.ends_with('B') || s.ends_with('b') {
            return s.to_string();
        }
        if let Some(last) = s.chars().last() {
            if matches!(last, 'K' | 'M' | 'G' | 'T' | 'P') {
                return format!("{} {}B", &s[..s.len() - last.len_utf8()], last);
            }
        }
        s.to_string()
    }

    /// Fiziksel disk modelini uzun seri/firmware kodlarından arındırarak okunur hale getirir
    pub fn short_model(&self) -> String {
        let trimmed = self.model.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        // Örn. "WD PC SN560 SDDPNQE-1T00-1032" -> "WD PC SN560"
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        if tokens.len() >= 3 && tokens.last().map_or(false, |t| t.contains('-')) {
            return tokens[..tokens.len() - 1].join(" ");
        }
        trimmed.to_string()
    }

    /// Ham çekirdek adı (nvme0n1p3) veya üretici kodu yerine kullanıcı dostu net isim üretir
    pub fn friendly_name(&self) -> String {
        // Sadece boşluklardan oluşan özel NTFS/FAT etiketlerini (" ") olduğu gibi koru
        if !self.label.is_empty() && self.label.trim().is_empty() {
            return self.label.clone();
        }
        let lbl = self.label.trim();
        if !lbl.is_empty()
            && lbl != self.name
            && !lbl.eq_ignore_ascii_case("basic data partition")
        {
            return lbl.to_string();
        }

        if let Some(ref mp) = self.mount_point {
            if mp == "/" {
                return "Dosya Sistemi (/)".to_string();
            }
            if mp == "/home" {
                return "Ana Dizin (/home)".to_string();
            }
            if matches!(mp.as_str(), "/boot" | "/boot/efi" | "/efi") {
                return format!("EFI Bölümü ({})", mp);
            }
            if self.is_windows && is_windows_os_mount_dir(mp) {
                remember_windows_os_uuid(&self.uuid);
                return "Yerel Disk (C:)".to_string();
            }
            if mp.starts_with("/run/media/") || mp.starts_with("/media/") || mp.starts_with("/mnt/") {
                if let Some(leaf) = mp.split('/').filter(|s| !s.is_empty()).last() {
                    return leaf.to_string();
                }
            }
        }

        if self.is_windows && is_known_windows_os_uuid(&self.uuid) {
            return "Yerel Disk (C:)".to_string();
        }

        if self.fs_type.eq_ignore_ascii_case("swap") {
            return "Takas Alanı (Swap)".to_string();
        }

        let pl = self.part_label.trim();
        if !pl.is_empty() && !pl.eq_ignore_ascii_case("basic data partition") {
            if pl.eq_ignore_ascii_case("microsoft reserved partition") {
                return "Sistem Ayrılmış (MSR)".to_string();
            }
            if pl.eq_ignore_ascii_case("efi system partition") {
                return "EFI Sistem Bölümü".to_string();
            }
            return pl.to_string();
        }

        let sz = self.pretty_size();
        if self.is_removable {
            return if sz.is_empty() || sz == "?" {
                "Taşınabilir Disk".to_string()
            } else {
                format!("Taşınabilir Disk ({})", sz)
            };
        }

        if self.is_windows || self.fs_type.eq_ignore_ascii_case("ntfs") {
            return if sz.is_empty() || sz == "?" {
                "Yerel Disk".to_string()
            } else {
                format!("Yerel Disk ({})", sz)
            };
        }

        if !sz.is_empty() && sz != "?" {
            return format!("Disk Bölümü ({})", sz);
        }

        self.name.clone()
    }

    /// Kullanıcının güvenle ayırabileceği (Unmount/Çıkar) bağlı bölüm mü? (/, /home, /boot ve sistem bölümleri hariç)
    pub fn is_user_unmountable(&self) -> bool {
        if !self.is_mounted || self.fs_type.eq_ignore_ascii_case("swap") || self.is_hidden_utility() {
            return false;
        }
        !matches!(
            self.mount_point.as_deref(),
            Some("/") | Some("/home") | Some("/boot") | Some("/boot/efi") | Some("/efi")
        )
    }

    /// Disk dosya sistemi etiketi (label) kullanıcı tarafından güvenle yeniden adlandırılabilir mi?
    pub fn can_rename_label(&self) -> bool {
        if self.fs_type.eq_ignore_ascii_case("swap") || self.is_hidden_utility() {
            return false;
        }
        !matches!(
            self.mount_point.as_deref(),
            Some("/") | Some("/boot") | Some("/boot/efi") | Some("/efi")
        )
    }

    /// Swap / Boot / EFI / MSR / biçimlenmemiş yardımcı bölümler (varsayılan gizli tutulur)
    pub fn is_hidden_utility(&self) -> bool {
        if self.fs_type.eq_ignore_ascii_case("swap") {
            return true;
        }
        if let Some(ref mp) = self.mount_point {
            if matches!(mp.as_str(), "/boot" | "/boot/efi" | "/efi")
                || mp.starts_with("/boot/")
                || mp.starts_with("/var/")
                || mp.starts_with("/snap")
            {
                return true;
            }
        }
        let pl_lower = self.part_label.trim().to_lowercase();
        if pl_lower.contains("reserved") || pl_lower == "efi system partition" {
            return true;
        }
        !self.is_mounted && (self.fs_type == "disk" || self.fs_type.is_empty())
    }

    pub fn is_visible_in_ui(&self, show_system_disks: bool, show_all_disks: bool) -> bool {
        if show_all_disks {
            return true;
        }
        if self.is_hidden_utility() {
            return false;
        }
        if self.is_system && !show_system_disks {
            return false;
        }
        true
    }

    pub fn sort_tier(&self) -> u8 {
        if self.is_mounted && self.is_removable {
            0
        } else if matches!(self.mount_point.as_deref(), Some("/") | Some("/home")) {
            1
        } else if self.is_mounted && !self.is_hidden_utility() && !self.is_system {
            2
        } else if !self.is_mounted && self.is_removable {
            3
        } else if !self.is_mounted && !self.is_hidden_utility() && !self.is_system {
            4
        } else {
            5
        }
    }
}

pub fn sort_block_devices(devices: &mut [BlockDevice]) {
    devices.sort_by(|a, b| {
        a.sort_tier()
            .cmp(&b.sort_tier())
            .then_with(|| a.friendly_name().to_lowercase().cmp(&b.friendly_name().to_lowercase()))
            .then_with(|| a.device.cmp(&b.device))
    });
}

pub fn filter_and_sort_block_devices(
    devices: &[BlockDevice],
    show_system_disks: bool,
    show_all_disks: bool,
) -> Vec<BlockDevice> {
    let mut filtered: Vec<BlockDevice> = devices
        .iter()
        .filter(|d| d.is_visible_in_ui(show_system_disks, show_all_disks))
        .cloned()
        .collect();
    sort_block_devices(&mut filtered);
    filtered
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MountResult {
    pub success:     bool,
    pub mount_point: String,
    pub message:     String,
}

// ---- UDisks2 D-Bus Proxy ----

#[proxy(
    interface = "org.freedesktop.UDisks2.Filesystem",
    default_service = "org.freedesktop.UDisks2"
)]
trait UDisks2Filesystem {
    async fn mount(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<String>;
    async fn unmount(&self, options: HashMap<&str, Value<'_>>) -> zbus::Result<()>;
}

// ---- lsblk ----

pub fn list_block_devices() -> Vec<BlockDevice> {
    let out = Command::new("lsblk")
        .args(["-J", "-o", "NAME,SIZE,FSTYPE,LABEL,PARTLABEL,MOUNTPOINT,MOUNTPOINTS,UUID,MODEL,TRAN,TYPE,HOTPLUG,RM"])
        .output();
    let out = match out {
        Ok(o) => o,
        Err(_) => return list_block_devices_fallback(),
    };
    if !out.status.success() { return list_block_devices_fallback(); }
    let text = String::from_utf8_lossy(&out.stdout);
    let json: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return list_block_devices_fallback(),
    };
    let mut devices = vec![];
    if let Some(bd) = json["blockdevices"].as_array() {
        for dev in bd { parse_lsblk_device(dev, &mut devices, None, None, false, false); }
    }
    sort_block_devices(&mut devices);
    devices
}

fn list_block_devices_fallback() -> Vec<BlockDevice> {
    let out = Command::new("lsblk")
        .args(["-J", "-o", "NAME,SIZE,FSTYPE,LABEL,PARTLABEL,MOUNTPOINT,UUID,MODEL,TRAN,TYPE,HOTPLUG,RM"])
        .output();
    let out = match out { Ok(o) => o, Err(_) => return vec![] };
    let text = String::from_utf8_lossy(&out.stdout);
    let json: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v, Err(_) => return vec![],
    };
    let mut devices = vec![];
    if let Some(bd) = json["blockdevices"].as_array() {
        for dev in bd { parse_lsblk_device(dev, &mut devices, None, None, false, false); }
    }
    sort_block_devices(&mut devices);
    devices
}

fn parse_lsblk_device(
    dev: &serde_json::Value,
    out: &mut Vec<BlockDevice>,
    parent_model: Option<&str>,
    parent_tran: Option<&str>,
    parent_rm: bool,
    parent_hotplug: bool,
) {
    let mut children_count = 0;
    let dev_model = dev["model"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(parent_model);
    let dev_tran = dev["tran"].as_str().or(parent_tran);
    let dev_rm = dev["rm"].as_bool()
        .or_else(|| dev["rm"].as_str().map(|s| s == "1" || s == "true"))
        .unwrap_or(parent_rm);
    let dev_hotplug = dev["hotplug"].as_bool()
        .or_else(|| dev["hotplug"].as_str().map(|s| s == "1" || s == "true"))
        .unwrap_or(parent_hotplug);

    if let Some(children) = dev["children"].as_array() {
        children_count = children.len();
        for child in children {
            parse_lsblk_device(child, out, dev_model, dev_tran, dev_rm, dev_hotplug);
        }
    }
    let fs_type = dev["fstype"].as_str().unwrap_or("").to_string();
    let name    = dev["name"].as_str().unwrap_or("").to_string();
    if name.is_empty() { return; }

    let all_mps = collect_all_mountpoints(dev);
    let mount_point = choose_best_mount_point(&all_mps);

    // loop cihazlarını snap/squashfs için filtrele, eğer kullanıcı tarafından mount edilmemişse
    if name.starts_with("loop") && mount_point.as_deref().map(|mp| mp.starts_with("/var/lib/snapd")).unwrap_or(true) {
        return;
    }

    // Çocuk partisyonları olan disklerin kendisini sadece doğrudan mount edilmişse ekle;
    // Eğer mount edilmemişse ve alt partisyonları varsa çocukları eklemek yeterlidir.
    // Ancak alt partisyonu yoksa (tek parça USB disk örn /dev/sda, /dev/sdc), o zaman ekle!
    if children_count > 0 && mount_point.is_none() {
        return;
    }

    let dev_path = format!("/dev/{}", name);
    let final_mount = mount_point;

    let is_windows  = matches!(fs_type.to_lowercase().as_str(), "ntfs" | "ntfs-3g" | "exfat" | "vfat" | "fat32" | "fat");
    let raw_lbl_str = dev["label"].as_str().unwrap_or("");
    let label_raw   = if !raw_lbl_str.is_empty() && raw_lbl_str.trim().is_empty() {
        raw_lbl_str.to_string()
    } else {
        raw_lbl_str.trim().to_string()
    };
    let part_label  = dev["partlabel"].as_str().unwrap_or("").trim().to_string();
    let uuid_str    = dev["uuid"].as_str().unwrap_or("").to_string();
    let model_str   = dev_model.unwrap_or("").to_string();

    if is_windows {
        if let Some(ref mp) = final_mount {
            if is_windows_os_mount_dir(mp) {
                remember_windows_os_uuid(&uuid_str);
            }
        }
    }

    let final_fs = if !fs_type.is_empty() {
        fs_type
    } else if final_mount.is_some() {
        "mounted".to_string()
    } else {
        "disk".to_string()
    };

    let is_removable = is_device_removable(&name, dev_tran, dev_rm, dev_hotplug, &all_mps);
    let is_system = final_fs.eq_ignore_ascii_case("swap")
        || matches!(
            final_mount.as_deref(),
            Some("/") | Some("/boot") | Some("/boot/efi") | Some("/efi")
        )
        || final_mount.as_deref().map_or(false, |mp| {
            mp.starts_with("/boot/") || mp.starts_with("/var/") || mp.starts_with("/snap")
        })
        || part_label.eq_ignore_ascii_case("microsoft reserved partition")
        || part_label.eq_ignore_ascii_case("efi system partition")
        || (final_mount.is_none() && (final_fs == "disk" || final_fs.is_empty()));

    let mut device_obj = BlockDevice {
        device: dev_path,
        name: name.clone(),
        size: dev["size"].as_str().unwrap_or("?").to_string(),
        label: String::new(),
        model: model_str,
        part_label,
        is_system,
        uuid: uuid_str,
        is_mounted: final_mount.is_some(),
        mount_point: final_mount,
        is_windows,
        fs_type: final_fs,
        is_removable,
    };

    // Bilinen etiket (".", " " dahil) varsa koru, yoksa mount / Windows C: / model üzerinden ad üret
    device_obj.label = if !label_raw.is_empty() {
        label_raw
    } else {
        device_obj.friendly_name()
    };

    out.push(device_obj);
}

fn collect_all_mountpoints(dev: &serde_json::Value) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    if let Some(arr) = dev["mountpoints"].as_array() {
        for v in arr {
            if let Some(s) = v.as_str() {
                let trimmed = s.trim();
                if !trimmed.is_empty() && trimmed != "[SWAP]" && !all.contains(&trimmed.to_string()) {
                    all.push(trimmed.to_string());
                }
            }
        }
    }
    if let Some(s) = dev["mountpoint"].as_str() {
        let trimmed = s.trim();
        if !trimmed.is_empty() && trimmed != "[SWAP]" && !all.contains(&trimmed.to_string()) {
            all.push(trimmed.to_string());
        }
    }
    all
}

fn choose_best_mount_point(all: &[String]) -> Option<String> {
    if all.is_empty() {
        return None;
    }
    // Öncelik: / veya /home
    if all.iter().any(|p| p == "/") {
        return Some("/".to_string());
    }
    if all.iter().any(|p| p == "/home") {
        return Some("/home".to_string());
    }
    // Harici ortam yolları (/run/media/..., /media/..., /mnt/...)
    if let Some(media_mp) = all.iter().find(|p| p.starts_with("/run/media/") || p.starts_with("/media/") || p.starts_with("/mnt/")) {
        return Some(media_mp.clone());
    }
    // Arka plan /var/log, /snapshots yerine kullanıcı dizini
    if let Some(user_mp) = all.iter().find(|p| !p.starts_with("/var/") && !p.starts_with("/snapshots")) {
        return Some(user_mp.clone());
    }
    Some(all[0].clone())
}

fn is_device_removable(
    name: &str,
    tran: Option<&str>,
    rm: bool,
    hotplug: bool,
    all_mps: &[String],
) -> bool {
    // 1. Sistem kritik bölüntüleri ASLA çıkarılabilir / unmountable sayılmaz:
    let is_system = all_mps.iter().any(|mp| {
        matches!(
            mp.as_str(),
            "/" | "/boot" | "/boot/efi" | "/home" | "/root" | "/etc" | "/var" | "/usr" | "/snapshots" | "[SWAP]"
        ) || mp.starts_with("/boot/")
          || mp.starts_with("/var/")
          || mp.starts_with("/etc/")
          || mp.starts_with("/usr/")
    });
    if is_system {
        return false;
    }

    let tran_lower = tran.unwrap_or("").to_lowercase();
    let is_usb_tran = tran_lower == "usb";

    // 2. Çıkarılabilir ortam montaj yolu (/run/media/... veya /media/...)
    let is_media_mount = all_mps.iter().any(|mp| mp.starts_with("/run/media/") || mp.starts_with("/media/"));

    // 3. Dahili NVMe asla çıkarılabilir harici USB değildir
    if tran_lower == "nvme" || name.starts_with("nvme") {
        return false;
    }

    // 4. USB bağlantısı, çıkarılabilir bayrağı (rm/hotplug) veya /run/media altına takılmış cihazlar
    is_usb_tran || rm || hotplug || is_media_mount || (name.starts_with("sd") && tran_lower.is_empty())
}

// ---- Tauri commands ----

pub async fn mount_device(device: String, label: Option<String>) -> Result<MountResult, String> {
    mlog("MOUNT", &format!("Başlatıldı: {} (label: {:?})", device, label));
    if let Some(mp) = get_mount_status(device.clone()) {
        mlog("MOUNT", &format!("Zaten mounted: {}", mp));
        return Ok(MountResult { success: true, mount_point: mp.clone(), message: format!("Zaten mounted: {}", mp) });
    }
    full_mount_chain(device, label.unwrap_or_default()).await
}

pub async fn mount_ntfs_with_password(
    device: String,
    password: String,
    label: Option<String>,
    mount_point: Option<String>,
) -> Result<MountResult, String> {
    mlog("SUDO_MOUNT", &format!("Başlatıldı: {}", device));

    if let Some(mp) = get_mount_status(device.clone()) {
        mlog("SUDO_MOUNT", &format!("Zaten mounted: {}", mp));
        return Ok(MountResult { success: true, mount_point: mp.clone(), message: format!("Zaten mounted: {}", mp) });
    }

    // Mount point: explicit > label-based > device-based
    let mp = mount_point.unwrap_or_else(|| {
        make_mount_point(&device, &label.unwrap_or_default())
    });
    mlog("SUDO_MOUNT", &format!("Mount noktası: {}", mp));

    if let Err(e) = sudo_mkdir(&mp, &password) {
        mlog("SUDO_MOUNT", &format!("mkdir HATA: {}", e));
        if e == "WRONG_PASSWORD" {
            return Ok(MountResult { success: false, mount_point: String::new(), message: "WRONG_PASSWORD".into() });
        }
        return Ok(MountResult { success: false, mount_point: String::new(), message: format!("Mount noktası oluşturulamadı: {}", e) });
    }

    // ntfs3 kernel
    mlog("SUDO_MOUNT", "Deneniyor: sudo mount -t ntfs3");
    match sudo_mount(&device, &mp, "ntfs3", &password) {
        Ok(true) => {
            mlog("SUDO_MOUNT", "BAŞARILI: ntfs3");
            return Ok(MountResult { success: true, mount_point: mp.clone(), message: format!("sudo+ntfs3: {}", mp) });
        }
        Ok(false) => mlog("SUDO_MOUNT", "ntfs3 başarısız (false)"),
        Err(e) if e == "WRONG_PASSWORD" => {
            mlog("SUDO_MOUNT", "YANLIŞ ŞİFRE (ntfs3 adımında)");
            return Ok(MountResult { success: false, mount_point: String::new(), message: "WRONG_PASSWORD".into() });
        }
        Err(e) => mlog("SUDO_MOUNT", &format!("ntfs3 HATA: {}", e)),
    }

    // ntfs-3g
    mlog("SUDO_MOUNT", "Deneniyor: sudo mount -t ntfs-3g");
    match sudo_mount(&device, &mp, "ntfs-3g", &password) {
        Ok(true) => {
            mlog("SUDO_MOUNT", "BAŞARILI: ntfs-3g");
            return Ok(MountResult { success: true, mount_point: mp.clone(), message: format!("sudo+ntfs-3g: {}", mp) });
        }
        Ok(false) => mlog("SUDO_MOUNT", "ntfs-3g başarısız (false)"),
        Err(e) if e == "WRONG_PASSWORD" => {
            mlog("SUDO_MOUNT", "YANLIŞ ŞİFRE (ntfs-3g adımında)");
            return Ok(MountResult { success: false, mount_point: String::new(), message: "WRONG_PASSWORD".into() });
        }
        Err(e) => mlog("SUDO_MOUNT", &format!("ntfs-3g HATA: {}", e)),
    }

    // ntfsfix -d fallback (dirty volume, $MFTMirr mismatch, or unclean shutdown recovery)
    mlog("SUDO_MOUNT", "NTFS disk tutarsızlığı / dirty flag onarımı deneniyor: sudo ntfsfix -d");
    match sudo_ntfsfix(&device, &password) {
        Ok(fix_out) => {
            mlog("SUDO_MOUNT", &format!("ntfsfix -d tamamlandı: {} → ntfs-3g ile tekrar deneniyor", fix_out.trim()));
            match sudo_mount(&device, &mp, "ntfs-3g", &password) {
                Ok(true) => {
                    mlog("SUDO_MOUNT", "BAŞARILI: ntfsfix sonrası ntfs-3g");
                    return Ok(MountResult { success: true, mount_point: mp.clone(), message: format!("sudo+ntfsfix+ntfs-3g: {}", mp) });
                }
                Ok(false) => mlog("SUDO_MOUNT", "ntfsfix sonrası ntfs-3g başarısız (false)"),
                Err(e) if e == "WRONG_PASSWORD" => {
                    return Ok(MountResult { success: false, mount_point: String::new(), message: "WRONG_PASSWORD".into() });
                }
                Err(e) => mlog("SUDO_MOUNT", &format!("ntfsfix sonrası ntfs-3g HATA: {}", e)),
            }
        }
        Err(e) if e == "WRONG_PASSWORD" => {
            return Ok(MountResult { success: false, mount_point: String::new(), message: "WRONG_PASSWORD".into() });
        }
        Err(e) => {
            mlog("SUDO_MOUNT", &format!("sudo ntfsfix başarısız: {}", e));
        }
    }

    // ext4 / vfat / auto (Windows olmayan diskler için)
    mlog("SUDO_MOUNT", "Deneniyor: sudo mount -t auto");
    match sudo_mount(&device, &mp, "auto", &password) {
        Ok(true) => {
            mlog("SUDO_MOUNT", "BAŞARILI: auto");
            return Ok(MountResult { success: true, mount_point: mp.clone(), message: format!("sudo+auto: {}", mp) });
        }
        Ok(false) => mlog("SUDO_MOUNT", "auto başarısız (false)"),
        Err(e) if e == "WRONG_PASSWORD" => {
            mlog("SUDO_MOUNT", "YANLIŞ ŞİFRE (auto adımında)");
            return Ok(MountResult { success: false, mount_point: String::new(), message: "WRONG_PASSWORD".into() });
        }
        Err(e) => mlog("SUDO_MOUNT", &format!("auto HATA: {}", e)),
    }

    mlog("SUDO_MOUNT", "TÜM YOLLAR BAŞARISIZ");
    Ok(MountResult {
        success: false,
        mount_point: String::new(),
        message: "Yanlış şifre veya mount başarısız — log: ~/.local/share/arch-explorer/mount_debug.log".into(),
    })
}

pub async fn unmount_device(device: String) -> Result<String, String> {
    mlog("UNMOUNT", &format!("Başlatıldı: {}", device));

    // 1. UDisks2 / zbus (polkit agent varsa şifresiz)
    let res = timeout(Duration::from_secs(ZBUS_TIMEOUT), zbus_unmount(device.clone())).await;
    match res {
        Ok(Ok(msg)) => { mlog("UNMOUNT", &format!("zbus OK: {}", msg)); return Ok(msg); }
        Ok(Err(e))  => { mlog("UNMOUNT", &format!("zbus HATA: {} → udisksctl deneniyor", e)); }
        Err(_)      => { mlog("UNMOUNT", &format!("zbus timeout ({}s) → udisksctl deneniyor", ZBUS_TIMEOUT)); }
    }

    // 1b. udisksctl --no-user-interaction (polkit kuralı varsa şifresiz ve kalıcı unmount)
    match run_cmd(&["udisksctl", "unmount", "--no-user-interaction", "-b", &device]) {
        Ok(_) => { mlog("UNMOUNT", "udisksctl OK"); return Ok(format!("{} udisksctl ile ayrıldı.", device)); }
        Err(e) => { mlog("UNMOUNT", &format!("udisksctl HATA: {} → pkexec deneniyor", e)); }
    }

    // 2. pkexec umount (polkit ile ayrıcalıklı — şifresiz GUI dialog)
    match run_cmd(&["pkexec", "umount", &device]) {
        Ok(_) => { mlog("UNMOUNT", "pkexec OK"); return Ok(format!("{} pkexec ile ayrıldı.", device)); }
        Err(e) => { mlog("UNMOUNT", &format!("pkexec HATA: {} → sudo şifresi gerekiyor", e)); }
    }

    // 3. plain umount (rootsa çalışır)
    match run_cmd(&["umount", &device]) {
        Ok(_)  => { mlog("UNMOUNT", "umount OK"); return Ok(format!("{} umount ile ayrıldı.", device)); }
        Err(e) => { mlog("UNMOUNT", &format!("umount HATA: {}", e)); }
    }

    // Hepsi başarısız → UI'a sudo şifresi iste sinyali gönder
    Err(format!("NEEDS_PASSWORD:{}", device))
}

pub fn get_mount_status(device: String) -> Option<String> {
    let out = Command::new("findmnt")
        .args(["-n", "-o", "TARGET", &device])
        .output().ok()?;
    let m = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if m.is_empty() { None } else { Some(m) }
}

fn sudo_run_cmd(args: &[&str], password: &str) -> Result<String, String> {
    let mut child = Command::new("sudo")
        .arg("-S")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{}\n", password).as_bytes());
    }

    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();

    if is_wrong_password(&stderr) {
        return Err("WRONG_PASSWORD".into());
    }
    if out.status.success() {
        Ok(stdout)
    } else {
        Err(if stderr.trim().is_empty() { stdout } else { stderr })
    }
}

/// Dosya sistemi tipine göre disk etiketini (label) yeniden adlandırır.
pub async fn rename_device_label(
    device: String,
    fs_type: String,
    new_label: String,
    password: Option<String>,
) -> Result<String, String> {
    let clean_fs = fs_type.trim().to_lowercase();
    let trimmed_lbl = if !new_label.is_empty() && new_label.trim().is_empty() {
        new_label.clone()
    } else {
        new_label.trim().to_string()
    };

    let btrfs_target = if clean_fs == "btrfs" {
        get_mount_status(device.clone()).unwrap_or_else(|| device.clone())
    } else {
        device.clone()
    };

    let args: Vec<String> = match clean_fs.as_str() {
        "ntfs" | "ntfs-3g" | "ntfs3" => {
            if get_mount_status(device.clone()).is_some() {
                return Err("NTFS disk adını değiştirmek için önce diski çıkarın (Unmount).".into());
            }
            vec!["ntfslabel".into(), device.clone(), trimmed_lbl.clone()]
        }
        "vfat" | "fat32" | "fat" | "msdos" => {
            let fat_lbl: String = trimmed_lbl.chars().take(11).collect();
            vec!["fatlabel".into(), device.clone(), fat_lbl]
        }
        "exfat" => vec!["exfatlabel".into(), device.clone(), trimmed_lbl.clone()],
        "ext2" | "ext3" | "ext4" => vec!["e2label".into(), device.clone(), trimmed_lbl.clone()],
        "btrfs" => vec!["btrfs".into(), "filesystem".into(), "label".into(), btrfs_target, trimmed_lbl.clone()],
        other => {
            return Err(format!("Bu dosya sistemi için etiket değiştirme desteklenmiyor: {}", other));
        }
    };

    let tool = &args[0];
    let has_tool = Command::new("which").arg(tool).output().map(|o| o.status.success()).unwrap_or(false);
    if !has_tool {
        return Err(format!("Gerekli sistem aracı bulunamadı: '{}'. Sistem paketlerini kontrol edin.", tool));
    }

    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    if let Some(ref pw) = password {
        sudo_run_cmd(&arg_refs, pw)?;
        return Ok(format!("{} diskinin adı \"{}\" olarak değiştirildi.", device, trimmed_lbl));
    }

    let mut pk_args = Vec::with_capacity(arg_refs.len() + 1);
    pk_args.push("pkexec");
    pk_args.extend(arg_refs.iter().copied());
    match run_cmd(&pk_args) {
        Ok(_) => Ok(format!("{} diskinin adı \"{}\" olarak değiştirildi.", device, trimmed_lbl)),
        Err(e) => {
            let lower = e.to_lowercase();
            if lower.contains("not authorized") || lower.contains("dismissed") || lower.contains("agent") || lower.contains("authentication") {
                Err(format!("NEEDS_PASSWORD:{}", e.trim()))
            } else {
                Err(e)
            }
        }
    }
}

// ---- Full mount chain — Akıllı fallback ile ----

async fn full_mount_chain(device: String, label: String) -> Result<MountResult, String> {
    mlog("CHAIN", &format!("=== Mount zinciri başlatıldı: {} (label: '{}') ===", device, label));

    // Fallback state'i yükle, süresi dolmuşları sıfırla
    let mut fb = load_fallback_state();
    // Tekil bir sürücü / geçici hata yüzünden tüm USB disklerde udisks2 30 gün boyunca devre dışı bırakılmasın.
    if fb.udisks2.failures > 0 {
        fb.udisks2 = MethodAttempts::default();
        save_fallback_state(&fb);
    }
    reset_if_expired(&mut fb.pkexec,  "pkexec");

    let last_error;

    // 1. UDisks2 / zbus — her zaman öncelikli (polkit kuralı kuruluysa şifresiz bağlar)
    mlog("CHAIN", "1/4 → zbus/UDisks2 deneniyor");
    match timeout(Duration::from_secs(ZBUS_TIMEOUT), zbus_mount(device.clone())).await {
        Ok(Ok(mp)) => {
            mlog("CHAIN", &format!("1/4 BAŞARILI: UDisks2 → {}", mp));
            return Ok(MountResult { success: true, mount_point: mp.clone(), message: format!("UDisks2: {}", mp) });
        }
        Ok(Err(ref e)) if e == "HIBERNATION_WARNING" => {
            mlog("CHAIN", "1/4 HIBERNATION tespit edildi");
            return Ok(MountResult { success: false, mount_point: String::new(), message: "HIBERNATION_WARNING".into() });
        }
        Ok(Err(e)) => {
            mlog("CHAIN", &format!("1/4 HATA: {} → udisksctl CLI deneniyor", e));
            last_error = e;
        }
        Err(_) => {
            mlog("CHAIN", &format!("1/4 TIMEOUT ({}s) → udisksctl CLI deneniyor", ZBUS_TIMEOUT));
            last_error = "UDisks2 timeout".to_string();
        }
    }

    // 1b. udisksctl CLI fallback (--no-user-interaction polkit kuralıyla şifresiz bağlanır)
    mlog("CHAIN", &format!("1b/4 → udisksctl mount --no-user-interaction -b {}", device));
    match run_cmd(&["udisksctl", "mount", "--no-user-interaction", "-b", &device]) {
        Ok(_) => {
            if let Some(mp) = get_mount_status(device.clone()) {
                mlog("CHAIN", &format!("1b/4 BAŞARILI: udisksctl → {}", mp));
                return Ok(MountResult { success: true, mount_point: mp.clone(), message: format!("udisksctl: {}", mp) });
            }
        }
        Err(e) => {
            if is_hibernation(&e) {
                mlog("CHAIN", "1b/4 HIBERNATION tespit edildi");
                return Ok(MountResult { success: false, mount_point: String::new(), message: "HIBERNATION_WARNING".into() });
            }
            mlog("CHAIN", &format!("1b/4 HATA: {}", e.trim()));
        }
    }

    let mp_dir = make_mount_point(&device, &label);
    mlog("CHAIN", &format!("Mount noktası: {}", mp_dir));
    std::fs::create_dir_all(&mp_dir).ok();

    // 2. kernel ntfs3
    mlog("CHAIN", &format!("2/4 → ntfs3 kernel: mount -t ntfs3 {} {}", device, mp_dir));
    match run_cmd(&["mount", "-t", "ntfs3", &device, &mp_dir]) {
        Ok(_) if get_mount_status(device.clone()).is_some() => {
            mlog("CHAIN", "2/4 BAŞARILI: ntfs3");
            return Ok(MountResult { success: true, mount_point: mp_dir.clone(), message: format!("ntfs3: {}", mp_dir) });
        }
        Ok(o) | Err(o) => {
            if is_hibernation(&o) {
                mlog("CHAIN", "2/4 HIBERNATION tespit edildi");
                return Ok(MountResult { success: false, mount_point: String::new(), message: "HIBERNATION_WARNING".into() });
            }
            mlog("CHAIN", &format!("2/4 HATA: {}", o.trim()));
            let _ = o;
        }
    }

    // 3. ntfs-3g FUSE
    mlog("CHAIN", &format!("3/4 → ntfs-3g: ntfs-3g {} {}", device, mp_dir));
    match run_cmd(&["ntfs-3g", &device, &mp_dir]) {
        Ok(_) if get_mount_status(device.clone()).is_some() => {
            mlog("CHAIN", "3/4 BAŞARILI: ntfs-3g");
            return Ok(MountResult { success: true, mount_point: mp_dir.clone(), message: format!("ntfs-3g: {}", mp_dir) });
        }
        Ok(o) | Err(o) => {
            if is_hibernation(&o) {
                mlog("CHAIN", "3/4 HIBERNATION tespit edildi");
                return Ok(MountResult { success: false, mount_point: String::new(), message: "HIBERNATION_WARNING".into() });
            }
            mlog("CHAIN", &format!("3/4 HATA: {}", o.trim()));
            let _ = o;
        }
    }

    // 4. pkexec — 3+ başarısız ve süre dolmamışsa atla
    if should_skip(&fb.pkexec) {
        let days_left = fb.pkexec.skip_until
            .map(|u| (u - now_unix()) / 86400)
            .unwrap_or(0);
        mlog("CHAIN", &format!(
            "4/4 ATLANDI — pkexec son 30 günde 3+ kez başarısız (~{} gün daha atlanacak)",
            days_left
        ));
    } else {
        mlog("CHAIN", &format!("4/4 → pkexec: pkexec mount {} {}", device, mp_dir));
        match run_cmd(&["pkexec", "mount", &device, &mp_dir]) {
            Ok(_) if get_mount_status(device.clone()).is_some() => {
                mlog("CHAIN", "4/4 BAŞARILI: pkexec");
                return Ok(MountResult { success: true, mount_point: mp_dir.clone(), message: format!("pkexec: {}", mp_dir) });
            }
            Ok(o) | Err(o) => {
                let is_auth_fail = o.contains("Not authorized") || o.contains("not authorized")
                    || o.contains("Authentication failed") || o.contains("No authentication agent");
                if is_auth_fail {
                    mlog("CHAIN", "4/4 pkexec: auth başarısız → failure kaydediliyor");
                    record_failure(&mut fb.pkexec, "pkexec");
                    save_fallback_state(&fb);
                } else {
                    mlog("CHAIN", &format!("4/4 HATA: {}", o.trim()));
                    let _ = o;
                }
            }
        }
    }

    // Hepsi başarısız → şifre iste
    mlog("CHAIN", &format!("=== Tüm zincir başarısız → PASSWORD_REQUIRED | son hata: {} ===", last_error.trim()));
    Ok(MountResult {
        success: false,
        mount_point: String::new(),
        message: format!("PASSWORD_REQUIRED|{}", last_error),
    })
}

// ---- zbus helpers ----

async fn zbus_mount(device: String) -> Result<String, String> {
    let conn = Connection::system().await.map_err(|e| e.to_string())?;
    let dev_name = device.trim_start_matches("/dev/");
    let path = format!("/org/freedesktop/UDisks2/block_devices/{}", dev_name);
    let proxy = UDisks2FilesystemProxy::builder(&conn)
        .path(path).map_err(|e| e.to_string())?
        .build().await.map_err(|e| e.to_string())?;
    let opts: HashMap<&str, Value<'_>> = HashMap::new();
    match proxy.mount(opts).await {
        Ok(mp) => Ok(mp),
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("AlreadyMounted") { Ok(get_mount_status(device).unwrap_or_default()) }
            else if is_hibernation(&msg) { Err("HIBERNATION_WARNING".into()) }
            else { Err(msg) }
        }
    }
}

async fn zbus_unmount(device: String) -> Result<String, String> {
    let conn = Connection::system().await.map_err(|e| e.to_string())?;
    let dev_name = device.trim_start_matches("/dev/");
    let path = format!("/org/freedesktop/UDisks2/block_devices/{}", dev_name);
    let proxy = UDisks2FilesystemProxy::builder(&conn)
        .path(path).map_err(|e| e.to_string())?
        .build().await.map_err(|e| e.to_string())?;
    let opts: HashMap<&str, Value<'_>> = HashMap::new();
    match proxy.unmount(opts).await {
        Ok(_) => Ok(format!("{} ayrıldı.", device)),
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("NotMounted") { Ok(format!("{} zaten unmounted.", device)) }
            else { Err(msg) }
        }
    }
}

// ---- sudo -S ----

fn sudo_mkdir(mp: &str, password: &str) -> Result<(), String> {
    let mkdir_cmd = format!("mkdir -p '{}'", mp);
    let mut child = Command::new("sudo")
        .args(["-S", "sh", "-c", &mkdir_cmd])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{}\n", password).as_bytes());
    }

    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();

    mlog("SUDO", &format!(
        "sudo mkdir -p {} → exit:{} stdout:'{}' stderr:'{}'",
        mp, out.status.code().unwrap_or(-1), stdout.trim(), stderr.trim()
    ));

    if is_wrong_password(&stderr) { return Err("WRONG_PASSWORD".into()); }
    if !out.status.success() { return Err(format!("mkdir başarısız: {}", stderr.trim())); }
    Ok(())
}

fn sudo_mount(device: &str, mp: &str, fs: &str, password: &str) -> Result<bool, String> {
    let mut child = Command::new("sudo")
        .args(["-S", "mount", "-t", fs, device, mp])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{}\n", password).as_bytes());
    }

    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();

    mlog("SUDO", &format!(
        "sudo mount -t {} {} {} → exit:{} stdout:'{}' stderr:'{}'",
        fs, device, mp,
        out.status.code().unwrap_or(-1),
        stdout.trim(), stderr.trim()
    ));

    if is_wrong_password(&stderr) { Err("WRONG_PASSWORD".into()) }
    else { Ok(out.status.success()) }
}

pub fn sudo_ntfsfix(device: &str, password: &str) -> Result<String, String> {
    mlog("SUDO", &format!("sudo ntfsfix -d {} başlatılıyor", device));
    let mut child = Command::new("sudo")
        .args(["-S", "ntfsfix", "-d", device])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{}\n", password).as_bytes());
    }

    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let combined = format!("{}{}", stdout, stderr);

    mlog("SUDO", &format!(
        "sudo ntfsfix -d {} → exit:{} stdout:'{}' stderr:'{}'",
        device, out.status.code().unwrap_or(-1), stdout.trim(), stderr.trim()
    ));

    if is_wrong_password(&stderr) {
        Err("WRONG_PASSWORD".into())
    } else if out.status.success() {
        Ok(combined)
    } else {
        Err(combined)
    }
}

// ---- helpers ----

fn run_cmd(args: &[&str]) -> Result<String, String> {
    let out = Command::new(args[0])
        .args(&args[1..])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("{}: {}", args[0], e))?;

    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() { Ok(combined) } else { Err(combined) }
}

pub fn has_ntfs3g_tools() -> bool {
    let check = |bin: &str| {
        std::path::Path::new(&format!("/usr/bin/{}", bin)).exists()
            || std::path::Path::new(&format!("/bin/{}", bin)).exists()
            || Command::new("which").arg(bin).output().map(|o| o.status.success()).unwrap_or(false)
    };
    check("ntfsfix") || check("mount.ntfs-3g") || check("ntfs-3g")
}

pub fn is_ntfs_dirty_or_hibernated(s: &str) -> bool {
    let l = s.to_lowercase();
    l.contains("hiberfil")
        || l.contains("hibernat")
        || l.contains("hibernation_warning")
        || l.contains("ntfs_needs_fix")
        || l.contains("dirty")
        || l.contains("ntfsfix")
        || l.contains("unclean")
        || l.contains("unsafe state")
        || l.contains("windows cache")
        || l.contains("$logfile")
        || l.contains("refused to mount")
}

fn is_hibernation(s: &str) -> bool {
    is_ntfs_dirty_or_hibernated(s)
}

pub async fn repair_ntfs_and_mount(
    device: String,
    label: Option<String>,
    password: Option<String>,
) -> Result<MountResult, String> {
    if !has_ntfs3g_tools() {
        return Ok(MountResult {
            success: false,
            mount_point: String::new(),
            message: "NTFS3G_MISSING".into(),
        });
    }
    let eff_pw = password
        .filter(|p| !p.is_empty())
        .or_else(crate::backend::fs_ops::get_root_password);
    if let Some(pw) = eff_pw {
        match sudo_ntfsfix(&device, &pw) {
            Ok(_) => {
                crate::backend::fs_ops::set_root_password(pw.clone());
                let res = mount_device(device.clone(), label.clone()).await?;
                if res.success {
                    return Ok(res);
                }
                return mount_ntfs_with_password(device, pw, label, None).await;
            }
            Err(e) if e == "WRONG_PASSWORD" => {
                crate::backend::fs_ops::clear_root_password();
                return Ok(MountResult {
                    success: false,
                    mount_point: String::new(),
                    message: "WRONG_PASSWORD".into(),
                });
            }
            Err(e) => {
                return Ok(MountResult {
                    success: false,
                    mount_point: String::new(),
                    message: format!("ntfsfix başarısız: {}", e.trim()),
                });
            }
        }
    }

    match run_cmd(&["pkexec", "ntfsfix", "-d", &device]) {
        Ok(_) => mount_device(device, label).await,
        Err(e) => Ok(MountResult {
            success: false,
            mount_point: String::new(),
            message: format!("PASSWORD_REQUIRED|ntfsfix -d için yetki gerekli: {}", e.trim()),
        }),
    }
}

pub async fn mount_ntfs_readonly(
    device: String,
    label: Option<String>,
    password: Option<String>,
) -> Result<MountResult, String> {
    if let Some(mp) = get_mount_status(device.clone()) {
        return Ok(MountResult {
            success: true,
            mount_point: mp.clone(),
            message: format!("Zaten mounted (RO): {}", mp),
        });
    }
    let mp_dir = make_mount_point(&device, label.as_deref().unwrap_or(""));

    // 1) pkexec mount -o ro
    let sh_ro = format!(
        "mkdir -p '{}' && mount -o ro '{}' '{}'",
        mp_dir.replace('\'', "'\\''"),
        device.replace('\'', "'\\''"),
        mp_dir.replace('\'', "'\\''")
    );
    if run_cmd(&["pkexec", "sh", "-c", &sh_ro]).is_ok() {
        return Ok(MountResult {
            success: true,
            mount_point: mp_dir.clone(),
            message: format!("Salt-okunur bağlandı: {}", mp_dir),
        });
    }

    // 2) sudo mount -o ro
    let eff_pw = password
        .filter(|p| !p.is_empty())
        .or_else(crate::backend::fs_ops::get_root_password);
    if let Some(pw) = eff_pw {
        match sudo_mkdir(&mp_dir, &pw) {
            Ok(_) => {}
            Err(e) if e == "WRONG_PASSWORD" => {
                crate::backend::fs_ops::clear_root_password();
                return Ok(MountResult {
                    success: false,
                    mount_point: String::new(),
                    message: "WRONG_PASSWORD".into(),
                });
            }
            Err(e) => {
                return Ok(MountResult {
                    success: false,
                    mount_point: String::new(),
                    message: e,
                });
            }
        }
        match sudo_run_cmd(&["mount", "-o", "ro", &device, &mp_dir], &pw) {
            Ok(_) => {
                crate::backend::fs_ops::set_root_password(pw);
                return Ok(MountResult {
                    success: true,
                    mount_point: mp_dir.clone(),
                    message: format!("Salt-okunur bağlandı: {}", mp_dir),
                });
            }
            Err(e) if e == "WRONG_PASSWORD" => {
                crate::backend::fs_ops::clear_root_password();
                return Ok(MountResult {
                    success: false,
                    mount_point: String::new(),
                    message: "WRONG_PASSWORD".into(),
                });
            }
            Err(e) => {
                return Ok(MountResult {
                    success: false,
                    mount_point: String::new(),
                    message: e,
                });
            }
        }
    }

    Ok(MountResult {
        success: false,
        mount_point: String::new(),
        message: "PASSWORD_REQUIRED|Salt-okunur bağlama için yönetici şifresi gerekli".into(),
    })
}

fn is_wrong_password(s: &str) -> bool {
    let l = s.to_lowercase();
    l.contains("incorrect password")
        || l.contains("authentication failure")
        || l.contains("sorry, try again")
        || l.contains("wrong password")
}
