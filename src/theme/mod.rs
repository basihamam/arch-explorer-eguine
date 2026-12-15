// src/theme/mod.rs
// AEX Theme Engine — load, parse, merge with defaults, export to egui::Style

pub mod types;
pub mod external_style;

pub use types::AexTheme;

use std::path::{Path, PathBuf};
use std::fs;
use std::time::SystemTime;
use serde::{Deserialize, Serialize};

const AGNES_PACK_VERSION: &str = "v3_preview_and_chibi";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct UiThemeOverrides {
    effects: Option<types::AexEffects>,
    shape: Option<types::AexShape>,
    layout: Option<types::AexLayout>,
    components: Option<types::AexComponents>,
    colors: Option<types::AexColors>,
    icons_style: Option<types::IconStyle>,
    accent: Option<String>,
    accent_dim: Option<String>,
    bg_base: Option<String>,
    text_primary: Option<String>,
    wallpaper_opacity: Option<f32>,
    wallpaper_tint_opacity: Option<f32>,
    sidebar_image_opacity: Option<f32>,
    preview_image_opacity: Option<f32>,
    mascot_opacity: Option<f32>,
    mascot_frame: Option<bool>,
}

/// Ana dosya yöneticisi tema dosya adı: `{id}.aex`
pub fn main_theme_filename(id: &str) -> String {
    let clean = id.trim().trim_end_matches(".aex");
    let clean = clean.strip_prefix("chooser-").unwrap_or(clean);
    let clean = if clean.is_empty() { "default" } else { clean };
    format!("{}.aex", clean)
}

/// Dosya Seçici (File Chooser) için ayrı tema ID'si (`chooser-{id}`)
pub fn chooser_theme_id_for(base_id: &str) -> String {
    let clean = base_id.trim().trim_end_matches(".aex");
    let clean = if clean.is_empty() { "default" } else { clean };
    if clean.starts_with("chooser-") {
        clean.to_string()
    } else {
        format!("chooser-{}", clean)
    }
}

/// Dosya Seçici için ana pencereden farklı tema dosya adı: `chooser-{id}.aex`
pub fn chooser_theme_filename(base_id: &str) -> String {
    format!("{}.aex", chooser_theme_id_for(base_id))
}

fn theme_overrides_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("arch-explorer").join("theme_overrides"))
}

fn theme_override_path(clean_id: &str) -> Option<PathBuf> {
    theme_overrides_dir().map(|d| d.join(format!("{}.toml", clean_id)))
}

fn apply_ui_overrides_for_key(theme: &mut AexTheme, ov_key: &str, latest_pack_mtime: Option<SystemTime>) {
    let Some(ov_path) = theme_override_path(ov_key) else { return; };
    if !ov_path.exists() {
        return;
    }
    let ov_mt = ov_path.metadata().ok().and_then(|m| m.modified().ok());
    if let (Some(src_mt), Some(o_mt)) = (latest_pack_mtime, ov_mt) {
        if src_mt > o_mt {
            // Harici SCSS/Lua/pack dosyası sonradan elle düzenlenmiş — eski UI override'ını uygulama
            return;
        }
    }
    let Ok(text) = fs::read_to_string(&ov_path) else { return; };
    let Ok(ov) = toml::from_str::<UiThemeOverrides>(&text) else { return; };
    if let Some(cols) = ov.colors {
        theme.colors = cols;
    }
    if let Some(eff) = ov.effects {
        theme.effects = eff;
    }
    if let Some(shp) = ov.shape {
        theme.shape = shp;
    }
    if let Some(lay) = ov.layout {
        theme.layout = lay;
    }
    if let Some(comp) = ov.components {
        theme.components = comp;
    }
    if let Some(icon_st) = ov.icons_style {
        theme.icons.style = icon_st;
    }
    if let Some(v) = ov.accent { if !v.is_empty() { theme.colors.accent = v; } }
    if let Some(v) = ov.accent_dim { if !v.is_empty() { theme.colors.accent_dim = v; } }
    if let Some(v) = ov.bg_base { if !v.is_empty() { theme.colors.bg_base = v; } }
    if let Some(v) = ov.text_primary { if !v.is_empty() { theme.colors.text_primary = v; } }
    if let Some(v) = ov.wallpaper_opacity { theme.assets.wallpaper_opacity = v.clamp(0.0, 1.0); }
    if let Some(v) = ov.wallpaper_tint_opacity { theme.assets.wallpaper_tint_opacity = v.clamp(0.0, 1.0); }
    if let Some(v) = ov.sidebar_image_opacity { theme.assets.sidebar_image_opacity = v.clamp(0.0, 1.0); }
    if let Some(v) = ov.preview_image_opacity { theme.assets.preview_image_opacity = v.clamp(0.0, 1.0); }
    if let Some(v) = ov.mascot_opacity { theme.assets.mascot_opacity = v.clamp(0.05, 1.0); }
    if let Some(b) = ov.mascot_frame { theme.assets.mascot_frame = b; }
    external_style::apply_custom_css_rules(theme);
}

fn apply_ui_overrides(theme: &mut AexTheme, clean_id: &str, latest_pack_mtime: Option<SystemTime>) {
    apply_ui_overrides_for_key(theme, clean_id, latest_pack_mtime);
}

// ─────────────────────────────────────────────────────────────────────────────
// Theme search paths (öncelik sırasıyla)
// ─────────────────────────────────────────────────────────────────────────────

pub fn theme_search_paths() -> Vec<PathBuf> {
    let mut paths = vec![];

    // 1. ~/.config/arch-explorer/themes/ (otomatik oluşturulur)
    if let Some(user_themes) = custom_themes_dir() {
        paths.push(user_themes);
    }

    // 2. ~/.local/share/arch-explorer/themes/
    if let Some(data) = dirs::data_local_dir() {
        paths.push(data.join("arch-explorer").join("themes"));
    }

    // 3. /usr/share/arch-explorer/themes/ ve /home/cikti/themes (sistem & paylaşım)
    paths.push(PathBuf::from("/usr/share/arch-explorer/themes"));
    let shared_cikti = PathBuf::from("/home/cikti/themes");
    if shared_cikti.is_dir() {
        paths.push(shared_cikti);
    }

    // 4. çalışma dizini / binary yanındaki themes/ klasörü (geliştirme için)
    if let Ok(cwd) = std::env::current_dir() {
        let cwd_themes = cwd.join("themes");
        if cwd_themes.exists() {
            paths.push(cwd_themes);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("themes"));
        }
    }

    paths
}

/// Custom themes directory: ~/.config/arch-explorer/themes/
pub fn custom_themes_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|cfg| {
        let dir = cfg.join("arch-explorer").join("themes");
        if !dir.exists() {
            let _ = fs::create_dir_all(&dir);
        }
        dir
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// .aex dosyası yükle
// ─────────────────────────────────────────────────────────────────────────────

pub fn load_theme_file(path: &Path) -> anyhow::Result<AexTheme> {
    let content = fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("Theme dosyası okunamadı {}: {}", path.display(), e))?;

    let theme: AexTheme = toml::from_str(&content)
        .map_err(|e| anyhow::anyhow!("Theme parse hatası {}: {}", path.display(), e))?;

    Ok(theme)
}

fn dir_has_external_theme(dir: &Path, id: &str) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let candidates = [
        "theme.scss",
        "style.scss",
        "style.css",
        "theme.lua",
        "init.lua",
        "theme.aex",
    ];
    if candidates.iter().any(|f| dir.join(f).exists()) {
        return true;
    }
    dir.join(format!("{}.aex", id)).exists()
}

/// Tema adı için diskteki .aex + harici klasör (.scss / .lua / assets) katmanlarını yükle
pub fn load_theme_with_watches(name: &str) -> Option<(AexTheme, Vec<(PathBuf, Option<SystemTime>)>)> {
    let clean_id = name.trim_end_matches(".aex");
    let builtins = defaults::builtin_themes();
    let mut theme = builtins.get(clean_id).cloned().unwrap_or_default();
    let mut found_external = builtins.contains_key(clean_id);
    let mut watches: Vec<(PathBuf, Option<SystemTime>)> = Vec::new();

    let filename = format!("{}.aex", clean_id);

    // Önce tek dosya .aex varsa uygula (yüksek öncelikli ilk eşleşen dizinden)
    for dir in theme_search_paths() {
        let aex_path = dir.join(&filename);
        if aex_path.exists() {
            if let Ok(ext) = load_theme_file(&aex_path) {
                theme = ext;
                theme.assets.base_dir = Some(dir.clone());
                let mt = aex_path.metadata().ok().and_then(|m| m.modified().ok());
                watches.push((aex_path, mt));
                found_external = true;
                break;
            }
        }
    }

    let mut latest_pack_mtime: Option<SystemTime> = None;

    // Ardından klasör paketi (~/.config/arch-explorer/themes/<id>/ veya repo/themes/<id>/) varsa katmanlı uygula!
    for dir in theme_search_paths() {
        let pack_dir = dir.join(clean_id);
        if dir_has_external_theme(&pack_dir, clean_id) {
            for aex_name in [format!("{}.aex", clean_id), "theme.aex".to_string()] {
                let p = pack_dir.join(&aex_name);
                if p.exists() {
                    if let Ok(ext) = load_theme_file(&p) {
                        theme = ext;
                        let mt = p.metadata().ok().and_then(|m| m.modified().ok());
                        if mt > latest_pack_mtime { latest_pack_mtime = mt; }
                        watches.push((p, mt));
                    }
                    break;
                }
            }
            let style_files = external_style::apply_external_theme_dir(&mut theme, &pack_dir);
            for sp in style_files {
                let mt = sp.metadata().ok().and_then(|m| m.modified().ok());
                if mt > latest_pack_mtime { latest_pack_mtime = mt; }
                watches.push((sp, mt));
            }
            found_external = true;
            break;
        }
    }

    if found_external {
        if let Some(cfg_dir) = dirs::config_dir().map(|d| d.join("arch-explorer").join("themes")) {
            let user_aex = cfg_dir.join(&filename);
            if !watches.iter().any(|(p, _)| p == &user_aex) {
                let u_mt = user_aex.metadata().ok().and_then(|m| m.modified().ok());
                watches.push((user_aex, u_mt));
            }
        }
        let cfg_toml = settings_path();
        let cfg_mt = cfg_toml.metadata().ok().and_then(|m| m.modified().ok());
        watches.push((cfg_toml, cfg_mt));
        if let Some(ov_path) = theme_override_path(clean_id) {
            let ov_mt = ov_path.metadata().ok().and_then(|m| m.modified().ok());
            watches.push((ov_path, ov_mt));
        }
        apply_ui_overrides(&mut theme, clean_id, latest_pack_mtime);
        Some((theme, watches))
    } else {
        log::warn!("Tema bulunamadı: {} — built-in default kullanılıyor", name);
        None
    }
}

