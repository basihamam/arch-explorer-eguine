// src/portal.rs — Floating File Chooser (--file-chooser) & XDG Desktop Portal (--xdg-portal) backend

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileChooserMode {
    OpenFile,
    SaveFile,
    SaveFiles,
    SelectFolder,
}

impl Default for FileChooserMode {
    fn default() -> Self {
        Self::OpenFile
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileFilterSpec {
    pub name: String,
    pub patterns: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileChooserSpec {
    pub mode: FileChooserMode,
    pub title: String,
    pub accept_label: String,
    pub current_folder: String,
    pub current_name: String,
    #[serde(default)]
    pub save_files_names: Vec<String>,
    pub multiple: bool,
    pub directory: bool,
    pub filters: Vec<FileFilterSpec>,
    pub result_file: Option<String>,
}

impl Default for FileChooserSpec {
    fn default() -> Self {
        let home = dirs::home_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "/".to_string());
        Self {
            mode: FileChooserMode::OpenFile,
            title: "Dosya Seç".to_string(),
            accept_label: "Aç".to_string(),
            current_folder: home,
            current_name: String::new(),
            save_files_names: Vec::new(),
            multiple: false,
            directory: false,
            filters: Vec::new(),
            result_file: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileChooserResult {
    pub accepted: bool,
    pub paths: Vec<String>,
    pub current_filter: Option<String>,
}

#[derive(Clone)]
pub struct FileChooserState {
    pub spec: FileChooserSpec,
    pub selected_filter_idx: Option<usize>,
    pub filename_input: String,
    pub error: Option<String>,
    pub finished: bool,
    pub accepted_paths: Vec<String>,
    /// Önizleme genişlemesi açılmadan önceki temel OS pencere boyutu `(w_px, h_px)`
    pub base_window_os_size: Option<(f32, f32)>,
    /// Şu anda pencere önizleme için genişletilmiş durumda mı
    pub expanded_for_preview: bool,
    /// Hyprland üzerinde önizleme açılmadan önceki pencere `[x, y]` sol-üst konumu
    pub hyprland_pre_expand_at: Option<(i32, i32)>,
    /// Kenar taşması yüzünden sola kaydırıldıysa uygulanan `[x, y]` konumu
    pub hyprland_last_clamped_at: Option<(i32, i32)>,
}

impl FileChooserState {
    pub fn from_spec(spec: FileChooserSpec) -> Self {
        let initial_filter = if spec.filters.is_empty() { None } else { Some(0) };
        let initial_name = spec.current_name.clone();
        Self {
            spec,
            selected_filter_idx: initial_filter,
            filename_input: initial_name,
            error: None,
            finished: false,
            accepted_paths: Vec::new(),
            base_window_os_size: None,
            expanded_for_preview: false,
            hyprland_pre_expand_at: None,
            hyprland_last_clamped_at: None,
        }
    }

    pub fn active_filter(&self) -> Option<&FileFilterSpec> {
        self.selected_filter_idx.and_then(|idx| self.spec.filters.get(idx))
    }

    pub fn entry_visible(&self, entry: &crate::backend::fs_ops::FileEntry) -> bool {
        if entry.is_dir {
            return true;
        }
        if self.spec.directory || self.spec.mode == FileChooserMode::SelectFolder {
            return false;
        }
        if let Some(flt) = self.active_filter() {
            matches_filter(entry, flt)
        } else {
            true
        }
    }
}

pub fn matches_glob_ci(text: &str, pat: &str) -> bool {
    let p = pat.trim();
    if p.is_empty() || p == "*" || p == "*.*" {
        return true;
    }
    let t_low = text.to_lowercase();
    let p_low = p.to_lowercase();
    if let Some(ext_pat) = p_low.strip_prefix("*.") {
        if !ext_pat.contains('*') && !ext_pat.contains('?') {
            return t_low.ends_with(&format!(".{}", ext_pat));
        }
    }
    let t_chars: Vec<char> = t_low.chars().collect();
    let p_chars: Vec<char> = p_low.chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let (mut star_idx, mut match_idx) = (None::<usize>, 0usize);
    while ti < t_chars.len() {
        if pi < p_chars.len() && (p_chars[pi] == '?' || p_chars[pi] == t_chars[ti]) {
            ti += 1;
            pi += 1;
        } else if pi < p_chars.len() && p_chars[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p_chars.len() && p_chars[pi] == '*' {
        pi += 1;
    }
    pi == p_chars.len()
}

pub fn matches_filter(entry: &crate::backend::fs_ops::FileEntry, filter: &FileFilterSpec) -> bool {
    if entry.is_dir || filter.patterns.is_empty() {
        return true;
    }
    filter.patterns.iter().any(|pat| {
        let trimmed = pat.trim();
        if trimmed == "*" || trimmed == "*.*" || trimmed == "*/*" {
            return true;
        }
        if let Some(prefix) = trimmed.strip_suffix("/*") {
            return entry.mime_type.to_lowercase().starts_with(&format!("{}/", prefix.to_lowercase()));
        }
        if trimmed.contains('/') {
            return entry.mime_type.eq_ignore_ascii_case(trimmed);
        }
        matches_glob_ci(&entry.name, trimmed)
    })
}

pub fn write_chooser_result(spec: &FileChooserSpec, res: &FileChooserResult) {
    if res.accepted {
        for p in &res.paths {
            println!("{}", p);
        }
    }
    if let Some(ref out_path) = spec.result_file {
        if let Ok(json) = serde_json::to_string_pretty(res) {
            let _ = std::fs::write(out_path, json);
        }
    }
}

pub fn parse_file_chooser_cli(args: &[String]) -> Option<FileChooserSpec> {
    if !args.iter().any(|a| a == "--file-chooser") {
        return None;
    }
    // Eğer --spec-file verilmişse doğrudan JSON spec yükle
    if let Some(pos) = args.iter().position(|a| a == "--spec-file") {
        if let Some(path) = args.get(pos + 1) {
            if let Ok(raw) = std::fs::read_to_string(path) {
                if let Ok(spec) = serde_json::from_str::<FileChooserSpec>(&raw) {
                    return Some(spec);
                }
            }
        }
    }

    let mut spec = FileChooserSpec::default();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--save" => {
                spec.mode = FileChooserMode::SaveFile;
                if spec.title == "Dosya Seç" {
                    spec.title = "Farklı Kaydet".into();
                }
                if spec.accept_label == "Aç" {
                    spec.accept_label = "Kaydet".into();
                }
            }
            "--directory" | "--select-folder" => {
                spec.directory = true;
                spec.mode = FileChooserMode::SelectFolder;
                if spec.title == "Dosya Seç" {
                    spec.title = "Klasör Seç".into();
                }
                if spec.accept_label == "Aç" {
                    spec.accept_label = "Klasör Seç".into();
                }
            }
            "--multiple" => spec.multiple = true,
            "--title" => {
                if let Some(v) = args.get(i + 1) {
                    spec.title = v.clone();
                    i += 1;
                }
            }
            "--accept-label" | "--accept" => {
                if let Some(v) = args.get(i + 1) {
                    spec.accept_label = v.clone();
                    i += 1;
                }
            }
            "--current-folder" | "--dir" => {
                if let Some(v) = args.get(i + 1) {
                    if std::path::Path::new(v).is_dir() {
                        spec.current_folder = v.clone();
                    }
                    i += 1;
                }
            }
            "--current-name" => {
                if let Some(v) = args.get(i + 1) {
                    spec.current_name = v.clone();
                    i += 1;
                }
            }
            "--filter" => {
                if let Some(v) = args.get(i + 1) {
                    // Format: "Görseller|*.png,*.jpg,*.webp" veya "*.png,*.jpg"
                    let (name, pats_raw) = if let Some((n, p)) = v.split_once('|') {
                        (n.trim().to_string(), p)
                    } else {
                        (v.trim().to_string(), v.as_str())
                    };
                    let patterns: Vec<String> = pats_raw
                        .split([',', ';', ' '])
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !patterns.is_empty() {
                        spec.filters.push(FileFilterSpec { name, patterns });
                    }
                    i += 1;
                }
            }
            "--json-out" | "--result-file" => {
                if let Some(v) = args.get(i + 1) {
                    spec.result_file = Some(v.clone());
                    i += 1;
                }
            }
            other if !other.starts_with("--") && std::path::Path::new(other).is_dir() => {
                spec.current_folder = other.to_string();
            }
            _ => {}
        }
        i += 1;
    }
    Some(spec)
}

fn hyprctl_cmd(his: Option<&str>, args: &[&str]) -> Option<std::process::Output> {
    let mut cmd = std::process::Command::new("hyprctl");
    if let Some(sig) = his {
        if !sig.is_empty() {
            cmd.args(["--instance", sig]);
        }
    }
    cmd.args(args).output().ok()
}

pub fn discover_hyprland_instance() -> Option<String> {
    if let Ok(sig) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE") {
        let trimmed = sig.trim().to_string();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let uid = unsafe_uid_fallback();
            PathBuf::from(format!("/run/user/{}", uid))
        });
    let hypr_dir = runtime_dir.join("hypr");
    if let Ok(entries) = std::fs::read_dir(&hypr_dir) {
        let mut best: Option<(std::time::SystemTime, String)> = None;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join(".socket.sock").exists() {
                let mtime = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                let name = entry.file_name().to_string_lossy().to_string();
                if best.as_ref().map_or(true, |(t, _)| mtime > *t) {
                    best = Some((mtime, name));
                }
            }
        }
        if let Some((_, name)) = best {
            return Some(name);
        }
    }
    if let Some(out) = hyprctl_cmd(None, &["instances", "-j"]) {
        if out.status.success() {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                if let Some(inst) = val
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|v| v.get("instance"))
                    .and_then(|v| v.as_str())
                {
                    if !inst.is_empty() {
                        return Some(inst.to_string());
                    }
                }
            }
        }
    }
    None
}

