// src/ui/theme_assets.rs
// Harici tema arka planı (duvar kağıdı / yan menü görseli / hareketli GIF maskotu) önbellekli çizicisi.
// UI thread'ini ASLA dondurmaz: görsel/GIF kareleri arka planda çözülür ve yalnızca pencere odaktayken canlandırılır.

use egui::*;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};
use crate::theme::types::AexTheme;

fn file_mtime_secs(p: &Path) -> u64 {
    p.metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

enum CachedThemeVisual {
    Static(TextureHandle),
    Animated {
        frames: Vec<TextureHandle>,
        delays_ms: Vec<u64>,
        idx: usize,
        last_tick: Instant,
    },
    StillLoading,
}

fn acquire_theme_visual(ctx: &Context, slot_key: &str, path: &Path, max_dim: u32) -> CachedThemeVisual {
    let path_str = path.to_string_lossy().to_string();
    let mtime = file_mtime_secs(path);
    let cache_tag = format!("theme_vis_{}_{}_{}", slot_key, path_str, mtime);
    let is_gif = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("gif"))
        .unwrap_or(false);

    if is_gif {
        let tex_id = Id::new(format!("{}_gif_tex", cache_tag));
        let delay_id = Id::new(format!("{}_gif_delay", cache_tag));
        let idx_id = Id::new(format!("{}_gif_idx", cache_tag));
        let time_id = Id::new(format!("{}_gif_time", cache_tag));
        let raw_id = Id::new(format!("{}_gif_raw", cache_tag));
        let req_id = Id::new(format!("{}_gif_req", cache_tag));

        if let (Some(frames), Some(delays)) = (
            ctx.data_mut(|d| d.get_temp::<Vec<TextureHandle>>(tex_id)),
            ctx.data_mut(|d| d.get_temp::<Vec<u64>>(delay_id)),
        ) {
            if !frames.is_empty() {
                let idx = ctx.data_mut(|d| d.get_temp::<usize>(idx_id).unwrap_or(0)) % frames.len();
                let last_tick = ctx.data_mut(|d| d.get_temp::<Instant>(time_id).unwrap_or_else(Instant::now));
                return CachedThemeVisual::Animated {
                    frames,
                    delays_ms: delays,
                    idx,
                    last_tick,
                };
            }
        }

        if let Some(raw_frames) = ctx.data_mut(|d| d.get_temp::<Vec<(ColorImage, u64)>>(raw_id)) {
            let mut frames = Vec::with_capacity(raw_frames.len());
            let mut delays = Vec::with_capacity(raw_frames.len());
            for (i, (img, delay)) in raw_frames.into_iter().enumerate() {
                let tex = ctx.load_texture(format!("{}_f{}", cache_tag, i), img, TextureOptions::LINEAR);
                frames.push(tex);
                delays.push(delay.max(40));
            }
            let now = Instant::now();
            ctx.data_mut(|d| {
                d.remove::<Vec<(ColorImage, u64)>>(raw_id);
                d.insert_temp(tex_id, frames.clone());
                d.insert_temp(delay_id, delays.clone());
                d.insert_temp(idx_id, 0usize);
                d.insert_temp(time_id, now);
            });
            if !frames.is_empty() {
                return CachedThemeVisual::Animated {
                    frames,
                    delays_ms: delays,
                    idx: 0,
                    last_tick: now,
                };
            }
        }

        let already_req = ctx.data_mut(|d| d.get_temp::<bool>(req_id).unwrap_or(false));
        if !already_req {
            ctx.data_mut(|d| d.insert_temp(req_id, true));
            let ctx2 = ctx.clone();
            let p_clone = path_str;
            let raw_id_c = raw_id;
            std::thread::spawn(move || {
                let decoded = crate::ui::preview_panel::load_gif_frames(&p_clone);
                let mut out = Vec::with_capacity(decoded.len().min(180));
                for df in decoded.into_iter().take(180) {
                    if let Some(rgba) = image::RgbaImage::from_raw(df.width, df.height, df.rgba) {
                        let dyn_img = image::DynamicImage::ImageRgba8(rgba);
                        let scaled = if dyn_img.width() > max_dim || dyn_img.height() > max_dim {
                            dyn_img.resize(max_dim, max_dim, image::imageops::FilterType::Triangle)
                        } else {
                            dyn_img
                        };
                        let buf = scaled.to_rgba8();
                        let ci = ColorImage::from_rgba_unmultiplied(
                            [buf.width() as usize, buf.height() as usize],
                            buf.as_raw(),
                        );
                        out.push((ci, df.delay_ms.max(40) as u64));
                    }
                }
                ctx2.data_mut(|d| d.insert_temp(raw_id_c, out));
                ctx2.request_repaint();
            });
        }
        return CachedThemeVisual::StillLoading;
    }

    // Statik görsel
    let tex_id = Id::new(format!("{}_img_tex", cache_tag));
    let raw_id = Id::new(format!("{}_img_raw", cache_tag));
    let req_id = Id::new(format!("{}_img_req", cache_tag));

    if let Some(tex) = ctx.data_mut(|d| d.get_temp::<TextureHandle>(tex_id)) {
        return CachedThemeVisual::Static(tex);
    }

    if let Some(ci) = ctx.data_mut(|d| d.get_temp::<ColorImage>(raw_id)) {
        let tex = ctx.load_texture(cache_tag, ci, TextureOptions::LINEAR);
        ctx.data_mut(|d| {
            d.remove::<ColorImage>(raw_id);
            d.insert_temp(tex_id, tex.clone());
        });
        return CachedThemeVisual::Static(tex);
    }

    let already_req = ctx.data_mut(|d| d.get_temp::<bool>(req_id).unwrap_or(false));
    if !already_req {
        ctx.data_mut(|d| d.insert_temp(req_id, true));
        let ctx2 = ctx.clone();
        let path_buf: PathBuf = path.to_path_buf();
        std::thread::spawn(move || {
            if let Ok(dyn_img) = image::open(&path_buf) {
                let scaled = if dyn_img.width() > max_dim || dyn_img.height() > max_dim {
                    dyn_img.resize(max_dim, max_dim, image::imageops::FilterType::Lanczos3)
                } else {
                    dyn_img
                };
                let rgba = scaled.to_rgba8();
                let ci = ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                );
                ctx2.data_mut(|d| d.insert_temp(raw_id, ci));
                ctx2.request_repaint();
            }
        });
    }

    CachedThemeVisual::StillLoading
}