/// İsme göre tema yükle — harici klasörler (SCSS/Lua/Assets) built-in temaların üstüne katmanlanır
pub fn load_theme_by_name(name: &str) -> Option<AexTheme> {
    load_theme_with_watches(name).map(|(t, _)| t)
}

/// Yerleşik harici tema paketlerini (ör. Agnes Tachyon SCSS+Lua+GIF) kullanıcının
/// `~/.config/arch-explorer/themes/` klasörüne kurar ve sürüm yükseldiğinde günceller.
pub fn ensure_external_theme_packs_installed() {
    let Some(user_themes) = custom_themes_dir() else { return; };
    let agnes_dir = user_themes.join("agnes-tachyon");
    let assets_dir = agnes_dir.join("assets");
    if fs::create_dir_all(&assets_dir).is_err() {
        return;
    }

    let version_file = agnes_dir.join(".pack_version");
    let needs_upgrade = fs::read_to_string(&version_file)
        .map(|s| s.trim() != AGNES_PACK_VERSION)
        .unwrap_or(true);

    if needs_upgrade {
        // Eski v1 tek-dosya .aex ve override cache'ini temizle ki v2 renkler + gerçek görseller aktif olsun
        let stale_aex = user_themes.join("agnes-tachyon.aex");
        if stale_aex.exists() {
            let _ = fs::remove_file(&stale_aex);
        }
        if let Some(ov_path) = theme_override_path("agnes-tachyon") {
            if ov_path.exists() {
                let _ = fs::remove_file(&ov_path);
            }
        }
    }

    let text_files: &[(&str, &str)] = &[
        ("theme.scss", include_str!("../../themes/agnes-tachyon/theme.scss")),
        ("theme.lua", include_str!("../../themes/agnes-tachyon/theme.lua")),
        ("agnes-tachyon.aex", include_str!("../../themes/agnes-tachyon/agnes-tachyon.aex")),
        ("README_THEMING.md", include_str!("../../themes/agnes-tachyon/README_THEMING.md")),
    ];
    for (rel, content) in text_files {
        let dst = agnes_dir.join(rel);
        if needs_upgrade || !dst.exists() {
            let _ = fs::write(&dst, content.as_bytes());
        }
    }

    let wallpaper_bytes = include_bytes!("../../themes/agnes-tachyon/assets/wallpaper.jpg");
    let banner_bytes = include_bytes!("../../themes/agnes-tachyon/banner.jpg");
    let bin_files: &[(&str, &[u8])] = &[
        ("assets/wallpaper.jpg", wallpaper_bytes),
        ("assets/sidebar_potion.jpg", include_bytes!("../../themes/agnes-tachyon/assets/sidebar_potion.jpg")),
        ("assets/mascot_base.jpg", include_bytes!("../../themes/agnes-tachyon/assets/mascot_base.jpg")),
        ("assets/tachyon_pulse.gif", include_bytes!("../../themes/agnes-tachyon/assets/tachyon_pulse.gif")),
        ("assets/tachyon_lab_anim.gif", include_bytes!("../../themes/agnes-tachyon/assets/tachyon_lab_anim.gif")),
        ("banner.jpg", banner_bytes),
        ("preview.jpg", banner_bytes),
    ];
    for (rel, bytes) in bin_files {
        let dst = agnes_dir.join(rel);
        if needs_upgrade || !dst.exists() {
            let _ = fs::write(&dst, bytes);
        }
    }

    if needs_upgrade {
        let _ = fs::write(&version_file, AGNES_PACK_VERSION.as_bytes());
    }
}

/// Tüm mevcut .aex dosyalarını ve klasör tabanlı harici temaları (SCSS/Lua) listele
pub fn list_available_themes() -> Vec<ThemeMeta> {
    ensure_external_theme_packs_installed();
    let mut themes = vec![];
    let mut seen = std::collections::HashSet::new();

    // 1a. Önce klasör tabanlı harici tema paketlerini (SCSS + Lua + Assets) tara ki eski .aex gölgelemesin
    for dir in theme_search_paths() {
        let Ok(read) = fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = read.flatten().collect();
        entries.sort_by_key(|e| e.file_name());

        for entry in entries {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let id = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if id.is_empty() || id.starts_with("chooser-") || !dir_has_external_theme(&path, &id) || !seen.insert(id.clone()) {
                continue;
            }
            if let Some((loaded, _)) = load_theme_with_watches(&id) {
                let has_scss = path.join("theme.scss").exists() || path.join("style.scss").exists() || path.join("style.css").exists();
                let has_lua = path.join("theme.lua").exists() || path.join("init.lua").exists();
                let format_tag = match (has_scss, has_lua) {
                    (true, true) => "SCSS + Lua",
                    (true, false) => "SCSS",
                    (false, true) => "Lua",
                    (false, false) => "AEX Pack",
                };
                themes.push(ThemeMeta {
                    name: loaded.meta.name.clone(),
                    id,
                    author: format!("{} [{}]", loaded.meta.author, format_tag),
                    description: loaded.meta.description.clone(),
                    path: Some(path),
                    builtin: false,
                });
            }
        }
    }

    // 1b. Ardından tekil .aex dosyalarını tara
    for dir in theme_search_paths() {
        let Ok(read) = fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = read.flatten().collect();
        entries.sort_by_key(|e| e.file_name());

        for entry in entries {
            let path = entry.path();
            if path.is_dir() || path.extension().and_then(|e| e.to_str()) != Some("aex") {
                continue;
            }
            let id = path.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if id.starts_with("chooser-") {
                continue;
            }

            if seen.insert(id.clone()) {
                if let Ok(theme) = load_theme_file(&path) {
                    themes.push(ThemeMeta {
                        name: theme.meta.name.clone(),
                        id,
                        author: theme.meta.author.clone(),
                        description: theme.meta.description.clone(),
                        path: Some(path),
                        builtin: false,
                    });
                }
            }
        }
    }

    // 2. Built-in temalar (diskte override edilmemiş olanlar)
    let mut builtins: Vec<_> = defaults::builtin_themes().into_iter().collect();
    builtins.sort_by(|a, b| a.0.cmp(&b.0));

    for (name, theme) in builtins {
        if seen.insert(name.clone()) {
            themes.push(ThemeMeta {
                name: theme.meta.name.clone(),
                id: name,
                author: theme.meta.author.clone(),
                description: theme.meta.description.clone(),
                path: None,
                builtin: true,
            });
        }
    }

    themes
}

#[derive(Debug, Clone)]
pub struct ThemeMeta {
    pub name:        String,
    pub id:          String,
    pub author:      String,
    pub description: String,
    pub path:        Option<PathBuf>,
    pub builtin:     bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StudioPreviewDoc {
    pub theme_id: String,
    pub theme: AexTheme,
}

/// Ana/yerleşik temalar üzerinde düzenleme yapıldığında korunan temel tema mı?
pub fn is_protected_base_theme(id: &str) -> bool {
    let clean = id.trim().trim_end_matches(".aex");
    defaults::builtin_themes().contains_key(clean) || clean == "kasane-teto"
}

/// Bir ana tema kopyalanarak düzenlenmek istendiğinde sıradaki benzersiz ismi üretir (`default` -> `default-1`).
pub fn next_forked_theme_id(base_id: &str, existing: &[ThemeMeta]) -> String {
    let clean = base_id.trim().trim_end_matches(".aex");
    let root = if clean.is_empty() { "default" } else { clean };
    let themes_dir = custom_themes_dir();
    let mut n = 1usize;
    loop {
        let cand = format!("{}-{}", root, n);
        let in_list = existing.iter().any(|m| m.id == cand);
        let on_disk = themes_dir.as_ref().map_or(false, |d| {
            d.join(format!("{}.aex", cand)).exists() || d.join(&cand).exists()
        });
        if !in_list && !on_disk {
            return cand;
        }
        n += 1;
    }
}

/// Göreli görsel varlık yollarını mutlak yola çevirir ki kopyalanan (forked) temalar da varlıklarını korusun.
pub fn absolutize_relative_assets(theme: &mut AexTheme) {
    let base = theme.assets.base_dir.clone();
    let resolve_slot = |slot: &mut String, base_dir: &Option<PathBuf>| {
        let trimmed = slot.trim().to_string();
        if trimmed.is_empty() || trimmed.starts_with("~/") || Path::new(&trimmed).is_absolute() {
            return;
        }
        if let Some(ref b) = base_dir {
            let joined = b.join(&trimmed);
            if joined.exists() {
                *slot = joined.to_string_lossy().to_string();
            }
        }
    };
    resolve_slot(&mut theme.assets.wallpaper, &base);
    resolve_slot(&mut theme.assets.sidebar_image, &base);
    resolve_slot(&mut theme.assets.preview_image, &base);
    resolve_slot(&mut theme.assets.mascot_gif, &base);
    resolve_slot(&mut theme.assets.banner_image, &base);
}

pub fn studio_preview_main_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join(".studio_preview_main.toml")
}

pub fn studio_preview_chooser_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join(".studio_preview_chooser.toml")
}

pub fn save_studio_preview_main(theme_id: &str, theme: &AexTheme) {
    let mut doc_theme = theme.clone();
    external_style::apply_custom_css_rules(&mut doc_theme);
    absolutize_relative_assets(&mut doc_theme);
    let doc = StudioPreviewDoc {
        theme_id: theme_id.to_string(),
        theme: doc_theme,
    };
    let p = studio_preview_main_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(s) = toml::to_string_pretty(&doc) {
        let _ = fs::write(p, s);
    }
}

pub fn load_studio_preview_main() -> Option<(String, AexTheme)> {
    let p = studio_preview_main_path();
    let txt = fs::read_to_string(&p).ok()?;
    let doc: StudioPreviewDoc = toml::from_str(&txt).ok()?;
    Some((doc.theme_id, doc.theme))
}

pub fn save_studio_preview_chooser(base_id: &str, theme: &AexTheme) {
    let mut doc_theme = theme.clone();
    external_style::apply_custom_css_rules(&mut doc_theme);
    absolutize_relative_assets(&mut doc_theme);
    let doc = StudioPreviewDoc {
        theme_id: base_id.to_string(),
        theme: doc_theme,
    };
    let p = studio_preview_chooser_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(s) = toml::to_string_pretty(&doc) {
        let _ = fs::write(p, s);
    }
}

pub fn load_studio_preview_chooser() -> Option<(String, AexTheme)> {
    let p = studio_preview_chooser_path();
    let txt = fs::read_to_string(&p).ok()?;
    let doc: StudioPreviewDoc = toml::from_str(&txt).ok()?;
    Some((doc.theme_id, doc.theme))
}

pub fn clear_studio_preview_main() {
    let _ = fs::remove_file(studio_preview_main_path());
}

pub fn clear_studio_preview_chooser() {
    let _ = fs::remove_file(studio_preview_chooser_path());
}

pub fn clear_studio_previews() {
    clear_studio_preview_main();
    clear_studio_preview_chooser();
    crate::state::clear_studio_preview_perf();
}