fn unsafe_uid_fallback() -> u32 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|txt| {
            txt.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse::<u32>().ok())
        })
        .unwrap_or(1000)
}

/// Dosya Seçici önizleme paneli için varsayılan genişlik (egui points)
pub const CHOOSER_DEFAULT_PREVIEW_PTS: f32 = 400.0;

static CHOOSER_USER_RESIZED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn normalize_hyprland_addr_sel(addr: &str) -> String {
    if addr.starts_with("address:") {
        addr.to_string()
    } else {
        format!("address:{}", addr)
    }
}

fn hyprctl_eval_ok(his: &str, lua: &str) -> bool {
    hyprctl_cmd(Some(his), &["eval", lua])
        .map(|o| {
            let txt = String::from_utf8_lossy(&o.stdout);
            let err = String::from_utf8_lossy(&o.stderr);
            o.status.success()
                && !txt.contains("error")
                && !txt.contains("Invalid")
                && !err.contains("error")
        })
        .unwrap_or(false)
}

fn fetch_hyprctl_json_array(his: &str, cmd: &str) -> Option<Vec<serde_json::Value>> {
    let out = hyprctl_cmd(Some(his), &[cmd, "-j"])?;
    if !out.status.success() {
        return None;
    }
    let val = serde_json::from_slice::<serde_json::Value>(&out.stdout).ok()?;
    val.as_array().cloned()
}

pub fn ensure_hyprland_chooser_rules(his: &str) {
    // Hyprland 0.55+/0.57 Lua config API — yalnizca float = true (center = false); ilk ortalama baslangicta bir kez yapilir,
    // boylece onizleme acilip kapanirken kalici bir center kurali pencereyi sola/merkeze cekmez.
    let eval_ok = hyprctl_cmd(
        Some(his),
        &[
            "eval",
            "if not _G.__ae_chooser_rule_v4 then _G.__ae_chooser_rule_v4 = true; pcall(function() hl.window_rule({ name = 'arch-explorer-chooser-float-v4', match = { class = '^(arch-explorer-chooser)$' }, float = true, center = false }) end) end",
        ],
    )
    .map(|o| o.status.success())
    .unwrap_or(false);

    if !eval_ok {
        // Hyprland 0.53..0.54 (.conf)
        let _ = hyprctl_cmd(
            Some(his),
            &[
                "--batch",
                "keyword windowrule float on, match:class ^(arch-explorer-chooser)$",
            ],
        );
        // Hyprland <= 0.52 (.conf) fallback
        let _ = hyprctl_cmd(
            Some(his),
            &[
                "--batch",
                "keyword windowrulev2 float, class:^(arch-explorer-chooser)$",
            ],
        );
    }
}

