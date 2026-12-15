use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use chrono::{DateTime, Local};
use walkdir::WalkDir;
use anyhow::Result;

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub modified: String,
    pub created: String,
    #[serde(default)]
    pub accessed: String,
    pub permissions: String,
    pub mime_type: String,
    pub extension: String,
    pub hidden: bool,
    #[serde(default)]
    pub is_executable: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[derive(Clone)]
pub struct DirectoryListing {
    pub path: String,
    pub entries: Vec<FileEntry>,
    pub parent: Option<String>,
    pub total_items: usize,
}

#[derive(Debug, Serialize, Deserialize)]
#[derive(Clone)]
pub struct DriveInfo {
    pub name: String,
    pub mount_point: String,
    pub total: u64,
    pub used: u64,
    pub available: u64,
    pub fs_type: String,
    pub device: String,
}

/// Gelişmiş bookmark — icon, pinned, sıralama vs.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Bookmark {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub icon: String,          // "home", "downloads", "folder", "star" vs.
    #[serde(default)]
    pub pinned: bool,          // Sidebar'ın üstünde sabit dursun mu
    #[serde(default)]
    pub order: i32,            // Manuel sıralama
    #[serde(default)]
    pub color: String,         // Opsiyonel renk etiketi (#ff6b6b gibi)
}

pub(crate) fn format_permissions(meta: &fs::Metadata) -> String {
    use std::os::unix::fs::PermissionsExt;
    let mode = meta.permissions().mode();
    let mut perm = String::with_capacity(10);

    if meta.is_dir() { perm.push('d'); }
    else if meta.file_type().is_symlink() { perm.push('l'); }
    else { perm.push('-'); }

    for shift in [6u32, 3, 0] {
        perm.push(if mode & (1 << (shift + 2)) != 0 { 'r' } else { '-' });
        perm.push(if mode & (1 << (shift + 1)) != 0 { 'w' } else { '-' });
        perm.push(if mode & (1 << (shift + 0)) != 0 { 'x' } else { '-' });
    }
    perm
}