// ─────────────────────────────────────────────────────────────────────────────
// ThemeEngine — runtime'da aktif tema + hot-reload
// ─────────────────────────────────────────────────────────────────────────────

pub struct ThemeEngine {
    pub active: AexTheme,
    pub active_id: String,
    pub available: Vec<ThemeMeta>,
    last_check: std::time::Instant,
    watch_files: Vec<(PathBuf, Option<SystemTime>)>,
    chooser_watch_files: Vec<(PathBuf, Option<SystemTime>)>,
    chooser_last_check: std::time::Instant,
    chooser_cached_id: Option<String>,
    chooser_cached_theme: Option<AexTheme>,
    pub studio_preview_main: Option<(String, AexTheme)>,
    pub studio_preview_chooser: Option<(String, AexTheme)>,
    studio_preview_last_check: std::time::Instant,
    studio_preview_main_mt: Option<SystemTime>,
    studio_preview_chooser_mt: Option<SystemTime>,
}

impl ThemeEngine {
    /// Ayar dosyasından tema adını oku ve yükle, yoksa default
    pub fn init() -> Self {
        // Özel temalar klasörünün (~/.config/arch-explorer/themes/) varlığından ve harici paketlerden emin ol
        let _ = custom_themes_dir();
        ensure_external_theme_packs_installed();

        let active_id = load_saved_theme_name().unwrap_or_else(|| "default".into());
        let (active, watch_files) = load_theme_with_watches(&active_id)
            .unwrap_or_else(|| (defaults::default_theme(), Vec::new()));
        let available = list_available_themes();

        Self {
            active,
            active_id,
            available,
            last_check: std::time::Instant::now(),
            watch_files,
            chooser_watch_files: Vec::new(),
            chooser_last_check: std::time::Instant::now(),
            chooser_cached_id: None,
            chooser_cached_theme: None,
            studio_preview_main: None,
            studio_preview_chooser: None,
            studio_preview_last_check: std::time::Instant::now(),
            studio_preview_main_mt: None,
            studio_preview_chooser_mt: None,
        }
    }

    /// Dosya Seçici için bağımsız tema ve dosya adı çözümlemesi (`chooser-{id}.aex`).
    /// `theme_id` boş ve diskte özel `chooser-*` dosyası yoksa ana temayı paylaşır.
    pub fn resolve_chooser_theme(&mut self, theme_id: &str) -> AexTheme {
        let clean = theme_id.trim();
        if let Some(ref cached) = self.chooser_cached_theme {
            let expected = if clean.is_empty() {
                String::new()
            } else {
                clean.to_string()
            };
            if self.chooser_cached_id.as_deref() == Some(expected.as_str()) {
                return cached.clone();
            }
        }

        if clean.is_empty() {
            let saved_ch = load_saved_chooser_theme_name().unwrap_or_default();
            if !saved_ch.is_empty() {
                let chooser_key = chooser_theme_id_for(&saved_ch);
                if let Some((th, _)) = load_theme_with_watches(&chooser_key) {
                    self.chooser_cached_id = Some(String::new());
                    self.chooser_cached_theme = Some(th.clone());
                    return th;
                }
            }
            return self.active.clone();
        }

        let chooser_key = chooser_theme_id_for(clean);
        let loaded = load_theme_with_watches(&chooser_key)
            .map(|(th, _)| th)
            .or_else(|| {
                load_theme_with_watches(clean).map(|(mut th, _)| {
                    apply_ui_overrides_for_key(&mut th, &chooser_key, None);
                    th
                })
            })
            .unwrap_or_else(|| self.active.clone());
        self.chooser_cached_id = Some(clean.to_string());
        self.chooser_cached_theme = Some(loaded.clone());
        loaded
    }

    /// Dosya Seçici için doğrudan düzenlenebilir mutable tema örneği döndürür (`chooser-{id}.aex`).
    pub fn chooser_theme_for_edit(&mut self, base_id: &str) -> AexTheme {
        let effective = if base_id.trim().is_empty() {
            self.active_id.clone()
        } else {
            base_id.trim().to_string()
        };
        self.resolve_chooser_theme(&effective)
    }

    /// Dosya Seçici tema değişikliklerini ana pencereden tamamen farklı bir dosya adına (`chooser-{id}.aex`) kaydeder.
    pub fn save_chooser_theme(&mut self, base_id: &str, theme: &AexTheme) {
        let effective_base = if base_id.trim().is_empty() {
            self.active_id.trim().trim_end_matches(".aex").to_string()
        } else {
            base_id.trim().trim_end_matches(".aex").to_string()
        };
        let chooser_key = chooser_theme_id_for(&effective_base);
        let user_themes_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("arch-explorer")
            .join("themes");
        if let Err(e) = fs::create_dir_all(&user_themes_dir) {
            log::error!("Seçici tema klasörü oluşturulamadı: {}", e);
            return;
        }
        let mut to_save = theme.clone();
        external_style::apply_custom_css_rules(&mut to_save);
        let chooser_file = user_themes_dir.join(format!("{}.aex", chooser_key));
        if let Ok(toml_str) = toml::to_string_pretty(&to_save) {
            if let Err(e) = fs::write(&chooser_file, toml_str) {
                log::error!("Seçici tema dosyası yazılamadı {}: {}", chooser_file.display(), e);
            }
        }
        if let Some(ov_path) = theme_override_path(&chooser_key) {
            if let Some(parent) = ov_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let ov = UiThemeOverrides {
                colors: Some(to_save.colors.clone()),
                effects: Some(to_save.effects.clone()),
                shape: Some(to_save.shape.clone()),
                layout: Some(to_save.layout.clone()),
                components: Some(to_save.components.clone()),
                icons_style: Some(to_save.icons.style.clone()),
                accent: Some(to_save.colors.accent.clone()),
                accent_dim: Some(to_save.colors.accent_dim.clone()),
                bg_base: Some(to_save.colors.bg_base.clone()),
                text_primary: Some(to_save.colors.text_primary.clone()),
                wallpaper_opacity: Some(to_save.assets.wallpaper_opacity),
                wallpaper_tint_opacity: Some(to_save.assets.wallpaper_tint_opacity),
                sidebar_image_opacity: Some(to_save.assets.sidebar_image_opacity),
                preview_image_opacity: Some(to_save.assets.preview_image_opacity),
                mascot_opacity: Some(to_save.assets.mascot_opacity),
                mascot_frame: Some(to_save.assets.mascot_frame),
            };
            if let Ok(ov_str) = toml::to_string_pretty(&ov) {
                let _ = fs::write(&ov_path, ov_str);
            }
        }
        save_chooser_theme_name(&chooser_key);
        self.chooser_cached_id = Some(if base_id.trim().is_empty() {
            String::new()
        } else {
            effective_base
        });
        self.chooser_cached_theme = Some(to_save);
    }

    pub fn invalidate_chooser_theme_cache(&mut self) {
        self.chooser_cached_id = None;
        self.chooser_cached_theme = None;
        self.chooser_watch_files.clear();
    }

    /// Açık Dosya Seçici penceresi için bağımsız `chooser-*.aex` ve override dosyalarındaki değişiklikleri izler.
    pub fn tick_chooser_hot_reload(&mut self, chooser_theme_id: &str, ctx: &egui::Context) {
        if self.chooser_last_check.elapsed().as_secs_f32() < 0.35 {
            return;
        }
        self.chooser_last_check = std::time::Instant::now();

        let effective_base = if chooser_theme_id.trim().is_empty() {
            load_saved_chooser_theme_name().unwrap_or_default()
        } else {
            chooser_theme_id_for(chooser_theme_id)
        };
        if effective_base.trim().is_empty() {
            return;
        }

        let chooser_key = chooser_theme_id_for(&effective_base);
        let themes_dir = custom_themes_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
        let expected_aex = themes_dir.join(format!("{}.aex", chooser_key));
        let expected_ov = theme_override_path(&chooser_key);

        if self.chooser_watch_files.is_empty() || self.chooser_watch_files[0].0 != expected_aex {
            let mut list = vec![(
                expected_aex.clone(),
                expected_aex.metadata().ok().and_then(|m| m.modified().ok()),
            )];
            if let Some(ov) = expected_ov {
                list.push((ov.clone(), ov.metadata().ok().and_then(|m| m.modified().ok())));
            }
            self.chooser_watch_files = list;
            return;
        }

        let mut changed = false;
        for (p, old_mt) in &mut self.chooser_watch_files {
            let cur_mt = p.metadata().ok().and_then(|m| m.modified().ok());
            if cur_mt != *old_mt {
                *old_mt = cur_mt;
                changed = true;
            }
        }
        if changed {
            self.chooser_cached_id = None;
            self.chooser_cached_theme = None;
            ctx.request_repaint();
            log::info!("Hot-reload: Dosya Seçici teması güncellendi ({})", chooser_key);
        }
    }

    pub fn set_chooser_preview(&mut self, base_id: &str, theme: AexTheme) {
        let expected = if base_id.trim().is_empty() {
            String::new()
        } else {
            base_id.trim().to_string()
        };
        self.chooser_cached_id = Some(expected);
        self.chooser_cached_theme = Some(theme);
    }

    /// Theme Studio açıkken geçici canlı önizleme katmanını okur/temizler; Kaydet'e basılmadan kalıcı dosyaları bozmaz.
    pub fn tick_studio_preview_hot_reload(&mut self, ctx: &egui::Context, studio_active: bool) {
        if !studio_active {
            if self.studio_preview_main.is_some() || self.studio_preview_chooser.is_some() {
                self.studio_preview_main = None;
                self.studio_preview_chooser = None;
                self.studio_preview_main_mt = None;
                self.studio_preview_chooser_mt = None;
                ctx.set_style(egui_bridge::aex_to_egui_style(&self.active));
                ctx.request_repaint();
            }
            return;
        }
        if self.studio_preview_last_check.elapsed().as_secs_f32() < 0.06 {
            return;
        }
        self.studio_preview_last_check = std::time::Instant::now();

        let main_mt = studio_preview_main_path().metadata().ok().and_then(|m| m.modified().ok());
        if main_mt != self.studio_preview_main_mt || (main_mt.is_none() && self.studio_preview_main.is_some()) {
            self.studio_preview_main_mt = main_mt;
            self.studio_preview_main = load_studio_preview_main();
            if let Some((_, ref th)) = self.studio_preview_main {
                ctx.set_style(egui_bridge::aex_to_egui_style(th));
            } else {
                ctx.set_style(egui_bridge::aex_to_egui_style(&self.active));
            }
            ctx.request_repaint();
        }

        let chooser_mt = studio_preview_chooser_path().metadata().ok().and_then(|m| m.modified().ok());
        if chooser_mt != self.studio_preview_chooser_mt || (chooser_mt.is_none() && self.studio_preview_chooser.is_some()) {
            self.studio_preview_chooser_mt = chooser_mt;
            self.studio_preview_chooser = load_studio_preview_chooser();
            ctx.request_repaint();
        }
    }

