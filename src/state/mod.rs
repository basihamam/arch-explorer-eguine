// ─────────────────────────────────────────────────────────────────────────────
// src/state/mod.rs
// AppState — Arch Explorer'ın merkezi state makinesi
// Explorer.js'in Rust karşılığı. Her şey buradan geçer.
// ─────────────────────────────────────────────────────────────────────────────

use std::collections::{HashSet, VecDeque};
use std::time::Instant;
use crate::backend::fs_ops::{FileEntry, DirectoryListing, Bookmark, DriveInfo};
use crate::backend::mounts::BlockDevice;

// ─── Enums ───────────────────────────────────────────────────────────────────

pub const MIN_VIEW_SCALE: f32 = 0.22;
pub const MAX_VIEW_SCALE: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ViewMode {
    Grid,
    List,
    Compact,
    Columns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MediaGridStyle {
    Masonry,
    NemoGrid,
}

impl Default for MediaGridStyle {
    fn default() -> Self {
        MediaGridStyle::NemoGrid
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SortBy {
    Name,
    Size,
    Modified,
    Created,
    Accessed,
    Permissions,
    Type,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActivePanel {
    None,
    Preview,
    Mount,
    Settings,
    OpenWith(String),
    Properties(String),
    Compress,
    Commands,
    Plugins,
    Network,
    DevicesView,
    StorageView,
    BulkRename,
    Checksum(String, String, String), // path, md5, sha256
    QuickLook(String),
    Diff(String, String),
    CommandPalette,
}

impl ActivePanel {
    /// Tam tuval (central panel) kaplayan görünümler.
    pub fn is_canvas_view(&self) -> bool {
        matches!(self, Self::DevicesView | Self::StorageView)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum NotifyKind {
    Success,
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum PreviewBehaviorMode {
    AlwaysOpen,
    AutoOnSelect,
    Custom,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PreviewSettings {
    pub mode: PreviewBehaviorMode,
    pub custom_image: bool,
    pub custom_video: bool,
    pub custom_audio: bool,
    pub custom_text: bool,
    pub custom_doc: bool,
    pub custom_dir: bool,
}

impl Default for PreviewSettings {
    fn default() -> Self {
        Self {
            mode: PreviewBehaviorMode::AutoOnSelect,
            custom_image: true,
            custom_video: true,
            custom_audio: true,
            custom_text: true,
            custom_doc: true,
            custom_dir: false,
        }
    }
}

pub fn preview_settings_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("preview_settings.json")
}

pub fn load_preview_settings() -> PreviewSettings {
    let p = preview_settings_path();
    if !p.exists() {
        return PreviewSettings::default();
    }
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_preview_settings_to_disk(cfg: &PreviewSettings) {
    let p = preview_settings_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(p, json);
    }
}

// ── Root Settings ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RootSettings {
    pub always_root: bool,
}

impl Default for RootSettings {
    fn default() -> Self {
        Self { always_root: false }
    }
}

pub fn root_settings_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("root_settings.json")
}

pub fn load_root_settings() -> RootSettings {
    let p = root_settings_path();
    if !p.exists() {
        return RootSettings::default();
    }
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_root_settings_to_disk(cfg: &RootSettings) {
    let p = root_settings_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(p, json);
    }
}

// ── List View Columns Settings ────────────────────────────────────────────────

fn default_col_order() -> Vec<String> {
    vec![
        "type".to_string(),
        "size".to_string(),
        "perm".to_string(),
        "created".to_string(),
        "accessed".to_string(),
        "modified".to_string(),
    ]
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ListViewColumns {
    pub size_w: f32,
    pub perm_w: f32,
    pub modified_w: f32,
    #[serde(default = "default_type_w")]
    pub type_w: f32,
    #[serde(default = "default_created_w")]
    pub created_w: f32,
    #[serde(default = "default_accessed_w")]
    pub accessed_w: f32,
    #[serde(default = "default_show_type")]
    pub show_type: bool,
    #[serde(default = "default_show_size")]
    pub show_size: bool,
    #[serde(default = "default_show_perm")]
    pub show_perm: bool,
    #[serde(default = "default_show_created")]
    pub show_created: bool,
    #[serde(default = "default_show_accessed")]
    pub show_accessed: bool,
    #[serde(default = "default_show_modified")]
    pub show_modified: bool,
    #[serde(default = "default_col_order")]
    pub order: Vec<String>,
    /// Ad sütununun minimum veya sabitlenmiş genişliği (sürükleyerek ayarlanır)
    #[serde(default = "default_name_col_min_w")]
    pub name_col_min_w: f32,
    /// Kullanıcı Ad/sütun ayıracını sürüklediğinde Ad sütun genişliğini sabitler (1:1 sürükleme için)
    #[serde(default)]
    pub name_col_locked: bool,
}

fn default_type_w() -> f32 { 90.0 }
fn default_created_w() -> f32 { 140.0 }
fn default_accessed_w() -> f32 { 140.0 }
fn default_show_type() -> bool { true }
fn default_show_size() -> bool { true }
fn default_show_perm() -> bool { true }
fn default_show_created() -> bool { false }
fn default_show_accessed() -> bool { false }
fn default_show_modified() -> bool { true }
fn default_name_col_min_w() -> f32 { 140.0 }

impl Default for ListViewColumns {
    fn default() -> Self {
        Self {
            size_w: 120.0,
            perm_w: 110.0,
            modified_w: 150.0,
            type_w: 90.0,
            created_w: 140.0,
            accessed_w: 140.0,
            show_type: true,
            show_size: true,
            show_perm: true,
            show_created: false,
            show_accessed: false,
            show_modified: true,
            order: default_col_order(),
            name_col_min_w: 140.0,
            name_col_locked: false,
        }
    }
}

impl ListViewColumns {
    pub fn chooser_default() -> Self {
        Self {
            size_w: 96.0,
            perm_w: 92.0,
            modified_w: 138.0,
            type_w: 84.0,
            created_w: 132.0,
            accessed_w: 132.0,
            show_type: true,
            show_size: true,
            show_perm: true,
            show_created: false,
            show_accessed: false,
            show_modified: true,
            order: default_col_order(),
            name_col_min_w: 220.0,
            name_col_locked: true,
        }
    }

    pub fn ensure_all_columns(&mut self) {
        let all = ["type", "size", "perm", "created", "accessed", "modified"];
        for c in &all {
            if !self.order.iter().any(|o| o == c) {
                self.order.push(c.to_string());
            }
        }
    }

    pub fn move_col_left(&mut self, col: &str) {
        if self.order.is_empty() { self.order = default_col_order(); }
        self.ensure_all_columns();
        if let Some(idx) = self.order.iter().position(|c| c == col) {
            if idx > 0 {
                self.order.swap(idx, idx - 1);
            }
        }
    }

    pub fn move_col_right(&mut self, col: &str) {
        if self.order.is_empty() { self.order = default_col_order(); }
        self.ensure_all_columns();
        if let Some(idx) = self.order.iter().position(|c| c == col) {
            if idx + 1 < self.order.len() {
                self.order.swap(idx, idx + 1);
            }
        }
    }
}

pub fn list_columns_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("list_columns.json")
}

pub fn load_list_columns() -> ListViewColumns {
    let p = list_columns_path();
    if !p.exists() {
        return ListViewColumns::default();
    }
    let mut cols: ListViewColumns = std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    cols.ensure_all_columns();
    cols
}

pub fn save_list_columns_to_disk(cfg: &ListViewColumns) {
    let p = list_columns_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(p, json);
    }
}

pub fn chooser_list_columns_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("chooser_list_columns.json")
}

pub fn chooser_dir_sorts_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("chooser_dir_sorts.json")
}

fn sort_by_to_str(sb: SortBy) -> &'static str {
    match sb {
        SortBy::Name => "name",
        SortBy::Size => "size",
        SortBy::Modified => "modified",
        SortBy::Created => "created",
        SortBy::Accessed => "accessed",
        SortBy::Type => "type",
        SortBy::Permissions => "permissions",
    }
}

fn str_to_sort_by(s: &str) -> SortBy {
    match s.trim().to_lowercase().as_str() {
        "size" => SortBy::Size,
        "modified" => SortBy::Modified,
        "created" => SortBy::Created,
        "accessed" => SortBy::Accessed,
        "type" => SortBy::Type,
        "perm" | "permissions" => SortBy::Permissions,
        _ => SortBy::Name,
    }
}

pub fn load_chooser_dir_sorts() -> std::collections::HashMap<String, (SortBy, bool)> {
    let p = chooser_dir_sorts_path();
    let Ok(raw) = std::fs::read_to_string(&p) else {
        return std::collections::HashMap::new();
    };
    let parsed: std::collections::HashMap<String, (String, bool)> =
        serde_json::from_str(&raw).unwrap_or_default();
    parsed
        .into_iter()
        .map(|(k, (sb, sa))| (k, (str_to_sort_by(&sb), sa)))
        .collect()
}

pub fn save_chooser_dir_sorts_to_disk(map: &std::collections::HashMap<String, (SortBy, bool)>) {
    let p = chooser_dir_sorts_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let ser: std::collections::HashMap<String, (&'static str, bool)> = map
        .iter()
        .map(|(k, (sb, sa))| (k.clone(), (sort_by_to_str(*sb), *sa)))
        .collect();
    if let Ok(json) = serde_json::to_string_pretty(&ser) {
        let _ = std::fs::write(p, json);
    }
}

pub fn load_chooser_list_columns() -> ListViewColumns {
    let p = chooser_list_columns_path();
    if !p.exists() {
        return ListViewColumns::chooser_default();
    }
    let mut cols: ListViewColumns = std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(ListViewColumns::chooser_default);
    cols.ensure_all_columns();
    cols
}

pub fn save_chooser_list_columns_to_disk(cfg: &ListViewColumns) {
    let p = chooser_list_columns_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(p, json);
    }
}

// ── Performance & Memory Optimization Settings ───────────────────────────────

fn default_true() -> bool { true }
fn default_one() -> f32 { 1.0 }
fn default_chooser_view_mode() -> String { "grid".to_string() }
fn default_chooser_view_scale() -> f32 { 0.72 }
fn default_chooser_ui_scale() -> f32 { 0.88 }
fn default_chooser_sidebar_width() -> f32 { 168.0 }
fn default_chooser_media_grid() -> String { "grid".to_string() }

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PerfSettings {
    /// Limit background thumbnail generation in huge folders (e.g. max 500 active textures)
    pub max_cached_textures: usize,
    /// Fast directory loading: skip detailed mime_guess in huge folders (> 3,000 files)
    pub fast_directory_load: bool,
    /// Low memory mode: unload offscreen textures immediately
    pub low_memory_mode: bool,
    /// Animate all GIFs in the grid without an LRU cap (can be disabled to save RAM/VRAM)
    #[serde(default = "default_true")]
    pub animate_grid_gifs: bool,
    /// Kenar çubuğu ve cihaz görünümünde sistem disklerini (/, Linux OS) göster
    #[serde(default = "default_true")]
    pub show_system_disks: bool,
    /// Gizli/ayrılmış tüm disk bölümlerini (/boot, EFI, Swap, MSR vb.) göster
    #[serde(default)]
    pub show_all_disks: bool,
    /// Açıkken imleç pencereden çıktığında animasyonlar durur; kapalıyken sadece başka çalışma alanına geçince durur
    #[serde(default)]
    pub pause_when_unfocused: bool,
    /// Açıkken durum çubuğunda Windows tarzı adaptif/akıcı arama ilerleme çubuğu gösterilir; kapalıyken taranan gerçek dosya oranına göre ilerler
    #[serde(default = "default_true")]
    pub fake_search_progress: bool,
    /// Liste görünümünde sütun başlıkları kaydırma sırasında yukarıda şeffaf biçimde sabit kalır
    #[serde(default = "default_true")]
    pub sticky_list_headers: bool,
    /// Genel arayüz ölçeği (0.75..=1.50)
    #[serde(default = "default_one")]
    pub ui_scale: f32,
    /// Yazı boyutu çarpanı (0.80..=1.40)
    #[serde(default = "default_one")]
    pub font_scale: f32,
    /// İkon & simge boyutu çarpanı (0.80..=1.50)
    #[serde(default = "default_one")]
    pub icon_scale: f32,
    /// Sağ tık bağlam menü boyutu çarpanı (0.75..=1.35)
    #[serde(default = "default_one")]
    pub context_menu_scale: f32,
    /// Windows Explorer tarzı Hızlı Erişim / ağaç yapılı yer imleri görünümü
    #[serde(default)]
    pub windows_style_bookmarks: bool,
    /// Dosya Seçici (File Chooser) penceresinin ana pencere görünüm ve ölçek ayarlarını paylaşıp paylaşmayacağı
    #[serde(default)]
    pub chooser_share_main_settings: bool,
    /// Dosya Seçici bağımsız görünüm modu ("grid", "list", "compact", "columns")
    #[serde(default = "default_chooser_view_mode")]
    pub chooser_view_mode: String,
    /// Dosya Seçici bağımsız öğe ölçeği (varsayılan 0.72 — kompakt dosya öğeleri)
    #[serde(default = "default_chooser_view_scale")]
    pub chooser_view_scale: f32,
    /// Dosya Seçici bağımsız arayüz yakınlaştırma ölçeği (varsayılan 0.88)
    #[serde(default = "default_chooser_ui_scale")]
    pub chooser_ui_scale: f32,
    /// Dosya Seçici kenar çubuğu varsayılan genişliği (px)
    #[serde(default = "default_chooser_sidebar_width")]
    pub chooser_sidebar_width: f32,
    /// Dosya Seçici yer imlerinde temel XDG klasörlerini (Desktop, Downloads, Pictures, Videos...) göster
    #[serde(default = "default_true")]
    pub chooser_show_standard_places: bool,
    /// Dosya Seçici için bağımsız tema ID'si (boş ise ana uygulamanın aktif teması paylaşılır)
    #[serde(default)]
    pub chooser_theme_id: String,
    /// Deneysel: Dosya Seçici'de önizleme açıldığında pencere genişliğini dışa doğru büyüt, kapanınca eski boyutuna döndür
    #[serde(default = "default_true")]
    pub chooser_expand_window_on_preview: bool,
    /// Dosya Seçici açıldığında sağdaki Önizleme panelini otomatik açık başlat
    #[serde(default = "default_true")]
    pub chooser_auto_preview: bool,
    /// Dosya Seçici liste görünümünde sütun başlıklarını yukarıda şeffaf sabitle
    #[serde(default = "default_true")]
    pub chooser_sticky_list_headers: bool,
    /// Dosya Seçici bağımsız medya ızgara stili ("grid" | "masonry")
    #[serde(default = "default_chooser_media_grid")]
    pub chooser_media_grid_style: String,
    /// Dosya Seçici için gizli dosyaları göster durumu (ana pencereden bağımsız)
    #[serde(default)]
    pub chooser_show_hidden: bool,
    /// Keskin yazı modu (devre dışı)
    #[serde(default)]
    pub crisp_fonts: bool,
}

impl Default for PerfSettings {
    fn default() -> Self {
        Self {
            max_cached_textures: 300,
            fast_directory_load: true,
            low_memory_mode: false,
            animate_grid_gifs: true,
            show_system_disks: true,
            show_all_disks: false,
            pause_when_unfocused: false,
            fake_search_progress: true,
            sticky_list_headers: true,
            ui_scale: 1.0,
            font_scale: 1.0,
            icon_scale: 1.0,
            context_menu_scale: 1.0,
            windows_style_bookmarks: false,
            chooser_share_main_settings: false,
            chooser_view_mode: default_chooser_view_mode(),
            chooser_view_scale: default_chooser_view_scale(),
            chooser_ui_scale: default_chooser_ui_scale(),
            chooser_sidebar_width: default_chooser_sidebar_width(),
            chooser_show_standard_places: true,
            chooser_theme_id: String::new(),
            chooser_expand_window_on_preview: true,
            chooser_auto_preview: true,
            chooser_sticky_list_headers: true,
            chooser_media_grid_style: default_chooser_media_grid(),
            chooser_show_hidden: false,
            crisp_fonts: false,
        }
    }
}

impl PerfSettings {
    pub fn parse_view_mode_str(s: &str) -> ViewMode {
        match s.trim().to_lowercase().as_str() {
            "list" => ViewMode::List,
            "compact" => ViewMode::Compact,
            "columns" => ViewMode::Columns,
            _ => ViewMode::Grid,
        }
    }

    pub fn view_mode_to_str(mode: &ViewMode) -> &'static str {
        match mode {
            ViewMode::List => "list",
            ViewMode::Grid => "grid",
            ViewMode::Compact => "compact",
            ViewMode::Columns => "columns",
        }
    }

    pub fn parse_media_grid_style_str(s: &str) -> MediaGridStyle {
        match s.trim().to_lowercase().as_str() {
            "masonry" => MediaGridStyle::Masonry,
            _ => MediaGridStyle::NemoGrid,
        }
    }

    pub fn media_grid_style_to_str(style: MediaGridStyle) -> &'static str {
        match style {
            MediaGridStyle::Masonry => "masonry",
            MediaGridStyle::NemoGrid => "grid",
        }
    }

    pub fn effective_ui_scale(&self, is_chooser: bool) -> f32 {
        let raw = if is_chooser {
            self.chooser_ui_scale
        } else {
            self.ui_scale
        };
        raw.clamp(0.70, 1.50)
    }

    pub fn effective_sidebar_width(&self, is_chooser: bool, theme_w: f32) -> f32 {
        if is_chooser {
            self.chooser_sidebar_width.clamp(120.0, 280.0)
        } else {
            theme_w
        }
    }

    pub fn reset_chooser_compact_defaults(&mut self) {
        self.chooser_share_main_settings = false;
        self.chooser_view_mode = default_chooser_view_mode();
        self.chooser_view_scale = default_chooser_view_scale();
        self.chooser_ui_scale = default_chooser_ui_scale();
        self.chooser_sidebar_width = default_chooser_sidebar_width();
        self.chooser_show_standard_places = true;
        self.chooser_expand_window_on_preview = true;
        self.chooser_auto_preview = true;
        self.chooser_sticky_list_headers = true;
    }

    pub fn chooser_initial_os_size(&self) -> (f32, f32) {
        (860.0, 540.0)
    }

    pub fn apply_scales_to_theme(&self, base: &crate::theme::types::AexTheme) -> crate::theme::types::AexTheme {
        let mut out = base.clone();
        let fs = self.font_scale.clamp(0.80, 1.40);
        let is = self.icon_scale.clamp(0.80, 1.50);
        let cs = self.context_menu_scale.clamp(0.75, 1.35);

        if (fs - 1.0).abs() > 0.005 {
            out.typography.size_xs   = (out.typography.size_xs * fs).clamp(8.5, 18.0);
            out.typography.size_sm   = (out.typography.size_sm * fs).clamp(9.5, 20.0);
            out.typography.size_base = (out.typography.size_base * fs).clamp(10.5, 22.0);
            out.typography.size_lg   = (out.typography.size_lg * fs).clamp(12.0, 26.0);
            out.typography.size_xl   = (out.typography.size_xl * fs).clamp(14.0, 32.0);
            out.typography.size_2xl  = (out.typography.size_2xl * fs).clamp(16.0, 38.0);
        }
        if self.crisp_fonts {
            out.typography.size_xs   = out.typography.size_xs.round();
            out.typography.size_sm   = out.typography.size_sm.round();
            out.typography.size_base = out.typography.size_base.round();
            out.typography.size_lg   = out.typography.size_lg.round();
            out.typography.size_xl   = out.typography.size_xl.round();
            out.typography.size_2xl  = out.typography.size_2xl.round();
        }
        if (is - 1.0).abs() > 0.005 {
            out.icons.size_sm = (out.icons.size_sm * is).clamp(10.0, 24.0);
            out.icons.size_md = (out.icons.size_md * is).clamp(12.0, 28.0);
            out.icons.size_lg = (out.icons.size_lg * is).clamp(14.0, 36.0);
        }
        if (cs - 1.0).abs() > 0.005 {
            out.context_menu.item_height = (out.context_menu.item_height * cs).clamp(19.0, 42.0);
        }
        out
    }
}

pub fn perf_settings_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("perf_settings.json")
}

pub fn load_perf_settings() -> PerfSettings {
    let p = perf_settings_path();
    if !p.exists() {
        return PerfSettings::default();
    }
    let mut cfg: PerfSettings = std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    cfg.crisp_fonts = false;
    cfg
}

pub fn save_perf_settings_to_disk(cfg: &PerfSettings) {
    let p = perf_settings_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(p, json);
    }
}

pub fn studio_preview_perf_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join(".studio_preview_perf.json")
}

pub fn load_studio_preview_perf() -> Option<PerfSettings> {
    let p = studio_preview_perf_path();
    let mut cfg: PerfSettings = std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())?;
    cfg.crisp_fonts = false;
    Some(cfg)
}

pub fn save_studio_preview_perf(cfg: &PerfSettings) {
    let p = studio_preview_perf_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(p, json);
    }
}

pub fn clear_studio_preview_perf() {
    let _ = std::fs::remove_file(studio_preview_perf_path());
}

// ── Session Persistence (Tabs & Split View State like Firefox) ────────────────

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SessionState {
    pub left_tabs: Vec<String>,
    pub left_active_idx: usize,
    pub dual_pane: bool,
    #[serde(default)]
    pub right_tabs: Option<Vec<String>>,
    #[serde(default)]
    pub right_active_idx: Option<usize>,
    #[serde(default)]
    pub view_mode: Option<ViewMode>,
    #[serde(default)]
    pub view_scale: Option<f32>,
    #[serde(default)]
    pub media_grid_style: Option<MediaGridStyle>,
    #[serde(default)]
    pub dual_pane_ratio: Option<f32>,
    #[serde(default)]
    pub show_hidden: Option<bool>,
}

/// Çift panel genişliklerini ortak hesapla (üst sekme ayracı ile gövde ayırıcısı birebir senkron kalır).
pub fn compute_dual_pane_widths(avail_w: f32, splitter_w: f32, ratio: f32) -> (f32, f32) {
    let usable = (avail_w - splitter_w).max(160.0);
    let min_pane = (usable * 0.20).max(120.0).min(usable * 0.45);
    let left_w = (usable * ratio.clamp(0.20, 0.80))
        .round()
        .clamp(min_pane, usable - min_pane);
    let right_w = (usable - left_w).max(min_pane);
    (left_w, right_w)
}

