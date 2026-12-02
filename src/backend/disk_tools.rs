// src/backend/disk_tools.rs
// Windows Disk Yönetimi tarzı fiziksel disk / bölüm analizi, SMART sağlık testi,
// dosya sistemi denetim/onarım (fsck/ntfsfix), güvenli biçimlendirme (format)
// ve veri kurtarma araçları denetimi.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Default)]
pub struct PartitionInfo {
    pub name: String,
    pub device: String,
    pub parent_disk: String,
    pub size_bytes: u64,
    pub used_bytes: u64,
    pub avail_bytes: u64,
    pub used_pct: f32,
    pub fs_type: String,
    pub label: String,
    pub part_label: String,
    pub mount_point: String,
    pub uuid: String,
    pub read_only: bool,
    pub is_system: bool,
    pub is_swap: bool,
    pub removable: bool,
    pub model: String,
    pub transport: String,
}

impl PartitionInfo {
    pub fn display_name(&self) -> String {
        if self.is_swap || self.fs_type.eq_ignore_ascii_case("swap") {
            return "Takas Alanı (Swap)".to_string();
        }
        if self.mount_point == "/" {
            return "Dosya Sistemi (/)".to_string();
        }
        if self.mount_point == "/boot/efi" || self.mount_point == "/efi" || self.mount_point == "/boot" {
            return format!("EFI / Boot ({})", self.mount_point);
        }
        if !self.label.trim().is_empty() && self.label.trim() != "." {
            return self.label.trim().to_string();
        }
        let pl_l = self.part_label.trim().to_lowercase();
        let is_generic_gpt_part = pl_l.is_empty()
            || pl_l == "basic data partition"
            || pl_l == "microsoft basic data";
        if !is_generic_gpt_part {
            return self.part_label.trim().to_string();
        }
        let friendly = self.to_block_device().friendly_name();
        if !friendly.trim().is_empty() && friendly.trim() != "." {
            return friendly;
        }
        if !self.fs_type.is_empty() {
            return format!("{} ({})", self.name, self.fs_type.to_uppercase());
        }
        self.name.clone()
    }

    pub fn is_mounted(&self) -> bool {
        !self.mount_point.is_empty() && !self.is_swap
    }