    pub fn effective_main_theme(&self) -> (String, AexTheme) {
        if let Some((ref id, ref th)) = self.studio_preview_main {
            (id.clone(), th.clone())
        } else {
            (self.active_id.clone(), self.active.clone())
        }
    }

    pub fn effective_chooser_theme(&mut self, theme_id: &str) -> (String, AexTheme) {
        if let Some((ref id, ref th)) = self.studio_preview_chooser {
            (id.clone(), th.clone())
        } else {
            let eff_id = if theme_id.trim().is_empty() {
                self.active_id.clone()
            } else {
                theme_id.to_string()
            };
            let th = self.resolve_chooser_theme(theme_id);
            (eff_id, th)
        }
    }

    /// Tema değiştir
    pub fn switch_to(&mut self, id: &str, ctx: &egui::Context) {
        let (theme, watch_files) = load_theme_with_watches(id)
            .unwrap_or_else(|| (defaults::default_theme(), Vec::new()));

        // egui style'ı güncelle
        ctx.set_style(egui_bridge::aex_to_egui_style(&theme));

        // window opacity — eframe viewport'a iletilir
        ctx.send_viewport_cmd(egui::ViewportCommand::Transparent(true));

        self.active = theme;
        self.active_id = id.to_string();
        self.watch_files = watch_files;
        self.invalidate_chooser_theme_cache();
        save_theme_name(id);

        log::info!("Tema değiştirildi: {}", id);
    }

    /// Hot-reload: .aex / .scss / .lua / override / settings.toml dosyaları değiştiyse canlı yeniden yükle (eww / Theme Studio senkronu)
    pub fn tick_hot_reload(&mut self, ctx: &egui::Context) {
        if self.last_check.elapsed().as_secs_f32() < 0.35 {
            return;
        }
        self.last_check = std::time::Instant::now();

        if let Some(saved_id) = load_saved_theme_name() {
            if !saved_id.is_empty() && saved_id != self.active_id {
                if let Some((theme, watches)) = load_theme_with_watches(&saved_id) {
                    ctx.set_style(egui_bridge::aex_to_egui_style(&theme));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Transparent(true));
                    self.active = theme;
                    self.active_id = saved_id;
                    self.watch_files = watches;
                    self.invalidate_chooser_theme_cache();
                    ctx.request_repaint();
                    log::info!("Hot-reload: tema değiştirildi -> {}", self.active_id);
                    return;
                }
            }
        }

        if self.watch_files.is_empty() {
            return;
        }

        let mut any_changed = false;
        let mut style_file_changed = false;
        for (path, old_mt) in &self.watch_files {
            let cur_mt = path.metadata().ok().and_then(|m| m.modified().ok());
            if cur_mt != *old_mt {
                any_changed = true;
                if matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("scss" | "css" | "lua")
                ) {
                    style_file_changed = true;
                }
            }
        }

        if any_changed {
            self.invalidate_chooser_theme_cache();
            if style_file_changed {
                if let Some(ov_path) = theme_override_path(self.active_id.trim_end_matches(".aex")) {
                    let _ = fs::remove_file(ov_path);
                }
            }
            if let Some((theme, new_watches)) = load_theme_with_watches(&self.active_id) {
                ctx.set_style(egui_bridge::aex_to_egui_style(&theme));
                self.active = theme;
                self.watch_files = new_watches;
                ctx.request_repaint();
                log::info!("Hot-reload: harici tema dosyası güncellendi ({})", self.active_id);
            }
        }
    }

    /// Mevcut tema listesini yenile
    pub fn refresh_available(&mut self) {
        self.available = list_available_themes();
    }

    /// Aktif tema üzerinde bir rengi değiştir (runtime override — dosyayı değiştirmez)
    pub fn override_color(&mut self, field: &str, hex: &str, ctx: &egui::Context) {
        match field {
            "accent"       => self.active.colors.accent = hex.into(),
            "bg_base"      => self.active.colors.bg_base = hex.into(),
            "text_primary" => self.active.colors.text_primary = hex.into(),
            _ => { log::warn!("Bilinmeyen renk alanı: {}", field); return; }
        }
        ctx.set_style(egui_bridge::aex_to_egui_style(&self.active));
    }

    /// Aktif tema ayarlarını (opaklık, efektler, renkler) diske ~/.config/arch-explorer/themes/{id}.aex
    /// ve UI override yan dosyasına (`theme_overrides/{id}.toml`) kaydeder.
    pub fn save_active_theme(&mut self) {
        let toml_str = match toml::to_string_pretty(&self.active) {
            Ok(s) => s,
            Err(e) => {
                log::error!("Tema serialize edilemedi: {}", e);
                return;
            }
        };

        let user_themes_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("arch-explorer")
            .join("themes");

        if let Err(e) = fs::create_dir_all(&user_themes_dir) {
            log::error!("Tema klasörü oluşturulamadı: {}", e);
            return;
        }

        let clean_id = self.active_id.trim_end_matches(".aex").to_string();
        let theme_file = user_themes_dir.join(format!("{}.aex", clean_id));
        if let Err(e) = fs::write(&theme_file, toml_str) {
            log::error!("Tema dosyası kaydedilemedi {}: {}", theme_file.display(), e);
        } else {
            // Kendi yazımımız tick_hot_reload'ı tetikleyip slider değerini sıfırlamasın!
            let new_mt = theme_file.metadata().ok().and_then(|m| m.modified().ok());
            let mut updated_watch = false;
            for (wp, old_mt) in &mut self.watch_files {
                if wp == &theme_file {
                    *old_mt = new_mt;
                    updated_watch = true;
                }
            }
            if !updated_watch {
                self.watch_files.push((theme_file.clone(), new_mt));
            }
            self.last_check = std::time::Instant::now();

            // SCSS/Lua tema paketleri de aktifken Settings opaklık/yerleşim/bileşen değişikliklerini koru
            if let Some(ov_path) = theme_override_path(&clean_id) {
                if let Some(parent) = ov_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let ov = UiThemeOverrides {
                    colors: Some(self.active.colors.clone()),
                    effects: Some(self.active.effects.clone()),
                    shape: Some(self.active.shape.clone()),
                    layout: Some(self.active.layout.clone()),
                    components: Some(self.active.components.clone()),
                    icons_style: Some(self.active.icons.style.clone()),
                    accent: Some(self.active.colors.accent.clone()),
                    accent_dim: Some(self.active.colors.accent_dim.clone()),
                    bg_base: Some(self.active.colors.bg_base.clone()),
                    text_primary: Some(self.active.colors.text_primary.clone()),
                    wallpaper_opacity: Some(self.active.assets.wallpaper_opacity),
                    wallpaper_tint_opacity: Some(self.active.assets.wallpaper_tint_opacity),
                    sidebar_image_opacity: Some(self.active.assets.sidebar_image_opacity),
                    preview_image_opacity: Some(self.active.assets.preview_image_opacity),
                    mascot_opacity: Some(self.active.assets.mascot_opacity),
                    mascot_frame: Some(self.active.assets.mascot_frame),
                };
                if let Ok(ov_str) = toml::to_string_pretty(&ov) {
                    let _ = fs::write(&ov_path, ov_str);
                }
            }

            log::info!("Tema ayarları diske kaydedildi: {}", theme_file.display());
            save_theme_name(&self.active_id);
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Persistence helpers
// ─────────────────────────────────────────────────────────────────────────────

pub fn settings_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("settings.toml")
}

fn load_saved_theme_name() -> Option<String> {
    let content = fs::read_to_string(settings_path()).ok()?;
    let table: toml::Table = toml::from_str(&content).ok()?;
    table.get("theme")?.as_str().map(String::from)
}

pub fn load_saved_chooser_theme_name() -> Option<String> {
    let content = fs::read_to_string(settings_path()).ok()?;
    let table: toml::Table = toml::from_str(&content).ok()?;
    table.get("chooser_theme")?.as_str().map(String::from)
}

pub fn save_chooser_theme_name(name: &str) {
    let mut table = read_settings_table();
    if name.trim().is_empty() {
        table.remove("chooser_theme");
    } else {
        table.insert("chooser_theme".to_string(), toml::Value::String(name.to_string()));
    }
    write_settings_table(&table);
}

fn save_theme_name(name: &str) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ok();
    }

    let mut table: toml::Table = fs::read_to_string(&path)
        .ok()
        .and_then(|c| toml::from_str(&c).ok())
        .unwrap_or_default();

    table.insert("theme".to_string(), toml::Value::String(name.to_string()));

    if let Ok(serialized) = toml::to_string_pretty(&table) {
        fs::write(&path, serialized).ok();
    }
}

fn read_settings_table() -> toml::Table {
    fs::read_to_string(settings_path())
        .ok()
        .and_then(|c| toml::from_str(&c).ok())
        .unwrap_or_default()
}

fn write_settings_table(table: &toml::Table) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ok();
    }
    if let Ok(serialized) = toml::to_string_pretty(table) {
        fs::write(&path, serialized).ok();
    }
}

pub fn load_saved_view_scale() -> Option<f32> {
    let table = read_settings_table();
    let val = table.get("view_scale")?;
    if let Some(f) = val.as_float() {
        Some(f as f32)
    } else if let Some(i) = val.as_integer() {
        Some(i as f32)
    } else {
        None
    }
}

pub fn save_view_scale(scale: f32) {
    let mut table = read_settings_table();
    table.insert("view_scale".to_string(), toml::Value::Float(scale as f64));
    write_settings_table(&table);
}

pub fn load_saved_dual_pane_ratio() -> Option<f32> {
    let table = read_settings_table();
    let val = table.get("dual_pane_ratio")?;
    let r = if let Some(f) = val.as_float() {
        f as f32
    } else if let Some(i) = val.as_integer() {
        i as f32
    } else {
        return None;
    };
    Some(r.clamp(0.20, 0.80))
}

pub fn save_dual_pane_ratio(ratio: f32) {
    let mut table = read_settings_table();
    table.insert(
        "dual_pane_ratio".to_string(),
        toml::Value::Float(ratio.clamp(0.20, 0.80) as f64),
    );
    write_settings_table(&table);
}

pub fn load_saved_show_hidden() -> Option<bool> {
    let table = read_settings_table();
    table.get("show_hidden")?.as_bool()
}