impl SessionState {
    pub fn total_tab_count(&self) -> usize {
        let left = self.left_tabs.len();
        let right = self.right_tabs.as_ref().map(|v| v.len()).unwrap_or(0);
        left + right
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum SessionRestorePriority {
    #[default]
    LastClosed,
    MostTabs,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct SmartMemoryConfig {
    pub enabled: bool, // Varsayılan kapalı (false)
    #[serde(default)]
    pub restore_priority: SessionRestorePriority,
    #[serde(default)]
    pub history: Vec<SessionState>, // Maksimum 5 pencere
}

pub fn smart_memory_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("smart_memory.json")
}

pub fn load_smart_memory_config() -> SmartMemoryConfig {
    let p = smart_memory_path();
    if !p.exists() { return SmartMemoryConfig::default(); }
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_smart_memory_config(cfg: &SmartMemoryConfig) {
    let p = smart_memory_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(p, json);
    }
}

pub fn get_prioritized_history(smart_cfg: &SmartMemoryConfig) -> Vec<SessionState> {
    let mut hist = smart_cfg.history.clone();
    if hist.is_empty() {
        if let Some(sess) = load_session_state() {
            hist.push(sess);
        }
    } else if let Some(last) = load_session_state() {
        if !hist.contains(&last) {
            hist.push(last);
        }
    }
    if smart_cfg.restore_priority == SessionRestorePriority::MostTabs {
        hist.sort_by(|a, b| b.total_tab_count().cmp(&a.total_tab_count()));
    }
    hist
}

pub fn record_window_closed(state: &AppState) {
    // Dosya Seçici penceresi ana dosya yöneticisinin sekme/oturum geçmişini asla etkilemez
    if state.file_chooser.is_some() {
        return;
    }
    let snap = state.to_session_snapshot();
    // 1. En son kapatılan pencereyi session.json'a kaydet
    save_session_state_to_disk(&snap);

    // 2. Akıllı Hatırlama geçmişini güncelle (maksimum 5 pencere)
    let mut smart = load_smart_memory_config();
    smart.history.retain(|item| item != &snap);
    smart.history.insert(0, snap);
    if smart.history.len() > 5 {
        smart.history.truncate(5);
    }
    save_smart_memory_config(&smart);
}

pub fn session_state_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("session.json")
}

pub fn load_session_state() -> Option<SessionState> {
    let p = session_state_path();
    if !p.exists() { return None; }
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

pub fn save_session_state_to_disk(cfg: &SessionState) {
    let p = session_state_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(p, json);
    }
}

#[derive(Debug, Clone)]
pub struct RootAuthRequest {
    pub title: String,
    pub cmd: String,
    pub args: Vec<String>,
    pub reload: bool,
    pub auth_type: Option<String>,
    pub step: u8,
}

impl RootAuthRequest {
    pub fn new(title: impl Into<String>, cmd: impl Into<String>, args: Vec<String>, reload: bool, auth_type: Option<String>) -> Self {
        Self {
            title: title.into(),
            cmd: cmd.into(),
            args,
            reload,
            auth_type,
            step: 1,
        }
    }
}

// ─── ContextMenuState ─────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub x: f32,
    pub y: f32,
    pub target: Option<FileEntry>,
}

// ─── NavigationState ─────────────────────────────────────────────────────────

pub const VIRTUAL_DEVICES_PATH: &str = "aex://devices";
pub const VIRTUAL_STORAGE_PATH: &str = "aex://storage";

pub fn is_virtual_location(path: &str) -> bool {
    matches!(
        path.trim_end_matches('/'),
        VIRTUAL_DEVICES_PATH | VIRTUAL_STORAGE_PATH
    )
}

pub fn virtual_location_label(path: &str) -> Option<&'static str> {
    match path.trim_end_matches('/') {
        VIRTUAL_DEVICES_PATH => Some("Aygıtlar"),
        VIRTUAL_STORAGE_PATH => Some("Depolama & Temizlik"),
        _ => None,
    }
}

#[derive(Clone)]
pub struct SearchNavSnapshot {
    pub query: String,
    pub recursive: bool,
    pub case_sensitive: bool,
    pub search_in_path: bool,
    pub include_hidden: bool,
    pub include_trash: bool,
    pub type_filter: crate::backend::fs_ops::SearchTypeFilter,
    pub entries: std::sync::Arc<Vec<FileEntry>>,
    pub matched_count: usize,
    pub scanned_count: usize,
    pub estimated_total: usize,
}

#[derive(Clone, Default)]
pub struct NavigationState {
    pub current_path: String,
    pub history: VecDeque<String>,
    pub history_idx: usize,
    pub search_snapshots: VecDeque<Option<SearchNavSnapshot>>,
}

impl NavigationState {
    pub fn new() -> Self {
        let home = dirs::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "/".to_string());

        let mut history = VecDeque::new();
        history.push_back(home.clone());
        let mut search_snapshots = VecDeque::new();
        search_snapshots.push_back(None);

        Self {
            current_path: home,
            history,
            history_idx: 0,
            search_snapshots,
        }
    }

    pub fn with_path(path: String) -> Self {
        let mut history = VecDeque::new();
        history.push_back(path.clone());
        let mut search_snapshots = VecDeque::new();
        search_snapshots.push_back(None);
        Self {
            current_path: path,
            history,
            history_idx: 0,
            search_snapshots,
        }
    }

    pub fn sync_search_slots(&mut self) {
        while self.search_snapshots.len() < self.history.len() {
            self.search_snapshots.push_back(None);
        }
        while self.search_snapshots.len() > self.history.len() {
            self.search_snapshots.pop_back();
        }
    }

    pub fn set_search_at_current(&mut self, snap: Option<SearchNavSnapshot>) {
        self.sync_search_slots();
        if let Some(slot) = self.search_snapshots.get_mut(self.history_idx) {
            *slot = snap;
        }
    }

    pub fn search_at_current(&self) -> Option<&SearchNavSnapshot> {
        self.search_snapshots.get(self.history_idx).and_then(|s| s.as_ref())
    }

    pub fn can_go_back(&self) -> bool {
        self.history_idx > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.history_idx + 1 < self.history.len()
    }

    pub fn can_go_up(&self) -> bool {
        !is_virtual_location(&self.current_path) && self.current_path != "/"
    }

    /// Breadcrumb tıklandığında veya üst dizine geçildiğinde geçmişi akıllı yönet
    pub fn navigate_breadcrumb(&mut self, path: String) {
        let trimmed_target = path.trim_end_matches('/').to_string();
        let trimmed_current = self.current_path.trim_end_matches('/').to_string();

        if trimmed_target == trimmed_current {
            return;
        }

        // 1. Önceki geçmişte bu yol var mı kontrol et (en son eşleşeni bul)
        if let Some(pos) = self.history.iter().take(self.history_idx).rposition(|p| p.trim_end_matches('/') == trimmed_target) {
            self.history_idx = pos;
            self.current_path = self.history[pos].clone();
            return;
        }

        // 2. İleri geçmişte bu yol var mı kontrol et
        if self.history_idx + 1 < self.history.len() {
            if let Some(offset) = self.history.iter().skip(self.history_idx + 1).position(|p| p.trim_end_matches('/') == trimmed_target) {
                self.history_idx += 1 + offset;
                self.current_path = self.history[self.history_idx].clone();
                return;
            }
        }

        // 3. Hedef yol mevcut konumun bir üst/ebeveyn klasörü ise:
        // Kullanıcı yukarı veya geri gidiyor demektir!
        // İleri geçmişi yok etmek yerine hedefi araya ekleyip history_idx'i oraya çekelim,
        // böylece sağ ok (ileri) aktif kalır ve az önce çıkılan klasöre ileri ok ile dönülebilir!
        let is_parent = if is_virtual_location(&self.current_path) || self.current_path.starts_with("adb://") {
            false
        } else if trimmed_target.is_empty() {
            true
        } else {
            trimmed_current.starts_with(&trimmed_target)
                && trimmed_current.get(trimmed_target.len()..).map_or(false, |s| s.starts_with('/'))
        };

        if is_parent {
            self.sync_search_slots();
            self.history.insert(self.history_idx, path.clone());
            self.search_snapshots.insert(self.history_idx, None);
            self.current_path = path;
            if self.history.len() > 100 {
                self.history.pop_front();
                self.search_snapshots.pop_front();
                self.history_idx = self.history_idx.saturating_sub(1);
            }
            return;
        }

        // 4. Tamamen bağımsız bir yeni dizine tıklandıysa standart push yap
        self.push(path);
    }

    /// Yeni path'e git — history'ye ekle, ileri geçmişi sil
    pub fn push(&mut self, path: String) {
        self.sync_search_slots();
        // İleri geçmişi sil
        while self.history.len() > self.history_idx + 1 {
            self.history.pop_back();
            self.search_snapshots.pop_back();
        }
        self.history.push_back(path.clone());
        self.search_snapshots.push_back(None);
        self.history_idx = self.history.len() - 1;
        self.current_path = path;

        // History çok büyümesin
        if self.history.len() > 100 {
            self.history.pop_front();
            self.search_snapshots.pop_front();
            self.history_idx = self.history_idx.saturating_sub(1);
        }
    }

    pub fn go_back(&mut self) -> Option<String> {
        if self.can_go_back() {
            self.history_idx -= 1;
            let path = self.history[self.history_idx].clone();
            self.current_path = path.clone();
            Some(path)
        } else {
            None
        }
    }

    pub fn go_forward(&mut self) -> Option<String> {
        if self.can_go_forward() {
            self.history_idx += 1;
            let path = self.history[self.history_idx].clone();
            self.current_path = path.clone();
            Some(path)
        } else {
            None
        }
    }

    pub fn go_up(&mut self) -> Option<String> {
        if is_virtual_location(&self.current_path) {
            return None;
        }
        let trimmed = self.current_path.trim_end_matches('/');
        if trimmed.is_empty() || trimmed == "/" {
            return None;
        }
        let parent = std::path::Path::new(trimmed)
            .parent()
            .map(|p| {
                let s = p.to_string_lossy().to_string();
                if s.is_empty() { "/".to_string() } else { s }
            });

        if let Some(ref p) = parent {
            self.navigate_breadcrumb(p.clone());
        }
        parent
    }
}

// ─── DirectoryState ──────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct DirectoryState {
    pub entries: std::sync::Arc<Vec<FileEntry>>,
    pub is_loading: bool,
    pub load_error: Option<String>,
    pub show_hidden: bool,
    pub sort_by: SortBy,
    pub sort_asc: bool,
    pub type_filter: crate::backend::fs_ops::SearchTypeFilter,
    pub search_cache: std::sync::Arc<Vec<FileEntry>>,
    pub last_query: String,
    pub last_type_filter: crate::backend::fs_ops::SearchTypeFilter,
    pub last_entries_ptr: usize,
    pub pinned_slots: Vec<(String, usize)>,
}

impl DirectoryState {
    fn new() -> Self {
        Self {
            entries: std::sync::Arc::new(Vec::new()),
            is_loading: false,
            load_error: None,
            show_hidden: false,
            sort_by: SortBy::Name,
            sort_asc: true,
            type_filter: crate::backend::fs_ops::SearchTypeFilter::All,
            search_cache: std::sync::Arc::new(Vec::new()),
            last_query: String::new(),
            last_type_filter: crate::backend::fs_ops::SearchTypeFilter::All,
            last_entries_ptr: 0,
            pinned_slots: Vec::new(),
        }
    }

    /// Yeni oluşturulan klasör/dosyayı sıralama bozulmadan tam imlecin olduğu yuvaya sabitler.
    pub fn insert_pinned_entry(&mut self, entry: FileEntry, insert_idx: usize) {
        let path = entry.path.clone();
        let mut entries = (*self.entries).clone();
        entries.retain(|e| e.path != path);
        self.pinned_slots.retain(|(p, _)| p != &path);
        let idx = insert_idx.min(entries.len());
        for (_, slot_idx) in &mut self.pinned_slots {
            if *slot_idx >= idx {
                *slot_idx += 1;
            }
        }
        entries.insert(idx, entry);
        self.pinned_slots.push((path, idx));
        self.entries = std::sync::Arc::new(entries);
        self.last_query.clear();
        self.last_entries_ptr = 0;
    }

    pub fn rename_pinned_entry(&mut self, old_path: &str, new_path: &str) {
        for (p, _) in &mut self.pinned_slots {
            if p == old_path {
                *p = new_path.to_string();
            }
        }
    }

    pub fn clear_pinned_slots(&mut self) {
        self.pinned_slots.clear();
    }

    /// Zero-allocation cached visible entries (filtre + arama birleşik)
    pub fn visible_entries(&mut self, query: &str) -> std::sync::Arc<Vec<FileEntry>> {
        let filter = self.type_filter;
        let ptr = std::sync::Arc::as_ptr(&self.entries) as usize;
        if query.is_empty() && filter == crate::backend::fs_ops::SearchTypeFilter::All {
            self.last_entries_ptr = ptr;
            return self.entries.clone();
        }
        if self.last_query != query || self.last_type_filter != filter || self.last_entries_ptr != ptr {
            let q_lower = query.to_lowercase();
            let mut filtered: Vec<FileEntry> = self.entries.iter()
                .filter(|e| {
                    let vis = self.show_hidden || !e.hidden;
                    let ext_l = e.extension.to_lowercase();
                    let type_ok = filter.matches(e.is_dir, &ext_l);
                    let query_ok = q_lower.is_empty() || e.name.to_lowercase().contains(&q_lower);
                    vis && type_ok && query_ok
                })
                .cloned()
                .collect();
            if !q_lower.is_empty() {
                filtered.sort_by(|a, b| {
                    let a_l = a.name.to_lowercase();
                    let b_l = b.name.to_lowercase();
                    let a_rank = if a_l == q_lower { 0 } else if a_l.starts_with(&q_lower) { 1 } else { 2 };
                    let b_rank = if b_l == q_lower { 0 } else if b_l.starts_with(&q_lower) { 1 } else { 2 };
                    a_rank
                        .cmp(&b_rank)
                        .then_with(|| b.is_dir.cmp(&a.is_dir))
                        .then_with(|| a_l.cmp(&b_l))
                });
            }
            self.search_cache = std::sync::Arc::new(filtered);
            self.last_query = query.to_string();
            self.last_type_filter = filter;
            self.last_entries_ptr = ptr;
        }
        self.search_cache.clone()
    }

    /// Show_hidden filtreleyip query'ye göre ara
    pub fn filtered<'a>(&'a self, query: &'a str) -> impl Iterator<Item = &'a FileEntry> {
        self.entries.iter()
            .filter(move |e| self.show_hidden || !e.hidden)
            .filter(move |e| {
                query.is_empty()
                    || e.name.to_lowercase().contains(&query.to_lowercase())
            })
    }

    pub fn sort_slice(entries: &mut [FileEntry], sort_by: SortBy, sort_asc: bool) {
        match sort_by {
            SortBy::Name => {
                entries.sort_unstable_by(|a, b| {
                    match (a.is_dir, b.is_dir) {
                        (true, false) => std::cmp::Ordering::Less,
                        (false, true) => std::cmp::Ordering::Greater,
                        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    }
                });
            }
            SortBy::Size => {
                entries.sort_unstable_by(|a, b| {
                    match (a.is_dir, b.is_dir) {
                        (true, false) => std::cmp::Ordering::Less,
                        (false, true) => std::cmp::Ordering::Greater,
                        _ => a.size.cmp(&b.size),
                    }
                });
            }
            SortBy::Modified => {
                entries.sort_unstable_by(|a, b| a.modified.cmp(&b.modified));
            }
            SortBy::Created => {
                entries.sort_unstable_by(|a, b| a.created.cmp(&b.created));
            }
            SortBy::Accessed => {
                entries.sort_unstable_by(|a, b| a.accessed.cmp(&b.accessed));
            }
            SortBy::Permissions => {
                entries.sort_unstable_by(|a, b| a.permissions.cmp(&b.permissions));
            }
            SortBy::Type => {
                entries.sort_unstable_by(|a, b| {
                    match (a.is_dir, b.is_dir) {
                        (true, false) => std::cmp::Ordering::Less,
                        (false, true) => std::cmp::Ordering::Greater,
                        _ => a.extension.to_lowercase().cmp(&b.extension.to_lowercase()),
                    }
                });
            }
        }
        if !sort_asc {
            entries.reverse();
        }
    }

    /// Entries'i sort_by + sort_asc'e göre sırala
    pub fn sort(&mut self) {
        let mut entries = (*self.entries).clone();
        Self::sort_slice(&mut entries, self.sort_by, self.sort_asc);
        self.entries = std::sync::Arc::new(entries);
        self.last_query.clear();
    }

    pub fn load_listing(&mut self, listing: DirectoryListing) {
        let mut entries = listing.entries;
        if self.pinned_slots.is_empty() {
            Self::sort_slice(&mut entries, self.sort_by, self.sort_asc);
        } else {
            let mut extracted: Vec<(usize, FileEntry)> = Vec::new();
            let mut surviving_pins: Vec<(String, usize)> = Vec::new();
            let mut rest: Vec<FileEntry> = Vec::with_capacity(entries.len());
            for item in entries {
                if let Some((_, target_idx)) = self.pinned_slots.iter().find(|(p, _)| *p == item.path) {
                    let t = *target_idx;
                    surviving_pins.push((item.path.clone(), t));
                    extracted.push((t, item));
                } else {
                    rest.push(item);
                }
            }
            Self::sort_slice(&mut rest, self.sort_by, self.sort_asc);
            extracted.sort_by_key(|(idx, _)| *idx);
            for (target_idx, item) in extracted {
                let pos = target_idx.min(rest.len());
                rest.insert(pos, item);
            }
            self.pinned_slots = surviving_pins;
            entries = rest;
        }
        self.entries = std::sync::Arc::new(entries);
        self.is_loading = false;
        self.load_error = None;
        self.last_query.clear();
        self.last_entries_ptr = 0;
    }
}

// ─── SidebarState ────────────────────────────────────────────────────────────

pub struct SidebarState {
    pub bookmarks: Vec<Bookmark>,
    pub drives: Vec<DriveInfo>,
    pub block_devices: Vec<BlockDevice>,
    pub adb_devices: Vec<crate::backend::adb::AdbDevice>,
    pub drag_over_bookmark: Option<String>,
    pub devices_expanded: bool,
    pub this_pc_expanded: bool,
    pub quick_access_expanded: bool,
    pub windows_tools_expanded: bool,
    pub modern_bookmarks_expanded: bool,
    pub modern_computer_expanded: bool,
    pub modern_devices_expanded: bool,
    pub modern_recent_expanded: bool,
    pub modern_network_expanded: bool,
    pub modern_quick_expanded: bool,
    pub modern_tags_expanded: bool,
    pub expanded_tree_dirs: HashSet<String>,
    pub tree_children_cache: std::collections::HashMap<String, Vec<crate::backend::fs_ops::FileEntry>>,
    pub tree_has_children_cache: std::collections::HashMap<String, bool>,
    pub recent_dirs: Vec<String>,
}

impl SidebarState {
    fn new() -> Self {
        Self {
            bookmarks: crate::backend::fs_ops::get_bookmarks(),
            drives: Vec::new(),
            block_devices: Vec::new(),
            adb_devices: Vec::new(),
            drag_over_bookmark: None,
            devices_expanded: false,
            this_pc_expanded: false,
            quick_access_expanded: true,
            windows_tools_expanded: true,
            modern_bookmarks_expanded: true,
            modern_computer_expanded: true,
            modern_devices_expanded: true,
            modern_recent_expanded: true,
            modern_network_expanded: true,
            modern_quick_expanded: true,
            modern_tags_expanded: true,
            expanded_tree_dirs: HashSet::new(),
            tree_children_cache: std::collections::HashMap::new(),
            tree_has_children_cache: std::collections::HashMap::new(),
            recent_dirs: Vec::new(),
        }
    }

    pub fn tree_scope_key(scope: &str, path: &str) -> String {
        format!("{scope}::{path}")
    }

    pub fn is_tree_expanded(&self, scope: &str, path: &str, allow_legacy: bool) -> bool {
        let scoped = Self::tree_scope_key(scope, path);
        self.expanded_tree_dirs.contains(&scoped)
            || (allow_legacy && self.expanded_tree_dirs.contains(path))
    }

    pub fn toggle_tree_dir(&mut self, scope: &str, path: &str, allow_legacy: bool) {
        let scoped = Self::tree_scope_key(scope, path);
        let was_expanded = self.expanded_tree_dirs.contains(&scoped)
            || (allow_legacy && self.expanded_tree_dirs.contains(path));
        if was_expanded {
            self.expanded_tree_dirs.remove(&scoped);
            if allow_legacy {
                self.expanded_tree_dirs.remove(path);
            }
        } else {
            self.expanded_tree_dirs.insert(scoped);
        }
    }

    pub fn push_recent_dir(&mut self, path: &str) {
        let trimmed = path.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("__arch_")
            || trimmed.starts_with("aex://")
            || trimmed.starts_with("devices://")
            || trimmed.starts_with("trash://")
            || trimmed.starts_with("network://")
        {
            return;
        }
        self.recent_dirs.retain(|p| p != trimmed);
        self.recent_dirs.insert(0, trimmed.to_string());
        self.recent_dirs.truncate(8);
    }
}

// ─── PanelState ──────────────────────────────────────────────────────────────

pub struct PanelState {
    pub active: ActivePanel,
    pub preview_open: bool,
    pub context_menu: Option<ContextMenuState>,
}

impl PanelState {
    fn new() -> Self {
        Self {
            active: ActivePanel::Preview,
            preview_open: true,
            context_menu: None,
        }
    }

    pub fn is_preview_open(&self) -> bool {
        self.preview_open || self.active == ActivePanel::Preview
    }

    pub fn close(&mut self) {
        if self.active == ActivePanel::Preview {
            self.preview_open = false;
            self.active = ActivePanel::None;
        } else {
            self.active = if self.preview_open {
                ActivePanel::Preview
            } else {
                ActivePanel::None
            };
        }
    }

    /// Yalnızca modal/tam-tuval görünümlerini kapatır; kenarda sabitlenen Preview'i açık bırakır.
    pub fn close_modal_or_canvas(&mut self) {
        if self.active != ActivePanel::Preview {
            self.active = if self.preview_open {
                ActivePanel::Preview
            } else {
                ActivePanel::None
            };
        }
    }

    pub fn close_preview(&mut self) {
        self.preview_open = false;
        if self.active == ActivePanel::Preview {
            self.active = ActivePanel::None;
        }
    }

    pub fn close_context_menu(&mut self) {
        self.context_menu = None;
    }

    pub fn open_settings(&mut self) {
        self.active = ActivePanel::Settings;
    }

    pub fn open_preview(&mut self) {
        self.preview_open = true;
        if self.active == ActivePanel::None {
            self.active = ActivePanel::Preview;
        }
    }

    pub fn open_mount(&mut self) {
        self.active = ActivePanel::Mount;
    }

    pub fn open_open_with(&mut self, path: String) {
        self.active = ActivePanel::OpenWith(path);
    }

    pub fn open_bulk_rename(&mut self) {
        self.active = ActivePanel::BulkRename;
    }