    pub fn to_block_device(&self) -> crate::backend::mounts::BlockDevice {
        let is_win = matches!(
            self.fs_type.to_lowercase().as_str(),
            "ntfs" | "ntfs-3g" | "exfat" | "vfat" | "fat32" | "fat"
        );
        crate::backend::mounts::BlockDevice {
            name: self.name.clone(),
            device: self.device.clone(),
            size: format_bytes_short(self.size_bytes),
            fs_type: self.fs_type.clone(),
            label: self.label.clone(),
            mount_point: if self.is_mounted() {
                Some(self.mount_point.clone())
            } else {
                None
            },
            is_mounted: self.is_mounted(),
            is_removable: self.removable,
            is_system: self.is_system,
            model: self.model.clone(),
            part_label: self.part_label.clone(),
            uuid: self.uuid.clone(),
            is_windows: is_win,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PhysicalDiskInfo {
    pub name: String,
    pub device: String,
    pub model: String,
    pub transport: String,
    pub part_table: String,
    pub size_bytes: u64,
    pub removable: bool,
    pub partitions: Vec<PartitionInfo>,
    pub unallocated_bytes: u64,
}

pub fn format_bytes_short(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB", "PB"];
    let mut b = bytes as f64;
    let mut idx = 0;
    while b >= 1024.0 && idx + 1 < UNITS.len() {
        b /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{} B", bytes)
    } else if b >= 100.0 {
        format!("{:.0} {}", b, UNITS[idx])
    } else {
        format!("{:.1} {}", b, UNITS[idx])
    }
}

fn df_usage_map() -> HashMap<String, (u64, u64, u64)> {
    let mut map = HashMap::new();
    let Ok(out) = Command::new("df")
        .args(["-B1", "-P"])
        .output()
    else {
        return map;
    };
    if !out.status.success() {
        return map;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 6 {
            let src = cols[0];
            let tot = cols[1].parse::<u64>().unwrap_or(0);
            let used = cols[2].parse::<u64>().unwrap_or(0);
            let avail = cols[3].parse::<u64>().unwrap_or(0);
            let mp = cols[5..].join(" ");
            if !src.is_empty() {
                map.insert(src.to_string(), (tot, used, avail));
            }
            if !mp.is_empty() {
                map.insert(mp, (tot, used, avail));
            }
        }
    }
    map
}

fn is_system_mount(mp: &str, is_swap: bool) -> bool {
    if is_swap {
        return true;
    }
    matches!(mp, "/" | "/boot" | "/boot/efi" | "/efi" | "/usr" | "/var")
        || mp.starts_with("/boot/")
        || mp.starts_with("/sys")
        || mp.starts_with("/proc")
}

fn parse_u64_json(val: &serde_json::Value) -> u64 {
    match val {
        serde_json::Value::Number(n) => n.as_u64().unwrap_or(0),
        serde_json::Value::String(s) => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

fn parse_bool_json(val: &serde_json::Value) -> bool {
    match val {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Number(n) => n.as_u64().unwrap_or(0) != 0,
        serde_json::Value::String(s) => {
            let l = s.trim().to_lowercase();
            l == "1" || l == "true"
        }
        _ => false,
    }
}

fn collect_partition_nodes(
    node: &serde_json::Value,
    parent_disk: &str,
    parent_model: &str,
    parent_tran: &str,
    parent_rm: bool,
    df_map: &HashMap<String, (u64, u64, u64)>,
    out: &mut Vec<PartitionInfo>,
) {
    let typ = node["type"].as_str().unwrap_or("").to_lowercase();
    let name = node["name"].as_str().unwrap_or("").to_string();
    let device = node["path"]
        .as_str()
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("/dev/{}", name));
    let fs_type = node["fstype"].as_str().unwrap_or("").trim().to_string();
    let label = node["label"].as_str().unwrap_or("").trim().to_string();
    let part_label = node["partlabel"].as_str().unwrap_or("").trim().to_string();
    let uuid = node["uuid"].as_str().unwrap_or("").trim().to_string();
    let ro = parse_bool_json(&node["ro"]);
    let size_bytes = parse_u64_json(&node["size"]);

    let mut all_mps: Vec<String> = Vec::new();
    if let Some(m) = node["mountpoint"].as_str() {
        let t = m.trim();
        if !t.is_empty() {
            all_mps.push(t.to_string());
        }
    }
    if let Some(arr) = node["mountpoints"].as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                let t = s.trim();
                if !t.is_empty() && !all_mps.iter().any(|x| x == t) {
                    all_mps.push(t.to_string());
                }
            }
        }
    }
    let mp_prio = |m: &str| -> (u8, usize) {
        let p = if m == "/" {
            0
        } else if m.starts_with("/run/media/") || m.starts_with("/media/") || m.starts_with("/mnt/") {
            1
        } else if m == "/home" {
            2
        } else if m.starts_with("/boot") || m == "/efi" {
            3
        } else if m == "[SWAP]" {
            5
        } else {
            4
        };
        (p, m.len())
    };
    let mp = all_mps
        .into_iter()
        .min_by_key(|m| mp_prio(m))
        .unwrap_or_default();
    let is_swap = mp == "[SWAP]" || fs_type.eq_ignore_ascii_case("swap");
    let clean_mp = if mp == "[SWAP]" { String::new() } else { mp };

    if typ == "part" || typ == "crypt" || typ == "lvm" {
        let mut used = parse_u64_json(&node["fsused"]);
        let mut total = parse_u64_json(&node["fssize"]).max(size_bytes);
        if used == 0 && !clean_mp.is_empty() {
            if let Some(&(df_tot, df_used, df_avail)) = df_map.get(&clean_mp).or_else(|| df_map.get(&device)) {
                used = df_used;
                if df_tot > 0 {
                    total = df_tot;
                }
                let used_pct = if total > 0 {
                    (used as f64 / total as f64).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                out.push(PartitionInfo {
                    name,
                    device,
                    parent_disk: parent_disk.to_string(),
                    size_bytes,
                    used_bytes: used,
                    avail_bytes: df_avail,
                    used_pct,
                    fs_type,
                    label,
                    part_label,
                    mount_point: clean_mp.clone(),
                    uuid,
                    read_only: ro,
                    is_system: is_system_mount(&clean_mp, is_swap),
                    is_swap,
                    removable: parent_rm || parse_bool_json(&node["rm"]),
                    model: parent_model.to_string(),
                    transport: parent_tran.to_string(),
                });
            } else {
                let used_pct = 0.0;
                out.push(PartitionInfo {
                    name,
                    device,
                    parent_disk: parent_disk.to_string(),
                    size_bytes,
                    used_bytes: 0,
                    avail_bytes: size_bytes,
                    used_pct,
                    fs_type,
                    label,
                    part_label,
                    mount_point: clean_mp.clone(),
                    uuid,
                    read_only: ro,
                    is_system: is_system_mount(&clean_mp, is_swap),
                    is_swap,
                    removable: parent_rm || parse_bool_json(&node["rm"]),
                    model: parent_model.to_string(),
                    transport: parent_tran.to_string(),
                });
            }
        } else {
            let avail = total.saturating_sub(used);
            let used_pct = if total > 0 && used > 0 {
                (used as f64 / total as f64).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            out.push(PartitionInfo {
                name,
                device,
                parent_disk: parent_disk.to_string(),
                size_bytes,
                used_bytes: used,
                avail_bytes: avail,
                used_pct,
                fs_type,
                label,
                part_label,
                mount_point: clean_mp.clone(),
                uuid,
                read_only: ro,
                is_system: is_system_mount(&clean_mp, is_swap),
                is_swap,
                removable: parent_rm || parse_bool_json(&node["rm"]),
                model: parent_model.to_string(),
                transport: parent_tran.to_string(),
            });
        }
    }

    if let Some(children) = node["children"].as_array() {
        for ch in children {
            collect_partition_nodes(ch, parent_disk, parent_model, parent_tran, parent_rm, df_map, out);
        }
    }
}

pub fn parse_lsblk_physical_disks_with_df(
    json_str: &str,
    df_map: &HashMap<String, (u64, u64, u64)>,
) -> Vec<PhysicalDiskInfo> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(devs) = val["blockdevices"].as_array() else {
        return Vec::new();
    };

    let mut disks = Vec::new();
    for dev in devs {
        let typ = dev["type"].as_str().unwrap_or("").to_lowercase();
        let name = dev["name"].as_str().unwrap_or("").to_string();
        if typ != "disk" || name.starts_with("loop") || name.starts_with("zram") || name.starts_with("ram") {
            continue;
        }
        let device = dev["path"]
            .as_str()
            .map(str::to_string)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("/dev/{}", name));
        let size_bytes = parse_u64_json(&dev["size"]);
        if size_bytes == 0 {
            continue;
        }
        let model = dev["model"].as_str().unwrap_or("").trim().to_string();
        let tran_raw = dev["tran"].as_str().unwrap_or("").trim().to_string();
        let transport = if !tran_raw.is_empty() {
            tran_raw.to_uppercase()
        } else if name.starts_with("nvme") {
            "NVME".to_string()
        } else {
            "SATA/BLK".to_string()
        };
        let part_table = dev["pttype"].as_str().unwrap_or("").trim().to_uppercase();
        let removable = parse_bool_json(&dev["rm"]) || transport == "USB";

        let mut partitions = Vec::new();
        if let Some(children) = dev["children"].as_array() {
            for ch in children {
                collect_partition_nodes(ch, &name, &model, &transport, removable, df_map, &mut partitions);
            }
        }
        // Raw unpartitioned disk formatted directly (e.g. USB superfloppy)
        let direct_fs = dev["fstype"].as_str().unwrap_or("").trim();
        if partitions.is_empty() && !direct_fs.is_empty() {
            let mut fake = dev.clone();
            fake["type"] = serde_json::Value::String("part".into());
            collect_partition_nodes(&fake, &name, &model, &transport, removable, df_map, &mut partitions);
        }

        let allocated: u64 = partitions.iter().map(|p| p.size_bytes).sum();
        let unallocated_bytes = size_bytes.saturating_sub(allocated);

        disks.push(PhysicalDiskInfo {
            name,
            device,
            model,
            transport,
            part_table,
            size_bytes,
            removable,
            partitions,
            unallocated_bytes,
        });
    }
    disks
}

pub fn list_physical_disks_with_partitions() -> Vec<PhysicalDiskInfo> {
    let out = Command::new("lsblk")
        .args([
            "-J",
            "-b",
            "-o",
            "NAME,KNAME,PKNAME,PATH,TYPE,SIZE,FSTYPE,LABEL,PARTLABEL,MOUNTPOINT,MOUNTPOINTS,MODEL,TRAN,RM,UUID,PTTYPE,RO,FSSIZE,FSUSED",
        ])
        .output();
    let Ok(o) = out else {
        return Vec::new();
    };
    if !o.status.success() {
        return Vec::new();
    }
    let json_str = String::from_utf8_lossy(&o.stdout);
    let df_map = df_usage_map();
    parse_lsblk_physical_disks_with_df(&json_str, &df_map)
}

fn tool_exists(bin: &str) -> bool {
    Path::new(&format!("/usr/bin/{}", bin)).exists()
        || Path::new(&format!("/usr/sbin/{}", bin)).exists()
        || Command::new("which")
            .arg(bin)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
}

fn run_privileged_cmd(args: &[&str], password: Option<&str>) -> Result<String, String> {
    let eff_pw = password
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .or_else(crate::backend::fs_ops::get_root_password);

    if let Some(pw) = eff_pw {
        let mut child = Command::new("sudo")
            .arg("-S")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("sudo başlatılamadı: {}", e))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(format!("{}\n", pw).as_bytes());
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        let l = stderr.to_lowercase();
        if l.contains("incorrect password") || l.contains("authentication failure") || l.contains("sorry, try again") {
            crate::backend::fs_ops::clear_root_password();
            return Err("WRONG_PASSWORD".into());
        }
        let combined = format!("{}\n{}", stdout.trim(), stderr.trim()).trim().to_string();
        if out.status.success() {
            crate::backend::fs_ops::set_root_password(pw);
            return Ok(combined);
        }
        return Err(combined);
    }

    // Passwordless sudo veya pkexec
    if let Ok(out) = Command::new("sudo").arg("-n").args(args).output() {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Ok(stdout);
        }
    }

    match Command::new("pkexec").args(args).output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            let combined = format!("{}\n{}", stdout.trim(), stderr.trim()).trim().to_string();
            if out.status.success() {
                Ok(combined)
            } else if stderr.contains("dismissed") || out.status.code() == Some(126) || out.status.code() == Some(127) {
                Err(format!("PASSWORD_REQUIRED|Yetkilendirme iptal edildi veya pkexec şifre istedi: {}", combined))
            } else {
                Err(combined)
            }
        }
        Err(e) => Err(format!("PASSWORD_REQUIRED|pkexec/sudo gerekiyor: {}", e)),
    }
}

