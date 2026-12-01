// src/theme/external_style.rs
// Harici SCSS (eww tarzı) ve Lua (Hyprland tarzı) tema ayrıştırıcısı.
// Kullanıcılar `~/.config/arch-explorer/themes/<tema_adi>/theme.scss` veya `theme.lua`
// dosyalarını düzenleyerek uygulamayı yeniden derlemeden görünümü tamamen özelleştirebilir.

use std::collections::HashMap;
use std::path::Path;
use crate::theme::types::AexTheme;

/// RGB / RGBA / Hex değerini `.aex` hex string biçimine (`#rrggbb` / `#rrggbbaa`) dönüştürür.
pub fn normalize_color_token(raw: &str) -> Option<String> {
    let s = raw.trim().trim_matches('"').trim_matches('\'').trim();
    if s.is_empty() {
        return None;
    }
    if s.starts_with('#') {
        let hex = s.trim_start_matches('#');
        if matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(format!("#{}", hex.to_lowercase()));
        }
        return None;
    }
    let lower = s.to_lowercase();
    if let Some(inner) = lower.strip_prefix("rgba(").and_then(|v| v.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 4 {
            let r = parts[0].parse::<u8>().ok()?;
            let g = parts[1].parse::<u8>().ok()?;
            let b = parts[2].parse::<u8>().ok()?;
            let a_raw = parts[3].parse::<f32>().ok()?;
            let a = if a_raw <= 1.0 {
                (a_raw.clamp(0.0, 1.0) * 255.0).round() as u8
            } else {
                a_raw.clamp(0.0, 255.0).round() as u8
            };
            return Some(format!("#{:02x}{:02x}{:02x}{:02x}", r, g, b, a));
        }
    }
    if let Some(inner) = lower.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 3 {
            let r = parts[0].parse::<u8>().ok()?;
            let g = parts[1].parse::<u8>().ok()?;
            let b = parts[2].parse::<u8>().ok()?;
            return Some(format!("#{:02x}{:02x}{:02x}", r, g, b));
        }
    }
    None
}

fn clean_str_val(raw: &str) -> String {
    let mut s = raw.trim().trim_end_matches(';').trim_end_matches(',').trim();
    if let Some(inner) = s.strip_prefix("url(").and_then(|v| v.strip_suffix(')')) {
        s = inner.trim();
    }
    s.trim_matches('"').trim_matches('\'').trim().to_string()
}

fn parse_f32_token(raw: &str) -> Option<f32> {
    let s = clean_str_val(raw)
        .trim_end_matches("px")
        .trim_end_matches("dp")
        .trim_end_matches("rem")
        .trim()
        .to_string();
    s.parse::<f32>().ok()
}

fn parse_bool_token(raw: &str) -> Option<bool> {
    match clean_str_val(raw).to_lowercase().as_str() {
        "true" | "yes" | "1" | "on" => Some(true),
        "false" | "no" | "0" | "off" => Some(false),
        _ => None,
    }
}

fn expand_vars(mut val: String, vars: &HashMap<String, String>) -> String {
    // Birden fazla `$var` referansını çöz
    let mut keys: Vec<&String> = vars.keys().collect();
    keys.sort_by_key(|b| std::cmp::Reverse(b.len()));
    for k in keys {
        if val.contains(k.as_str()) {
            val = val.replace(k.as_str(), &vars[k]);
        }
    }
    val
}