    pub fn open_commands(&mut self) {
        self.active = ActivePanel::Commands;
    }

    pub fn open_plugins(&mut self) {
        self.active = ActivePanel::Plugins;
    }

    pub fn open_network(&mut self) {
        self.active = ActivePanel::Network;
    }

    pub fn open_devices_view(&mut self) {
        self.active = ActivePanel::DevicesView;
    }

    pub fn open_storage_view(&mut self) {
        self.active = ActivePanel::StorageView;
    }

    pub fn open_compress(&mut self) {
        self.active = ActivePanel::Compress;
    }

    pub fn open_checksum(&mut self, path: String, md5: String, sha256: String) {
        self.active = ActivePanel::Checksum(path, md5, sha256);
    }

    pub fn open_properties(&mut self, path: String) {
        self.active = ActivePanel::Properties(path);
    }

    pub fn open_quick_look(&mut self, path: String) {
        self.active = ActivePanel::QuickLook(path);
    }

    pub fn open_diff(&mut self, left: String, right: String) {
        self.active = ActivePanel::Diff(left, right);
    }

    pub fn open_command_palette(&mut self) {
        self.active = ActivePanel::CommandPalette;
    }

    pub fn toggle_preview(&mut self) {
        if self.is_preview_open() {
            self.close_preview();
        } else {
            self.open_preview();
        }
    }
}

// ─── SelectionState ──────────────────────────────────────────────────────────

#[derive(Clone, Default)]
pub struct SelectionState {
    pub selected: HashSet<String>,
    pub ranges: Vec<(usize, usize)>,
    pub last_clicked: Option<String>,
    pub anchor: Option<String>,
    /// Önceki Ctrl+Click seçiminin tabanı (sonraki Shift+Click aralığında ilk Ctrl seçimleri korunur)
    pub ctrl_preserved: Option<HashSet<String>>,
}

impl SelectionState {
    fn new() -> Self {
        Self {
            selected: HashSet::new(),
            ranges: Vec::new(),
            last_clicked: None,
            anchor: None,
            ctrl_preserved: None,
        }
    }

    pub fn is_selected(&self, path: &str) -> bool {
        self.selected.contains(path)
    }

    pub fn is_selected_at(&self, path: &str, idx: usize) -> bool {
        if self.selected.contains(path) {
            return true;
        }
        for &(lo, hi) in &self.ranges {
            if idx >= lo && idx <= hi {
                return true;
            }
        }
        false
    }

    pub fn toggle(&mut self, path: String) {
        if self.selected.contains(&path) {
            self.selected.remove(&path);
        } else {
            self.selected.insert(path.clone());
        }
        self.last_clicked = Some(path.clone());
        self.anchor = Some(path);
        self.ctrl_preserved = Some(self.selected.clone());
    }

    pub fn select_only(&mut self, path: String) {
        self.selected.clear();
        self.ranges.clear();
        self.ctrl_preserved = None;
        self.selected.insert(path.clone());
        self.last_clicked = Some(path.clone());
        self.anchor = Some(path);
    }

    pub fn select_many(&mut self, paths: &[String]) {
        self.selected.clear();
        self.ranges.clear();
        self.ctrl_preserved = None;
        for p in paths {
            self.selected.insert(p.clone());
        }
        self.last_clicked = paths.last().cloned();
        self.anchor = paths.first().cloned();
    }

    pub fn select_all(&mut self, entries: &[FileEntry]) {
        self.selected.clear();
        self.ranges.clear();
        self.ctrl_preserved = None;
        for e in entries {
            self.selected.insert(e.path.clone());
        }
        if !entries.is_empty() {
            self.ranges = vec![(0, entries.len() - 1)];
        }
    }

    /// Shift+click aralık seçimi (önceki Ctrl+Click seçimleri `ctrl_preserved` ile korunur)
    pub fn select_range(&mut self, entries: &[FileEntry], from: &str, to: &str, keep_existing: bool) {
        let idx_from = entries.iter().position(|e| e.path == from);
        let idx_to   = entries.iter().position(|e| e.path == to);

        if let (Some(a), Some(b)) = (idx_from, idx_to) {
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            if !keep_existing {
                if let Some(ref base) = self.ctrl_preserved {
                    self.selected = base.clone();
                } else {
                    self.selected.clear();
                }
                self.ranges.clear();
            }
            self.ranges.push((lo, hi));
            for e in &entries[lo..=hi] {
                self.selected.insert(e.path.clone());
            }
            if keep_existing && self.ctrl_preserved.is_some() {
                self.ctrl_preserved = Some(self.selected.clone());
            }
        } else if let Some(b) = idx_to {
            // Anchor görünür listede bulunamazsa sadece hedefi seç/ekle
            if !keep_existing {
                if let Some(ref base) = self.ctrl_preserved {
                    self.selected = base.clone();
                } else {
                    self.selected.clear();
                }
                self.ranges.clear();
            }
            self.selected.insert(entries[b].path.clone());
            if keep_existing && self.ctrl_preserved.is_some() {
                self.ctrl_preserved = Some(self.selected.clone());
            }
        }
        self.last_clicked = Some(to.to_string());
    }

    pub fn deselect(&mut self, path: &str) {
        self.selected.remove(path);
        if let Some(ref mut base) = self.ctrl_preserved {
            base.remove(path);
        }
        if self.last_clicked.as_deref() == Some(path) {
            self.last_clicked = None;
        }
        if self.anchor.as_deref() == Some(path) {
            self.anchor = None;
        }
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.ranges.clear();
        self.ctrl_preserved = None;
        self.last_clicked = None;
        self.anchor = None;
    }

    pub fn count(&self) -> usize {
        if !self.selected.is_empty() {
            self.selected.len()
        } else {
            let mut total = 0;
            for &(lo, hi) in &self.ranges {
                total += hi.saturating_sub(lo) + 1;
            }
            total
        }
    }

    pub fn paths(&self) -> Vec<String> {
        self.selected.iter().cloned().collect()
    }

    pub fn all_paths(&self, entries: &[FileEntry]) -> Vec<String> {
        let mut res = self.selected.clone();
        for &(lo, hi) in &self.ranges {
            let max_idx = hi.min(entries.len().saturating_sub(1));
            for i in lo..=max_idx {
                res.insert(entries[i].path.clone());
            }
        }
        res.into_iter().collect()
    }
}

// ─── SearchState ─────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct SearchState {
    pub active: bool,
    pub query: String,
    pub is_focused: bool,
    pub request_focus: bool,
    pub buf_sync_needed: bool,
    pub filters_open: bool,
    pub quick_filter_bar: bool,
    pub include_hidden: bool,
    pub include_trash: bool,
    pub recursive: bool,
    pub case_sensitive: bool,
    pub search_in_path: bool,
    pub type_filter: crate::backend::fs_ops::SearchTypeFilter,
    pub generation: u64,
    pub cancel_token: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pub started_at: Option<Instant>,
    pub last_match_at: Option<Instant>,
    pub finished_at: Option<Instant>,
    pub matched_count: usize,
    pub scanned_count: usize,
    pub estimated_total: usize,
    pub visual_progress: f32,
}

impl SearchState {
    fn new() -> Self {
        Self {
            active: false,
            query: String::new(),
            is_focused: false,
            request_focus: false,
            buf_sync_needed: false,
            filters_open: false,
            quick_filter_bar: false,
            include_hidden: false,
            include_trash: false,
            recursive: true,
            case_sensitive: false,
            search_in_path: false,
            type_filter: crate::backend::fs_ops::SearchTypeFilter::All,
            generation: 0,
            cancel_token: None,
            started_at: None,
            last_match_at: None,
            finished_at: None,
            matched_count: 0,
            scanned_count: 0,
            estimated_total: 0,
            visual_progress: 0.0,
        }
    }

    pub fn cancel_bg_search(&mut self) {
        if let Some(tok) = self.cancel_token.take() {
            tok.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn begin_bg_search(&mut self) -> (u64, std::sync::Arc<std::sync::atomic::AtomicBool>) {
        self.cancel_bg_search();
        self.generation = self.generation.wrapping_add(1);
        let tok = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.cancel_token = Some(tok.clone());
        let now = Instant::now();
        self.started_at = Some(now);
        self.last_match_at = None;
        self.finished_at = None;
        self.matched_count = 0;
        self.scanned_count = 0;
        self.estimated_total = 200;
        self.visual_progress = 0.05;
        (self.generation, tok)
    }

    pub fn options(&self) -> crate::backend::fs_ops::SearchOptions {
        crate::backend::fs_ops::SearchOptions {
            include_hidden: self.include_hidden,
            include_trash: self.include_trash,
            recursive: self.recursive,
            case_sensitive: self.case_sensitive,
            search_in_path: self.search_in_path,
            type_filter: self.type_filter,
            max_depth: 10,
        }
    }

    pub fn uses_backend_search(&self, current_path: &str) -> bool {
        self.recursive
            || self.search_in_path
            || self.include_trash
            || self.include_hidden
            || current_path.starts_with("adb://")
    }

    pub fn has_custom_filters(&self) -> bool {
        self.include_hidden
            || self.include_trash
            || !self.recursive
            || self.case_sensitive
            || self.search_in_path
            || self.type_filter != crate::backend::fs_ops::SearchTypeFilter::All
    }

    pub fn clear(&mut self) {
        self.cancel_bg_search();
        self.generation = self.generation.wrapping_add(1);
        self.active = false;
        self.query.clear();
        self.is_focused = false;
        self.request_focus = false;
        self.buf_sync_needed = true;
        self.recursive = true;
        self.filters_open = false;
        self.quick_filter_bar = false;
        self.type_filter = crate::backend::fs_ops::SearchTypeFilter::All;
        self.started_at = None;
        self.last_match_at = None;
        self.finished_at = None;
        self.matched_count = 0;
        self.scanned_count = 0;
        self.estimated_total = 0;
        self.visual_progress = 0.0;
    }
}

// ─── NotifyState ─────────────────────────────────────────────────────────────

pub struct NotifItem {
    pub id: Option<String>,
    pub kind: NotifyKind,
    pub message: String,
    pub progress: Option<f32>, // 0.0 ..= 1.0
    pub created: Instant,
    pub duration_ms: u64,
}

pub struct NotifyState {
    pub items: Vec<NotifItem>,
}

impl NotifyState {
    fn new() -> Self {
        Self { items: Vec::new() }
    }

    fn push(&mut self, kind: NotifyKind, message: String, duration_ms: u64) {
        // Eğer aynı mesaj zaten varsa süresini ve zamanını yenile (duplikasyon önleme)
        if let Some(existing) = self.items.iter_mut().find(|n| n.message == message) {
            existing.kind = kind;
            existing.created = Instant::now();
            existing.duration_ms = duration_ms;
            return;
        }

        // Ekranda en fazla 3 aktif bildirim tut, fazlasını temizle
        if self.items.len() >= 3 {
            if let Some(pos) = self.items.iter().position(|n| n.progress.is_none()) {
                self.items.remove(pos);
            } else {
                self.items.remove(0);
            }
        }

        self.items.push(NotifItem {
            id: None,
            kind,
            message,
            progress: None,
            created: Instant::now(),
            duration_ms,
        });
    }

    pub fn success(&mut self, message: String) { self.push(NotifyKind::Success, message, 3000); }
    pub fn error(&mut self, message: String)   { self.push(NotifyKind::Error,   message, 5000); }
    pub fn warning(&mut self, message: String) { self.push(NotifyKind::Warning, message, 4000); }
    pub fn info(&mut self, message: String)    { self.push(NotifyKind::Info,    message, 3000); }

    /// İlerleme çubuklu toast bildirimi oluştur veya var olanı güncelle
    pub fn update_progress(&mut self, id: &str, message: String, progress: f32) {
        if let Some(item) = self.items.iter_mut().find(|n| n.id.as_deref() == Some(id)) {
            item.message = message;
            item.progress = Some(progress.clamp(0.0, 1.0));
            item.created = Instant::now(); // Aktarım sürdükçe toast kapanmaz
            item.duration_ms = 60000;
        } else {
            self.items.push(NotifItem {
                id: Some(id.to_string()),
                kind: NotifyKind::Info,
                message,
                progress: Some(progress.clamp(0.0, 1.0)),
                created: Instant::now(),
                duration_ms: 60000,
            });
        }
    }

    /// İlerleme bildirimini tamamla (kapat veya başarıya çevir)
    pub fn finish_progress(&mut self, id: &str, message: String, success: bool) {
        if let Some(item) = self.items.iter_mut().find(|n| n.id.as_deref() == Some(id)) {
            item.kind = if success { NotifyKind::Success } else { NotifyKind::Error };
            item.message = message;
            item.progress = None;
            item.created = Instant::now();
            item.duration_ms = if success { 3500 } else { 5000 };
            item.id = None;
        } else {
            if success {
                self.success(message);
            } else {
                self.error(message);
            }
        }
    }

    /// Süresi dolan toast'ları temizle — her frame'de çağrılır
    pub fn tick(&mut self) {
        self.items.retain(|n| {
            n.created.elapsed().as_millis() < n.duration_ms as u128
        });
    }
}

// ─── DragState ───────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct DragState {
    pub dragging: bool,
    pub sources: Vec<String>,
    pub copy_mode: bool,
    pub target_dir: Option<String>,
    pub last_drag_sources: Vec<String>,
    pub last_drag_target_dir: Option<String>,
    pub last_drag_time: Option<std::time::Instant>,
}

impl DragState {
    fn new() -> Self {
        Self {
            dragging: false,
            sources: Vec::new(),
            copy_mode: false,
            target_dir: None,
            last_drag_sources: Vec::new(),
            last_drag_target_dir: None,
            last_drag_time: None,
        }
    }

    pub fn start(&mut self, sources: Vec<String>, copy: bool) {
        self.dragging = true;
        self.last_drag_sources = sources.clone();
        self.last_drag_target_dir = None;
        self.last_drag_time = Some(std::time::Instant::now());
        self.sources = sources;
        self.copy_mode = copy;
        self.target_dir = None;
    }

    pub fn cancel(&mut self) {
        if self.target_dir.is_some() {
            self.last_drag_target_dir = self.target_dir.take();
        }
        self.dragging = false;
        self.sources.clear();
        self.copy_mode = false;
        self.target_dir = None;
    }
}

// ─── TerminalState ───────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum TerminalMsgKind {
    Input,
    Output,
    Error,
    Info,
}

#[derive(Clone, Debug)]
pub struct TerminalLine {
    pub kind: TerminalMsgKind,
    pub text: String,
}

#[derive(Clone)]
pub struct TerminalState {
    pub open: bool,
    pub height: f32,
    pub cwd: String,
    pub history: Vec<TerminalLine>,
    pub input: String,
    pub cmd_history: Vec<String>,
    pub history_cursor: Option<usize>,
    pub is_running: bool,
    pub should_focus: bool,
    pub scroll_to_bottom: bool,
    pub is_focused: bool,
}

impl TerminalState {
    pub fn new() -> Self {
        let initial_cwd = dirs::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "/".to_string());
        Self {
            open: false,
            height: 220.0,
            cwd: initial_cwd,
            history: vec![
                TerminalLine {
                    kind: TerminalMsgKind::Info,
                    text: "Arch Explorer Integrated Terminal (bash ready)".into(),
                },
            ],
            input: String::new(),
            cmd_history: Vec::new(),
            history_cursor: None,
            is_running: false,
            should_focus: false,
            scroll_to_bottom: false,
            is_focused: false,
        }
    }

    pub fn toggle(&mut self, path: Option<String>) {
        if self.open {
            self.open = false;
        } else {
            self.open = true;
            self.should_focus = true;
            self.scroll_to_bottom = true;
            if let Some(p) = path {
                self.cwd = p;
            }
        }
    }

    pub fn open_with_path(&mut self, path: String) {
        self.open = true;
        self.cwd = path;
        self.should_focus = true;
        self.scroll_to_bottom = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn clear(&mut self) {
        self.history.clear();
    }
}

// ─── MediaPlayerState ────────────────────────────────────────────────────────

pub struct VideoFrame {
    pub data: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

pub struct MediaPlayerState {
    pub current_path: Option<String>,
    pub is_video: bool,
    pub child: Option<std::process::Child>,
    pub audio_child: Option<std::process::Child>,
    pub is_playing: bool,
    pub is_paused: bool,
    pub latest_frame: std::sync::Arc<std::sync::Mutex<Option<VideoFrame>>>,
    pub stop_signal: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub start_instant: Option<std::time::Instant>,
    pub seek_offset: f64,
    pub paused_elapsed: f64,
    pub total_duration: f64,
}

impl MediaPlayerState {
    pub fn new() -> Self {
        Self {
            current_path: None,
            is_video: false,
            child: None,
            audio_child: None,
            is_playing: false,
            is_paused: false,
            latest_frame: std::sync::Arc::new(std::sync::Mutex::new(None)),
            stop_signal: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            start_instant: None,
            seek_offset: 0.0,
            paused_elapsed: 0.0,
            total_duration: 0.0,
        }
    }

    pub fn is_playing(&mut self) -> bool {
        if self.is_paused {
            return true;
        }
        if let Some(ref mut child) = self.child {
            match child.try_wait() {
                Ok(Some(_status)) => {
                    self.is_playing = false;
                    self.child = None;
                    false
                }
                Ok(None) => true,
                Err(_) => {
                    self.is_playing = false;
                    self.child = None;
                    false
                }
            }
        } else {
            false
        }
    }

    pub fn elapsed_secs(&self) -> f64 {
        if !self.is_playing && !self.is_paused {
            return 0.0;
        }
        if self.is_paused {
            return self.paused_elapsed;
        }
        if let Some(start) = self.start_instant {
            let el = self.seek_offset + start.elapsed().as_secs_f64();
            if self.total_duration > 0.0 {
                el.min(self.total_duration)
            } else {
                el
            }
        } else {
            self.seek_offset
        }
    }

    pub fn stop(&mut self) {
        self.stop_signal.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(mut a_child) = self.audio_child.take() {
            let _ = a_child.kill();
            let _ = a_child.wait();
        }
        if let Ok(mut lock) = self.latest_frame.lock() {
            *lock = None;
        }
        self.is_playing = false;
        self.is_paused = false;
        self.current_path = None;
        self.start_instant = None;
        self.seek_offset = 0.0;
        self.paused_elapsed = 0.0;
        self.total_duration = 0.0;
    }

    pub fn play(&mut self, path: String, is_video: bool) {
        self.play_at(path, is_video, 0.0, 0.0);
    }

    pub fn play_at(&mut self, path: String, is_video: bool, start_secs: f64, duration: f64) {
        self.stop();

        self.current_path = Some(path.clone());
        self.is_video = is_video;
        self.seek_offset = start_secs.max(0.0);
        self.total_duration = duration;

        // Root veya izin engelli dosya kontrolü — kullanıcı okuyamıyorsa köprü dosya oluştur
        let eff_path = if std::fs::File::open(&path).is_err() {
            crate::backend::fs_ops::make_file_readable_for_user(&path, None).unwrap_or(path.clone())
        } else {
            path.clone()
        };

        let start_str = format!("{:.2}", self.seek_offset);

        if is_video {
            let w = 960usize;
            let h = 540usize;
            let frame_bytes = w * h * 4;

            self.stop_signal = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stop_flag = self.stop_signal.clone();
            let frame_arc = self.latest_frame.clone();

            let mut ffmpeg_proc = std::process::Command::new("ffmpeg")
                .args([
                    "-ss", &start_str,
                    "-re",
                    "-i", &eff_path,
                    "-f", "rawvideo",
                    "-pix_fmt", "rgba",
                    "-vf", "scale=960:540:force_original_aspect_ratio=decrease,pad=960:540:(ow-iw)/2:(oh-ih)/2",
                    "-r", "30",
                    "-an",
                    "-v", "quiet",
                    "-",
                ])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok();

            if let Some(ref mut proc) = ffmpeg_proc {
                if let Some(mut stdout) = proc.stdout.take() {
                    std::thread::spawn(move || {
                        use std::io::Read;
                        let mut buf = vec![0u8; frame_bytes];
                        while !stop_flag.load(std::sync::atomic::Ordering::Relaxed) {
                            if stdout.read_exact(&mut buf).is_ok() {
                                if let Ok(mut lock) = frame_arc.lock() {
                                    *lock = Some(VideoFrame {
                                        data: buf.clone(),
                                        width: w,
                                        height: h,
                                    });
                                }
                            } else {
                                break;
                            }
                        }
                    });
                }
            }

            // Sesi arka planda penceresiz çal
            let audio_proc = std::process::Command::new("ffplay")
                .args(["-nodisp", "-autoexit", "-v", "quiet", "-ss", &start_str, &eff_path])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .or_else(|_| {
                    std::process::Command::new("mpv")
                        .args(["--no-video", &format!("--start={}", start_str), &eff_path])
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                })
                .ok();

            self.child = ffmpeg_proc;
            self.audio_child = audio_proc;
            self.is_playing = true;
            self.is_paused = false;
            self.start_instant = Some(std::time::Instant::now());
        } else {
            // Müzik: Arka planda penceresiz doğrudan çal
            let child = std::process::Command::new("ffplay")
                .args(["-nodisp", "-autoexit", "-v", "quiet", "-ss", &start_str, &eff_path])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .or_else(|_| {
                    std::process::Command::new("mpv")
                        .args(["--no-video", &format!("--start={}", start_str), &eff_path])
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                })
                .or_else(|_| {
                    std::process::Command::new("pw-play")
                        .args([&eff_path])
                        .spawn()
                })
                .ok();

            if let Some(c) = child {
                self.child = Some(c);
                self.is_playing = true;
                self.is_paused = false;
                self.start_instant = Some(std::time::Instant::now());
            }
        }
    }

    pub fn toggle_pause(&mut self) {
        if !self.is_playing && !self.is_paused {
            if let Some(p) = self.current_path.clone() {
                self.play_at(p, self.is_video, 0.0, self.total_duration);
            }
            return;
        }

        if self.is_paused {
            // Unpause: play from paused_elapsed
            let resume_pos = self.paused_elapsed;
            if let Some(p) = self.current_path.clone() {
                self.play_at(p, self.is_video, resume_pos, self.total_duration);
            }
        } else {
            // Pause: remember current elapsed and kill active subprocesses
            self.paused_elapsed = self.elapsed_secs();
            self.stop_signal.store(true, std::sync::atomic::Ordering::SeqCst);
            if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some(mut a_child) = self.audio_child.take() {
                let _ = a_child.kill();
                let _ = a_child.wait();
            }
            self.is_playing = false;
            self.is_paused = true;
        }
    }

    pub fn seek_to(&mut self, target_secs: f64) {
        if let Some(path) = self.current_path.clone() {
            let clamped = if self.total_duration > 0.0 {
                target_secs.clamp(0.0, self.total_duration)
            } else {
                target_secs.max(0.0)
            };
            if self.is_paused {
                self.paused_elapsed = clamped;
            } else {
                self.play_at(path, self.is_video, clamped, self.total_duration);
            }
        }
    }

