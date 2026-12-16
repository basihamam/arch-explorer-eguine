// src/ui/preview_panel.rs
// Dosya önizleme — text, image (base64/svg/gif), dir info, binary hex, disk summary
use egui::*;
use egui::load::SizedTexture;
use crate::backend::preview::FilePreview;
use crate::theme::types::AexTheme;
use crate::state::AppState;
use super::{icon, human_size};

pub fn render(ui: &mut Ui, t: &AexTheme, state: &mut AppState, tx: &std::sync::mpsc::Sender<crate::app::BackendMsg>) {
    // Panel çok darsa render etme — negatif size panic'i önle
    if ui.available_width() < 20.0 || ui.available_height() < 20.0 { return; }

    let c  = &t.colors;
    let sp = &t.spacing;

    // Sidebar/Content sol border & isteğe bağlı önizleme tematik görseli
    let pv_comp = &t.components.preview_panel;
    let rect = ui.available_rect_before_wrap();
    if let Some(pv_bg) = pv_comp.bg_color() {
        ui.painter().rect_filled(rect, Rounding::same(pv_comp.radius.unwrap_or(0.0)), pv_bg);
    }
    crate::ui::theme_assets::render_preview_artwork(ui, t, rect, state.perf_settings.animate_grid_gifs);
    if t.effects.preview_backdrop_opacity > 0.005 {
        let bcol = crate::theme::types::hex_to_color32(&t.effects.sidebar_backdrop_color);
        let alpha = (t.effects.preview_backdrop_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        ui.painter().rect_filled(
            rect,
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(bcol.r(), bcol.g(), bcol.b(), alpha),
        );
    }
    ui.painter().vline(
        rect.left(),
        rect.top()..=rect.bottom(),
        Stroke::new(pv_comp.border_width.unwrap_or(1.0_f32), pv_comp.border_color_val().unwrap_or_else(|| c.border())),
    );

    egui::Frame {
        inner_margin: Margin::symmetric(sp.md, sp.sm),
        fill: Color32::TRANSPARENT,
        ..Default::default()
    }
    .show(ui, |ui| {
        ui.spacing_mut().scroll.bar_width = 8.0;
        ui.spacing_mut().scroll.handle_min_length = 28.0;
        ui.set_max_width(ui.available_width());
        egui::ScrollArea::both()
            .id_salt("preview_panel_main_scroll")
            .auto_shrink([false; 2])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                let selected: Vec<String> = state.selected_paths();

                let active_path = state.active_preview_path.clone().or_else(|| {
                    let sel = state.selected_paths();
                    if sel.len() == 1 { Some(sel[0].clone()) } else { None }
                });

                if selected.len() > 1 {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("PREVIEW")
                                .color(c.text_hint())
                                .size(t.typography.size_xs)
                                .strong()
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button(icon(t, "close")).clicked() {
                                state.media_player.stop();
                                state.panels.close_preview();
                            }
                        });
                    });
                    ui.add_space(sp.sm);
                    ui.vertical_centered(|ui| {
                        ui.add_space(sp.xl);
                        ui.label(RichText::new(icon(t, "file")).color(c.text_disabled()).size(40.0));
                        ui.add_space(sp.sm);
                        ui.label(RichText::new(format!("{} öğe seçildi", selected.len())).color(c.text_hint()).size(t.typography.size_sm));
                        ui.label(RichText::new("Çoklu seçimde önizleme gösterilmez").color(c.text_hint()).size(t.typography.size_xs));
                    });
                    ui.add_space(sp.md);
                    render_current_disk_info_box(ui, t, state);
                    return;
                }

                let Some(path) = active_path else {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("PREVIEW")
                                .color(c.text_hint())
                                .size(t.typography.size_xs)
                                .strong()
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button(icon(t, "close")).clicked() {
                                state.media_player.stop();
                                state.panels.close_preview();
                            }
                        });
                    });
                    ui.add_space(sp.sm);
                    empty_preview(ui, t, state);
                    return;
                };

                render_path_preview_into_ui(ui, t, state, &path, tx, true);
            });
    });
}

/// Verilen dosya/klasör yolu için önbellekli + arka plan yüklemeli önizleme içeriğini çizer.
/// Sidebar Preview paneli ve QuickLook (`Space`) overlay'i tarafından ortak kullanılır.
pub(crate) fn render_path_preview_into_ui(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    path: &str,
    tx: &std::sync::mpsc::Sender<crate::app::BackendMsg>,
    show_sidebar_chrome: bool,
) {
    let c = &t.colors;
    let sp = &t.spacing;

    // Farklı dosya seçildiyse texture cache'ini temizle
    let tex_path_id = Id::new("preview_tex_path");
    let last_path: Option<String> = ui.ctx().data_mut(|d| d.get_temp(tex_path_id));
    if last_path.as_deref() != Some(path) {
        ui.ctx().data_mut(|d| {
            if let Some(ref lp) = last_path {
                d.remove::<GifCache>(Id::new(format!("gif_cache_{}", lp)));
                d.remove::<std::time::Instant>(Id::new(format!("gif_start_{}", lp)));
                d.remove::<bool>(Id::new(format!("gif_req_loading_{}", lp)));
                d.remove::<Vec<DecodedGifFrame>>(Id::new(format!("gif_pending_{}", lp)));
                d.remove::<PdfViewerState>(Id::new(format!("pdf_viewer_{}", lp)));
                d.remove::<CadViewportState>(Id::new(format!("cad_vp_{}", lp)));
                d.remove::<CadRasterCache>(Id::new(format!("cad_tex_{}", lp)));
            }
            d.insert_temp(tex_path_id, path.to_string());
            d.remove::<egui::TextureHandle>(Id::new("preview_tex_handle"));
            d.remove::<egui::TextureHandle>(Id::new("svg_tex_handle"));
            d.remove::<egui::TextureHandle>(Id::new("cad_thumb_tex_handle"));
            d.remove::<egui::TextureHandle>(Id::new("live_video_tex_cache"));
        });
    }

    // 1. Cache kontrolü — yüksek boyutlu image_rgba bellek kopyalamamak için geçici çıkarıp geri koy
    if let Some(cached_res) = state.preview_cache.remove(path) {
        match cached_res {
            Ok(preview) => {
                render_preview(ui, t, path, &preview, state, tx, show_sidebar_chrome);
                if show_sidebar_chrome {
                    ui.add_space(sp.md);
                    render_current_disk_info_box(ui, t, state);
                }
                if !state.preview_cache.contains_key(path) {
                    state.preview_cache.insert(path.to_string(), Ok(preview));
                }
                return;
            }
            Err(e) => {
                // Eğer önbellekte hata varsa ama dosya diskte MEVCUT ise:
                // Bu eski/bayat bir hatadır; önbellekten temizle ve yeniden yükle!
                if !std::path::Path::new(path).exists() {
                    if show_sidebar_chrome {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("PREVIEW")
                                    .color(c.text_hint())
                                    .size(t.typography.size_xs)
                                    .strong(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button(icon(t, "close")).clicked() {
                                    state.media_player.stop();
                                    state.panels.close_preview();
                                }
                            });
                        });
                        ui.add_space(sp.sm);
                    }
                    ui.label(
                        RichText::new(format!("{} {}", icon(t, "error"), e))
                            .color(c.danger())
                            .size(t.typography.size_sm),
                    );
                    ui.add_space(sp.sm);
                    if ui.button("⟳ Tekrar Dene").clicked() {
                        ui.ctx().request_repaint();
                    } else {
                        state.preview_cache.insert(path.to_string(), Err(e));
                    }
                    return;
                }
            }
        }
    }

    // 2. Yükleniyor durumu
    if state.preview_loading.as_deref() == Some(path) {
        if show_sidebar_chrome {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("PREVIEW")
                        .color(c.text_hint())
                        .size(t.typography.size_xs)
                        .strong(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(icon(t, "close")).clicked() {
                        state.panels.close_preview();
                    }
                });
            });
        }
        ui.add_space(sp.xl);
        ui.vertical_centered(|ui| {
            ui.spinner();
            ui.add_space(sp.sm);
            ui.label(
                RichText::new("Önizleme yükleniyor…")
                    .color(c.text_hint())
                    .size(t.typography.size_sm),
            );
        });
        return;
    }

    // 3. Arka planda async yükleme başlat (UI thread asla bloklanmaz!)
    state.preview_loading = Some(path.to_string());
    let tx_clone = tx.clone();
    let path_clone = path.to_string();
    let ctx_rep = ui.ctx().clone();
    std::thread::spawn(move || {
        let res = crate::backend::preview::get_file_preview(path_clone.clone());
        tx_clone
            .send(crate::app::BackendMsg::PreviewLoaded {
                path: path_clone,
                result: res,
            })
            .ok();
        ctx_rep.request_repaint();
    });

    if show_sidebar_chrome {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("PREVIEW")
                    .color(c.text_hint())
                    .size(t.typography.size_xs)
                    .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button(icon(t, "close")).clicked() {
                    state.panels.close_preview();
                }
            });
        });
    }
    ui.add_space(sp.xl);
    ui.vertical_centered(|ui| {
        ui.spinner();
        ui.add_space(sp.sm);
        ui.label(
            RichText::new("Önizleme yükleniyor…")
                .color(c.text_hint())
                .size(t.typography.size_sm),
        );
    });
}

// ── Meta Bilgisi Çıkarma ───────────────────────────────────────────────────────

fn get_file_meta_info(path: &str, state: &AppState) -> (String, String, String, u64) {
    if let Some(entry) = state.dir.entries.iter().find(|e| e.path == path) {
        return (entry.modified.clone(), entry.permissions.clone(), entry.extension.clone(), entry.size);
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        let real_meta = std::fs::metadata(path).unwrap_or(meta.clone());
        let modified = real_meta.modified().ok()
            .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "—".into());
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode();
        let chars = ['x', 'w', 'r'];
        let mut perm = String::with_capacity(10);
        if real_meta.is_dir() { perm.push('d'); }
        else if meta.file_type().is_symlink() { perm.push('l'); }
        else { perm.push('-'); }
        for shift in [6u32, 3, 0] {
            for (i, &c) in chars.iter().rev().enumerate() {
                if mode & (1 << (shift + i as u32)) != 0 {
                    perm.push(c);
                } else {
                    perm.push('-');
                }
            }
        }
        let ext = std::path::Path::new(path).extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_default();
        let sz = if real_meta.is_dir() { 0 } else { real_meta.len() };
        (modified, perm, ext, sz)
    } else {
        ("—".into(), "—".into(), "".into(), 0)
    }
}

fn kind_icon_str(kind: &str, is_dir: bool) -> &'static str {
    if is_dir {
        "📁"
    } else {
        match kind {
            "image"   => "🖼",
            "video"   => "🎬",
            "audio"   => "🎵",
            "text"    => "📝",
            "cad3d"   => "🧊",
            "archive" => "🗜",
            "binary"  => "⬡",
            "dir"     => "📁",
            _         => "📄",
        }
    }
}

fn meta_row(ui: &mut Ui, t: &AexTheme, key: &str, val: &str, is_mono: bool) {
    let c = &t.colors;
    let is_long = val.len() > 18 || val.contains('\n') || val.contains('/') || val.contains('\\');

    if is_long {
        ui.vertical(|ui| {
            ui.label(RichText::new(key).color(c.text_hint()).size(10.0));
            let mut txt = RichText::new(val).color(c.text_secondary()).size(10.0);
            if is_mono {
                txt = txt.font(FontId::new(9.0, FontFamily::Monospace));
            }
            ui.add(egui::Label::new(txt).wrap_mode(egui::TextWrapMode::Wrap));
        });
    } else {
        ui.horizontal(|ui| {
            ui.allocate_ui(Vec2::new(56.0, 15.0), |ui| {
                ui.label(RichText::new(key).color(c.text_hint()).size(10.0));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut txt = RichText::new(val).color(c.text_secondary()).size(10.0);
                if is_mono {
                    txt = txt.font(FontId::new(9.0, FontFamily::Monospace));
                }
                ui.add(egui::Label::new(txt).wrap_mode(egui::TextWrapMode::Truncate));
            });
        });
    }
}

fn badge_widget(ui: &mut Ui, t: &AexTheme, text: &str, is_accent: bool) {
    let c = &t.colors;
    let bg = if is_accent {
        Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 35)
    } else {
        c.bg_crust()
    };
    let stroke_color = if is_accent {
        Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 90)
    } else {
        c.border()
    };
    let text_color = if is_accent { c.accent() } else { c.text_hint() };

    egui::Frame {
        fill: bg,
        rounding: Rounding::same(t.shape.radius_sm),
        stroke: Stroke::new(1.0_f32, stroke_color),
        inner_margin: Margin::symmetric(5.0, 1.5),
        ..Default::default()
    }
    .show(ui, |ui| {
        ui.label(
            RichText::new(text)
                .color(text_color)
                .size(9.0)
                .strong()
        );
    });
}

// ── Render Preview ────────────────────────────────────────────────────────────