fn apply_property(theme: &mut AexTheme, section: &str, key_raw: &str, val_raw: &str) {
    let sec = section.trim().trim_start_matches('.').trim_start_matches('#').to_lowercase();
    let key = key_raw.trim().to_lowercase().replace('_', "-");
    let cleaned = clean_str_val(val_raw);

    // Ortak renk alanları (`@section` / top-level fark etmeksizin tanınanlar)
    let color_opt = || normalize_color_token(&cleaned);

    match (sec.as_str(), key.as_str()) {
        ("meta", "name") | ("theme", "name") => theme.meta.name = cleaned,
        ("meta", "author") | ("theme", "author") => theme.meta.author = cleaned,
        ("meta", "version") | ("theme", "version") => theme.meta.version = cleaned,
        ("meta", "description") | ("theme", "description") => theme.meta.description = cleaned,

        // Colors
        (_, "bg-base") | ("window", "background") | ("window", "background-color") => {
            if let Some(c) = color_opt() { theme.colors.bg_base = c; }
        }
        (_, "bg-mantle") | ("sidebar", "background") | ("sidebar", "background-color") => {
            if let Some(c) = color_opt() { theme.colors.bg_mantle = c; }
        }
        (_, "bg-crust") => {
            if let Some(c) = color_opt() { theme.colors.bg_crust = c; }
        }
        (_, "bg-surface0") | ("card", "background") | ("card", "background-color")
        | ("file-card", "background") | ("file-card", "background-color") => {
            if let Some(c) = color_opt() { theme.colors.bg_surface0 = c; }
        }
        (_, "bg-surface1") | ("card", "hover-background") | ("file-card", "hover-background") => {
            if let Some(c) = color_opt() { theme.colors.bg_surface1 = c; }
        }
        (_, "bg-surface2") | ("card", "selected-background") => {
            if let Some(c) = color_opt() { theme.colors.bg_surface2 = c; }
        }
        (_, "accent") | (_, "primary") => {
            if let Some(c) = color_opt() { theme.colors.accent = c; }
        }
        (_, "accent-dim") | (_, "secondary") => {
            if let Some(c) = color_opt() { theme.colors.accent_dim = c; }
        }
        (_, "accent-glow") => {
            if let Some(c) = color_opt() { theme.colors.accent_glow = c; }
        }
        (_, "text-primary") | ("window", "color") | ("colors", "text") => {
            if let Some(c) = color_opt() { theme.colors.text_primary = c; }
        }
        (_, "text-secondary") => {
            if let Some(c) = color_opt() { theme.colors.text_secondary = c; }
        }
        (_, "text-hint") => {
            if let Some(c) = color_opt() { theme.colors.text_hint = c; }
        }
        (_, "text-disabled") => {
            if let Some(c) = color_opt() { theme.colors.text_disabled = c; }
        }
        (_, "success") => {
            if let Some(c) = color_opt() { theme.colors.success = c; }
        }
        (_, "warning") => {
            if let Some(c) = color_opt() { theme.colors.warning = c; }
        }
        (_, "danger") | (_, "error") => {
            if let Some(c) = color_opt() { theme.colors.danger = c; }
        }
        (_, "info") => {
            if let Some(c) = color_opt() { theme.colors.info = c; }
        }
        (_, "border") | (_, "border-color") => {
            if let Some(c) = color_opt() { theme.colors.border = c; }
        }
        (_, "border-focus") => {
            if let Some(c) = color_opt() { theme.colors.border_focus = c; }
        }

        // Effects & Opacity
        ("window", "opacity") | (_, "window-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.effects.window_opacity = v.clamp(0.1, 1.0); }
        }
        ("sidebar", "opacity") | (_, "sidebar-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.effects.sidebar_opacity = v.clamp(0.1, 1.0); }
        }
        ("panel", "opacity") | (_, "panel-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.effects.panel_opacity = v.clamp(0.1, 1.0); }
        }
        ("card", "opacity") | ("file-card", "opacity") | (_, "card-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.effects.card_opacity = v.clamp(0.1, 1.0); }
        }
        ("toolbar", "opacity") | (_, "toolbar-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.effects.toolbar_opacity = v.clamp(0.1, 1.0); }
        }
        (_, "glass-panels") | ("window", "glass") => {
            if let Some(b) = parse_bool_token(&cleaned) { theme.effects.glass_panels = b; }
        }
        (_, "blur-radius") | ("window", "blur") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.effects.blur_radius = v.clamp(0.0, 64.0) as u32; }
        }

        // Shape / Typography / Layout
        ("card", "border-radius") | ("file-card", "border-radius") | (_, "radius-md") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.shape.radius_md = v.clamp(0.0, 32.0); }
        }
        ("window", "border-radius") | (_, "radius-lg") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.shape.radius_lg = v.clamp(0.0, 32.0); }
        }
        (_, "radius-sm") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.shape.radius_sm = v.clamp(0.0, 24.0); }
        }
        ("sidebar", "width") | (_, "sidebar-width") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.layout.sidebar_width = v.clamp(120.0, 380.0); }
        }
        (_, "grid-item-size") | ("file-grid", "item-size") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.layout.grid_item_size = v.clamp(60.0, 180.0); }
        }
        (_, "grid-gap") | ("file-grid", "gap") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.layout.grid_gap = v.clamp(4.0, 40.0); }
        }
        (_, "font-family") | (_, "font-ui") => theme.typography.font_ui = cleaned,
        (_, "font-mono") | (_, "mono-font") => theme.typography.font_mono = cleaned,
        ("window", "font-size") | (_, "font-size") | (_, "size-base") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.typography.size_base = v.clamp(10.0, 24.0); }
        }

        // Visual Assets — Wallpaper, Sidebar Art, Animated GIF Mascots
        ("wallpaper", "src") | ("wallpaper", "image") | ("wallpaper", "background-image")
        | ("canvas-wallpaper", "src") | ("canvas-wallpaper", "background-image") | (_, "wallpaper") => {
            theme.assets.wallpaper = cleaned;
        }
        ("wallpaper", "opacity") | ("canvas-wallpaper", "opacity") | (_, "wallpaper-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.assets.wallpaper_opacity = v.clamp(0.0, 1.0); }
        }
        ("wallpaper", "tint") | ("wallpaper", "tint-color") | (_, "wallpaper-tint") => {
            if let Some(c) = color_opt() { theme.assets.wallpaper_tint = c; }
        }
        ("wallpaper", "tint-opacity") | (_, "wallpaper-tint-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.assets.wallpaper_tint_opacity = v.clamp(0.0, 1.0); }
        }
        ("wallpaper", "fit") | ("wallpaper", "background-size") | (_, "wallpaper-fit") => {
            theme.assets.wallpaper_fit = cleaned.to_lowercase();
        }
        ("sidebar", "background-image") | ("sidebar", "image") | (_, "sidebar-image") => {
            theme.assets.sidebar_image = cleaned;
        }
        ("sidebar", "image-opacity") | (_, "sidebar-image-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.assets.sidebar_image_opacity = v.clamp(0.0, 1.0); }
        }
        ("preview", "background-image") | ("preview", "image") | (_, "preview-image") => {
            theme.assets.preview_image = cleaned;
        }
        ("preview", "image-opacity") | ("preview", "opacity") | (_, "preview-image-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.assets.preview_image_opacity = v.clamp(0.0, 1.0); }
        }
        ("mascot", "src") | ("mascot", "image") | ("mascot", "gif")
        | ("mascot-gif", "src") | (_, "mascot-gif") | (_, "mascot") => {
            theme.assets.mascot_gif = cleaned;
        }
        ("mascot", "position") | (_, "mascot-position") => {
            theme.assets.mascot_position = cleaned.to_lowercase();
        }
        ("mascot", "size") | ("mascot", "width") | (_, "mascot-size") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.assets.mascot_size = v.clamp(48.0, 320.0); }
        }
        ("mascot", "opacity") | (_, "mascot-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.assets.mascot_opacity = v.clamp(0.05, 1.0); }
        }
        ("mascot", "frame") | ("mascot", "box") | (_, "mascot-frame") => {
            if let Some(b) = parse_bool_token(&cleaned) { theme.assets.mascot_frame = b; }
        }
        ("banner", "src") | ("banner", "image") | (_, "banner-image") => {
            theme.assets.banner_image = cleaned;
        }
        ("card", "glow-opacity") | ("file-card", "glow-opacity") | (_, "card-glow-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.assets.card_glow_opacity = v.clamp(0.0, 1.0); }
        }

        // Kullanıcı Teması (SCSS/Lua) Okunabilirlik & Klasör Etiketi Kancaları
        ("sidebar", "backdrop") | ("sidebar", "backdrop-opacity")
        | (_, "sidebar-backdrop") | (_, "sidebar-backdrop-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) {
                theme.effects.sidebar_backdrop_opacity = v.clamp(0.0, 1.0);
            } else if let Some(b) = parse_bool_token(&cleaned) {
                theme.effects.sidebar_backdrop_opacity = if b { 0.45 } else { 0.0 };
            }
        }
        ("sidebar", "backdrop-color") | (_, "sidebar-backdrop-color") => {
            if let Some(c) = color_opt() { theme.effects.sidebar_backdrop_color = c; }
        }
        ("preview", "backdrop") | ("preview", "backdrop-opacity")
        | (_, "preview-backdrop") | (_, "preview-backdrop-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) {
                theme.effects.preview_backdrop_opacity = v.clamp(0.0, 1.0);
            } else if let Some(b) = parse_bool_token(&cleaned) {
                theme.effects.preview_backdrop_opacity = if b { 0.40 } else { 0.0 };
            }
        }
        (_, "text-shadow") | (_, "text-shadow-enabled") | ("sidebar", "text-shadow") => {
            if let Some(b) = parse_bool_token(&cleaned) { theme.effects.text_shadow_enabled = b; }
        }
        (_, "text-shadow-color") | ("sidebar", "text-shadow-color") => {
            if let Some(c) = color_opt() { theme.effects.text_shadow_color = c; }
        }
        ("sidebar", "show-tags") | (_, "show-tags") => {
            if let Some(b) = parse_bool_token(&cleaned) { theme.sidebar.show_tags = b; }
        }
        ("file-card", "folder-cover") | ("card", "folder-cover")
        | (_, "folder-cover") | (_, "folder-cover-enabled") => {
            if let Some(b) = parse_bool_token(&cleaned) { theme.effects.folder_cover_enabled = b; }
        }
        ("file-card", "folder-cover-opacity") | ("card", "folder-cover-opacity")
        | (_, "folder-cover-opacity") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.effects.folder_cover_opacity = v.clamp(0.05, 1.0); }
        }
        (_, "tag-red") | ("tags", "red") => { if let Some(c) = color_opt() { theme.colors.tag_red = c; } }
        (_, "tag-amber") | ("tags", "amber") => { if let Some(c) = color_opt() { theme.colors.tag_amber = c; } }
        (_, "tag-green") | ("tags", "green") => { if let Some(c) = color_opt() { theme.colors.tag_green = c; } }
        (_, "tag-blue") | ("tags", "blue") => { if let Some(c) = color_opt() { theme.colors.tag_blue = c; } }
        (_, "tag-purple") | ("tags", "purple") => { if let Some(c) = color_opt() { theme.colors.tag_purple = c; } }
        (_, "tag-pink") | ("tags", "pink") => { if let Some(c) = color_opt() { theme.colors.tag_pink = c; } }
        _ => {}
    }
}

