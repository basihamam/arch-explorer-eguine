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
    // Önce CSS custom property `var(--bs-primary)` biçimlerini çöz
    for _ in 0..4 {
        let Some(start) = val.find("var(") else { break };
        let Some(rel_end) = val[start..].find(')') else { break };
        let inner = val[start + 4..start + rel_end].trim();
        let (var_name, fallback) = match inner.split_once(',') {
            Some((n, fb)) => (n.trim(), Some(fb.trim())),
            None => (inner, None),
        };
        let replacement = vars
            .get(var_name)
            .cloned()
            .or_else(|| fallback.map(|s| s.to_string()))
            .unwrap_or_default();
        val.replace_range(start..=start + rel_end, &replacement);
    }
    // Ardından `$scss-var` ve `--css-var` referanslarını çöz
    let mut keys: Vec<&String> = vars.keys().collect();
    keys.sort_by_key(|b| std::cmp::Reverse(b.len()));
    for k in keys {
        if val.contains(k.as_str()) {
            val = val.replace(k.as_str(), &vars[k]);
        }
    }
    val
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ComponentStateSlot {
    Normal,
    Hover,
    Active,
}

fn parse_component_selector(section: &str) -> Option<(&'static str, ComponentStateSlot)> {
    let mut raw = section.trim().to_lowercase();
    let slot = if raw.ends_with(":hover") || raw.ends_with(".hover") {
        raw = raw.trim_end_matches(":hover").trim_end_matches(".hover").to_string();
        ComponentStateSlot::Hover
    } else if raw.ends_with(":active") || raw.ends_with(".active") || raw.ends_with(".selected") || raw.ends_with(":focus") {
        raw = raw
            .trim_end_matches(":active")
            .trim_end_matches(".active")
            .trim_end_matches(".selected")
            .trim_end_matches(":focus")
            .to_string();
        ComponentStateSlot::Active
    } else {
        ComponentStateSlot::Normal
    };
    let clean = raw.trim_start_matches('.').trim_start_matches('#').trim();
    let comp_key = match clean {
        "window" | "body" => "window",
        "toolbar" | "navbar" => "toolbar",
        "tab-bar" | "tab_bar" | "nav-tabs" | "tabs" => "tab_bar",
        "breadcrumb" | "address-bar" => "breadcrumb",
        "sidebar" => "sidebar",
        "sidebar-item" | "sidebar_item" | "nav-link" => "sidebar_item",
        "file-card" | "file_card" | "card" => "file_card",
        "file-row" | "file_row" | "list-group-item" => "file_row",
        "btn" | "button" | "btn-primary" => "button",
        "badge" => "badge",
        "input" | "form-control" => "input",
        "context-menu" | "context_menu" | "dropdown-menu" => "context_menu",
        "preview-panel" | "preview_panel" | "preview" => "preview_panel",
        "statusbar" | "footer" => "statusbar",
        _ => return None,
    };
    Some((comp_key, slot))
}

fn apply_css_shorthand_border(el: &mut crate::theme::types::ElementStyle, val: &str) {
    for tok in val.split_whitespace() {
        if let Some(col) = normalize_color_token(tok) {
            el.border_color = col;
        } else if tok.ends_with("px") {
            if let Some(w) = parse_f32_token(tok) {
                el.border_width = Some(w.clamp(0.0, 8.0));
            }
        }
    }
}

fn apply_component_property(
    theme: &mut AexTheme,
    comp_key: &str,
    slot: ComponentStateSlot,
    key: &str,
    cleaned: &str,
) {
    let Some(el) = theme.components.element_mut(comp_key) else {
        return;
    };
    match key {
        "background" | "background-color" | "bg" => {
            if let Some(c) = normalize_color_token(cleaned) {
                match slot {
                    ComponentStateSlot::Normal => el.bg = c,
                    ComponentStateSlot::Hover => el.bg_hover = c,
                    ComponentStateSlot::Active => el.bg_active = c,
                }
            }
        }
        "hover-background" | "hover-bg" => {
            if let Some(c) = normalize_color_token(cleaned) {
                el.bg_hover = c;
            }
        }
        "selected-background" | "active-background" | "active-bg" => {
            if let Some(c) = normalize_color_token(cleaned) {
                el.bg_active = c;
            }
        }
        "color" | "fg" => {
            if let Some(c) = normalize_color_token(cleaned) {
                match slot {
                    ComponentStateSlot::Normal => el.fg = c,
                    ComponentStateSlot::Hover => el.fg_hover = c,
                    ComponentStateSlot::Active => el.fg_active = c,
                }
            }
        }
        "border" => apply_css_shorthand_border(el, cleaned),
        "border-color" => {
            if let Some(c) = normalize_color_token(cleaned) {
                el.border_color = c;
            }
        }
        "border-width" => {
            if let Some(w) = parse_f32_token(cleaned) {
                el.border_width = Some(w.clamp(0.0, 8.0));
            }
        }
        "border-radius" | "radius" => {
            if let Some(r) = parse_f32_token(cleaned) {
                el.radius = Some(r.clamp(0.0, 64.0));
            }
        }
        "padding" => {
            let parts: Vec<f32> = cleaned.split_whitespace().filter_map(parse_f32_token).collect();
            if parts.len() == 1 {
                el.padding_y = Some(parts[0].clamp(0.0, 32.0));
                el.padding_x = Some(parts[0].clamp(0.0, 32.0));
            } else if parts.len() >= 2 {
                el.padding_y = Some(parts[0].clamp(0.0, 32.0));
                el.padding_x = Some(parts[1].clamp(0.0, 32.0));
            }
        }
        "padding-x" | "padding-inline" => {
            if let Some(p) = parse_f32_token(cleaned) {
                el.padding_x = Some(p.clamp(0.0, 32.0));
            }
        }
        "padding-y" | "padding-block" => {
            if let Some(p) = parse_f32_token(cleaned) {
                el.padding_y = Some(p.clamp(0.0, 32.0));
            }
        }
        "font-size" => {
            if let Some(f) = parse_f32_token(cleaned) {
                el.font_size = Some(f.clamp(8.0, 28.0));
            }
        }
        "opacity" => {
            if let Some(o) = parse_f32_token(cleaned) {
                el.opacity = Some(o.clamp(0.0, 1.0));
            }
        }
        "shadow-blur" => {
            if let Some(b) = parse_f32_token(cleaned) {
                el.shadow_blur = Some(b.clamp(0.0, 48.0));
            }
        }
        "shadow-color" => {
            if let Some(c) = normalize_color_token(cleaned) {
                el.shadow_color = c;
            }
        }
        _ => {}
    }
}