    pub fn seek_relative(&mut self, delta_secs: f64) {
        let cur = self.elapsed_secs();
        self.seek_to(cur + delta_secs);
    }

    pub fn toggle(&mut self, path: String, is_video: bool) {
        if (self.is_playing() || self.is_paused) && self.current_path.as_deref() == Some(&path) {
            self.stop();
        } else {
            self.play(path, is_video);
        }
    }
}

impl Drop for MediaPlayerState {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractRequest {
    pub archive_path: String,
    pub dest_dir: String,
    pub into_subfolder: bool,
}

// ─── AppState ────────────────────────────────────────────────────────────────

pub struct AppState {
    pub nav:       NavigationState,
    pub dir:       DirectoryState,
    pub sidebar:   SidebarState,
    pub panels:    PanelState,
    pub selection: SelectionState,
    pub search:    SearchState,
    pub notify:    NotifyState,
    pub drag:      DragState,

    pub view_mode:  ViewMode,
    pub view_scale: f32,  // Ctrl+scroll zoom, 0.5..3.0
    pub media_grid_style: MediaGridStyle,
    pub needs_reload: bool,

    // Sekme sistemi
    pub tabs: TabState,

    // Dual pane
    pub dual_pane:   bool,
    pub active_pane: PaneId,
    pub right_pane:  Option<PaneSnapshot>,
    pub dual_pane_ratio: f32,
    pub dual_pane_area_bounds: Option<(f32, f32)>,

    // Mount panel flow sıfırlama sinyali
    pub mount_flow_reset: bool,

    // Inline rename state
    pub rename_target: Option<String>,  // rename edilen dosyanın path'i
    pub rename_buf:    String,          // text input buffer
    pub rename_just_started: bool,      // focus & stem-select for first frame
    pub rename_seq:    u64,             // unique widget salt per rename session

    // Async backend'den gelen sonuçlar — apply_pending'de işlenir
    pub pending_listing: Option<DirectoryListing>,
    pub pending_error:   Option<String>,
    pub pending_select_paths: Option<Vec<String>>,
    pub restored_highlights: std::collections::HashMap<String, std::time::Instant>,

    // Mount işlemi için şifre gerektiren durumlar
    // (device_path, label, error_msg)
    pub pending_mount_password: Option<(String, String, String)>,
    // (device_path, label) — yanlış şifre
    pub pending_mount_wrong: Option<(String, String)>,
    pub pending_checksum:    Option<(String, String, String)>, // (path, md5, sha256)
    pub pending_checksum_request: Option<String>,
    // Du cache — in-memory sonuçlar (path → bytes)
    pub du_sizes: std::collections::HashMap<String, u64>,
    pub pending_extract: Option<ExtractRequest>,
    pub pending_du_request: Option<String>,
    pub pending_search_query: Option<String>,
    pub pending_search_changed: Option<std::time::Instant>,
    pub preview_width: Option<f32>,
    pub preview_mode: PreviewBehaviorMode,
    pub preview_custom_image: bool,
    pub preview_custom_video: bool,
    pub preview_custom_audio: bool,
    pub preview_custom_text: bool,
    pub preview_custom_doc: bool,
    pub preview_custom_dir: bool,
    pub preview_cache: std::collections::HashMap<String, Result<crate::backend::preview::FilePreview, String>>,
    pub preview_loading: Option<String>,
    pub active_preview_path: Option<String>,
    pub tab_just_switched: bool,
    pub pending_root_auth: Option<RootAuthRequest>,
    pub pending_root_wrong: bool,
    pub root_auth_password: String,
    pub root_auth_remember_session: bool,
    pub root_auth_loading: bool,
    pub terminal: TerminalState,
    pub selection_prev: Vec<String>,
    pub media_player: MediaPlayerState,
    pub is_rubber_banding: bool,
    pub is_resizing_sidebar: bool,
    pub is_resizing_preview: bool,
    pub is_resizing_panes: bool,
    pub git_status: crate::backend::git::GitStatus,
    pub is_video_fullscreen: bool,
    pub conflict_dialog: Option<ConflictDialogState>,
    pub delete_error_dialog: Option<DeleteErrorDialogState>,
    pub always_root: bool,
    pub is_root_active: bool,
    pub dir_view_modes: std::collections::HashMap<String, String>,
    pub dir_view_scales: std::collections::HashMap<String, f32>,
    pub dir_sorts: std::collections::HashMap<String, (SortBy, bool)>,
    pub chooser_dir_sorts: std::collections::HashMap<String, (SortBy, bool)>,
    pub list_columns: ListViewColumns,
    pub chooser_list_columns: ListViewColumns,
    pub perf_settings: PerfSettings,
    pub studio_preview_perf: Option<PerfSettings>,
    pub pending_transfer: Option<TransferRequest>,
    pub last_action: Option<String>,
    pub pending_new_window: Option<Option<String>>,
    pub disk_rename_dialog: Option<DiskRenameDialogState>,
    pub disk_properties_dialog: Option<crate::backend::mounts::BlockDevice>,
    pub ntfs_fix_dialog: Option<NtfsFixDialogState>,
    pub pending_auto_open_mount: Option<String>,
    pub sys_deps_report: Option<crate::backend::sys_deps::SysDepsReport>,
    pub show_sys_deps_modal: bool,
    pub active_tag_filter: Option<String>,
    pub storage_view: StorageViewState,
    pub plugin_last_output: Option<(String, bool, String)>,
    pub file_chooser: Option<crate::portal::FileChooserState>,
}

#[derive(Clone, Debug)]
pub struct NtfsFixDialogState {
    pub device: String,
    pub label: String,
    pub reason: String,
    pub has_ntfsfix: bool,
    pub password_buf: String,
    pub show_password: bool,
    pub needs_password: bool,
    pub error: Option<String>,
    pub busy: bool,
    pub auto_open: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StorageTab {
    #[default]
    Disks,
    Tree,
    Duplicates,
    Cleanup,
}

#[derive(Clone, Debug)]
pub struct StorageFormatDialogState {
    pub device: String,
    pub display_name: String,
    pub current_fs: String,
    pub mount_point: String,
    pub target_fs: String,
    pub new_label: String,
    pub confirm_text: String,
    pub password_buf: String,
    pub show_password: bool,
    pub error: Option<String>,
    pub busy: bool,
}

#[derive(Clone, Debug, Default)]
pub struct StorageViewState {
    pub tab: StorageTab,
    pub scope_path: String,
    pub scope_edit_buf: String,
    pub physical_disks: Vec<crate::backend::disk_tools::PhysicalDiskInfo>,
    pub disks_loading: bool,
    pub disks_loaded_once: bool,
    pub selected_partition: Option<String>,
    pub disk_busy: bool,
    pub disk_action_output: Option<(String, bool, String)>,
    pub format_dialog: Option<StorageFormatDialogState>,
    pub smart_cache: std::collections::HashMap<String, crate::backend::disk_tools::SmartTelemetry>,
    pub smart_loading_disk: Option<String>,
    pub fstab_auto_uuids: std::collections::HashSet<String>,
    pub btrfs_dialog: Option<BtrfsManagerState>,
    pub partition_op_dialog: Option<PartitionOpDialogState>,
    pub iso_writer_dialog: Option<IsoWriterDialogState>,
    pub tree_scanning: bool,
    pub tree_progress: Option<crate::backend::storage_cleaner::ScanProgress>,
    pub tree_result: Option<crate::backend::storage_cleaner::StorageAnalysisResult>,
    pub tree_last_root: Option<String>,
    pub dup_scanning: bool,
    pub dup_deleting: bool,
    pub dup_progress: Option<crate::backend::storage_cleaner::ScanProgress>,
    pub dup_result: Option<crate::backend::storage_cleaner::DuplicateScanResult>,
    pub dup_min_size_idx: usize,
    pub dup_filter_text: String,
    pub clean_scanning: bool,
    pub clean_running: bool,
    pub clean_progress: Option<crate::backend::storage_cleaner::ScanProgress>,
    pub clean_result: Option<crate::backend::storage_cleaner::CleanupScanResult>,
}

#[derive(Clone, Debug)]
pub struct BtrfsManagerState {
    pub device: String,
    pub mount_point: String,
    pub subvols: Vec<crate::backend::disk_tools::BtrfsSubvolEntry>,
    pub snapshot_name_buf: String,
    pub password_buf: String,
    pub needs_password: bool,
    pub error: Option<String>,
    pub info: Option<String>,
    pub busy: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PartitionOpKind {
    CreateUnallocated,
    ResizePartition,
}

#[derive(Clone, Debug)]
pub struct PartitionOpDialogState {
    pub kind: PartitionOpKind,
    pub disk_device: String,
    pub disk_size_bytes: u64,
    pub part_device: String,
    pub part_number: u32,
    pub part_start_mb: u64,
    pub current_size_mb: u64,
    pub max_available_mb: u64,
    pub target_size_mb: u64,
    pub fs_type: String,
    pub label: String,
    pub mount_point: String,
    pub confirm_buf: String,
    pub password_buf: String,
    pub needs_password: bool,
    pub error: Option<String>,
    pub busy: bool,
}

#[derive(Clone, Debug)]
pub struct IsoWriterDialogState {
    pub iso_path: String,
    pub iso_size_bytes: u64,
    pub selected_disk_device: String,
    pub confirm_buf: String,
    pub password_buf: String,
    pub needs_password: bool,
    pub error: Option<String>,
    pub busy: bool,
}

#[derive(Clone, Debug)]
pub struct DiskRenameDialogState {
    pub device: String,
    pub fs_type: String,
    pub current_name: String,
    pub input_label: String,
    pub is_mounted: bool,
    pub password_buf: String,
    pub needs_password: bool,
    pub error: Option<String>,
    pub busy: bool,
}

#[derive(Clone, Debug)]
pub struct TransferRequest {
    pub sources: Vec<String>,
    pub dest_dir: String,
    pub copy: bool,
    pub target_paths: Option<Vec<String>>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ConflictChoice {
    Replace,
    Skip,
    KeepBoth,
}

#[derive(Clone, Debug)]
pub struct ConflictItem {
    pub src_path: String,
    pub dest_path: String,
    pub is_copy: bool,
    pub is_dir: bool,
    pub src_size: u64,
    pub dest_size: u64,
    pub src_modified: String,
    pub dest_modified: String,
    pub extract_archive_on_resolve: bool,
}

#[derive(Clone, Debug)]
pub struct ConflictDialogState {
    pub queue: Vec<ConflictItem>,
    pub current_idx: usize,
    pub apply_to_all: bool,
    pub policy_file: Option<ConflictChoice>,
    pub policy_dir: Option<ConflictChoice>,
    pub completed_undo_actions: Vec<crate::backend::clipboard::UndoAction>,
    pub dest_dir: String,
}

#[derive(Clone, Debug)]
pub struct DeleteErrorDialogState {
    pub failed_path: String,
    pub error_msg: String,
    pub remaining_paths: Vec<String>,
    pub permanent: bool,
}

impl AppState {
    pub fn new() -> Self {
        let prev_cfg = load_preview_settings();
        let default_home = dirs::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "/".to_string());

        let smart_cfg = load_smart_memory_config();
        let session = {
            let prioritized = get_prioritized_history(&smart_cfg);
            if smart_cfg.enabled {
                prioritized.first().cloned()
            } else if smart_cfg.restore_priority == SessionRestorePriority::MostTabs {
                prioritized.first().cloned().or_else(load_session_state)
            } else {
                load_session_state().or_else(|| prioritized.first().cloned())
            }
        };

        let mut initial_nav = NavigationState::new();
        let initial_tabs = if let Some(ref sess) = session {
            if !sess.left_tabs.is_empty() {
                let mut tab_entries: Vec<TabEntry> = Vec::new();
                for p in &sess.left_tabs {
                    if std::path::Path::new(p).exists() {
                        tab_entries.push(TabEntry::new(p.clone()));
                    }
                }
                if tab_entries.is_empty() {
                    tab_entries.push(TabEntry::new(default_home.clone()));
                }

                let mut active = sess.left_active_idx.min(tab_entries.len().saturating_sub(1));

                // Başlangıçta yabancı veya izin gerektiren bir klasör seçiliyse,
                // kullanıcıdan habersiz harici polkit/sudo fırlatıp korkutmamak için
                // erişilebilir bir sekmeye geç veya default_home'a dön:
                if std::fs::read_dir(&tab_entries[active].path).is_err() {
                    if let Some(pos) = tab_entries.iter().position(|t| std::fs::read_dir(&t.path).is_ok()) {
                        active = pos;
                    } else {
                        tab_entries = vec![TabEntry::new(default_home.clone())];
                        active = 0;
                    }
                }

                let active_path = tab_entries[active].path.clone();
                initial_nav = NavigationState::with_path(active_path);
                TabState {
                    tabs: tab_entries,
                    active_idx: active,
                }
            } else {
                TabState::new(default_home.clone())
            }
        } else {
            TabState::new(default_home.clone())
        };

        let mut app_state = Self {
            nav:       initial_nav,
            dir:       DirectoryState::new(),
            sidebar:   SidebarState::new(),
            panels:    PanelState::new(),
            selection: SelectionState::new(),
            search:    SearchState::new(),
            notify:    NotifyState::new(),
            drag:      DragState::new(),

            view_mode:   ViewMode::Grid,
            view_scale:  crate::theme::load_saved_view_scale().unwrap_or(1.0).clamp(MIN_VIEW_SCALE, MAX_VIEW_SCALE),
            media_grid_style: crate::theme::load_saved_media_grid_style().unwrap_or(MediaGridStyle::NemoGrid),
            needs_reload: true,

            tabs: initial_tabs,

            dual_pane:   false,
            active_pane: PaneId::Left,
            right_pane:  None,
            dual_pane_ratio: crate::theme::load_saved_dual_pane_ratio().unwrap_or(0.5).clamp(0.20, 0.80),
            dual_pane_area_bounds: None,

            mount_flow_reset: false,
            rename_target: None,
            rename_buf: String::new(),
            rename_just_started: false,
            rename_seq: 0,

            pending_listing:        None,
            pending_error:          None,
            pending_select_paths:   None,
            restored_highlights:    std::collections::HashMap::new(),
            pending_mount_password: None,
            pending_mount_wrong:    None,
            pending_checksum:          None,
            du_sizes:                  std::collections::HashMap::new(),
            pending_checksum_request: None,
            pending_extract:          None,
            pending_du_request:       None,
            pending_search_query:     None,
            pending_search_changed:   None,
            preview_width:            None,
            preview_mode:             prev_cfg.mode,
            preview_custom_image:     prev_cfg.custom_image,
            preview_custom_video:     prev_cfg.custom_video,
            preview_custom_audio:     prev_cfg.custom_audio,
            preview_custom_text:      prev_cfg.custom_text,
            preview_custom_doc:       prev_cfg.custom_doc,
            preview_custom_dir:       prev_cfg.custom_dir,
            preview_cache:            std::collections::HashMap::new(),
            preview_loading:          None,
            active_preview_path:      None,
            tab_just_switched:        false,
            pending_root_auth:         None,
            pending_root_wrong:        false,
            root_auth_password:        String::new(),
            root_auth_remember_session: true,
            root_auth_loading:         false,
            terminal:                 TerminalState::new(),
            selection_prev:           Vec::new(),
            media_player:             MediaPlayerState::new(),
            is_rubber_banding:        false,
            is_resizing_sidebar:      false,
            is_resizing_preview:      false,
            is_resizing_panes:        false,
            git_status:               Default::default(),
            is_video_fullscreen:      false,
            conflict_dialog:          None,
            delete_error_dialog:      None,
            always_root:              load_root_settings().always_root,
            is_root_active:           false,
            dir_view_modes:           crate::theme::load_dir_view_modes(),
            dir_view_scales:          crate::theme::load_dir_view_scales(),
            dir_sorts: {
                let loaded = crate::theme::load_dir_sorts();
                let mut map = std::collections::HashMap::new();
                for (k, (sb_str, sa)) in loaded {
                    map.insert(k, (str_to_sort_by(&sb_str), sa));
                }
                map
            },
            chooser_dir_sorts:        load_chooser_dir_sorts(),
            list_columns:             load_list_columns(),
            chooser_list_columns:     load_chooser_list_columns(),
            perf_settings:            load_perf_settings(),
            studio_preview_perf:      None,
            pending_transfer:         None,
            last_action:              None,
            pending_new_window:       None,
            disk_rename_dialog:       None,
            disk_properties_dialog:   None,
            ntfs_fix_dialog:          None,
            pending_auto_open_mount:  None,
            sys_deps_report:          None,
            show_sys_deps_modal:      false,
            active_tag_filter:        None,
            storage_view:             StorageViewState::default(),
            plugin_last_output:       None,
            file_chooser:             None,
        };

        app_state.dir.show_hidden = crate::theme::load_saved_show_hidden().unwrap_or(false);
        let init_path = app_state.nav.current_path.clone();
        app_state.apply_dir_view_settings(&init_path);

        if let Some(ref sess) = session {
            if let Some(sh) = sess.show_hidden {
                if crate::theme::load_saved_show_hidden().is_none() {
                    app_state.dir.show_hidden = sh;
                }
            }
            if let Some(vm) = sess.view_mode {
                app_state.view_mode = vm;
            }
            if let Some(vs) = sess.view_scale {
                app_state.view_scale = vs.clamp(MIN_VIEW_SCALE, MAX_VIEW_SCALE);
            }
            if let Some(mgs) = sess.media_grid_style {
                app_state.media_grid_style = mgs;
            }
            if let Some(dpr) = sess.dual_pane_ratio {
                app_state.dual_pane_ratio = dpr.clamp(0.20, 0.80);
            }

            if sess.dual_pane {
                let right_tabs = if let Some(ref r_tabs) = sess.right_tabs {
                    if !r_tabs.is_empty() {
                        let tab_entries: Vec<TabEntry> = r_tabs.iter().map(|p| TabEntry::new(p.clone())).collect();
                        let active = sess.right_active_idx.unwrap_or(0).min(tab_entries.len().saturating_sub(1));
                        TabState { tabs: tab_entries, active_idx: active }
                    } else {
                        TabState::new(default_home)
                    }
                } else {
                    TabState::new(default_home)
                };

                let mut right_snap = PaneSnapshot::from_state(&app_state, PaneId::Right);
                right_snap.tabs = right_tabs;
                right_snap.nav = NavigationState::with_path(right_snap.tabs.active().path.clone());
                right_snap.needs_reload = true;
                app_state.right_pane = Some(right_snap);
                app_state.dual_pane = true;
            }
        }

        app_state
    }

    pub fn to_session_snapshot(&self) -> SessionState {
        let fallback = self.active_pane_dir();
        let sanitize = |p: &String| -> String {
            if is_virtual_location(p) { fallback.clone() } else { p.clone() }
        };
        let left_paths: Vec<String> = self.tabs.tabs.iter().map(|t| sanitize(&t.path)).collect();
        let right_data = self.right_pane.as_ref().map(|rp| {
            let r_paths: Vec<String> = rp.tabs.tabs.iter().map(|t| sanitize(&t.path)).collect();
            (r_paths, rp.tabs.active_idx)
        });

        SessionState {
            left_tabs: left_paths,
            left_active_idx: self.tabs.active_idx,
            dual_pane: self.dual_pane,
            right_tabs: right_data.as_ref().map(|(p, _)| p.clone()),
            right_active_idx: right_data.map(|(_, idx)| idx),
            view_mode: Some(self.view_mode),
            view_scale: Some(self.view_scale),
            media_grid_style: Some(self.media_grid_style),
            dual_pane_ratio: Some(self.dual_pane_ratio),
            show_hidden: Some(self.dir.show_hidden),
        }
    }

    pub fn restore_from_session_snapshot(&mut self, sess: &SessionState) {
        let default_home = dirs::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "/".to_string());

        if !sess.left_tabs.is_empty() {
            let mut tab_entries: Vec<TabEntry> = Vec::new();
            for p in &sess.left_tabs {
                if std::path::Path::new(p).exists() {
                    tab_entries.push(TabEntry::new(p.clone()));
                }
            }
            if tab_entries.is_empty() {
                tab_entries.push(TabEntry::new(default_home.clone()));
            }

            let mut active = sess.left_active_idx.min(tab_entries.len().saturating_sub(1));
            if std::fs::read_dir(&tab_entries[active].path).is_err() {
                if let Some(pos) = tab_entries.iter().position(|t| std::fs::read_dir(&t.path).is_ok()) {
                    active = pos;
                } else {
                    tab_entries = vec![TabEntry::new(default_home.clone())];
                    active = 0;
                }
            }

            let active_path = tab_entries[active].path.clone();
            self.tabs = TabState {
                tabs: tab_entries,
                active_idx: active,
            };
            self.navigate(active_path);
        }

        if let Some(sh) = sess.show_hidden {
            if crate::theme::load_saved_show_hidden().is_none() {
                self.dir.show_hidden = sh;
            }
        }
        if let Some(vm) = sess.view_mode {
            self.view_mode = vm;
        }
        if let Some(vs) = sess.view_scale {
            self.view_scale = vs.clamp(MIN_VIEW_SCALE, MAX_VIEW_SCALE);
        }
        if let Some(mgs) = sess.media_grid_style {
            self.media_grid_style = mgs;
        }
        if let Some(dpr) = sess.dual_pane_ratio {
            self.dual_pane_ratio = dpr.clamp(0.20, 0.80);
        }

        if sess.dual_pane {
            let right_tabs = if let Some(ref r_tabs) = sess.right_tabs {
                if !r_tabs.is_empty() {
                    let tab_entries: Vec<TabEntry> = r_tabs.iter().map(|p| TabEntry::new(p.clone())).collect();
                    let active = sess.right_active_idx.unwrap_or(0).min(tab_entries.len().saturating_sub(1));
                    TabState { tabs: tab_entries, active_idx: active }
                } else {
                    TabState::new(default_home.clone())
                }
            } else {
                TabState::new(default_home.clone())
            };

            let mut right_snap = PaneSnapshot::from_state(self, PaneId::Right);
            right_snap.tabs = right_tabs;
            right_snap.nav = NavigationState::with_path(right_snap.tabs.active().path.clone());
            right_snap.needs_reload = true;
            self.right_pane = Some(right_snap);
            self.dual_pane = true;
        } else {
            self.dual_pane = false;
            self.right_pane = None;
        }
    }

    pub fn save_root_settings(&self) {
        save_root_settings_to_disk(&RootSettings {
            always_root: self.always_root,
        });
    }

    pub fn save_perf_settings(&self) {
        save_perf_settings_to_disk(&self.perf_settings);
    }