fn strip_scss_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut in_str: Option<char> = None;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(q) = in_str {
            out.push(ch);
            if ch == q && (i == 0 || chars[i - 1] != '\\') {
                in_str = None;
            }
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_str = Some(ch);
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

/// eww tarzı SCSS (`$var: val;`, `selector { prop: val; }` + iç içe seçiciler) uygular.
pub fn apply_scss_str(theme: &mut AexTheme, scss: &str) {
    let cleaned = strip_scss_comments(scss);
    let mut vars: HashMap<String, String> = HashMap::new();
    let mut stack: Vec<String> = Vec::new();
    let mut buf = String::new();
    let mut in_str: Option<char> = None;

    for ch in cleaned.chars() {
        if let Some(q) = in_str {
            buf.push(ch);
            if ch == q {
                in_str = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_str = Some(ch);
            buf.push(ch);
            continue;
        }

        match ch {
            '{' => {
                let selector = buf.trim().to_string();
                buf.clear();
                let seg = selector
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_start_matches('&')
                    .trim()
                    .to_string();
                stack.push(seg);
            }
            '}' => {
                let tail = buf.trim().to_string();
                buf.clear();
                if let Some((k, v)) = tail.split_once(':') {
                    let expanded = expand_vars(v.trim().to_string(), &vars);
                    let sec = stack.last().map(|s| s.as_str()).unwrap_or("");
                    if k.trim().starts_with('$') {
                        vars.insert(k.trim().to_string(), clean_str_val(&expanded));
                    } else {
                        apply_property(theme, sec, k, &expanded);
                    }
                }
                stack.pop();
            }
            ';' => {
                let stmt = buf.trim().to_string();
                buf.clear();
                if stmt.is_empty() || stmt.starts_with('@') {
                    continue;
                }
                if let Some((k, v)) = stmt.split_once(':') {
                    let key_trimmed = k.trim();
                    let expanded = expand_vars(v.trim().to_string(), &vars);
                    if key_trimmed.starts_with('$') {
                        vars.insert(key_trimmed.to_string(), clean_str_val(&expanded));
                    } else {
                        let sec = stack.last().map(|s| s.as_str()).unwrap_or("");
                        apply_property(theme, sec, key_trimmed, &expanded);
                    }
                }
            }
            _ => buf.push(ch),
        }
    }
}

fn strip_lua_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.lines() {
        let mut in_str: Option<char> = None;
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let ch = chars[i];
            if let Some(q) = in_str {
                out.push(ch);
                if ch == q && (i == 0 || chars[i - 1] != '\\') {
                    in_str = None;
                }
                i += 1;
                continue;
            }
            if ch == '"' || ch == '\'' {
                in_str = Some(ch);
                out.push(ch);
                i += 1;
                continue;
            }
            if ch == '-' && i + 1 < chars.len() && chars[i + 1] == '-' {
                break;
            }
            out.push(ch);
            i += 1;
        }
        out.push('\n');
    }
    out
}

