// open_with.rs — mime detection + .desktop parser + app launcher
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub icon: Option<String>,
    pub comment: Option<String>,
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenWithInfo {
    pub mime_type: String,
    pub default_app: Option<String>,
    pub apps: Vec<AppEntry>,
    pub recommended_apps: Vec<AppEntry>,
}

fn app_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
    ];
    if let Some(home) = dirs::home_dir() {
        dirs.insert(0, home.join(".local/share/applications"));
    }
    dirs
}

fn parse_desktop_file(path: &Path) -> Option<(AppEntry, Vec<String>)> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name = String::new();
    let mut exec = String::new();
    let mut icon: Option<String> = None;
    let mut comment: Option<String> = None;
    let mut categories: Vec<String> = vec![];
    let mut mime_types: Vec<String> = vec![];
    let mut no_display = false;

    for line in content.lines() {
        let line = line.trim();
        if line == "[Desktop Entry]" { in_entry = true; continue; }
        if line.starts_with('[') && line != "[Desktop Entry]" { if in_entry { break; } continue; }
        if !in_entry || line.starts_with('#') || line.is_empty() { continue; }
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "Name"      => { if name.is_empty() { name = v.trim().into(); } }
                "Exec"      => { if exec.is_empty() { exec = v.trim().into(); } }
                "Icon"      => { icon = Some(v.trim().into()); }
                "Comment"   => { comment = Some(v.trim().into()); }
                "Categories"=> { categories = v.trim().split(';').filter(|s| !s.is_empty()).map(String::from).collect(); }
                "MimeType"  => { mime_types = v.trim().split(';').filter(|s| !s.is_empty()).map(String::from).collect(); }
                "NoDisplay" => {
                    let val = v.trim().eq_ignore_ascii_case("true");
                    // wine.desktop NoDisplay=true olsa bile dosya açıcı olarak geçerlidir!
                    let is_wine = path.file_name().and_then(|n| n.to_str()) == Some("wine.desktop");
                    if !is_wine {
                        no_display = val;
                    }
                }
                "Type"      => { if v.trim() != "Application" { return None; } }
                _ => {}
            }
        }
    }
    if name.is_empty() || exec.is_empty() || no_display { return None; }
    let id = path.file_name()?.to_string_lossy().to_string();
    Some((AppEntry { id, name, exec, icon, comment, categories }, mime_types))
}

fn build_mime_index() -> HashMap<String, Vec<AppEntry>> {
    let mut index: HashMap<String, Vec<AppEntry>> = HashMap::new();
    let mut seen = std::collections::HashSet::new();
    for dir in app_dirs() {
        let Ok(read) = fs::read_dir(&dir) else { continue };
        for entry in read.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") { continue; }
            let Some((app, mimes)) = parse_desktop_file(&path) else { continue };
            if seen.contains(&app.id) { continue; }
            seen.insert(app.id.clone());
            for mime in mimes { index.entry(mime).or_default().push(app.clone()); }
        }
    }
    index
}

// ── Cached MIME & Desktop Application Registry ─────────────────────────────────
static MIME_INDEX_CACHE: std::sync::RwLock<Option<HashMap<String, Vec<AppEntry>>>> = std::sync::RwLock::new(None);
static ICON_PATH_CACHE: std::sync::RwLock<Option<HashMap<String, Option<PathBuf>>>> = std::sync::RwLock::new(None);

fn get_cached_mime_index() -> HashMap<String, Vec<AppEntry>> {
    if let Ok(guard) = MIME_INDEX_CACHE.read() {
        if let Some(ref map) = *guard {
            return map.clone();
        }
    }
    let map = build_mime_index();
    if let Ok(mut guard) = MIME_INDEX_CACHE.write() {
        *guard = Some(map.clone());
    }
    map
}