fn render_preview(
    ui: &mut Ui,
    t: &AexTheme,
    path: &str,
    preview: &FilePreview,
    state: &mut AppState,
    tx: &std::sync::mpsc::Sender<crate::app::BackendMsg>,
    show_header_bar: bool,
) {
    if ui.available_width() < 10.0 { return; }

    let c  = &t.colors;
    let sp = &t.spacing;

    let filename = std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    let (modified, permissions, file_ext, fs_size) = get_file_meta_info(path, state);
    let size_bytes = if preview.kind == "dir" { state.du_sizes.get(path).copied().unwrap_or(0) } else { if preview.size > 0 { preview.size } else { fs_size } };
    let is_dir = preview.kind == "dir";

    // ── 1. Header (Kind Icon + Title + Badges + Close) ──
    let is_exec = state.dir.entries.iter().find(|e| e.path == path).map(|e| e.is_executable).unwrap_or_else(|| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::metadata(path).map(|m| m.permissions().mode() & 0o111 != 0 && !m.is_dir()).unwrap_or(false)
        }
        #[cfg(not(unix))]
        {
            false
        }
    });

    let (icon_str, icon_col) = if let Some(e) = state.dir.entries.iter().find(|e| e.path == path) {
        (crate::ui::file_icon(t, e), crate::ui::icon_color_for_entry(t, e))
    } else {
        let dummy = crate::backend::fs_ops::FileEntry {
            name: filename.clone(),
            path: path.to_string(),
            is_dir,
            size: size_bytes,
            modified: modified.clone(),
            created: String::new(),
            accessed: String::new(),
            permissions: permissions.clone(),
            mime_type: preview.mime_type.clone(),
            extension: file_ext.clone(),
            hidden: filename.starts_with('.'),
            is_symlink: false,
            is_executable: is_exec,
        };
        (crate::ui::file_icon(t, &dummy), crate::ui::icon_color_for_entry(t, &dummy))
    };

    // ── 1. Top Bar (PREVIEW + Close) ──
    if show_header_bar {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("PREVIEW")
                    .color(c.text_hint())
                    .size(t.typography.size_xs)
                    .strong()
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button(icon(t, "close")).clicked() {
                    state.media_player.stop();
                    state.panels.close_preview();
                }
            });
        });

        ui.add_space(sp.xs);
    }

    // ── 2. Header (Kind Icon on Left + Title & Badges on Right, like arch-explorer-source) ──
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(icon_str)
                .size(22.0)
                .color(icon_col)
        );
        ui.add_space(sp.xs);

        ui.vertical(|ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(&filename)
                        .color(c.text_primary())
                        .size(t.typography.size_sm)
                        .strong()
                ).wrap_mode(egui::TextWrapMode::Wrap)
            ).on_hover_text(path);

            ui.add_space(2.0);

            ui.horizontal(|ui| {
                if is_exec {
                    badge_widget(ui, t, "EXEC", true);
                }

                let custom_ext_badge = crate::ui::extension_badge_for_entry(t, &file_ext);
                let badge_text = if let Some((ref custom_lbl, _)) = custom_ext_badge {
                    custom_lbl.clone()
                } else if !file_ext.is_empty() {
                    file_ext.to_uppercase()
                } else if is_dir {
                    "DIR".to_string()
                } else if is_exec {
                    "BINARY".to_string()
                } else {
                    let sub = preview.mime_type.split('/').nth(1).unwrap_or("FILE");
                    sub.to_uppercase()
                };
                if let Some((_, Some(bcol))) = custom_ext_badge {
                    egui::Frame {
                        fill: Color32::from_rgba_unmultiplied(bcol.r(), bcol.g(), bcol.b(), 38),
                        rounding: Rounding::same(t.shape.radius_sm),
                        stroke: Stroke::new(1.0_f32, bcol),
                        inner_margin: Margin::symmetric(5.0, 1.5),
                        ..Default::default()
                    }
                    .show(ui, |ui| {
                        ui.label(RichText::new(&badge_text).color(bcol).size(9.0).strong());
                    });
                } else {
                    badge_widget(ui, t, &badge_text, false);
                }

                if let Some(ref lang) = preview.language {
                    badge_widget(ui, t, &lang.to_uppercase(), true);
                }
            });
        });
    });

    ui.add_space(sp.sm);

    // ── 2. Metadata Tablosu ──
    ui.vertical(|ui| {
        // Size
        let size_str = if is_dir {
            let (_, size_opt, calculating) = crate::backend::du_cache::resolve_dir_display(
                path,
                state.du_sizes.get(path).copied(),
                ui.ctx(),
                true,
            );
            if let Some(sz) = size_opt {
                human_size(sz)
            } else if calculating {
                "Hesaplanıyor…".to_string()
            } else {
                format!("{} öğe", preview.line_count.unwrap_or(0))
            }
        } else {
            human_size(size_bytes)
        };
        meta_row(ui, t, "Size", &size_str, false);

        // Modified
        if !modified.is_empty() {
            meta_row(ui, t, "Modified", &modified, false);
        }

        // Perms
        if !permissions.is_empty() {
            meta_row(ui, t, "Perms", &permissions, true);
        }

        // Dir item count / PDF page count / Archive entry count
        if is_dir {
            if let Some(cnt) = preview.line_count {
                meta_row(ui, t, "İçerik", &format!("{} öğe", cnt), false);
            }
        } else if preview.kind == "pdf" {
            if let Some(pages) = preview.line_count {
                meta_row(ui, t, "Sayfa", &format!("{} sayfa", pages), false);
            }
        } else if preview.kind == "archive" {
            if let Some(cnt) = preview.line_count {
                meta_row(ui, t, "Arşiv", &format!("{} öğe", cnt), false);
            }
            if let Some(uncomp) = preview.media_info.as_ref().and_then(|v| v.get("uncompressed_bytes")).and_then(|v| v.as_u64()) {
                meta_row(ui, t, "Açık Boyut", &human_size(uncomp), false);
            }
        }
    });

    ui.add_space(sp.sm);

    // Çalıştırılabilir kod/betik dosyaları için tek tıkla yerleşik terminalde komutu hazırla
    if !is_dir && state.file_chooser.is_none() {
        if let Some((_cmd_cwd, preview_cmd)) = suggest_terminal_command_for_file(path, is_exec) {
            let term_btn = egui::Button::new(
                RichText::new(format!("{}  Terminalde Çalıştır", icon(t, "terminal")))
                    .color(Color32::WHITE)
                    .size(t.typography.size_xs)
                    .strong(),
            )
            .fill(c.accent_dim())
            .stroke(Stroke::new(1.0_f32, c.accent()))
            .rounding(Rounding::same(t.shape.radius_sm))
            .min_size(Vec2::new(ui.available_width(), 26.0));
            if ui
                .add(term_btn)
                .on_hover_text(format!("Terminali açar ve komutu yazar (Enter ile çalıştır):\n{}", preview_cmd))
                .clicked()
            {
                prepare_terminal_command_for_file(state, path, is_exec);
            }
            ui.add_space(sp.xs);
        }
    }

    // ── 3. Ayrım Çizgisi ──
    let sep_rect = ui.available_rect_before_wrap();
    if sep_rect.width() > 0.0 {
        ui.painter().hline(
            sep_rect.left()..=sep_rect.right(),
            sep_rect.top(),
            Stroke::new(1.0_f32, c.border()),
        );
    }
    ui.add_space(sp.sm);

    // ── 4. İçerik Bölümü ──
    let ext_lower = file_ext.to_lowercase();
    if ext_lower == "svg" {
        render_svg(ui, t, preview, path);
        return;
    }
    if ext_lower == "gif" {
        render_gif(ui, t, path);
        return;
    }

    match preview.kind.as_str() {
        "image"   => render_image(ui, t, preview),
        "pdf"     => render_pdf(ui, t, preview, path),
        "cad3d"   => render_cad3d(ui, t, preview, path),
        "archive" => render_archive(ui, t, preview, path, state, tx),
        "text"    => render_text(ui, t, preview),
        "dir"     => render_dir(ui, t, preview, path, state),
        "video"   => render_media(ui, t, preview, "video", path, state),
        "audio"   => render_media(ui, t, preview, "audio", path, state),
        "binary"  => render_binary(ui, t, preview),
        _         => render_generic(ui, t, preview),
    }
}

// ── Image & SVG Shared Texture Helper ────────────────────────────────────────

fn draw_preview_texture_box(
    ui: &mut Ui,
    t: &AexTheme,
    handle: &egui::TextureHandle,
    label_prefix: Option<&str>,
) {
    let c = &t.colors;
    let sp = &t.spacing;
    let size = handle.size_vec2();
    let avail_x = ui.available_width().max(1.0);
    // Genişleyen önizleme paneliyle birlikte resmin de özgürce büyümesini sağla (420px sabit tavan yok)
    let max_h = (avail_x * 2.6).max(960.0);
    let scale = (avail_x / size.x.max(1.0)).min(max_h / size.y.max(1.0));
    let disp = Vec2::new((size.x * scale).max(1.0), (size.y * scale).max(1.0));

    ui.vertical_centered(|ui| {
        ui.add(
            egui::Image::new(SizedTexture::new(handle, disp))
                .rounding(Rounding::same(t.shape.radius_sm)),
        );
    });
    ui.add_space(sp.xs);
    let dim_txt = match label_prefix {
        Some(prefix) => format!("{}  •  {}×{}", prefix, size.x as u32, size.y as u32),
        None => format!("{}×{}", size.x as u32, size.y as u32),
    };
    ui.label(
        RichText::new(dim_txt)
            .color(c.text_hint())
            .size(t.typography.size_xs),
    );
}

fn render_rgba_image_box(
    ui: &mut Ui,
    t: &AexTheme,
    tex_id: egui::Id,
    tex_name: &str,
    raw: &[u8],
    w: u32,
    h: u32,
    label_prefix: Option<&str>,
) {
    let handle: egui::TextureHandle = {
        let cached = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(tex_id));
        match cached {
            Some(h) => h,
            None => {
                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                    [w as usize, h as usize],
                    raw,
                );
                let new_h = ui.ctx().load_texture(
                    tex_name,
                    color_img,
                    egui::TextureOptions::LINEAR,
                );
                ui.ctx().data_mut(|d| d.insert_temp(tex_id, new_h.clone()));
                new_h
            }
        }
    };
    draw_preview_texture_box(ui, t, &handle, label_prefix);
}

fn render_image(ui: &mut Ui, t: &AexTheme, preview: &FilePreview) {
    let c = &t.colors;
    if let Some((ref raw, w, h)) = preview.image_rgba {
        render_rgba_image_box(
            ui,
            t,
            egui::Id::new("preview_tex_handle"),
            "preview_img",
            raw,
            w,
            h,
            None,
        );
    } else {
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(icon(t, "preview")).color(t.colors.accent()).size(48.0));
            ui.label(
                RichText::new("Resim önizleme için çok büyük")
                    .color(c.text_hint())
                    .size(t.typography.size_xs),
            );
        });
    }
}

// ── SVG ───────────────────────────────────────────────────────────────────────

fn render_svg(ui: &mut Ui, t: &AexTheme, preview: &FilePreview, path: &str) {
    let c = &t.colors;
    let tex_id = egui::Id::new("svg_tex_handle");

    if let Some((ref raw, w, h)) = preview.image_rgba {
        render_rgba_image_box(ui, t, tex_id, "preview_svg", raw, w, h, Some("SVG Vektör"));
        return;
    }

    // Önbellekte eski FilePreview varsa doğrudan rasterize et
    if let Some(cached) = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(tex_id)) {
        draw_preview_texture_box(ui, t, &cached, Some("SVG Vektör"));
        return;
    }

    let fallback_rgba = std::fs::read(path)
        .ok()
        .and_then(|bytes| crate::backend::preview::rasterize_svg_rgba(&bytes));
    if let Some((raw, w, h)) = fallback_rgba {
        render_rgba_image_box(ui, t, tex_id, "preview_svg", &raw, w, h, Some("SVG Vektör"));
    } else {
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(icon(t, "image")).color(c.text_hint()).size(42.0));
            ui.label(
                RichText::new("SVG dosyası çözümlenemedi")
                    .color(c.text_hint())
                    .size(t.typography.size_xs),
            );
        });
    }
}

// ── PDF (Tek & Çok Sayfalı Sayfa Önizleme) ─────────────────────────────────────

#[derive(Clone)]
struct PdfViewerState {
    cur_page: usize,
    pages: std::collections::HashMap<usize, egui::TextureHandle>,
    page_order: std::collections::VecDeque<usize>,
    failed_pages: std::collections::HashSet<usize>,
}

impl Default for PdfViewerState {
    fn default() -> Self {
        Self {
            cur_page: 1,
            pages: std::collections::HashMap::new(),
            page_order: std::collections::VecDeque::new(),
            failed_pages: std::collections::HashSet::new(),
        }
    }
}

impl PdfViewerState {
    fn insert_page(&mut self, page: usize, tex: egui::TextureHandle) {
        if !self.pages.contains_key(&page) {
            self.page_order.push_back(page);
            while self.page_order.len() > 12 {
                if let Some(evict) = self.page_order.pop_front() {
                    self.pages.remove(&evict);
                }
            }
        }
        self.pages.insert(page, tex);
    }
}

fn render_pdf(ui: &mut Ui, t: &AexTheme, preview: &FilePreview, path: &str) {
    let c = &t.colors;
    let sp = &t.spacing;
    let total_pages = preview.line_count.unwrap_or(1).max(1);
    let viewer_id = egui::Id::new(format!("pdf_viewer_{}", path));

    let mut viewer = ui.ctx().data_mut(|d| {
        d.get_temp::<PdfViewerState>(viewer_id).unwrap_or_default()
    });
    viewer.cur_page = viewer.cur_page.clamp(1, total_pages);

    // İlk sayfa zaten backend tarafından önizleme yüklemesinde çözüldüyse anında önbelleğe ekle
    if !viewer.pages.contains_key(&1) {
        if let Some((ref raw, w, h)) = preview.image_rgba {
            let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], raw);
            let tex = ui.ctx().load_texture(
                format!("pdf_p1_{}", path),
                color_img,
                egui::TextureOptions::LINEAR,
            );
            viewer.insert_page(1, tex);
        }
    }

    // Birden fazla sayfa varsa kompakt sayfa değiştirme çubuğu göster
    if total_pages > 1 {
        ui.horizontal(|ui| {
            let btn_sz = Vec2::new(26.0, 22.0);
            let prev_en = viewer.cur_page > 1;
            let next_en = viewer.cur_page < total_pages;

            if ui
                .add_enabled(
                    prev_en,
                    egui::Button::new(RichText::new("⏮").size(11.0))
                        .min_size(btn_sz)
                        .fill(c.bg_surface1())
                        .rounding(Rounding::same(t.shape.radius_sm)),
                )
                .on_hover_text("İlk sayfa")
                .clicked()
            {
                viewer.cur_page = 1;
            }
            if ui
                .add_enabled(
                    prev_en,
                    egui::Button::new(RichText::new("◀").size(11.0))
                        .min_size(btn_sz)
                        .fill(c.bg_surface1())
                        .rounding(Rounding::same(t.shape.radius_sm)),
                )
                .on_hover_text("Önceki sayfa")
                .clicked()
            {
                viewer.cur_page = viewer.cur_page.saturating_sub(1).max(1);
            }

            ui.label(
                RichText::new(format!("Sayfa {} / {}", viewer.cur_page, total_pages))
                    .color(c.text_secondary())
                    .size(t.typography.size_xs)
                    .strong(),
            );

            if ui
                .add_enabled(
                    next_en,
                    egui::Button::new(RichText::new("▶").size(11.0))
                        .min_size(btn_sz)
                        .fill(c.bg_surface1())
                        .rounding(Rounding::same(t.shape.radius_sm)),
                )
                .on_hover_text("Sonraki sayfa")
                .clicked()
            {
                viewer.cur_page = (viewer.cur_page + 1).min(total_pages);
            }
            if ui
                .add_enabled(
                    next_en,
                    egui::Button::new(RichText::new("⏭").size(11.0))
                        .min_size(btn_sz)
                        .fill(c.bg_surface1())
                        .rounding(Rounding::same(t.shape.radius_sm)),
                )
                .on_hover_text("Son sayfa")
                .clicked()
            {
                viewer.cur_page = total_pages;
            }
        });
        ui.add_space(sp.xs);
    }

    let page = viewer.cur_page;
    let pending_id = egui::Id::new(format!("pdf_pending_{}_{}", path, page));
    let req_id = egui::Id::new(format!("pdf_req_{}_{}", path, page));

    if let Some(pending_res) = ui.ctx().data_mut(|d| d.remove_temp::<Option<egui::ColorImage>>(pending_id)) {
        ui.ctx().data_mut(|d| d.remove::<bool>(req_id));
        match pending_res {
            Some(color_img) => {
                let tex = ui.ctx().load_texture(
                    format!("pdf_p{}_{}", page, path),
                    color_img,
                    egui::TextureOptions::LINEAR,
                );
                viewer.insert_page(page, tex);
            }
            None => {
                viewer.failed_pages.insert(page);
            }
        }
    }

    if let Some(handle) = viewer.pages.get(&page) {
        let size = handle.size_vec2();
        let avail_x = (ui.available_width() - 4.0).max(1.0);
        let scale = avail_x / size.x.max(1.0);
        let disp = Vec2::new((size.x * scale).max(1.0), (size.y * scale).max(1.0));
        ui.vertical_centered(|ui| {
            egui::Frame {
                stroke: Stroke::new(1.0_f32, c.border()),
                rounding: Rounding::same(t.shape.radius_sm),
                ..Default::default()
            }
            .show(ui, |ui| {
                ui.add(
                    egui::Image::new(SizedTexture::new(handle, disp))
                        .rounding(Rounding::same(t.shape.radius_sm)),
                );
            });
        });
        ui.add_space(sp.xs);
        ui.label(
            RichText::new(format!("PDF Sayfa {} • {}×{}", page, size.x as u32, size.y as u32))
                .color(c.text_hint())
                .size(t.typography.size_xs),
        );
    } else if viewer.failed_pages.contains(&page) {
        ui.vertical_centered(|ui| {
            ui.add_space(sp.md);
            ui.label(RichText::new(icon(t, "pdf")).color(c.danger()).size(38.0));
            ui.add_space(sp.xs);
            ui.label(
                RichText::new("PDF sayfası oluşturulamadı (pdftoppm hatası veya şifreli PDF)")
                    .color(c.text_hint())
                    .size(t.typography.size_xs),
            );
        });
    } else {
        let is_req = ui.ctx().data_mut(|d| d.get_temp::<bool>(req_id).unwrap_or(false));
        if !is_req {
            ui.ctx().data_mut(|d| d.insert_temp(req_id, true));
            let p_owned = path.to_string();
            let ctx_c = ui.ctx().clone();
            std::thread::spawn(move || {
                let ci_opt = crate::backend::preview::render_pdf_page_rgba(&p_owned, page, 130)
                    .map(|(raw, w, h)| egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &raw));
                ctx_c.data_mut(|d| d.insert_temp(pending_id, ci_opt));
                ctx_c.request_repaint();
            });
        }
        ui.vertical_centered(|ui| {
            ui.add_space(sp.md);
            ui.spinner();
            ui.add_space(sp.xs);
            ui.label(
                RichText::new(format!("Sayfa {} yükleniyor…", page))
                    .color(c.text_hint())
                    .size(t.typography.size_xs),
            );
        });
    }

    ui.ctx().data_mut(|d| d.insert_temp(viewer_id, viewer));
}