/// Hyprland Lua config benzeri (`local cyan = "#00f5d4"`, `aex.theme({ colors = { ... }, assets = { ... } })`) uygular.
pub fn apply_lua_str(theme: &mut AexTheme, lua_src: &str) {
    let cleaned = strip_lua_comments(lua_src);
    let mut vars: HashMap<String, String> = HashMap::new();
    let mut stack: Vec<String> = Vec::new();
    let mut buf = String::new();
    let mut in_str: Option<char> = None;

    let flush_assignment = |stmt: &str, vars: &mut HashMap<String, String>, stack: &[String], theme: &mut AexTheme| {
        let trimmed = stmt.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(rest) = trimmed.strip_prefix("local ") {
            if let Some((k, v)) = rest.split_once('=') {
                let raw_v = v.trim();
                if !raw_v.starts_with('{') {
                    let val = vars.get(raw_v).cloned().unwrap_or_else(|| clean_str_val(raw_v));
                    vars.insert(k.trim().to_string(), val);
                }
            }
            return;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            let raw_v = v.trim();
            if raw_v.starts_with('{') {
                return;
            }
            let resolved = vars.get(raw_v).cloned().unwrap_or_else(|| raw_v.to_string());
            let sec = stack.last().map(|s| s.as_str()).unwrap_or("");
            if sec.is_empty() || sec == "theme" || sec == "root" {
                vars.entry(key.to_string()).or_insert_with(|| clean_str_val(&resolved));
            }
            apply_property(theme, sec, key, &resolved);
        }
    };

    for ch in cleaned.chars() {
        if let Some(q) = in_str {
            buf.push(ch);
            if ch == q {
                in_str = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_str = Some(ch);
            buf.push(ch);
            continue;
        }

        match ch {
            '{' => {
                let header = buf.trim().to_string();
                buf.clear();
                let sec_name = if let Some((lhs, _)) = header.split_once('=') {
                    lhs.trim()
                        .strip_prefix("local ")
                        .unwrap_or(lhs.trim())
                        .trim()
                        .to_string()
                } else {
                    "theme".to_string()
                };
                stack.push(sec_name);
            }
            '}' => {
                flush_assignment(&buf, &mut vars, &stack, theme);
                buf.clear();
                stack.pop();
            }
            ',' | ';' | '\n' => {
                flush_assignment(&buf, &mut vars, &stack, theme);
                buf.clear();
            }
            ')' => {
                flush_assignment(&buf, &mut vars, &stack, theme);
                buf.clear();
            }
            _ => buf.push(ch),
        }
    }
    flush_assignment(&buf, &mut vars, &stack, theme);
}

/// Bir tema klasörü içindeki `.aex`, `.scss`, `.css`, `.lua` dosyalarını katmanlı yükler.
pub fn apply_external_theme_dir(theme: &mut AexTheme, dir: &Path) -> Vec<std::path::PathBuf> {
    let mut loaded_files = Vec::new();
    theme.assets.base_dir = Some(dir.to_path_buf());

    // 1. Önce varsa SCSS/CSS stil dosyasını uygula (eww-style)
    for fname in ["style.css", "style.scss", "theme.scss"] {
        let p = dir.join(fname);
        if p.exists() {
            if let Ok(text) = std::fs::read_to_string(&p) {
                apply_scss_str(theme, &text);
                loaded_files.push(p);
            }
        }
    }

    // 2. Sonra varsa Hyprland-Lua stil dosyasını uygula
    for fname in ["theme.lua", "init.lua"] {
        let p = dir.join(fname);
        if p.exists() {
            if let Ok(text) = std::fs::read_to_string(&p) {
                apply_lua_str(theme, &text);
                loaded_files.push(p);
            }
        }
    }

    // 3. Klasör içinde banner.jpg / preview.jpg varsa ve explicit ayarlanmamışsa otomatik algıla
    if theme.assets.banner_image.is_empty() {
        for cand in ["assets/banner.jpg", "assets/banner.png", "banner.jpg", "preview.jpg"] {
            if dir.join(cand).exists() {
                theme.assets.banner_image = cand.to_string();
                break;
            }
        }
    }

    loaded_files
}