pub fn save_show_hidden(show_hidden: bool) {
    let mut table = read_settings_table();
    table.insert("show_hidden".to_string(), toml::Value::Boolean(show_hidden));
    write_settings_table(&table);
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedWorkspacePreset {
    pub dual_pane: bool,
    pub terminal_open: bool,
    pub preview_open: bool,
    pub view_mode: String,
    pub view_scale: f32,
}

pub fn load_custom_workspace_preset() -> Option<SavedWorkspacePreset> {
    let table = read_settings_table();
    let wp = table.get("workspace_preset")?.as_table()?.get("custom")?.as_table()?;
    let dual_pane = wp.get("dual_pane").and_then(|v| v.as_bool()).unwrap_or(false);
    let terminal_open = wp.get("terminal_open").and_then(|v| v.as_bool()).unwrap_or(false);
    let preview_open = wp.get("preview_open").and_then(|v| v.as_bool()).unwrap_or(false);
    let view_mode = wp.get("view_mode").and_then(|v| v.as_str()).unwrap_or("grid").to_string();
    let view_scale = wp
        .get("view_scale")
        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
        .map(|f| (f as f32).clamp(0.6, 2.2))
        .unwrap_or(1.0);
    Some(SavedWorkspacePreset {
        dual_pane,
        terminal_open,
        preview_open,
        view_mode,
        view_scale,
    })
}

pub fn save_custom_workspace_preset(preset: &SavedWorkspacePreset) {
    let mut table = read_settings_table();
    let wp = table
        .entry("workspace_preset")
        .or_insert_with(|| toml::Value::Table(Default::default()));
    if !wp.is_table() {
        *wp = toml::Value::Table(Default::default());
    }
    if let Some(wp_tbl) = wp.as_table_mut() {
        let mut inner = toml::Table::new();
        inner.insert("dual_pane".into(), toml::Value::Boolean(preset.dual_pane));
        inner.insert("terminal_open".into(), toml::Value::Boolean(preset.terminal_open));
        inner.insert("preview_open".into(), toml::Value::Boolean(preset.preview_open));
        inner.insert("view_mode".into(), toml::Value::String(preset.view_mode.clone()));
        inner.insert("view_scale".into(), toml::Value::Float(preset.view_scale.clamp(0.6, 2.2) as f64));
        wp_tbl.insert("custom".into(), toml::Value::Table(inner));
    }
    write_settings_table(&table);
}

pub fn load_dir_view_modes() -> std::collections::HashMap<String, String> {
    let content = fs::read_to_string(settings_path()).ok().unwrap_or_default();
    let table: toml::Table = toml::from_str(&content).ok().unwrap_or_default();
    let mut map = std::collections::HashMap::new();
    if let Some(tbl) = table.get("dir_view_modes").and_then(|v| v.as_table()) {
        for (k, v) in tbl {
            if let Some(s) = v.as_str() {
                map.insert(k.clone(), s.to_string());
            }
        }
    }
    map
}

pub fn save_dir_view_mode(dir_path: &str, mode: &str) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ok();
    }

    let mut table: toml::Table = fs::read_to_string(&path)
        .ok()
        .and_then(|c| toml::from_str(&c).ok())
        .unwrap_or_default();

    let clean = dir_path.trim_end_matches('/');
    let key = if clean.is_empty() { "/" } else { clean };

    let mut modes_table = table.get("dir_view_modes")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();

    modes_table.insert(key.to_string(), toml::Value::String(mode.to_string()));
    table.insert("dir_view_modes".to_string(), toml::Value::Table(modes_table));

    if let Ok(serialized) = toml::to_string_pretty(&table) {
        fs::write(&path, serialized).ok();
    }
}

pub fn load_dir_view_scales() -> std::collections::HashMap<String, f32> {
    let content = fs::read_to_string(settings_path()).ok().unwrap_or_default();
    let table: toml::Table = toml::from_str(&content).ok().unwrap_or_default();
    let mut map = std::collections::HashMap::new();
    if let Some(tbl) = table.get("dir_view_scales").and_then(|v| v.as_table()) {
        for (k, v) in tbl {
            if let Some(f) = v.as_float() {
                map.insert(k.clone(), f as f32);
            } else if let Some(i) = v.as_integer() {
                map.insert(k.clone(), i as f32);
            }
        }
    }
    map
}

pub fn save_dir_view_scale(dir_path: &str, scale: f32) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ok();
    }

    let mut table: toml::Table = fs::read_to_string(&path)
        .ok()
        .and_then(|c| toml::from_str(&c).ok())
        .unwrap_or_default();

    let clean = dir_path.trim_end_matches('/');
    let key = if clean.is_empty() { "/" } else { clean };

    let mut scales_table = table.get("dir_view_scales")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();

    scales_table.insert(key.to_string(), toml::Value::Float(scale as f64));
    table.insert("dir_view_scales".to_string(), toml::Value::Table(scales_table));

    if let Ok(serialized) = toml::to_string_pretty(&table) {
        fs::write(&path, serialized).ok();
    }
}

pub fn load_dir_sorts() -> std::collections::HashMap<String, (String, bool)> {
    let content = fs::read_to_string(settings_path()).ok().unwrap_or_default();
    let table: toml::Table = toml::from_str(&content).ok().unwrap_or_default();
    let mut map = std::collections::HashMap::new();
    if let Some(tbl) = table.get("dir_sorts").and_then(|v| v.as_table()) {
        for (k, v) in tbl {
            if let Some(arr) = v.as_array() {
                if arr.len() >= 2 {
                    let sb = arr[0].as_str().unwrap_or("name").to_string();
                    let sa = arr[1].as_bool().unwrap_or(true);
                    map.insert(k.clone(), (sb, sa));
                }
            }
        }
    }
    map
}

pub fn save_dir_sort(dir_path: &str, sort_by: &str, sort_asc: bool) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ok();
    }

    let mut table: toml::Table = fs::read_to_string(&path)
        .ok()
        .and_then(|c| toml::from_str(&c).ok())
        .unwrap_or_default();

    let clean = dir_path.trim_end_matches('/');
    let key = if clean.is_empty() { "/" } else { clean };

    let mut sorts_table = table.get("dir_sorts")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();

    let arr = vec![toml::Value::String(sort_by.to_string()), toml::Value::Boolean(sort_asc)];
    sorts_table.insert(key.to_string(), toml::Value::Array(arr));
    table.insert("dir_sorts".to_string(), toml::Value::Table(sorts_table));

    if let Ok(serialized) = toml::to_string_pretty(&table) {
        fs::write(&path, serialized).ok();
    }
}

pub fn load_saved_media_grid_style() -> Option<crate::state::MediaGridStyle> {
    let content = fs::read_to_string(settings_path()).ok()?;
    let table: toml::Table = toml::from_str(&content).ok()?;
    let val = table.get("media_grid_style")?.as_str()?;
    match val {
        "masonry" => Some(crate::state::MediaGridStyle::Masonry),
        "nemo" | "nemogrid" | "nemo_grid" => Some(crate::state::MediaGridStyle::NemoGrid),
        _ => None,
    }
}

pub fn save_media_grid_style(style: crate::state::MediaGridStyle) {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ok();
    }

    let mut table: toml::Table = fs::read_to_string(&path)
        .ok()
        .and_then(|c| toml::from_str(&c).ok())
        .unwrap_or_default();

    let str_val = match style {
        crate::state::MediaGridStyle::Masonry => "masonry",
        crate::state::MediaGridStyle::NemoGrid => "nemo_grid",
    };
    table.insert("media_grid_style".to_string(), toml::Value::String(str_val.to_string()));

    if let Ok(serialized) = toml::to_string_pretty(&table) {
        fs::write(&path, serialized).ok();
    }
}


// ─────────────────────────────────────────────────────────────────────────────
// src/theme/defaults.rs inline (built-in temalar)
// ─────────────────────────────────────────────────────────────────────────────

pub mod defaults {
    use super::types::AexTheme;
    use std::collections::HashMap;

    pub fn default_theme() -> AexTheme {
        AexTheme::default()
    }

    pub fn catppuccin_mocha() -> AexTheme {
        let mut t = AexTheme::default();
        t.meta.name = "Catppuccin Mocha".into();
        t.meta.author = "catppuccin".into();
        t.meta.description = "Soothing pastel theme for the high-spirited".into();
        t.colors.bg_base     = "#1e1e2e".into();
        t.colors.bg_mantle   = "#181825".into();
        t.colors.bg_crust    = "#11111b".into();
        t.colors.bg_surface0 = "#313244".into();
        t.colors.bg_surface1 = "#45475a".into();
        t.colors.bg_surface2 = "#585b70".into();
        t.colors.accent      = "#cba6f7".into();
        t.colors.accent_dim  = "#9874c9".into();
        t.colors.accent_glow = "#cba6f730".into();
        t.colors.text_primary   = "#cdd6f4".into();
        t.colors.text_secondary = "#bac2de".into();
        t.colors.text_hint      = "#6c7086".into();
        t.colors.text_disabled  = "#45475a".into();
        t.colors.success = "#a6e3a1".into();
        t.colors.warning = "#f9e2af".into();
        t.colors.danger  = "#f38ba8".into();
        t.colors.info    = "#89dceb".into();
        t.colors.border       = "#45475a".into();
        t.colors.border_focus = "#cba6f7".into();
        t.effects.window_opacity  = 0.87;
        t.effects.sidebar_opacity = 0.76;
        t.effects.panel_opacity   = 0.89;
        t.effects.card_opacity    = 0.82;
        t.effects.toolbar_opacity = 0.81;
        t
    }

    pub fn nord() -> AexTheme {
        let mut t = AexTheme::default();
        t.meta.name = "Nord".into();
        t.meta.author = "arcticicestudio".into();
        t.meta.description = "An arctic, north-bluish color palette".into();
        t.colors.bg_base     = "#2e3440".into();
        t.colors.bg_mantle   = "#242933".into();
        t.colors.bg_crust    = "#1c2028".into();
        t.colors.bg_surface0 = "#3b4252".into();
        t.colors.bg_surface1 = "#434c5e".into();
        t.colors.bg_surface2 = "#4c566a".into();
        t.colors.accent      = "#88c0d0".into();
        t.colors.accent_dim  = "#5e97ad".into();
        t.colors.accent_glow = "#88c0d030".into();
        t.colors.text_primary   = "#eceff4".into();
        t.colors.text_secondary = "#d8dee9".into();
        t.colors.text_hint      = "#616e88".into();
        t.colors.text_disabled  = "#434c5e".into();
        t.colors.success = "#a3be8c".into();
        t.colors.warning = "#ebcb8b".into();
        t.colors.danger  = "#bf616a".into();
        t.colors.info    = "#81a1c1".into();
        t.colors.border       = "#3b4252".into();
        t.colors.border_focus = "#88c0d0".into();
        t.effects.window_opacity  = 0.92;
        t.effects.sidebar_opacity = 0.83;
        t.effects.panel_opacity   = 0.94;
        t.effects.card_opacity    = 0.88;
        t.effects.toolbar_opacity = 0.86;
        t
    }