// ── GIF ───────────────────────────────────────────────────────────────────────

#[derive(Clone)]
struct GifCache {
    frames:   Vec<egui::TextureHandle>,
    delays:   Vec<u64>,
    total_ms: u64,
    size:     [u32; 2],
}

#[derive(Clone)]
pub struct DecodedGifFrame {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub delay_ms: u64,
}

pub fn load_gif_frames(path: &str) -> Vec<DecodedGifFrame> {
    use image::AnimationDecoder;

    // 1. Try reading bytes: standard fs or elevated sudo
    let bytes = std::fs::read(path)
        .or_else(|_| crate::backend::fs_ops::read_file_bytes_elevated(path))
        .ok();

    if let Some(ref data) = bytes {
        // Strateji 1: image::codecs::gif::GifDecoder via into_frames()
        let cursor = std::io::Cursor::new(data);
        if let Ok(dec) = image::codecs::gif::GifDecoder::new(cursor) {
            let mut frames_out = Vec::new();
            for item in dec.into_frames() {
                if let Ok(frame) = item {
                    let (numer, denom) = frame.delay().numer_denom_ms();
                    let delay_ms = if denom == 0 { 100 } else { (numer as u64 / denom as u64).max(20) };
                    let img = frame.into_buffer();
                    let (w, h) = img.dimensions();
                    frames_out.push(DecodedGifFrame {
                        rgba: img.into_raw(),
                        width: w,
                        height: h,
                        delay_ms,
                    });
                }
            }
            if !frames_out.is_empty() {
                return frames_out;
            }
        }

        // Strateji 2: Tek kare veya statik GIF (image::load_from_memory)
        if let Ok(dyn_img) = image::load_from_memory_with_format(data, image::ImageFormat::Gif)
            .or_else(|_| image::load_from_memory(data)) {
            let rgba = dyn_img.to_rgba8();
            let (w, h) = rgba.dimensions();
            return vec![DecodedGifFrame {
                rgba: rgba.into_raw(),
                width: w,
                height: h,
                delay_ms: 100,
            }];
        }
    }

    Vec::new()
}

fn render_gif(ui: &mut Ui, t: &AexTheme, path: &str) {
    let c  = &t.colors;
    let sp = &t.spacing;

    let root_epoch = crate::backend::fs_ops::root_vault_epoch();
    let gif_key    = format!("{}_{}", path, root_epoch);
    let gif_id     = egui::Id::new(format!("gif_cache_{}", gif_key));
    let time_id    = egui::Id::new(format!("gif_start_{}", gif_key));
    let req_id     = egui::Id::new(format!("gif_req_loading_{}", gif_key));
    let pending_id = egui::Id::new(format!("gif_pending_{}", gif_key));

    // Arka plandaki decode thread'i tamamlandıysa kareleri dokuya dönüştür
    let pending: Option<Vec<DecodedGifFrame>> = ui.ctx().data_mut(|d| d.get_temp(pending_id));
    if let Some(decoded) = pending {
        ui.ctx().data_mut(|d| d.remove::<Vec<DecodedGifFrame>>(pending_id));
        let new_cache = if !decoded.is_empty() {
            let mut handles = Vec::with_capacity(decoded.len());
            let mut delays  = Vec::with_capacity(decoded.len());
            let mut size    = [decoded[0].width, decoded[0].height];

            for (i, frame) in decoded.into_iter().enumerate() {
                delays.push(frame.delay_ms);
                if i == 0 { size = [frame.width, frame.height]; }

                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                    [frame.width as usize, frame.height as usize],
                    &frame.rgba,
                );
                let handle = ui.ctx().load_texture(
                    format!("gif_frame_{}_{}", path, i),
                    color_img,
                    egui::TextureOptions::LINEAR,
                );
                handles.push(handle);
            }

            let total_ms = delays.iter().sum::<u64>().max(1);
            GifCache { frames: handles, delays, total_ms, size }
        } else {
            GifCache { frames: vec![], delays: vec![], total_ms: 1, size: [1, 1] }
        };
        ui.ctx().data_mut(|d| {
            d.insert_temp(gif_id, new_cache);
            d.insert_temp(time_id, std::time::Instant::now());
            d.remove::<bool>(req_id);
        });
    }

    let existing = ui.ctx().data_mut(|d| d.get_temp::<GifCache>(gif_id));
    let cache: GifCache = match existing {
        Some(c) => c,
        None => {
            let loading: bool = ui.ctx().data_mut(|d| d.get_temp(req_id).unwrap_or(false));
            if !loading {
                ui.ctx().data_mut(|d| d.insert_temp(req_id, true));
                let path_c = path.to_string();
                let ctx_c = ui.ctx().clone();
                std::thread::spawn(move || {
                    let decoded = load_gif_frames(&path_c);
                    ctx_c.data_mut(|d| {
                        d.insert_temp(pending_id, decoded);
                    });
                    ctx_c.request_repaint();
                });
            }
            ui.vertical_centered(|ui| {
                ui.add_space(sp.md);
                ui.spinner();
                ui.add_space(sp.xs);
                ui.label(RichText::new("GIF yükleniyor…").color(c.text_hint()).size(t.typography.size_xs));
            });
            return;
        }
    };

    if cache.frames.is_empty() {
        ui.label(RichText::new("GIF çözülemedi").color(c.danger()).size(t.typography.size_sm));
        return;
    }

    let start: std::time::Instant = ui.ctx().data_mut(|d| {
        d.get_temp(time_id).unwrap_or_else(|| {
            let now = std::time::Instant::now();
            d.insert_temp(time_id, now);
            now
        })
    });

    let elapsed_ms = (start.elapsed().as_millis() as u64) % cache.total_ms;
    let mut acc = 0u64;
    let mut frame_idx = 0;
    for (i, &delay) in cache.delays.iter().enumerate() {
        acc += delay;
        if elapsed_ms < acc {
            frame_idx = i;
            break;
        }
        frame_idx = i;
    }

    let handle = &cache.frames[frame_idx];
    let [w, h] = cache.size;

    let avail_x = ui.available_width().max(1.0);
    let scale   = avail_x / w as f32;
    let disp    = Vec2::new((w as f32 * scale).max(1.0), (h as f32 * scale).max(1.0));

    ui.vertical_centered(|ui| {
        ui.image(SizedTexture::new(handle, disp));
    });
    ui.add_space(sp.sm);
    ui.label(
        RichText::new(format!(
            "{}×{}  •  {} kare  •  {:.1} fps",
            w, h,
            cache.frames.len(),
            1000.0 / cache.delays[frame_idx].max(1) as f32,
        ))
        .color(c.text_hint())
        .size(t.typography.size_xs)
    );

    let wait_ms = acc.saturating_sub(elapsed_ms).clamp(16, 200);
    let win_focused = crate::backend::workspace_activity::ctx_is_effectively_active(ui.ctx());
    if win_focused {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(wait_ms));
    }
}

// ── Text ──────────────────────────────────────────────────────────────────────

fn render_text(ui: &mut Ui, t: &AexTheme, preview: &FilePreview) {
    let c  = &t.colors;
    let sp = &t.spacing;

    if preview.is_truncated {
        ui.label(
            RichText::new("İlk 100 satır gösteriliyor")
                .color(c.text_hint())
                .size(9.0)
                .italics()
        );
        ui.add_space(sp.xs);
    } else if let Some(lines) = preview.line_count {
        ui.label(
            RichText::new(format!("{} satır", lines))
                .color(c.text_hint())
                .size(9.0)
                .italics()
        );
        ui.add_space(sp.xs);
    }

    if let Some(ref content) = preview.text_content {
        let box_fill = if t.effects.glass_panels {
            Color32::from_rgba_unmultiplied(
                c.bg_crust().r(), c.bg_crust().g(), c.bg_crust().b(),
                (t.effects.card_opacity * 160.0) as u8,
            )
        } else {
            c.bg_crust()
        };
        let max_w = (ui.available_width() - sp.sm * 2.0).max(40.0);
        let avail_h = (ui.available_height() - sp.sm).max(280.0);
        egui::Frame {
            fill: box_fill,
            rounding: Rounding::same(t.shape.radius_sm),
            inner_margin: Margin::same(sp.sm),
            stroke: Stroke::new(1.0_f32, c.border()),
            ..Default::default()
        }
        .show(ui, |ui| {
            ui.set_max_width(max_w);
            egui::ScrollArea::vertical()
                .id_salt("preview_text_scroll_inner")
                .max_height(avail_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(max_w);
                    ui.add(
                        egui::Label::new(
                            RichText::new(content)
                                .font(FontId::new(9.5, FontFamily::Monospace))
                                .color(c.text_secondary())
                        )
                        .wrap_mode(egui::TextWrapMode::Wrap)
                    );
                });
        });
    }
}

fn format_preview_entry(name: &str, is_dir: bool, max_chars: usize) -> String {
    let char_count = name.chars().count();
    if char_count <= max_chars || max_chars <= 4 {
        return name.to_string();
    }
    if is_dir {
        let prefix: String = name.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", prefix)
    } else {
        if let Some(dot_idx) = name.rfind('.') {
            let stem = &name[..dot_idx];
            let ext = &name[dot_idx..]; // includes dot
            let ext_len = ext.chars().count();
            if ext_len < max_chars.saturating_sub(2) {
                let keep_stem = max_chars.saturating_sub(ext_len + 1);
                let stem_prefix: String = stem.chars().take(keep_stem).collect();
                return format!("{}…{}", stem_prefix, ext);
            }
        }
        let prefix: String = name.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", prefix)
    }
}

// ── Dir ───────────────────────────────────────────────────────────────────────

fn render_dir(ui: &mut Ui, t: &AexTheme, preview: &FilePreview, path: &str, state: &mut AppState) {
    if ui.available_width() < 10.0 { return; }
    let c  = &t.colors;
    let sp = &t.spacing;
    let item_count = preview.line_count.unwrap_or(0);

    let (cnt_opt, size_opt, calculating) = crate::backend::du_cache::resolve_dir_display(
        path,
        state.du_sizes.get(path).copied(),
        ui.ctx(),
        true,
    );
    let display_count = cnt_opt.unwrap_or(item_count);
    let size_str = if let Some(sz) = size_opt {
        format!("  ·  {}", super::human_size(sz))
    } else if calculating {
        let request_id = egui::Id::new(format!("du_req_{}", path));
        let already_requested: bool = ui.ctx().data_mut(|d| d.get_temp(request_id).unwrap_or(false));
        if !already_requested {
            ui.ctx().data_mut(|d| d.insert_temp(request_id, true));
            state.pending_du_request = Some(path.to_string());
        }
        "  ·  Hesaplanıyor…".into()
    } else {
        String::new()
    };

    ui.vertical_centered(|ui| {
        let dir_col = crate::ui::folder_color_for_path(t, path);
        ui.label(RichText::new(icon(t, "folder_open")).color(dir_col).size(42.0));
        ui.add_space(sp.xs);
        ui.label(
            RichText::new(format!("{} öğe{}", display_count, size_str))
                .color(c.text_secondary())
                .size(t.typography.size_base)
                .strong()
        );
    });

    ui.add_space(sp.sm);

    if let Some(ref entries) = preview.dir_entries {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("KLASÖR İÇERİĞİ")
                    .color(c.text_hint())
                    .size(t.typography.size_xs)
                    .strong()
            );
        });
        ui.add_space(sp.xs);

        let row_h = 24.0_f32;
        for (name, is_sub_dir) in entries {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
            let is_hovered = resp.hovered();

            if is_hovered {
                let hover_bg = Color32::from_rgba_unmultiplied(
                    c.bg_surface2().r(), c.bg_surface2().g(), c.bg_surface2().b(), 70
                );
                ui.painter().rect_filled(rect, Rounding::same(t.shape.radius_sm), hover_bg);
            }

            let icon_str = if *is_sub_dir { icon(t, "folder") } else { icon(t, "file") };
            let child_full_path = format!("{}/{}", path.trim_end_matches('/'), name);
            let icon_col = if *is_sub_dir {
                crate::ui::folder_color_for_path(t, &child_full_path)
            } else {
                c.text_hint()
            };

            let icon_pos = Pos2::new(rect.min.x + 4.0, rect.center().y);
            ui.painter().text(
                icon_pos,
                Align2::LEFT_CENTER,
                icon_str,
                FontId::new(13.0, FontFamily::Monospace),
                icon_col,
            );

            let text_left = rect.min.x + 24.0;
            let text_max_w = (rect.max.x - text_left - 50.0).max(20.0);
            let approx_chars = (text_max_w / 7.0).floor() as usize;
            let display_name = format_preview_entry(name, *is_sub_dir, approx_chars.max(6));

            ui.painter().text(
                Pos2::new(text_left, rect.center().y),
                Align2::LEFT_CENTER,
                display_name,
                FontId::new(t.typography.size_xs + 0.5, FontFamily::Proportional),
                c.text_secondary(),
            );

            let sub_label = if *is_sub_dir { "klasör" } else { "" };
            if !sub_label.is_empty() {
                ui.painter().text(
                    Pos2::new(rect.max.x - 4.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    sub_label,
                    FontId::new(9.5, FontFamily::Proportional),
                    c.text_hint(),
                );
            }

            if resp.double_clicked() && *is_sub_dir {
                state.navigate(format!("{}/{}", path.trim_end_matches('/'), name));
            }

            resp.on_hover_text(if *is_sub_dir {
                format!("{}\n(Girmek için çift tıkla)", name)
            } else {
                name.clone()
            });
            ui.add_space(2.0);
        }

        if item_count > entries.len() {
            ui.add_space(sp.xs);
            ui.label(
                RichText::new(format!("…ve {} öğe daha", item_count - entries.len()))
                    .color(c.text_hint())
                    .size(t.typography.size_xs)
            );
        }
    }
}

// ── 3D / Blender / CAD Viewport & Metadata ─────────────────────────────────

#[derive(Clone)]
struct CadRasterCache {
    sig: (i32, i32, i32, i32, i32, u32, u32, [u8; 3]),
    tex: egui::TextureHandle,
}

#[derive(Clone)]
struct CadViewportState {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pan: Vec2,
    wireframe: bool,
    initialized: bool,
}