fn draw_fitted_texture(
    painter: &Painter,
    tex: &TextureHandle,
    target: Rect,
    fit_cover: bool,
    tint: Color32,
) {
    let sz = tex.size_vec2();
    if sz.x <= 1.0 || sz.y <= 1.0 || target.width() <= 1.0 || target.height() <= 1.0 {
        return;
    }
    let tex_aspect = sz.x / sz.y;
    let rect_aspect = target.width() / target.height();

    if fit_cover {
        let uv = if tex_aspect > rect_aspect {
            let visible_frac = (rect_aspect / tex_aspect).clamp(0.05, 1.0);
            let pad = (1.0 - visible_frac) * 0.5;
            Rect::from_min_max(Pos2::new(pad, 0.0), Pos2::new(1.0 - pad, 1.0))
        } else {
            let visible_frac = (tex_aspect / rect_aspect).clamp(0.05, 1.0);
            let pad = (1.0 - visible_frac) * 0.5;
            Rect::from_min_max(Pos2::new(0.0, pad), Pos2::new(1.0, 1.0 - pad))
        };
        painter.image(tex.id(), target, uv, tint);
    } else {
        let (w, h) = if tex_aspect >= rect_aspect {
            (target.width(), target.width() / tex_aspect)
        } else {
            (target.height() * tex_aspect, target.height())
        };
        let dst = Rect::from_center_size(target.center(), Vec2::new(w, h));
        painter.image(tex.id(), dst, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
    }
}

fn tick_and_pick_texture(
    ctx: &Context,
    slot_key: &str,
    path: &Path,
    visual: CachedThemeVisual,
    animate: bool,
) -> Option<TextureHandle> {
    let is_focused = ctx.input(|i| i.viewport().focused != Some(false) && i.viewport().minimized != Some(true));
    match visual {
        CachedThemeVisual::Static(tex) => Some(tex),
        CachedThemeVisual::Animated { frames, delays_ms, mut idx, last_tick } => {
            if frames.is_empty() {
                return None;
            }
            if animate && is_focused && frames.len() > 1 {
                let mtime = file_mtime_secs(path);
                let cache_tag = format!("theme_vis_{}_{}_{}", slot_key, path.to_string_lossy(), mtime);
                let idx_id = Id::new(format!("{}_gif_idx", cache_tag));
                let time_id = Id::new(format!("{}_gif_time", cache_tag));
                let delay = delays_ms.get(idx).copied().unwrap_or(80).max(40);
                let elapsed = last_tick.elapsed().as_millis() as u64;
                if elapsed >= delay {
                    idx = (idx + 1) % frames.len();
                    ctx.data_mut(|d| {
                        d.insert_temp(idx_id, idx);
                        d.insert_temp(time_id, Instant::now());
                    });
                }
                let next_wait = delay.saturating_sub(elapsed).max(24);
                ctx.request_repaint_after(std::time::Duration::from_millis(next_wait));
            }
            Some(frames[idx % frames.len()].clone())
        }
        CachedThemeVisual::StillLoading => None,
    }
}

/// Ana dosya alanı arka planında harici temanın duvar kağıdını/GIF'ini çizer.
pub fn render_canvas_wallpaper(ui: &mut Ui, t: &AexTheme, rect: Rect, animate_gifs: bool) {
    let Some(path) = t.assets.resolve_path(&t.assets.wallpaper) else {
        return;
    };
    let visual = acquire_theme_visual(ui.ctx(), "wallpaper", &path, 1920);
    let Some(tex) = tick_and_pick_texture(ui.ctx(), "wallpaper", &path, visual, animate_gifs) else {
        return;
    };
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let alpha = (t.assets.wallpaper_opacity.clamp(0.0, 1.0) * 255.0) as u8;
    let tint = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
    let cover = t.assets.wallpaper_fit != "contain";
    draw_fitted_texture(&painter, &tex, rect, cover, tint);

    if t.assets.wallpaper_tint_opacity > 0.01 {
        let tc = crate::theme::types::hex_to_color32(&t.assets.wallpaper_tint);
        let ta = (t.assets.wallpaper_tint_opacity.clamp(0.0, 1.0) * 255.0) as u8;
        painter.rect_filled(
            rect,
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(tc.r(), tc.g(), tc.b(), ta),
        );
    }
}

fn render_panel_artwork(ui: &mut Ui, t: &AexTheme, key: &str, raw_path: &str, opacity: f32, rect: Rect, animate_gifs: bool) {
    let Some(path) = t.assets.resolve_path(raw_path) else {
        return;
    };
    let visual = acquire_theme_visual(ui.ctx(), key, &path, 720);
    let Some(tex) = tick_and_pick_texture(ui.ctx(), key, &path, visual, animate_gifs) else {
        return;
    };
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0) as u8;
    draw_fitted_texture(&painter, &tex, rect, true, Color32::from_rgba_unmultiplied(255, 255, 255, alpha));
}