    pub fn gruvbox() -> AexTheme {
        let mut t = AexTheme::default();
        t.meta.name = "Gruvbox Dark".into();
        t.meta.author = "morhetz".into();
        t.meta.description = "Retro groove color scheme".into();
        t.colors.bg_base     = "#1d2021".into();
        t.colors.bg_mantle   = "#282828".into();
        t.colors.bg_crust    = "#141617".into();
        t.colors.bg_surface0 = "#3c3836".into();
        t.colors.bg_surface1 = "#504945".into();
        t.colors.bg_surface2 = "#665c54".into();
        t.colors.accent      = "#d79921".into();
        t.colors.accent_dim  = "#b57614".into();
        t.colors.accent_glow = "#d7992130".into();
        t.colors.text_primary   = "#ebdbb2".into();
        t.colors.text_secondary = "#d5c4a1".into();
        t.colors.text_hint      = "#928374".into();
        t.colors.text_disabled  = "#504945".into();
        t.colors.success = "#b8bb26".into();
        t.colors.warning = "#fabd2f".into();
        t.colors.danger  = "#fb4934".into();
        t.colors.info    = "#83a598".into();
        t.colors.border       = "#3c3836".into();
        t.colors.border_focus = "#d79921".into();
        t.effects.window_opacity  = 0.96;
        t.effects.sidebar_opacity = 0.90;
        t.effects.panel_opacity   = 0.97;
        t.effects.card_opacity    = 0.93;
        t.effects.toolbar_opacity = 0.92;
        t
    }

    pub fn rose_pine() -> AexTheme {
        let mut t = AexTheme::default();
        t.meta.name = "Rosé Pine".into();
        t.meta.author = "rose-pine".into();
        t.meta.description = "All natural pine, faux fur and a bit of soho vibes".into();
        t.colors.bg_base     = "#191724".into();
        t.colors.bg_mantle   = "#1f1d2e".into();
        t.colors.bg_crust    = "#26233a".into();
        t.colors.bg_surface0 = "#2a2837".into();
        t.colors.bg_surface1 = "#403d52".into();
        t.colors.bg_surface2 = "#524f67".into();
        t.colors.accent      = "#c4a7e7".into();
        t.colors.accent_dim  = "#9678bf".into();
        t.colors.accent_glow = "#c4a7e730".into();
        t.colors.text_primary   = "#e0def4".into();
        t.colors.text_secondary = "#908caa".into();
        t.colors.text_hint      = "#6e6a86".into();
        t.colors.text_disabled  = "#403d52".into();
        t.colors.success = "#31748f".into();
        t.colors.warning = "#f6c177".into();
        t.colors.danger  = "#eb6f92".into();
        t.colors.info    = "#9ccfd8".into();
        t.colors.border       = "#403d52".into();
        t.colors.border_focus = "#c4a7e7".into();
        t.effects.window_opacity  = 0.84;
        t.effects.sidebar_opacity = 0.73;
        t.effects.panel_opacity   = 0.88;
        t.effects.card_opacity    = 0.82;
        t.effects.toolbar_opacity = 0.78;
        t
    }

    pub fn rose_dark() -> AexTheme {
        let mut t = AexTheme::default();
        t.meta.name = "Rose Dark".into();
        t.meta.author = "arch-explorer".into();
        t.meta.description = "Neon rose and dark purple palette matching the design".into();
        t.colors.bg_base     = "#0f0f17".into();
        t.colors.bg_mantle   = "#13131e".into();
        t.colors.bg_crust    = "#0a0a10".into();
        t.colors.bg_surface0 = "#1b1b2a".into();
        t.colors.bg_surface1 = "#27273d".into();
        t.colors.bg_surface2 = "#4e2738".into();
        t.colors.accent      = "#ff6b9d".into();
        t.colors.accent_dim  = "#cc4f7c".into();
        t.colors.accent_glow = "#ff6b9d30".into();
        t.colors.text_primary   = "#f0eeff".into();
        t.colors.text_secondary = "#9a9ab2".into();
        t.colors.text_hint      = "#60607a".into();
        t.colors.text_disabled  = "#3a3a52".into();
        t.colors.success = "#5aff8e".into();
        t.colors.warning = "#ffd166".into();
        t.colors.danger  = "#ff5f6d".into();
        t.colors.info    = "#8264ff".into();
        t.colors.border       = "#232336".into();
        t.colors.border_focus = "#ff6b9d".into();
        t.effects.window_opacity  = 0.85;
        t.effects.sidebar_opacity = 0.75;
        t.effects.panel_opacity   = 0.90;
        t.effects.card_opacity    = 0.85;
        t.effects.toolbar_opacity = 0.80;
        t
    }

    pub fn tokyo_night() -> AexTheme {
        let mut t = AexTheme::default();
        t.meta.name = "Tokyo Night".into();
        t.meta.author = "folke".into();
        t.meta.description = "A clean, dark Neovim theme that celebrates the lights of Downtown Tokyo".into();
        t.colors.bg_base     = "#1a1b26".into();
        t.colors.bg_mantle   = "#16161e".into();
        t.colors.bg_crust    = "#13141c".into();
        t.colors.bg_surface0 = "#24283b".into();
        t.colors.bg_surface1 = "#2f3549".into();
        t.colors.bg_surface2 = "#383e5a".into();
        t.colors.accent      = "#7aa2f7".into();
        t.colors.accent_dim  = "#3d59a1".into();
        t.colors.accent_glow = "#7aa2f730".into();
        t.colors.text_primary   = "#c0caf5".into();
        t.colors.text_secondary = "#9aa5ce".into();
        t.colors.text_hint      = "#565f89".into();
        t.colors.text_disabled  = "#414868".into();
        t.colors.success = "#9ece6a".into();
        t.colors.warning = "#e0af68".into();
        t.colors.danger  = "#f7768e".into();
        t.colors.info    = "#7dcfff".into();
        t.colors.border       = "#292e42".into();
        t.colors.border_focus = "#7aa2f7".into();
        t.effects.window_opacity  = 0.90;
        t.effects.sidebar_opacity = 0.80;
        t.effects.panel_opacity   = 0.92;
        t.effects.card_opacity    = 0.86;
        t.effects.toolbar_opacity = 0.84;
        t
    }

    pub fn dracula() -> AexTheme {
        let mut t = AexTheme::default();
        t.meta.name = "Dracula".into();
        t.meta.author = "dracula".into();
        t.meta.description = "Famous dark theme for hackers and vampires".into();
        t.colors.bg_base     = "#282a36".into();
        t.colors.bg_mantle   = "#21222c".into();
        t.colors.bg_crust    = "#191a21".into();
        t.colors.bg_surface0 = "#343746".into();
        t.colors.bg_surface1 = "#44475a".into();
        t.colors.bg_surface2 = "#6272a4".into();
        t.colors.accent      = "#bd93f9".into();
        t.colors.accent_dim  = "#ff79c6".into();
        t.colors.accent_glow = "#bd93f930".into();
        t.colors.text_primary   = "#f8f8f2".into();
        t.colors.text_secondary = "#bfbfbf".into();
        t.colors.text_hint      = "#6272a4".into();
        t.colors.text_disabled  = "#44475a".into();
        t.colors.success = "#50fa7b".into();
        t.colors.warning = "#f1fa8c".into();
        t.colors.danger  = "#ff5555".into();
        t.colors.info    = "#8be9fd".into();
        t.colors.border       = "#44475a".into();
        t.colors.border_focus = "#bd93f9".into();
        t.effects.window_opacity  = 0.95;
        t.effects.sidebar_opacity = 0.88;
        t.effects.panel_opacity   = 0.96;
        t.effects.card_opacity    = 0.90;
        t.effects.toolbar_opacity = 0.90;
        t
    }

    pub fn cyberpunk() -> AexTheme {
        let mut t = AexTheme::default();
        t.meta.name = "Cyberpunk Neon".into();
        t.meta.author = "arch-explorer".into();
        t.meta.description = "High contrast futuristic neon theme".into();
        t.colors.bg_base     = "#0b0c16".into();
        t.colors.bg_mantle   = "#070710".into();
        t.colors.bg_crust    = "#04040a".into();
        t.colors.bg_surface0 = "#1a1c2e".into();
        t.colors.bg_surface1 = "#262947".into();
        t.colors.bg_surface2 = "#3b1b3b".into();
        t.colors.accent      = "#00ffcc".into();
        t.colors.accent_dim  = "#ff0055".into();
        t.colors.accent_glow = "#00ffcc30".into();
        t.colors.text_primary   = "#f0f6fc".into();
        t.colors.text_secondary = "#8b949e".into();
        t.colors.text_hint      = "#484f58".into();
        t.colors.text_disabled  = "#30363d".into();
        t.colors.success = "#00ff66".into();
        t.colors.warning = "#ffee00".into();
        t.colors.danger  = "#ff0055".into();
        t.colors.info    = "#00e5ff".into();
        t.colors.border       = "#1e2238".into();
        t.colors.border_focus = "#00ffcc".into();
        t.effects.window_opacity  = 0.75;
        t.effects.sidebar_opacity = 0.65;
        t.effects.panel_opacity   = 0.80;
        t.effects.card_opacity    = 0.72;
        t.effects.toolbar_opacity = 0.70;
        t
    }

    pub fn solarized_dark() -> AexTheme {
        let mut t = AexTheme::default();
        t.meta.name = "Solarized Dark".into();
        t.meta.author = "Ethan Schoonover".into();
        t.meta.description = "Precision colors for machines and people".into();
        t.colors.bg_base     = "#002b36".into();
        t.colors.bg_mantle   = "#073642".into();
        t.colors.bg_crust    = "#00212b".into();
        t.colors.bg_surface0 = "#0a4250".into();
        t.colors.bg_surface1 = "#0e5060".into();
        t.colors.bg_surface2 = "#146274".into();
        t.colors.accent      = "#268bd2".into();
        t.colors.accent_dim  = "#2aa198".into();
        t.colors.accent_glow = "#268bd230".into();
        t.colors.text_primary   = "#93a1a1".into();
        t.colors.text_secondary = "#839496".into();
        t.colors.text_hint      = "#586e75".into();
        t.colors.text_disabled  = "#073642".into();
        t.colors.success = "#859900".into();
        t.colors.warning = "#b58900".into();
        t.colors.danger  = "#dc322f".into();
        t.colors.info    = "#6c71c4".into();
        t.colors.border       = "#0a4250".into();
        t.colors.border_focus = "#268bd2".into();
        t.effects.window_opacity  = 0.89;
        t.effects.sidebar_opacity = 0.79;
        t.effects.panel_opacity   = 0.91;
        t.effects.card_opacity    = 0.85;
        t.effects.toolbar_opacity = 0.83;
        t
    }