/// Hyprland 0.57.2 Lua `eval` betiği: pencereyi **açıkça** float moduna (`action = 'set'`) zorlar.
/// Asla `'toggle'` veya belirsiz `'float'` action değeri göndermez.
pub fn build_hyprland_float_set_lua(addr: &str) -> String {
    let addr_sel = normalize_hyprland_addr_sel(addr);
    format!(
        "pcall(function() hl.dispatch(hl.dsp.window.float({{ action = 'set', window = '{}' }})) end)",
        addr_sel
    )
}

/// Hyprland 0.57.2 Lua `eval` betiği: yalnızca başlangıçta pencereyi bir kez ortalar.
pub fn build_hyprland_center_once_lua(addr: &str) -> String {
    let addr_sel = normalize_hyprland_addr_sel(addr);
    format!(
        "local ok_c = pcall(function() hl.dispatch(hl.dsp.window.center({{ window = '{}' }})) end); \
         if not ok_c then pcall(function() hl.dispatch(hl.dsp.window.center()) end) end",
        addr_sel
    )
}

/// Hyprland 0.57.2 Lua `eval` betiği: yalnızca pencere boyutunu (`hl.dsp.window.resize`) günceller.
/// Zaten float olan pencerenin float durumuna ASLA dokunmaz.
pub fn build_hyprland_resize_lua(addr: &str, w: i32, h: i32) -> String {
    let addr_sel = normalize_hyprland_addr_sel(addr);
    format!(
        "local ok = pcall(function() hl.dispatch(hl.dsp.window.resize({{ x = {1}, y = {2}, relative = false, window = '{0}' }})) end); \
         if not ok then error('resize failed') end",
        addr_sel, w, h
    )
}