/// Piksel tabanlı Z-buffer 3D üçgen rasterizer:
/// Poligon stroke miter patlaması ("her yerden ip uzaması") veya yanlış derinlik sıralaması oluşturmaz.
fn rasterize_cad_triangles(
    triangles: &[[[f32; 3]; 3]],
    is_2d: bool,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pan_norm: Vec2,
    accent: Color32,
    rw: usize,
    rh: usize,
) -> egui::ColorImage {
    let mut pixels = vec![Color32::TRANSPARENT; rw * rh];
    let mut zbuf = vec![f32::NEG_INFINITY; rw * rh];

    let cx = rw as f32 * 0.5 + pan_norm.x;
    let cy = rh as f32 * 0.5 + pan_norm.y;
    let base_scale = (rw.min(rh) as f32 * 0.44) * zoom;
    let center = Pos2::new(cx, cy);

    let (sy, cy_rot) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();

    let proj = |p: [f32; 3]| -> (f32, f32, f32) {
        if is_2d {
            return (center.x + p[0] * base_scale, center.y - p[1] * base_scale, p[2]);
        }
        let x1 = p[0] * cy_rot - p[1] * sy;
        let y1 = p[0] * sy + p[1] * cy_rot;
        let z1 = p[2];
        let sx = x1;
        let sy_cam = z1 * cp + y1 * sp;
        let depth = y1 * cp - z1 * sp;
        (center.x + sx * base_scale, center.y - sy_cam * base_scale, depth)
    };

    for tri in triangles {
        let (x0, y0, d0) = proj(tri[0]);
        let (x1, y1, d1) = proj(tri[1]);
        let (x2, y2, d2) = proj(tri[2]);

        let area2 = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
        if area2.abs() < 0.05 {
            continue;
        }

        // Dünya/ekran normali ile stüdyo çift taraflı gölgeleme
        let ux = tri[1][0] - tri[0][0];
        let uy = tri[1][1] - tri[0][1];
        let uz = tri[1][2] - tri[0][2];
        let vx = tri[2][0] - tri[0][0];
        let vy = tri[2][1] - tri[0][1];
        let vz = tri[2][2] - tri[0][2];
        let nx = uy * vz - uz * vy;
        let ny = uz * vx - ux * vz;
        let nz = ux * vy - uy * vx;
        let n_len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
        let (nx, ny, nz) = (nx / n_len, ny / n_len, nz / n_len);

        // Kamera uzayındaki normal yönü (iki taraflı ışık + hafif kenar vurgusu)
        let n_cam_z = (nx * 0.42 + ny * 0.34 + nz * 0.84).abs();
        let n_cam_rim = (nx * 0.72 - ny * 0.65 + nz * 0.22).abs();
        let shade = (0.24 + 0.62 * n_cam_z + 0.14 * n_cam_rim).clamp(0.18, 1.0);

        let r = ((accent.r() as f32 * 0.55 + 95.0) * shade).clamp(24.0, 245.0) as u8;
        let g = ((accent.g() as f32 * 0.55 + 105.0) * shade).clamp(28.0, 245.0) as u8;
        let b = ((accent.b() as f32 * 0.55 + 120.0) * shade).clamp(36.0, 255.0) as u8;
        let col = Color32::from_rgb(r, g, b);

        let min_x = x0.min(x1).min(x2).floor().max(0.0) as usize;
        let max_x = x0.max(x1).max(x2).ceil().min((rw - 1) as f32) as usize;
        let min_y = y0.min(y1).min(y2).floor().max(0.0) as usize;
        let max_y = y0.max(y1).max(y2).ceil().min((rh - 1) as f32) as usize;
        if min_x > max_x || min_y > max_y {
            continue;
        }

        let inv_area = 1.0 / area2;
        for py in min_y..=max_y {
            let fy = py as f32 + 0.5;
            let row_off = py * rw;
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let w0 = ((x1 - fx) * (y2 - fy) - (x2 - fx) * (y1 - fy)) * inv_area;
                let w1 = ((x2 - fx) * (y0 - fy) - (x0 - fx) * (y2 - fy)) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                    let z = w0 * d0 + w1 * d1 + w2 * d2;
                    let idx = row_off + px;
                    if z > zbuf[idx] {
                        zbuf[idx] = z;
                        pixels[idx] = col;
                    }
                }
            }
        }
    }

    egui::ColorImage {
        size: [rw, rh],
        pixels,
    }
}

impl Default for CadViewportState {
    fn default() -> Self {
        Self {
            yaw: 0.65,
            pitch: 0.45,
            zoom: 1.0,
            pan: Vec2::ZERO,
            wireframe: false,
            initialized: false,
        }
    }
}