pub fn build_entry(path: &Path) -> Option<FileEntry> {
    let meta = fs::symlink_metadata(path).ok()?;
    let name = path.file_name()?.to_string_lossy().to_string();
    let is_symlink = meta.file_type().is_symlink();
    let real_meta = fs::metadata(path).unwrap_or(meta.clone());

    let modified = real_meta.modified().ok()
        .map(|t| DateTime::<Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default();

    let created = real_meta.created().ok()
        .map(|t| DateTime::<Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default();

    let accessed = real_meta.accessed().ok()
        .map(|t| DateTime::<Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default();

    let extension = path.extension()
        .map(|e| e.to_string_lossy().to_string())
        .unwrap_or_default();

    let mime_type = if real_meta.is_dir() {
        "inode/directory".to_string()
    } else {
        mime_guess::from_path(path)
            .first_or_octet_stream()
            .to_string()
    };

    let is_executable = if real_meta.is_dir() {
        false
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            real_meta.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        {
            matches!(extension.to_lowercase().as_str(), "exe" | "bat" | "cmd" | "sh")
        }
    };

    Some(FileEntry {
        name: name.clone(),
        path: path.to_string_lossy().to_string(),
        is_dir: real_meta.is_dir(),
        is_symlink,
        size: if real_meta.is_dir() { 0 } else { real_meta.len() },
        modified,
        created,
        accessed,
        permissions: format_permissions(&real_meta),
        mime_type,
        extension,
        hidden: name.starts_with('.'),
        is_executable,
    })
}

fn build_entry_from_direntry(de: &fs::DirEntry) -> Option<FileEntry> {
    let name = de.file_name().to_string_lossy().to_string();
    let path = de.path();
    let is_symlink = de.file_type().map(|ft| ft.is_symlink()).unwrap_or(false);

    // If it's a symlink, de.metadata() might return the symlink itself on some platforms or follow it.
    // fs::metadata follows symlinks to the target. If target doesn't exist, fallback to symlink_metadata.
    let (meta, is_dir) = if is_symlink {
        match fs::metadata(&path) {
            Ok(target_meta) => {
                let target_is_dir = target_meta.is_dir();
                (target_meta, target_is_dir)
            }
            Err(_) => {
                let sm = fs::symlink_metadata(&path).ok().or_else(|| de.metadata().ok())?;
                (sm, false)
            }
        }
    } else {
        let m = de.metadata().ok()?;
        let d = m.is_dir();
        (m, d)
    };

    let modified = meta.modified().ok()
        .map(|t| DateTime::<Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default();

    let created = meta.created().ok()
        .map(|t| DateTime::<Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default();

    let accessed = meta.accessed().ok()
        .map(|t| DateTime::<Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default();

    let extension = if is_dir {
        String::new()
    } else {
        path.extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_default()
    };

    let mime_type = if is_dir {
        "inode/directory".to_string()
    } else {
        // Fast extension check for standard types avoids slow full mime DB in massive folders
        match extension.to_lowercase().as_str() {
            "png" => "image/png".to_string(),
            "jpg" | "jpeg" => "image/jpeg".to_string(),
            "gif" => "image/gif".to_string(),
            "webp" => "image/webp".to_string(),
            "svg" => "image/svg+xml".to_string(),
            "mp4" => "video/mp4".to_string(),
            "mkv" => "video/x-matroska".to_string(),
            "mp3" => "audio/mpeg".to_string(),
            "txt" => "text/plain".to_string(),
            "rs"  => "text/rust".to_string(),
            "json" => "application/json".to_string(),
            "toml" => "application/toml".to_string(),
            _ => mime_guess::from_path(&path)
                .first_or_octet_stream()
                .to_string()
        }
    };

    let is_executable = if is_dir {
        false
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            meta.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        {
            matches!(extension.to_lowercase().as_str(), "exe" | "bat" | "cmd" | "sh")
        }
    };

    Some(FileEntry {
        name: name.clone(),
        path: path.to_string_lossy().to_string(),
        is_dir,
        is_symlink,
        size: if is_dir { 0 } else { meta.len() },
        modified,
        created,
        accessed,
        permissions: format_permissions(&meta),
        mime_type,
        extension,
        hidden: name.starts_with('.'),
        is_executable,
    })
}

pub fn resolve_trash_dir() -> PathBuf {
    let trash = dirs::data_local_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp")).join(".local/share"))
        .join("Trash")
        .join("files");
    let _ = fs::create_dir_all(&trash);
    if let Some(parent) = trash.parent() {
        let _ = fs::create_dir_all(parent.join("info"));
    }
    trash
}

pub fn list_directory(path: String, show_hidden: bool) -> Result<DirectoryListing, String> {
    let dir_path = if path == "trash:///" || path == "trash:" || path == "trash://" {
        resolve_trash_dir()
    } else {
        PathBuf::from(&path)
    };

    // fs::symlink_metadata kullanarak izinsiz dizinler için stat hatasını doğru yakala
    match fs::symlink_metadata(&dir_path) {
        Ok(m) => {
            if !m.is_dir() && !m.is_symlink() {
                return Err(format!("Dizin değil: {}", path));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            return Err(format!("Yetki hatası (Permission denied): {}", path));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!("Path bulunamadı: {}", path));
        }
        Err(e) => {
            let err_str = e.to_string().to_lowercase();
            if err_str.contains("permission") || err_str.contains("yetki") || err_str.contains("denied") {
                return Err(format!("Yetki hatası (Permission denied): {}", path));
            }
            return Err(format!("Dizin erişim hatası: {}", e));
        }
    }

    // Eğer bu bir sembolik bağ (symlink) ise, gerçek orijinal konumuna çözümle (canonicalize)
    // Böylece ~/cikti gibi symlink üzerinden girilince de orijinal konumdan girilmiş gibi tüm dosyalar eksiksiz görünür!
    let (dir_path, resolved_path) = match fs::canonicalize(&dir_path) {
        Ok(canon) => {
            let s = canon.to_string_lossy().to_string();
            (canon, s)
        }
        Err(_) => (dir_path.clone(), path.clone()),
    };

    let read_dir = match fs::read_dir(&dir_path) {
        Ok(rd) => rd,
        Err(e) => {
            let err_str = e.to_string().to_lowercase();
            if e.kind() == std::io::ErrorKind::PermissionDenied
                || err_str.contains("permission")
                || err_str.contains("yetki")
                || err_str.contains("denied")
            {
                return Err(format!("Yetki hatası (Permission denied): {}", e));
            }
            return Err(format!("Dizin okunamadı: {}", e));
        }
    };

    let mut entries: Vec<FileEntry> = read_dir
        .filter_map(|e| e.ok())
        .filter_map(|e| build_entry_from_direntry(&e))
        .filter(|e| show_hidden || !e.hidden)
        .collect();

    // Klasörler önce, sonra alfabetik (30.000 dosya için optimize edilmiş hızlı sort_unstable_by)
    entries.sort_unstable_by(|a, b| {
        match (a.is_dir, b.is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        }
    });

    let total = entries.len();
    let parent = if path == "trash:///" || path == "trash:" {
        dirs::home_dir().map(|p| p.to_string_lossy().to_string())
    } else {
        dir_path.parent().map(|p| p.to_string_lossy().to_string())
    };

    Ok(DirectoryListing {
        path: resolved_path,
        entries,
        parent,
        total_items: total,
    })
}

// ── Güvenli Oturum İçi Parola Kasası (Secure In-Memory Vault) ────────────────
// Parola ASLA diske veya herhangi bir .txt dosyasına YAZILMAZ.
// Bellekte (RAM) bile düz metin (plain-text) olarak saklanmaz; rastgele üretilen
// 256-bit oturum anahtarı (one-time pad) ile XOR şifrelemesi yapılarak tutulur.
// En fazla 5 dakika (ROOT_SESSION_DURATION_SECS) geçerli kalır; süre dolduğunda
// veya oturum kapatıldığında bellek sıfırlanır (zeroize).
pub const ROOT_SESSION_DURATION_SECS: u64 = 300;

struct SecurePasswordVault {
    cipher_bytes: Vec<u8>,
    session_key: [u8; 32],
    expires_at: std::time::Instant,
}

struct SubtreePasswordVault {
    allowed_prefix: String,
    vault: SecurePasswordVault,
}

static ROOT_VAULT: std::sync::Mutex<Option<SecurePasswordVault>> = std::sync::Mutex::new(None);
static SUBTREE_VAULT: std::sync::Mutex<Option<SubtreePasswordVault>> = std::sync::Mutex::new(None);
static ROOT_VAULT_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static ROOT_EXPIRED_EVENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn generate_ephemeral_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut key);
    } else {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(42);
        let pid = std::process::id();
        for (i, b) in key.iter_mut().enumerate() {
            *b = ((t >> ((i % 8) * 8)) as u8) ^ ((pid >> ((i % 4) * 8)) as u8) ^ (i as u8 * 37);
        }
    }
    key
}

fn build_vault(mut pw: String, ttl_secs: u64) -> SecurePasswordVault {
    let key = generate_ephemeral_key();
    let bytes = pw.as_bytes();
    let mut cipher_bytes = Vec::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() {
        cipher_bytes.push(b ^ key[i % key.len()]);
    }
    unsafe {
        let vec_bytes = pw.as_mut_vec();
        for b in vec_bytes.iter_mut() {
            *b = 0;
        }
    }
    SecurePasswordVault {
        cipher_bytes,
        session_key: key,
        expires_at: std::time::Instant::now() + std::time::Duration::from_secs(ttl_secs),
    }
}

fn decrypt_vault(vault: &SecurePasswordVault) -> Option<String> {
    let mut plain_bytes = Vec::with_capacity(vault.cipher_bytes.len());
    for (i, &b) in vault.cipher_bytes.iter().enumerate() {
        plain_bytes.push(b ^ vault.session_key[i % vault.session_key.len()]);
    }
    String::from_utf8(plain_bytes).ok()
}

fn zeroize_vault(vault: &mut SecurePasswordVault) {
    for b in vault.cipher_bytes.iter_mut() { *b = 0; }
    for b in vault.session_key.iter_mut() { *b = 0; }
}

fn normalize_path_prefix(p: &str) -> String {
    let trimmed = p.trim();
    if trimmed == "/" {
        "/".to_string()
    } else {
        trimmed.trim_end_matches('/').to_string()
    }
}

fn path_matches_prefix(path: &str, prefix: &str) -> bool {
    let np = normalize_path_prefix(path);
    if prefix == "/" {
        return true;
    }
    np == prefix || np.starts_with(&format!("{}/", prefix))
}

pub fn elevated_temp_dir() -> PathBuf {
    std::path::PathBuf::from("/tmp/arch-explorer-readable")
}

pub fn clear_elevated_temp_dir() {
    let _ = fs::remove_dir_all(elevated_temp_dir());
}

fn invalidate_sudo_timestamp_async() {
    std::thread::spawn(|| {
        let _ = std::process::Command::new("sudo").arg("-k").status();
    });
}

pub fn root_vault_epoch() -> u64 {
    ROOT_VAULT_EPOCH.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_root_password_with_ttl(pw: String, ttl_secs: u64) {
    let vault = build_vault(pw, ttl_secs);
    if let Ok(mut l) = ROOT_VAULT.lock() {
        if let Some(mut old) = l.take() {
            zeroize_vault(&mut old);
        }
        *l = Some(vault);
    }
    if let Ok(mut sl) = SUBTREE_VAULT.lock() {
        if let Some(mut old) = sl.take() {
            zeroize_vault(&mut old.vault);
        }
    }
    ROOT_EXPIRED_EVENT.store(false, std::sync::atomic::Ordering::Relaxed);
    ROOT_VAULT_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

pub fn set_root_password(pw: String) {
    set_root_password_with_ttl(pw, ROOT_SESSION_DURATION_SECS);
}

/// Oturum geneli işaretli olmasa bile açılan klasör ve tüm alt klasörleri / önizlemeleri için 5 dakikalık kapsamlı yetki sakla.
pub fn set_root_subtree_password(root_dir: &str, pw: String) {
    let prefix = normalize_path_prefix(root_dir);
    let vault = build_vault(pw, ROOT_SESSION_DURATION_SECS);
    if let Ok(mut sl) = SUBTREE_VAULT.lock() {
        if let Some(mut old) = sl.take() {
            zeroize_vault(&mut old.vault);
        }
        *sl = Some(SubtreePasswordVault {
            allowed_prefix: prefix,
            vault,
        });
    }
    ROOT_EXPIRED_EVENT.store(false, std::sync::atomic::Ordering::Relaxed);
    ROOT_VAULT_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// 5 dakikalık root oturum süresi dolduysa kasaları sıfırlar, geçici okunabilir dosyaları ve sudo biletini temizler.
pub fn poll_root_expiry() -> bool {
    let now = std::time::Instant::now();
    let mut expired_any = false;

    if let Ok(mut l) = ROOT_VAULT.lock() {
        if let Some(ref v) = *l {
            if now >= v.expires_at {
                if let Some(mut old) = l.take() {
                    zeroize_vault(&mut old);
                }
                expired_any = true;
            }
        }
    }
    if let Ok(mut sl) = SUBTREE_VAULT.lock() {
        if let Some(ref sv) = *sl {
            if now >= sv.vault.expires_at {
                if let Some(mut old) = sl.take() {
                    zeroize_vault(&mut old.vault);
                }
                expired_any = true;
            }
        }
    }

    if expired_any {
        ROOT_EXPIRED_EVENT.store(true, std::sync::atomic::Ordering::Relaxed);
        ROOT_VAULT_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        clear_elevated_temp_dir();
        invalidate_sudo_timestamp_async();
    }
    expired_any
}

pub fn take_root_expired_flag() -> bool {
    poll_root_expiry();
    ROOT_EXPIRED_EVENT.swap(false, std::sync::atomic::Ordering::Relaxed)
}

pub fn get_root_password() -> Option<String> {
    poll_root_expiry();
    let l = ROOT_VAULT.lock().ok()?;
    let vault = l.as_ref()?;
    decrypt_vault(vault)
}

/// Verilen dosya veya klasör yolu için geçerli root şifresini döner (önce oturum kasası, sonra kapsamlı alt-ağaç kasası).
pub fn get_root_password_for_path(path: &str) -> Option<String> {
    if let Some(pw) = get_root_password() {
        return Some(pw);
    }
    let sl = SUBTREE_VAULT.lock().ok()?;
    let sv = sl.as_ref()?;
    if path_matches_prefix(path, &sv.allowed_prefix) {
        decrypt_vault(&sv.vault)
    } else {
        None
    }
}

pub fn root_session_remaining_secs() -> Option<u64> {
    poll_root_expiry();
    let now = std::time::Instant::now();
    if let Ok(l) = ROOT_VAULT.lock() {
        if let Some(ref v) = *l {
            let rem = v.expires_at.saturating_duration_since(now).as_secs();
            return Some(rem.max(1));
        }
    }
    if let Ok(sl) = SUBTREE_VAULT.lock() {
        if let Some(ref sv) = *sl {
            let rem = sv.vault.expires_at.saturating_duration_since(now).as_secs();
            return Some(rem.max(1));
        }
    }
    None
}

pub fn clear_root_password() {
    let mut cleared = false;
    if let Ok(mut l) = ROOT_VAULT.lock() {
        if let Some(mut v) = l.take() {
            zeroize_vault(&mut v);
            cleared = true;
        }
    }
    if let Ok(mut sl) = SUBTREE_VAULT.lock() {
        if let Some(mut sv) = sl.take() {
            zeroize_vault(&mut sv.vault);
            cleared = true;
        }
    }
    if cleared {
        ROOT_VAULT_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        clear_elevated_temp_dir();
        invalidate_sudo_timestamp_async();
    }
}

/// Root şifresi ile dosyayı oku (sudo -S cat ile)
pub fn read_file_bytes_elevated(path: &str) -> Result<Vec<u8>, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let pw = get_root_password_for_path(path).ok_or_else(|| "Root password not cached".to_string())?;

    let mut child = Command::new("sudo")
        .args(["-S", "-p", "", "cat", "--", path])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("sudo spawn hatası: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{}\n", pw).as_bytes());
    }

    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        Err(stderr)
    }
}

/// Sudo şifresi varsa herhangi bir komutu root olarak çalıştır (örn: cp, mv, rm, mkdir)
pub fn sudo_run_elevated(cmd: &str, args: &[&str]) -> Result<(), String> {
    let pw = get_root_password().ok_or_else(|| "Root password not cached".to_string())?;

    // Safe batching: Yüz binlerce dosya silinirken Linux E2BIG ("Argument list too long") hatasını
    // engellemek için dosyaları 500'lük güvenli parçalara bölerek siler!
    if cmd == "rm" && args.len() > 500 {
        let flag = if args.first().map_or(false, |a| a.starts_with('-')) {
            Some(args[0])
        } else {
            None
        };
        let files = if flag.is_some() { &args[1..] } else { args };
        for chunk in files.chunks(500) {
            let mut sub_args: Vec<&str> = Vec::with_capacity(chunk.len() + 1);
            if let Some(f) = flag { sub_args.push(f); }
            sub_args.extend_from_slice(chunk);
            sudo_run_elevated_single(cmd, &sub_args, &pw)?;
        }
        return Ok(());
    }

    sudo_run_elevated_single(cmd, args, &pw)
}

fn sudo_run_elevated_single(cmd: &str, args: &[&str], pw: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut full_args = vec!["-S", "-p", "", cmd];
    full_args.extend_from_slice(args);

    let mut child = Command::new("sudo")
        .args(&full_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("sudo spawn hatası: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{}\n", pw).as_bytes());
    }

    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        Err(stderr)
    }
}

/// Korumalı/root dosyaları kullanıcının okuyabilmesi ve oynatabilmesi için geçici okuma alanına kopyalar
pub fn make_file_readable_for_user(file_path: &str, password: Option<&str>) -> Result<String, String> {
    if std::fs::File::open(file_path).is_ok() {
        return Ok(file_path.to_string());
    }

    let pw = password
        .map(|s| s.to_string())
        .or_else(|| get_root_password_for_path(file_path))
        .ok_or_else(|| "ROOT_PW_REQUIRED".to_string())?;

    let temp_dir = elevated_temp_dir();
    let _ = std::fs::create_dir_all(&temp_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temp_dir, std::fs::Permissions::from_mode(0o700));
    }

    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut s = DefaultHasher::new();
    file_path.hash(&mut s);
    let hash = s.finish();

    let p = std::path::Path::new(file_path);
    let fname = p.file_name().unwrap_or_default().to_string_lossy();
    let dst = temp_dir.join(format!("{:x}_{}", hash, fname));
    let dst_str = dst.to_string_lossy().to_string();

    sudo_run_elevated_single(
        "sh",
        &["-c", "cp -f -- \"$1\" \"$2\" && chmod 0644 -- \"$2\"", "ae_cp", file_path, &dst_str],
        &pw,
    )?;

    Ok(dst_str)
}