/// Kenar çubuğu (sidebar) arka planına harici tema görselini çizer.
pub fn render_sidebar_artwork(ui: &mut Ui, t: &AexTheme, rect: Rect, animate_gifs: bool) {
    render_panel_artwork(ui, t, "sidebar", &t.assets.sidebar_image, t.assets.sidebar_image_opacity, rect, animate_gifs);
}

/// Sağ önizleme paneli (preview) arka planına harici tema görselini çizer.
pub fn render_preview_artwork(ui: &mut Ui, t: &AexTheme, rect: Rect, animate_gifs: bool) {
    render_panel_artwork(ui, t, "preview", &t.assets.preview_image, t.assets.preview_image_opacity, rect, animate_gifs);
}

/// Sağ alt / köşe veya panel içi tıklamayı engellemeyen hareketli GIF maskot/arma çizer.
pub fn render_corner_mascot(ui: &mut Ui, t: &AexTheme, bounds: Rect, animate_gifs: bool) {
    let Some(path) = t.assets.resolve_path(&t.assets.mascot_gif) else {
        return;
    };
    if bounds.width() < 260.0 || bounds.height() < 200.0 {
        return;
    }
    let visual = acquire_theme_visual(ui.ctx(), "mascot", &path, 360);
    let Some(tex) = tick_and_pick_texture(ui.ctx(), "mascot", &path, visual, animate_gifs) else {
        return;
    };
    let sz = t.assets.mascot_size.clamp(48.0, 260.0);
    let margin = 18.0_f32;
    let m_rect = match t.assets.mascot_position.as_str() {
        "bottom-left" => Rect::from_min_size(Pos2::new(bounds.left() + margin, bounds.bottom() - sz - margin), Vec2::splat(sz)),
        "top-right" => Rect::from_min_size(Pos2::new(bounds.right() - sz - margin, bounds.top() + margin), Vec2::splat(sz)),
        _ => Rect::from_min_size(Pos2::new(bounds.right() - sz - margin, bounds.bottom() - sz - margin), Vec2::splat(sz)),
    };

    // İmleç maskotun üstüne gelirse şeffaflaşsın ki alttaki dosyalara tıklamayı ASLA engellemesin!
    let pointer_near = ui.ctx().pointer_hover_pos().map_or(false, |p| m_rect.expand(8.0).contains(p));
    let eff_opacity = if pointer_near {
        (t.assets.mascot_opacity * 0.25).clamp(0.08, 0.35)
    } else {
        t.assets.mascot_opacity.clamp(0.05, 1.0)
    };
    let alpha = (eff_opacity * 255.0) as u8;
    let painter = ui.painter();

    if t.assets.mascot_frame {
        let bg = Color32::from_rgba_unmultiplied(t.colors.bg_crust().r(), t.colors.bg_crust().g(), t.colors.bg_crust().b(), (alpha as f32 * 0.65) as u8);
        let stroke = Color32::from_rgba_unmultiplied(t.colors.accent().r(), t.colors.accent().g(), t.colors.accent().b(), (alpha as f32 * 0.85) as u8);
        let glow = Color32::from_rgba_unmultiplied(t.colors.accent_dim().r(), t.colors.accent_dim().g(), t.colors.accent_dim().b(), (alpha as f32 * 0.45) as u8);

        painter.rect_stroke(m_rect.expand(2.5), Rounding::same(t.shape.radius_lg + 2.0), Stroke::new(2.0_f32, glow));
        painter.rect_filled(m_rect, Rounding::same(t.shape.radius_lg), bg);
        draw_fitted_texture(&painter, &tex, m_rect.shrink(3.0), false, Color32::from_rgba_unmultiplied(255, 255, 255, alpha));
        painter.rect_stroke(m_rect, Rounding::same(t.shape.radius_lg), Stroke::new(1.5_f32, stroke));
    } else {
        // Çerçevesiz şeffaf maskot (ör. 3D Chibi dans GIF'i): kutusuz doğrudan köşede dans eder
        draw_fitted_texture(&painter, &tex, m_rect, false, Color32::from_rgba_unmultiplied(255, 255, 255, alpha));
    }
}