fn quote_shell_arg(arg: &str) -> String {
    if !arg.is_empty()
        && arg
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '/' | '+'))
    {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

/// Dosya uzantısı veya adı için yerleşik terminalde hazır bekleyecek komutu üretir.
/// Kullanıcıya inceleme / ek argüman ekleme / Enter ile çalıştırma imkânı verir.
pub fn suggest_terminal_command_for_file(path: &str, is_executable: bool) -> Option<(String, String)> {
    let p = std::path::Path::new(path);
    let fname = p.file_name()?.to_str()?;
    let parent_dir = p
        .parent()
        .map(|d| d.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/".to_string());
    let quoted = quote_shell_arg(fname);
    let fname_lower = fname.to_lowercase();
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    let cmd = match fname_lower.as_str() {
        "cargo.toml" => "cargo run".to_string(),
        "makefile" | "gnumakefile" => "make".to_string(),
        "package.json" => "npm start".to_string(),
        "cmakelists.txt" => "cmake -B build && cmake --build build".to_string(),
        "pkgbuild" => "makepkg -si".to_string(),
        "docker-compose.yml" | "docker-compose.yaml" | "compose.yml" | "compose.yaml" => {
            "docker compose up".to_string()
        }
        _ => match ext.as_str() {
            "py" | "pyw" => format!("python3 {}", quoted),
            "sh" | "bash" => format!("bash {}", quoted),
            "zsh" => format!("zsh {}", quoted),
            "fish" => format!("fish {}", quoted),
            "js" | "mjs" | "cjs" => format!("node {}", quoted),
            "ts" | "mts" | "cts" => {
                if std::process::Command::new("which")
                    .arg("bun")
                    .output()
                    .map(|o| o.status.success())
                    .unwrap_or(false)
                {
                    format!("bun run {}", quoted)
                } else {
                    format!("npx tsx {}", quoted)
                }
            }
            "rs" => {
                if p.parent().map(|d| d.join("Cargo.toml").exists()).unwrap_or(false) {
                    "cargo run".to_string()
                } else {
                    format!("rustc {} -o /tmp/aex_run && /tmp/aex_run", quoted)
                }
            }
            "go" => format!("go run {}", quoted),
            "lua" => format!("lua {}", quoted),
            "rb" => format!("ruby {}", quoted),
            "pl" => format!("perl {}", quoted),
            "php" => format!("php {}", quoted),
            "c" => format!("gcc {} -o /tmp/aex_run && /tmp/aex_run", quoted),
            "cpp" | "cc" | "cxx" => format!("g++ {} -o /tmp/aex_run && /tmp/aex_run", quoted),
            "ps1" => format!("pwsh {}", quoted),
            "r" => format!("Rscript {}", quoted),
            "awk" => format!("awk -f {}", quoted),
            "scad" => format!("openscad {}", quoted),
            _ if is_executable => {
                if matches!(
                    ext.as_str(),
                    "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "pdf" | "mp4" | "mkv" | "mp3" | "zip" | "tar" | "gz" | "iso"
                ) {
                    return None;
                }
                format!("./{}", quoted)
            }
            _ => return None,
        },
    };
    Some((parent_dir, cmd))
}

pub fn prepare_terminal_command_for_file(
    state: &mut AppState,
    path: &str,
    is_executable: bool,
) -> bool {
    if state.file_chooser.is_some() {
        return false;
    }
    if let Some((cwd, cmd)) = suggest_terminal_command_for_file(path, is_executable) {
        state.terminal.open = true;
        state.terminal.cwd = cwd;
        state.terminal.input = cmd;
        state.terminal.history_cursor = None;
        state.terminal.should_focus = true;
        state.terminal.scroll_to_bottom = true;
        return true;
    }
    false
}

#[inline]
fn project_cad_point(
    p: [f32; 3],
    is_2d: bool,
    yaw: f32,
    pitch: f32,
    center: Pos2,
    scale: f32,
) -> (Pos2, f32) {
    if is_2d {
        // AutoCAD/DXF Y yukarı artar; ekran koordinatı aşağı arttığı için -p[1]
        return (
            Pos2::new(center.x + p[0] * scale, center.y - p[1] * scale),
            p[2],
        );
    }
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    // Z-up CAD koordinatından (Blender / STL / DXF) sağ elli kamera projeksiyonuna dönüşüm
    let x1 = p[0] * cy - p[1] * sy;
    let y1 = p[0] * sy + p[1] * cy;
    let z1 = p[2];

    let sx = x1;
    let sy_cam = z1 * cp + y1 * sp;
    let depth = y1 * cp - z1 * sp;
    (
        Pos2::new(center.x + sx * scale, center.y - sy_cam * scale),
        depth,
    )
}

fn render_cad3d(ui: &mut Ui, t: &AexTheme, preview: &FilePreview, path: &str) {
    let c = &t.colors;
    let sp = &t.spacing;

    if let Some((ref raw, w, h)) = preview.image_rgba {
        render_rgba_image_box(
            ui,
            t,
            egui::Id::new("cad_thumb_tex_handle"),
            "preview_cad_thumb",
            raw,
            w,
            h,
            Some("Gömülü Önizleme"),
        );
        ui.add_space(sp.sm);
    }

    let Some(ref cad) = preview.cad_data else {
        render_generic(ui, t, preview);
        return;
    };

    let has_geo = !cad.triangles.is_empty() || !cad.segments.is_empty() || !cad.points.is_empty();
    if has_geo {
        let vp_id = egui::Id::new(format!("cad_vp_{}", path));
        let mut vp: CadViewportState = ui.ctx().data_mut(|d| d.get_temp(vp_id).unwrap_or_default());
        if !vp.initialized {
            vp.initialized = true;
            if cad.is_2d_drawing {
                vp.yaw = 0.0;
                vp.pitch = 0.0;
            }
        }

        // Kontrol çubuğu: Yakınlaştır, Uzaklaştır, Tel Kafes/Katı, Sıfırla
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui
                .small_button("➕")
                .on_hover_text("Yakınlaştır")
                .clicked()
            {
                vp.zoom = (vp.zoom * 1.2).min(6.0);
            }
            if ui
                .small_button("➖")
                .on_hover_text("Uzaklaştır")
                .clicked()
            {
                vp.zoom = (vp.zoom / 1.2).max(0.25);
            }
            if !cad.triangles.is_empty() {
                let wf_lbl = if vp.wireframe { "Katı" } else { "Tel Kafes" };
                if ui.small_button(wf_lbl).clicked() {
                    vp.wireframe = !vp.wireframe;
                }
            }
            if ui.small_button("↺ Sıfırla").clicked() {
                vp = CadViewportState::default();
                vp.initialized = true;
                if cad.is_2d_drawing {
                    vp.yaw = 0.0;
                    vp.pitch = 0.0;
                }
            }
        });
        ui.add_space(4.0);

        let avail_w = ui.available_width().max(180.0);
        let vp_h = (avail_w * 0.78).clamp(210.0, 620.0);
        let (vp_rect, vp_resp) = ui.allocate_exact_size(Vec2::new(avail_w, vp_h), Sense::click_and_drag());

        if vp_resp.hovered() {
            let scroll_y = ui.input(|i| {
                if i.raw_scroll_delta.y.abs() > 0.01 {
                    i.raw_scroll_delta.y
                } else {
                    i.smooth_scroll_delta.y
                }
            });
            if scroll_y.abs() > 0.05 {
                let factor = (1.0 + (scroll_y * 0.0022)).clamp(0.75, 1.35);
                vp.zoom = (vp.zoom * factor).clamp(0.25, 8.0);
                // Fare 3D/CAD alanının üzerindeyken kaydırma olayı dış önizleme kaydırma çubuğuna gitmesin!
                ui.ctx().input_mut(|i| {
                    i.raw_scroll_delta = Vec2::ZERO;
                    i.smooth_scroll_delta = Vec2::ZERO;
                });
            }
            if cad.is_2d_drawing {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
            } else {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        if vp_resp.dragged() {
            let delta = vp_resp.drag_delta();
            if cad.is_2d_drawing {
                vp.pan += delta;
            } else {
                vp.yaw += delta.x * 0.012;
                vp.pitch = (vp.pitch + delta.y * 0.012).clamp(-1.55, 1.55);
            }
        }

        // Tuval arkaplanı + CAD ızgarası
        let painter = ui.painter().with_clip_rect(vp_rect.intersect(ui.clip_rect()));
        painter.rect_filled(vp_rect, Rounding::same(t.shape.radius_md), Color32::from_rgb(16, 19, 27));
        painter.rect_stroke(vp_rect, Rounding::same(t.shape.radius_md), Stroke::new(1.0_f32, c.border()));

        let grid_col = Color32::from_rgba_unmultiplied(120, 140, 180, 26);
        let step_px = (vp_rect.width().min(vp_rect.height()) / 8.0).max(16.0);
        let mut gx = vp_rect.center().x % step_px;
        while gx < vp_rect.max.x {
            if gx > vp_rect.min.x {
                painter.vline(gx, vp_rect.min.y..=vp_rect.max.y, Stroke::new(1.0_f32, grid_col));
            }
            gx += step_px;
        }
        let mut gy = vp_rect.center().y % step_px;
        while gy < vp_rect.max.y {
            if gy > vp_rect.min.y {
                painter.hline(vp_rect.min.x..=vp_rect.max.x, gy, Stroke::new(1.0_f32, grid_col));
            }
            gy += step_px;
        }

        let view_center = vp_rect.center() + vp.pan;
        let base_scale = (vp_rect.width().min(vp_rect.height()) * 0.44) * vp.zoom;

        // 1. Üçgen mesh çizimi (Katı Z-buffer doku veya Tel Kafes çizgi)
        if !cad.triangles.is_empty() {
            let ac = c.accent();
            if vp.wireframe {
                let wire_col = Color32::from_rgba_unmultiplied(
                    ac.r().max(110),
                    ac.g().max(155),
                    ac.b().max(210),
                    190,
                );
                let stroke = Stroke::new(1.0_f32, wire_col);
                for tri in &cad.triangles {
                    let (p0, _) = project_cad_point(tri[0], cad.is_2d_drawing, vp.yaw, vp.pitch, view_center, base_scale);
                    let (p1, _) = project_cad_point(tri[1], cad.is_2d_drawing, vp.yaw, vp.pitch, view_center, base_scale);
                    let (p2, _) = project_cad_point(tri[2], cad.is_2d_drawing, vp.yaw, vp.pitch, view_center, base_scale);
                    painter.line_segment([p0, p1], stroke);
                    painter.line_segment([p1, p2], stroke);
                    painter.line_segment([p2, p0], stroke);
                }
            } else {
                let rw = (vp_rect.width().round() as usize).clamp(240, 620);
                let rh = (vp_rect.height().round() as usize).clamp(180, 520);
                let sx_ratio = rw as f32 / vp_rect.width().max(1.0);
                let sy_ratio = rh as f32 / vp_rect.height().max(1.0);
                let scaled_pan = Vec2::new(vp.pan.x * sx_ratio, vp.pan.y * sy_ratio);
                let sig = (
                    (vp.yaw * 500.0).round() as i32,
                    (vp.pitch * 500.0).round() as i32,
                    (vp.zoom * 500.0).round() as i32,
                    scaled_pan.x.round() as i32,
                    scaled_pan.y.round() as i32,
                    rw as u32,
                    rh as u32,
                    [ac.r(), ac.g(), ac.b()],
                );
                let tex_cache_id = egui::Id::new(format!("cad_tex_{}", path));
                let cached: Option<CadRasterCache> = ui.ctx().data_mut(|d| d.get_temp(tex_cache_id));
                let tex_handle = match cached {
                    Some(c_hit) if c_hit.sig == sig => c_hit.tex,
                    _ => {
                        let img = rasterize_cad_triangles(
                            &cad.triangles,
                            cad.is_2d_drawing,
                            vp.yaw,
                            vp.pitch,
                            vp.zoom,
                            scaled_pan,
                            ac,
                            rw,
                            rh,
                        );
                        let tex = ui.ctx().load_texture(
                            format!("cad_raster_{}", path),
                            img,
                            egui::TextureOptions::LINEAR,
                        );
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                tex_cache_id,
                                CadRasterCache {
                                    sig,
                                    tex: tex.clone(),
                                },
                            )
                        });
                        tex
                    }
                };
                painter.image(
                    tex_handle.id(),
                    vp_rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }

        // 2. Vektör segment çizimi (DXF, IGES, glTF bbox)
        if !cad.segments.is_empty() {
            for (a, b, rgb) in &cad.segments {
                let (p0, _) = project_cad_point(*a, cad.is_2d_drawing, vp.yaw, vp.pitch, view_center, base_scale);
                let (p1, _) = project_cad_point(*b, cad.is_2d_drawing, vp.yaw, vp.pitch, view_center, base_scale);
                painter.line_segment(
                    [p0, p1],
                    Stroke::new(1.25_f32, Color32::from_rgb(rgb[0], rgb[1], rgb[2])),
                );
            }
        }

        // 3. Nokta bulutu (STEP / IGES CARTESIAN_POINT)
        if !cad.points.is_empty() && cad.triangles.is_empty() {
            let pt_col = Color32::from_rgb(137, 220, 235);
            for pt in &cad.points {
                let (pos, _) = project_cad_point(*pt, cad.is_2d_drawing, vp.yaw, vp.pitch, view_center, base_scale);
                painter.circle_filled(pos, 1.5, pt_col);
            }
        }

        // Sol alt köşe eksen göstergesi (X/Y/Z)
        let gizmo_origin = Pos2::new(vp_rect.min.x + 22.0, vp_rect.max.y - 22.0);
        let axes = [
            ([1.0, 0.0, 0.0], Color32::from_rgb(243, 139, 168), "X"),
            ([0.0, 1.0, 0.0], Color32::from_rgb(166, 227, 161), "Y"),
            ([0.0, 0.0, 1.0], Color32::from_rgb(137, 180, 250), "Z"),
        ];
        for (vec_a, acol, lbl) in axes {
            if cad.is_2d_drawing && lbl == "Z" {
                continue;
            }
            let (end_p, _) = project_cad_point(vec_a, cad.is_2d_drawing, vp.yaw, vp.pitch, gizmo_origin, 14.0);
            painter.line_segment([gizmo_origin, end_p], Stroke::new(1.5_f32, acol));
            painter.text(
                end_p + Vec2::new(3.0, -3.0),
                Align2::LEFT_CENTER,
                lbl,
                FontId::new(8.5, FontFamily::Monospace),
                acol,
            );
        }

        let hint_txt = if cad.is_2d_drawing {
            "Sürükle: Kaydır · Tekerlek: Yakınlaştır"
        } else {
            "Sürükle: 3D Döndür · Tekerlek: Yakınlaştır"
        };
        painter.text(
            Pos2::new(vp_rect.max.x - 8.0, vp_rect.max.y - 10.0),
            Align2::RIGHT_CENTER,
            hint_txt,
            FontId::new(9.0, FontFamily::Proportional),
            Color32::from_rgba_unmultiplied(200, 210, 230, 140),
        );

        ui.ctx().data_mut(|d| d.insert_temp(vp_id, vp));
        ui.add_space(sp.sm);
    }

    // 3D / CAD Teknik Özet Kartı
    meta_row(ui, t, "Format", &cad.format_label, false);
    if cad.vertex_count > 0 {
        meta_row(ui, t, "Köşe", &cad.vertex_count.to_string(), true);
    }
    if cad.face_count > 0 {
        meta_row(ui, t, "Yüzey", &cad.face_count.to_string(), true);
    }
    if cad.edge_or_entity_count > 0 {
        meta_row(
            ui,
            t,
            if cad.is_2d_drawing { "Öğe" } else { "Eleman" },
            &cad.edge_or_entity_count.to_string(),
            true,
        );
    }
    let dx = (cad.bounds_max[0] - cad.bounds_min[0]).abs();
    let dy = (cad.bounds_max[1] - cad.bounds_min[1]).abs();
    let dz = (cad.bounds_max[2] - cad.bounds_min[2]).abs();
    if dx > 1e-5 || dy > 1e-5 || dz > 1e-5 {
        meta_row(
            ui,
            t,
            "Sınır (W×D×H)",
            &format!("{:.2} × {:.2} × {:.2}", dx, dy, dz),
            true,
        );
    }
    for (k, v) in &cad.details {
        meta_row(ui, t, k, v, false);
    }
    if !cad.layers_or_objects.is_empty() {
        ui.add_space(sp.xs);
        ui.label(
            RichText::new(if cad.is_2d_drawing {
                "KATMANLAR"
            } else {
                "NESNELER / PARÇALAR"
            })
            .color(c.text_hint())
            .size(9.5)
            .strong(),
        );
        ui.label(
            RichText::new(cad.layers_or_objects.join(", "))
                .color(c.text_secondary())
                .size(t.typography.size_xs),
        );
    }

    if preview.text_content.is_some() {
        ui.add_space(sp.sm);
        render_text(ui, t, preview);
    }
}

// ── Media (arch-explorer-sorcerer / arch-explorer-source Style) ───────────────

fn render_media(ui: &mut Ui, t: &AexTheme, preview: &FilePreview, kind: &str, path: &str, state: &mut AppState) {
    let is_video = kind == "video";
    let is_playing = state.media_player.is_playing() && state.media_player.current_path.as_deref() == Some(path);

    if is_video {
        render_video_sorcerer(ui, t, preview, path, state, is_playing);
    } else {
        render_audio_sorcerer(ui, t, preview, path, state, is_playing);
    }
}

fn render_video_sorcerer(
    ui: &mut Ui,
    t: &AexTheme,
    preview: &FilePreview,
    path: &str,
    state: &mut AppState,
    is_playing: bool,
) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    let total_dur = parse_duration_seconds(preview.media_info.as_ref());
    if total_dur > 0.0 {
        state.media_player.total_duration = total_dur;
    } else if state.media_player.current_path.as_deref() != Some(path) {
        state.media_player.total_duration = 0.0;
    }
    let effective_total_dur = if total_dur > 0.0 {
        total_dur
    } else {
        state.media_player.total_duration
    };

    let avail_w = ui.available_width().max(160.0);
    let card_h = (avail_w * 0.5625).clamp(140.0, 900.0);
    let (card_rect, card_resp) = ui.allocate_exact_size(Vec2::new(avail_w, card_h), Sense::click());

    // 1. Dark container background & border (.pv-video-poster-card)
    let bg_color = Color32::from_rgb(0, 0, 0);
    let border_color = Color32::from_rgba_unmultiplied(255, 255, 255, 25);
    ui.painter().rect_filled(card_rect, Rounding::same(s.radius_md), bg_color);
    ui.painter().rect_stroke(card_rect, Rounding::same(s.radius_md), Stroke::new(1.0, border_color));

    // 2. Content rendering
    let mut frame_drawn = false;

    if is_playing {
        let color_img_opt = state.media_player.latest_frame.lock().ok().and_then(|lock| {
            lock.as_ref()
                .map(|f| egui::ColorImage::from_rgba_unmultiplied([f.width, f.height], &f.data))
        });

        if let Some(color_img) = color_img_opt {
            let [fw, fh] = color_img.size;
            let tex_id = egui::Id::new("live_video_tex_cache");
            let mut tex: Option<egui::TextureHandle> = ui.ctx().data_mut(|d| d.get_temp(tex_id));
            let tex_handle = match tex.as_mut() {
                Some(existing) => {
                    existing.set(color_img, egui::TextureOptions::LINEAR);
                    existing.clone()
                }
                None => {
                    let created = ui.ctx().load_texture("live_video_preview", color_img, egui::TextureOptions::LINEAR);
                    ui.ctx().data_mut(|d| d.insert_temp(tex_id, created.clone()));
                    created
                }
            };

            let scale = (card_rect.width() / fw as f32).min(card_rect.height() / fh as f32);
            let disp = Vec2::new((fw as f32 * scale).max(1.0), (fh as f32 * scale).max(1.0));
            let draw_rect = Rect::from_center_size(card_rect.center(), disp);

            ui.painter().image(
                tex_handle.id(),
                draw_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            frame_drawn = true;
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
    }

    if !frame_drawn {
        // Render poster thumbnail if available (single-slot cache keyed by path to prevent GPU VRAM bloat)
        if let Some((ref raw, w, h)) = preview.image_rgba {
            let poster_id = egui::Id::new("preview_vid_poster_handle");
            let cached: Option<(String, egui::TextureHandle)> = ui.ctx().data_mut(|d| d.get_temp(poster_id));
            let tex_handle = match cached {
                Some((cached_path, existing)) if cached_path == path => existing,
                _ => {
                    let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], raw);
                    let created = ui.ctx().load_texture("vid_poster", color_img, egui::TextureOptions::LINEAR);
                    ui.ctx().data_mut(|d| d.insert_temp(poster_id, (path.to_string(), created.clone())));
                    created
                }
            };

            let scale = (card_rect.width() / w as f32).min(card_rect.height() / h as f32);
            let disp = Vec2::new((w as f32 * scale).max(1.0), (h as f32 * scale).max(1.0));
            let draw_rect = Rect::from_center_size(card_rect.center(), disp);

            ui.painter().image(
                tex_handle.id(),
                draw_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            // Centered 🎬 placeholder
            ui.painter().text(
                card_rect.center(),
                Align2::CENTER_CENTER,
                "🎬",
                FontId::proportional(42.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 100),
            );
        }

        // Center Play Button (.pv-video-play-center)
        let center_pos = card_rect.center();
        let circle_r = 24.0;
        let circle_rect = Rect::from_center_size(center_pos, Vec2::splat(circle_r * 2.0));
        let is_circle_hovered = ui.rect_contains_pointer(circle_rect);

        let circle_fill = if is_circle_hovered {
            c.accent()
        } else {
            Color32::from_rgba_unmultiplied(130, 100, 255, 225)
        };

        ui.painter().circle_filled(center_pos, circle_r, circle_fill);
        ui.painter().circle_stroke(center_pos, circle_r, Stroke::new(2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 230)));
        ui.painter().text(
            center_pos + Vec2::new(2.0, 0.0),
            Align2::CENTER_CENTER,
            "▶",
            FontId::proportional(18.0),
            Color32::WHITE,
        );

        if card_resp.clicked() {
            if std::fs::File::open(path).is_err() && crate::backend::fs_ops::get_root_password_for_path(path).is_none() {
                let fname = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string());
                state.pending_root_auth = Some(crate::state::RootAuthRequest {
                    title: format!("Medyayı Oynat: {}", fname),
                    cmd: "sh".to_string(),
                    args: vec![],
                    reload: false,
                    auth_type: Some(format!("file_open:{}", path)),
                    step: 1,
                });
                state.pending_root_wrong = false;
            } else {
                state.media_player.play_at(path.to_string(), true, 0.0, effective_total_dur);
            }
        }
    }

    // 3. Top bar overlay (.pv-video-top-bar)
    let mpv_btn = egui::Button::new(
        RichText::new("▶ mpv")
            .color(Color32::WHITE)
            .size(10.5)
            .strong()
    )
    .fill(Color32::from_rgba_unmultiplied(15, 15, 20, 210))
    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 65)))
    .rounding(Rounding::same(5.0));

    let mpv_rect = Rect::from_min_size(card_rect.min + Vec2::new(8.0, 8.0), Vec2::new(56.0, 26.0));
    if ui.put(mpv_rect, mpv_btn).on_hover_text("Varsayılan Oynatıcıda Aç (mpv)").clicked() {
        let p = path.to_string();
        std::thread::spawn(move || {
            let real_p = if std::fs::File::open(&p).is_err() {
                crate::backend::fs_ops::make_file_readable_for_user(&p, None).unwrap_or(p.clone())
            } else {
                p.clone()
            };
            std::process::Command::new("mpv").arg(&real_p).spawn().ok();
        });
    }

    // Right button: ⛶ Tam Ekran (.pv-video-fs-corner-btn)
    let fs_btn = egui::Button::new(
        RichText::new("⛶ Tam Ekran")
            .color(Color32::WHITE)
            .size(10.5)
            .strong()
    )
    .fill(Color32::from_rgba_unmultiplied(15, 15, 20, 210))
    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 65)))
    .rounding(Rounding::same(5.0));

    let fs_w = 88.0;
    let fs_rect = Rect::from_min_size(pos2(card_rect.max.x - 8.0 - fs_w, card_rect.min.y + 8.0), Vec2::new(fs_w, 26.0));
    if ui.put(fs_rect, fs_btn).on_hover_text("Tam Ekran").clicked() {
        if !is_playing {
            if std::fs::File::open(path).is_err() && crate::backend::fs_ops::get_root_password_for_path(path).is_none() {
                let fname = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string());
                state.pending_root_auth = Some(crate::state::RootAuthRequest {
                    title: format!("Medyayı Oynat: {}", fname),
                    cmd: "sh".to_string(),
                    args: vec![],
                    reload: false,
                    auth_type: Some(format!("file_open:{}", path)),
                    step: 1,
                });
                state.pending_root_wrong = false;
            } else {
                state.media_player.play_at(path.to_string(), true, 0.0, effective_total_dur);
            }
        }
        state.is_video_fullscreen = true;
    }

    // If playing: ⏹ Durdur button
    if is_playing {
        let stop_btn = egui::Button::new(
            RichText::new("⏹ Durdur")
                .color(c.danger())
                .size(10.5)
                .strong()
        )
        .fill(Color32::from_rgba_unmultiplied(30, 15, 20, 220))
        .stroke(Stroke::new(1.0, c.danger()))
        .rounding(Rounding::same(5.0));

        let stop_w = 72.0;
        let stop_rect = Rect::from_min_size(pos2(fs_rect.min.x - 6.0 - stop_w, card_rect.min.y + 8.0), Vec2::new(stop_w, 26.0));
        if ui.put(stop_rect, stop_btn).clicked() {
            state.media_player.stop();
        }
    }

    // 4. Bottom-right badge overlay (.pv-video-badge-overlay / .video-overlay-badge)
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("VİDEO")
        .to_uppercase();

    let galley = ui.painter().layout_no_wrap(
        ext.clone(),
        FontId::new(9.5, FontFamily::Proportional),
        Color32::from_rgb(255, 209, 102),
    );
    let badge_w = galley.size().x + 12.0;
    let badge_h = 18.0;
    let badge_pos = pos2(
        card_rect.max.x - badge_w - 8.0,
        card_rect.max.y - badge_h - 8.0,
    );
    let badge_rect = Rect::from_min_size(badge_pos, Vec2::new(badge_w, badge_h));

    ui.painter().rect_filled(badge_rect, Rounding::same(4.0), Color32::from_rgba_unmultiplied(0, 0, 0, 195));
    ui.painter().rect_stroke(badge_rect, Rounding::same(4.0), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 50)));
    ui.painter().text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        &ext,
        FontId::new(9.5, FontFamily::Proportional),
        Color32::from_rgb(255, 209, 102),
    );

    // KESİN İMLEÇ DÜZELTMESİ: ui.put butonları yerleştirdikten sonra egui imleci kartın tepesine çeker!
    // Bu satır ile imleci kartın bittiği alt noktaya muntazamca ilerletiyoruz:
    ui.advance_cursor_after_rect(card_rect);
    ui.add_space(sp.xs);

    // ── Video Timeline Bar & Media Controls ──────────────────────────────────────
    let elapsed = state.media_player.elapsed_secs();
    let remaining = (effective_total_dur - elapsed).max(0.0);

    // 1. Timeline Scrubber Track (always shown for videos with duration)
    if effective_total_dur > 0.0 {
        let track_h = 8.0;
        let track_w = ui.available_width().max(60.0);
        let (track_rect, track_resp) = ui.allocate_exact_size(Vec2::new(track_w, track_h), Sense::click_and_drag());

        let progress = (elapsed / effective_total_dur).clamp(0.0, 1.0);
        let is_hovered = track_resp.hovered();
        let bg_bar_color = Color32::from_rgba_unmultiplied(255, 255, 255, if is_hovered { 50 } else { 30 });
        let fill_bar_color = if is_hovered { c.accent() } else { Color32::from_rgb(130, 100, 255) };

        // Background groove
        ui.painter().rect_filled(track_rect, Rounding::same(4.0), bg_bar_color);

        // Filled progress
        let filled_w = track_rect.width() * progress as f32;
        if filled_w > 0.0 {
            let filled_rect = Rect::from_min_size(track_rect.min, Vec2::new(filled_w, track_h));
            ui.painter().rect_filled(filled_rect, Rounding::same(4.0), fill_bar_color);
        }

        // Handle knob
        let knob_x = track_rect.min.x + filled_w;
        let knob_r = if is_hovered { 6.0 } else { 4.0 };
        ui.painter().circle_filled(pos2(knob_x, track_rect.center().y), knob_r, Color32::WHITE);
        ui.painter().circle_stroke(pos2(knob_x, track_rect.center().y), knob_r, Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 100)));

        // Click or Drag on timeline to seek
        if track_resp.clicked() || track_resp.dragged() {
            if let Some(pos) = track_resp.interact_pointer_pos() {
                let rel_x = (pos.x - track_rect.min.x) / track_rect.width();
                let target_sec = (rel_x as f64 * effective_total_dur).clamp(0.0, effective_total_dur);
                state.media_player.seek_to(target_sec);
            }
        }

        ui.add_space(sp.xs);

        // 2. Time Labels (Geçen Süre sol, Kalan Süre sağ)
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format_time_hms(elapsed))
                    .color(c.text_secondary())
                    .size(11.0)
                    .monospace()
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("-{}", format_time_hms(remaining)))
                        .color(c.text_hint())
                        .size(11.0)
                        .monospace()
                );
            });
        });
        ui.add_space(sp.xs);
    }

    // 3. Playback Controls Bar (.pv-video-controls)
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;

        // Önceki Video (⏮)
        let prev_btn = egui::Button::new(RichText::new("⏮").size(12.0))
            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 15))
            .rounding(Rounding::same(4.0));
        if ui.add(prev_btn).on_hover_text("Önceki Medya").clicked() {
            state.navigate_media_sibling(false);
        }

        // -5s Geri Git (⏪)
        let rew_btn = egui::Button::new(RichText::new("⏪ -5s").size(11.0))
            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 15))
            .rounding(Rounding::same(4.0));
        if ui.add(rew_btn).on_hover_text("5 saniye geri git (Sol Ok)").clicked() {
            state.media_player.seek_relative(-5.0);
        }

        // Oynat / Duraklat (▶ / ⏸)
        let is_running = state.media_player.is_playing && !state.media_player.is_paused;
        let play_icon = if is_running { "⏸" } else { "▶" };
        let play_color = if is_running { c.accent() } else { Color32::from_rgb(130, 100, 255) };
        let play_btn = egui::Button::new(RichText::new(play_icon).color(Color32::WHITE).size(13.0).strong())
            .fill(play_color)
            .rounding(Rounding::same(4.0));
        if ui.add_sized(Vec2::new(34.0, 24.0), play_btn).on_hover_text(if is_running { "Duraklat (Boşluk)" } else { "Oynat (Boşluk)" }).clicked() {
            if !state.media_player.is_playing && !state.media_player.is_paused {
                if std::fs::File::open(path).is_err() && crate::backend::fs_ops::get_root_password_for_path(path).is_none() {
                    let fname = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string());
                    state.pending_root_auth = Some(crate::state::RootAuthRequest {
                        title: format!("Medyayı Oynat: {}", fname),
                        cmd: "sh".to_string(),
                        args: vec![],
                        reload: false,
                        auth_type: Some(format!("file_open:{}", path)),
                        step: 1,
                    });
                    state.pending_root_wrong = false;
                } else {
                    state.media_player.play_at(path.to_string(), true, 0.0, effective_total_dur);
                }
            } else {
                state.media_player.toggle_pause();
            }
        }

        // +5s İleri Git (⏩)
        let ff_btn = egui::Button::new(RichText::new("+5s ⏩").size(11.0))
            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 15))
            .rounding(Rounding::same(4.0));
        if ui.add(ff_btn).on_hover_text("5 saniye ileri git (Sağ Ok)").clicked() {
            state.media_player.seek_relative(5.0);
        }

        // Sonraki Video (⏭)
        let next_btn = egui::Button::new(RichText::new("⏭").size(12.0))
            .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 15))
            .rounding(Rounding::same(4.0));
        if ui.add(next_btn).on_hover_text("Sonraki Medya").clicked() {
            state.navigate_media_sibling(true);
        }

        // Durdur (⏹)
        if state.media_player.is_playing || state.media_player.is_paused {
            let stop_bar_btn = egui::Button::new(RichText::new("⏹").color(c.danger()).size(12.0))
                .fill(Color32::from_rgba_unmultiplied(255, 40, 40, 20))
                .stroke(Stroke::new(1.0, c.danger()))
                .rounding(Rounding::same(4.0));
            if ui.add(stop_bar_btn).on_hover_text("Durdur").clicked() {
                state.media_player.stop();
            }
        }
    });
    ui.add_space(sp.sm);

    // 4. Playing status indicator
    if is_playing {
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let status_msg = if state.media_player.is_paused {
                "⏸ Video Duraklatıldı"
            } else {
                "● Video Oynatılıyor…"
            };
            let status_color = if state.media_player.is_paused {
                c.warning()
            } else {
                c.success()
            };
            ui.label(
                RichText::new(status_msg)
                    .color(status_color)
                    .size(t.typography.size_xs)
                    .strong()
            );
        });
        ui.add_space(sp.xs);
    }

    // 5. Media Summary Table (.pv-media-table)
    render_media_summary_table(ui, t, preview);
}