    pub fn save_list_columns(&self) {
        save_list_columns_to_disk(&self.list_columns);
    }

    pub fn save_chooser_list_columns(&self) {
        save_chooser_list_columns_to_disk(&self.chooser_list_columns);
    }

    pub fn active_list_columns(&self) -> &ListViewColumns {
        if self.file_chooser.is_some() {
            &self.chooser_list_columns
        } else {
            &self.list_columns
        }
    }

    pub fn active_list_columns_mut(&mut self) -> &mut ListViewColumns {
        if self.file_chooser.is_some() {
            &mut self.chooser_list_columns
        } else {
            &mut self.list_columns
        }
    }

    pub fn save_active_list_columns(&self) {
        if self.file_chooser.is_some() {
            self.save_chooser_list_columns();
        } else {
            self.save_list_columns();
        }
    }

    pub fn active_sticky_list_headers(&self) -> bool {
        if self.file_chooser.is_some() {
            self.perf_settings.chooser_sticky_list_headers
        } else {
            self.perf_settings.sticky_list_headers
        }
    }

    pub fn save_preview_settings(&self) {
        let cfg = PreviewSettings {
            mode: self.preview_mode,
            custom_image: self.preview_custom_image,
            custom_video: self.preview_custom_video,
            custom_audio: self.preview_custom_audio,
            custom_text: self.preview_custom_text,
            custom_doc: self.preview_custom_doc,
            custom_dir: self.preview_custom_dir,
        };
        save_preview_settings_to_disk(&cfg);
    }

    pub fn save_session_state(&self) {
        if self.file_chooser.is_some() {
            return;
        }
        let sess = self.to_session_snapshot();
        save_session_state_to_disk(&sess);
    }

    // ── Navigation ────────────────────────────────────────────────────────────

    pub fn active_pane_dir(&self) -> String {
        if !is_virtual_location(&self.nav.current_path) {
            return self.nav.current_path.clone();
        }
        let idx = self.nav.history_idx.min(self.nav.history.len().saturating_sub(1));
        for p in self.nav.history.iter().take(idx + 1).rev() {
            if !is_virtual_location(p) {
                return p.clone();
            }
        }
        dirs::home_dir()
            .map(|h| h.to_string_lossy().to_string())
            .unwrap_or_else(|| "/".into())
    }

    pub fn active_context_path(&self) -> String {
        self.active_pane_dir()
    }

    pub fn sync_terminal_cwd(&mut self) {
        let dir = self.active_pane_dir();
        if !is_virtual_location(&dir) {
            self.terminal.cwd = dir;
        }
    }

    pub fn is_independent_chooser(&self) -> bool {
        self.file_chooser.is_some()
    }

    pub fn toggle_hidden_files(&mut self) {
        self.dir.clear_pinned_slots();
        self.dir.show_hidden = !self.dir.show_hidden;
        if self.file_chooser.is_some() {
            self.perf_settings.chooser_show_hidden = self.dir.show_hidden;
            self.save_perf_settings();
        }
        self.refresh();
    }

    pub fn apply_dir_view_settings(&mut self, path: &str) {
        let path_clean = path.trim_end_matches('/');
        let key = if path_clean.is_empty() { "/" } else { path_clean };

        if self.file_chooser.is_some() {
            let mode = PerfSettings::parse_view_mode_str(&self.perf_settings.chooser_view_mode);
            let scale = self.perf_settings.chooser_view_scale.clamp(MIN_VIEW_SCALE, 2.0);
            let mgs = PerfSettings::parse_media_grid_style_str(&self.perf_settings.chooser_media_grid_style);
            self.view_mode = mode.clone();
            self.view_scale = scale;
            self.media_grid_style = mgs;
            self.dir.show_hidden = self.perf_settings.chooser_show_hidden;
            self.tabs.active_mut().view_mode = Some(mode);
            self.tabs.active_mut().view_scale = Some(scale);
            self.tabs.active_mut().media_grid_style = Some(mgs);

            if let Some(&(saved_sort, saved_asc)) = self.chooser_dir_sorts.get(key) {
                self.dir.sort_by = saved_sort;
                self.dir.sort_asc = saved_asc;
                self.tabs.active_mut().sort_by = Some(saved_sort);
                self.tabs.active_mut().sort_asc = Some(saved_asc);
            }
            return;
        }

        if let Some(saved_mode) = self.dir_view_modes.get(key) {
            let mode = PerfSettings::parse_view_mode_str(saved_mode);
            self.view_mode = mode.clone();
            self.tabs.active_mut().view_mode = Some(mode);
        } else {
            self.tabs.active_mut().view_mode = None;
        }

        if let Some(&saved_scale) = self.dir_view_scales.get(key) {
            self.view_scale = saved_scale;
            self.tabs.active_mut().view_scale = Some(saved_scale);
        } else {
            let default_scale = crate::theme::load_saved_view_scale().unwrap_or(1.0);
            self.view_scale = default_scale;
            self.tabs.active_mut().view_scale = None;
        }

        if let Some(&(saved_sort, saved_asc)) = self.dir_sorts.get(key) {
            self.dir.sort_by = saved_sort;
            self.dir.sort_asc = saved_asc;
            self.tabs.active_mut().sort_by = Some(saved_sort);
            self.tabs.active_mut().sort_asc = Some(saved_asc);
        }
    }

    pub fn set_sort_for_current_dir(&mut self, sort_by: SortBy, sort_asc: bool) {
        self.dir.sort_by = sort_by;
        self.dir.sort_asc = sort_asc;
        self.tabs.active_mut().sort_by = Some(sort_by);
        self.tabs.active_mut().sort_asc = Some(sort_asc);
        let path_clean = self.nav.current_path.trim_end_matches('/');
        let key = if path_clean.is_empty() { "/" } else { path_clean };
        if self.file_chooser.is_some() {
            self.chooser_dir_sorts.insert(key.to_string(), (sort_by, sort_asc));
            save_chooser_dir_sorts_to_disk(&self.chooser_dir_sorts);
        } else {
            self.dir_sorts.insert(key.to_string(), (sort_by, sort_asc));
            crate::theme::save_dir_sort(key, sort_by_to_str(sort_by), sort_asc);
        }
        self.dir.clear_pinned_slots();
        self.dir.sort();
    }

    fn sync_after_location_change(&mut self, from_cached: bool) {
        self.dir.clear_pinned_slots();
        let path = self.nav.current_path.clone();
        self.tabs.active_mut().path = path.clone();
        self.tabs.active_mut().update_label();
        if path.trim_end_matches('/') == VIRTUAL_DEVICES_PATH {
            self.panels.open_devices_view();
            self.dir.is_loading = false;
            self.needs_reload = false;
            return;
        }
        if path.trim_end_matches('/') == VIRTUAL_STORAGE_PATH {
            if self.storage_view.scope_path.is_empty() {
                self.storage_view.scope_path = self.active_pane_dir();
            }
            self.panels.open_storage_view();
            self.dir.is_loading = false;
            self.needs_reload = false;
            return;
        }
        self.sidebar.push_recent_dir(&path);
        self.apply_dir_view_settings(&path);
        self.dir.type_filter = self.search.type_filter;
        if self.panels.active.is_canvas_view() {
            self.panels.close_modal_or_canvas();
        }
        self.dir.is_loading = false;
        self.needs_reload = !from_cached;
        self.sync_terminal_cwd();
    }

    pub fn open_devices_page(&mut self) {
        self.active_tag_filter = None;
        if let Some(snap) = self.snapshot_active_search() {
            self.nav.set_search_at_current(Some(snap));
        }
        if self.nav.current_path != VIRTUAL_DEVICES_PATH {
            self.nav.push(VIRTUAL_DEVICES_PATH.to_string());
        }
        self.selection.clear();
        self.search.clear();
        self.panels.close_context_menu();
        self.sync_after_location_change(true);
    }

    pub fn open_storage_page(&mut self, scope: Option<String>) {
        self.active_tag_filter = None;
        if let Some(snap) = self.snapshot_active_search() {
            self.nav.set_search_at_current(Some(snap));
        }
        if let Some(sc) = scope.filter(|s| !s.is_empty() && !is_virtual_location(s)) {
            self.storage_view.scope_path = sc;
        } else if self.storage_view.scope_path.is_empty() || is_virtual_location(&self.storage_view.scope_path) {
            self.storage_view.scope_path = self.active_pane_dir();
        }
        if self.nav.current_path != VIRTUAL_STORAGE_PATH {
            self.nav.push(VIRTUAL_STORAGE_PATH.to_string());
        }
        self.selection.clear();
        self.search.clear();
        self.panels.close_context_menu();
        self.sync_after_location_change(true);
    }

    pub fn apply_folder_typeahead(&mut self, typed: &str) -> bool {
        let cleaned: String = typed
            .chars()
            .filter(|c| !c.is_control() && !c.is_whitespace())
            .collect();
        if cleaned.is_empty() || is_virtual_location(&self.nav.current_path) {
            return false;
        }
        if !self.search.active {
            self.search.recursive = false;
        }
        self.search.active = true;
        self.search.query.push_str(&cleaned);
        self.search.buf_sync_needed = true;
        self.search.request_focus = true;
        self.pending_search_query = Some(self.search.query.clone());
        self.pending_search_changed = Some(std::time::Instant::now());
        true
    }

    pub fn set_dir_type_filter(&mut self, filter: crate::backend::fs_ops::SearchTypeFilter) {
        self.dir.clear_pinned_slots();
        self.search.type_filter = filter;
        self.dir.type_filter = filter;
        self.dir.last_entries_ptr = 0;
    }

    pub fn snapshot_active_search(&self) -> Option<SearchNavSnapshot> {
        if !self.search.active || is_virtual_location(&self.nav.current_path) {
            return None;
        }
        Some(SearchNavSnapshot {
            query: self.search.query.clone(),
            recursive: self.search.recursive,
            case_sensitive: self.search.case_sensitive,
            search_in_path: self.search.search_in_path,
            include_hidden: self.search.include_hidden,
            include_trash: self.search.include_trash,
            type_filter: self.search.type_filter,
            entries: std::sync::Arc::clone(&self.dir.entries),
            matched_count: self.search.matched_count,
            scanned_count: self.search.scanned_count,
            estimated_total: self.search.estimated_total,
        })
    }

    pub fn restore_search_snapshot(&mut self, snap: SearchNavSnapshot) {
        self.search.cancel_bg_search();
        self.search.generation = self.search.generation.wrapping_add(1);
        self.search.active = true;
        self.search.query = snap.query;
        self.search.recursive = snap.recursive;
        self.search.case_sensitive = snap.case_sensitive;
        self.search.search_in_path = snap.search_in_path;
        self.search.include_hidden = snap.include_hidden;
        self.search.include_trash = snap.include_trash;
        self.search.type_filter = snap.type_filter;
        self.search.buf_sync_needed = true;
        self.search.filters_open = false;
        self.search.is_focused = false;
        self.search.request_focus = false;
        self.search.matched_count = snap.matched_count;
        self.search.scanned_count = snap.scanned_count;
        self.search.estimated_total = snap.estimated_total;
        self.search.started_at = None;
        self.search.last_match_at = None;
        self.search.finished_at = None;
        self.search.visual_progress = 0.0;
        self.dir.type_filter = snap.type_filter;
        self.dir.entries = snap.entries;
        self.dir.last_entries_ptr = 0;
        self.dir.load_error = None;
        self.dir.is_loading = false;
        self.pending_listing = None;
        self.pending_search_query = None;
        self.pending_search_changed = None;
    }

    pub fn dismiss_search(&mut self, always_reload: bool) {
        let was_backend = self.search.uses_backend_search(&self.nav.current_path)
            || self.search.type_filter != crate::backend::fs_ops::SearchTypeFilter::All;
        self.search.clear();
        self.nav.set_search_at_current(None);
        self.set_dir_type_filter(crate::backend::fs_ops::SearchTypeFilter::All);
        if always_reload || was_backend {
            self.needs_reload = true;
        }
    }

    pub fn visible_entries(&mut self) -> std::sync::Arc<Vec<FileEntry>> {
        let base = if self.search.active
            && (self.search.uses_backend_search(&self.nav.current_path)
                || self.search.type_filter != crate::backend::fs_ops::SearchTypeFilter::All)
        {
            std::sync::Arc::clone(&self.dir.entries)
        } else {
            self.dir.visible_entries(&self.search.query)
        };
        if let Some(ref fc) = self.file_chooser {
            let filtered: Vec<FileEntry> = base
                .iter()
                .filter(|e| fc.entry_visible(e))
                .cloned()
                .collect();
            return std::sync::Arc::new(filtered);
        }
        base
    }

    /// Arama aktifken yeni bir konuma gitmeden önce geçmişte hem mevcut klasör (normal)
    /// hem arama adımı korunacak biçimde arama anlık görüntüsünü kaydeder.
    fn push_search_step_before_leaving(&mut self) {
        if let Some(snap) = self.snapshot_active_search() {
            if self.nav.search_at_current().is_some() {
                self.nav.set_search_at_current(Some(snap));
            } else {
                let cur_dir = self.nav.current_path.clone();
                self.nav.push(cur_dir);
                self.nav.set_search_at_current(Some(snap));
            }
        }
    }

    pub fn navigate(&mut self, path: String) {
        self.active_tag_filter = None;
        self.push_search_step_before_leaving();
        self.nav.push(path);
        self.selection.clear();
        self.search.clear();
        self.panels.close_context_menu();
        self.sync_after_location_change(false);
    }

    pub fn navigate_breadcrumb(&mut self, path: String) {
        self.active_tag_filter = None;
        self.push_search_step_before_leaving();
        self.nav.navigate_breadcrumb(path);
        self.selection.clear();
        self.search.clear();
        self.panels.close_context_menu();
        self.sync_after_location_change(false);
    }

    pub fn open_tag_filter(&mut self, tag: &str) {
        if self.active_tag_filter.as_deref() == Some(tag) {
            self.active_tag_filter = None;
            self.needs_reload = true;
            return;
        }
        self.active_tag_filter = Some(tag.to_string());
        self.panels.close();
        self.selection.clear();
        self.search.clear();
        let matched = crate::backend::file_tags::paths_matching_tag(tag);
        let mut entries = Vec::with_capacity(matched.len());
        for p in matched {
            if let Ok(entry) = crate::backend::fs_ops::get_file_info(p) {
                entries.push(entry);
            }
        }
        self.dir.entries = std::sync::Arc::new(entries);
        self.dir.load_error = None;
        self.dir.is_loading = false;
        self.needs_reload = false;
        self.last_action = Some(format!(
            "Etiket filtresi: {}",
            crate::backend::file_tags::tag_label_tr(tag)
        ));
    }

    pub fn open_terminal(&mut self, path: Option<String>) {
        let target = path.unwrap_or_else(|| self.active_pane_dir());
        self.terminal.open_with_path(target);
    }

    pub fn toggle_terminal(&mut self, path: Option<String>) {
        if self.terminal.open {
            self.terminal.close();
        } else {
            let target = path.unwrap_or_else(|| self.active_pane_dir());
            self.terminal.open_with_path(target);
        }
    }

    pub fn set_action_status(&mut self, action: &str, name: &str) {
        self.last_action = Some(format!("{}: {}", action, name));
    }

    pub fn set_action_paths(&mut self, action: &str, paths: &[String]) {
        if paths.is_empty() { return; }
        let first_name = std::path::Path::new(&paths[0])
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| paths[0].clone());
        if paths.len() == 1 {
            self.last_action = Some(format!("{}: {}", action, first_name));
        } else {
            self.last_action = Some(format!("{}: {} (+{} öğe)", action, first_name, paths.len() - 1));
        }
    }

    /// Tab geçişi — mevcut tab'ın TAMAMI kaydedilir, yeni tab restore edilir
    pub fn switch_tab(&mut self, idx: usize) {
        if idx == self.tabs.active_idx || idx >= self.tabs.len() { return; }

        // ── Mevcut tab'ı kaydet ───────────────────────────────────────────
        {
            let tab = self.tabs.active_mut();
            tab.path        = self.nav.current_path.clone();
            tab.history     = self.nav.history.clone();
            tab.history_idx = self.nav.history_idx;
            tab.search_snapshots = self.nav.search_snapshots.clone();
            tab.selection   = self.selection.selected.clone();
            tab.search_query = self.search.query.clone();
            tab.entries     = Some(self.dir.entries.clone());
            tab.view_mode   = Some(self.view_mode.clone());
            tab.view_scale  = Some(self.view_scale);
            tab.media_grid_style = Some(self.media_grid_style);
            tab.sort_by     = Some(self.dir.sort_by);
            tab.sort_asc    = Some(self.dir.sort_asc);
            tab.update_label();
        }

        // ── Yeni tab'a geç ────────────────────────────────────────────────
        self.search.cancel_bg_search();
        self.tabs.switch_to(idx);
        self.tab_just_switched = true;

        // ── Yeni tab'ın state'ini restore et ─────────────────────────────
        let mut had_cached_entries = false;
        {
            let tab = self.tabs.active();
            self.nav.current_path = tab.path.clone();
            self.nav.history      = tab.history.clone();
            self.nav.history_idx  = tab.history_idx;
            self.nav.search_snapshots = tab.search_snapshots.clone();
            self.selection.selected = tab.selection.clone();
            self.search.query     = tab.search_query.clone();
            self.search.active    = !tab.search_query.is_empty();

            if let Some(sb) = tab.sort_by {
                self.dir.sort_by = sb;
            } else {
                self.dir.sort_by = SortBy::Name;
            }
            if let Some(sa) = tab.sort_asc {
                self.dir.sort_asc = sa;
            } else {
                self.dir.sort_asc = true;
            }

            let path_clean = tab.path.trim_end_matches('/');
            let key = if path_clean.is_empty() { "/" } else { path_clean };

            if let Some(ref vm) = tab.view_mode {
                self.view_mode = vm.clone();
            } else if self.file_chooser.is_some() {
                self.view_mode = PerfSettings::parse_view_mode_str(&self.perf_settings.chooser_view_mode);
            } else if let Some(saved_mode) = self.dir_view_modes.get(key) {
                match saved_mode.as_str() {
                    "list" => self.view_mode = ViewMode::List,
                    "grid" => self.view_mode = ViewMode::Grid,
                    "compact" => self.view_mode = ViewMode::Compact,
                    "columns" => self.view_mode = ViewMode::Columns,
                    _ => {}
                }
            }

            if let Some(vs) = tab.view_scale {
                self.view_scale = vs;
            } else if self.file_chooser.is_some() {
                self.view_scale = self.perf_settings.chooser_view_scale.clamp(MIN_VIEW_SCALE, 2.0);
            } else if let Some(&saved_scale) = self.dir_view_scales.get(key) {
                self.view_scale = saved_scale;
            } else {
                self.view_scale = crate::theme::load_saved_view_scale().unwrap_or(1.0);
            }

            if let Some(mgs) = tab.media_grid_style {
                self.media_grid_style = mgs;
            }

            if let Some(ref cached) = tab.entries {
                self.dir.entries = cached.clone();
                self.dir.is_loading = false;
                had_cached_entries = true;
            }
        }

        if !had_cached_entries && !is_virtual_location(&self.nav.current_path) {
            self.needs_reload = true;
        }
        self.sync_after_location_change(had_cached_entries);
    }

    pub fn open_in_new_tab(&mut self, path: String) {
        // 1. Mevcut tab'ın state'ini kaydet
        {
            let tab = self.tabs.active_mut();
            tab.path        = self.nav.current_path.clone();
            tab.history     = self.nav.history.clone();
            tab.history_idx = self.nav.history_idx;
            tab.search_snapshots = self.nav.search_snapshots.clone();
            tab.selection   = self.selection.selected.clone();
            tab.search_query = self.search.query.clone();
            tab.entries     = Some(self.dir.entries.clone());
            tab.view_mode   = Some(self.view_mode.clone());
            tab.view_scale  = Some(self.view_scale);
            tab.media_grid_style = Some(self.media_grid_style);
            tab.sort_by     = Some(self.dir.sort_by);
            tab.sort_asc    = Some(self.dir.sort_asc);
            tab.update_label();
        }

        // 2. Yeni tab'ı ekle ve ona geç
        self.search.cancel_bg_search();
        self.tabs.new_tab(path.clone());
        let new_idx = self.tabs.active_idx;
        self.tabs.switch_to(new_idx);

        // 3. Yeni tab'ın state'ini aktif navigation'a yükle
        {
            let tab = self.tabs.active();
            self.nav.current_path = tab.path.clone();
            self.nav.history      = tab.history.clone();
            self.nav.history_idx  = tab.history_idx;
            self.nav.search_snapshots = tab.search_snapshots.clone();
            self.selection.selected = tab.selection.clone();
            self.search.query     = tab.search_query.clone();
            self.search.active    = !tab.search_query.is_empty();
            self.dir.sort_by      = SortBy::Name;
            self.dir.sort_asc     = true;
        }

        self.apply_dir_view_settings(&path);
        self.tabs.active_mut().view_mode = Some(self.view_mode.clone());
        self.tabs.active_mut().view_scale = Some(self.view_scale);
        self.tabs.active_mut().media_grid_style = Some(self.media_grid_style);

        self.needs_reload = true;
        self.sync_terminal_cwd();
    }

    /// Yeni bir sekmeyi en sağda (listenin en sonunda) açar ve ona geçer
    pub fn open_in_new_tab_at_end(&mut self, path: String) {
        // Çift sekme koruması: En sağdaki sekme zaten bu yolu gösteriyorsa mükerrer sekme açma
        if let Some(last_tab) = self.tabs.tabs.last() {
            if last_tab.path == path {
                let last_idx = self.tabs.tabs.len() - 1;
                self.tabs.switch_to(last_idx);
                self.needs_reload = true;
                return;
            }
        }

        // 1. Mevcut tab'ın state'ini kaydet
        {
            let tab = self.tabs.active_mut();
            tab.path        = self.nav.current_path.clone();
            tab.history     = self.nav.history.clone();
            tab.history_idx = self.nav.history_idx;
            tab.search_snapshots = self.nav.search_snapshots.clone();
            tab.selection   = self.selection.selected.clone();
            tab.search_query = self.search.query.clone();
            tab.entries     = Some(self.dir.entries.clone());
            tab.view_mode   = Some(self.view_mode.clone());
            tab.view_scale  = Some(self.view_scale);
            tab.media_grid_style = Some(self.media_grid_style);
            tab.sort_by     = Some(self.dir.sort_by);
            tab.sort_asc    = Some(self.dir.sort_asc);
            tab.update_label();
        }

        // 2. Yeni tab'ı en sağa (listenin sonuna) ekle ve ona geç
        self.tabs.new_tab_at_end(path.clone());
        let new_idx = self.tabs.active_idx;
        self.tabs.switch_to(new_idx);

        // 3. Yeni tab'ın state'ini aktif navigation'a yükle
        {
            let tab = self.tabs.active();
            self.nav.current_path = tab.path.clone();
            self.nav.history      = tab.history.clone();
            self.nav.history_idx  = tab.history_idx;
            self.nav.search_snapshots = tab.search_snapshots.clone();
            self.selection.selected = tab.selection.clone();
            self.search.query     = tab.search_query.clone();
            self.search.active    = !tab.search_query.is_empty();
            self.dir.sort_by      = SortBy::Name;
            self.dir.sort_asc     = true;
        }

        self.apply_dir_view_settings(&path);
        self.tabs.active_mut().view_mode = Some(self.view_mode.clone());
        self.tabs.active_mut().view_scale = Some(self.view_scale);
        self.tabs.active_mut().media_grid_style = Some(self.media_grid_style);

        self.needs_reload = true;
        self.sync_terminal_cwd();
    }