pub fn check_or_repair_fs(
    part_device: &str,
    fs_type: &str,
    mount_point: &str,
    repair: bool,
    password: Option<&str>,
) -> (bool, String) {
    let fs_l = fs_type.trim().to_lowercase();
    if is_system_mount(mount_point, false) && repair {
        return (
            false,
            format!("Güvenlik Kilidi: '{}' sistem bölümü çalışırken onarılamaz. Salt-okunur 'Denetle' çalıştırın veya Live USB kullanın.", mount_point),
        );
    }

    if repair && !mount_point.is_empty() && mount_point != "[SWAP]" {
        if let Err(e) = run_privileged_cmd(&["umount", part_device], password) {
            return (false, format!("Onarım öncesi bölüm ayrılamadı ({}): {}", part_device, e));
        }
    }

    let args: Vec<&str> = match fs_l.as_str() {
        "ntfs" | "ntfs-3g" => {
            if !tool_exists("ntfsfix") {
                return (
                    false,
                    "ntfs-3g (ntfsfix) sistemde bulunamadı.\nKurulum: sudo pacman -S ntfs-3g".into(),
                );
            }
            if repair {
                vec!["ntfsfix", "-d", part_device]
            } else {
                vec!["ntfsfix", "-n", part_device]
            }
        }
        "ext2" | "ext3" | "ext4" => {
            if repair {
                vec!["e2fsck", "-p", "-f", part_device]
            } else {
                vec!["e2fsck", "-n", "-f", part_device]
            }
        }
        "vfat" | "fat32" | "fat" => {
            if repair {
                vec!["fsck.vfat", "-a", part_device]
            } else {
                vec!["fsck.vfat", "-n", part_device]
            }
        }
        "exfat" => {
            if !tool_exists("fsck.exfat") {
                return (
                    false,
                    "exfatprogs (fsck.exfat) sistemde bulunamadı.\nKurulum: sudo pacman -S exfatprogs".into(),
                );
            }
            if repair {
                vec!["fsck.exfat", "-r", part_device]
            } else {
                vec!["fsck.exfat", "-n", part_device]
            }
        }
        "btrfs" => {
            if repair {
                return (
                    false,
                    "Btrfs onarımı (btrfs check --repair) yüksek risklidir; yalnızca kurtarma ortamında manuel çalıştırılmalıdır. Salt-okunur 'Denetle' güvenli kontrol sağlar.".into(),
                );
            }
            vec!["btrfs", "check", "--readonly", part_device]
        }
        _ => {
            return (
                false,
                format!("'{}' dosya sistemi için otomatik denetim/onarım tanımlı değil.", fs_type),
            );
        }
    };

    match run_privileged_cmd(&args, password) {
        Ok(out) => (true, if out.is_empty() { format!("{} işlemi sorunsuz tamamlandı.", args[0]) } else { out }),
        Err(e) => (false, e),
    }
}

pub fn validate_format_safety(part_device: &str, mount_point: &str, confirm_text: &str) -> Result<(), String> {
    if !part_device.starts_with("/dev/") || part_device.len() < 7 {
        return Err("Geçersiz aygıt yolu.".into());
    }
    if confirm_text.trim() != "FORMAT" {
        return Err("Onay kutusuna tam olarak 'FORMAT' yazmalısınız.".into());
    }
    if is_system_mount(mount_point, false) || mount_point == "/home" {
        return Err(format!("Güvenlik Kilidi: Sistem/Home bölümü ({}) biçimlendirilemez!", mount_point));
    }
    Ok(())
}

fn run_mkfs_on_device(
    part_device: &str,
    fs_type: &str,
    label: &str,
    password: Option<&str>,
) -> Result<String, String> {
    let clean_label = label.trim();
    match fs_type.trim().to_lowercase().as_str() {
        "ext4" => {
            if clean_label.is_empty() {
                run_privileged_cmd(&["mkfs.ext4", "-F", part_device], password)
            } else {
                run_privileged_cmd(&["mkfs.ext4", "-F", "-L", clean_label, part_device], password)
            }
        }
        "btrfs" => {
            if !tool_exists("mkfs.btrfs") {
                return Err("btrfs-progs kurulu değil (sudo pacman -S btrfs-progs).".into());
            }
            if clean_label.is_empty() {
                run_privileged_cmd(&["mkfs.btrfs", "-f", part_device], password)
            } else {
                run_privileged_cmd(&["mkfs.btrfs", "-f", "-L", clean_label, part_device], password)
            }
        }
        "exfat" => {
            if !tool_exists("mkfs.exfat") {
                return Err("exfatprogs kurulu değil (sudo pacman -S exfatprogs).".into());
            }
            if clean_label.is_empty() {
                run_privileged_cmd(&["mkfs.exfat", part_device], password)
            } else {
                run_privileged_cmd(&["mkfs.exfat", "-L", clean_label, part_device], password)
            }
        }
        "fat32" | "vfat" => {
            if !tool_exists("mkfs.vfat") {
                return Err("dosfstools kurulu değil (sudo pacman -S dosfstools).".into());
            }
            if clean_label.is_empty() {
                run_privileged_cmd(&["mkfs.vfat", "-F", "32", part_device], password)
            } else {
                let short_lbl: String = clean_label.chars().take(11).collect();
                run_privileged_cmd(&["mkfs.vfat", "-F", "32", "-n", &short_lbl, part_device], password)
            }
        }
        "ntfs" => {
            if !tool_exists("mkfs.ntfs") {
                return Err("ntfs-3g kurulu değil (sudo pacman -S ntfs-3g).".into());
            }
            if clean_label.is_empty() {
                run_privileged_cmd(&["mkfs.ntfs", "-f", "-F", part_device], password)
            } else {
                run_privileged_cmd(&["mkfs.ntfs", "-f", "-F", "-L", clean_label, part_device], password)
            }
        }
        other => Err(format!("Desteklenmeyen dosya sistemi: {}", other)),
    }
}

pub fn format_partition(
    part_device: &str,
    fs_type: &str,
    label: &str,
    mount_point: &str,
    confirm_text: &str,
    password: Option<&str>,
) -> (bool, String) {
    if let Err(e) = validate_format_safety(part_device, mount_point, confirm_text) {
        return (false, e);
    }

    if !mount_point.is_empty() && mount_point != "[SWAP]" {
        if let Err(e) = run_privileged_cmd(&["umount", part_device], password) {
            return (false, format!("Biçimlendirme öncesi ayrılamadı: {}", e));
        }
    }

    match run_mkfs_on_device(part_device, fs_type, label, password) {
        Ok(out) => (
            true,
            format!("✓ {} bölümü {} olarak biçimlendirildi.\n{}", part_device, fs_type, out.trim()),
        ),
        Err(e) => (false, e),
    }
}