fn render_audio_sorcerer(
    ui: &mut Ui,
    t: &AexTheme,
    preview: &FilePreview,
    path: &str,
    state: &mut AppState,
    is_playing: bool,
) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    let total_dur = parse_duration_seconds(preview.media_info.as_ref());
    if total_dur > 0.0 {
        state.media_player.total_duration = total_dur;
    } else if state.media_player.current_path.as_deref() != Some(path) {
        state.media_player.total_duration = 0.0;
    }
    let effective_total_dur = if total_dur > 0.0 {
        total_dur
    } else {
        state.media_player.total_duration
    };

    let elapsed = state.media_player.elapsed_secs();
    let remaining = (effective_total_dur - elapsed).max(0.0);

    // Koyu / Siyah Kart (Kullanıcının istediği siyah alan içine tüm kontroller)
    let card_fill = Color32::from_rgba_unmultiplied(16, 16, 24, 235);
    egui::Frame {
        fill: card_fill,
        rounding: Rounding::same(s.radius_md),
        stroke: Stroke::new(1.0, c.border()),
        inner_margin: Margin::same(12.0),
        ..Default::default()
    }
    .show(ui, |ui| {
        ui.set_width(ui.available_width());

        // 1. Üst Kısım: Albüm Kapağı (Cover Art) veya Vinil + Başlık ve Format Rozeti
        ui.horizontal(|ui| {
            let cover_size = Vec2::splat(68.0);
            if let Some((ref raw, w, h)) = preview.image_rgba {
                let tex_id = egui::Id::new("preview_audio_cover_handle");
                let cached: Option<(String, egui::TextureHandle)> = ui.ctx().data_mut(|d| d.get_temp(tex_id));
                let cover_handle = match cached {
                    Some((cached_path, existing)) if cached_path == path => existing,
                    _ => {
                        let color_img = egui::ColorImage::from_rgba_unmultiplied(
                            [w as usize, h as usize],
                            raw,
                        );
                        let handle = ui.ctx().load_texture(
                            "audio_cover",
                            color_img,
                            egui::TextureOptions::LINEAR,
                        );
                        ui.ctx().data_mut(|d| d.insert_temp(tex_id, (path.to_string(), handle.clone())));
                        handle
                    }
                };

                let (cover_rect, _) = ui.allocate_exact_size(cover_size, Sense::hover());
                // Albüm kapağını yuvarlak köşeli çiz
                ui.painter().rect_filled(cover_rect, Rounding::same(6.0), Color32::BLACK);
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(cover_handle.id(), cover_rect, uv, Color32::WHITE);
                let border_col = if is_playing { c.accent() } else { Color32::from_rgba_unmultiplied(255, 255, 255, 40) };
                ui.painter().rect_stroke(cover_rect, Rounding::same(6.0), Stroke::new(1.0, border_col));
            } else {
                // Kapak görseli yoksa şık vinil / plak efekti
                let (icon_rect, _) = ui.allocate_exact_size(cover_size, Sense::hover());
                ui.painter().circle_filled(icon_rect.center(), cover_size.x * 0.48, Color32::from_rgba_unmultiplied(25, 25, 35, 255));
                ui.painter().circle_stroke(icon_rect.center(), cover_size.x * 0.48, Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 25)));
                ui.painter().circle_stroke(icon_rect.center(), cover_size.x * 0.32, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 15)));
                ui.painter().circle_stroke(icon_rect.center(), cover_size.x * 0.18, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)));
                ui.painter().text(
                    icon_rect.center(),
                    Align2::CENTER_CENTER,
                    "🎵",
                    FontId::proportional(24.0),
                    if is_playing { c.accent() } else { c.text_hint() },
                );
            }

            ui.add_space(sp.xs);

            // Başlık & Bilgi
            ui.vertical(|ui| {
                let filename = std::path::Path::new(path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(path);

                ui.add(
                    egui::Label::new(
                        RichText::new(filename)
                            .color(c.text_primary())
                            .size(t.typography.size_sm)
                            .strong()
                    ).wrap_mode(egui::TextWrapMode::Truncate)
                );

                ui.add_space(2.0);

                let ext = std::path::Path::new(path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("SES")
                    .to_uppercase();

                ui.horizontal(|ui| {
                    // Format rozeti
                    let badge_bg = Color32::from_rgba_unmultiplied(255, 209, 102, 35);
                    let badge_fg = Color32::from_rgb(255, 209, 102);
                    egui::Frame {
                        fill: badge_bg,
                        rounding: Rounding::same(4.0),
                        inner_margin: Margin::symmetric(6.0, 2.0),
                        stroke: Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 209, 102, 80)),
                        ..Default::default()
                    }.show(ui, |ui| {
                        ui.label(RichText::new(&ext).color(badge_fg).size(9.5).strong());
                    });

                    if let Some(ref info) = preview.media_info {
                        if let Some(br) = info.get("Bitrate").and_then(|v| v.as_str()) {
                            ui.label(RichText::new(br).color(c.text_hint()).size(10.0));
                        }
                    }
                });

                if preview.image_rgba.is_some() {
                    ui.label(RichText::new("📷 Albüm Kapağı").color(c.accent()).size(9.0));
                }
            });
        });

        ui.add_space(sp.sm);

        // 2. Timeline Scrubber (İlerleme Çubuğu ve Tıklayarak İlerleme)
        let track_h = 7.0;
        let track_w = ui.available_width().max(60.0);
        let (track_rect, track_resp) = ui.allocate_exact_size(Vec2::new(track_w, track_h), Sense::click_and_drag());

        let progress = if effective_total_dur > 0.0 {
            (elapsed / effective_total_dur).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let is_hovered = track_resp.hovered();
        let bg_bar_color = Color32::from_rgba_unmultiplied(255, 255, 255, if is_hovered { 50 } else { 25 });
        let fill_bar_color = if is_hovered { c.accent() } else { Color32::from_rgb(130, 100, 255) };

        // Arka plan oluğu
        ui.painter().rect_filled(track_rect, Rounding::same(3.5), bg_bar_color);

        // Dolu ilerleme
        let filled_w = track_rect.width() * progress as f32;
        if filled_w > 0.0 {
            let filled_rect = Rect::from_min_size(track_rect.min, Vec2::new(filled_w, track_h));
            ui.painter().rect_filled(filled_rect, Rounding::same(3.5), fill_bar_color);
        }

        // Tutma düğmesi (knob)
        let knob_x = track_rect.min.x + filled_w;
        let knob_r = if is_hovered { 5.5 } else { 3.5 };
        ui.painter().circle_filled(pos2(knob_x, track_rect.center().y), knob_r, Color32::WHITE);
        ui.painter().circle_stroke(pos2(knob_x, track_rect.center().y), knob_r, Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 100)));

        // Tıklayarak veya sürükleyerek saniyeye atlama
        if (track_resp.clicked() || track_resp.dragged()) && effective_total_dur > 0.0 {
            if let Some(pos) = track_resp.interact_pointer_pos() {
                let rel_x = (pos.x - track_rect.min.x) / track_rect.width();
                let target_sec = (rel_x as f64 * effective_total_dur).clamp(0.0, effective_total_dur);
                state.media_player.seek_to(target_sec);
            }
        }

        ui.add_space(2.0);

        // 3. Süre Göstergesi (Geçen Süre sol, Kalan Süre sağ)
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format_time_hms(elapsed))
                    .color(c.text_secondary())
                    .size(10.5)
                    .monospace()
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let rem_text = if effective_total_dur > 0.0 {
                    format!("-{}", format_time_hms(remaining))
                } else {
                    "--:--".to_string()
                };
                ui.label(
                    RichText::new(rem_text)
                        .color(c.text_hint())
                        .size(10.5)
                        .monospace()
                );
            });
        });

        ui.add_space(sp.xs);

        // 4. Medya Oynatma Kontrolleri (Önceki, -5s, Play/Pause, +5s, Sonraki, Stop)
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            // Önceki Parça (⏮)
            let prev_btn = egui::Button::new(RichText::new("⏮").size(12.0))
                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 15))
                .rounding(Rounding::same(4.0));
            if ui.add(prev_btn).on_hover_text("Önceki Medya").clicked() {
                state.navigate_media_sibling(false);
            }

            // -5s Geri Git (⏪)
            let rew_btn = egui::Button::new(RichText::new("⏪ -5s").size(11.0))
                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 15))
                .rounding(Rounding::same(4.0));
            if ui.add(rew_btn).on_hover_text("5 saniye geri git (Sol Ok)").clicked() {
                state.media_player.seek_relative(-5.0);
            }

            // Oynat / Duraklat (▶ / ⏸)
            let is_running = state.media_player.is_playing && !state.media_player.is_paused;
            let play_icon = if is_running { "⏸" } else { "▶" };
            let play_color = if is_running { c.accent() } else { Color32::from_rgb(130, 100, 255) };
            let play_btn = egui::Button::new(RichText::new(play_icon).color(Color32::WHITE).size(13.0).strong())
                .fill(play_color)
                .rounding(Rounding::same(4.0));
            if ui.add_sized(Vec2::new(36.0, 24.0), play_btn).on_hover_text(if is_running { "Duraklat (Boşluk)" } else { "Oynat (Boşluk)" }).clicked() {
                if !state.media_player.is_playing && !state.media_player.is_paused {
                    if std::fs::File::open(path).is_err() && crate::backend::fs_ops::get_root_password_for_path(path).is_none() {
                        let fname = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string());
                        state.pending_root_auth = Some(crate::state::RootAuthRequest {
                            title: format!("Sesi Oynat: {}", fname),
                            cmd: "sh".to_string(),
                            args: vec![],
                            reload: false,
                            auth_type: Some(format!("file_open:{}", path)),
                            step: 1,
                        });
                        state.pending_root_wrong = false;
                    } else {
                        state.media_player.play_at(path.to_string(), false, 0.0, effective_total_dur);
                    }
                } else {
                    state.media_player.toggle_pause();
                }
            }

            // +5s İleri Git (⏩)
            let ff_btn = egui::Button::new(RichText::new("+5s ⏩").size(11.0))
                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 15))
                .rounding(Rounding::same(4.0));
            if ui.add(ff_btn).on_hover_text("5 saniye ileri git (Sağ Ok)").clicked() {
                state.media_player.seek_relative(5.0);
            }

            // Sonraki Parça (⏭)
            let next_btn = egui::Button::new(RichText::new("⏭").size(12.0))
                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 15))
                .rounding(Rounding::same(4.0));
            if ui.add(next_btn).on_hover_text("Sonraki Medya").clicked() {
                state.navigate_media_sibling(true);
            }

            // Durdur (⏹)
            if state.media_player.is_playing || state.media_player.is_paused {
                let stop_bar_btn = egui::Button::new(RichText::new("⏹").color(c.danger()).size(12.0))
                    .fill(Color32::from_rgba_unmultiplied(255, 40, 40, 25))
                    .stroke(Stroke::new(1.0, c.danger()))
                    .rounding(Rounding::same(4.0));
                if ui.add(stop_bar_btn).on_hover_text("Durdur").clicked() {
                    state.media_player.stop();
                }
            }
        });

        // 5. Durum Göstergesi
        if is_playing {
            ui.add_space(sp.xs);
            let status_msg = if state.media_player.is_paused {
                "⏸ Ses Duraklatıldı"
            } else {
                "● Ses Çalınıyor…"
            };
            let status_color = if state.media_player.is_paused {
                c.warning()
            } else {
                c.success()
            };
            ui.label(
                RichText::new(status_msg)
                    .color(status_color)
                    .size(t.typography.size_xs)
                    .strong()
            );
        }
    });

    ui.add_space(sp.xs);

    render_media_summary_table(ui, t, preview);
}

