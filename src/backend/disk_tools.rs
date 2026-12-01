// src/backend/disk_tools.rs
// Windows Disk Yönetimi tarzı fiziksel disk / bölüm analizi, SMART sağlık testi,
// dosya sistemi denetim/onarım (fsck/ntfsfix), güvenli biçimlendirme (format)
// ve veri kurtarma araçları denetimi.

use std::collections::HashMap;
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

pub fn probe_smart_health(disk_device: &str, password: Option<&str>) -> (bool, String) {
    if !tool_exists("smartctl") {
        return (
            false,
            "smartctl (smartmontools) sistemde kurulu değil.\nKurulum: sudo pacman -S smartmontools  (Debian: sudo apt install smartmontools)".into(),
        );
    }
    match run_privileged_cmd(&["smartctl", "-H", "-i", disk_device], password) {
        Ok(out) => (true, if out.is_empty() { format!("{} SMART testi tamamlandı.", disk_device) } else { out }),
        Err(e) => {
            // smartctl returns bitmask non-zero even when health info is printed cleanly!
            let clean = e.trim().to_string();
            let has_info = clean.contains("SMART") || clean.contains("Model") || clean.contains("Health");
            (has_info && !clean.contains("FAILED"), clean)
        }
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

    let clean_label = label.trim();
    let res = match fs_type.trim().to_lowercase().as_str() {
        "ext4" => {
            if clean_label.is_empty() {
                run_privileged_cmd(&["mkfs.ext4", "-F", part_device], password)
            } else {
                run_privileged_cmd(&["mkfs.ext4", "-F", "-L", clean_label, part_device], password)
            }
        }
        "btrfs" => {
            if !tool_exists("mkfs.btrfs") {
                return (false, "btrfs-progs kurulu değil (sudo pacman -S btrfs-progs).".into());
            }
            if clean_label.is_empty() {
                run_privileged_cmd(&["mkfs.btrfs", "-f", part_device], password)
            } else {
                run_privileged_cmd(&["mkfs.btrfs", "-f", "-L", clean_label, part_device], password)
            }
        }
        "exfat" => {
            if !tool_exists("mkfs.exfat") {
                return (false, "exfatprogs kurulu değil (sudo pacman -S exfatprogs).".into());
            }
            if clean_label.is_empty() {
                run_privileged_cmd(&["mkfs.exfat", part_device], password)
            } else {
                run_privileged_cmd(&["mkfs.exfat", "-L", clean_label, part_device], password)
            }
        }
        "fat32" | "vfat" => {
            if !tool_exists("mkfs.vfat") {
                return (false, "dosfstools kurulu değil (sudo pacman -S dosfstools).".into());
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
                return (false, "ntfs-3g kurulu değil (sudo pacman -S ntfs-3g).".into());
            }
            if clean_label.is_empty() {
                run_privileged_cmd(&["mkfs.ntfs", "-f", "-F", part_device], password)
            } else {
                run_privileged_cmd(&["mkfs.ntfs", "-f", "-F", "-L", clean_label, part_device], password)
            }
        }
        other => Err(format!("Desteklenmeyen dosya sistemi: {}", other)),
    };

    match res {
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
}