pub fn get_curated_recommendations(ext: &str) -> &'static [&'static str] {
    match ext {
        "blend" => &["blender.desktop", "org.blender.Blender.desktop"],
        "psd" | "xcf" => &[
            "gimp.desktop", "org.gimp.GIMP.desktop",
            "krita.desktop", "org.kde.krita.desktop",
        ],
        "kra" => &["krita.desktop", "org.kde.krita.desktop"],
        "ase" | "aseprite" => &["aseprite.desktop", "org.aseprite.Aseprite.desktop"],
        "stl" | "3mf" | "obj" | "fbx" | "gltf" | "glb" | "dae" => &[
            "blender.desktop", "org.blender.Blender.desktop",
            "prusa-slicer.desktop", "org.prusa3d.PrusaSlicer.desktop",
            "cura.desktop", "com.ultimaker.cura.desktop",
            "org.freecad.FreeCAD.desktop", "freecad.desktop",
        ],
        "svg" | "ai" | "eps" => &[
            "org.inkscape.Inkscape.desktop", "inkscape.desktop",
        ],
        "epub" | "mobi" | "azw" | "azw3" => &[
            "com.github.johnfactotum.Foliate.desktop", "foliate.desktop",
            "calibre-gui.desktop",
        ],
        "cbz" | "cbr" | "cb7" => &[
            "mcomix.desktop", "yacreader.desktop",
        ],
        "kdbx" => &[
            "org.keepassxc.KeePassXC.desktop", "keepassxc.desktop",
        ],
        "torrent" => &[
            "org.qbittorrent.qBittorrent.desktop", "qbittorrent.desktop",
            "transmission-gtk.desktop", "transmission-qt.desktop",
        ],
        "flac" | "wav" | "ogg" | "opus" | "m4a" | "aac" | "mp3" => &[
            "audacity.desktop", "org.audacityteam.Audacity.desktop",
            "vlc.desktop", "org.videolan.VLC.desktop",
            "mpv.desktop", "io.mpv.Mpv.desktop",
        ],
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "wmv" => &[
            "mpv.desktop", "io.mpv.Mpv.desktop",
            "vlc.desktop", "org.videolan.VLC.desktop",
        ],
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "html" | "css" | "c" | "cpp" | "h" | "hpp" | "json" | "toml" | "yaml" | "yml" | "sh" | "lua" | "go" | "java" => &[
            "code.desktop", "com.visualstudio.code.desktop",
            "codium.desktop", "com.vscodium.codium.desktop",
            "kate.desktop", "org.kde.kate.desktop",
            "sublime_text.desktop", "sublime-text.desktop",
            "geany.desktop",
        ],
        _ => &[],
    }
}