fn render_media_summary_table(ui: &mut Ui, t: &AexTheme, preview: &FilePreview) {
    let c  = &t.colors;
    let sp = &t.spacing;

    if let Some(ref info) = preview.media_info {
        if let Some(obj) = info.as_object() {
            ui.add_space(sp.xs);
            ui.vertical(|ui| {
                let order = ["Duration", "Size", "Bitrate", "Format", "Video", "FPS", "Audio"];
                let mut any_rendered = false;
                for &k in &order {
                    if let Some(v) = obj.get(k) {
                        let owned = v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string());
                        meta_row(ui, t, k, &owned, false);
                        any_rendered = true;
                    }
                }
                if !any_rendered {
                    for (k, v) in obj.iter().take(8) {
                        meta_row(ui, t, k, v.to_string().trim_matches('"'), false);
                    }
                }
            });
        }
    } else {
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("ffprobe bulunamadı\n(sudo pacman -S ffmpeg)")
                    .color(c.text_hint())
                    .size(t.typography.size_xs)
            );
        });
    }
}

// ── Binary Hex Dump ───────────────────────────────────────────────────────────

fn render_binary(ui: &mut Ui, t: &AexTheme, preview: &FilePreview) {
    let c  = &t.colors;
    let sp = &t.spacing;

    if preview.is_truncated {
        ui.label(
            RichText::new("İlk 512 byte gösteriliyor")
                .color(c.text_hint())
                .size(9.0)
                .italics()
        );
        ui.add_space(sp.xs);
    }

    if let Some(ref hex) = preview.text_content {
        let box_fill = if t.effects.glass_panels {
            Color32::from_rgba_unmultiplied(
                c.bg_crust().r(), c.bg_crust().g(), c.bg_crust().b(),
                (t.effects.card_opacity * 160.0) as u8,
            )
        } else {
            c.bg_crust()
        };
        let avail_h = (ui.available_height() - sp.sm).max(280.0);
        egui::Frame {
            fill: box_fill,
            rounding: Rounding::same(t.shape.radius_sm),
            inner_margin: Margin::same(sp.sm),
            stroke: Stroke::new(1.0_f32, c.border()),
            ..Default::default()
        }
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .id_source("preview_binary_hex_scroll")
                .max_height(avail_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(hex)
                                .color(c.text_secondary())
                                .font(FontId::new(9.5, FontFamily::Monospace))
                        ).wrap_mode(egui::TextWrapMode::Truncate)
                    );
                });
        });
    }
}

// ── Generic ───────────────────────────────────────────────────────────────────

fn render_generic(ui: &mut Ui, t: &AexTheme, preview: &FilePreview) {
    let c  = &t.colors;
    let sp = &t.spacing;
    ui.vertical_centered(|ui| {
        ui.add_space(sp.xl);
        ui.label(RichText::new(icon(t, "file")).color(c.text_disabled()).size(40.0));
        ui.add_space(sp.sm);
        ui.label(RichText::new("Önizleme mevcut değil").color(c.text_hint()).size(t.typography.size_sm));
        ui.label(RichText::new(&preview.mime_type).color(c.text_hint()).size(t.typography.size_xs));
    });
}

// ── Archive Inspector & Single-File Extraction ───────────────────────────────

pub(crate) fn fit_archive_extract_button_label(
    ui: &Ui,
    stem: &str,
    font_id: &FontId,
    max_text_w: f32,
) -> (String, String, bool) {
    let full = format!("Klasöre Çıkart ({}/)", stem);
    let full_w = ui.fonts(|f| f.layout_no_wrap(full.clone(), font_id.clone(), Color32::WHITE).size().x);
    if full_w <= max_text_w {
        return (full.clone(), full, false);
    }
    let chars: Vec<char> = stem.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let head: String = chars[..mid].iter().collect();
        let cand = format!("Klasöre Çıkart ({}…/)", head);
        let w = ui.fonts(|f| f.layout_no_wrap(cand, font_id.clone(), Color32::WHITE).size().x);
        if w <= max_text_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo > 0 {
        let head: String = chars[..lo].iter().collect();
        (format!("Klasöre Çıkart ({}…/)", head), full, true)
    } else {
        ("Klasöre Çıkart".to_string(), full, true)
    }
}

pub(crate) struct ArchiveTreeRowMeta<'a> {
    pub entry: &'a crate::backend::preview::ArchivePreviewEntry,
    pub leaf: &'a str,
    pub depth: usize,
    /// Her derinlik seviyesi `d < depth` için o dikey dal çizgisinin aşağıda devam edip etmediği
    pub ancestor_continues: [bool; 5],
    pub has_next_sibling: bool,
}

pub(crate) fn build_archive_tree_rows<'a>(
    filtered: &[&'a crate::backend::preview::ArchivePreviewEntry],
) -> Vec<ArchiveTreeRowMeta<'a>> {
    let norm_paths: Vec<(&str, &str)> = filtered
        .iter()
        .map(|e| {
            let trimmed = e.inner_path.trim_end_matches('/');
            let parent = trimmed.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
            (trimmed, parent)
        })
        .collect();

    let mut out = Vec::with_capacity(filtered.len());
    for (idx, item) in filtered.iter().enumerate() {
        let (trimmed, parent) = norm_paths[idx];
        let leaf = trimmed.rsplit('/').next().unwrap_or(trimmed);
        let depth = if trimmed.is_empty() { 0 } else { trimmed.matches('/').count().min(5) };

        let has_next_sibling = ((idx + 1)..norm_paths.len()).any(|j| {
            let (other_trim, other_parent) = norm_paths[j];
            let other_depth = if other_trim.is_empty() { 0 } else { other_trim.matches('/').count().min(5) };
            if other_depth < depth {
                return false;
            }
            other_depth == depth && other_parent == parent
        });

        let mut ancestor_continues = [false; 5];
        if depth > 0 {
            let prefix_parts = trimmed.split('/').take(depth).collect::<Vec<_>>();
            // Yukarıdan aşağı her ata katmanı için sonraki kardeş kontrolü (dizin sınırı gözetilerek)
            for anc_d in 0..depth.saturating_sub(1) {
                let anc_parent = if anc_d == 0 {
                    String::new()
                } else {
                    prefix_parts[..anc_d].join("/")
                };
                let anc_target = prefix_parts[..=anc_d].join("/");
                let anc_target_prefix = format!("{}/", anc_target);
                let anc_parent_prefix = if anc_parent.is_empty() {
                    String::new()
                } else {
                    format!("{}/", anc_parent)
                };
                let mut found_later_sibling = false;
                for j in (idx + 1)..norm_paths.len() {
                    let (other_trim, _) = norm_paths[j];
                    let od = if other_trim.is_empty() { 0 } else { other_trim.matches('/').count().min(5) };
                    if od < anc_d {
                        break;
                    }
                    let same_subtree = other_trim == anc_target || other_trim.starts_with(&anc_target_prefix);
                    let under_same_parent = anc_parent.is_empty() || other_trim.starts_with(&anc_parent_prefix);
                    if !same_subtree && under_same_parent {
                        found_later_sibling = true;
                        break;
                    }
                }
                ancestor_continues[anc_d] = found_later_sibling;
            }
        }

        out.push(ArchiveTreeRowMeta {
            entry: item,
            leaf,
            depth,
            ancestor_continues,
            has_next_sibling,
        });
    }
    out
}

fn render_archive(
    ui: &mut Ui,
    t: &AexTheme,
    preview: &FilePreview,
    path: &str,
    state: &mut AppState,
    tx: &std::sync::mpsc::Sender<crate::app::BackendMsg>,
) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let entries = preview.archive_entries.as_deref().unwrap_or(&[]);
    let total_count = preview.line_count.unwrap_or(entries.len());

    let filter_id = Id::new(("archive_preview_filter", path));
    let mut filter_txt: String = ui.ctx().data_mut(|d| d.get_temp(filter_id).unwrap_or_default());

    let header_txt = format!("ARŞİV İÇERİĞİ ({} öğe)", total_count);
    let header_font = FontId::proportional(t.typography.size_xs);
    let header_w = ui.fonts(|f| f.layout_no_wrap(header_txt.clone(), header_font, Color32::WHITE).size().x);
    let btn_font = FontId::proportional(10.0);
    let avail_header_w = ui.available_width();
    let max_btn_text_w = (avail_header_w - header_w - 28.0).max(76.0);
    let stem = crate::app::ArchExplorer::archive_folder_stem(path);
    let (btn_lbl, btn_full_lbl, btn_trunc) =
        fit_archive_extract_button_label(ui, &stem, &btn_font, max_btn_text_w);

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(header_txt)
                .color(c.text_hint())
                .size(t.typography.size_xs)
                .strong(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut extract_all_btn = ui.add(
                egui::Button::new(RichText::new(btn_lbl).size(10.0).color(Color32::WHITE))
                    .fill(c.accent())
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(s.radius_sm)),
            );
            if btn_trunc {
                extract_all_btn = extract_all_btn.on_hover_text(btn_full_lbl);
            }
            if extract_all_btn.clicked() {
                let dest = std::path::Path::new(path)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| state.active_context_path());
                state.pending_extract = Some(crate::state::ExtractRequest {
                    archive_path: path.to_string(),
                    dest_dir: dest,
                    into_subfolder: true,
                });
            }
        });
    });

    ui.add_space(sp.xs);
    // Arama kutusu: aşırı siyah default zemin yerine tema yüzeyi + yumuşak kenarlık
    let search_fill = Color32::from_rgba_unmultiplied(
        c.bg_surface1().r(),
        c.bg_surface1().g(),
        c.bg_surface1().b(),
        215,
    );
    egui::Frame {
        fill: search_fill,
        rounding: Rounding::same(s.radius_sm),
        stroke: Stroke::new(1.0_f32, c.border()),
        inner_margin: Margin::symmetric(8.0, 4.0),
        ..Default::default()
    }
    .show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon(t, "search")).color(c.text_hint()).size(11.5));
            ui.add_space(4.0);
            let clear_reserve = if filter_txt.is_empty() { 0.0 } else { 22.0 };
            let edit_w = (ui.available_width() - clear_reserve).max(40.0);
            let te = ui.add_sized(
                [edit_w, 18.0],
                egui::TextEdit::singleline(&mut filter_txt)
                    .frame(false)
                    .text_color(c.text_primary())
                    .hint_text(RichText::new("Arşiv içinde dosya ara...").color(c.text_hint())),
            );
            if te.changed() {
                ui.ctx().data_mut(|d| d.insert_temp(filter_id, filter_txt.clone()));
            }
            if !filter_txt.is_empty() {
                if ui
                    .add(
                        egui::Button::new(RichText::new("✕").color(c.text_hint()).size(10.0))
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE),
                    )
                    .on_hover_text("Aramayı temizle")
                    .clicked()
                {
                    filter_txt.clear();
                    ui.ctx().data_mut(|d| d.insert_temp(filter_id, filter_txt.clone()));
                }
            }
        });
    });
    ui.add_space(sp.xs);

    let q = filter_txt.trim().to_lowercase();
    let filtered: Vec<&crate::backend::preview::ArchivePreviewEntry> = entries
        .iter()
        .filter(|e| q.is_empty() || e.inner_path.to_lowercase().contains(&q))
        .collect();

    if filtered.is_empty() {
        ui.label(RichText::new("Eşleşen arşiv öğesi bulunamadı.").color(c.text_hint()).size(t.typography.size_xs));
        return;
    }

    let tree_rows = build_archive_tree_rows(&filtered);
    let max_h = (ui.available_height() - 24.0).clamp(160.0, 380.0);
    // Arşiv içerik listesinin arka planını hafifçe karartarak ikon/ağaç çizgisi okunurluğunu artır
    let list_backdrop = Color32::from_rgba_unmultiplied(
        c.bg_crust().r(),
        c.bg_crust().g(),
        c.bg_crust().b(),
        168,
    );
    egui::Frame {
        fill: list_backdrop,
        rounding: Rounding::same(s.radius_md),
        stroke: Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(c.border().r(), c.border().g(), c.border().b(), 180)),
        inner_margin: Margin::symmetric(6.0, 6.0),
        ..Default::default()
    }
    .show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt(("archive_entries_scroll", path))
            .max_height(max_h)
            .show(ui, |ui| {
                let dest_dir = std::path::Path::new(path)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| state.active_context_path());

                // Satırlar arası dikey boşluğu sıfırla ki ağaç çizgileri kesintisiz uzansın
                ui.spacing_mut().item_spacing.y = 0.0;

                let tree_line_col = Color32::from_rgba_unmultiplied(c.text_hint().r(), c.text_hint().g(), c.text_hint().b(), 155);
                let chevron_col = Color32::from_rgba_unmultiplied(c.text_secondary().r(), c.text_secondary().g(), c.text_secondary().b(), 210);
                let step_w = 14.0_f32;
                let row_h = 22.0_f32;

                for (r_idx, row) in tree_rows.iter().enumerate() {
                    let item = row.entry;
                    let leaf = row.leaf;
                    let depth = row.depth;
                    let ext = std::path::Path::new(leaf)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_string();
                    let dummy = crate::backend::fs_ops::FileEntry {
                        name: leaf.to_string(),
                        path: item.inner_path.clone(),
                        is_dir: item.is_dir,
                        extension: ext,
                        ..Default::default()
                    };
                    let ico = crate::ui::file_icon(t, &dummy);
                    let ico_col = crate::ui::icon_color_for_entry(t, &dummy);

                    let row_w = ui.available_width().max(140.0);
                    let (row_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::hover());
                    if r_idx % 2 == 1 {
                        ui.painter().rect_filled(
                            row_rect,
                            Rounding::ZERO,
                            Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 42),
                        );
                    }

                    let base_x = row_rect.min.x + 6.0;
                    let mid_y = row_rect.center().y;
                    let icon_center = Pos2::new(base_x + depth as f32 * step_w + 7.0, mid_y);

                    // Ağaç dikey rehberleri: her üst klasörün ikonu hizasından (col_x = base_x + d*step_w + 7.0) kesintisiz iner
                    // ve child satırında yatay dal + açık '>' oku ile ikona bağlanır.
                    if depth > 0 {
                        for anc in 0..(depth - 1) {
                            if row.ancestor_continues[anc] {
                                let vx = base_x + anc as f32 * step_w + 7.0;
                                ui.painter().vline(vx, row_rect.min.y..=row_rect.max.y, Stroke::new(1.0_f32, tree_line_col));
                            }
                        }
                        let branch_x = base_x + (depth - 1) as f32 * step_w + 7.0;
                        let chevron_tip_x = (icon_center.x - 10.0).max(branch_x + 5.0);
                        let v_end = if row.has_next_sibling { row_rect.max.y } else { mid_y };
                        ui.painter().vline(branch_x, row_rect.min.y..=v_end, Stroke::new(1.0_f32, tree_line_col));
                        ui.painter().hline(branch_x..=chevron_tip_x, mid_y, Stroke::new(1.0_f32, tree_line_col));
                        // Kapalı kırmızı üçgen yerine ince açık '>' oku
                        let cw = 3.5_f32;
                        let ch = 2.8_f32;
                        let ch_stroke = Stroke::new(1.25_f32, chevron_col);
                        ui.painter().line_segment(
                            [Pos2::new(chevron_tip_x - cw, mid_y - ch), Pos2::new(chevron_tip_x, mid_y)],
                            ch_stroke,
                        );
                        ui.painter().line_segment(
                            [Pos2::new(chevron_tip_x - cw, mid_y + ch), Pos2::new(chevron_tip_x, mid_y)],
                            ch_stroke,
                        );
                    }

                    // İkon (metinle yapışmaması için mesh_bounds ile merkezlenmiş + net nefes payı)
                    let (ico_galley, ico_pos, _) = ui.fonts(|f| {
                        crate::ui::file_grid::compute_centered_icon_galley(
                            f,
                            icon_center,
                            ico,
                            FontId::new(12.5, FontFamily::Proportional),
                            ico_col,
                        )
                    });
                    ui.painter().galley(ico_pos, ico_galley, ico_col);
                    let cur_x = icon_center.x + 15.0; // ikon sağından net nefes payı

                    // Sağdaki sabit sütunlar: "Çıkart" butonu + boyut
                    let extract_btn_w = if item.is_dir { 0.0 } else { 48.0 };
                    let size_col_w = if item.is_dir { 0.0 } else { 52.0 };
                    let right_reserved = extract_btn_w + size_col_w + if item.is_dir { 4.0 } else { 14.0 };
                    let name_w = (row_rect.max.x - right_reserved - cur_x).max(40.0);

                    let name_rect = Rect::from_min_size(Pos2::new(cur_x, row_rect.min.y), Vec2::new(name_w, row_h));
                    ui.allocate_ui_at_rect(name_rect, |ui| {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(leaf).color(c.text_primary()).size(11.0))
                                    .wrap_mode(egui::TextWrapMode::Truncate),
                            )
                            .on_hover_text(&item.inner_path);
                        });
                    });

                    if !item.is_dir {
                        let sz_rect = Rect::from_min_size(
                            Pos2::new(row_rect.max.x - extract_btn_w - size_col_w - 8.0, row_rect.min.y),
                            Vec2::new(size_col_w, row_h),
                        );
                        ui.painter().text(
                            Pos2::new(sz_rect.max.x, mid_y),
                            Align2::RIGHT_CENTER,
                            human_size(item.size),
                            FontId::proportional(10.0),
                            c.text_hint(),
                        );

                        let btn_rect = Rect::from_min_size(
                            Pos2::new(row_rect.max.x - extract_btn_w - 2.0, row_rect.min.y + 2.0),
                            Vec2::new(extract_btn_w, row_h - 4.0),
                        );
                        ui.allocate_ui_at_rect(btn_rect, |ui| {
                            if ui
                                .add_sized(
                                    Vec2::new(extract_btn_w, row_h - 4.0),
                                    egui::Button::new(RichText::new("Çıkart").size(9.5).color(c.accent()))
                                        .fill(c.bg_surface0())
                                        .stroke(Stroke::new(1.0_f32, c.accent_dim()))
                                        .rounding(Rounding::same(s.radius_sm)),
                                )
                                .on_hover_text(format!("Sadece '{}' dosyasını buraya çıkar", item.inner_path))
                                .clicked()
                            {
                                let arch_p = path.to_string();
                                let inner_p = item.inner_path.clone();
                                let out_d = dest_dir.clone();
                                let tx_bg = tx.clone();
                                std::thread::spawn(move || {
                                    match crate::backend::preview::extract_single_archive_entry(&arch_p, &inner_p, &out_d) {
                                        Ok(saved) => {
                                            let fname = saved.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                            let _ = tx_bg.send(crate::app::BackendMsg::ArchiveDone {
                                                success: true,
                                                message: format!("Dosya çıkarıldı: {}", fname),
                                            });
                                        }
                                        Err(e) => {
                                            let _ = tx_bg.send(crate::app::BackendMsg::ArchiveDone {
                                                success: false,
                                                message: e,
                                            });
                                        }
                                    }
                                });
                            }
                        });
                    }
                }
            });
    });

    if preview.is_truncated {
        ui.add_space(sp.xs);
        ui.label(
            RichText::new(format!("İlk {} / {} arşiv öğesi listelendi", entries.len(), total_count))
                .color(c.text_hint())
                .size(10.0)
                .italics(),
        );
    }
}