    pub fn close_current_tab(&mut self) {
        let idx = self.tabs.active_idx;
        if self.tabs.len() <= 1 { return; }
        self.tabs.close_tab(idx);
        let path = self.tabs.active().path.clone();
        self.nav.current_path = path;

        {
            let tab = self.tabs.active();
            self.nav.history      = tab.history.clone();
            self.nav.history_idx  = tab.history_idx;
            self.selection.selected = tab.selection.clone();
            self.search.query     = tab.search_query.clone();
            self.search.active    = !tab.search_query.is_empty();

            if let Some(sb) = tab.sort_by {
                self.dir.sort_by = sb;
            } else {
                self.dir.sort_by = SortBy::Name;
            }
            if let Some(sa) = tab.sort_asc {
                self.dir.sort_asc = sa;
            } else {
                self.dir.sort_asc = true;
            }

            let path_clean = tab.path.trim_end_matches('/');
            let key = if path_clean.is_empty() { "/" } else { path_clean };

            if let Some(ref vm) = tab.view_mode {
                self.view_mode = vm.clone();
            } else if self.file_chooser.is_some() {
                self.view_mode = PerfSettings::parse_view_mode_str(&self.perf_settings.chooser_view_mode);
            } else if let Some(saved_mode) = self.dir_view_modes.get(key) {
                match saved_mode.as_str() {
                    "list" => self.view_mode = ViewMode::List,
                    "grid" => self.view_mode = ViewMode::Grid,
                    "compact" => self.view_mode = ViewMode::Compact,
                    "columns" => self.view_mode = ViewMode::Columns,
                    _ => {}
                }
            }

            if let Some(vs) = tab.view_scale {
                self.view_scale = vs;
            } else if self.file_chooser.is_some() {
                self.view_scale = self.perf_settings.chooser_view_scale.clamp(MIN_VIEW_SCALE, 2.0);
            } else if let Some(&saved_scale) = self.dir_view_scales.get(key) {
                self.view_scale = saved_scale;
            } else {
                self.view_scale = crate::theme::load_saved_view_scale().unwrap_or(1.0);
            }

            if let Some(mgs) = tab.media_grid_style {
                self.media_grid_style = mgs;
            }

            if let Some(ref cached) = tab.entries {
                self.dir.entries = cached.clone();
                self.dir.is_loading = false;
            }
        }

        self.needs_reload = true;
        self.sync_terminal_cwd();
    }

    pub fn can_go_back(&self) -> bool {
        self.nav.can_go_back() || (self.search.active && !is_virtual_location(&self.nav.current_path))
    }

    pub fn go_back(&mut self) {
        // Arama görünümündeyken Geri:
        // Önce içinde bulunduğumuz klasörün normal (aramasız) haline dön!
        if self.search.active && !is_virtual_location(&self.nav.current_path) {
            let prev_is_plain_same_dir = self.nav.can_go_back() && {
                let prev_idx = self.nav.history_idx - 1;
                let prev_path = self.nav.history[prev_idx].trim_end_matches('/');
                let cur_path = self.nav.current_path.trim_end_matches('/');
                let prev_has_search = self.nav.search_snapshots.get(prev_idx).and_then(|s| s.as_ref()).is_some();
                prev_path == cur_path && !prev_has_search
            };
            if prev_is_plain_same_dir {
                if let Some(snap) = self.snapshot_active_search() {
                    self.nav.set_search_at_current(Some(snap));
                }
                if self.nav.go_back().is_some() {
                    self.selection.clear();
                    self.panels.close_context_menu();
                    self.search.clear();
                    self.sync_after_location_change(false);
                }
                return;
            }
            if let Some(snap) = self.snapshot_active_search() {
                let cur_dir = self.nav.current_path.clone();
                self.nav.sync_search_slots();
                self.nav.set_search_at_current(None);
                self.nav.push(cur_dir);
                self.nav.set_search_at_current(Some(snap));
                self.nav.go_back();
                self.selection.clear();
                self.panels.close_context_menu();
                self.search.clear();
                self.sync_after_location_change(false);
                return;
            }
        }

        if !self.nav.can_go_back() {
            return;
        }
        if let Some(snap) = self.snapshot_active_search() {
            self.nav.set_search_at_current(Some(snap));
        }
        if self.nav.go_back().is_some() {
            self.selection.clear();
            self.panels.close_context_menu();
            if let Some(snap) = self.nav.search_at_current().cloned() {
                self.restore_search_snapshot(snap);
                self.sync_after_location_change(true);
            } else {
                self.search.clear();
                self.sync_after_location_change(false);
            }
        }
    }

    pub fn go_forward(&mut self) {
        if !self.nav.can_go_forward() {
            return;
        }
        if let Some(snap) = self.snapshot_active_search() {
            self.nav.set_search_at_current(Some(snap));
        }
        if self.nav.go_forward().is_some() {
            self.selection.clear();
            self.panels.close_context_menu();
            if let Some(snap) = self.nav.search_at_current().cloned() {
                self.restore_search_snapshot(snap);
                self.sync_after_location_change(true);
            } else {
                self.search.clear();
                self.sync_after_location_change(false);
            }
        }
    }

    pub fn go_up(&mut self) {
        if self.nav.go_up().is_some() {
            self.selection.clear();
            self.search.clear();
            self.panels.close_context_menu();
            self.sync_after_location_change(false);
        }
    }

    pub fn refresh(&mut self) {
        if let Some(tag) = self.active_tag_filter.clone() {
            self.active_tag_filter = None;
            self.open_tag_filter(&tag);
            return;
        }
        self.needs_reload = true;
    }

    /// Kullanıcının açıkça başlattığı sayfa yenileme (F5 / Yenile butonu) — yeni klasör yer tutucularını da temizleyip resmi sıralamaya sokar.
    pub fn manual_refresh(&mut self) {
        self.dir.clear_pinned_slots();
        if let Some(ref mut rp) = self.right_pane {
            rp.dir.clear_pinned_slots();
        }
        self.refresh();
    }

    // ── Pending async results → state'e uygula ────────────────────────────────

    pub fn apply_pending(&mut self) {
        if let Some(listing) = self.pending_listing.take() {
            if self.search.active
                && (self.search.uses_backend_search(&self.nav.current_path)
                    || self.search.type_filter != crate::backend::fs_ops::SearchTypeFilter::All)
            {
                return;
            }
            let path_clean = listing.path.trim_end_matches('/');
            let key = if path_clean.is_empty() { "/" } else { path_clean };

            // Per-folder view mode memory:
            // 1. Kullanıcı bu klasör için daha önce bir ayar seçtiyse onu hatırla
            // 2. Yoksa akıllı otomatik geçiş: az dosya (<= 25) Grid, çok dosya (> 25) List view!
            if let Some(saved_mode) = self.dir_view_modes.get(key) {
                match saved_mode.as_str() {
                    "list" => self.view_mode = ViewMode::List,
                    "grid" => self.view_mode = ViewMode::Grid,
                    "compact" => self.view_mode = ViewMode::Compact,
                    "columns" => self.view_mode = ViewMode::Columns,
                    _ => {}
                }
            } else {
                if listing.entries.len() > 25 {
                    self.view_mode = ViewMode::List;
                } else {
                    self.view_mode = ViewMode::Grid;
                }
            }
            self.tabs.active_mut().view_mode = Some(self.view_mode.clone());

            if let Some(&scale) = self.dir_view_scales.get(key) {
                self.view_scale = scale;
                self.tabs.active_mut().view_scale = Some(scale);
            }

            self.dir.load_listing(listing);

            // Mevcut dizinde artık var olmayan dosyaları seçimden ve panellerden temizle
            let current_existing_paths: std::collections::HashSet<String> = self.dir.entries.iter().map(|e| e.path.clone()).collect();
            self.selection.selected.retain(|p| current_existing_paths.contains(p));

            // Eğer önizleme önbelleğinde silinen dosyalar varsa veya hata kaydı olup artık diskte var olanlar varsa temizle
            self.preview_cache.retain(|p, res| {
                if !std::path::Path::new(p).exists() {
                    false
                } else if res.is_err() {
                    false // Dosya artık diskte var, eski hatayı temizle ki bir dahaki seçimde yeniden yüklensin
                } else {
                    true
                }
            });

            if let Some(pending) = self.pending_select_paths.take() {
                self.selection.select_many(&pending);
            }
        }
        if let Some(err) = self.pending_error.take() {
            self.dir.is_loading = false;
            self.dir.load_error = Some(err);
        }
    }

    /// Önizleme önbelleğine bellek/adet bütçesini koruyarak kayıt ekler (maks 24 kayıt ve 64 MB ham RGBA).
    pub fn insert_preview_cache(
        &mut self,
        path: String,
        result: Result<crate::backend::preview::FilePreview, String>,
    ) {
        const MAX_PREVIEW_ENTRIES: usize = 24;
        const MAX_PREVIEW_RGBA_BYTES: usize = 64 * 1024 * 1024;

        let rgba_bytes = |res: &Result<crate::backend::preview::FilePreview, String>| -> usize {
            res.as_ref()
                .ok()
                .and_then(|p| p.image_rgba.as_ref().map(|(buf, _, _)| buf.len()))
                .unwrap_or(0)
        };

        self.preview_cache.remove(&path);
        let new_bytes = rgba_bytes(&result);

        let mut total_bytes: usize = self.preview_cache.values().map(rgba_bytes).sum();
        while self.preview_cache.len() >= MAX_PREVIEW_ENTRIES
            || (new_bytes > 0 && total_bytes + new_bytes > MAX_PREVIEW_RGBA_BYTES && !self.preview_cache.is_empty())
        {
            // Önce yüksek bellek kaplayan görsel buffer'larını boşalt, yoksa sıradan çıkar
            let heavy_key = self
                .preview_cache
                .iter()
                .filter(|(_, v)| rgba_bytes(v) > 0)
                .max_by_key(|(_, v)| rgba_bytes(v))
                .map(|(k, _)| k.clone())
                .or_else(|| self.preview_cache.keys().next().cloned());

            if let Some(k) = heavy_key {
                if let Some(removed) = self.preview_cache.remove(&k) {
                    total_bytes = total_bytes.saturating_sub(rgba_bytes(&removed));
                }
            } else {
                break;
            }
        }

        self.preview_cache.insert(path, result);
    }

    pub fn set_view_mode_for_current_dir(&mut self, mode: ViewMode) {
        self.view_mode = mode.clone();
        self.tabs.active_mut().view_mode = Some(mode.clone());
        let mode_str = PerfSettings::view_mode_to_str(&mode);
        if self.is_independent_chooser() {
            self.perf_settings.chooser_view_mode = mode_str.to_string();
            self.save_perf_settings();
            return;
        }
        let path_clean = self.nav.current_path.trim_end_matches('/');
        let key = if path_clean.is_empty() { "/" } else { path_clean };
        self.dir_view_modes.insert(key.to_string(), mode_str.to_string());
        crate::theme::save_dir_view_mode(key, mode_str);
    }

    pub fn set_media_grid_style(&mut self, style: MediaGridStyle) {
        self.media_grid_style = style;
        self.tabs.active_mut().media_grid_style = Some(style);
        if self.file_chooser.is_some() {
            self.perf_settings.chooser_media_grid_style = PerfSettings::media_grid_style_to_str(style).to_string();
            self.save_perf_settings();
        } else {
            crate::theme::save_media_grid_style(style);
        }
    }

    pub fn set_view_scale_for_current_dir(&mut self, scale: f32) {
        let clamped = scale.clamp(MIN_VIEW_SCALE, MAX_VIEW_SCALE);
        self.view_scale = clamped;
        self.tabs.active_mut().view_scale = Some(clamped);
        if self.is_independent_chooser() {
            self.perf_settings.chooser_view_scale = clamped.clamp(MIN_VIEW_SCALE, 2.0);
            self.save_perf_settings();
            return;
        }
        let path_clean = self.nav.current_path.trim_end_matches('/');
        let key = if path_clean.is_empty() { "/" } else { path_clean };
        self.dir_view_scales.insert(key.to_string(), clamped);
        crate::theme::save_dir_view_scale(key, clamped);
    }

    pub fn select_paths_and_queue(&mut self, paths: Vec<String>) {
        if paths.is_empty() { return; }
        let now = std::time::Instant::now();
        for p in &paths {
            self.restored_highlights.insert(p.clone(), now);
        }
        self.selection.select_many(&paths);
        self.pending_select_paths = Some(paths);
    }

    /// Dosya yeni geri getirildiğinde (Undo) veya yapıştırıldığında parıldama/parıltı efekti (0.0..1.0)
    pub fn get_highlight_pulse(&self, path: &str) -> Option<f32> {
        if let Some(instant) = self.restored_highlights.get(path) {
            let elapsed = instant.elapsed().as_secs_f32();
            if elapsed < 2.5 {
                let decay = 1.0 - (elapsed / 2.5);
                let wave = (elapsed * 8.0).sin().abs();
                return Some(decay * (0.35 + 0.65 * wave));
            }
        }
        None
    }

    pub fn duplicate_selected(&mut self) {
        let sources = self.selected_paths();
        if sources.is_empty() { return; }
        let mut undos = Vec::new();
        let mut new_targets = Vec::new();
        for src in &sources {
            let src_path = std::path::Path::new(src);
            if !src_path.exists() { continue; }
            let fname = match src_path.file_name() {
                Some(n) => n.to_string_lossy().to_string(),
                None => continue,
            };
            let parent = src_path.parent().unwrap_or_else(|| std::path::Path::new("/"));
            let resolved = crate::backend::clipboard::resolve_conflict(parent, &fname);
            let resolved_str = resolved.to_string_lossy().to_string();
            if let Ok(Some(action)) = execute_transfer_item(src, &resolved_str, true, ConflictChoice::Replace) {
                undos.push(action);
                new_targets.push(resolved_str);
            }
        }
        if !undos.is_empty() {
            let count = new_targets.len();
            let _ = crate::backend::clipboard::push_undo_batch(undos);
            self.refresh();
            self.select_paths_and_queue(new_targets);
            self.notify.success(format!("{} öğe çoğaltıldı", count));
        }
    }

    // ── Selection helpers ─────────────────────────────────────────────────────

    pub fn selected_entries(&self) -> Vec<FileEntry> {
        self.dir.entries.iter().enumerate()
            .filter(|(idx, e)| self.selection.is_selected_at(&e.path, *idx))
            .map(|(_, e)| e.clone())
            .collect()
    }

    pub fn selected_files_size(&self) -> u64 {
        if self.selection.count() == 0 {
            return 0;
        }
        let mut sum = 0u64;
        let paths = self.selection.all_paths(&self.dir.entries);
        for p in &paths {
            if let Some(e) = self.dir.entries.iter().find(|e| &e.path == p) {
                if !e.is_dir {
                    sum += e.size;
                } else if let Some(&sz) = self.du_sizes.get(&e.path) {
                    sum += sz;
                } else if let Some(sz) = crate::backend::du_cache::get_cached_size(&e.path) {
                    sum += sz;
                } else if let Some(sz) = crate::backend::du_cache::get_dir_shallow_size(&e.path) {
                    sum += sz;
                }
            }
        }
        sum
    }

    pub fn selected_paths(&self) -> Vec<String> {
        let p = self.selection.all_paths(&self.dir.entries);
        if p.is_empty() {
            if let Some(ref last) = self.selection.last_clicked {
                return vec![last.clone()];
            }
        }
        p
    }

    /// Karşılaştırma (Diff) için 2 aday dosya yolu döner:
    /// önce aktif paneldeki >= 2 seçili dosya, yoksa Dual Pane'deki sol+sağ seçimler.
    pub fn diff_pair_candidates(&self) -> Option<(String, String)> {
        let sel = self.selected_paths();
        let files: Vec<String> = sel
            .into_iter()
            .filter(|p| !std::path::Path::new(p).is_dir())
            .collect();
        if files.len() >= 2 {
            return Some((files[0].clone(), files[1].clone()));
        }
        if files.len() == 1 && self.dual_pane {
            if let Some(ref rp) = self.right_pane {
                let other_sel = rp
                    .selection
                    .last_clicked
                    .clone()
                    .or_else(|| rp.selection.all_paths(&rp.dir.entries).into_iter().next());
                if let Some(other) = other_sel {
                    if !std::path::Path::new(&other).is_dir() && other != files[0] {
                        return Some((files[0].clone(), other));
                    }
                }
            }
        }
        None
    }