    pub fn agnes_tachyon() -> AexTheme {
        let mut t = AexTheme::default();
        t.meta.name = "Agnes Tachyon".into();
        t.meta.author = "Uma Musume / Tachyon Lab".into();
        t.meta.description = "Crimson test-tube, amber sweater & cyan lab vials theme for Agnes Tachyon".into();
        t.colors.bg_base        = "#0f0d16".into();
        t.colors.bg_mantle      = "#0a0910".into();
        t.colors.bg_crust       = "#06050a".into();
        t.colors.bg_surface0    = "#1a1726".into();
        t.colors.bg_surface1    = "#252136".into();
        t.colors.bg_surface2    = "#352f4d".into();
        t.colors.accent         = "#2de2cf".into(); // bioluminescent lab vial cyan
        t.colors.accent_dim     = "#f4b860".into(); // warm amber sweater & tungsten lamp
        t.colors.accent_glow    = "#2de2cf34".into();
        t.colors.text_primary   = "#f5f2f8".into();
        t.colors.text_secondary = "#bab2cc".into();
        t.colors.text_hint      = "#7a7191".into();
        t.colors.text_disabled  = "#464059".into();
        t.colors.success        = "#2de2cf".into();
        t.colors.warning        = "#f4b860".into();
        t.colors.danger         = "#ff4d6d".into(); // glowing crimson test tube
        t.colors.info           = "#c77dff".into(); // reactive reagent violet
        t.colors.border         = "#2c2640".into();
        t.colors.border_focus   = "#2de2cf".into();
        t.effects.window_opacity  = 0.88;
        t.effects.sidebar_opacity = 0.84;
        t.effects.panel_opacity   = 0.90;
        t.effects.card_opacity    = 0.85;
        t.effects.toolbar_opacity = 0.84;
        t
    }