pub const DIRECTORY_SCAN_PY_SCRIPT: &str = r#"
import os, json, sys, stat, datetime

raw_path = sys.argv[1]
target_path = os.path.realpath(raw_path) if os.path.exists(raw_path) else raw_path
show_hidden = sys.argv[2] == "1"
entries = []
try:
    with os.scandir(target_path) as it:
        for entry in it:
            if not show_hidden and entry.name.startswith('.'):
                continue
            try:
                st = entry.stat(follow_symlinks=False)
                is_dir = stat.S_ISDIR(st.st_mode)
                is_symlink = stat.S_ISLNK(st.st_mode)
                size = 0 if is_dir else st.st_size
                mtime = datetime.datetime.fromtimestamp(st.st_mtime).strftime('%Y-%m-%d %H:%M')
                created = datetime.datetime.fromtimestamp(st.st_ctime).strftime('%Y-%m-%d %H:%M')
                accessed = datetime.datetime.fromtimestamp(st.st_atime).strftime('%Y-%m-%d %H:%M')
                entries.append({
                    'name': entry.name,
                    'path': entry.path,
                    'is_dir': is_dir,
                    'is_symlink': is_symlink,
                    'size': size,
                    'modified': mtime,
                    'created': created,
                    'accessed': accessed,
                    'permissions': stat.filemode(st.st_mode),
                    'mime_type': 'inode/directory' if is_dir else 'application/octet-stream',
                    'extension': os.path.splitext(entry.name)[1].lstrip('.'),
                    'hidden': entry.name.startswith('.'),
                    'is_executable': bool(st.st_mode & 0o111) and not is_dir
                })
            except Exception:
                continue
    entries.sort(key=lambda x: (not x['is_dir'], x['name'].lower()))
    parent = os.path.dirname(target_path.rstrip('/'))
    if not parent: parent = '/'
    print(json.dumps({'status': 'ok', 'listing': {'path': target_path, 'entries': entries, 'parent': parent, 'total_items': len(entries)}}))
except Exception as e:
    print(json.dumps({'status': 'error', 'message': str(e)}))
"#;

pub fn parse_python_listing_output(out: &std::process::Output) -> Result<DirectoryListing, String> {
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        let lower = stderr.to_lowercase();
        if lower.contains("incorrect password") || lower.contains("try again") || lower.contains("yanlış") {
            return Err("WRONG_PASSWORD".to_string());
        }
        return Err(format!("Yetkilendirme hatası: {}", stderr.trim()));
    }

    let stdout_str = String::from_utf8_lossy(&out.stdout).to_string();
    #[derive(serde::Deserialize)]
    struct Resp {
        status: String,
        listing: Option<DirectoryListing>,
        message: Option<String>,
    }

    let resp: Resp = serde_json::from_str(&stdout_str)
        .map_err(|e| format!("Root dizin çıktısı çözümlenemedi (JSON parse hatası: {}): {}", e, stdout_str))?;

    if resp.status == "ok" {
        if let Some(l) = resp.listing {
            return Ok(l);
        }
    }

    Err(resp.message.unwrap_or_else(|| "Bilinmeyen yetki hatası".to_string()))
}

/// Kendi kendine (self-invoked) root yetkisiyle dizin listeleme yardımcısı.
/// pkexec/sudo doğrudan 'arch-explorer --internal-elevated-list <path> <hidden>' çalıştırır.
/// Böylece kullanıcıya 'python3' uyarısı yerine 'Arch Explorer' yetkilendirmesi görünür.
pub fn run_internal_elevated_list(path: &str, show_hidden: bool) {
    match list_directory(path.to_string(), show_hidden) {
        Ok(mut listing) => {
            // İstenen sanal/symlink yol kök korumalıysa breadcrumb/matches_current uyumu için mantıksal yolu koru.
            let norm_req = normalize_path_prefix(path);
            if !norm_req.is_empty() && listing.path != norm_req {
                if let Some(parent) = std::path::Path::new(&norm_req).parent() {
                    listing.parent = Some(parent.to_string_lossy().to_string());
                }
                listing.path = norm_req;
            }
            let json = serde_json::to_string(&serde_json::json!({
                "status": "ok",
                "listing": listing
            })).unwrap_or_default();
            println!("{}", json);
        }
        Err(e) => {
            let json = serde_json::to_string(&serde_json::json!({
                "status": "error",
                "message": e
            })).unwrap_or_default();
            println!("{}", json);
        }
    }
}

/// 1. Kademe: Sistem Polkit Agent'ını çağırarak dizin listele (pkexec ile)
pub fn list_directory_with_polkit(path: &str, show_hidden: bool) -> Result<DirectoryListing, String> {
    use std::process::{Command, Stdio};
    let current_exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "arch-explorer".to_string());
    let hidden_str = if show_hidden { "1" } else { "0" };

    let child_res = Command::new("pkexec")
        .args([&current_exe, "--internal-elevated-list", path, hidden_str])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .or_else(|_| {
            Command::new("pkexec")
                .args(["python3", "-c", DIRECTORY_SCAN_PY_SCRIPT, path, hidden_str])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
        });

    let child = child_res.map_err(|e| format!("pkexec spawn hatası: {}", e))?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    parse_python_listing_output(&out)
}

/// 2. Kademe: Bash ortamı üzerinden pkexec çağırarak dizin listele (shell env fallback)
pub fn list_directory_with_bash_pkexec(path: &str, show_hidden: bool) -> Result<DirectoryListing, String> {
    use std::process::{Command, Stdio};
    let current_exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "arch-explorer".to_string());
    let hidden_str = if show_hidden { "1" } else { "0" };

    let child_res = Command::new("bash")
        .args(["-c", "pkexec \"$1\" --internal-elevated-list \"$2\" \"$3\"", "ae_pkexec", &current_exe, path, hidden_str])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .or_else(|_| {
            Command::new("bash")
                .args(["-c", "pkexec python3 -c \"$1\" \"$2\" \"$3\"", "ae_pkexec", DIRECTORY_SCAN_PY_SCRIPT, path, hidden_str])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
        });

    let child = child_res.map_err(|e| format!("bash pkexec spawn hatası: {}", e))?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    parse_python_listing_output(&out)
}

/// Root yetkisiyle dizin listele (sudo ile; kendini çalıştıramazsa python3 yedek betiği ile dener)
pub fn list_directory_with_sudo(path: String, show_hidden: bool, password: &str) -> Result<DirectoryListing, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let current_exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "arch-explorer".to_string());
    let hidden_str = if show_hidden { "1" } else { "0" };

    let run_sudo_cmd = |args: &[&str]| -> Result<DirectoryListing, String> {
        let mut child = Command::new("sudo")
            .arg("-S")
            .arg("-p")
            .arg("")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("sudo spawn hatası: {}", e))?;

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(format!("{}\n", password).as_bytes());
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        parse_python_listing_output(&out)
    };

    match run_sudo_cmd(&[&current_exe, "--internal-elevated-list", &path, hidden_str]) {
        Ok(listing) => Ok(listing),
        Err(err) if err == "WRONG_PASSWORD" => Err(err),
        Err(_) => run_sudo_cmd(&["python3", "-c", DIRECTORY_SCAN_PY_SCRIPT, &path, hidden_str]),
    }
}

fn run_sudo_output_with_pw(pw: &str, cmd: &str, args: &[&str]) -> Option<Vec<u8>> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("sudo")
        .arg("-S")
        .arg("-p")
        .arg("")
        .arg(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{}\n", pw).as_bytes());
    }

    let out = child.wait_with_output().ok()?;
    if out.status.success() && !out.stdout.is_empty() {
        Some(out.stdout)
    } else {
        None
    }
}

/// Root yetkisiyle ffmpeg, ffprobe, stat vb. komutları stdin'e şifre vererek çalıştır ve stdout çıktısını al
pub fn run_elevated_command_with_output_for(target_path: &str, cmd: &str, args: &[&str]) -> Option<Vec<u8>> {
    let pw = get_root_password_for_path(target_path)?;
    run_sudo_output_with_pw(&pw, cmd, args)
}

pub fn run_elevated_command_with_output(cmd: &str, args: &[&str]) -> Option<Vec<u8>> {
    let pw = get_root_password()?;
    run_sudo_output_with_pw(&pw, cmd, args)
}

/// Root yetkisiyle bir klasörün içindeki öğe sayısını hızlıca al
pub fn count_directory_items_with_sudo(path: &str, password: &str) -> Option<usize> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("sudo")
        .args(["-S", "-p", "", "sh", "-c", "ls -1A \"$1\" 2>/dev/null | wc -l", "ae_count", path])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{}\n", password).as_bytes());
    }

    let out = child.wait_with_output().ok()?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        s.parse::<usize>().ok()
    } else {
        None
    }
}

/// Yetkilendirme Zinciri:
/// 0. Bellekteki geçerli oturum/alt-ağaç şifresi (5 dk süreli; varsa kesintisiz açılır)
/// 1. Dahili modern şifre diyaloğumuz (NEED_PASSWORD)
pub fn list_directory_elevated_3tier(path: &str, show_hidden: bool) -> Result<DirectoryListing, String> {
    if let Some(pw) = get_root_password_for_path(path) {
        match list_directory_with_sudo(path.to_string(), show_hidden, &pw) {
            Ok(l) => return Ok(l),
            Err(err) if err == "WRONG_PASSWORD" => {
                clear_root_password();
            }
            Err(other) => return Err(other),
        }
    }

    Err("NEED_PASSWORD".to_string())
}