    pub fn navigate_media_sibling(&mut self, next: bool) -> Option<String> {
        let is_media_ext = |p: &str| {
            let ext = std::path::Path::new(p)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            matches!(ext.as_str(), "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "wmv" | "m4v" | "mp3" | "flac" | "wav" | "ogg" | "m4a" | "aac")
        };

        let media_files: Vec<String> = self.dir.entries.iter()
            .filter(|e| !e.is_dir && is_media_ext(&e.path))
            .map(|e| e.path.clone())
            .collect();

        if media_files.is_empty() {
            return None;
        }

        let cur_target = self.media_player.current_path.clone()
            .or_else(|| self.selected_paths().first().cloned());

        let cur_idx = cur_target.and_then(|cp| media_files.iter().position(|p| *p == cp));
        let next_idx = match cur_idx {
            Some(idx) => {
                if next {
                    (idx + 1) % media_files.len()
                } else {
                    if idx == 0 { media_files.len() - 1 } else { idx - 1 }
                }
            }
            None => 0,
        };

        let target_path = media_files[next_idx].clone();
        self.selection.select_only(target_path.clone());
        let is_video = !matches!(
            std::path::Path::new(&target_path).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str(),
            "mp3" | "flac" | "wav" | "ogg" | "m4a" | "aac"
        );
        let cached_dur = self.preview_cache.get(&target_path)
            .and_then(|r| r.as_ref().ok())
            .map(|p| crate::ui::preview_panel::parse_duration_seconds(p.media_info.as_ref()))
            .unwrap_or(0.0);
        self.media_player.play_at(target_path.clone(), is_video, 0.0, cached_dur);
        Some(target_path)
    }

    pub fn rename_initial_selection_chars(name: &str, is_dir: bool) -> usize {
        let total_chars = name.chars().count();
        if is_dir {
            return total_chars;
        }
        if let Some(dot_byte) = name.rfind('.') {
            let char_before_dot = name[..dot_byte].chars().count();
            if char_before_dot > 0 {
                return char_before_dot;
            }
        }
        total_chars
    }

    pub fn start_rename(&mut self, path: &str) {
        let name = std::path::Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        self.rename_target = Some(path.to_string());
        self.rename_buf    = name;
        self.rename_just_started = true;
        self.rename_seq = self.rename_seq.wrapping_add(1);
    }

    pub fn cancel_rename(&mut self) {
        self.rename_target = None;
        self.rename_buf.clear();
        self.rename_just_started = false;
    }

    pub fn commit_rename(&mut self) {
        if let Some(ref old_path) = self.rename_target.clone() {
            let new_name = self.rename_buf.trim().to_string();
            if new_name.is_empty() || new_name == "." || new_name == ".." || new_name.contains('/') {
                if !new_name.is_empty() {
                    self.notify.error("Geçersiz dosya/klasör adı".into());
                }
                self.cancel_rename();
                return;
            }
            let new_path = if old_path.starts_with("adb://") {
                let parent = std::path::Path::new(old_path)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                format!("{}/{}", parent.trim_end_matches('/'), new_name)
            } else {
                std::path::Path::new(old_path)
                    .parent()
                    .map(|p| p.join(&new_name).to_string_lossy().to_string())
                    .unwrap_or_else(|| format!("/{}", new_name))
            };
            if new_path != *old_path {
                let ok = if old_path.starts_with("adb://") {
                    if let (Some((serial, old_dev_p)), Some((_, new_dev_p))) = (
                        crate::backend::adb::parse_adb_path(old_path),
                        crate::backend::adb::parse_adb_path(&new_path),
                    ) {
                        if let Err(e) = crate::backend::adb::adb_rename(&serial, &old_dev_p, &new_dev_p) {
                            self.notify.error(format!("ADB yeniden adlandırma hatası: {}", e));
                            false
                        } else {
                            true
                        }
                    } else {
                        false
                    }
                } else if let Err(_e) = crate::backend::clipboard::tracked_rename(old_path.clone(), new_path.clone()) {
                    if let Err(e2) = crate::backend::fs_ops::rename_item(old_path.clone(), new_path.clone()) {
                        self.notify.error(format!("Yeniden adlandırma hatası: {}", e2));
                        false
                    } else {
                        true
                    }
                } else {
                    true
                };

                if ok {
                    for entry in std::sync::Arc::make_mut(&mut self.dir.entries) {
                        if entry.path == *old_path {
                            entry.path = new_path.clone();
                            entry.name = new_name.clone();
                            if !entry.is_dir {
                                entry.extension = std::path::Path::new(&new_name)
                                    .extension()
                                    .map(|e| e.to_string_lossy().to_string())
                                    .unwrap_or_default();
                            }
                            break;
                        }
                    }
                    self.dir.rename_pinned_entry(old_path, &new_path);
                    self.dir.last_entries_ptr = 0;
                    self.selection.select_only(new_path.clone());
                    if self.active_preview_path.as_deref() == Some(old_path.as_str()) {
                        self.active_preview_path = Some(new_path);
                    }
                    self.refresh();
                }
            }
        }
        self.cancel_rename();
    }

    pub fn drop_files_into_dir(&mut self, dest_dir: String) {
        if self.drag.sources.is_empty() {
            return;
        }
        let sources = self.drag.sources.clone();
        let copy = self.drag.copy_mode;
        self.drag.cancel();
        self.start_transfer_drag(sources, dest_dir, copy);
    }

    pub fn start_transfer_drag(&mut self, sources: Vec<String>, dest_dir: String, copy: bool) {
        self.start_transfer_ex(sources, dest_dir, copy, true);
    }

    pub fn start_transfer(&mut self, sources: Vec<String>, dest_dir: String, copy: bool) {
        self.start_transfer_ex(sources, dest_dir, copy, false);
    }

    pub fn start_transfer_ex(&mut self, sources: Vec<String>, dest_dir: String, copy: bool, is_drag: bool) {
        if sources.is_empty() { return; }

        let dest_is_adb = dest_dir.starts_with("adb://");
        let any_src_adb = sources.iter().any(|s| s.starts_with("adb://"));

        // ADB Transfer Handler — tamamen arka plan iş parçacığında çalışır, UI asla donmaz!
        if dest_is_adb || any_src_adb {
            self.notify.info(format!("{} öğe arka planda aktarılıyor…", sources.len()));
            self.pending_transfer = Some(TransferRequest {
                sources,
                dest_dir,
                copy,
                target_paths: None,
            });
            return;
        }

        // Yerel transfer çakışma kontrolü
        let mut conflicts = Vec::new();
        let mut direct_sources = Vec::new();
        let mut direct_targets = Vec::new();

        for src in &sources {
            let src_path = std::path::Path::new(src);
            if !src_path.exists() { continue; }
            let fname = match src_path.file_name() {
                Some(n) => n.to_string_lossy().to_string(),
                None => continue,
            };
            let dst = format!("{}/{}", dest_dir.trim_end_matches('/'), fname);
            let dst_path = std::path::Path::new(&dst);

            if dst_path.starts_with(src_path) && src != &dst {
                // Klasörü kendi alt klasörüne taşımayı engelle; kullanıcıya net mesaj ver
                self.notify.warning("Bir klasör kendi alt klasörüne aktarılamaz".to_string());
                continue;
            }

            let is_same_file = src == &dst || (dst_path.exists() && match (src_path.canonicalize(), dst_path.canonicalize()) {
                (Ok(s), Ok(d)) => s == d,
                _ => false,
            });

            // Sürükle-bırak ile aynı klasöre geri bırakma kesinlikle no-op (dosya çoğaltılmaz, pencere açılmaz)
            if is_same_file && is_drag {
                continue;
            }

            // Eğer hedef dosya zaten varsa (veya Paste ile aynı dosyaya yapıştırılıyorsa)
            // ASLA sessizce (2) yapma! Mutlaka çakışma penceresi aç ve kullanıcıya sor!
            if dst_path.exists() || is_same_file {
                let (src_sz, src_mod, is_dir) = get_file_summary(src);
                let (dst_sz, dst_mod, _) = get_file_summary(&dst);
                conflicts.push(ConflictItem {
                    src_path: src.clone(),
                    dest_path: dst,
                    is_copy: copy,
                    is_dir,
                    src_size: src_sz,
                    dest_size: dst_sz,
                    src_modified: src_mod,
                    dest_modified: dst_mod,
                    extract_archive_on_resolve: false,
                });
            } else {
                direct_sources.push(src.clone());
                direct_targets.push(dst);
            }
        }

        if !conflicts.is_empty() {
            self.conflict_dialog = Some(ConflictDialogState {
                queue: conflicts,
                current_idx: 0,
                apply_to_all: false,
                policy_file: None,
                policy_dir: None,
                completed_undo_actions: Vec::new(),
                dest_dir: dest_dir.clone(),
            });
            if !direct_sources.is_empty() {
                self.pending_transfer = Some(TransferRequest {
                    sources: direct_sources,
                    dest_dir,
                    copy,
                    target_paths: Some(direct_targets),
                });
            }
        } else if !direct_sources.is_empty() {
            // Çakışma yok: Dosyaları arka planda aktar ve sağ alttan yüzdeli bildirim göster
            self.notify.update_progress("file_transfer", format!("{} öğe aktarılıyor…", direct_sources.len()), 0.0);
            self.pending_transfer = Some(TransferRequest {
                sources: direct_sources,
                dest_dir,
                copy,
                target_paths: Some(direct_targets),
            });
        }
    }

    pub fn resolve_current_conflict(&mut self, choice: ConflictChoice) {
        let Some(mut diag) = self.conflict_dialog.take() else { return; };
        if diag.current_idx >= diag.queue.len() {
            if !diag.completed_undo_actions.is_empty() {
                let _ = crate::backend::clipboard::push_undo_batch(diag.completed_undo_actions);
            }
            self.refresh();
            return;
        }

        let is_dir = diag.queue[diag.current_idx].is_dir;

        if diag.apply_to_all {
            if is_dir {
                diag.policy_dir = Some(choice);
            } else {
                diag.policy_file = Some(choice);
            }

            let remaining_slice = diag.queue[diag.current_idx..].to_vec();
            for item in remaining_slice {
                let ch = if item.is_dir {
                    diag.policy_dir.unwrap_or(choice)
                } else {
                    diag.policy_file.unwrap_or(choice)
                };

                if item.extract_archive_on_resolve && ch != ConflictChoice::Skip {
                    let out_dir = if ch == ConflictChoice::KeepBoth {
                        let parent = std::path::Path::new(&item.dest_path).parent().unwrap_or_else(|| std::path::Path::new("/"));
                        let name = std::path::Path::new(&item.dest_path).file_name().and_then(|n| n.to_str()).unwrap_or("folder");
                        crate::backend::clipboard::resolve_conflict(parent, name).to_string_lossy().to_string()
                    } else {
                        let _ = std::fs::remove_dir_all(&item.dest_path);
                        item.dest_path.clone()
                    };
                    let src_c = item.src_path.clone();
                    std::thread::spawn(move || {
                        std::fs::create_dir_all(&out_dir).ok();
                        let ext = std::path::Path::new(&src_c).extension().map(|e| e.to_str().unwrap_or("").to_lowercase()).unwrap_or_default();
                        let _ = match ext.as_str() {
                            "zip" => std::process::Command::new("unzip").args(["-q", &src_c, "-d", &out_dir]).status(),
                            "gz" | "tgz" | "bz2" | "xz" | "zst" | "tar" => std::process::Command::new("tar").args(["xf", &src_c, "-C", &out_dir]).status(),
                            _ => std::process::Command::new("7z").args(["x", &src_c, &format!("-o{}", out_dir), "-y"]).status(),
                        };
                    });
                } else {
                    match execute_transfer_item(&item.src_path, &item.dest_path, item.is_copy, ch) {
                        Ok(Some(action)) => diag.completed_undo_actions.push(action),
                        Ok(None) => {}
                        Err(err) => self.notify.error(format!("Aktarım hatası: {}", err)),
                    }
                }
            }

            let total_completed = diag.completed_undo_actions.len();
            let dest_dir = diag.dest_dir.clone();
            let mut target_paths = Vec::new();
            for a in &diag.completed_undo_actions {
                a.collect_targets(&mut target_paths);
            }
            if !diag.completed_undo_actions.is_empty() {
                let _ = crate::backend::clipboard::push_undo_batch(diag.completed_undo_actions);
            }
            self.refresh();
            if self.nav.current_path.trim_end_matches('/') == dest_dir.trim_end_matches('/') {
                if !target_paths.is_empty() {
                    self.select_paths_and_queue(target_paths);
                }
            }
            if total_completed > 0 {
                let dest_name = std::path::Path::new(&dest_dir)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| dest_dir.clone());
                self.notify.success(format!("{} öğe başarıyla aktarıldı ({})", total_completed, dest_name));
            } else {
                self.notify.info("İşlem tamamlandı (aktarılan öğe yok)".into());
            }
        } else {
            let item = diag.queue[diag.current_idx].clone();

            if item.extract_archive_on_resolve && choice != ConflictChoice::Skip {
                let out_dir = if choice == ConflictChoice::KeepBoth {
                    let parent = std::path::Path::new(&item.dest_path).parent().unwrap_or_else(|| std::path::Path::new("/"));
                    let name = std::path::Path::new(&item.dest_path).file_name().and_then(|n| n.to_str()).unwrap_or("folder");
                    crate::backend::clipboard::resolve_conflict(parent, name).to_string_lossy().to_string()
                } else {
                    let _ = std::fs::remove_dir_all(&item.dest_path);
                    item.dest_path.clone()
                };
                let src_c = item.src_path.clone();
                std::thread::spawn(move || {
                    std::fs::create_dir_all(&out_dir).ok();
                    let ext = std::path::Path::new(&src_c).extension().map(|e| e.to_str().unwrap_or("").to_lowercase()).unwrap_or_default();
                    let _ = match ext.as_str() {
                        "zip" => std::process::Command::new("unzip").args(["-q", &src_c, "-d", &out_dir]).status(),
                        "gz" | "tgz" | "bz2" | "xz" | "zst" | "tar" => std::process::Command::new("tar").args(["xf", &src_c, "-C", &out_dir]).status(),
                        _ => std::process::Command::new("7z").args(["x", &src_c, &format!("-o{}", out_dir), "-y"]).status(),
                    };
                });
            } else {
                match execute_transfer_item(&item.src_path, &item.dest_path, item.is_copy, choice) {
                    Ok(Some(action)) => diag.completed_undo_actions.push(action),
                    Ok(None) => {}
                    Err(err) => self.notify.error(format!("Aktarım hatası: {}", err)),
                }
            }
            diag.current_idx += 1;

            if diag.current_idx >= diag.queue.len() {
                let total_completed = diag.completed_undo_actions.len();
                let dest_dir = diag.dest_dir.clone();
                let mut target_paths = Vec::new();
                for a in &diag.completed_undo_actions {
                    a.collect_targets(&mut target_paths);
                }
                if !diag.completed_undo_actions.is_empty() {
                    let _ = crate::backend::clipboard::push_undo_batch(diag.completed_undo_actions);
                }
                self.refresh();
                if self.nav.current_path.trim_end_matches('/') == dest_dir.trim_end_matches('/') {
                    if !target_paths.is_empty() {
                        self.select_paths_and_queue(target_paths);
                    }
                }
                if total_completed > 0 {
                let dest_name = std::path::Path::new(&dest_dir)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| dest_dir.clone());
                self.notify.success(format!("{} öğe başarıyla aktarıldı ({})", total_completed, dest_name));
            } else {
                self.notify.info("İşlem tamamlandı (aktarılan öğe yok)".into());
            }
            } else {
                self.conflict_dialog = Some(diag);
            }
        }
    }

    pub fn cancel_conflict_dialog(&mut self) {
        if let Some(diag) = self.conflict_dialog.take() {
            if !diag.completed_undo_actions.is_empty() {
                let _ = crate::backend::clipboard::push_undo_batch(diag.completed_undo_actions);
            }
            self.refresh();
            self.notify.info("İşlem iptal edildi".into());
        }
    }
}

fn collect_dir_conflicts_recursive(
    src_dir: &std::path::Path,
    dst_dir: &std::path::Path,
    copy: bool,
    conflicts: &mut Vec<ConflictItem>,
    direct_undos: &mut Vec<crate::backend::clipboard::UndoAction>,
    direct_count: &mut usize,
) {
    let entries = match std::fs::read_dir(src_dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let child_src = entry.path();
        let fname = entry.file_name();
        let child_dst = dst_dir.join(&fname);

        let child_src_str = child_src.to_string_lossy().to_string();
        let child_dst_str = child_dst.to_string_lossy().to_string();

        if child_dst.exists() {
            if child_src.is_dir() && child_dst.is_dir() {
                collect_dir_conflicts_recursive(&child_src, &child_dst, copy, conflicts, direct_undos, direct_count);
            } else {
                let (src_sz, src_mod, is_dir) = get_file_summary(&child_src_str);
                let (dst_sz, dst_mod, _) = get_file_summary(&child_dst_str);
                conflicts.push(ConflictItem {
                    src_path: child_src_str,
                    dest_path: child_dst_str,
                    is_copy: copy,
                    is_dir,
                    src_size: src_sz,
                    dest_size: dst_sz,
                    src_modified: src_mod,
                    dest_modified: dst_mod,
                    extract_archive_on_resolve: false,
                });
            }
        } else {
            if let Ok(Some(action)) = execute_transfer_item(&child_src_str, &child_dst_str, copy, ConflictChoice::Replace) {
                direct_undos.push(action);
                *direct_count += 1;
            }
        }
    }
}

pub fn get_file_summary(path: &str) -> (u64, String, bool) {
    let p = std::path::Path::new(path);
    let is_dir = p.is_dir();
    let meta = std::fs::metadata(path).ok();
    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified = meta.and_then(|m| m.modified().ok())
        .map(|t| {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        })
        .unwrap_or_else(|| "-".to_string());
    (size, modified, is_dir)
}

pub fn execute_transfer_item(
    src: &str,
    dst: &str,
    is_copy: bool,
    choice: ConflictChoice,
) -> Result<Option<crate::backend::clipboard::UndoAction>, String> {
    let src_path = std::path::Path::new(src);
    let dst_path = std::path::Path::new(dst);
    let is_dir = src_path.is_dir();

    let mut backed_up_path: Option<String> = None;
    let mut was_dst_dir = false;

    let target_path = match choice {
        ConflictChoice::Skip => return Ok(None),
        ConflictChoice::Replace => {
            // Check if src and target point to the exact same file on disk
            let is_same_file = src == dst || (dst_path.exists() && match (src_path.canonicalize(), dst_path.canonicalize()) {
                (Ok(s), Ok(d)) => s == d,
                _ => false,
            });

            if is_same_file {
                if is_copy {
                    // Copying a file onto itself with "Replace" is a no-op!
                    // Do NOT run std::fs::copy(src, dst) because it truncates the file to 0 bytes!
                    // Return Ok(None) so no truncation happens and undo doesn't delete it!
                    return Ok(None);
                } else {
                    // Moving a file onto itself is also a no-op
                    return Ok(None);
                }
            }

            if dst_path.exists() {
                was_dst_dir = dst_path.is_dir();
                match crate::backend::clipboard::backup_overwritten_item(dst_path) {
                    Ok(backup_target) => {
                        backed_up_path = Some(backup_target.to_string_lossy().to_string());
                    }
                    Err(e) => {
                        // Eğer yedekleme bir şekilde başarısız olduysa eskisini kaldır ki işlem tıkanmasın
                        eprintln!("[arch-explorer] Backup warning: {}", e);
                        if dst_path.is_dir() {
                            let _ = std::fs::remove_dir_all(dst_path);
                        } else {
                            let _ = std::fs::remove_file(dst_path);
                        }
                    }
                }
            }
            dst_path.to_path_buf()
        }
        ConflictChoice::KeepBoth => {
            let parent = dst_path.parent().unwrap_or_else(|| std::path::Path::new("/"));
            let name = dst_path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
            crate::backend::clipboard::resolve_conflict(parent, name)
        }
    };

    let target_str = target_path.to_string_lossy().to_string();

    if is_copy {
        if is_dir {
            if let Err(e) = crate::backend::clipboard::copy_recursive(src_path, &target_path) {
                // If permission error and root password is cached, try elevated cp
                if crate::backend::fs_ops::get_root_password().is_some() {
                    crate::backend::fs_ops::sudo_run_elevated("cp", &["-r", src, &target_str]).map_err(|e2| format!("{}: {}", e, e2))?;
                } else {
                    return Err(e.to_string());
                }
            }
        } else {
            if let Err(e) = std::fs::copy(src, &target_str) {
                if crate::backend::fs_ops::get_root_password().is_some() {
                    crate::backend::fs_ops::sudo_run_elevated("cp", &[src, &target_str]).map_err(|e2| format!("{}: {}", e, e2))?;
                } else {
                    return Err(e.to_string());
                }
            }
        }

        if let Some(backup_path) = backed_up_path {
            Ok(Some(crate::backend::clipboard::UndoAction::Replace {
                dest: target_str,
                backup_path,
                was_dir: was_dst_dir,
                is_copy: true,
                orig_src: None,
            }))
        } else {
            Ok(Some(crate::backend::clipboard::UndoAction::Copy {
                dest: target_str,
            }))
        }
    } else {
        if let Err(e) = crate::backend::clipboard::move_item_inner(src_path, &target_path) {
            if crate::backend::fs_ops::get_root_password().is_some() {
                crate::backend::fs_ops::sudo_run_elevated("mv", &[src, &target_str]).map_err(|e2| format!("{}: {}", e, e2))?;
            } else {
                return Err(e.to_string());
            }
        }

        if let Some(backup_path) = backed_up_path {
            Ok(Some(crate::backend::clipboard::UndoAction::Replace {
                dest: target_str,
                backup_path,
                was_dir: was_dst_dir,
                is_copy: false,
                orig_src: Some(src.to_string()),
            }))
        } else {
            Ok(Some(crate::backend::clipboard::UndoAction::Move {
                from: target_str,
                to: src.to_string(),
            }))
        }
    }
}

// ─── Tab System ───────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct TabEntry {
    pub path:        String,
    pub history:     VecDeque<String>,
    pub history_idx: usize,
    pub search_snapshots: VecDeque<Option<SearchNavSnapshot>>,
    pub selection:   HashSet<String>,
    pub search_query: String,
    pub label:       String,  // klasör adı
    pub entries:     Option<std::sync::Arc<Vec<FileEntry>>>,
    pub view_mode:   Option<ViewMode>,
    pub sort_by:     Option<SortBy>,
    pub sort_asc:    Option<bool>,
    pub view_scale:  Option<f32>,
    pub media_grid_style: Option<MediaGridStyle>,
}

impl TabEntry {
    pub fn new(path: String) -> Self {
        let label = virtual_location_label(&path)
            .map(str::to_string)
            .unwrap_or_else(|| {
                std::path::Path::new(&path)
                    .file_name().map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.clone())
            });
        let mut history = VecDeque::new();
        history.push_back(path.clone());
        let mut search_snapshots = VecDeque::new();
        search_snapshots.push_back(None);
        Self { path: path.clone(), history, history_idx: 0, search_snapshots, selection: HashSet::new(), search_query: String::new(), label, entries: None, view_mode: None, sort_by: None, sort_asc: None, view_scale: None, media_grid_style: None }
    }

    pub fn update_label(&mut self) {
        self.label = virtual_location_label(&self.path)
            .map(str::to_string)
            .unwrap_or_else(|| {
                std::path::Path::new(&self.path)
                    .file_name().map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| self.path.clone())
            });
    }
}

#[derive(Clone)]
pub struct TabState {
    pub tabs:       Vec<TabEntry>,
    pub active_idx: usize,
}

impl TabState {
    pub fn new(start_path: String) -> Self {
        Self { tabs: vec![TabEntry::new(start_path)], active_idx: 0 }
    }

    pub fn active(&self) -> &TabEntry { &self.tabs[self.active_idx] }
    pub fn active_mut(&mut self) -> &mut TabEntry { &mut self.tabs[self.active_idx] }
    pub fn len(&self) -> usize { self.tabs.len() }

    pub fn new_tab(&mut self, path: String) {
        self.tabs.insert(self.active_idx + 1, TabEntry::new(path));
        self.active_idx += 1;
    }

    pub fn new_tab_at_end(&mut self, path: String) {
        self.tabs.push(TabEntry::new(path));
        self.active_idx = self.tabs.len() - 1;
    }

    pub fn close_tab(&mut self, idx: usize) {
        if self.tabs.len() <= 1 { return; }
        self.tabs.remove(idx);
        if self.active_idx >= self.tabs.len() {
            self.active_idx = self.tabs.len() - 1;
        } else if self.active_idx > 0 && idx <= self.active_idx {
            self.active_idx -= 1;
        }
    }

    pub fn switch_to(&mut self, idx: usize) {
        if idx < self.tabs.len() { self.active_idx = idx; }
    }

    pub fn reorder_tab(&mut self, from_idx: usize, to_idx: usize) {
        if from_idx >= self.tabs.len() || to_idx >= self.tabs.len() || from_idx == to_idx {
            return;
        }
        let tab = self.tabs.remove(from_idx);
        self.tabs.insert(to_idx, tab);
        if self.active_idx == from_idx {
            self.active_idx = to_idx;
        } else if from_idx < self.active_idx && to_idx >= self.active_idx {
            self.active_idx -= 1;
        } else if from_idx > self.active_idx && to_idx <= self.active_idx {
            self.active_idx += 1;
        }
    }

    pub fn next_tab(&mut self) {
        self.active_idx = (self.active_idx + 1) % self.tabs.len();
    }

    pub fn prev_tab(&mut self) {
        if self.active_idx == 0 { self.active_idx = self.tabs.len() - 1; }
        else { self.active_idx -= 1; }
    }

    /// Aktif tab'ı navigate et, history güncelle
    pub fn navigate_active(&mut self, path: String) {
        let tab = self.active_mut();
        while tab.history.len() > tab.history_idx + 1 { tab.history.pop_back(); }
        tab.history.push_back(path.clone());
        tab.history_idx = tab.history.len() - 1;
        tab.path = path;
        tab.selection.clear();
        tab.search_query.clear();
        tab.update_label();
    }

    pub fn save_active_selection(&mut self, selected: HashSet<String>) {
        self.active_mut().selection = selected;
    }
}

// ─── Dual Pane ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PaneId { Left, Right }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WorkspacePresetKind {
    Simple,
    Coding,
    Media,
    Custom,
}

impl WorkspacePresetKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Simple => "Sade Düzen (Tek Panel)",
            Self::Coding => "Kodlama Düzeni (Çift Panel + Terminal)",
            Self::Media => "Medya Düzeni (Büyük Izgara + Önizleme)",
            Self::Custom => "Özel Düzen",
        }
    }
}

/// Inactive pane'in snapshot'ı — swap edilince aktif olur
#[derive(Clone)]
pub struct PaneSnapshot {
    pub pane_id:       PaneId,
    pub nav:           NavigationState,
    pub dir:           DirectoryState,
    pub selection:     SelectionState,
    pub search:        SearchState,
    pub drag:          DragState,
    pub view_mode:     ViewMode,
    pub view_scale:    f32,
    pub media_grid_style: MediaGridStyle,
    pub tabs:          TabState,
    pub needs_reload:  bool,
    pub context_menu:  Option<ContextMenuState>,
    pub rename_target: Option<String>,
    pub rename_buf:    String,
    pub rename_just_started: bool,
    pub rename_seq:    u64,
    pub pending_listing: Option<DirectoryListing>,
    pub pending_error:   Option<String>,
    pub du_sizes: std::collections::HashMap<String, u64>,
    pub pending_search_query:   Option<String>,
    pub pending_search_changed: Option<std::time::Instant>,
    pub pending_du_request:     Option<String>,
    pub pending_extract:        Option<ExtractRequest>,
    pub pending_checksum_request: Option<String>,
    pub is_devices_view:        bool,
    pub is_storage_view:        bool,
}