    pub fn builtin_themes() -> HashMap<String, AexTheme> {
        let mut map = HashMap::new();
        map.insert("default".into(),           default_theme());
        map.insert("rose-dark".into(),         rose_dark());
        map.insert("tokyo-night".into(),       tokyo_night());
        map.insert("dracula".into(),           dracula());
        map.insert("cyberpunk".into(),         cyberpunk());
        map.insert("solarized-dark".into(),    solarized_dark());
        map.insert("catppuccin-mocha".into(),  catppuccin_mocha());
        map.insert("nord".into(),              nord());
        map.insert("gruvbox".into(),           gruvbox());
        map.insert("rose-pine".into(),         rose_pine());
        map.insert("agnes-tachyon".into(),     agnes_tachyon());
        map
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// src/theme/egui_bridge.rs inline
// ─────────────────────────────────────────────────────────────────────────────

pub mod egui_bridge {
    use super::types;
    use super::types::AexTheme;
    use egui::{style::*, Color32, FontId, FontFamily, Margin, Rounding, Shadow, Stroke, Vec2};

    /// AexTheme → egui::Style dönüşümü
    /// Bu fonksiyon her tema değişiminde çağrılır
    pub fn aex_to_egui_style(t: &AexTheme) -> std::sync::Arc<egui::Style> {
        let c = &t.colors;
        let s = &t.shape;
        let sp = &t.spacing;

        let mut style = egui::Style::default();

        // ── Visuals ──────────────────────────────────────────────────────
        let mut vis = Visuals::dark();

        let win_comp = &t.components.window;
        let btn_comp = &t.components.button;
        let inp_comp = &t.components.input;

        vis.override_text_color = Some(win_comp.fg_color().unwrap_or_else(|| c.text_primary()));
        vis.hyperlink_color     = c.accent();
        vis.faint_bg_color      = c.bg_surface0();
        vis.extreme_bg_color    = inp_comp.bg_color().unwrap_or_else(|| c.bg_crust());
        vis.code_bg_color       = c.bg_mantle();
        vis.warn_fg_color       = c.warning();
        vis.error_fg_color      = c.danger();
        vis.selection           = Selection {
            bg_fill:     Color32::from_rgba_unmultiplied(
                c.accent().r(), c.accent().g(), c.accent().b(), 60
            ),
            stroke:      Stroke::new(1.0_f32, c.accent()),
        };

        // Panel backgrounds
        vis.panel_fill   = win_comp.bg_color().unwrap_or_else(|| {
            if t.effects.glass_panels {
                Color32::from_rgba_unmultiplied(
                    c.bg_mantle().r(), c.bg_mantle().g(), c.bg_mantle().b(),
                    (t.effects.panel_opacity * 255.0) as u8,
                )
            } else {
                c.bg_mantle()
            }
        });

        vis.window_fill  = win_comp.bg_color().unwrap_or_else(|| {
            if t.effects.glass_panels {
                Color32::from_rgba_unmultiplied(
                    c.bg_base().r(), c.bg_base().g(), c.bg_base().b(),
                    (t.effects.window_opacity * 255.0) as u8,
                )
            } else {
                c.bg_base()
            }
        });
        vis.window_stroke = Stroke::new(
            win_comp.border_width.unwrap_or(1.0),
            win_comp.border_color_val().unwrap_or_else(|| c.border()),
        );
        vis.window_rounding = Rounding::same(win_comp.radius.unwrap_or(s.radius_lg));
        vis.window_shadow  = if t.effects.shadow_enabled {
            Shadow {
                offset: Vec2::new(t.effects.shadow_offset_x, t.effects.shadow_offset_y),
                blur:   win_comp.shadow_blur.unwrap_or(t.effects.shadow_blur),
                spread: 0.0,
                color:  types::hex_to_color32(if win_comp.shadow_color.trim().is_empty() {
                    &t.effects.shadow_color
                } else {
                    &win_comp.shadow_color
                }),
            }
        } else {
            Shadow::NONE
        };

        let btn_radius = Rounding::same(btn_comp.radius.unwrap_or(s.radius_md));
        let btn_bw = btn_comp.border_width.unwrap_or(1.0);
        let btn_bc = btn_comp.border_color_val().unwrap_or_else(|| c.border());

        // Widgets (normal state)
        vis.widgets.noninteractive = WidgetVisuals {
            bg_fill:   btn_comp.bg_color().unwrap_or_else(|| c.bg_surface0()),
            weak_bg_fill: c.bg_mantle(),
            bg_stroke: Stroke::new(btn_bw, btn_bc),
            rounding:  btn_radius,
            fg_stroke: Stroke::new(1.0_f32, btn_comp.fg_color().unwrap_or_else(|| c.text_secondary())),
            expansion: 0.0,
        };

        // Inactive (hoverable)
        vis.widgets.inactive = WidgetVisuals {
            bg_fill:   btn_comp.bg_color().unwrap_or_else(|| c.bg_surface0()),
            weak_bg_fill: c.bg_mantle(),
            bg_stroke: Stroke::new(btn_bw, btn_bc),
            rounding:  btn_radius,
            fg_stroke: Stroke::new(1.0_f32, btn_comp.fg_color().unwrap_or_else(|| c.text_primary())),
            expansion: 0.0,
        };

        // Hovered
        vis.widgets.hovered = WidgetVisuals {
            bg_fill:   btn_comp.bg_hover_color().unwrap_or_else(|| c.bg_surface1()),
            weak_bg_fill: c.bg_surface0(),
            bg_stroke: Stroke::new(btn_bw, btn_comp.border_color_val().unwrap_or_else(|| c.border_focus())),
            rounding:  btn_radius,
            fg_stroke: Stroke::new(1.5_f32, btn_comp.fg_hover_color().unwrap_or_else(|| c.text_primary())),
            expansion: 1.0,
        };

        // Active (pressed)
        vis.widgets.active = WidgetVisuals {
            bg_fill:   btn_comp.bg_active_color().unwrap_or_else(|| c.bg_surface2()),
            weak_bg_fill: c.bg_surface1(),
            bg_stroke: Stroke::new(btn_bw, btn_comp.border_color_val().unwrap_or_else(|| c.accent())),
            rounding:  btn_radius,
            fg_stroke: Stroke::new(2.0_f32, btn_comp.fg_active_color().unwrap_or_else(|| c.accent())),
            expansion: 1.0,
        };

        // Open (dropdown vb.)
        vis.widgets.open = WidgetVisuals {
            bg_fill:   btn_comp.bg_hover_color().unwrap_or_else(|| c.bg_surface1()),
            weak_bg_fill: c.bg_surface0(),
            bg_stroke: Stroke::new(btn_bw, btn_comp.border_color_val().unwrap_or_else(|| c.accent())),
            rounding:  btn_radius,
            fg_stroke: Stroke::new(1.5_f32, btn_comp.fg_active_color().unwrap_or_else(|| c.accent())),
            expansion: 0.0,
        };

        style.visuals = vis;

        // ── Spacing ──────────────────────────────────────────────────────
        style.spacing.item_spacing    = Vec2::new(sp.sm, sp.sm);
        style.spacing.button_padding  = Vec2::new(
            btn_comp.padding_x.unwrap_or(sp.md),
            btn_comp.padding_y.unwrap_or(sp.sm),
        );
        style.spacing.menu_margin     = Margin::same(sp.sm);
        style.spacing.indent          = sp.xl;
        style.spacing.interact_size   = Vec2::new(sp.xxl * 2.0, t.layout.item_height);
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.handle_min_length = 24.0;
        style.spacing.scroll.bar_inner_margin = 2.0;
        style.spacing.scroll.bar_outer_margin = 2.0;

        // ── Text Styles ───────────────────────────────────────────────────
        style.text_styles = {
            use egui::TextStyle::*;
            [
                (Small,   FontId::new(t.typography.size_xs,   FontFamily::Proportional)),
                (Body,    FontId::new(t.typography.size_base, FontFamily::Proportional)),
                (Button,  FontId::new(t.typography.size_base, FontFamily::Proportional)),
                (Heading, FontId::new(t.typography.size_xl,   FontFamily::Proportional)),
                (Monospace, FontId::new(t.typography.size_base, FontFamily::Monospace)),
            ]
            .into()
        };

        std::sync::Arc::new(style)
    }

    /// Accent rengiyle primary button style — manual çizimler için
    pub fn accent_button_bg(t: &AexTheme, hovered: bool, active: bool) -> Color32 {
        if active       { t.colors.accent_dim() }
        else if hovered { t.colors.accent() }
        else            { t.colors.accent_dim() }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Hazır Tema Paketi Dışa / İçe Aktarma (.aexpack — .aex + assets + SCSS/Lua)
// ─────────────────────────────────────────────────────────────────────────────

fn sanitize_theme_slug(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches(".aex");
    let cleaned: String = trimmed
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed_dashes = cleaned.trim_matches('-').to_string();
    if trimmed_dashes.is_empty() {
        "custom-theme".to_string()
    } else {
        trimmed_dashes
    }
}

pub fn default_bundle_export_path(theme_id: &str) -> PathBuf {
    let slug = sanitize_theme_slug(theme_id);
    if let Some(dl) = dirs::download_dir().filter(|d| d.is_dir()) {
        return dl.join(format!("{}.aexpack", slug));
    }
    let exp = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("exports");
    let _ = fs::create_dir_all(&exp);
    exp.join(format!("{}.aexpack", slug))
}

pub(crate) fn zip_looks_like_theme_bundle(path: &Path) -> bool {
    let p_str = path.to_string_lossy().to_string();
    let list_out = std::process::Command::new("unzip")
        .args(["-Z", "-1", &p_str])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .or_else(|| {
            std::process::Command::new("bsdtar")
                .args(["-tf", &p_str])
                .output()
                .ok()
                .filter(|o| o.status.success())
        });
    let Some(out) = list_out else {
        return false;
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    let mut has_manifest = false;
    let mut has_aex = false;
    for line in txt.lines() {
        let lower = line.trim().to_lowercase();
        if lower.ends_with(".aex") {
            has_aex = true;
            break;
        }
        if lower == "manifest.json" || lower.ends_with("/manifest.json") {
            has_manifest = true;
        }
    }
    has_aex || has_manifest
}

pub fn discover_importable_bundles() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut dirs_to_scan = Vec::new();
    if let Some(d) = dirs::download_dir() {
        dirs_to_scan.push(d);
    }
    if let Some(d) = dirs::desktop_dir() {
        dirs_to_scan.push(d);
    }
    if let Some(cfg) = dirs::config_dir() {
        dirs_to_scan.push(cfg.join("arch-explorer").join("exports"));
        dirs_to_scan.push(cfg.join("arch-explorer").join("themes"));
    }
    for dir in dirs_to_scan {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            let lower = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_lowercase();
            if lower.ends_with(".aexpack") {
                found.push(p);
            } else if lower.ends_with(".zip") {
                // Rastgele Downloads .zip dosyalarını tema paketi sanma; yalnızca içinde .aex / manifest bulunanları kabul et!
                let sz = p.metadata().map(|m| m.len()).unwrap_or(0);
                if sz > 0 && sz <= 150 * 1024 * 1024 && zip_looks_like_theme_bundle(&p) {
                    found.push(p);
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

pub fn export_theme_bundle(
    theme_id: &str,
    theme: &AexTheme,
    out_bundle_path: &Path,
) -> Result<PathBuf, String> {
    let slug = sanitize_theme_slug(theme_id);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stage_root = std::env::temp_dir().join(format!("ae_bundle_exp_{}_{}", std::process::id(), nonce));
    let pack_dir = stage_root.join(&slug);
    let assets_dir = pack_dir.join("assets");
    fs::create_dir_all(&assets_dir).map_err(|e| format!("Paket dizini oluşturulamadı: {}", e))?;

    let mut bundled = theme.clone();
    external_style::apply_custom_css_rules(&mut bundled);

    let copy_asset = |slot: &mut String, idx: usize| -> Result<(), String> {
        if slot.trim().is_empty() {
            return Ok(());
        }
        let Some(src) = theme.assets.resolve_path(slot) else {
            return Ok(());
        };
        if !src.is_file() {
            return Ok(());
        }
        let leaf = src
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("asset_{}", idx));
        let mut dst = assets_dir.join(&leaf);
        let mut final_name = leaf.clone();
        if dst.exists() {
            final_name = format!("{}_{}", idx, leaf);
            dst = assets_dir.join(&final_name);
        }
        fs::copy(&src, &dst).map_err(|e| format!("Varlık kopyalanamadı ({}): {}", leaf, e))?;
        *slot = format!("assets/{}", final_name);
        Ok(())
    };

    copy_asset(&mut bundled.assets.wallpaper, 1)?;
    copy_asset(&mut bundled.assets.sidebar_image, 2)?;
    copy_asset(&mut bundled.assets.preview_image, 3)?;
    copy_asset(&mut bundled.assets.mascot_gif, 4)?;
    copy_asset(&mut bundled.assets.banner_image, 5)?;
    bundled.assets.base_dir = None;

    if let Some(ref src_base) = theme.assets.base_dir {
        for extra in ["theme.scss", "style.scss", "style.css", "theme.lua", "init.lua"] {
            let src_extra = src_base.join(extra);
            if src_extra.is_file() {
                let _ = fs::copy(&src_extra, pack_dir.join(extra));
            }
        }
    }

    let aex_toml = toml::to_string_pretty(&bundled)
        .map_err(|e| format!("Tema serialize edilemedi: {}", e))?;
    fs::write(pack_dir.join(format!("{}.aex", slug)), aex_toml)
        .map_err(|e| format!(".aex dosyası yazılamadı: {}", e))?;

    let manifest = serde_json::json!({
        "format": "aexpack-v1",
        "id": slug,
        "name": bundled.meta.name,
        "author": bundled.meta.author,
    });
    if let Ok(m_str) = serde_json::to_string_pretty(&manifest) {
        let _ = fs::write(pack_dir.join("manifest.json"), m_str);
    }

    if let Some(parent) = out_bundle_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Çıktı klasörü oluşturulamadı: {}", e))?;
    }

    let out_str = out_bundle_path.to_string_lossy().to_string();
    let stage_str = stage_root.to_string_lossy().to_string();
    let is_zip = out_str.to_lowercase().ends_with(".zip");
    let packed_ok = if is_zip {
        std::process::Command::new("bsdtar")
            .args(["-a", "-cf", &out_str, "-C", &stage_str, &slug])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        std::process::Command::new("tar")
            .args(["-czf", &out_str, "-C", &stage_str, &slug])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    let _ = fs::remove_dir_all(&stage_root);
    if !packed_ok {
        return Err("Tema paketi arşivlenemedi".to_string());
    }
    Ok(out_bundle_path.to_path_buf())
}

pub fn import_theme_bundle(bundle_path: &Path) -> Result<(String, PathBuf), String> {
    if !bundle_path.is_file() {
        return Err(format!("Paket bulunamadı: {}", bundle_path.display()));
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let unpack_root = std::env::temp_dir().join(format!("ae_bundle_imp_{}_{}", std::process::id(), nonce));
    fs::create_dir_all(&unpack_root).map_err(|e| format!("Geçici dizin açılamadı: {}", e))?;

    let b_str = bundle_path.to_string_lossy().to_string();
    let u_str = unpack_root.to_string_lossy().to_string();
    let lower = b_str.to_lowercase();
    let unpacked_ok = if lower.ends_with(".zip") {
        std::process::Command::new("unzip")
            .args(["-o", "-qq", &b_str, "-d", &u_str])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            || std::process::Command::new("bsdtar")
                .args(["-xf", &b_str, "-C", &u_str])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
    } else {
        std::process::Command::new("tar")
            .args(["-xzf", &b_str, "-C", &u_str])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            || std::process::Command::new("bsdtar")
                .args(["-xf", &b_str, "-C", &u_str])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
    };

    if !unpacked_ok {
        let _ = fs::remove_dir_all(&unpack_root);
        return Err("Tema paketi açılamadı (geçersiz .aexpack/.zip arşivi)".to_string());
    }

    // Paket içindeki .aex dosyasını bul (sembolik linklere izin verme)
    let mut found_aex: Option<PathBuf> = None;
    for ent in walkdir::WalkDir::new(&unpack_root).into_iter().flatten() {
        if ent.path_is_symlink() || !ent.file_type().is_file() {
            continue;
        }
        if ent.path().extension().and_then(|e| e.to_str()) == Some("aex") {
            found_aex = Some(ent.into_path());
            break;
        }
    }

    let Some(aex_src) = found_aex else {
        let _ = fs::remove_dir_all(&unpack_root);
        return Err("Paket içinde .aex tema tanımı bulunamadı".to_string());
    };

    let parsed = load_theme_file(&aex_src).map_err(|e| {
        let _ = fs::remove_dir_all(&unpack_root);
        format!("Tema okunamadı: {}", e)
    })?;

    let raw_id = aex_src
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&parsed.meta.name);
    let theme_id = sanitize_theme_slug(raw_id);
    let themes_dir = custom_themes_dir()
        .ok_or_else(|| {
            let _ = fs::remove_dir_all(&unpack_root);
            "Kullanıcı tema dizini bulunamadı".to_string()
        })?;
    let dest_dir = themes_dir.join(&theme_id);
    let dest_assets = dest_dir.join("assets");
    fs::create_dir_all(&dest_assets).map_err(|e| {
        let _ = fs::remove_dir_all(&unpack_root);
        format!("Hedef tema klasörü oluşturulamadı: {}", e)
    })?;

    let pack_root = aex_src.parent().unwrap_or(&unpack_root);
    for ent in walkdir::WalkDir::new(pack_root).into_iter().flatten() {
        if ent.path_is_symlink() || !ent.file_type().is_file() {
            continue;
        }
        let Ok(rel) = ent.path().strip_prefix(pack_root) else {
            continue;
        };
        if rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir))
        {
            continue;
        }
        let target = if ent.path() == aex_src {
            dest_dir.join(format!("{}.aex", theme_id))
        } else {
            dest_dir.join(rel)
        };
        if let Some(p) = target.parent() {
            let _ = fs::create_dir_all(p);
        }
        let _ = fs::copy(ent.path(), &target);
    }

    // Eski override yan dosyasını sıfırla ki yeni içe aktarılan paket tam uygulansın
    if let Some(ov_path) = theme_override_path(&theme_id) {
        let _ = fs::remove_file(ov_path);
    }
    let flat_stale = themes_dir.join(format!("{}.aex", theme_id));
    if flat_stale.is_file() {
        let _ = fs::remove_file(flat_stale);
    }

    let _ = fs::remove_dir_all(&unpack_root);
    Ok((theme_id, dest_dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rose_dark_theme() {
        let builtins = defaults::builtin_themes();
        let rose = builtins.get("rose-dark").expect("rose-dark theme must be present");
        assert_eq!(rose.meta.name, "Rose Dark");
        assert_eq!(rose.colors.accent, "#ff6b9d");
        assert_eq!(rose.colors.bg_base, "#0f0f17");
        assert_eq!(rose.effects.window_opacity, 0.85);
        assert_eq!(rose.effects.sidebar_opacity, 0.75);
        assert_eq!(rose.effects.card_opacity, 0.85);
        assert_eq!(rose.effects.toolbar_opacity, 0.80);
        assert_eq!(rose.effects.panel_opacity, 0.90);
    }

    #[test]
    fn test_transparency_effects_and_style() {
        let theme = defaults::rose_dark();
        let style = egui_bridge::aex_to_egui_style(&theme);
        assert_eq!(style.visuals.window_fill.a(), (0.85 * 255.0) as u8);
        assert_eq!(style.visuals.panel_fill.a(), (0.90 * 255.0) as u8);
    }

    #[test]
    fn test_agnes_tachyon_theme() {
        let builtins = defaults::builtin_themes();
        let agnes = builtins.get("agnes-tachyon").expect("agnes-tachyon theme must be present");
        assert_eq!(agnes.meta.name, "Agnes Tachyon");
        assert_eq!(agnes.colors.accent, "#2de2cf");
        assert_eq!(agnes.colors.accent_dim, "#f4b860");
        assert_eq!(agnes.colors.bg_base, "#0f0d16");
        assert_eq!(agnes.effects.window_opacity, 0.88);
        assert_eq!(agnes.effects.sidebar_opacity, 0.84);
        assert_eq!(agnes.effects.panel_opacity, 0.90);
        assert_eq!(agnes.effects.card_opacity, 0.85);
        assert_eq!(agnes.effects.toolbar_opacity, 0.84);
    }
}
