// src/backend/sys_deps.rs
// Haftalık sistem paket/ikili bağımlılık denetleyicisi (Arch Linux & Debian/Ubuntu destekli).
// Uygulama her açılışta son kontrol üzerinden >= 7 gün geçtiyse arka planda 1 kez kontrol eder.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub const WEEKLY_INTERVAL_SECS: u64 = 7 * 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DistroFamily {
    Arch,
    Debian,
    Other,
}

impl DistroFamily {
    pub fn display_name(self) -> &'static str {
        match self {
            DistroFamily::Arch => "Arch Linux / Tabanlı (pacman)",
            DistroFamily::Debian => "Debian / Ubuntu / Tabanlı (apt)",
            DistroFamily::Other => "Diğer Linux Dağıtımı",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DepTier {
    Required,
    Recommended,
    Optional,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SysDepStatus {
    pub id: String,
    pub purpose: String,
    pub package_name: String,
    pub binaries: Vec<String>,
    pub tier: DepTier,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SysDepsReport {
    pub distro: DistroFamily,
    pub distro_pretty: String,
    pub items: Vec<SysDepStatus>,
    pub install_command: Option<String>,
    pub checked_at_unix: u64,
}

impl SysDepsReport {
    pub fn missing_required_count(&self) -> usize {
        self.items.iter().filter(|i| i.tier == DepTier::Required && !i.installed).count()
    }

    pub fn missing_recommended_count(&self) -> usize {
        self.items.iter().filter(|i| i.tier == DepTier::Recommended && !i.installed).count()
    }

    pub fn missing_optional_count(&self) -> usize {
        self.items.iter().filter(|i| i.tier == DepTier::Optional && !i.installed).count()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct DepsCheckStamp {
    last_checked_unix: u64,
}

fn stamp_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("deps_check.toml")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn should_run_weekly_check_at(now: u64, last_checked: Option<u64>) -> bool {
    match last_checked {
        None => true,
        Some(prev) => now.saturating_sub(prev) >= WEEKLY_INTERVAL_SECS,
    }
}

pub fn load_last_checked_unix() -> Option<u64> {
    let text = fs::read_to_string(stamp_path()).ok()?;
    let stamp = toml::from_str::<DepsCheckStamp>(&text).ok()?;
    if stamp.last_checked_unix == 0 { None } else { Some(stamp.last_checked_unix) }
}

pub fn should_run_weekly_check() -> bool {
    should_run_weekly_check_at(now_unix(), load_last_checked_unix())
}

pub fn save_last_checked_unix(ts: u64) {
    let p = stamp_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = toml::to_string_pretty(&DepsCheckStamp { last_checked_unix: ts }) {
        let _ = fs::write(p, text);
    }
}

pub fn parse_distro_from_os_release(content: &str) -> (DistroFamily, String) {
    let mut id = String::new();
    let mut id_like = String::new();
    let mut pretty = String::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(v) = trimmed.strip_prefix("ID=") {
            id = v.trim_matches('"').trim_matches('\'').to_lowercase();
        } else if let Some(v) = trimmed.strip_prefix("ID_LIKE=") {
            id_like = v.trim_matches('"').trim_matches('\'').to_lowercase();
        } else if let Some(v) = trimmed.strip_prefix("PRETTY_NAME=") {
            pretty = v.trim_matches('"').trim_matches('\'').to_string();
        }
    }

    let combined = format!("{} {}", id, id_like);
    let family = if combined.split_whitespace().any(|t| matches!(t, "arch" | "archlinux" | "manjaro" | "endeavouros" | "cachyos")) {
        DistroFamily::Arch
    } else if combined.split_whitespace().any(|t| matches!(t, "debian" | "ubuntu" | "linuxmint" | "pop" | "kali" | "zorin")) {
        DistroFamily::Debian
    } else {
        DistroFamily::Other
    };

    if pretty.is_empty() {
        pretty = family.display_name().to_string();
    }
    (family, pretty)
}

pub fn detect_distro() -> (DistroFamily, String) {
    match fs::read_to_string("/etc/os-release") {
        Ok(text) => parse_distro_from_os_release(&text),
        Err(_) => (DistroFamily::Other, DistroFamily::Other.display_name().to_string()),
    }
}

struct DepSpec {
    id: &'static str,
    purpose: &'static str,
    bins: &'static [&'static str],
    arch_pkg: &'static str,
    debian_pkg: &'static str,
    tier: DepTier,
}

const RUNTIME_DEPS: &[DepSpec] = &[
    DepSpec {
        id: "udisks2",
        purpose: "Disk bağlama / çıkarma (Mount / Unmount)",
        bins: &["udisksctl"],
        arch_pkg: "udisks2",
        debian_pkg: "udisks2",
        tier: DepTier::Required,
    },
    DepSpec {
        id: "polkit",
        purpose: "Yetkili disk ve dosya işlemleri (pkexec)",
        bins: &["pkexec"],
        arch_pkg: "polkit",
        debian_pkg: "pkexec",
        tier: DepTier::Required,
    },
    DepSpec {
        id: "util-linux",
        purpose: "Bağlı sürücü ve bölüm listeleme (findmnt / lsblk)",
        bins: &["findmnt", "lsblk"],
        arch_pkg: "util-linux",
        debian_pkg: "util-linux",
        tier: DepTier::Required,
    },
    DepSpec {
        id: "xdg-utils",
        purpose: "Birlikte Aç ve varsayılan uygulama yönetimi",
        bins: &["xdg-open", "xdg-mime"],
        arch_pkg: "xdg-utils",
        debian_pkg: "xdg-utils",
        tier: DepTier::Required,
    },
    DepSpec {
        id: "glib2",
        purpose: "Çöp kutusu (Trash) ve MIME desteği",
        bins: &["gio"],
        arch_pkg: "glib2",
        debian_pkg: "libglib2.0-bin",
        tier: DepTier::Required,
    },
    DepSpec {
        id: "7zip",
        purpose: "Arşiv açma ve sıkıştırma (.7z / .rar / .zip)",
        bins: &["7z", "7zz"],
        arch_pkg: "7zip",
        debian_pkg: "7zip",
        tier: DepTier::Recommended,
    },
    DepSpec {
        id: "unzip",
        purpose: "ZIP arşivlerini hızlı açma",
        bins: &["unzip"],
        arch_pkg: "unzip",
        debian_pkg: "unzip",
        tier: DepTier::Recommended,
    },
    DepSpec {
        id: "ffmpeg",
        purpose: "Video küçük resimleri ve önizleme oynatma",
        bins: &["ffmpeg", "ffprobe"],
        arch_pkg: "ffmpeg",
        debian_pkg: "ffmpeg",
        tier: DepTier::Recommended,
    },
    DepSpec {
        id: "ntfs-3g",
        purpose: "NTFS Windows disk bağlama & etiket değiştirme",
        bins: &["ntfslabel", "mount.ntfs-3g"],
        arch_pkg: "ntfs-3g",
        debian_pkg: "ntfs-3g",
        tier: DepTier::Recommended,
    },
    DepSpec {
        id: "clipboard",
        purpose: "Wayland/X11 sistem panosu (wl-copy / xclip)",
        bins: &["wl-copy", "xclip"],
        arch_pkg: "wl-clipboard",
        debian_pkg: "wl-clipboard",
        tier: DepTier::Recommended,
    },
    DepSpec {
        id: "adb",
        purpose: "Android ADB / MTP telefon dosya aktarımı",
        bins: &["adb"],
        arch_pkg: "android-tools",
        debian_pkg: "adb",
        tier: DepTier::Optional,
    },
    DepSpec {
        id: "smbclient",
        purpose: "Yerel ağ (SMB / Windows paylaşım) tarama",
        bins: &["smbclient"],
        arch_pkg: "smbclient",
        debian_pkg: "smbclient",
        tier: DepTier::Optional,
    },
];

fn binary_exists(bin: &str) -> bool {
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.join(bin).is_file() {
                return true;
            }
        }
    }
    Command::new("which")
        .arg(bin)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn build_install_command(distro: DistroFamily, missing: &[&SysDepStatus]) -> Option<String> {
    if missing.is_empty() {
        return None;
    }
    let mut pkgs = BTreeSet::new();
    for m in missing {
        pkgs.insert(m.package_name.as_str());
    }
    let pkg_list: Vec<&str> = pkgs.into_iter().collect();
    let joined = pkg_list.join(" ");
    match distro {
        DistroFamily::Arch => Some(format!("sudo pacman -S --needed {}", joined)),
        DistroFamily::Debian => Some(format!("sudo apt update && sudo apt install -y {}", joined)),
        DistroFamily::Other => Some(joined),
    }
}

pub fn check_system_dependencies(record_timestamp: bool) -> SysDepsReport {
    let (distro, distro_pretty) = detect_distro();
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();

    let mut items = Vec::with_capacity(RUNTIME_DEPS.len());
    for spec in RUNTIME_DEPS {
        let installed = spec.bins.iter().any(|b| binary_exists(b));
        let pkg_name = if spec.id == "clipboard" && !is_wayland {
            "xclip".to_string()
        } else {
            match distro {
                DistroFamily::Arch | DistroFamily::Other => spec.arch_pkg.to_string(),
                DistroFamily::Debian => spec.debian_pkg.to_string(),
            }
        };
        items.push(SysDepStatus {
            id: spec.id.to_string(),
            purpose: spec.purpose.to_string(),
            package_name: pkg_name,
            binaries: spec.bins.iter().map(|b| b.to_string()).collect(),
            tier: spec.tier,
            installed,
        });
    }

    let missing_actionable: Vec<&SysDepStatus> = items
        .iter()
        .filter(|i| !i.installed && i.tier != DepTier::Optional)
        .collect();
    let install_command = build_install_command(distro, &missing_actionable);
    let ts = now_unix();
    if record_timestamp {
        save_last_checked_unix(ts);
    }

    SysDepsReport {
        distro,
        distro_pretty,
        items,
        install_command,
        checked_at_unix: ts,
    }
}