impl PaneSnapshot {
    pub fn from_state(state: &AppState, id: PaneId) -> Self {
        Self {
            pane_id:       id,
            nav:           state.nav.clone(),
            dir:           state.dir.clone(),
            selection:     state.selection.clone(),
            search:        state.search.clone(),
            drag:          state.drag.clone(),
            view_mode:     state.view_mode.clone(),
            view_scale:    state.view_scale,
            media_grid_style: state.media_grid_style,
            tabs:          state.tabs.clone(),
            needs_reload:  state.needs_reload,
            context_menu:  state.panels.context_menu.clone(),
            rename_target: state.rename_target.clone(),
            rename_buf:    state.rename_buf.clone(),
            rename_just_started: state.rename_just_started,
            rename_seq:    state.rename_seq,
            pending_listing: state.pending_listing.clone(),
            pending_error:   state.pending_error.clone(),
            du_sizes:        state.du_sizes.clone(),
            pending_search_query:     state.pending_search_query.clone(),
            pending_search_changed:   state.pending_search_changed,
            pending_du_request:       state.pending_du_request.clone(),
            pending_extract:          state.pending_extract.clone(),
            pending_checksum_request: state.pending_checksum_request.clone(),
            is_devices_view:          state.panels.active == ActivePanel::DevicesView,
            is_storage_view:          state.panels.active == ActivePanel::StorageView,
        }
    }

    pub fn selected_files_size(&self) -> u64 {
        if self.selection.count() == 0 {
            return 0;
        }
        let mut sum = 0u64;
        let paths = self.selection.all_paths(&self.dir.entries);
        for p in &paths {
            if let Some(e) = self.dir.entries.iter().find(|e| &e.path == p) {
                if !e.is_dir {
                    sum += e.size;
                } else if let Some(&sz) = self.du_sizes.get(&e.path) {
                    sum += sz;
                } else if let Some(sz) = crate::backend::du_cache::get_cached_size(&e.path) {
                    sum += sz;
                } else if let Some(sz) = crate::backend::du_cache::get_dir_shallow_size(&e.path) {
                    sum += sz;
                }
            }
        }
        sum
    }
}

impl AppState {
    // ── Dual Pane ─────────────────────────────────────────────────────────────

    /// Dual pane'i aç — mevcut state'i klonlayarak right pane oluştur
    pub fn open_dual_pane(&mut self) {
        if self.dual_pane { return; }
        let snapshot = PaneSnapshot::from_state(self, PaneId::Right);
        self.right_pane    = Some(snapshot);
        self.active_pane   = PaneId::Left;
        self.dual_pane     = true;
    }

    pub fn close_dual_pane(&mut self) {
        // Sağ pane aktifse önce sol'a geç
        if self.active_pane == PaneId::Right {
            self.switch_active_pane();
        }
        self.right_pane  = None;
        self.dual_pane   = false;
        self.active_pane = PaneId::Left;
    }

    pub fn apply_workspace_preset(&mut self, kind: WorkspacePresetKind) {
        let preset = match kind {
            WorkspacePresetKind::Simple => crate::theme::SavedWorkspacePreset {
                dual_pane: false,
                terminal_open: false,
                preview_open: false,
                view_mode: "grid".into(),
                view_scale: 1.0,
            },
            WorkspacePresetKind::Coding => crate::theme::SavedWorkspacePreset {
                dual_pane: true,
                terminal_open: true,
                preview_open: false,
                view_mode: "list".into(),
                view_scale: 1.0,
            },
            WorkspacePresetKind::Media => crate::theme::SavedWorkspacePreset {
                dual_pane: false,
                terminal_open: false,
                preview_open: true,
                view_mode: "grid".into(),
                view_scale: 1.35,
            },
            WorkspacePresetKind::Custom => match crate::theme::load_custom_workspace_preset() {
                Some(p) => p,
                None => {
                    self.notify.warning(
                        "Henüz kayıtlı özel düzen yok — Panes düğmesine sağ tıklayıp kaydedebilirsiniz.".into(),
                    );
                    return;
                }
            },
        };

        if preset.dual_pane {
            self.open_dual_pane();
        } else {
            self.close_dual_pane();
        }

        if preset.terminal_open {
            if !self.terminal.open {
                let cwd = self.active_pane_dir();
                self.terminal.open_with_path(cwd);
            }
        } else {
            self.terminal.close();
        }

        if preset.preview_open {
            self.panels.open_preview();
        } else {
            self.media_player.stop();
            self.panels.close_preview();
        }

        self.view_mode = match preset.view_mode.as_str() {
            "list" => ViewMode::List,
            "compact" => ViewMode::Compact,
            "columns" => ViewMode::Columns,
            _ => ViewMode::Grid,
        };
        self.view_scale = preset.view_scale.clamp(0.6, 2.2);
        crate::theme::save_view_scale(self.view_scale);
        self.notify.info(format!("Düzen uygulandı: {}", kind.label()));
    }

    pub fn save_custom_workspace_preset(&mut self) -> crate::theme::SavedWorkspacePreset {
        let vm = match self.view_mode {
            ViewMode::Grid => "grid",
            ViewMode::List => "list",
            ViewMode::Compact => "compact",
            ViewMode::Columns => "columns",
        };
        let preset = crate::theme::SavedWorkspacePreset {
            dual_pane: self.dual_pane,
            terminal_open: self.terminal.open,
            preview_open: self.panels.is_preview_open(),
            view_mode: vm.to_string(),
            view_scale: self.view_scale,
        };
        crate::theme::save_custom_workspace_preset(&preset);
        self.notify.success("Geçerli çalışma alanı 'Özel Düzen' olarak kaydedildi".into());
        preset
    }

    pub fn switch_active_pane(&mut self) {
        // take() releases the mutable borrow so we can borrow self again below
        let Some(snap) = self.right_pane.take() else { return; };

        // Snapshot current active state BEFORE overwriting
        let old_snap = PaneSnapshot::from_state(self, self.active_pane);

        // Load snapshot into active state
        self.nav           = snap.nav.clone();
        self.dir           = snap.dir.clone();
        self.selection     = snap.selection.clone();
        self.search        = snap.search.clone();
        self.drag          = snap.drag.clone();
        self.view_mode     = snap.view_mode.clone();
        self.media_grid_style = snap.media_grid_style;
        self.view_scale    = snap.view_scale;
        self.tabs          = snap.tabs.clone();
        self.needs_reload  = snap.needs_reload;
        self.panels.context_menu = snap.context_menu.clone();
        self.rename_target = snap.rename_target.clone();
        self.rename_buf    = snap.rename_buf.clone();
        self.rename_just_started = snap.rename_just_started;
        self.rename_seq    = snap.rename_seq;
        self.pending_listing         = snap.pending_listing.clone();
        self.pending_error           = snap.pending_error.clone();
        self.du_sizes                = snap.du_sizes.clone();
        self.pending_search_query    = snap.pending_search_query.clone();
        self.pending_search_changed  = snap.pending_search_changed;
        self.pending_du_request      = snap.pending_du_request.clone();
        self.pending_extract         = snap.pending_extract.clone();
        self.pending_checksum_request = snap.pending_checksum_request.clone();

        if snap.is_devices_view {
            self.panels.active = ActivePanel::DevicesView;
        } else if snap.is_storage_view {
            self.panels.active = ActivePanel::StorageView;
        } else if self.panels.active.is_canvas_view() {
            self.panels.close();
        }

        // Put old state back as the snapshot
        self.right_pane = Some(old_snap);

        self.active_pane = match self.active_pane {
            PaneId::Left  => PaneId::Right,
            PaneId::Right => PaneId::Left,
        };

        if self.terminal.open {
            self.terminal.cwd = self.active_context_path();
        }
    }

    /// Karşı panelin mevcut dizinine kopyala/taşı
    pub fn other_pane_path(&self) -> Option<String> {
        self.right_pane.as_ref().map(|s| s.nav.current_path.clone())
    }

    /// Snapshot'ı güncelle (need_reload gibi değişiklikler için)
    pub fn sync_snapshot_if_needed(&mut self) {
        // nothing — swap approach handles this
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_navigate_closes_devices_view() {
        let mut state = AppState::new();
        state.panels.open_devices_view();
        assert_eq!(state.panels.active, ActivePanel::DevicesView);

        state.navigate("/home".to_string());
        let expected_after_close = if state.panels.preview_open {
            ActivePanel::Preview
        } else {
            ActivePanel::None
        };
        assert_eq!(state.panels.active, expected_after_close);
        assert_eq!(state.nav.current_path, "/home");
    }

    #[test]
    fn test_terminal_open_and_toggle() {
        let mut state = AppState::new();
        assert!(!state.terminal.open);

        state.open_terminal(Some("/home/aiuser".to_string()));
        assert!(state.terminal.open);
        assert_eq!(state.terminal.cwd, "/home/aiuser");
        assert!(state.terminal.should_focus);

        state.terminal.toggle(None);
        assert!(!state.terminal.open);
    }

    #[test]
    fn test_active_context_path_and_terminal_sync() {
        let mut state = AppState::new();
        state.nav.current_path = "/home/aiuser/Downloads".to_string();
        assert_eq!(state.active_pane_dir(), "/home/aiuser/Downloads");
        assert_eq!(state.active_context_path(), "/home/aiuser/Downloads");

        // Selecting a directory does not hijack active_pane_dir
        state.selection.selected.insert("/tmp".to_string());
        assert_eq!(state.active_pane_dir(), "/home/aiuser/Downloads");
        assert_eq!(state.active_context_path(), "/home/aiuser/Downloads");

        state.selection.clear();
        state.open_terminal(None);
        assert_eq!(state.terminal.cwd, "/home/aiuser/Downloads");

        // Dual pane switch syncs terminal cwd to that pane's folder
        state.open_dual_pane();
        state.nav.current_path = "/var/log".to_string();
        state.switch_active_pane();
        assert_eq!(state.terminal.cwd, state.active_pane_dir());
    }

    #[test]
    fn test_media_player_playback() {
        let vid_path = "/tmp/test_crash.mp4";
        if !std::path::Path::new(vid_path).exists() {
            let _ = std::process::Command::new("ffmpeg")
                .args(["-y", "-f", "lavfi", "-i", "testsrc=duration=5:size=320x240:rate=10", vid_path])
                .output();
        }
        let mut mp = MediaPlayerState::new();
        mp.play(vid_path.to_string(), true);
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(mp.is_playing());
        mp.stop();
        assert!(!mp.is_playing());
    }

    #[test]
    fn test_media_player_duration_management() {
        let mut mp = MediaPlayerState::new();
        assert_eq!(mp.total_duration, 0.0);

        // 1. Play first video with 7.0s duration
        mp.play_at("/tmp/video_7s.mp4".to_string(), true, 0.0, 7.0);
        assert_eq!(mp.total_duration, 7.0);
        assert_eq!(mp.current_path.as_deref(), Some("/tmp/video_7s.mp4"));

        // 2. Stop playback - total_duration must reset to 0.0
        mp.stop();
        assert_eq!(mp.total_duration, 0.0);
        assert_eq!(mp.current_path, None);

        // 3. Play second video with 36.0s duration
        mp.play_at("/tmp/video_36s.mp4".to_string(), true, 0.0, 36.0);
        assert_eq!(mp.total_duration, 36.0, "total_duration must update to 36.0, not remain 7.0");
        assert_eq!(mp.current_path.as_deref(), Some("/tmp/video_36s.mp4"));

        // 4. Seeking must preserve duration
        mp.seek_to(10.0);
        assert_eq!(mp.total_duration, 36.0);

        // 5. Sequential play without stop must overwrite duration cleanly
        mp.play_at("/tmp/video_120s.mp4".to_string(), true, 0.0, 120.0);
        assert_eq!(mp.total_duration, 120.0);

        // 6. Stop resets to 0.0
        mp.stop();
        assert_eq!(mp.total_duration, 0.0);
    }

    #[test]
    fn test_self_copy_replace_safety() {
        let test_dir = format!("/tmp/ae_test_self_copy_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis());
        std::fs::create_dir_all(&test_dir).unwrap();
        let file_path = format!("{}/test.txt", test_dir);
        let content = "PRECIOUS USER CONTENT - MUST NEVER BE TRUNCATED";
        std::fs::write(&file_path, content).unwrap();

        // Transferring a file to itself with Replace should be a safe no-op!
        let action = execute_transfer_item(&file_path, &file_path, true, ConflictChoice::Replace).unwrap();
        assert!(action.is_none());

        // Verify content is still intact and not truncated
        assert_eq!(std::fs::read_to_string(&file_path).unwrap(), content);

        let _ = std::fs::remove_dir_all(&test_dir);
    }

    #[test]
    fn test_selection_range_and_ctrl() {
        let mut sel = SelectionState::new();
        let make_entry = |name: &str, path: &str| FileEntry {
            name: name.to_string(),
            path: path.to_string(),
            is_dir: false,
            is_symlink: false,
            size: 10,
            modified: String::new(),
            created: String::new(),
            accessed: String::new(),
            permissions: "644".into(),
            mime_type: "text/plain".into(),
            extension: "txt".into(),
            hidden: false,
            is_executable: false,
        };
        let entries = vec![
            make_entry("a.txt", "/tmp/a.txt"),
            make_entry("b.txt", "/tmp/b.txt"),
            make_entry("c.txt", "/tmp/c.txt"),
            make_entry("d.txt", "/tmp/d.txt"),
        ];

        // Shift selection from a.txt to c.txt
        sel.select_range(&entries, "/tmp/a.txt", "/tmp/c.txt", false);
        assert_eq!(sel.selected.len(), 3);
        assert!(sel.is_selected("/tmp/a.txt"));
        assert!(sel.is_selected("/tmp/b.txt"));
        assert!(sel.is_selected("/tmp/c.txt"));
        assert!(!sel.is_selected("/tmp/d.txt"));

        // Ctrl+Shift additive selection: keep existing, select d.txt
        sel.select_range(&entries, "/tmp/c.txt", "/tmp/d.txt", true);
        assert_eq!(sel.selected.len(), 4);
        assert!(sel.is_selected("/tmp/d.txt"));

        // Regular range replaces without keep_existing
        sel.select_range(&entries, "/tmp/b.txt", "/tmp/c.txt", false);
        assert_eq!(sel.selected.len(), 2);
        assert!(!sel.is_selected("/tmp/a.txt"));
        assert!(sel.is_selected("/tmp/b.txt"));
        assert!(sel.is_selected("/tmp/c.txt"));
        assert!(!sel.is_selected("/tmp/d.txt"));
    }

    #[test]
    fn test_perf_settings_and_ram_optimization() {
        let default_cfg = PerfSettings::default();
        assert_eq!(default_cfg.max_cached_textures, 300);
        assert!(default_cfg.fast_directory_load);
        assert!(!default_cfg.low_memory_mode);
        assert!(default_cfg.animate_grid_gifs);
        assert!(!default_cfg.pause_when_unfocused);

        let mut modified = default_cfg.clone();
        modified.low_memory_mode = true;
        modified.animate_grid_gifs = false;
        modified.pause_when_unfocused = true;
        save_perf_settings_to_disk(&modified);

        let loaded = load_perf_settings();
        assert!(loaded.low_memory_mode);
        assert!(!loaded.animate_grid_gifs);
        assert!(loaded.pause_when_unfocused);
        assert_eq!(loaded.max_cached_textures, 300);

        // Reset to default
        save_perf_settings_to_disk(&default_cfg);

        // Test preview cache clearing & memory safety
        let mut state = AppState::new();
        state.preview_cache.insert("/tmp/dummy.png".into(), Ok(crate::backend::preview::FilePreview {
            kind: "image".into(),
            mime_type: "image/png".into(),
            size: 1024,
            image_b64: None,
            image_rgba: Some((vec![255; 400], 10, 10)),
            text_content: None,
            media_info: None,
            line_count: None,
            is_truncated: false,
            language: None,
            dir_entries: None,
            cad_data: None,
            ..Default::default()
        }));
        assert_eq!(state.preview_cache.len(), 1);
        state.preview_cache.clear();
        assert_eq!(state.preview_cache.len(), 0);
    }

    #[test]
    fn test_tab_sort_isolation() {
        let mut state = AppState::new();
        // Tab 0 default
        assert_eq!(state.dir.sort_by, SortBy::Name);
        assert!(state.dir.sort_asc);

        // Change sort in Tab 0
        state.dir.sort_by = SortBy::Modified;
        state.dir.sort_asc = false;
        state.tabs.active_mut().sort_by = Some(SortBy::Modified);
        state.tabs.active_mut().sort_asc = Some(false);

        // Open Tab 1
        state.open_in_new_tab("/home".into());
        assert_eq!(state.tabs.active_idx, 1);
        // Tab 1 should have default Name/Asc, NOT Tab 0's Modified/Desc!
        assert_eq!(state.dir.sort_by, SortBy::Name);
        assert!(state.dir.sort_asc);

        // Switch back to Tab 0
        state.switch_tab(0);
        assert_eq!(state.tabs.active_idx, 0);
        // Tab 0 should retain its Modified/Desc sort!
        assert_eq!(state.dir.sort_by, SortBy::Modified);
        assert!(!state.dir.sort_asc);
    }

    #[test]
    fn test_tab_view_mode_and_scale_isolation() {
        let mut state = AppState::new();
        // Customize Tab 0
        state.set_view_mode_for_current_dir(ViewMode::Compact);
        state.set_view_scale_for_current_dir(1.8);
        state.set_media_grid_style(MediaGridStyle::Masonry);

        assert_eq!(state.view_mode, ViewMode::Compact);
        assert!((state.view_scale - 1.8).abs() < 0.001);
        assert_eq!(state.media_grid_style, MediaGridStyle::Masonry);

        // Open Tab 1
        state.open_in_new_tab("/tmp".into());
        assert_eq!(state.tabs.active_idx, 1);
        // Tab 1 should NOT inherit Tab 0's customized scale/mode if /tmp is default
        assert_ne!(state.view_scale, 1.8);

        // Customize Tab 1
        state.set_view_mode_for_current_dir(ViewMode::List);
        state.set_view_scale_for_current_dir(0.8);
        assert_eq!(state.view_mode, ViewMode::List);
        assert!((state.view_scale - 0.8).abs() < 0.001);

        // Switch back to Tab 0
        state.switch_tab(0);
        assert_eq!(state.tabs.active_idx, 0);
        assert_eq!(state.view_mode, ViewMode::Compact);
        assert!((state.view_scale - 1.8).abs() < 0.001);
        assert_eq!(state.media_grid_style, MediaGridStyle::Masonry);

        // Switch to Tab 1
        state.switch_tab(1);
        assert_eq!(state.tabs.active_idx, 1);
        assert_eq!(state.view_mode, ViewMode::List);
        assert!((state.view_scale - 0.8).abs() < 0.001);
    }

    #[test]
    fn test_same_dir_copy_auto_rename() {
        let temp_dir = std::env::temp_dir().join(format!("ae_test_samedir_{}_{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let src_file = temp_dir.join("document.txt");
        std::fs::write(&src_file, "hello same dir copy").unwrap();

        let mut state = AppState::new();
        let src_str = src_file.to_string_lossy().to_string();
        let dest_dir_str = temp_dir.to_string_lossy().to_string();

        // 1. Drag & drop file into its own folder (move / !copy): must be NO-OP!
        state.start_transfer_drag(vec![src_str.clone()], dest_dir_str.clone(), false);
        assert!(state.conflict_dialog.is_none(), "Drop into own folder must NOT open conflict dialog");
        assert!(state.pending_transfer.is_none(), "Drop into own folder must NOT perform transfer");

        // 2. Drag & drop file into its own folder (copy): must ALSO be NO-OP!
        state.start_transfer_drag(vec![src_str.clone()], dest_dir_str.clone(), true);
        assert!(state.conflict_dialog.is_none(), "Drop into own folder (copy) must NOT open conflict dialog");
        assert!(state.pending_transfer.is_none(), "Drop into own folder (copy) must NOT perform transfer");

        // 3. Paste in same dir (!is_drag): MUST open conflict dialog and ask user!
        state.start_transfer(vec![src_str.clone()], dest_dir_str.clone(), true);
        assert!(state.conflict_dialog.is_some(), "Paste into same dir MUST open conflict dialog");
        assert!(state.pending_transfer.is_none(), "Pending transfer must be none until conflict is resolved");

        // Resolve conflict with KeepBoth -> generates "document (2).txt"
        state.resolve_current_conflict(ConflictChoice::KeepBoth);
        let expected_copy1 = temp_dir.join("document (2).txt").to_string_lossy().to_string();
        assert!(std::path::Path::new(&expected_copy1).exists());
        assert_eq!(std::fs::read_to_string(&expected_copy1).unwrap(), "hello same dir copy");

        // 4. Second paste in same dir: conflict dialog opens again, KeepBoth produces "document (3).txt"
        state.start_transfer(vec![src_str.clone()], dest_dir_str.clone(), true);
        assert!(state.conflict_dialog.is_some(), "Second paste into same dir MUST open conflict dialog");
        state.resolve_current_conflict(ConflictChoice::KeepBoth);
        let expected_copy2 = temp_dir.join("document (3).txt").to_string_lossy().to_string();
        assert!(std::path::Path::new(&expected_copy2).exists());

        // Cleanup
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_chooser_profile_shared_vs_independent() {
        let mut state = AppState::new();
        state.perf_settings = PerfSettings::default();
        assert!(!state.perf_settings.chooser_share_main_settings);
        assert!((state.perf_settings.chooser_view_scale - 0.72).abs() < 0.001);
        assert!((state.perf_settings.chooser_ui_scale - 0.88).abs() < 0.001);
        assert!((state.perf_settings.chooser_sidebar_width - 168.0).abs() < 0.1);

        state.perf_settings.ui_scale = 1.20;
        state.nav.current_path = "/tmp".into();
        state.dir_view_modes.insert("/tmp".into(), "grid".into());
        state.dir_view_scales.insert("/tmp".into(), 1.65);

        // Main window keeps main scales
        state.apply_dir_view_settings("/tmp");
        assert!(!state.is_independent_chooser());
        assert!((state.perf_settings.effective_ui_scale(false) - 1.20).abs() < 0.001);
        assert!((state.view_scale - 1.65).abs() < 0.001);

        // Independent File Chooser keeps compact 0.88 UI & 0.72 item scale
        let spec = crate::portal::FileChooserSpec::default();
        state.file_chooser = Some(crate::portal::FileChooserState::from_spec(spec));
        assert!(state.is_independent_chooser());
        state.apply_dir_view_settings("/tmp");
        assert!((state.perf_settings.effective_ui_scale(true) - 0.88).abs() < 0.001);
        assert!((state.view_scale - 0.72).abs() < 0.001);
        assert_eq!(state.view_mode, ViewMode::Grid);

        // Eski config'de chooser_share_main_settings=true olsa bile Dosya Seçici ana pencereden bağımsız kalır
        state.perf_settings.chooser_share_main_settings = true;
        assert!(state.is_independent_chooser());
        state.apply_dir_view_settings("/tmp");
        assert!((state.perf_settings.effective_ui_scale(true) - 0.88).abs() < 0.001);
        assert!((state.view_scale - 0.72).abs() < 0.001);
    }
}