/// Genel komutlar için Yetkilendirme:
/// 0. Bellekteki oturum şifresi (varsa)
/// 1. Başarısız olursa dahili şifre diyaloğu için Err("NEED_PASSWORD") döner
pub fn run_elevated_3tier(cmd: &str, args: &[&str]) -> Result<(), String> {
    // 0. Bellekte şifre var mı?
    if get_root_password().is_some() {
        if sudo_run_elevated(cmd, args).is_ok() {
            return Ok(());
        }
    }

    // Dahili diyalog için sinyal
    Err("NEED_PASSWORD".to_string())
}

pub fn get_file_info(path: String) -> Result<FileEntry, String> {
    let p = PathBuf::from(&path);
    build_entry(&p).ok_or_else(|| format!("Stat edilemedi: {}", path))
}

pub fn create_dir(path: String) -> Result<(), String> {
    fs::create_dir_all(&path).map_err(|e| e.to_string())
}

pub fn create_file(path: String) -> Result<(), String> {
    fs::File::create(&path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn delete_item(path: String, permanent: bool) -> Result<(), String> {
    let p = PathBuf::from(&path);
    let trash_files = resolve_trash_dir();
    let is_in_trash = path.starts_with("trash://")
        || path.starts_with("trash:")
        || p.starts_with(&trash_files)
        || path.contains("/.local/share/Trash")
        || path.contains("/.Trash-");

    if permanent || is_in_trash {
        // Remove item permanently
        if p.is_dir() {
            fs::remove_dir_all(&path).map_err(|e| e.to_string())?;
        } else {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }

        // Clean up corresponding .trashinfo in Trash/info/ if deleting from Trash
        if let Some(file_name) = p.file_name() {
            if let Some(trash_parent) = trash_files.parent() {
                let info_file = trash_parent.join("info").join(format!("{}.trashinfo", file_name.to_string_lossy()));
                if info_file.exists() {
                    let _ = fs::remove_file(info_file);
                }
            }
        }
        Ok(())
    } else {
        let _ = resolve_trash_dir();
        // 1. Standart trash kütüphanesini dene
        if let Ok(()) = trash::delete(&path) {
            return Ok(());
        }

        // 2. gio trash fallback
        if let Ok(status) = Command::new("gio").args(["trash", &path]).status() {
            if status.success() {
                return Ok(());
            }
        }

        // 3. Manuel freedesktop Trash spesifikasyonuna uygun taşıma + .trashinfo oluşturma
        let file_name = p.file_name().ok_or_else(|| "Geçersiz dosya adı".to_string())?;
        let base_name = file_name.to_string_lossy().to_string();
        let target_in_trash = trash_files.join(&base_name);

        if let Some(trash_parent) = trash_files.parent() {
            let trash_info_dir = trash_parent.join("info");
            let _ = fs::create_dir_all(&trash_info_dir);
            let info_file = trash_info_dir.join(format!("{}.trashinfo", base_name));

            // .trashinfo oluştur
            let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
            let trash_info_content = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", path, now);
            fs::write(&info_file, trash_info_content).map_err(|e| e.to_string())?;

            // Dosyayı trash/files altına taşı
            if let Err(e) = crate::backend::clipboard::move_item_inner(&p, &target_in_trash) {
                let _ = fs::remove_file(info_file);
                return Err(format!("Çöp kutusuna taşınamadı: {}", e));
            }
            Ok(())
        } else {
            Err("Çöp kutusu dizini bulunamadı".to_string())
        }
    }
}

fn percent_decode(s: &str) -> String {
    let mut bytes = Vec::new();
    let mut chars = s.as_bytes().iter().copied();
    while let Some(b) = chars.next() {
        if b == b'%' {
            let h1 = chars.next();
            let h2 = chars.next();
            if let (Some(c1), Some(c2)) = (h1, h2) {
                if let Ok(val) = u8::from_str_radix(std::str::from_utf8(&[c1, c2]).unwrap_or(""), 16) {
                    bytes.push(val);
                    continue;
                }
            }
        }
        bytes.push(b);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn current_uid() -> u32 {
    #[cfg(unix)]
    {
        unsafe { libc::geteuid() }
    }
    #[cfg(not(unix))]
    {
        1000
    }
}

/// Returns candidate `(optional_mount_root, trash_root_dir)` pairs following FreeDesktop Trash spec:
/// home trash (`~/.local/share/Trash`), ancestor mount topdirs (`.Trash-$UID` / `.Trash/$UID`),
/// and non-virtual mounted filesystems from `/proc/mounts` (e.g. `/tmp/.Trash-1000`, USB drives).
fn all_trash_roots(extra_hints: &[&Path]) -> Vec<(Option<PathBuf>, PathBuf)> {
    let mut roots: Vec<(Option<PathBuf>, PathBuf)> = Vec::new();
    let mut seen: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    let uid = current_uid();

    let mut push_root = |mount_root: Option<PathBuf>, trash_root: PathBuf| {
        let key = fs::canonicalize(&trash_root).unwrap_or_else(|_| trash_root.clone());
        if seen.insert(key) {
            roots.push((mount_root, trash_root));
        }
    };

    let home_files = resolve_trash_dir();
    if let Some(home_trash) = home_files.parent() {
        push_root(None, home_trash.to_path_buf());
    }

    let check_topdir = |topdir: &Path, push: &mut dyn FnMut(Option<PathBuf>, PathBuf)| {
        for cand in [
            topdir.join(format!(".Trash-{}", uid)),
            topdir.join(".Trash").join(uid.to_string()),
        ] {
            if cand.join("files").is_dir() || cand.join("info").is_dir() {
                push(Some(topdir.to_path_buf()), cand);
            }
        }
    };

    for hint in extra_hints {
        for anc in hint.ancestors() {
            if anc != Path::new("/") {
                check_topdir(anc, &mut push_root);
            }
        }
    }

    if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
        for line in mounts.lines() {
            let mut parts = line.split_whitespace();
            let _dev = parts.next();
            let mp_raw = match parts.next() {
                Some(m) => m,
                None => continue,
            };
            let fstype = parts.next().unwrap_or("");
            if matches!(
                fstype,
                "proc" | "sysfs" | "devtmpfs" | "devpts" | "cgroup" | "cgroup2" | "pstore"
                    | "bpf" | "tracefs" | "debugfs" | "securityfs" | "hugetlbfs" | "mqueue"
                    | "rpc_pipefs" | "autofs" | "binfmt_misc" | "configfs" | "fusectl" | "nsfs"
            ) {
                continue;
            }
            let mp = mp_raw.replace("\\040", " ");
            if mp != "/" {
                check_topdir(Path::new(&mp), &mut push_root);
            }
        }
    }

    roots
}

pub fn restore_from_trash(target: &str) -> Result<String, String> {
    let results = restore_from_trash_batch(&[target.to_string()])?;
    results.into_iter().next().ok_or_else(|| "Geri yükleme sonucu alınamadı".to_string())
}

pub fn restore_from_trash_batch(targets: &[String]) -> Result<Vec<String>, String> {
    let trash_files = resolve_trash_dir();
    let trash_parent = trash_files.parent().ok_or_else(|| "Trash parent bulunamadı".to_string())?;
    let trash_info_dir = trash_parent.join("info");

    struct PlannedRestore {
        trash_file: PathBuf,
        target_path: PathBuf,
        info_file: Option<PathBuf>,
        orig_str: String,
    }

    let mut planned = Vec::new();

    for target in targets {
        let target_decoded = percent_decode(target);
        let p = Path::new(&target_decoded);

        // Normalize path if it's a trash: URI
        let clean_str = if let Some(s) = target_decoded.strip_prefix("trash:///") {
            s
        } else if let Some(s) = target_decoded.strip_prefix("trash://") {
            s
        } else if let Some(s) = target_decoded.strip_prefix("trash:") {
            s
        } else {
            target_decoded.as_str()
        };
        let clean_path = Path::new(clean_str);

        // Case 1: Hedef çöp kutusunun içindeki bir öğe (ör. Trash görünümünden geri yükleme)
        let is_in_trash_files = clean_path.starts_with(&trash_files)
            || p.starts_with(&trash_files)
            || target.starts_with("trash:")
            || (!clean_path.is_absolute() && trash_files.join(clean_path).exists());

        if is_in_trash_files {
            let file_name = clean_path.file_name()
                .or_else(|| p.file_name())
                .ok_or_else(|| "Geçersiz dosya adı".to_string())?
                .to_string_lossy()
                .to_string();

            let trash_file = if clean_path.is_absolute() && clean_path.exists() {
                clean_path.to_path_buf()
            } else {
                trash_files.join(&file_name)
            };

            let info_file = trash_info_dir.join(format!("{}.trashinfo", file_name));
            let mut resolved = false;

            // 1. Doğrudan dosya adı ile eşleşen .trashinfo varsa oku
            if info_file.exists() {
                if let Ok(content) = fs::read_to_string(&info_file) {
                    for line in content.lines() {
                        if let Some(raw_path) = line.strip_prefix("Path=") {
                            let orig_path = percent_decode(raw_path.trim());
                            let orig_p = PathBuf::from(&orig_path);
                            planned.push(PlannedRestore {
                                trash_file: trash_file.clone(),
                                target_path: orig_p,
                                info_file: Some(info_file.clone()),
                                orig_str: orig_path,
                            });
                            resolved = true;
                            break;
                        }
                    }
                }
            }

            // 2. Info dizinini tara (.trashinfo adı uzantı farkı içeriyorsa)
            if !resolved && trash_info_dir.exists() {
                if let Ok(entries) = fs::read_dir(&trash_info_dir) {
                    for entry in entries.flatten() {
                        let ipath = entry.path();
                        if ipath.extension().and_then(|e| e.to_str()) == Some("trashinfo") {
                            let stem = ipath.file_stem().unwrap_or_default().to_string_lossy();
                            if stem == file_name {
                                if let Ok(content) = fs::read_to_string(&ipath) {
                                    for line in content.lines() {
                                        if let Some(raw_path) = line.strip_prefix("Path=") {
                                            let orig_path = percent_decode(raw_path.trim());
                                            let orig_p = PathBuf::from(&orig_path);
                                            planned.push(PlannedRestore {
                                                trash_file: trash_file.clone(),
                                                target_path: orig_p,
                                                info_file: Some(ipath.clone()),
                                                orig_str: orig_path,
                                            });
                                            resolved = true;
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        if resolved { break; }
                    }
                }
            }

            // 3. Fallback: Eğer dosyanın herhangi bir .trashinfo kaydı yoksa veya silinmişse,
            // kullanıcı dosyayı kaybetmesin diye ev dizinine (~) geri taşı
            if !resolved {
                if trash_file.exists() {
                    let home_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/home/aiuser"));
                    let final_target = crate::backend::clipboard::resolve_conflict(&home_dir, &file_name);
                    let orig_str = final_target.to_string_lossy().to_string();
                    planned.push(PlannedRestore {
                        trash_file,
                        target_path: final_target,
                        info_file: None,
                        orig_str,
                    });
                } else {
                    return Err(format!("Çöp kutusunda '{}' dosyası bulunamadı", file_name));
                }
            }
        } else {
            // Case 2: Hedef silinen orijinal konum (ör. Ctrl+Z / Undo işlemi)
            // Tüm FreeDesktop Trash köklerini (~/.local/share/Trash ve /tmp, harici disklerdeki .Trash-$UID) tara
            let target_norm = target_decoded.trim_end_matches('/');
            let target_p = Path::new(target_norm);
            let target_fname = target_p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let target_canon_parent = target_p.parent().and_then(|pr| fs::canonicalize(pr).ok());

            let mut matches: Vec<(String, PathBuf, PathBuf, String)> = Vec::new(); // (date, trashinfo_path, trash_file, orig_path)

            for (mount_root_opt, trash_root) in all_trash_roots(&[target_p]) {
                let t_info = trash_root.join("info");
                let t_files = trash_root.join("files");
                if !t_info.exists() {
                    continue;
                }
                if let Ok(entries) = fs::read_dir(&t_info) {
                    for entry in entries.flatten() {
                        let ipath = entry.path();
                        if ipath.extension().and_then(|e| e.to_str()) == Some("trashinfo") {
                            if let Ok(content) = fs::read_to_string(&ipath) {
                                let mut item_path = String::new();
                                let mut del_date = String::new();
                                for line in content.lines() {
                                    if let Some(raw_path) = line.strip_prefix("Path=") {
                                        let decoded = percent_decode(raw_path.trim());
                                        let dp = Path::new(&decoded);
                                        item_path = if !dp.is_absolute() {
                                            if let Some(ref mr) = mount_root_opt {
                                                mr.join(dp).to_string_lossy().trim_end_matches('/').to_string()
                                            } else {
                                                decoded.trim_end_matches('/').to_string()
                                            }
                                        } else {
                                            decoded.trim_end_matches('/').to_string()
                                        };
                                    } else if let Some(raw_date) = line.strip_prefix("DeletionDate=") {
                                        del_date = raw_date.trim().to_string();
                                    }
                                }

                                let ip_p = Path::new(&item_path);
                                let ip_fname = ip_p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                let is_match = if item_path == target_norm || &item_path == target {
                                    true
                                } else if ip_fname == target_fname {
                                    // Canonical parent karşılaştırması (symlink çözümü)
                                    if let (Some(ref tcp), Some(ip_parent)) = (&target_canon_parent, ip_p.parent()) {
                                        fs::canonicalize(ip_parent).map(|icp| &icp == tcp).unwrap_or(false)
                                    } else {
                                        false
                                    }
                                } else {
                                    false
                                };

                                if is_match {
                                    let stem = ipath.file_stem().unwrap_or_default();
                                    let tfile = t_files.join(stem);
                                    if tfile.exists() {
                                        matches.push((del_date, ipath, tfile, item_path));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // En son silinen en başta olacak şekilde DeletionDate azalan sırala
            matches.sort_by(|a, b| b.0.cmp(&a.0));

            if let Some((_, info_path, trash_file, orig_path)) = matches.into_iter().next() {
                let orig_p = PathBuf::from(&orig_path);
                planned.push(PlannedRestore {
                    trash_file,
                    target_path: orig_p,
                    info_file: Some(info_path),
                    orig_str: orig_path,
                });
            } else {
                return Err(format!("Çöp kutusunda eşleşen kayıt bulunamadı: {}", target));
            }
        }
    }

    // Şimdi taşıma işlemlerini yap:
    // 1. Önce normal kullanıcı yetkisiyle taşımayı dene
    let mut needs_elevation: Vec<PlannedRestore> = Vec::new();
    let mut success_restored: Vec<String> = Vec::new();

    for item in planned {
        if let Some(parent) = item.target_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match crate::backend::clipboard::move_item_inner(&item.trash_file, &item.target_path) {
            Ok(()) => {
                if let Some(ref ifile) = item.info_file {
                    let _ = fs::remove_file(ifile);
                }
                success_restored.push(item.orig_str);
            }
            Err(e) => {
                let err_lower = e.to_string().to_lowercase();
                if err_lower.contains("permission denied")
                    || err_lower.contains("access denied")
                    || err_lower.contains("işlem engellendi")
                    || err_lower.contains("operation not permitted")
                {
                    needs_elevation.push(item);
                } else {
                    return Err(format!("Geri yükleme taşınamadı: {}", e));
                }
            }
        }
    }

    // 2. Yetki gereken dosyalar varsa TEK SEFERDE toplu komut ile root çalıştır
    if !needs_elevation.is_empty() {
        let mut script_lines = Vec::new();
        for item in &needs_elevation {
            let src = item.trash_file.to_string_lossy().to_string();
            let dst = item.target_path.to_string_lossy().to_string();
            if let Some(parent) = item.target_path.parent() {
                script_lines.push(format!("mkdir -p {:?}", parent.to_string_lossy()));
            }
            script_lines.push(format!("mv {:?} {:?}", src, dst));
            script_lines.push(format!("chown -R $(id -u):$(id -g) {:?}", dst));
        }

        let full_cmd = script_lines.join(" && ");
        let ok = if let Some(pw) = crate::backend::fs_ops::get_root_password() {
            crate::backend::fs_ops::sudo_run_elevated_single("bash", &["-c", &full_cmd], &pw).is_ok()
        } else {
            std::process::Command::new("pkexec")
                .args(["bash", "-c", &full_cmd])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        };

        if !ok {
            return Err("Geri yükleme için Root (Sudo) yetkisi onaylanamadı".to_string());
        }

        for item in needs_elevation {
            if let Some(ref ifile) = item.info_file {
                let _ = fs::remove_file(ifile);
            }
            success_restored.push(item.orig_str);
        }
    }

    Ok(success_restored)
}

pub fn empty_trash() -> Result<(), String> {
    let trash_files = resolve_trash_dir();
    if let Some(trash_parent) = trash_files.parent() {
        let trash_info_dir = trash_parent.join("info");
        if trash_files.exists() {
            if let Ok(entries) = fs::read_dir(&trash_files) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        let _ = fs::remove_dir_all(&p);
                    } else {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
        }
        if trash_info_dir.exists() {
            if let Ok(entries) = fs::read_dir(&trash_info_dir) {
                for entry in entries.flatten() {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        Ok(())
    } else {
        Err("Trash dizini bulunamadı".to_string())
    }
}

pub fn rename_item(old_path: String, new_path: String) -> Result<(), String> {
    if let Err(e) = fs::rename(&old_path, &new_path) {
        if get_root_password().is_some() {
            sudo_run_elevated("mv", &[&old_path, &new_path]).map_err(|e2| format!("{}: {}", e, e2))
        } else {
            Err(e.to_string())
        }
    } else {
        Ok(())
    }
}

pub fn copy_item(src: String, dst: String) -> Result<(), String> {
    let src_path = PathBuf::from(&src);
    let dst_path = PathBuf::from(&dst);

    // Canonicalize or normalize to prevent self-copy
    let src_canon = std::fs::canonicalize(&src_path).unwrap_or_else(|_| src_path.clone());
    let dst_canon = std::fs::canonicalize(&dst_path).unwrap_or_else(|_| dst_path.clone());

    if src_canon == dst_canon {
        return Ok(()); // Dropped onto itself, no-op
    }

    if src_path.is_dir() {
        if dst_canon.starts_with(&src_canon) {
            return Err("Cannot copy a directory into itself or a subdirectory".into());
        }
        copy_dir_recursive(&src_path, &dst_path)
            .map_err(|e| e.to_string())
    } else {
        fs::copy(&src, &dst).map(|_| ()).map_err(|e| e.to_string())
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    let src_canon = std::fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
    let dst_canon = std::fs::canonicalize(dst).unwrap_or_else(|_| dst.to_path_buf());
    if src_canon == dst_canon || dst_canon.starts_with(&src_canon) {
        return Ok(()); // Guard against recursive loops
    }

    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let dst_path = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else {
            fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

pub fn move_item(src: String, dst: String) -> Result<(), String> {
    let src_path = PathBuf::from(&src);
    let dst_path = PathBuf::from(&dst);

    let src_canon = std::fs::canonicalize(&src_path).unwrap_or_else(|_| src_path.clone());
    let dst_canon = std::fs::canonicalize(&dst_path).unwrap_or_else(|_| dst_path.clone());

    if src_canon == dst_canon {
        return Ok(()); // Dropped onto itself, no-op
    }

    if src_path.is_dir() && dst_canon.starts_with(&src_canon) {
        return Err("Cannot move a directory into itself or a subdirectory".into());
    }

    fs::rename(&src, &dst).or_else(|_| {
        copy_item(src.clone(), dst.clone())?;
        let p = PathBuf::from(&src);
        if p.is_dir() {
            fs::remove_dir_all(&src).map_err(|e| e.to_string())
        } else {
            fs::remove_file(&src).map_err(|e| e.to_string())
        }
    })
}

pub fn get_drives() -> Vec<DriveInfo> {
    if let Ok(drives) = get_drives_via_findmnt() {
        if !drives.is_empty() {
            return drives;
        }
    }
    get_drives_fallback_df()
}

fn get_drives_via_findmnt() -> Result<Vec<DriveInfo>, String> {
    let out = Command::new("findmnt")
        .args(["-J", "-l"])
        .output()
        .map_err(|e| e.to_string())?;

    if !out.status.success() {
        return Err("findmnt failed".to_string());
    }

    let val: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| e.to_string())?;

    let filesystems = val["filesystems"].as_array()
        .ok_or_else(|| "missing filesystems array".to_string())?;

    let mut drives = Vec::new();
    let mut seen_mounts = std::collections::HashSet::new();

    for fs in filesystems {
        let source = fs["source"].as_str().unwrap_or("");
        let target = fs["target"].as_str().unwrap_or("");
        let fstype = fs["fstype"].as_str().unwrap_or("");

        if target.is_empty() || !source.starts_with("/dev/") {
            continue;
        }

        // Clean subvolume or bracketed source: "/dev/nvme0n1p3[/@]" -> "/dev/nvme0n1p3"
        let clean_dev = source.split('[').next().unwrap_or(source).to_string();

        // Snap loop filtrele
        if clean_dev.starts_with("/dev/loop") && target.starts_with("/var/lib/snapd") {
            continue;
        }

        if seen_mounts.contains(target) {
            continue;
        }
        seen_mounts.insert(target.to_string());

        let (total, used, available) = get_fs_statvfs(target).unwrap_or((0, 0, 0));
        let label_opt = fs["label"].as_str().and_then(|s| {
            if !s.is_empty() && s.trim().is_empty() {
                Some(s)
            } else {
                let t = s.trim();
                if t.is_empty() { None } else { Some(t) }
            }
        });
        let name = if let Some(lbl) = label_opt {
            lbl.to_string()
        } else if target == "/" {
            "Dosya Sistemi (/)".to_string()
        } else if target == "/home" {
            "Ana Dizin (/home)".to_string()
        } else if target == "/boot" || target == "/boot/efi" || target == "/efi" {
            format!("EFI Bölümü ({})", target)
        } else if crate::backend::mounts::is_windows_os_mount_dir(target) {
            "Yerel Disk (C:)".to_string()
        } else {
            target
                .split('/')
                .filter(|s| !s.is_empty())
                .last()
                .map(|s| s.to_string())
                .unwrap_or_else(|| clean_dev.clone())
        };

        drives.push(DriveInfo {
            device: clean_dev,
            mount_point: target.to_string(),
            total,
            used,
            available,
            fs_type: fstype.to_string(),
            name,
        });
    }

    Ok(drives)
}

fn get_fs_statvfs(path: &str) -> Option<(u64, u64, u64)> {
    use std::ffi::CString;
    use std::mem::MaybeUninit;
    let c_path = CString::new(path).ok()?;
    let mut stat: MaybeUninit<libc::statvfs> = MaybeUninit::uninit();
    if unsafe { libc::statvfs(c_path.as_ptr(), stat.as_mut_ptr()) } == 0 {
        let stat = unsafe { stat.assume_init() };
        let block_size = stat.f_frsize as u64;
        let total = stat.f_blocks as u64 * block_size;
        let available = stat.f_bavail as u64 * block_size;
        let free = stat.f_bfree as u64 * block_size;
        let used = total.saturating_sub(free);
        Some((total, used, available))
    } else {
        None
    }
}

fn get_drives_fallback_df() -> Vec<DriveInfo> {
    let output = Command::new("df")
        .args(["-h", "--output=source,target,size,used,avail,fstype"])
        .output();

    let Ok(out) = output else { return vec![]; };
    let text = String::from_utf8_lossy(&out.stdout);

    text.lines()
        .skip(1)
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 6 { return None; }
            let device = parts[0];
            let mount  = parts[1];

            if !device.starts_with("/dev/") { return None; }

            Some(DriveInfo {
                device: device.to_string(),
                mount_point: mount.to_string(),
                total: parse_human_size(parts[2]),
                used: parse_human_size(parts[3]),
                available: parse_human_size(parts[4]),
                fs_type: parts[5].to_string(),
                name: mount.split('/').last().unwrap_or(device).to_string(),
            })
        })
        .collect()
}

fn parse_human_size(s: &str) -> u64 {
    let s = s.trim();
    if s.is_empty() || s == "-" { return 0; }
    let (num, suffix) = s.split_at(s.len().saturating_sub(1));
    let base: f64 = num.parse().unwrap_or(0.0);
    match suffix {
        "G" => (base * 1_073_741_824.0) as u64,
        "M" => (base * 1_048_576.0) as u64,
        "K" => (base * 1_024.0) as u64,
        "T" => (base * 1_099_511_627_776.0) as u64,
        _ => base as u64,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchTypeFilter {
    All,
    Folders,
    Files,
    Images,
    Videos,
    Audio,
    Code,
    Documents,
    Archives,
}

impl Default for SearchTypeFilter {
    fn default() -> Self {
        Self::All
    }
}

impl SearchTypeFilter {
    pub fn all_filters() -> &'static [SearchTypeFilter] {
        &[
            Self::All,
            Self::Folders,
            Self::Files,
            Self::Images,
            Self::Videos,
            Self::Audio,
            Self::Code,
            Self::Documents,
            Self::Archives,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "Tümü",
            Self::Folders => "Klasör",
            Self::Files => "Dosya",
            Self::Images => "Görsel",
            Self::Videos => "Video",
            Self::Audio => "Ses",
            Self::Code => "Kod",
            Self::Documents => "Belge",
            Self::Archives => "Arşiv",
        }
    }

    pub fn matches(&self, is_dir: bool, ext_lower: &str) -> bool {
        match self {
            Self::All => true,
            Self::Folders => is_dir,
            Self::Files => !is_dir,
            Self::Images => !is_dir && matches!(ext_lower, "png"|"jpg"|"jpeg"|"webp"|"gif"|"bmp"|"ico"|"svg"|"tiff"|"avif"|"heic"|"heif"),
            Self::Videos => !is_dir && matches!(ext_lower, "mp4"|"mkv"|"avi"|"mov"|"webm"|"flv"|"wmv"|"m4v"|"ts"),
            Self::Audio => !is_dir && matches!(ext_lower, "mp3"|"flac"|"ogg"|"wav"|"aac"|"m4a"|"opus"|"wma"),
            Self::Code => !is_dir && matches!(
                ext_lower,
                "rs"|"py"|"js"|"ts"|"tsx"|"jsx"|"c"|"cpp"|"cc"|"h"|"hpp"|"go"|"java"|"kt"|"kts"
                |"cs"|"php"|"rb"|"sh"|"zsh"|"bash"|"fish"|"lua"|"sql"|"toml"|"yaml"|"yml"|"json"
                |"xml"|"html"|"css"|"scss"|"sass"|"nix"|"zig"|"vue"|"svelte"
            ),
            Self::Documents => !is_dir && matches!(
                ext_lower,
                "pdf"|"txt"|"md"|"doc"|"docx"|"odt"|"rtf"|"csv"|"xlsx"|"xls"|"pptx"|"ods"|"epub"|"org"
            ),
            Self::Archives => !is_dir && matches!(ext_lower, "zip"|"tar"|"gz"|"bz2"|"xz"|"7z"|"rar"|"zst"|"tgz"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchOptions {
    pub include_hidden: bool,
    pub include_trash: bool,
    pub recursive: bool,
    pub case_sensitive: bool,
    pub search_in_path: bool,
    pub type_filter: SearchTypeFilter,
    pub max_depth: usize,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            include_hidden: false,
            include_trash: false,
            recursive: true,
            case_sensitive: false,
            search_in_path: false,
            type_filter: SearchTypeFilter::All,
            max_depth: 10,
        }
    }
}

fn is_trash_path_str(p: &str) -> bool {
    let lower = p.to_lowercase();
    lower.contains("/.local/share/trash")
        || lower.contains("/.trash-")
        || lower.ends_with(".trashinfo")
}

pub fn search_files(
    root: String,
    query: String,
    max_results: Option<usize>,
) -> Vec<FileEntry> {
    search_files_with_options(root, query, SearchOptions::default(), max_results)
}

#[derive(Debug, Clone)]
pub struct SearchStreamUpdate {
    pub results: Vec<FileEntry>,
    pub scanned: usize,
    pub estimated_total: usize,
    pub done: bool,
}

pub fn search_files_with_options(
    root: String,
    query: String,
    opts: SearchOptions,
    max_results: Option<usize>,
) -> Vec<FileEntry> {
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut final_res = Vec::new();
    search_files_streaming(root, query, opts, max_results, &cancel, |upd| {
        if upd.done {
            final_res = upd.results;
        }
    });
    final_res
}

pub fn search_files_streaming<F>(
    root: String,
    query: String,
    opts: SearchOptions,
    max_results: Option<usize>,
    cancel: &std::sync::atomic::AtomicBool,
    mut on_update: F,
) where
    F: FnMut(SearchStreamUpdate),
{
    let limit = max_results.unwrap_or(usize::MAX).max(1);
    let q_raw = query.trim();
    let q_cmp = if opts.case_sensitive { q_raw.to_string() } else { q_raw.to_lowercase() };
    let match_all = q_cmp.is_empty() || q_cmp == "*";
    if match_all && opts.type_filter == SearchTypeFilter::All {
        on_update(SearchStreamUpdate {
            results: Vec::new(),
            scanned: 0,
            estimated_total: 1,
            done: true,
        });
        return;
    }

    let root_in_trash = is_trash_path_str(&root) || root.starts_with("trash:");
    let actual_root = if root.starts_with("trash:") {
        resolve_trash_dir().to_string_lossy().to_string()
    } else {
        root.clone()
    };
    let root_in_hidden = std::path::Path::new(&actual_root)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.starts_with('.'))
        .unwrap_or(false);

    let max_depth = if opts.recursive { opts.max_depth.max(1) } else { 1 };
    let scan_budget = max_results.map(|m| (m * 10).max(2000)).unwrap_or(usize::MAX);

    // İlk düzey öğe sayısından hızlı yaklaşık toplam tahmini
    let top_hint = std::fs::read_dir(&actual_root)
        .map(|rd| rd.count())
        .unwrap_or(16)
        .max(12);
    let mut estimated_total = if opts.recursive { top_hint.saturating_mul(22).max(160) } else { top_hint };

    // (priority_score, depth, is_dir_rank, lowercase_name, FileEntry)
    // FileEntry eşleşme anında bir kez oluşturulur; ara anlık görüntülerde tekrar stat yapılmaz.
    let mut ranked: Vec<(u8, usize, u8, String, FileEntry)> = Vec::new();
    let mut scanned: usize = 0;
    let mut last_batch_emit = std::time::Instant::now();
    let mut last_progress_emit = std::time::Instant::now();
    let mut last_emitted_len: usize = 0;
    let mut batches_emitted: usize = 0;

    let build_snapshot = |items: &[(u8, usize, u8, String, FileEntry)]| -> Vec<FileEntry> {
        let mut indices: Vec<usize> = (0..items.len()).collect();
        indices.sort_unstable_by(|&ia, &ib| {
            let a = &items[ia];
            let b = &items[ib];
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
        });
        indices
            .into_iter()
            .take(limit)
            .map(|idx| items[idx].4.clone())
            .collect()
    };

    let walker = WalkDir::new(&actual_root)
        .max_depth(max_depth)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            let path_str = e.path().to_string_lossy();

            if !opts.include_trash && !root_in_trash && is_trash_path_str(&path_str) {
                return false;
            }
            if !opts.include_hidden && !root_in_hidden && name.starts_with('.') {
                return false;
            }
            if e.file_type().is_dir() && !opts.include_hidden && matches!(name.as_ref(), "node_modules" | "__pycache__") {
                return false;
            }
            true
        });

    for entry in walker.filter_map(|e| e.ok()) {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        if entry.depth() == 0 {
            continue;
        }
        scanned += 1;
        if scanned >= estimated_total.saturating_sub(24) {
            estimated_total = (scanned as f64 * 1.45).ceil() as usize + 40;
        }

        let path = entry.path();
        let name = entry.file_name().to_string_lossy();
        let is_dir = entry.file_type().is_dir();

        if !opts.include_trash && !root_in_trash && name.ends_with(".trashinfo") {
            continue;
        }

        let ext_lower = if is_dir {
            String::new()
        } else {
            path.extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        };

        if !opts.type_filter.matches(is_dir, &ext_lower) {
            if last_progress_emit.elapsed() >= std::time::Duration::from_millis(140) {
                last_progress_emit = std::time::Instant::now();
                on_update(SearchStreamUpdate {
                    results: Vec::new(),
                    scanned,
                    estimated_total,
                    done: false,
                });
            }
            continue;
        }

        let name_cmp = if opts.case_sensitive { name.to_string() } else { name.to_lowercase() };
        let rel_path_cmp = if opts.search_in_path {
            let stripped = path.strip_prefix(&actual_root).unwrap_or(path).to_string_lossy();
            if opts.case_sensitive { stripped.to_string() } else { stripped.to_lowercase() }
        } else {
            String::new()
        };

        let priority = if match_all {
            1
        } else if name_cmp == q_cmp {
            0
        } else if name_cmp.starts_with(&q_cmp) {
            1
        } else if name_cmp.contains(&q_cmp) {
            2
        } else if opts.search_in_path && rel_path_cmp.contains(&q_cmp) {
            3
        } else {
            if last_progress_emit.elapsed() >= std::time::Duration::from_millis(140) {
                last_progress_emit = std::time::Instant::now();
                on_update(SearchStreamUpdate {
                    results: Vec::new(),
                    scanned,
                    estimated_total,
                    done: false,
                });
            }
            continue;
        };

        if let Some(fe) = build_entry(path) {
            ranked.push((
                priority,
                entry.depth(),
                if is_dir { 0 } else { 1 },
                name.to_lowercase(),
                fe,
            ));
        }

        // Kademeli akış temposu:
        // 0: İlk ~5 eşleşme / 50ms -> hemen görünür
        // 1: Sonraki ~25 eşleşme / 450ms -> listeyi hızlı doldurur
        // 2: ~200 eşleşme veya 2.5 sn -> kullanıcı sonuçları rahatça inceleyebilsin
        // 3+: ~350 eşleşme veya 5 sn -> büyük ağaçlarda satırlar uçup gitmez
        let elapsed_since_batch = last_batch_emit.elapsed();
        let new_hits = ranked.len().saturating_sub(last_emitted_len);
        let (batch_min_hits, max_wait) = match batches_emitted {
            0 => (5usize, std::time::Duration::from_millis(50)),
            1 => (25usize, std::time::Duration::from_millis(450)),
            2 => (200usize, std::time::Duration::from_millis(2500)),
            _ => (350usize, std::time::Duration::from_millis(5000)),
        };
        let should_flush_batch = !ranked.is_empty()
            && ranked.len() > last_emitted_len
            && (new_hits >= batch_min_hits || elapsed_since_batch >= max_wait);

        if should_flush_batch {
            batches_emitted += 1;
            last_emitted_len = ranked.len();
            last_batch_emit = std::time::Instant::now();
            last_progress_emit = last_batch_emit;
            on_update(SearchStreamUpdate {
                results: build_snapshot(&ranked),
                scanned,
                estimated_total,
                done: false,
            });
        } else if last_progress_emit.elapsed() >= std::time::Duration::from_millis(140) {
            // İlerleme çubuğu pürüzsüz aksın ama satır sırası bekleme süresince sabit kalsın
            last_progress_emit = std::time::Instant::now();
            on_update(SearchStreamUpdate {
                results: Vec::new(),
                scanned,
                estimated_total,
                done: false,
            });
        }

        if ranked.len() >= scan_budget {
            break;
        }
    }

    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }

    on_update(SearchStreamUpdate {
        results: build_snapshot(&ranked),
        scanned,
        estimated_total: scanned.max(1),
        done: true,
    });
}

// ---- Bookmark CRUD ----

fn bookmarks_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("bookmarks.json")
}

pub fn get_bookmarks() -> Vec<Bookmark> {
    let path = bookmarks_path();
    if !path.exists() {
        return default_bookmarks();
    }
    let data = fs::read_to_string(&path).unwrap_or_default();
    let mut bms: Vec<Bookmark> = serde_json::from_str(&data)
        .unwrap_or_else(|_| default_bookmarks());

    // Pinned önce, sonra order'a göre sırala
    bms.sort_by(|a, b| {
        match (a.pinned, b.pinned) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.order.cmp(&b.order),
        }
    });

    bms
}

fn default_bookmarks() -> Vec<Bookmark> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/root"));
    vec![
        Bookmark {
            name: "Home".into(),
            path: home.to_string_lossy().to_string(),
            icon: "home".into(),
            pinned: true,
            order: 0,
            color: String::new(),
        },
        Bookmark {
            name: "Desktop".into(),
            path: home.join("Desktop").to_string_lossy().to_string(),
            icon: "desktop".into(),
            pinned: false,
            order: 1,
            color: String::new(),
        },
        Bookmark {
            name: "Downloads".into(),
            path: home.join("Downloads").to_string_lossy().to_string(),
            icon: "download".into(),
            pinned: false,
            order: 2,
            color: String::new(),
        },
        Bookmark {
            name: "Documents".into(),
            path: home.join("Documents").to_string_lossy().to_string(),
            icon: "document".into(),
            pinned: false,
            order: 3,
            color: String::new(),
        },
        Bookmark {
            name: "Pictures".into(),
            path: home.join("Pictures").to_string_lossy().to_string(),
            icon: "image".into(),
            pinned: false,
            order: 4,
            color: String::new(),
        },
        Bookmark {
            name: "Music".into(),
            path: home.join("Music").to_string_lossy().to_string(),
            icon: "music".into(),
            pinned: false,
            order: 5,
            color: String::new(),
        },
        Bookmark {
            name: "Videos".into(),
            path: home.join("Videos").to_string_lossy().to_string(),
            icon: "video".into(),
            pinned: false,
            order: 6,
            color: String::new(),
        },
        Bookmark {
            name: "Root".into(),
            path: "/".into(),
            icon: "hdd".into(),
            pinned: false,
            order: 7,
            color: String::new(),
        },
        Bookmark {
            name: "Media".into(),
            path: "/run/media".into(),
            icon: "hdd".into(),
            pinned: false,
            order: 8,
            color: String::new(),
        },
    ]
}

fn get_next_bookmark_order() -> i32 {
    let bms = get_bookmarks();
    bms.iter().map(|b| b.order).max().unwrap_or(0) + 1
}

/// Basit bookmark ekleme (eski API uyumu)
pub fn add_bookmark(name: String, path: String) -> Result<(), String> {
    let order = get_next_bookmark_order();
    let bm = Bookmark {
        name,
        path,
        icon: "folder".to_string(),
        pinned: false,
        order,
        color: String::new(),
    };
    add_bookmark_full(bm)
}

/// Tam bookmark ekleme (icon, pinned, color ile)
pub fn add_bookmark_full(bm: Bookmark) -> Result<(), String> {
    let mut bms = get_bookmarks();
    // Aynı path zaten varsa güncelle
    if let Some(existing) = bms.iter_mut().find(|b| b.path == bm.path) {
        *existing = bm;
    } else {
        bms.push(bm);
    }
    save_bookmarks(&bms)
}

pub fn remove_bookmark(path: String) -> Result<(), String> {
    let bm: Vec<Bookmark> = get_bookmarks()
        .into_iter()
        .filter(|b| b.path != path)
        .collect();
    save_bookmarks(&bm)
}

/// Kullanıcının sistemindeki temel klasörleri (Home, Desktop, Downloads, Documents, Pictures, Music, Videos) döndürür.
pub fn standard_place_bookmarks() -> Vec<Bookmark> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/root"));
    let specs: [(&str, Option<PathBuf>, &str, &str); 7] = [
        ("Home", Some(home.clone()), "", "home"),
        ("Desktop", dirs::desktop_dir(), "Desktop", "desktop"),
        ("Downloads", dirs::download_dir(), "Downloads", "download"),
        ("Documents", dirs::document_dir(), "Documents", "document"),
        ("Pictures", dirs::picture_dir(), "Pictures", "image"),
        ("Music", dirs::audio_dir(), "Music", "music"),
        ("Videos", dirs::video_dir(), "Videos", "video"),
    ];

    let mut out = Vec::new();
    for (idx, (label, xdg_opt, fallback_sub, icon)) in specs.into_iter().enumerate() {
        let dir = xdg_opt
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| if fallback_sub.is_empty() { home.clone() } else { home.join(fallback_sub) });
        if dir.is_dir() {
            out.push(Bookmark {
                name: label.to_string(),
                path: dir.to_string_lossy().to_string(),
                icon: icon.to_string(),
                pinned: idx == 0,
                order: idx as i32,
                color: String::new(),
            });
        }
    }
    out
}

/// Mevcut yer imi listesini temel klasörlerle (Desktop, Downloads, Pictures, Videos...) yinelenmeden birleştirir.
pub fn merge_bookmarks_with_standard_places(base: &[Bookmark]) -> Vec<Bookmark> {
    let norm = |p: &str| {
        let trimmed = p.trim_end_matches('/');
        if trimmed.is_empty() { "/".to_string() } else { trimmed.to_string() }
    };
    let mut merged: Vec<Bookmark> = base.to_vec();
    let mut seen: std::collections::HashSet<String> = merged.iter().map(|b| norm(&b.path)).collect();
    for place in standard_place_bookmarks() {
        let key = norm(&place.path);
        if seen.insert(key) {
            merged.push(place);
        }
    }
    merged
}

/// Temel klasörleri kalıcı bookmarks.json dosyasına ekler.
pub fn ensure_standard_places_in_bookmarks() -> Result<Vec<Bookmark>, String> {
    let cur = get_bookmarks();
    let merged = merge_bookmarks_with_standard_places(&cur);
    save_bookmarks(&merged)?;
    Ok(merged)
}

fn save_bookmarks(bm: &[Bookmark]) -> Result<(), String> {
    let path = bookmarks_path();
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let data = serde_json::to_string_pretty(bm).map_err(|e| e.to_string())?;
    fs::write(&path, data).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_delete_item_in_trash_is_permanent() {
        let trash_dir = resolve_trash_dir();
        let test_file = trash_dir.join("test_trash_permanent_del.txt");
        let _ = fs::write(&test_file, "temporary content");
        assert!(test_file.exists());

        // Create dummy trashinfo
        if let Some(parent) = trash_dir.parent() {
            let info_file = parent.join("info").join("test_trash_permanent_del.txt.trashinfo");
            let _ = fs::write(&info_file, "[Trash Info]\nPath=/dummy\n");
            assert!(info_file.exists());

            // Delete item from trash
            let res = delete_item(test_file.to_string_lossy().to_string(), false);
            assert!(res.is_ok());
            assert!(!test_file.exists());
            assert!(!info_file.exists());
        }
    }

    #[test]
    fn test_restore_from_trash() {
        let trash_dir = resolve_trash_dir();
        let orig_file = "/tmp/test_orig_restore_file.txt";
        let _ = fs::remove_file(orig_file);

        let trash_file = trash_dir.join("test_orig_restore_file.txt");
        let _ = fs::write(&trash_file, "restored content");
        assert!(trash_file.exists());

        if let Some(parent) = trash_dir.parent() {
            let info_file = parent.join("info").join("test_orig_restore_file.txt.trashinfo");
            let _ = fs::write(&info_file, format!("[Trash Info]\nPath={}\n", orig_file));
            assert!(info_file.exists());

            // 1. Restore by trash file path
            let res = restore_from_trash(&trash_file.to_string_lossy());
            assert!(res.is_ok(), "Restore failed with error: {:?}", res.as_ref().err());
            assert_eq!(res.unwrap(), orig_file);
            assert!(PathBuf::from(orig_file).exists());
            assert!(!trash_file.exists());
            assert!(!info_file.exists());

            let _ = fs::remove_file(orig_file);
        }
    }

    #[test]
    fn test_delete_and_restore_real_flow() {
        let test_file = "/home/aiuser/test_real_delete_flow.txt";
        let _ = fs::write(test_file, "delete flow test content");
        assert!(Path::new(test_file).exists());

        let res = delete_item(test_file.to_string(), false);
        assert!(res.is_ok(), "delete_item failed: {:?}", res.err());
        assert!(!Path::new(test_file).exists());

        // Now test restore_from_trash using original path (Undo path)
        let restore_res = restore_from_trash(test_file);
        println!("Restore result: {:?}", restore_res);
        assert!(restore_res.is_ok(), "restore_from_trash failed: {:?}", restore_res.err());
        assert!(Path::new(test_file).exists());
        let _ = fs::remove_file(test_file);
    }

    #[test]
    fn test_delete_and_restore_via_symlink() {
        let real_dir = "/home/aiuser/test_real_symlink_dir";
        let sym_dir = "/home/aiuser/test_symlink_dir";
        let _ = fs::create_dir_all(real_dir);
        let _ = fs::remove_file(sym_dir);
        let _ = std::os::unix::fs::symlink(real_dir, sym_dir);

        let real_file = format!("{}/file.txt", real_dir);
        let sym_file = format!("{}/file.txt", sym_dir);
        let _ = fs::write(&real_file, "symlink test");

        let res = delete_item(sym_file.clone(), false);
        assert!(res.is_ok(), "delete_item via symlink failed: {:?}", res.err());
        assert!(!Path::new(&real_file).exists());

        // Restore using sym_file (the path recorded by undo!)
        let restore_res = restore_from_trash(&sym_file);
        assert!(restore_res.is_ok(), "restore_from_trash via symlink failed: {:?}", restore_res.err());
        assert!(Path::new(&real_file).exists());

        let _ = fs::remove_file(&real_file);
        let _ = fs::remove_dir_all(real_dir);
        let _ = fs::remove_file(sym_dir);
    }

    #[test]
    fn test_batch_delete_and_undo() {
        let _guard = crate::backend::clipboard::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = "/home/aiuser/test_batch_del_undo_dir";
        let _ = fs::create_dir_all(dir);
        let f1 = format!("{}/f1.txt", dir);
        let f2 = format!("{}/f2.txt", dir);
        let f3 = format!("{}/f3.txt", dir);
        let _ = fs::write(&f1, "1");
        let _ = fs::write(&f2, "2");
        let _ = fs::write(&f3, "3");

        let mut undos = Vec::new();
        for f in [&f1, &f2, &f3] {
            assert!(delete_item(f.to_string(), false).is_ok());
            undos.push(crate::backend::clipboard::UndoAction::Delete {
                path: f.to_string(),
                was_dir: false,
            });
        }
        assert!(!Path::new(&f1).exists());
        assert!(!Path::new(&f2).exists());
        assert!(!Path::new(&f3).exists());

        crate::backend::clipboard::push_undo_batch(undos).unwrap();

        let undo_res = crate::backend::clipboard::undo_last();
        assert!(undo_res.is_ok(), "Batch undo failed: {:?}", undo_res.err());
        assert!(Path::new(&f1).exists());
        assert!(Path::new(&f2).exists());
        assert!(Path::new(&f3).exists());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_search_files_streaming_and_cancellation() {
        use std::sync::atomic::AtomicBool;
        let tmp_root = "/tmp/arch_exp_stream_search_test";
        let sub = format!("{}/nested", tmp_root);
        let _ = fs::remove_dir_all(tmp_root);
        fs::create_dir_all(&sub).unwrap();
        for i in 0..25 {
            let dir = if i % 2 == 0 { tmp_root } else { &sub };
            fs::write(format!("{}/lordblue_item_{:02}.txt", dir, i), "x").unwrap();
        }

        let cancel = AtomicBool::new(false);
        let mut updates: Vec<SearchStreamUpdate> = Vec::new();
        let opts = SearchOptions {
            recursive: true,
            ..Default::default()
        };
        search_files_streaming(
            tmp_root.to_string(),
            "lordblue".to_string(),
            opts.clone(),
            None,
            &cancel,
            |u| updates.push(u),
        );

        assert!(updates.len() >= 2, "expected incremental streaming update(s) before done, got {}", updates.len());
        let first_partial = &updates[0];
        assert!(!first_partial.done, "first streaming update should arrive before full completion");
        assert!(!first_partial.results.is_empty());

        let last = updates.last().unwrap();
        assert!(last.done);
        assert_eq!(last.results.len(), 25);
        assert!(last.scanned >= 25);

        // Cancellation test
        let cancel_now = AtomicBool::new(true);
        let mut cancelled_updates = Vec::new();
        search_files_streaming(
            tmp_root.to_string(),
            "lordblue".to_string(),
            opts,
            None,
            &cancel_now,
            |u| cancelled_updates.push(u),
        );
        assert!(
            cancelled_updates.last().map(|u| u.results.len()).unwrap_or(0) < 25,
            "cancelled walk should not complete all items"
        );

        let _ = fs::remove_dir_all(tmp_root);
    }

    #[test]
    fn test_search_streaming_no_500_cap() {
        use std::sync::atomic::AtomicBool;
        let tmp_root = "/tmp/arch_exp_no_500_cap_test";
        let _ = fs::remove_dir_all(tmp_root);
        fs::create_dir_all(tmp_root).unwrap();
        for i in 0..560 {
            fs::write(format!("{}/deep_many_{:03}.txt", tmp_root, i), "x").unwrap();
        }

        let cancel = AtomicBool::new(false);
        let mut updates = Vec::new();
        search_files_streaming(
            tmp_root.to_string(),
            "deep_many".to_string(),
            SearchOptions {
                recursive: true,
                ..Default::default()
            },
            None,
            &cancel,
            |u| updates.push(u),
        );

        let first = updates.first().expect("must emit early batch");
        assert!(!first.done, "first batch should stream before completion");
        assert!(first.results.len() < 100, "early batch should arrive quickly without waiting for 560 items, got {}", first.results.len());

        let last = updates.last().unwrap();
        assert!(last.done);
        assert_eq!(last.results.len(), 560, "recursive search must not cap at 500 results");

        let _ = fs::remove_dir_all(tmp_root);
    }

    #[test]
    fn test_merge_bookmarks_with_standard_places_dedup() {
        let custom = vec![Bookmark {
            name: "ÖzelKlasör".into(),
            path: "/tmp".into(),
            icon: "folder".into(),
            pinned: true,
            order: 0,
            color: String::new(),
        }];
        let merged = merge_bookmarks_with_standard_places(&custom);
        assert_eq!(merged[0].name, "ÖzelKlasör");

        // Repeating merge keeps entries deduplicated
        let merged_again = merge_bookmarks_with_standard_places(&merged);
        assert_eq!(merged.len(), merged_again.len());

        // If home exists on this machine, it is included once
        if let Some(home) = dirs::home_dir() {
            if home.is_dir() {
                let home_str = home.to_string_lossy().to_string();
                let count = merged_again
                    .iter()
                    .filter(|b| b.path.trim_end_matches('/') == home_str.trim_end_matches('/'))
                    .count();
                assert_eq!(count, 1);
            }
        }
    }
}