pub fn get_open_with_info(path: String) -> Result<OpenWithInfo, String> {
    // 1. Önce dosya uzantısından anında tespit et (process spawn etmeden 0ms)
    let p = Path::new(&path);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mime = match ext.as_str() {
        "exe" | "msi" | "bat" | "cmd" => "application/x-ms-dos-executable".to_string(),
        "blend" => "application/x-blender".to_string(),
        "kra" => "application/x-krita".to_string(),
        "ase" | "aseprite" => "image/x-aseprite".to_string(),
        "stl" => "model/stl".to_string(),
        "obj" => "model/obj".to_string(),
        "fbx" => "application/octet-stream".to_string(),
        "gltf" => "model/gltf+json".to_string(),
        "glb" => "model/gltf-binary".to_string(),
        "dae" => "model/vnd.collada+xml".to_string(),
        "psd" => "image/vnd.adobe.photoshop".to_string(),
        "xcf" => "image/x-xcf".to_string(),
        "svg" => "image/svg+xml".to_string(),
        "epub" => "application/epub+zip".to_string(),
        "cbz" => "application/vnd.comicbook+zip".to_string(),
        "cbr" => "application/vnd.comicbook-rar".to_string(),
        "torrent" => "application/x-bittorrent".to_string(),
        "kdbx" => "application/x-keepass2".to_string(),
        _ => {
            mime_guess::from_path(p)
                .first()
                .map(|m| m.to_string())
                .or_else(|| {
                    // Sadece uzantısız dosyalarda xdg-mime fallback'i çalıştır
                    let out = Command::new("xdg-mime").args(["query", "filetype", &path]).output().ok()?;
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if s.is_empty() || s == "inode/x-empty" { None } else { Some(s) }
                })
                .unwrap_or_else(|| "application/octet-stream".to_string())
        }
    };

    let index = get_cached_mime_index();
    let apps = index.get(&mime).cloned().unwrap_or_default();

    // Gerçek sistem varsayılanını bul (xdg-mime query default <mime> veya mimeapps.list)
    let default_app = {
        let mut def = None;
        if let Ok(out) = Command::new("xdg-mime").args(["query", "default", &mime]).output() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() && (s.ends_with(".desktop") || !s.contains('/')) {
                def = Some(s);
            }
        }
        if def.is_none() {
            if let Some(config_dir) = dirs::config_dir() {
                let mimeapps = config_dir.join("mimeapps.list");
                if let Ok(content) = fs::read_to_string(mimeapps) {
                    let mut in_defaults = false;
                    for line in content.lines() {
                        let l = line.trim();
                        if l == "[Default Applications]" {
                            in_defaults = true;
                            continue;
                        } else if l.starts_with('[') {
                            in_defaults = false;
                        }
                        if in_defaults && l.starts_with(&format!("{}=", mime)) {
                            if let Some(val) = l.split('=').nth(1) {
                                let first = val.split(';').next().unwrap_or("").trim();
                                if !first.is_empty() {
                                    def = Some(first.to_string());
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
        def
    };

    // Akıllı ve küratörlü uygulama önerileri (asla default'un üstüne yazmaz, ayrı bir öneri listesi sunar)
    let mut recommended_apps = Vec::new();
    let curated_ids = get_curated_recommendations(&ext);
    for &cid in curated_ids.iter() {
        if let Some(entry) = apps.iter().find(|a| a.id.eq_ignore_ascii_case(cid)).cloned() {
            if !recommended_apps.iter().any(|a: &AppEntry| a.id.eq_ignore_ascii_case(&entry.id)) {
                recommended_apps.push(entry);
            }
        } else if let Some(entry) = find_desktop_entry_by_id(cid) {
            if !recommended_apps.iter().any(|a: &AppEntry| a.id.eq_ignore_ascii_case(&entry.id)) {
                recommended_apps.push(entry);
            }
        }
    }

    // Eğer exe/msi/bat ise ve listede wine yoksa önerilere ekle
    if matches!(ext.as_str(), "exe" | "msi" | "bat" | "cmd") {
        if !recommended_apps.iter().any(|a| a.id == "wine.desktop" || a.name.to_lowercase().contains("wine")) {
            if let Some(wine_entry) = find_desktop_entry_by_id("wine.desktop") {
                recommended_apps.push(wine_entry);
            } else if Command::new("which").arg("wine").output().map(|o| o.status.success()).unwrap_or(false) {
                recommended_apps.push(AppEntry {
                    id: "wine.desktop".to_string(),
                    name: "Wine Windows Program Loader".to_string(),
                    exec: "wine start /unix %f".to_string(),
                    icon: Some("wine".to_string()),
                    comment: Some("Windows uygulamalarını Wine ile çalıştır".to_string()),
                    categories: vec!["Utility".to_string()],
                });
            }
        }
    }

    Ok(OpenWithInfo { mime_type: mime, default_app, apps, recommended_apps })
}

pub fn find_desktop_entry_by_id(id: &str) -> Option<AppEntry> {
    for dir in app_dirs() {
        let p = dir.join(id);
        if p.exists() {
            if let Some((app, _)) = parse_desktop_file(&p) {
                return Some(app);
            }
        }
    }
    None
}

fn safe_exec_parent(path: &str) -> PathBuf {
    let p = Path::new(path);
    if let Some(parent) = p.parent() {
        if std::fs::read_dir(parent).is_ok() {
            return parent.to_path_buf();
        }
    }
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn open_with_app(path: String, desktop_id: String) -> Result<(), String> {
    let real_path = if std::fs::File::open(&path).is_err() {
        crate::backend::fs_ops::make_file_readable_for_user(&path, None).unwrap_or(path.clone())
    } else {
        path
    };
    let parent = safe_exec_parent(&real_path);

    // Wine veya custom desktop için özel çalıştırma desteği
    if desktop_id == "wine.desktop" || desktop_id == "wine" {
        return open_with_wine(&real_path);
    }

    // İlk olarak .desktop dosyasını bulup içindeki Exec satırını güvenle parse et
    if let Some(app) = find_desktop_entry_by_id(&desktop_id) {
        if app.exec.contains("wine") {
            return open_with_wine(&real_path);
        }
        return open_with_exec(real_path, app.exec);
    }

    // gtk-launch fallback
    let status = Command::new("gtk-launch").arg(&desktop_id).arg(&real_path).current_dir(&parent).spawn();
    if let Ok(_) = status {
        return Ok(());
    }

    // xdg-open fallback
    Command::new("xdg-open").arg(&real_path).current_dir(&parent).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn open_with_wine(path: &str) -> Result<(), String> {
    use std::process::Stdio;
    let safe_parent = safe_exec_parent(path);
    // 1. wine start /unix <path> (arka planda sessizce başlat — terminal açma!)
    let res = Command::new("wine")
        .args(["start", "/unix", path])
        .current_dir(&safe_parent)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if res.is_ok() {
        return Ok(());
    }
    // 2. Doğrudan wine <path>
    Command::new("wine")
        .arg(path)
        .current_dir(&safe_parent)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Wine çalıştırma hatası: {}", e))?;
    Ok(())
}

pub fn set_default_app(mime_type: String, desktop_id: String) -> Result<(), String> {
    // 1. xdg-mime ile ayarla
    let _ = Command::new("xdg-mime").args(["default", &desktop_id, &mime_type]).status();

    // 2. ~/.config/mimeapps.list dosyasına doğrudan [Default Applications] altına yaz
    if let Some(config_dir) = dirs::config_dir() {
        let _ = fs::create_dir_all(&config_dir);
        let mimeapps = config_dir.join("mimeapps.list");
        let content = fs::read_to_string(&mimeapps).unwrap_or_default();
        let mut lines: Vec<String> = content.lines().map(String::from).collect();

        let mut in_defaults = false;
        let mut found_section = false;
        let mut updated = false;

        for line in &mut lines {
            let l = line.trim();
            if l == "[Default Applications]" {
                in_defaults = true;
                found_section = true;
                continue;
            } else if l.starts_with('[') {
                in_defaults = false;
            }
            if in_defaults && l.starts_with(&format!("{}=", mime_type)) {
                *line = format!("{}={}", mime_type, desktop_id);
                updated = true;
                break;
            }
        }

        if !updated {
            if found_section {
                if let Some(pos) = lines.iter().position(|l| l.trim() == "[Default Applications]") {
                    lines.insert(pos + 1, format!("{}={}", mime_type, desktop_id));
                }
            } else {
                lines.push(String::new());
                lines.push("[Default Applications]".to_string());
                lines.push(format!("{}={}", mime_type, desktop_id));
            }
        }

        let _ = fs::write(&mimeapps, lines.join("\n") + "\n");
    }

    Ok(())
}

pub fn reset_default_for_mime(mime_type: String) -> Result<(), String> {
    let mimeapps = dirs::config_dir().ok_or("no config dir")?.join("mimeapps.list");
    let content = fs::read_to_string(&mimeapps).unwrap_or_default();
    let filtered: Vec<&str> = content.lines()
        .filter(|l| !l.trim().starts_with(&format!("{}=", mime_type)))
        .collect();
    fs::write(&mimeapps, filtered.join("\n") + "\n").map_err(|e| e.to_string())
}

// ─── Custom app storage ───────────────────────────────────────────────────────

fn custom_apps_path() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("custom_apps.json")
}

pub fn load_custom_apps() -> Vec<AppEntry> {
    let p = custom_apps_path();
    if !p.exists() { return vec![]; }
    let data = fs::read_to_string(&p).unwrap_or_default();
    serde_json::from_str(&data).unwrap_or_default()
}

pub fn save_custom_app(name: String, exec: String) -> Result<AppEntry, String> {
    let mut apps = load_custom_apps();
    let id = format!("arch-explorer-custom-{}.desktop",
        name.to_lowercase().replace(' ', "-"));
    // Varsa güncelle, yoksa ekle
    let entry = AppEntry {
        id: id.clone(),
        name: name.clone(),
        exec: exec.clone(),
        icon: None,
        comment: Some("Custom — added via Arch Explorer".into()),
        categories: vec![],
    };
    if let Some(e) = apps.iter_mut().find(|a| a.id == id) {
        *e = entry.clone();
    } else {
        apps.push(entry.clone());
    }
    let p = custom_apps_path();
    if let Some(parent) = p.parent() { fs::create_dir_all(parent).ok(); }
    fs::write(&p, serde_json::to_string_pretty(&apps).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    Ok(entry)
}

pub fn remove_custom_app(id: &str) -> Result<(), String> {
    let mut apps = load_custom_apps();
    apps.retain(|a| a.id != id);
    let p = custom_apps_path();
    fs::write(&p, serde_json::to_string_pretty(&apps).unwrap_or_default())
        .map_err(|e| e.to_string())
}

pub fn parse_exec_command(exec: &str, file_path: &str) -> (String, Vec<String>) {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut quote_char = ' ';

    for ch in exec.chars() {
        if in_quotes {
            if ch == quote_char {
                in_quotes = false;
            } else {
                current.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_char = ch;
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                tokens.push(current);
                current = String::new();
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }

    if tokens.is_empty() {
        return (String::new(), Vec::new());
    }

    let program = tokens.remove(0);
    let mut args = Vec::new();
    let mut path_added = false;

    for tok in tokens {
        if tok == "%f" || tok == "%F" || tok == "%u" || tok == "%U" {
            args.push(file_path.to_string());
            path_added = true;
        } else if tok.contains("%f") || tok.contains("%F") || tok.contains("%u") || tok.contains("%U") {
            let replaced = tok
                .replace("%f", file_path)
                .replace("%F", file_path)
                .replace("%u", file_path)
                .replace("%U", file_path);
            args.push(replaced);
            path_added = true;
        } else if tok.starts_with('%') && tok.len() == 2 {
            // Drop field codes like %i, %c, %k according to XDG Desktop Entry spec
            continue;
        } else {
            args.push(tok);
        }
    }

    if !path_added && !file_path.is_empty() {
        args.push(file_path.to_string());
    }

    (program, args)
}

/// Verilen exec string'i direkt çalıştır (custom app launcher)
pub fn open_with_exec(file_path: String, exec: String) -> Result<(), String> {
    let real_path = if std::fs::File::open(&file_path).is_err() {
        crate::backend::fs_ops::make_file_readable_for_user(&file_path, None).unwrap_or(file_path.clone())
    } else {
        file_path
    };

    let (program, args) = parse_exec_command(&exec, &real_path);
    if program.is_empty() {
        return Err("Boş komut".into());
    }

    let parent = safe_exec_parent(&real_path);

    Command::new(program)
        .args(&args)
        .current_dir(parent)
        .spawn()
        .map_err(|e| format!("Uygulama başlatma hatası: {}", e))?;
    Ok(())
}

/// Akıllı dosya açma: Önceden belirlenmiş varsayılan masaüstü uygulamasını doğrudan çağırır;
/// bulunamazsa veya özel bir uygulama tanımlı değilse xdg-open'a yönlendirir.
pub fn open_file_smart(path: &str) -> Result<(), String> {
    let real_path = if std::fs::File::open(path).is_err() {
        crate::backend::fs_ops::make_file_readable_for_user(path, None).unwrap_or_else(|_| path.to_string())
    } else {
        path.to_string()
    };

    // Uzantı ve MIME tespiti
    if let Ok(info) = get_open_with_info(real_path.clone()) {
        if let Some(ref def_app) = info.default_app {
            // Eğer varsayılan bir desktop app varsa (örn: blender.desktop, mpv.desktop)
            if open_with_app(real_path.clone(), def_app.clone()).is_ok() {
                return Ok(());
            }
        }
    }

    // Fallback: xdg-open ile güvenli çalışma dizininde başlat
    let parent = safe_exec_parent(&real_path);
    Command::new("xdg-open")
        .arg(&real_path)
        .current_dir(parent)
        .spawn()
        .map_err(|e| e.to_string())?;

    Ok(())
}

/// İkon adından gerçek PNG veya SVG dosyasını bul (Hızlı 0ms önbellekli)
pub fn find_app_icon(icon_name: &str) -> Option<std::path::PathBuf> {
    if icon_name.is_empty() { return None; }
    // Cache kontrolü
    if let Ok(guard) = ICON_PATH_CACHE.read() {
        if let Some(ref cache) = *guard {
            if let Some(res) = cache.get(icon_name) {
                return res.clone();
            }
        }
    }

    // Mutlak path
    let p = std::path::Path::new(icon_name);
    if p.is_absolute() && p.exists() {
        let res = Some(p.to_path_buf());
        if let Ok(mut guard) = ICON_PATH_CACHE.write() {
            guard.get_or_insert_with(HashMap::new).insert(icon_name.to_string(), res.clone());
        }
        return res;
    }

    let clean_name = icon_name
        .strip_suffix(".png")
        .or_else(|| icon_name.strip_suffix(".svg"))
        .or_else(|| icon_name.strip_suffix(".xpm"))
        .unwrap_or(icon_name);

    let clean_lower = clean_name.to_lowercase();
    let candidates = if clean_name == clean_lower {
        vec![clean_name]
    } else {
        vec![clean_name, clean_lower.as_str()]
    };

    let home = dirs::home_dir().unwrap_or_default();
    let exts = ["svg", "png", "xpm"];

    // 1. Aşama: En hızlı ve en yaygın konumları doğrudan hedefle (Pixmaps & Hicolor)
    let fast_locations = [
        std::path::PathBuf::from("/usr/share/pixmaps"),
        home.join(".local/share/icons/hicolor/scalable/apps"),
        home.join(".local/share/icons/hicolor/48x48/apps"),
        std::path::PathBuf::from("/usr/share/icons/hicolor/scalable/apps"),
        std::path::PathBuf::from("/usr/share/icons/hicolor/48x48/apps"),
        std::path::PathBuf::from("/usr/share/icons/hicolor/64x64/apps"),
        std::path::PathBuf::from("/usr/share/icons/hicolor/128x128/apps"),
        std::path::PathBuf::from("/usr/share/icons/hicolor/32x32/apps"),
    ];

    let mut found = None;
    'fast: for dir in &fast_locations {
        if !dir.exists() { continue; }
        for c_name in &candidates {
            for ext in &exts {
                let p = dir.join(format!("{}.{}", c_name, ext));
                if p.is_file() {
                    found = Some(p);
                    break 'fast;
                }
            }
        }
    }

    // 2. Aşama: Sadece bulunamadıysa popüler temalara bak (sınırlı arama)
    if found.is_none() {
        let themes = ["Papirus", "breeze", "Adwaita"];
        let base_dirs = [
            home.join(".local/share/icons"),
            std::path::PathBuf::from("/usr/share/icons"),
        ];
        'theme_search: for base in &base_dirs {
            for theme in &themes {
                let t_dir = base.join(theme);
                if !t_dir.exists() { continue; }
                for size in ["scalable/apps", "48x48/apps"] {
                    let s_dir = t_dir.join(size);
                    if !s_dir.exists() { continue; }
                    for c_name in &candidates {
                        for ext in &exts {
                            let p = s_dir.join(format!("{}.{}", c_name, ext));
                            if p.is_file() {
                                found = Some(p);
                                break 'theme_search;
                            }
                        }
                    }
                }
            }
        }
    }

    if let Ok(mut guard) = ICON_PATH_CACHE.write() {
        guard.get_or_insert_with(HashMap::new).insert(icon_name.to_string(), found.clone());
    }
    found
}

/// Hızlı open-with için: default + ilk 3 recommended
pub fn get_quick_apps(file_path: &str) -> (Option<AppEntry>, Vec<AppEntry>) {
    let Ok(info) = get_open_with_info(file_path.to_string()) else {
        return (None, vec![]);
    };
    let default = info.default_app.as_ref().and_then(|id| {
        info.apps.iter().find(|a| &a.id == id).cloned()
    });
    let recommended: Vec<AppEntry> = info.apps.iter()
        .filter(|a| Some(&a.id) != info.default_app.as_ref())
        .take(3)
        .cloned()
        .collect();
    (default, recommended)
}

/// Sistemdeki TÜM uygulamaları döner — rofi --drun gibi
/// .desktop dosyaları taranır, NoDisplay=true olanlar hariç tutulur
pub fn get_all_apps() -> Vec<AppEntry> {
    let home = dirs::home_dir().unwrap_or_default();

    let search_dirs: Vec<PathBuf> = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        home.join(".local/share/applications"),
        // Flatpak
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        home.join(".local/share/flatpak/exports/share/applications"),
        // Snap
        PathBuf::from("/var/lib/snapd/desktop/applications"),
    ];

    let mut apps: Vec<AppEntry> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for dir in &search_dirs {
        if !dir.exists() { continue; }
        let Ok(entries) = fs::read_dir(dir) else { continue; };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(ext) = path.extension() else { continue; };
            if ext != "desktop" { continue; }

            if let Some((app, _mimes)) = parse_desktop_file(&path) {
                if seen.insert(app.id.clone()) {
                    apps.push(app);
                }
            }
        }
    }

    // Custom kaydedilmişleri de ekle
    for custom in load_custom_apps() {
        if seen.insert(custom.id.clone()) {
            apps.push(custom);
        }
    }

    // İsme göre sırala
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}