/// Hyprland 0.57.2 Lua `eval` betiği: pencereyi hedef `(w, h)` boyutuna getirir ve
/// sol-üst köşesini `(x, y)` konumunda tutarak büyüme/küçülmenin yalnızca sağ kenardan gerçekleşmesini sağlar.
pub fn build_hyprland_resize_and_move_lua(addr: &str, x: i32, y: i32, w: i32, h: i32) -> String {
    let addr_sel = normalize_hyprland_addr_sel(addr);
    format!(
        "local ok_r = pcall(function() hl.dispatch(hl.dsp.window.resize({{ x = {3}, y = {4}, relative = false, window = '{0}' }})) end); \
         if not ok_r then error('resize failed') end; \
         local ok_m = pcall(function() hl.dispatch(hl.dsp.window.move({{ x = {1}, y = {2}, relative = false, window = '{0}' }})) end); \
         if not ok_m then local ok_m2 = pcall(function() hl.dispatch(hl.dsp.window.move({{ x = {1}, y = {2}, relative = false }})) end); if not ok_m2 then error('move failed') end end",
        addr_sel, x, y, w, h
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HyprlandChooserGeometry {
    pub addr: String,
    pub floating: bool,
    pub at: (i32, i32),
    pub size: (i32, i32),
    pub monitor: Option<i64>,
}

/// `hyprctl clients -j` çıktısından Dosya Seçici penceresini öncelikle PID, yoksa app_id ile bulur.
pub fn find_chooser_window_in_clients(arr: &[serde_json::Value], my_pid: u64) -> Option<(String, bool)> {
    find_chooser_window_info(arr, my_pid, true).map(|g| (g.addr, g.floating))
}

/// `hyprctl clients -j` çıktısından Dosya Seçici penceresinin tam konum ve boyut geometrisini döndürür.
pub fn find_chooser_window_geometry(arr: &[serde_json::Value], my_pid: u64) -> Option<HyprlandChooserGeometry> {
    find_chooser_window_info(arr, my_pid, true)
}

fn find_chooser_window_info(
    arr: &[serde_json::Value],
    my_pid: u64,
    allow_class_fallback: bool,
) -> Option<HyprlandChooserGeometry> {
    let mut class_fallback: Option<HyprlandChooserGeometry> = None;
    for c in arr {
        let addr = match c.get("address").and_then(|v| v.as_str()) {
            Some(a) if !a.is_empty() => a.to_string(),
            _ => continue,
        };
        let floating = c.get("floating").and_then(|v| v.as_bool()).unwrap_or(false);
        let at = parse_i32_pair(c.get("at")).unwrap_or((0, 0));
        let size = parse_i32_pair(c.get("size")).unwrap_or((860, 540));
        let monitor = c.get("monitor").and_then(|v| v.as_i64());
        let geo = HyprlandChooserGeometry {
            addr,
            floating,
            at,
            size,
            monitor,
        };
        if c.get("pid").and_then(|v| v.as_u64()) == Some(my_pid) {
            return Some(geo);
        }
        if allow_class_fallback && class_fallback.is_none() {
            let class_str = c.get("class").and_then(|v| v.as_str()).unwrap_or("");
            let init_cls = c.get("initialClass").and_then(|v| v.as_str()).unwrap_or("");
            if class_str == "arch-explorer-chooser" || init_cls == "arch-explorer-chooser" {
                class_fallback = Some(geo);
            }
        }
    }
    class_fallback
}

fn parse_i32_pair(val: Option<&serde_json::Value>) -> Option<(i32, i32)> {
    let arr = val?.as_array()?;
    let x = arr.first()?.as_i64()? as i32;
    let y = arr.get(1)?.as_i64()? as i32;
    Some((x, y))
}

/// `hyprctl monitors -j` dizisinden hedef monitörün kullanılabilir mantıksal alanını `(x, y, w, h)` döndürür.
pub fn parse_hyprland_monitor_bounds(
    monitors: &[serde_json::Value],
    monitor_id: i64,
) -> Option<(i32, i32, i32, i32)> {
    let m = monitors
        .iter()
        .find(|m| m.get("id").and_then(|v| v.as_i64()) == Some(monitor_id))?;
    let mx = m.get("x").and_then(|v| v.as_i64())? as i32;
    let my = m.get("y").and_then(|v| v.as_i64())? as i32;
    let raw_w = m.get("width").and_then(|v| v.as_f64())?;
    let raw_h = m.get("height").and_then(|v| v.as_f64())?;
    let scale = m.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0).max(0.25);
    let transform = m.get("transform").and_then(|v| v.as_i64()).unwrap_or(0);
    let (lw, lh) = if transform % 2 == 1 {
        ((raw_h / scale).round() as i32, (raw_w / scale).round() as i32)
    } else {
        ((raw_w / scale).round() as i32, (raw_h / scale).round() as i32)
    };
    let reserved = m.get("reserved").and_then(|v| v.as_array());
    let rl = reserved.and_then(|a| a.first()).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let rt = reserved.and_then(|a| a.get(1)).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let rr = reserved.and_then(|a| a.get(2)).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    let rb = reserved.and_then(|a| a.get(3)).and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    Some((mx + rl, my + rt, (lw - rl - rr).max(240), (lh - rt - rb).max(200)))
}

/// Önizleme açılırken veya kapanırken sol-üst `(x, y)` çapasını koruyarak pencerenin
/// yalnızca sağ kenarından genişleyip daralmasını hesaplar (ekran sağından taşarsa sola kısmi pay bırakır).
pub fn compute_right_anchored_resize_pos(
    cur_at: (i32, i32),
    target_w: i32,
    target_h: i32,
    monitor_bounds: Option<(i32, i32, i32, i32)>,
    expanding: bool,
    pre_expand_anchor: &mut Option<(i32, i32)>,
    last_clamped_at: &mut Option<(i32, i32)>,
) -> (i32, i32) {
    let margin = 8;
    if expanding {
        *pre_expand_anchor = Some(cur_at);
        let mut target = cur_at;
        if let Some((mx, my, mw, mh)) = monitor_bounds {
            let max_x = (mx + mw - margin - target_w).max(mx + margin);
            let min_x = mx + margin;
            if target.0 + target_w > mx + mw - margin {
                target.0 = target.0.min(max_x).max(min_x);
            }
            let max_y = (my + mh - margin - target_h).max(my + margin);
            let min_y = my + margin;
            if target.1 + target_h > my + mh - margin {
                target.1 = target.1.min(max_y).max(min_y);
            }
        }
        *last_clamped_at = Some(target);
        target
    } else {
        let orig = pre_expand_anchor.take();
        let clamped = last_clamped_at.take();
        if let (Some(orig_at), Some(clamped_at)) = (orig, clamped) {
            if orig_at != clamped_at && (cur_at.0 - clamped_at.0).abs() <= 2 && (cur_at.1 - clamped_at.1).abs() <= 2 {
                return orig_at;
            }
        }
        cur_at
    }
}

fn ensure_window_floating_on(his: &str, addr: &str) -> bool {
    let addr_sel = normalize_hyprland_addr_sel(addr);
    let float_lua = build_hyprland_float_set_lua(&addr_sel);
    if !hyprctl_eval_ok(his, &float_lua) {
        let _ = hyprctl_cmd(Some(his), &["dispatch", "setfloating", &addr_sel]);
    }
    std::thread::sleep(std::time::Duration::from_millis(45));
    let raw_addr = addr_sel.trim_start_matches("address:");
    fetch_hyprctl_json_array(his, "clients")
        .and_then(|arr| {
            arr.into_iter()
                .find(|c| c.get("address").and_then(|v| v.as_str()) == Some(raw_addr))
                .and_then(|c| c.get("floating").and_then(|v| v.as_bool()))
        })
        .unwrap_or(false)
}

fn apply_hyprland_window_resize_and_move(
    his: &str,
    addr: &str,
    anchor: Option<(i32, i32)>,
    w: i32,
    h: i32,
) -> bool {
    let addr_sel = normalize_hyprland_addr_sel(addr);
    let lua = match anchor {
        Some((x, y)) => build_hyprland_resize_and_move_lua(&addr_sel, x, y, w, h),
        None => build_hyprland_resize_lua(&addr_sel, w, h),
    };
    if hyprctl_eval_ok(his, &lua) {
        return true;
    }

    let resize_arg = format!("exact {} {},{}", w, h, addr_sel);
    let batch = match anchor {
        Some((x, y)) => format!(
            "dispatch resizewindowpixel {} ; dispatch movewindowpixel exact {} {},{}",
            resize_arg, x, y, addr_sel
        ),
        None => format!("dispatch resizewindowpixel {}", resize_arg),
    };
    hyprctl_cmd(Some(his), &["--batch", &batch])
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Pure transition helper: compute expanded/restored window dimensions `(target_os_w, target_os_h)`
/// for File Chooser preview expand mode without dropping user-resized height.
pub fn compute_chooser_preview_window_transition(
    base_window_os_size: &mut Option<(f32, f32)>,
    expanded_for_preview: &mut bool,
    current_os_size: (f32, f32),
    preview_os_width: f32,
    want_expand: bool,
) -> Option<(f32, f32)> {
    let cur_w = current_os_size.0.max(100.0);
    let cur_h = current_os_size.1.max(100.0);
    if want_expand && !*expanded_for_preview {
        *base_window_os_size = Some((cur_w, cur_h));
        *expanded_for_preview = true;
        let add_w = preview_os_width.clamp(180.0, 560.0);
        let target_w = (cur_w + add_w).min(1800.0);
        Some((target_w, cur_h))
    } else if !want_expand && *expanded_for_preview {
        *expanded_for_preview = false;
        let restored = base_window_os_size.take().unwrap_or((860.0, 540.0));
        Some((restored.0.max(520.0), cur_h.max(restored.1)))
    } else {
        None
    }
}

/// Hyprland üzerindeki `arch-explorer-chooser` penceresini sol kenarını sabit tutarak (`only right`)
/// hedef `(target_w, target_h)` boyutuna getirir. Başarılıysa `true` döner (client `InnerSize` yarışı atlanır).
pub fn resize_hyprland_chooser_window_anchored(
    expanding: bool,
    target_w: i32,
    target_h: i32,
    pre_expand_anchor: &mut Option<(i32, i32)>,
    last_clamped_at: &mut Option<(i32, i32)>,
) -> bool {
    let Some(his) = discover_hyprland_instance() else {
        return false;
    };
    CHOOSER_USER_RESIZED.store(true, std::sync::atomic::Ordering::Relaxed);
    let w = target_w.max(520);
    let h = target_h.max(360);
    let my_pid = std::process::id() as u64;

    let Some(clients) = fetch_hyprctl_json_array(&his, "clients") else {
        return false;
    };
    let Some(geo) = find_chooser_window_geometry(&clients, my_pid) else {
        return false;
    };
    if !geo.floating && !ensure_window_floating_on(&his, &geo.addr) {
        return false;
    }

    let monitor_bounds = if expanding {
        geo.monitor.and_then(|mon_id| {
            fetch_hyprctl_json_array(&his, "monitors")
                .and_then(|mons| parse_hyprland_monitor_bounds(&mons, mon_id))
        })
    } else {
        None
    };

    let target_at = compute_right_anchored_resize_pos(
        geo.at,
        w,
        h,
        monitor_bounds,
        expanding,
        pre_expand_anchor,
        last_clamped_at,
    );

    apply_hyprland_window_resize_and_move(&his, &geo.addr, Some(target_at), w, h)
}

/// Hyprland üzerinde `arch-explorer-chooser` penceresini kullanıcının config'ine bağımlı kalmadan
/// otomatik float + ilk açılışta bir kez center + kompakt boyut moduna geçirir.
pub fn spawn_hyprland_float_watcher() {
    spawn_hyprland_float_watcher_with_size(860, 540);
}

/// Başlangıçta özel `(init_w, init_h)` boyutuyla (ör. otomatik açık önizleme genişliği) float watcher başlatır.
pub fn spawn_hyprland_float_watcher_with_size(init_w: i32, init_h: i32) {
    let Some(his) = discover_hyprland_instance() else {
        return;
    };
    CHOOSER_USER_RESIZED.store(false, std::sync::atomic::Ordering::Relaxed);
    ensure_hyprland_chooser_rules(&his);
    let my_pid = std::process::id() as u64;
    let w = init_w.max(520);
    let h = init_h.max(360);
    std::thread::spawn(move || {
        for tick in 0..80 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let Some(arr) = fetch_hyprctl_json_array(&his, "clients") else {
                continue;
            };
            if let Some(geo) = find_chooser_window_info(&arr, my_pid, tick >= 3) {
                if !geo.floating && !ensure_window_floating_on(&his, &geo.addr) {
                    continue;
                }
                if !CHOOSER_USER_RESIZED.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = apply_hyprland_window_resize_and_move(&his, &geo.addr, None, w, h);
                    let center_lua = build_hyprland_center_once_lua(&geo.addr);
                    if !hyprctl_eval_ok(&his, &center_lua) {
                        let _ = hyprctl_cmd(Some(&his), &["dispatch", "centerwindow", "1"]);
                    }
                }
                return;
            }
        }
    });
}