/// Tema içindeki `components.custom_css` kural bloğunu canlı uygular.
pub fn apply_custom_css_rules(theme: &mut AexTheme) {
    let css = theme.components.custom_css.clone();
    if css.trim().is_empty() {
        return;
    }
    apply_scss_str(theme, &css);
}

fn parse_extension_selector(section: &str) -> Option<String> {
    let raw = section.trim().to_lowercase();
    if let Some(ext) = raw.strip_prefix(".ext-").or_else(|| raw.strip_prefix("ext-")) {
        let key = ext.trim().trim_start_matches('.').to_string();
        if !key.is_empty() {
            return Some(key);
        }
    }
    if let Some(rest) = raw.strip_prefix("[data-ext=") {
        let trimmed = rest
            .trim_end_matches(']')
            .trim_matches('"')
            .trim_matches('\'')
            .trim_start_matches('.')
            .trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn apply_property(theme: &mut AexTheme, section: &str, key_raw: &str, val_raw: &str) {
    let sec = section.trim().trim_start_matches('.').trim_start_matches('#').to_lowercase();
    let key = key_raw.trim().to_lowercase().replace('_', "-");
    let cleaned = clean_str_val(val_raw);

    // Uzantı bazlı CSS kuralı: `.ext-rs { color: #ff6b9d; badge: "RUST"; }`
    if let Some(ext_key) = parse_extension_selector(section) {
        match key.as_str() {
            "color" | "background" | "background-color" | "border-color" => {
                if let Some(col) = normalize_color_token(&cleaned) {
                    theme.components.upsert_extension_rule(&ext_key, &col, "");
                }
            }
            "badge" | "content" | "label" => {
                if !cleaned.is_empty() {
                    theme.components.upsert_extension_rule(&ext_key, "", &cleaned);
                }
            }
            _ => {}
        }
        return;
    }

    // Ortak renk alanları (`@section` / top-level fark etmeksizin tanınanlar)
    let color_opt = || normalize_color_token(&cleaned);

    // İlk olarak seçici bir UI bileşenine denk geliyorsa (`.file-card:hover`, `.btn`, `.sidebar`...)
    // doğrudan bileşen stil katmanına uygula.
    if let Some((comp_key, slot)) = parse_component_selector(section) {
        apply_component_property(theme, comp_key, slot, key.as_str(), &cleaned);
    }

    match (sec.as_str(), key.as_str()) {
        // Bootstrap `:root` CSS değişken eşlemeleri
        ("root", "--bs-primary") | (_, "--bs-primary") => {
            if let Some(c) = color_opt() { theme.colors.accent = c; }
        }
        ("root", "--bs-secondary") | (_, "--bs-secondary") => {
            if let Some(c) = color_opt() { theme.colors.accent_dim = c; }
        }
        ("root", "--bs-body-bg") | (_, "--bs-body-bg") => {
            if let Some(c) = color_opt() { theme.colors.bg_base = c; }
        }
        ("root", "--bs-body-color") | (_, "--bs-body-color") => {
            if let Some(c) = color_opt() { theme.colors.text_primary = c; }
        }
        ("root", "--bs-border-color") | (_, "--bs-border-color") => {
            if let Some(c) = color_opt() { theme.colors.border = c; }
        }
        ("root", "--bs-border-radius") | (_, "--bs-border-radius") => {
            if let Some(v) = parse_f32_token(&cleaned) { theme.shape.radius_md = v.clamp(0.0, 32.0); }
        }
        ("root", "--bs-success") | (_, "--bs-success") => {
            if let Some(c) = color_opt() { theme.colors.success = c; }
        }
        ("root", "--bs-warning") | (_, "--bs-warning") => {
            if let Some(c) = color_opt() { theme.colors.warning = c; }
        }
        ("root", "--bs-danger") | (_, "--bs-danger") => {
            if let Some(c) = color_opt() { theme.colors.danger = c; }
        }
        ("root", "--bs-info") | (_, "--bs-info") => {
            if let Some(c) = color_opt() { theme.colors.info = c; }
        }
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
                    let kt = k.trim();
                    if kt.starts_with('$') || kt.starts_with("--") {
                        vars.insert(kt.to_string(), clean_str_val(&expanded));
                    }
                    if !kt.starts_with('$') {
                        apply_property(theme, sec, kt, &expanded);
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
                    if key_trimmed.starts_with('$') || key_trimmed.starts_with("--") {
                        vars.insert(key_trimmed.to_string(), clean_str_val(&expanded));
                    }
                    if !key_trimmed.starts_with('$') {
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