// ── Empty states ──────────────────────────────────────────────────────────────

/// Bulunulan dizine ait disk kullanım kartını (seçim olsa da olmasa da) önizleme panelinde gösterir.
pub fn render_current_disk_info_box(ui: &mut Ui, t: &AexTheme, state: &AppState) -> bool {
    let c  = &t.colors;
    let sp = &t.spacing;

    let current_path = &state.nav.current_path;
    let disk = state.sidebar.drives.iter()
        .filter(|d| !d.mount_point.is_empty() && current_path.starts_with(&d.mount_point))
        .max_by_key(|d| d.mount_point.len());

    let Some(d) = disk else {
        return false;
    };

    ui.add_space(sp.xs);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("MEVCUT DİSK")
                .color(c.text_hint())
                .size(9.5)
                .strong()
        );
    });
    ui.add_space(sp.xs);

    let is_ntfs = d.fs_type.to_lowercase().contains("ntfs");
    let disk_icon = if is_ntfs { icon(t, "ntfs") } else { icon(t, "drive") };
    let disk_icon_color = if is_ntfs { Color32::from_rgb(0, 140, 255) } else { c.accent() };

    let disk_fill = if t.effects.glass_panels {
        Color32::from_rgba_unmultiplied(
            c.bg_surface0().r(),
            c.bg_surface0().g(),
            c.bg_surface0().b(),
            (t.effects.card_opacity * 80.0) as u8,
        )
    } else {
        c.bg_surface0()
    };

    egui::Frame {
        fill: disk_fill,
        rounding: Rounding::same(t.shape.radius_sm),
        inner_margin: Margin::same(sp.sm),
        stroke: Stroke::new(1.0_f32, c.border()),
        ..Default::default()
    }
    .show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(disk_icon).color(disk_icon_color).size(16.0));
            ui.vertical(|ui| {
                ui.label(RichText::new(&d.name).color(c.text_primary()).size(11.0).strong());
                ui.label(
                    RichText::new(format!("{} · {}", d.device, d.fs_type))
                        .color(c.text_hint())
                        .font(FontId::new(9.0, FontFamily::Monospace))
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(human_size(d.total))
                        .color(c.text_secondary())
                        .font(FontId::new(9.5, FontFamily::Monospace))
                );
            });
        });

        ui.add_space(sp.xs);

        let pct = if d.total > 0 {
            (d.used as f32 / d.total as f32) * 100.0
        } else {
            0.0
        };
        let bar_color = if pct >= 90.0 {
            c.danger()
        } else if pct >= 70.0 {
            c.warning()
        } else {
            c.accent()
        };

        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(20.0), 4.0), Sense::hover());
        ui.painter().rect_filled(bar_rect, Rounding::same(2.0), c.bg_crust());
        if pct > 0.0 {
            let fill_w = (bar_rect.width() * (pct / 100.0)).min(bar_rect.width());
            let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, 4.0));
            ui.painter().rect_filled(fill_rect, Rounding::same(2.0), bar_color);
        }

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{:.0}%", pct))
                    .color(bar_color)
                    .size(9.0)
                    .strong()
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{} boş", human_size(d.available)))
                        .color(c.text_hint())
                        .size(9.0)
                );
            });
        });
    });

    true
}

fn empty_preview(ui: &mut Ui, t: &AexTheme, state: &AppState) {
    let c  = &t.colors;
    let sp = &t.spacing;

    if render_current_disk_info_box(ui, t, state) {
        ui.add_space(sp.lg);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("Bir dosyaya tıkla")
                    .color(c.text_hint())
                    .size(10.5)
                    .italics()
            );
        });
    } else {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.label(RichText::new("◫").color(c.text_disabled()).size(32.0));
            ui.add_space(sp.sm);
            ui.label(RichText::new("Önizleme için bir dosya seçin").color(c.text_hint()).size(t.typography.size_sm));
        });
    }
}

fn multi_preview(ui: &mut Ui, t: &AexTheme, paths: &[String]) {
    let c  = &t.colors;
    let sp = &t.spacing;
    ui.vertical_centered(|ui| {
        ui.add_space(40.0);
        ui.label(RichText::new(icon(t, "file")).color(c.accent()).size(32.0));
        ui.add_space(sp.sm);
        ui.label(
            RichText::new(format!("{} dosya seçildi", paths.len()))
                .color(c.text_secondary())
                .size(t.typography.size_base)
        );
        let total: u64 = paths.iter()
            .filter_map(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .sum();
        if total > 0 {
            ui.label(
                RichText::new(format!("Toplam: {}", human_size(total)))
                    .color(c.text_hint())
                    .size(t.typography.size_sm)
            );
        }
    });
}

pub fn parse_duration_seconds(media_info: Option<&serde_json::Value>) -> f64 {
    if let Some(info) = media_info {
        if let Some(v) = info.get("duration_secs") {
            if let Some(f) = v.as_f64() {
                return f;
            }
        }
        if let Some(d_str) = info.get("Duration").and_then(|v| v.as_str()) {
            let parts: Vec<&str> = d_str.split(':').collect();
            if parts.len() == 2 {
                let m = parts[0].parse::<f64>().unwrap_or(0.0);
                let s = parts[1].parse::<f64>().unwrap_or(0.0);
                return m * 60.0 + s;
            } else if parts.len() == 3 {
                let h = parts[0].parse::<f64>().unwrap_or(0.0);
                let m = parts[1].parse::<f64>().unwrap_or(0.0);
                let s = parts[2].parse::<f64>().unwrap_or(0.0);
                return h * 3600.0 + m * 60.0 + s;
            }
        }
    }
    0.0
}

pub fn format_time_hms(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, sec)
    } else {
        format!("{:02}:{:02}", m, sec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kind_icon_str() {
        assert_eq!(kind_icon_str("dir", true), "📁");
        assert_eq!(kind_icon_str("dir", false), "📁");
        assert_eq!(kind_icon_str("image", false), "🖼");
        assert_eq!(kind_icon_str("video", false), "🎬");
        assert_eq!(kind_icon_str("audio", false), "🎵");
        assert_eq!(kind_icon_str("text", false), "📝");
        assert_eq!(kind_icon_str("archive", false), "🗜");
        assert_eq!(kind_icon_str("binary", false), "⬡");
        assert_eq!(kind_icon_str("unknown", false), "📄");
    }

    #[test]
    fn test_video_layout_geometry() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut state = AppState::new();
                let theme = AexTheme::default();
                let dummy_preview = FilePreview {
                    kind: "video".into(),
                    mime_type: "video/mp4".into(),
                    size: 15_000_000,
                    image_b64: None,
                    image_rgba: None,
                    text_content: None,
                    media_info: Some(serde_json::json!({
                        "Duration": "00:32",
                        "Size": "15.3 MB",
                        "Bitrate": "3951 kbps",
                        "Format": "QuickTime / MOV",
                        "Video": "h264 1920x1080",
                        "FPS": "60.00 fps",
                        "Audio": "aac 2ch 48000Hz"
                    })),
                    line_count: None,
                    is_truncated: false,
                    language: None,
                    dir_entries: None,
                    cad_data: None,
                    ..Default::default()
                };
                let before_y = ui.cursor().top();
                render_video_sorcerer(ui, &theme, &dummy_preview, "/test/video.mp4", &mut state, false);
                let after_y = ui.cursor().top();
                assert!(after_y - before_y >= 250.0, "Cursor must advance below video card and summary table: before={}, after={}, diff={}", before_y, after_y, after_y - before_y);
            });
        });
    }

    #[test]
    fn test_video_preview_duration_update_and_sync() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut state = AppState::new();
                let theme = AexTheme::default();

                // 1. First video has 7 seconds duration
                let preview_7s = FilePreview {
                    kind: "video".into(),
                    mime_type: "video/mp4".into(),
                    size: 5_000_000,
                    image_b64: None,
                    image_rgba: None,
                    text_content: None,
                    media_info: Some(serde_json::json!({
                        "Duration": "00:07",
                    })),
                    line_count: None,
                    is_truncated: false,
                    language: None,
                    dir_entries: None,
                    cad_data: None,
                    ..Default::default()
                };
                render_video_sorcerer(ui, &theme, &preview_7s, "/test/video_7s.mp4", &mut state, false);
                assert_eq!(state.media_player.total_duration, 7.0, "First video total duration must be 7.0");

                // 2. Second video has 36 seconds duration (user switching to new video)
                let preview_36s = FilePreview {
                    kind: "video".into(),
                    mime_type: "video/mp4".into(),
                    size: 25_000_000,
                    image_b64: None,
                    image_rgba: None,
                    text_content: None,
                    media_info: Some(serde_json::json!({
                        "Duration": "00:36",
                    })),
                    line_count: None,
                    is_truncated: false,
                    language: None,
                    dir_entries: None,
                    cad_data: None,
                    ..Default::default()
                };
                render_video_sorcerer(ui, &theme, &preview_36s, "/test/video_36s.mp4", &mut state, false);
                assert_eq!(
                    state.media_player.total_duration, 36.0,
                    "New video duration must update to 36.0 and not stay stuck at 7.0!"
                );

                // 3. Stop should reset to 0.0
                state.media_player.stop();
                assert_eq!(state.media_player.total_duration, 0.0);
            });
        });
    }

    #[test]
    fn test_audio_preview_duration_update_and_sync() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut state = AppState::new();
                let theme = AexTheme::default();

                // 1. First audio has 3:00 (180s)
                let preview_song1 = FilePreview {
                    kind: "audio".into(),
                    mime_type: "audio/mp3".into(),
                    size: 4_000_000,
                    image_b64: None,
                    image_rgba: None,
                    text_content: None,
                    media_info: Some(serde_json::json!({
                        "Duration": "03:00",
                    })),
                    line_count: None,
                    is_truncated: false,
                    language: None,
                    dir_entries: None,
                    cad_data: None,
                    ..Default::default()
                };
                render_audio_sorcerer(ui, &theme, &preview_song1, "/test/song1.mp3", &mut state, false);
                assert_eq!(state.media_player.total_duration, 180.0);

                // 2. Second audio has 0:45 (45s)
                let preview_song2 = FilePreview {
                    kind: "audio".into(),
                    mime_type: "audio/mp3".into(),
                    size: 1_000_000,
                    image_b64: None,
                    image_rgba: None,
                    text_content: None,
                    media_info: Some(serde_json::json!({
                        "Duration": "00:45",
                    })),
                    line_count: None,
                    is_truncated: false,
                    language: None,
                    dir_entries: None,
                    cad_data: None,
                    ..Default::default()
                };
                render_audio_sorcerer(ui, &theme, &preview_song2, "/test/song2.mp3", &mut state, false);
                assert_eq!(state.media_player.total_duration, 45.0, "New audio duration must update to 45.0!");

                // 3. Stop resets
                state.media_player.stop();
                assert_eq!(state.media_player.total_duration, 0.0);
            });
        });
    }

    #[test]
    fn test_format_time_hms() {
        assert_eq!(format_time_hms(0.0), "00:00");
        assert_eq!(format_time_hms(14.2), "00:14");
        assert_eq!(format_time_hms(65.0), "01:05");
        assert_eq!(format_time_hms(3665.0), "1:01:05");
    }

    #[test]
    fn test_parse_duration_seconds() {
        let val1 = serde_json::json!({ "Duration": "01:25" });
        assert_eq!(parse_duration_seconds(Some(&val1)), 85.0);

        let val2 = serde_json::json!({ "Duration": "01:02:03" });
        assert_eq!(parse_duration_seconds(Some(&val2)), 3723.0);

        let val3 = serde_json::json!({ "duration_secs": 42.5 });
        assert_eq!(parse_duration_seconds(Some(&val3)), 42.5);
    }

    #[test]
    fn test_decode_gif() {
        use image::AnimationDecoder;
        let file = std::fs::File::open("/home/aiuser/test.gif");
        assert!(file.is_ok(), "test.gif should exist");
        let reader = std::io::BufReader::new(file.unwrap());
        let dec = image::codecs::gif::GifDecoder::new(reader);
        assert!(dec.is_ok(), "GifDecoder should initialize");
        let frames = dec.unwrap().into_frames().collect_frames();
        assert!(frames.is_ok(), "collect_frames should succeed: {:?}", frames.err());
        assert_eq!(frames.unwrap().len(), 2);

        let one_by_one = "/home/aiuser/1x1.gif";
        if std::path::Path::new(one_by_one).exists() {
            let f = std::fs::File::open(one_by_one).unwrap();
            let reader = std::io::BufReader::new(f);
            let dec = image::codecs::gif::GifDecoder::new(reader);
            println!("1x1.gif dec ok? {}", dec.is_ok());
            if let Ok(d) = dec {
                let frames = d.into_frames().collect_frames();
                println!("1x1.gif frames: {:?}", frames.as_ref().map(|f| f.len()).map_err(|e| e.to_string()));
            }
        }
    }
}