pub fn path_to_file_uri(path: &str) -> String {
    let mut encoded = String::from("file://");
    for byte in path.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '/' | '-' | '_' | '.' | '~') {
            encoded.push(ch);
        } else {
            encoded.push_str(&format!("%{:02X}", byte));
        }
    }
    encoded
}

/// `file://...` URI veya yerel dosya/klasör yolunu çözümler (`%XX` kodlarını açar).
pub fn file_uri_to_local_path(uri_or_path: &str) -> Option<String> {
    let raw = uri_or_path.trim();
    if raw.is_empty() {
        return None;
    }
    let body = if let Some(rest) = raw.strip_prefix("file://localhost") {
        rest
    } else if let Some(rest) = raw.strip_prefix("file://") {
        rest
    } else {
        raw
    };
    let mut bytes = Vec::with_capacity(body.len());
    let b = body.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(hex_str) = std::str::from_utf8(&b[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    bytes.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        bytes.push(b[i]);
        i += 1;
    }
    let decoded = String::from_utf8_lossy(&bytes).trim().to_string();
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

/// Verilen hedef normal bir dosyaysa `(ebeveyn_klasör, Some(dosya_yolu))`, klasörse `(yol, None)` döndürür.
pub fn resolve_open_dir_and_select(raw_target: &str) -> (String, Option<String>) {
    let local = file_uri_to_local_path(raw_target).unwrap_or_else(|| raw_target.to_string());
    let p = std::path::Path::new(&local);
    if p.is_file() {
        let dir = p
            .parent()
            .map(|d| d.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/".to_string());
        (dir, Some(local))
    } else {
        (local, None)
    }
}

fn spawn_and_reap(mut cmd: std::process::Command) {
    if let Ok(mut child) = cmd.spawn() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn spawn_arch_explorer_for_uris(uris: &[String]) {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("arch-explorer"));
    let mut launched_targets = Vec::new();
    for uri in uris {
        if let Some(path) = file_uri_to_local_path(uri) {
            if !launched_targets.contains(&path) {
                launched_targets.push(path);
            }
        }
    }
    if launched_targets.is_empty() {
        let mut cmd = std::process::Command::new(&exe);
        cmd.env("GTK_USE_PORTAL", "1");
        spawn_and_reap(cmd);
        return;
    }
    for path in launched_targets.into_iter().take(4) {
        let mut cmd = std::process::Command::new(&exe);
        cmd.env("GTK_USE_PORTAL", "1").arg(&path);
        spawn_and_reap(cmd);
    }
}

fn path_from_owned_fd(fd: &zbus::zvariant::OwnedFd) -> Option<PathBuf> {
    use std::os::fd::AsRawFd;
    let link = format!("/proc/self/fd/{}", fd.as_raw_fd());
    std::fs::read_link(&link).ok()
}

fn cbytes_to_path_string(bytes: &[u8]) -> Option<String> {
    let trimmed = if let Some(nul_pos) = bytes.iter().position(|&b| b == 0) {
        &bytes[..nul_pos]
    } else {
        bytes
    };
    let s = String::from_utf8_lossy(trimmed).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn extract_string_opt(opts: &HashMap<String, zbus::zvariant::OwnedValue>, key: &str) -> Option<String> {
    let v = opts.get(key)?;
    match &**v {
        zbus::zvariant::Value::Str(s) if !s.is_empty() => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn extract_bool_opt(opts: &HashMap<String, zbus::zvariant::OwnedValue>, key: &str) -> bool {
    opts.get(key)
        .map(|v| matches!(&**v, zbus::zvariant::Value::Bool(true)))
        .unwrap_or(false)
}

fn extract_bytes_opt(opts: &HashMap<String, zbus::zvariant::OwnedValue>, key: &str) -> Option<String> {
    let v = opts.get(key)?;
    let raw: Vec<u8> = match &**v {
        zbus::zvariant::Value::Array(arr) => arr
            .iter()
            .filter_map(|item| match item {
                zbus::zvariant::Value::U8(b) => Some(*b),
                _ => None,
            })
            .collect(),
        _ => return None,
    };
    cbytes_to_path_string(&raw)
}

fn extract_filters_opt(opts: &HashMap<String, zbus::zvariant::OwnedValue>) -> Vec<FileFilterSpec> {
    let Some(v) = opts.get("filters") else {
        return Vec::new();
    };
    let zbus::zvariant::Value::Array(arr) = &**v else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in arr.iter() {
        let zbus::zvariant::Value::Structure(st) = entry else {
            continue;
        };
        let fields = st.fields();
        if fields.len() < 2 {
            continue;
        }
        let name = match &fields[0] {
            zbus::zvariant::Value::Str(s) => s.as_str().to_string(),
            _ => continue,
        };
        let zbus::zvariant::Value::Array(pats) = &fields[1] else {
            continue;
        };
        let mut patterns = Vec::new();
        for p_item in pats.iter() {
            let zbus::zvariant::Value::Structure(pst) = p_item else {
                continue;
            };
            let pf = pst.fields();
            if pf.len() >= 2 {
                if let zbus::zvariant::Value::Str(s) = &pf[1] {
                    if !s.is_empty() {
                        patterns.push(s.as_str().to_string());
                    }
                }
            }
        }
        out.push(FileFilterSpec { name, patterns });
    }
    out
}

fn extract_bytes_array_opt(opts: &HashMap<String, zbus::zvariant::OwnedValue>, key: &str) -> Vec<String> {
    let Some(v) = opts.get(key) else {
        return Vec::new();
    };
    let zbus::zvariant::Value::Array(arr) = &**v else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr.iter() {
        match item {
            zbus::zvariant::Value::Array(inner) => {
                let raw: Vec<u8> = inner
                    .iter()
                    .filter_map(|b| match b {
                        zbus::zvariant::Value::U8(v) => Some(*v),
                        _ => None,
                    })
                    .collect();
                if let Some(s) = cbytes_to_path_string(&raw) {
                    out.push(s);
                }
            }
            zbus::zvariant::Value::Str(s) if !s.is_empty() => {
                out.push(s.as_str().to_string());
            }
            _ => {}
        }
    }
    out
}

fn extract_filter_name_opt(opts: &HashMap<String, zbus::zvariant::OwnedValue>, key: &str) -> Option<String> {
    let v = opts.get(key)?;
    let zbus::zvariant::Value::Structure(st) = &**v else {
        return None;
    };
    match st.fields().first()? {
        zbus::zvariant::Value::Str(s) if !s.is_empty() => Some(s.as_str().to_string()),
        _ => None,
    }
}

pub fn build_spec_from_portal_options(
    mode: FileChooserMode,
    title: &str,
    options: &HashMap<String, zbus::zvariant::OwnedValue>,
) -> FileChooserSpec {
    let mut spec = FileChooserSpec::default();
    spec.mode = mode;
    spec.title = if title.trim().is_empty() {
        match mode {
            FileChooserMode::SaveFile | FileChooserMode::SaveFiles => "Dosya Kaydet".into(),
            FileChooserMode::SelectFolder => "Klasör Seç".into(),
            FileChooserMode::OpenFile => "Dosya Seç".into(),
        }
    } else {
        title.to_string()
    };
    spec.accept_label = extract_string_opt(options, "accept_label").unwrap_or_else(|| match mode {
        FileChooserMode::SaveFile | FileChooserMode::SaveFiles => "Kaydet".into(),
        _ => "Aç".into(),
    });
    spec.multiple = extract_bool_opt(options, "multiple");
    spec.directory = extract_bool_opt(options, "directory")
        || mode == FileChooserMode::SelectFolder
        || mode == FileChooserMode::SaveFiles;
    if mode != FileChooserMode::SaveFiles && spec.directory {
        spec.mode = FileChooserMode::SelectFolder;
    }
    if let Some(raw_folder) = extract_bytes_opt(options, "current_folder")
        .or_else(|| extract_string_opt(options, "current_folder"))
    {
        let folder = file_uri_to_local_path(&raw_folder).unwrap_or(raw_folder);
        if std::path::Path::new(&folder).is_dir() {
            spec.current_folder = folder;
        }
    }
    if let Some(raw_file) = extract_bytes_opt(options, "current_file")
        .or_else(|| extract_string_opt(options, "current_file"))
    {
        let file_p = file_uri_to_local_path(&raw_file).unwrap_or(raw_file);
        let p = PathBuf::from(&file_p);
        if let Some(parent) = p.parent().filter(|d| d.is_dir()) {
            spec.current_folder = parent.to_string_lossy().to_string();
        }
        if let Some(fname) = p.file_name() {
            spec.current_name = fname.to_string_lossy().to_string();
        }
    }
    if let Some(name) = extract_string_opt(options, "current_name") {
        spec.current_name = name;
    }
    if mode == FileChooserMode::SaveFiles {
        spec.save_files_names = extract_bytes_array_opt(options, "files");
        if spec.current_name.is_empty() && !spec.save_files_names.is_empty() {
            spec.current_name = spec.save_files_names.join(", ");
        }
    }
    spec.filters = extract_filters_opt(options);
    if let Some(cf_name) = extract_filter_name_opt(options, "current_filter") {
        if let Some(pos) = spec.filters.iter().position(|f| f.name == cf_name) {
            if pos > 0 {
                let f = spec.filters.remove(pos);
                spec.filters.insert(0, f);
            }
        }
    }
    spec
}

struct PortalRequestHandle {
    cancelled: Arc<AtomicBool>,
    child: Arc<Mutex<Option<std::process::Child>>>,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl PortalRequestHandle {
    async fn close(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.child.lock() {
            if let Some(ref mut ch) = *guard {
                let _ = ch.kill();
            }
        }
    }
}

struct ArchExplorerPortalBackend;

impl ArchExplorerPortalBackend {
    async fn invoke_chooser(
        conn: &zbus::Connection,
        handle: zbus::zvariant::ObjectPath<'_>,
        spec: FileChooserSpec,
    ) -> zbus::fdo::Result<(u32, HashMap<String, zbus::zvariant::OwnedValue>)> {
        let req_id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1);
        let spec_path = std::env::temp_dir().join(format!("ae_portal_spec_{}.json", req_id));
        let out_path = std::env::temp_dir().join(format!("ae_portal_out_{}.json", req_id));

        let mut spec_with_out = spec;
        spec_with_out.result_file = Some(out_path.to_string_lossy().to_string());
        if let Ok(json) = serde_json::to_string(&spec_with_out) {
            if std::fs::write(&spec_path, json).is_err() {
                return Ok((2, HashMap::new()));
            }
        } else {
            return Ok((2, HashMap::new()));
        }

        let cancelled = Arc::new(AtomicBool::new(false));
        let child_slot: Arc<Mutex<Option<std::process::Child>>> = Arc::new(Mutex::new(None));
        let req_iface = PortalRequestHandle {
            cancelled: cancelled.clone(),
            child: child_slot.clone(),
        };
        let handle_owned = handle.to_owned();
        let _ = conn.object_server().at(&handle_owned, req_iface).await;

        if let Some(his) = discover_hyprland_instance() {
            ensure_hyprland_chooser_rules(&his);
        }

        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("arch-explorer"));
        let spawn_res = std::process::Command::new(exe)
            .arg("--file-chooser")
            .arg("--spec-file")
            .arg(&spec_path)
            .spawn();

        match spawn_res {
            Ok(child) => {
                if let Ok(mut guard) = child_slot.lock() {
                    *guard = Some(child);
                }
            }
            Err(_) => {
                let _ = conn.object_server().remove::<PortalRequestHandle, _>(&handle_owned).await;
                let _ = std::fs::remove_file(&spec_path);
                let _ = std::fs::remove_file(&out_path);
                return Ok((2, HashMap::new()));
            }
        }

        let wait_child = child_slot.clone();
        let _ = tokio::task::spawn_blocking(move || {
            loop {
                if cancelled.load(Ordering::SeqCst) {
                    let mut guard = wait_child.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(ref mut ch) = *guard {
                        let _ = ch.kill();
                        let _ = ch.wait();
                    }
                    break;
                }
                let done = {
                    let mut guard = wait_child.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(ref mut ch) = *guard {
                        matches!(ch.try_wait(), Ok(Some(_)) | Err(_))
                    } else {
                        true
                    }
                };
                if done {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
        })
        .await;

        let _ = conn.object_server().remove::<PortalRequestHandle, _>(&handle_owned).await;
        let _ = std::fs::remove_file(&spec_path);

        let parsed: Option<FileChooserResult> = std::fs::read_to_string(&out_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());
        let _ = std::fs::remove_file(&out_path);

        match parsed {
            Some(res) if res.accepted && !res.paths.is_empty() => {
                let uris: Vec<String> = res.paths.iter().map(|p| path_to_file_uri(p)).collect();
                let mut map: HashMap<String, zbus::zvariant::OwnedValue> = HashMap::new();
                if let Ok(val) = zbus::zvariant::OwnedValue::try_from(zbus::zvariant::Value::from(uris)) {
                    map.insert("uris".to_string(), val);
                }
                if let Ok(wval) = zbus::zvariant::OwnedValue::try_from(zbus::zvariant::Value::from(true)) {
                    map.insert("writable".to_string(), wval);
                }
                Ok((0, map))
            }
            _ => Ok((1, HashMap::new())),
        }
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl ArchExplorerPortalBackend {
    #[zbus(property)]
    async fn version(&self) -> u32 {
        3
    }

    async fn open_file(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        handle: zbus::zvariant::ObjectPath<'_>,
        app_id: &str,
        _parent_window: &str,
        title: &str,
        options: HashMap<String, zbus::zvariant::OwnedValue>,
    ) -> zbus::fdo::Result<(u32, HashMap<String, zbus::zvariant::OwnedValue>)> {
        log::info!("Portal OpenFile requested (app_id={}, title={})", app_id, title);
        let spec = build_spec_from_portal_options(FileChooserMode::OpenFile, title, &options);
        Self::invoke_chooser(conn, handle, spec).await
    }

    async fn save_file(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        handle: zbus::zvariant::ObjectPath<'_>,
        app_id: &str,
        _parent_window: &str,
        title: &str,
        options: HashMap<String, zbus::zvariant::OwnedValue>,
    ) -> zbus::fdo::Result<(u32, HashMap<String, zbus::zvariant::OwnedValue>)> {
        log::info!("Portal SaveFile requested (app_id={}, title={})", app_id, title);
        let spec = build_spec_from_portal_options(FileChooserMode::SaveFile, title, &options);
        Self::invoke_chooser(conn, handle, spec).await
    }

    async fn save_files(
        &self,
        #[zbus(connection)] conn: &zbus::Connection,
        handle: zbus::zvariant::ObjectPath<'_>,
        app_id: &str,
        _parent_window: &str,
        title: &str,
        options: HashMap<String, zbus::zvariant::OwnedValue>,
    ) -> zbus::fdo::Result<(u32, HashMap<String, zbus::zvariant::OwnedValue>)> {
        log::info!("Portal SaveFiles requested (app_id={}, title={})", app_id, title);
        let spec = build_spec_from_portal_options(FileChooserMode::SaveFiles, title, &options);
        Self::invoke_chooser(conn, handle, spec).await
    }
}

struct ArchExplorerOpenUriBackend;

#[zbus::interface(name = "org.freedesktop.impl.portal.OpenURI")]
impl ArchExplorerOpenUriBackend {
    #[zbus(property)]
    async fn version(&self) -> u32 {
        4
    }

    async fn open_uri(
        &self,
        _handle: zbus::zvariant::ObjectPath<'_>,
        app_id: &str,
        _parent_window: &str,
        uri: &str,
        _options: HashMap<String, zbus::zvariant::OwnedValue>,
    ) -> zbus::fdo::Result<(u32, HashMap<String, zbus::zvariant::OwnedValue>)> {
        log::info!("Portal OpenURI requested (app_id={}, uri={})", app_id, uri);
        if let Some(local) = file_uri_to_local_path(uri) {
            if std::path::Path::new(&local).is_dir() {
                spawn_arch_explorer_for_uris(&[uri.to_string()]);
                return Ok((0, HashMap::new()));
            }
            let _ = crate::backend::open_with::open_file_smart(&local);
            return Ok((0, HashMap::new()));
        }
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.env("GTK_USE_PORTAL", "1").arg(uri);
        spawn_and_reap(cmd);
        Ok((0, HashMap::new()))
    }

    async fn open_file(
        &self,
        _handle: zbus::zvariant::ObjectPath<'_>,
        app_id: &str,
        _parent_window: &str,
        fd: zbus::zvariant::OwnedFd,
        _options: HashMap<String, zbus::zvariant::OwnedValue>,
    ) -> zbus::fdo::Result<(u32, HashMap<String, zbus::zvariant::OwnedValue>)> {
        if let Some(p) = path_from_owned_fd(&fd) {
            let ps = p.to_string_lossy().to_string();
            log::info!("Portal OpenURI.OpenFile requested (app_id={}, path={})", app_id, ps);
            if p.is_dir() {
                spawn_arch_explorer_for_uris(&[path_to_file_uri(&ps)]);
            } else {
                let _ = crate::backend::open_with::open_file_smart(&ps);
            }
            return Ok((0, HashMap::new()));
        }
        Ok((2, HashMap::new()))
    }

    async fn open_directory(
        &self,
        _handle: zbus::zvariant::ObjectPath<'_>,
        app_id: &str,
        _parent_window: &str,
        fd: zbus::zvariant::OwnedFd,
        _options: HashMap<String, zbus::zvariant::OwnedValue>,
    ) -> zbus::fdo::Result<(u32, HashMap<String, zbus::zvariant::OwnedValue>)> {
        if let Some(p) = path_from_owned_fd(&fd) {
            let ps = p.to_string_lossy().to_string();
            log::info!("Portal OpenURI.OpenDirectory requested (app_id={}, path={})", app_id, ps);
            spawn_arch_explorer_for_uris(&[path_to_file_uri(&ps)]);
            return Ok((0, HashMap::new()));
        }
        Ok((2, HashMap::new()))
    }
}

struct ArchExplorerFileManager1;

#[zbus::interface(name = "org.freedesktop.FileManager1")]
impl ArchExplorerFileManager1 {
    async fn show_folders(&self, uris: Vec<String>, _startup_id: &str) -> zbus::fdo::Result<()> {
        log::info!("FileManager1 ShowFolders requested: {:?}", uris);
        spawn_arch_explorer_for_uris(&uris);
        Ok(())
    }

    async fn show_items(&self, uris: Vec<String>, _startup_id: &str) -> zbus::fdo::Result<()> {
        log::info!("FileManager1 ShowItems requested: {:?}", uris);
        spawn_arch_explorer_for_uris(&uris);
        Ok(())
    }

    async fn show_item_properties(&self, uris: Vec<String>, _startup_id: &str) -> zbus::fdo::Result<()> {
        log::info!("FileManager1 ShowItemProperties requested: {:?}", uris);
        spawn_arch_explorer_for_uris(&uris);
        Ok(())
    }
}

pub fn run_xdg_portal_daemon() -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Tokio runtime error: {}", e))?;

    rt.block_on(async {
        let conn = zbus::Connection::session()
            .await
            .map_err(|e| format!("Session D-Bus connection failed: {}", e))?;

        conn.object_server()
            .at("/org/freedesktop/portal/desktop", ArchExplorerPortalBackend)
            .await
            .map_err(|e| format!("Portal object export failed: {}", e))?;

        conn.object_server()
            .at("/org/freedesktop/portal/desktop", ArchExplorerOpenUriBackend)
            .await
            .map_err(|e| format!("OpenURI portal object export failed: {}", e))?;

        conn.object_server()
            .at("/org/freedesktop/FileManager1", ArchExplorerFileManager1)
            .await
            .map_err(|e| format!("FileManager1 object export failed: {}", e))?;

        conn.request_name("org.freedesktop.impl.portal.desktop.arch-explorer")
            .await
            .map_err(|e| format!("Portal bus name request failed: {}", e))?;

        let fm_flags = zbus::fdo::RequestNameFlags::ReplaceExisting
            | zbus::fdo::RequestNameFlags::AllowReplacement;
        if let Err(e) = conn.request_name_with_flags("org.freedesktop.FileManager1", fm_flags).await {
            log::warn!("org.freedesktop.FileManager1 bus name alınamadı: {}", e);
        } else {
            log::info!("Arch Explorer org.freedesktop.FileManager1 D-Bus servisini devraldı");
        }

        log::info!("Arch Explorer XDG Desktop FileChooser Portal listening on D-Bus");
        std::future::pending::<()>().await;
        Ok(())
    })
}

pub fn portal_install_status() -> (bool, bool, bool) {
    let sys_portal = std::path::Path::new("/usr/share/xdg-desktop-portal/portals/arch-explorer.portal").exists();
    let dbus_svc = std::path::Path::new("/usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.arch-explorer.service").exists()
        || dirs::data_dir()
            .map(|d| d.join("dbus-1/services/org.freedesktop.impl.portal.desktop.arch-explorer.service").exists())
            .unwrap_or(false);
    let conf = dirs::config_dir()
        .map(|c| {
            let p = c.join("xdg-desktop-portal/hyprland-portals.conf");
            std::fs::read_to_string(p).map(|s| s.contains("arch-explorer")).unwrap_or(false)
        })
        .unwrap_or(false);
    (sys_portal, dbus_svc, conf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_parse_filter_matching_and_file_uri() {
        let args: Vec<String> = vec![
            "arch-explorer",
            "--file-chooser",
            "--multiple",
            "--title",
            "Ek Seç",
            "--accept",
            "Yükle",
            "--dir",
            "/tmp",
            "--current-name",
            "rapor.png",
            "--filter",
            "Görseller|*.png;*.jpg",
            "--filter",
            "Rust|*.rs",
            "--result-file",
            "/tmp/chooser_res.json",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let spec = parse_file_chooser_cli(&args).expect("spec should parse");
        assert_eq!(spec.mode, FileChooserMode::OpenFile);
        assert!(spec.multiple);
        assert_eq!(spec.title, "Ek Seç");
        assert_eq!(spec.accept_label, "Yükle");
        assert_eq!(spec.current_folder, "/tmp");
        assert_eq!(spec.current_name, "rapor.png");
        assert_eq!(spec.filters.len(), 2);
        assert_eq!(spec.filters[0].patterns, vec!["*.png", "*.jpg"]);
        assert_eq!(spec.result_file.as_deref(), Some("/tmp/chooser_res.json"));

        let st = FileChooserState::from_spec(spec);
        let mk_entry = |name: &str, is_dir: bool, mime: &str| crate::backend::fs_ops::FileEntry {
            name: name.into(),
            path: format!("/tmp/{}", name),
            is_dir,
            is_symlink: false,
            size: 10,
            modified: String::new(),
            created: String::new(),
            accessed: String::new(),
            permissions: String::new(),
            mime_type: mime.into(),
            extension: String::new(),
            hidden: false,
            is_executable: false,
        };
        assert!(st.entry_visible(&mk_entry("alt_klasor", true, "inode/directory")));
        assert!(st.entry_visible(&mk_entry("FOTO.PNG", false, "image/png")));
        assert!(!st.entry_visible(&mk_entry("notes.txt", false, "text/plain")));

        assert_eq!(
            path_to_file_uri("/home/aiuser/arch-explorer(euguine)/dosya adı.rs"),
            "file:///home/aiuser/arch-explorer%28euguine%29/dosya%20ad%C4%B1.rs"
        );
    }
}