pub fn probe_recovery_tools(part_device: &str, mount_point: &str, fs_type: &str) -> (bool, String) {
    let mut report = String::new();
    report.push_str(&format!(
        "Veri Kurtarma Raporu — {} ({})\n",
        part_device,
        if fs_type.is_empty() { "bilinmiyor" } else { fs_type }
    ));
    report.push_str("────────────────────────────────────────────\n");

    let tools = [
        ("testdisk", "Kayıp bölüm tablosu ve silinmiş NTFS/FAT/ext4 dosyalarını kurtarma"),
        ("photorec", "Tüm dosya sistemlerinden imza tabanlı fotoğraf/belge kurtarma"),
        ("ddrescue", "Bozuk sektörlü disklerden güvenli imaj alma"),
        ("extundelete", "ext3/ext4 bölümlerden silinmiş dosya kurtarma"),
        ("btrfs", "btrfs restore / alt birim kurtarma"),
    ];
    let mut missing = Vec::new();
    for (bin, desc) in tools {
        if tool_exists(bin) {
            report.push_str(&format!("✓ {:<12} — Kurulu ({})\n", bin, desc));
        } else {
            report.push_str(&format!("✗ {:<12} — Kurulu değil ({})\n", bin, desc));
            missing.push(bin);
        }
    }

    if !mount_point.is_empty() {
        let lost_found = Path::new(mount_point).join("lost+found");
        if lost_found.exists() {
            let cnt = std::fs::read_dir(&lost_found).map(|rd| rd.count()).unwrap_or(0);
            report.push_str(&format!("\n• {}: {} kurtarılmış parça tespit edildi.\n", lost_found.display(), cnt));
        }
        let snaps = Path::new(mount_point).join(".snapshots");
        if snaps.exists() {
            let cnt = std::fs::read_dir(&snaps).map(|rd| rd.count()).unwrap_or(0);
            report.push_str(&format!("• {}: {} anlık görüntü (snapshot) mevcut.\n", snaps.display(), cnt));
        }
    }

    report.push_str("\nÖnerilen Adımlar:\n");
    report.push_str("1. Silinen dosyalar üzerine yeni veri yazılmaması için diski Salt-Okunur (RO) tutun.\n");
    if tool_exists("testdisk") {
        report.push_str(&format!("2. Bölüm/dosya kurtarma:  sudo testdisk {}\n", part_device));
    }
    if tool_exists("photorec") {
        report.push_str(&format!("3. Dosya oyma (PhotoRec): sudo photorec {}\n", part_device));
    }
    if !missing.is_empty() {
        report.push_str(&format!(
            "\nEksik araçları kurmak için (Arch): sudo pacman -S testdisk ddrescue\n",
        ));
    }
    (true, report)
}

// ── Tembel / İsteğe Bağlı SMART Sıcaklık & Aşınma Telemetrisi ────────────────

#[derive(Debug, Clone, Default)]
pub struct SmartTelemetry {
    pub disk_device: String,
    pub model: String,
    pub health_passed: bool,
    pub temp_c: Option<i32>,
    pub wear_used_pct: Option<u8>,
    pub power_on_hours: Option<u64>,
    pub raw_report: String,
}

impl SmartTelemetry {
    pub fn remaining_life_pct(&self) -> Option<u8> {
        self.wear_used_pct.map(|u| 100u8.saturating_sub(u.min(100)))
    }

    pub fn badge_text(&self) -> String {
        let mut parts = Vec::new();
        if let Some(t) = self.temp_c {
            parts.push(format!("{}°C", t));
        }
        if let Some(rem) = self.remaining_life_pct() {
            parts.push(format!("%{} Ömür", rem));
        }
        if !self.health_passed {
            parts.push("SMART Uyarı!".to_string());
        } else if parts.is_empty() {
            parts.push("Sağlık: İyi".to_string());
        }
        parts.join(" · ")
    }
}

pub fn parse_smartctl_telemetry(disk_device: &str, output: &str) -> SmartTelemetry {
    let mut tel = SmartTelemetry {
        disk_device: disk_device.to_string(),
        health_passed: true,
        raw_report: output.trim().to_string(),
        ..Default::default()
    };

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_lowercase();

        if let Some(rest) = line.strip_prefix("Model Number:")
            .or_else(|| line.strip_prefix("Device Model:"))
            .or_else(|| line.strip_prefix("Product:"))
        {
            if tel.model.is_empty() {
                tel.model = rest.trim().to_string();
            }
        }

        if lower.contains("overall-health") || lower.contains("smart health status") {
            if lower.contains("failed") || lower.contains("critical") {
                tel.health_passed = false;
            }
        }

        // NVMe fields
        if lower.starts_with("temperature:") && !lower.contains("sensor") {
            let num: String = line.chars().skip_while(|c| !c.is_ascii_digit() && *c != '-')
                .take_while(|c| c.is_ascii_digit() || *c == '-')
                .collect();
            if let Ok(t) = num.parse::<i32>() {
                tel.temp_c = Some(t);
            }
        } else if lower.starts_with("percentage used:") {
            let digits: String = line.chars().filter(|c| c.is_ascii_digit()).collect();
            if let Ok(pct) = digits.parse::<u16>() {
                tel.wear_used_pct = Some(pct.min(100) as u8);
            }
        } else if lower.starts_with("power on hours:") {
            let digits: String = line.chars().filter(|c| c.is_ascii_digit()).collect();
            if let Ok(hrs) = digits.parse::<u64>() {
                tel.power_on_hours = Some(hrs);
            }
        }

        // SATA ATA attribute table: ID# ATTRIBUTE_NAME FLAG VALUE WORST THRESH ... RAW_VALUE
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 10 {
            if let Ok(id) = cols[0].parse::<u32>() {
                let raw_first = cols[9]
                    .split(&['(', '/', ' ', '-'][..])
                    .next()
                    .unwrap_or("");
                match id {
                    194 | 190 => {
                        if tel.temp_c.is_none() {
                            if let Ok(t) = raw_first.parse::<i32>() {
                                if (-10..=120).contains(&t) {
                                    tel.temp_c = Some(t);
                                }
                            }
                        }
                    }
                    177 | 231 | 233 => {
                        if tel.wear_used_pct.is_none() {
                            // Normalized VALUE (col[3]) represents remaining wear life 0..=100
                            if let Ok(val) = cols[3].parse::<u16>() {
                                if val <= 100 {
                                    tel.wear_used_pct = Some((100 - val) as u8);
                                }
                            }
                        }
                    }
                    9 => {
                        if tel.power_on_hours.is_none() {
                            if let Ok(h) = raw_first.parse::<u64>() {
                                tel.power_on_hours = Some(h);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    tel
}

pub fn probe_smart_telemetry(disk_device: &str, password: Option<&str>) -> Result<SmartTelemetry, String> {
    if !tool_exists("smartctl") {
        return Err(
            "smartctl (smartmontools) sistemde kurulu değil.\nKurulum: sudo pacman -S smartmontools"
                .into(),
        );
    }
    let output = match run_privileged_cmd(&["smartctl", "-H", "-A", "-i", disk_device], password) {
        Ok(out) => out,
        Err(e) => {
            if e.contains("SMART") || e.contains("Temperature") || e.contains("Model") {
                e
            } else {
                return Err(e);
            }
        }
    };
    Ok(parse_smartctl_telemetry(disk_device, &output))
}

// ── Seçici /etc/fstab Kalıcı Otomatik Bağlama (nofail) ───────────────────────

pub const FSTAB_MARKER: &str = "# arch-explorer-automount";

pub fn parse_fstab_automount_uuids(fstab_text: &str) -> HashSet<String> {
    let mut set = HashSet::new();
    for line in fstab_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || !trimmed.contains(FSTAB_MARKER) {
            continue;
        }
        if let Some(first_col) = trimmed.split_whitespace().next() {
            if let Some(uuid) = first_col.strip_prefix("UUID=") {
                let clean = uuid.trim().trim_matches('"');
                if !clean.is_empty() {
                    set.insert(clean.to_string());
                }
            }
        }
    }
    set
}

pub fn read_fstab_automount_uuids() -> HashSet<String> {
    std::fs::read_to_string("/etc/fstab")
        .map(|s| parse_fstab_automount_uuids(&s))
        .unwrap_or_default()
}

pub fn fstab_mount_path(label: &str, device: &str) -> String {
    let raw = if !label.trim().is_empty() && label.trim() != "." {
        label.trim()
    } else {
        device.rsplit('/').next().unwrap_or("disk")
    };
    let mut slug: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if slug.trim_matches('_').is_empty() {
        slug = "disk".to_string();
    }
    format!("/mnt/aex_{}", slug)
}

pub fn build_fstab_automount_line(uuid: &str, mount_point: &str, fs_type: &str) -> String {
    let fs_lower = fs_type.trim().to_lowercase();
    let fs_clean = match fs_lower.as_str() {
        "ntfs" => "ntfs3",
        "fat" | "fat32" => "vfat",
        "" => "auto",
        other => other,
    };
    format!(
        "UUID={}  {}  {}  defaults,nofail,x-systemd.device-timeout=5s  0  2  {}",
        uuid.trim(),
        mount_point.trim(),
        fs_clean,
        FSTAB_MARKER
    )
}

pub fn update_fstab_content(
    original: &str,
    uuid: &str,
    part_device: &str,
    new_line: Option<&str>,
) -> String {
    let mut lines: Vec<String> = original
        .lines()
        .filter(|line| {
            let t = line.trim();
            if !t.contains(FSTAB_MARKER) {
                return true;
            }
            let first = t.split_whitespace().next().unwrap_or("");
            let matches_uuid = !uuid.is_empty() && first == format!("UUID={}", uuid);
            let matches_dev = !part_device.is_empty() && first == part_device;
            !(matches_uuid || matches_dev)
        })
        .map(|s| s.to_string())
        .collect();
    if let Some(line) = new_line {
        lines.push(line.to_string());
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn shell_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn toggle_fstab_automount(
    part_device: &str,
    uuid: &str,
    fs_type: &str,
    label: &str,
    mount_point: &str,
    enable: bool,
    password: Option<&str>,
) -> (bool, String, bool) {
    if uuid.trim().is_empty() {
        return (false, format!("{} için UUID bilgisi bulunamadı.", part_device), false);
    }
    if is_system_mount(mount_point, false) || mount_point == "/home" {
        return (false, format!("Güvenlik Kilidi: {} sistem bölümü değiştirilemez.", mount_point), false);
    }
    let current = match std::fs::read_to_string("/etc/fstab") {
        Ok(s) => s,
        Err(e) => return (false, format!("/etc/fstab okunamadı: {}", e), false),
    };

    let target_mnt = fstab_mount_path(label, part_device);
    let new_line = if enable {
        Some(build_fstab_automount_line(uuid, &target_mnt, fs_type))
    } else {
        None
    };
    let updated = update_fstab_content(&current, uuid, part_device, new_line.as_deref());

    let cmd_script = if enable {
        format!(
            "mkdir -p {} && printf '%s' {} > /etc/fstab",
            shell_single_quote(&target_mnt),
            shell_single_quote(&updated)
        )
    } else {
        format!("printf '%s' {} > /etc/fstab", shell_single_quote(&updated))
    };

    match run_privileged_cmd(&["sh", "-c", &cmd_script], password) {
        Ok(_) => {
            let msg = if enable {
                format!("✓ Açılışta otomatik bağlama etkinleştirildi ({} → {}, nofail).", part_device, target_mnt)
            } else {
                format!("✓ {} için otomatik bağlama fstab'dan kaldırıldı.", part_device)
            };
            (true, msg, enable)
        }
        Err(e) => (false, e, !enable),
    }
}

// ── Btrfs Alt Birim (Subvolume) & Snapshot Yönetimi ──────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BtrfsSubvolEntry {
    pub id: u64,
    pub gen_num: u64,
    pub top_level: u64,
    pub path: String,
    pub is_snapshot: bool,
}

pub fn parse_btrfs_subvolumes(output: &str) -> Vec<BtrfsSubvolEntry> {
    let mut entries = Vec::new();
    for line in output.lines() {
        let t = line.trim();
        // Format: ID 256 gen 12345 top level 5 path @home
        if !t.starts_with("ID ") {
            continue;
        }
        let Some((_, path_part)) = t.split_once(" path ") else {
            continue;
        };
        let toks: Vec<&str> = t.split_whitespace().collect();
        if toks.len() < 8 {
            continue;
        }
        let id = toks[1].parse::<u64>().unwrap_or(0);
        let gen_num = toks[3].parse::<u64>().unwrap_or(0);
        let top_level = toks[6].parse::<u64>().unwrap_or(0);
        let path = path_part.trim().to_string();
        let lower = path.to_lowercase();
        let is_snapshot = lower.contains("snapshot") || lower.contains(".snapshots") || lower.starts_with("@snap");
        entries.push(BtrfsSubvolEntry {
            id,
            gen_num,
            top_level,
            path,
            is_snapshot,
        });
    }
    entries
}

pub fn list_btrfs_subvolumes(mount_point: &str, password: Option<&str>) -> Result<Vec<BtrfsSubvolEntry>, String> {
    if !tool_exists("btrfs") {
        return Err("btrfs-progs kurulu değil (sudo pacman -S btrfs-progs).".into());
    }
    if mount_point.is_empty() || !Path::new(mount_point).exists() {
        return Err("Btrfs bölümü önce bağlanmalıdır.".into());
    }
    if let Ok(out) = Command::new("btrfs").args(["subvolume", "list", mount_point]).output() {
        if out.status.success() {
            return Ok(parse_btrfs_subvolumes(&String::from_utf8_lossy(&out.stdout)));
        }
    }
    let out = run_privileged_cmd(&["btrfs", "subvolume", "list", mount_point], password)?;
    Ok(parse_btrfs_subvolumes(&out))
}

pub fn create_btrfs_readonly_snapshot(
    mount_point: &str,
    snapshot_name: &str,
    password: Option<&str>,
) -> Result<String, String> {
    if !tool_exists("btrfs") {
        return Err("btrfs-progs kurulu değil.".into());
    }
    let clean = snapshot_name.trim();
    if clean.is_empty()
        || clean.contains('/')
        || clean.contains('\\')
        || clean.contains("..")
        || clean.chars().any(|c| c.is_whitespace())
    {
        return Err("Geçerli bir snapshot adı girin (boşluk, / veya .. içermemeli).".into());
    }
    let base_dir = format!("{}/.arch_explorer_snapshots", mount_point.trim_end_matches('/'));
    let dest = format!("{}/{}", base_dir, clean);
    let script = format!(
        "mkdir -p {} && btrfs subvolume snapshot -r {} {}",
        shell_single_quote(&base_dir),
        shell_single_quote(mount_point),
        shell_single_quote(&dest),
    );
    run_privileged_cmd(&["sh", "-c", &script], password)?;
    Ok(dest)
}

pub fn delete_btrfs_snapshot(
    mount_point: &str,
    subvol_path: &str,
    password: Option<&str>,
) -> Result<String, String> {
    let trimmed = subvol_path.trim().trim_start_matches('/');
    if trimmed.is_empty()
        || matches!(trimmed, "@" | "@home" | "@var" | "@log" | "@pkg" | ".snapshots")
    {
        return Err(format!("Güvenlik Kilidi: Ana alt birim '{}' silinemez!", trimmed));
    }
    let lower = trimmed.to_lowercase();
    if !lower.contains("snapshot") && !lower.contains(".snapshots") && !lower.starts_with("@snap") {
        return Err("Güvenlik Kilidi: Yalnızca anlık görüntü (snapshot) alt birimleri buradan silinebilir.".into());
    }
    let full = format!("{}/{}", mount_point.trim_end_matches('/'), trimmed);
    run_privileged_cmd(&["btrfs", "subvolume", "delete", &full], password)?;
    Ok(full)
}

// ── Bölüm Oluşturma / Yeniden Boyutlandırma (parted) & ISO → USB Yazıcı ──────

pub fn parse_partition_number(part_device: &str) -> Option<u32> {
    let base = part_device.rsplit('/').next()?;
    let rev_digits: String = base.chars().rev().take_while(|c| c.is_ascii_digit()).collect();
    if rev_digits.is_empty() {
        return None;
    }
    let digits: String = rev_digits.chars().rev().collect();
    digits.parse::<u32>().ok().filter(|&n| n > 0)
}

pub fn validate_create_partition_safety(
    disk_device: &str,
    unalloc_bytes: u64,
    size_mb: u64,
    fs_type: &str,
    confirm_text: &str,
) -> Result<(), String> {
    if !disk_device.starts_with("/dev/") || disk_device.len() < 7 {
        return Err("Geçersiz disk aygıt yolu.".into());
    }
    if confirm_text.trim() != "UYGULA" {
        return Err("Onay için tam olarak 'UYGULA' yazmalısınız.".into());
    }
    if size_mb < 32 {
        return Err("Bölüm boyutu en az 32 MiB olmalıdır.".into());
    }
    let max_mb = (unalloc_bytes / (1024 * 1024)).saturating_add(4);
    if size_mb > max_mb {
        return Err(format!("İstenen boyut ({} MiB), ayrılmamış alandan ({} MiB) büyük.", size_mb, max_mb));
    }
    let fs_ok = matches!(
        fs_type.trim().to_lowercase().as_str(),
        "ext4" | "btrfs" | "ntfs" | "exfat" | "fat32" | "vfat"
    );
    if !fs_ok {
        return Err(format!("Desteklenmeyen dosya sistemi: {}", fs_type));
    }
    Ok(())
}

fn find_parted_free_tail_mb(parted_out: &str) -> Option<(u64, u64)> {
    let mut best: Option<(u64, u64)> = None;
    for line in parted_out.lines() {
        if !line.trim_end_matches(';').ends_with(":free") && !line.contains(":free;") {
            continue;
        }
        let cols: Vec<&str> = line.split(':').collect();
        if cols.len() >= 4 {
            let start = cols[1].trim_end_matches("MiB").parse::<f64>().ok()?;
            let end = cols[2].trim_end_matches("MiB").parse::<f64>().ok()?;
            let span = (end - start).max(0.0) as u64;
            if span >= 32 {
                best = Some(((start.ceil() as u64).max(1), end.floor() as u64));
            }
        }
    }
    best
}

pub fn create_partition_and_format(
    disk_device: &str,
    unalloc_bytes: u64,
    size_mb: u64,
    fs_type: &str,
    label: &str,
    confirm_text: &str,
    password: Option<&str>,
) -> (bool, String) {
    if !tool_exists("parted") {
        return (false, "parted sistemde kurulu değil (sudo pacman -S parted).".into());
    }
    if let Err(e) = validate_create_partition_safety(disk_device, unalloc_bytes, size_mb, fs_type, confirm_text) {
        return (false, e);
    }

    let before_disks = list_physical_disks_with_partitions();
    let existing_parts: HashSet<String> = before_disks
        .iter()
        .find(|d| d.device == disk_device)
        .map(|d| d.partitions.iter().map(|p| p.device.clone()).collect())
        .unwrap_or_default();

    let free_info = match run_privileged_cmd(&["parted", "-sm", disk_device, "unit", "MiB", "print", "free"], password) {
        Ok(out) => out,
        Err(e) => return (false, format!("Disk bölüm tablosu okunamadı: {}", e)),
    };
    let Some((start_mb, avail_end_mb)) = find_parted_free_tail_mb(&free_info) else {
        return (false, "Yeterli bitişik ayrılmamış alan bulunamadı.".into());
    };
    let end_mb = (start_mb.saturating_add(size_mb)).min(avail_end_mb);
    let start_arg = format!("{}MiB", start_mb);
    let end_arg = format!("{}MiB", end_mb);
    let parted_fs = match fs_type.trim().to_lowercase().as_str() {
        "fat32" | "vfat" => "fat32",
        "ntfs" | "exfat" => "ntfs",
        "btrfs" => "btrfs",
        _ => "ext4",
    };

    if let Err(e) = run_privileged_cmd(
        &["parted", "-s", disk_device, "mkpart", "primary", parted_fs, &start_arg, &end_arg],
        password,
    ) {
        return (false, format!("Bölüm oluşturulamadı: {}", e));
    }
    let _ = run_privileged_cmd(&["partprobe", disk_device], password);
    std::thread::sleep(std::time::Duration::from_millis(450));

    let after_disks = list_physical_disks_with_partitions();
    let new_part = after_disks
        .iter()
        .find(|d| d.device == disk_device)
        .and_then(|d| d.partitions.iter().find(|p| !existing_parts.contains(&p.device)))
        .map(|p| p.device.clone());

    let Some(created_dev) = new_part else {
        return (true, format!("Bölüm tablosu güncellendi ancak yeni aygıt adı otomatik algılanamadı ({} Yenile yapın).", disk_device));
    };

    match run_mkfs_on_device(&created_dev, fs_type, label, password) {
        Ok(out) => (
            true,
            format!("✓ Yeni bölüm oluşturuldu ve biçimlendirildi: {} ({}, {} MiB)\n{}", created_dev, fs_type, size_mb, out.trim()),
        ),
        Err(e) => (false, format!("Bölüm {} oluşturuldu ama biçimlendirme hatası: {}", created_dev, e)),
    }
}

pub fn validate_resize_partition_safety(
    part_device: &str,
    mount_point: &str,
    target_mb: u64,
    max_mb: u64,
    confirm_text: &str,
) -> Result<u32, String> {
    if !part_device.starts_with("/dev/") || part_device.len() < 7 {
        return Err("Geçersiz bölüm yolu.".into());
    }
    if confirm_text.trim() != "UYGULA" {
        return Err("Onay için tam olarak 'UYGULA' yazmalısınız.".into());
    }
    if is_system_mount(mount_point, false) || mount_point == "/home" || mount_point == "[SWAP]" {
        return Err(format!("Güvenlik Kilidi: Sistem/Home bölümü ({}) yeniden boyutlandırılamaz.", mount_point));
    }
    let pnum = parse_partition_number(part_device)
        .ok_or_else(|| format!("Bölüm numarası çözümlenemedi: {}", part_device))?;
    if target_mb < 64 {
        return Err("Hedef boyut en az 64 MiB olmalıdır.".into());
    }
    if target_mb > max_mb {
        return Err(format!("Hedef boyut ({} MiB), kullanılabilir disk alanını ({} MiB) aşıyor.", target_mb, max_mb));
    }
    Ok(pnum)
}

fn find_part_range_mb(parted_out: &str, part_num: u32) -> Option<(u64, u64)> {
    let prefix = format!("{}:", part_num);
    for line in parted_out.lines() {
        if !line.starts_with(&prefix) {
            continue;
        }
        let cols: Vec<&str> = line.split(':').collect();
        if cols.len() >= 3 {
            let start = cols[1].trim_end_matches("MiB").parse::<f64>().ok()?;
            let end = cols[2].trim_end_matches("MiB").parse::<f64>().ok()?;
            return Some((start.round() as u64, end.round() as u64));
        }
    }
    None
}

pub fn resize_partition_and_fs(
    disk_device: &str,
    part_device: &str,
    fs_type: &str,
    mount_point: &str,
    current_mb: u64,
    target_mb: u64,
    max_mb: u64,
    confirm_text: &str,
    password: Option<&str>,
) -> (bool, String) {
    if !tool_exists("parted") {
        return (false, "parted kurulu değil (sudo pacman -S parted).".into());
    }
    let part_num = match validate_resize_partition_safety(part_device, mount_point, target_mb, max_mb, confirm_text) {
        Ok(n) => n,
        Err(e) => return (false, e),
    };
    let fs_l = fs_type.trim().to_lowercase();
    if !matches!(fs_l.as_str(), "ext4" | "ext3" | "ext2" | "ntfs" | "btrfs") {
        return (false, format!("{} dosya sistemi otomatik boyutlandırma için desteklenmiyor (ext4/ntfs/btrfs desteklenir).", fs_type));
    }

    if !mount_point.is_empty() && mount_point != "[SWAP]" {
        if let Err(e) = run_privileged_cmd(&["umount", part_device], password) {
            return (false, format!("Boyutlandırma öncesi bölüm ayrılamadı: {}", e));
        }
    }

    let tbl = match run_privileged_cmd(&["parted", "-sm", disk_device, "unit", "MiB", "print"], password) {
        Ok(o) => o,
        Err(e) => return (false, format!("Disk haritası okunamadı: {}", e)),
    };
    let Some((start_mb, _old_end_mb)) = find_part_range_mb(&tbl, part_num) else {
        return (false, format!("Bölüm #{} başlangıç sektörü bulunamadı.", part_num));
    };
    let new_end_arg = format!("{}MiB", start_mb.saturating_add(target_mb));
    let shrink = target_mb < current_mb;
    let part_num_str = part_num.to_string();

    if shrink {
        let size_arg = format!("{}M", target_mb);
        match fs_l.as_str() {
            "ext4" | "ext3" | "ext2" => {
                if let Err(e) = run_privileged_cmd(&["e2fsck", "-fy", part_device], password) {
                    return (false, format!("Dosya sistemi denetimi (e2fsck) başarısız, işlem durduruldu: {}", e));
                }
                if let Err(e) = run_privileged_cmd(&["resize2fs", part_device, &size_arg], password) {
                    return (false, format!("Dosya sistemi küçültülemedi: {}", e));
                }
            }
            "ntfs" => {
                if let Err(e) = run_privileged_cmd(&["ntfsresize", "-f", "-s", &size_arg, part_device], password) {
                    return (false, format!("NTFS küçültülemedi: {}", e));
                }
            }
            _ => return (false, "Btrfs küçültme çevrimdışı modda bu sihirbazda kısıtlıdır; büyütme desteklenir.".into()),
        }
        if let Err(e) = run_privileged_cmd(
            &["parted", "---pretend-input-tty", disk_device, "resizepart", &part_num_str, &new_end_arg],
            password,
        ) {
            let res = run_privileged_cmd(&["parted", "-s", disk_device, "resizepart", &part_num_str, &new_end_arg], password);
            if res.is_err() {
                return (false, format!("Bölüm tablosu küçültülemedi: {}", e));
            }
        }
    } else {
        if let Err(e) = run_privileged_cmd(&["parted", "-s", disk_device, "resizepart", &part_num_str, &new_end_arg], password) {
            return (false, format!("Bölüm genişletilemedi: {}", e));
        }
        let _ = run_privileged_cmd(&["partprobe", disk_device], password);
        std::thread::sleep(std::time::Duration::from_millis(350));
        match fs_l.as_str() {
            "ext4" | "ext3" | "ext2" => {
                let _ = run_privileged_cmd(&["e2fsck", "-fy", part_device], password);
                if let Err(e) = run_privileged_cmd(&["resize2fs", part_device], password) {
                    return (false, format!("Bölüm genişletildi ancak resize2fs başarısız: {}", e));
                }
            }
            "ntfs" => {
                if let Err(e) = run_privileged_cmd(&["ntfsresize", "-f", part_device], password) {
                    return (false, format!("Bölüm genişletildi ancak ntfsresize başarısız: {}", e));
                }
            }
            "btrfs" => {}
            _ => {}
        }
    }
    let _ = run_privileged_cmd(&["partprobe", disk_device], password);
    (true, format!("✓ {} bölümü ~{} MiB boyutuna güncellendi.", part_device, target_mb))
}

pub fn validate_iso_write_safety(
    iso_path: &str,
    disk: &PhysicalDiskInfo,
    confirm_text: &str,
) -> Result<u64, String> {
    if confirm_text.trim() != "YAZ" {
        return Err("Onay kutusuna tam olarak 'YAZ' yazmalısınız.".into());
    }
    if !disk.removable {
        return Err(format!("Güvenlik Kilidi: {} çıkarılabilir (USB) bir sürücü değil! Yalnızca çıkarılabilir USB belleklere ISO yazılabilir.", disk.device));
    }
    if disk.partitions.iter().any(|p| p.is_system || is_system_mount(&p.mount_point, p.is_swap)) {
        return Err(format!("Güvenlik Kilidi: {} üzerinde aktif sistem bölümü var!", disk.device));
    }
    let p = Path::new(iso_path);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ext != "iso" && ext != "img" {
        return Err("Yalnızca .iso veya .img kalıp dosyaları yazdırılabilir.".into());
    }
    let meta = std::fs::metadata(p).map_err(|e| format!("Kalıp dosyası okunamadı: {}", e))?;
    if !meta.is_file() || meta.len() < 1024 * 1024 {
        return Err("Geçersiz veya eksik disk kalıp dosyası.".into());
    }
    if disk.size_bytes > 0 && meta.len() > disk.size_bytes {
        return Err(format!(
            "Kalıp dosyası ({}) hedef USB sürücüsünden ({}) büyük!",
            format_bytes_short(meta.len()),
            format_bytes_short(disk.size_bytes)
        ));
    }
    Ok(meta.len())
}

pub fn write_iso_to_usb(
    iso_path: &str,
    disk: &PhysicalDiskInfo,
    confirm_text: &str,
    password: Option<&str>,
) -> (bool, String) {
    let iso_bytes = match validate_iso_write_safety(iso_path, disk, confirm_text) {
        Ok(b) => b,
        Err(e) => return (false, e),
    };
    for part in &disk.partitions {
        if part.is_mounted() {
            if let Err(e) = run_privileged_cmd(&["umount", &part.device], password) {
                return (false, format!("USB bölümü ayrılamadı ({}): {}", part.device, e));
            }
        }
    }
    let dd_cmd = format!(
        "dd if={} of={} bs=4M conv=fsync status=none && sync",
        shell_single_quote(iso_path),
        shell_single_quote(&disk.device),
    );
    match run_privileged_cmd(&["sh", "-c", &dd_cmd], password) {
        Ok(_) => (
            true,
            format!(
                "✓ {} ({}) başarıyla {} USB sürücüsüne yazıldı ve eşitlendi.",
                Path::new(iso_path).file_name().and_then(|n| n.to_str()).unwrap_or(iso_path),
                format_bytes_short(iso_bytes),
                disk.device
            ),
        ),
        Err(e) => (false, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_lsblk_physical_disks_groups_partitions_and_unallocated() {
        let json = r#"{
            "blockdevices": [
                {
                    "name": "nvme0n1",
                    "path": "/dev/nvme0n1",
                    "type": "disk",
                    "size": 1000000000000,
                    "model": "Samsung SSD 980",
                    "tran": "nvme",
                    "rm": false,
                    "pttype": "gpt",
                    "children": [
                        {
                            "name": "nvme0n1p1",
                            "path": "/dev/nvme0n1p1",
                            "type": "part",
                            "size": 500000000,
                            "fstype": "vfat",
                            "label": "EFI",
                            "mountpoint": "/boot/efi",
                            "fssize": 500000000,
                            "fsused": 100000000
                        },
                        {
                            "name": "nvme0n1p2",
                            "path": "/dev/nvme0n1p2",
                            "type": "part",
                            "size": 400000000000,
                            "fstype": "ntfs",
                            "label": "Win11",
                            "mountpoint": null
                        }
                    ]
                },
                {
                    "name": "loop0",
                    "path": "/dev/loop0",
                    "type": "loop",
                    "size": 104857600
                }
            ]
        }"#;
        let df_map = HashMap::new();
        let disks = parse_lsblk_physical_disks_with_df(json, &df_map);
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].name, "nvme0n1");
        assert_eq!(disks[0].transport, "NVME");
        assert_eq!(disks[0].part_table, "GPT");
        assert_eq!(disks[0].partitions.len(), 2);
        assert!(disks[0].partitions[0].is_system);
        assert!(!disks[0].partitions[1].is_mounted());
        assert_eq!(disks[0].partitions[1].display_name(), "Win11");
        assert!(disks[0].unallocated_bytes > 500_000_000_000);
    }

    #[test]
    fn test_validate_format_safety_blocks_system_and_missing_confirm() {
        assert!(validate_format_safety("/dev/sda1", "/", "FORMAT").is_err());
        assert!(validate_format_safety("/dev/sda1", "/home", "FORMAT").is_err());
        assert!(validate_format_safety("/dev/sda1", "/boot/efi", "FORMAT").is_err());
        assert!(validate_format_safety("/dev/sda1", "/run/media/aiuser/USB", "format").is_err());
        assert!(validate_format_safety("/dev/sda1", "/run/media/aiuser/USB", "FORMAT").is_ok());
    }

    #[test]
    fn test_parse_smartctl_telemetry_nvme_and_sata() {
        let nvme_out = r#"
Model Number:                       Samsung SSD 980 PRO 2TB
SMART overall-health self-assessment test result: PASSED
Temperature:                        41 Celsius
Percentage Used:                    3%
Power On Hours:                     1,420
"#;
        let t_nvme = parse_smartctl_telemetry("/dev/nvme0n1", nvme_out);
        assert!(t_nvme.health_passed);
        assert_eq!(t_nvme.temp_c, Some(41));
        assert_eq!(t_nvme.wear_used_pct, Some(3));
        assert_eq!(t_nvme.remaining_life_pct(), Some(97));
        assert_eq!(t_nvme.power_on_hours, Some(1420));
        assert_eq!(t_nvme.badge_text(), "41°C · %97 Ömür");

        let sata_out = r#"
Device Model:     Crucial_CT1000MX500SSD1
SMART overall-health self-assessment test result: PASSED
  9 Power_On_Hours          0x0032   099   099   000    Old_age   Always       -       850
194 Temperature_Celsius     0x0022   063   054   000    Old_age   Always       -       37 (Min/Max 21/46)
231 SSD_Life_Left           0x0013   094   094   010    Pre-fail  Always       -       94
"#;
        let t_sata = parse_smartctl_telemetry("/dev/sda", sata_out);
        assert!(t_sata.health_passed);
        assert_eq!(t_sata.temp_c, Some(37));
        assert_eq!(t_sata.remaining_life_pct(), Some(94));
        assert_eq!(t_sata.power_on_hours, Some(850));
        assert_eq!(t_sata.badge_text(), "37°C · %94 Ömür");
    }

    #[test]
    fn test_parse_btrfs_subvolumes_and_delete_guard() {
        let raw = "\
ID 256 gen 400 top level 5 path @
ID 257 gen 401 top level 5 path @home
ID 262 gen 512 top level 5 path .arch_explorer_snapshots/pre_upgrade
";
        let list = parse_btrfs_subvolumes(raw);
        assert_eq!(list.len(), 3);
        assert!(!list[0].is_snapshot);
        assert!(!list[1].is_snapshot);
        assert!(list[2].is_snapshot);
        assert_eq!(list[2].path, ".arch_explorer_snapshots/pre_upgrade");

        assert!(delete_btrfs_snapshot("/mnt/b", "@", None).is_err());
        assert!(delete_btrfs_snapshot("/mnt/b", "@home", None).is_err());
        assert!(delete_btrfs_snapshot("/mnt/b", "normal_subvol", None).is_err());
    }

    #[test]
    fn test_fstab_automount_line_and_idempotent_update() {
        let orig = "UUID=ROOT-111  /  btrfs  defaults  0  1\n";
        let line = build_fstab_automount_line("WIN-222", "/mnt/aex_Windows", "ntfs");
        assert!(line.contains("nofail"));
        assert!(line.contains("ntfs3"));
        assert!(line.contains(FSTAB_MARKER));

        let added = update_fstab_content(orig, "WIN-222", "/dev/sda2", Some(&line));
        let uuids = parse_fstab_automount_uuids(&added);
        assert!(uuids.contains("WIN-222"));
        assert!(!uuids.contains("ROOT-111"));

        let removed = update_fstab_content(&added, "WIN-222", "/dev/sda2", None);
        assert_eq!(removed.trim(), orig.trim());
    }

    #[test]
    fn test_partition_create_resize_and_iso_writer_safety() {
        assert_eq!(parse_partition_number("/dev/sdb3"), Some(3));
        assert_eq!(parse_partition_number("/dev/nvme0n1p12"), Some(12));
        assert_eq!(parse_partition_number("/dev/sdb"), None);

        assert!(validate_create_partition_safety("/dev/sdb", 4 * 1024 * 1024 * 1024, 1024, "ext4", "NOPE").is_err());
        assert!(validate_create_partition_safety("/dev/sdb", 4 * 1024 * 1024 * 1024, 1024, "ext4", "UYGULA").is_ok());

        assert!(validate_resize_partition_safety("/dev/sda2", "/", 20_000, 50_000, "UYGULA").is_err());
        assert!(validate_resize_partition_safety("/dev/sdb1", "/run/media/aiuser/Data", 10_000, 50_000, "UYGULA").is_ok());

        let tmp_iso = std::env::temp_dir().join("aex_test_iso_safety.iso");
        std::fs::write(&tmp_iso, vec![0u8; 2 * 1024 * 1024]).unwrap();

        let internal_disk = PhysicalDiskInfo {
            name: "nvme0n1".into(),
            device: "/dev/nvme0n1".into(),
            size_bytes: 500_000_000_000,
            removable: false,
            ..Default::default()
        };
        assert!(validate_iso_write_safety(tmp_iso.to_str().unwrap(), &internal_disk, "YAZ").is_err());

        let usb_disk = PhysicalDiskInfo {
            name: "sdc".into(),
            device: "/dev/sdc".into(),
            size_bytes: 16_000_000_000,
            removable: true,
            ..Default::default()
        };
        assert!(validate_iso_write_safety(tmp_iso.to_str().unwrap(), &usb_disk, "yaz").is_err());
        assert!(validate_iso_write_safety(tmp_iso.to_str().unwrap(), &usb_disk, "YAZ").is_ok());
        std::fs::remove_file(&tmp_iso).ok();
    }
}
