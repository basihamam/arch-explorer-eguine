// src/ui/sidebar.rs
use egui::*;
use crate::theme::types::AexTheme;
use crate::state::AppState;
use crate::backend::fs_ops::Bookmark;
use std::sync::mpsc::Sender;
use crate::app::BackendMsg;
use super::{icon, human_size};

pub fn render(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    tx: &std::sync::mpsc::Sender<crate::app::BackendMsg>,
    rt: &tokio::runtime::Runtime,
) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    // Sidebar arka planı + harici tema görseli
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(
        rect,
        Rounding::ZERO,
        if t.effects.glass_panels {
            Color32::from_rgba_unmultiplied(
                c.bg_mantle().r(), c.bg_mantle().g(), c.bg_mantle().b(),
                (t.effects.sidebar_opacity * 255.0) as u8,
            )
        } else {
            c.bg_mantle()
        },
    );
    crate::ui::theme_assets::render_sidebar_artwork(ui, t, rect, state.perf_settings.animate_grid_gifs);

    // Tema kancası: harici SCSS/Lua `sidebar-backdrop` / `sidebar_backdrop_opacity` ile metin okunabilirliği katmanı
    if t.effects.sidebar_backdrop_opacity > 0.005 {
        let bcol = crate::theme::types::hex_to_color32(&t.effects.sidebar_backdrop_color);
        let alpha = (t.effects.sidebar_backdrop_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        ui.painter().rect_filled(
            rect,
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(bcol.r(), bcol.g(), bcol.b(), alpha),
        );
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.add_space(sp.sm);

            // ── Bookmarks ─────────────────────────────────────────────────
            if t.sidebar.show_bookmarks && !state.sidebar.bookmarks.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(t.spacing.md);
                    ui.label(
                        RichText::new("BOOKMARKS")
                            .color(c.text_hint())
                            .size(t.typography.size_xs)
                            .strong()
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("+").color(c.text_hint()).size(13.0)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).on_hover_text("Mevcut klasörü yer imlerine ekle").clicked() {
                            let cur_path = state.active_context_path();
                            let name = std::path::Path::new(&cur_path)
                                .file_name().map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| cur_path.clone());
                            let _ = crate::backend::fs_ops::add_bookmark_full(crate::backend::fs_ops::Bookmark {
                                path: cur_path.clone(),
                                name,
                                icon: "folder".to_string(),
                                pinned: false,
                                order: 99,
                                color: String::new(),
                            });
                            state.sidebar.bookmarks = crate::backend::fs_ops::get_bookmarks();
                            state.notify.success("Yer imlerine eklendi".into());
                        }
                    });
                });
                ui.add_space(sp.xs);

                let bms = state.sidebar.bookmarks.clone();
                for bm in &bms {
                    bookmark_item(ui, t, state, bm, tx);
                }

                ui.add_space(sp.md);
            }

            // ── Devices ───────────────────────────────────────────────────
            if t.sidebar.show_drives {
                let all_devices = crate::backend::mounts::filter_and_sort_block_devices(
                    &state.sidebar.block_devices,
                    state.perf_settings.show_system_disks,
                    state.perf_settings.show_all_disks,
                );
                ui.horizontal(|ui| {
                    ui.add_space(t.spacing.md);
                    ui.label(
                        RichText::new("DEVICES")
                            .color(c.text_hint())
                            .size(t.typography.size_xs)
                            .strong()
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let is_dev_open = state.panels.active == crate::state::ActivePanel::DevicesView;
                        let icon_color = if is_dev_open { c.accent() } else { c.text_hint() };
                        if ui.add(egui::Button::new(RichText::new("◉").color(icon_color).size(12.0)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).clicked() {
                            state.open_devices_page();
                        }
                    });
                });
                ui.add_space(sp.xs);

                // Devices View shortcut entry ("Bu Bilgisayar")
                let is_dev_active = state.panels.active == crate::state::ActivePanel::DevicesView;
                let resp = sidebar_row(ui, t, is_dev_active);
                let rect = resp.rect;
                ui.painter().text(
                    rect.min + Vec2::new(sp.md + 2.0, rect.height() / 2.0),
                    Align2::LEFT_CENTER,
                    "◉",
                    FontId::new(t.icons.size_sm, FontFamily::Monospace),
                    if is_dev_active { c.accent() } else { c.text_secondary() },
                );
                ui.painter().text(
                    rect.min + Vec2::new(sp.md + 22.0, rect.height() / 2.0),
                    Align2::LEFT_CENTER,
                    "Devices",
                    FontId::new(t.typography.size_sm, FontFamily::Proportional),
                    if is_dev_active { c.text_primary() } else { c.text_secondary() },
                );
                if resp.clicked() {
                    state.open_devices_page();
                }

                ui.add_space(2.0);

                let visible_devices: Vec<_> = if state.sidebar.devices_expanded || all_devices.len() <= 5 {
                    all_devices.clone()
                } else {
                    all_devices.iter().take(5).cloned().collect()
                };

                // ADB Android Cihazları
                let adb_devs = state.sidebar.adb_devices.clone();
                for adb_dev in &adb_devs {
                    adb_sidebar_item(ui, t, state, adb_dev);
                }

                for dev in &visible_devices {
                    device_sidebar_item(ui, t, state, dev, tx);
                }

                if all_devices.len() > 5 {
                    let text = if state.sidebar.devices_expanded {
                        "▲ Daha az".to_string()
                    } else {
                        format!("▼ +{} daha", all_devices.len() - 5)
                    };
                    let expand_btn = ui.add_sized(
                        Vec2::new(ui.available_width() - t.spacing.sm * 2.0, 20.0),
                        egui::Button::new(RichText::new(text).color(c.text_hint()).size(10.0))
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE),
                    );
                    if expand_btn.clicked() {
                        state.sidebar.devices_expanded = !state.sidebar.devices_expanded;
                    }
                }

                ui.add_space(sp.md);
            }

            // ── Quick Actions ─────────────────────────────────────────────
            section_header(ui, t, "QUICK");
            ui.add_space(sp.xs);

            quick_item(ui, t, state, icon(t, "drive"), "Devices", None, |s| {
                s.open_devices_page();
            });
            quick_item(ui, t, state, icon(t, "disk"), "Depolama & Temizlik", None, |s| {
                s.open_storage_page(None);
            });
            let home_dir = dirs::home_dir().map(|h| h.to_string_lossy().to_string());
            quick_item(ui, t, state, icon(t, "home"), "Home", home_dir.clone(), move |s| {
                if let Some(h) = home_dir {
                    s.navigate(h);
                }
            });
            let trash_dir = crate::backend::fs_ops::resolve_trash_dir().to_string_lossy().to_string();
            quick_item(ui, t, state, icon(t, "trash"), "Trash", Some(trash_dir.clone()), move |s| {
                s.navigate(trash_dir);
            });
            quick_item(ui, t, state, icon(t, "terminal"), "Terminal", None, |s| {
                let cur = s.active_context_path();
                s.toggle_terminal(Some(cur));
            });

            // ── Etiketler & Yıldızlılar (SCSS/Lua `show-tags` veya kayıtlı etiket varsa) ─
            if t.sidebar.show_tags || crate::backend::file_tags::has_any_tags() {
                ui.add_space(sp.md);
                section_header(ui, t, "TAGS");
                ui.add_space(sp.xs);
                tag_filter_row(ui, t, state, "starred", "★", c.warning(), "Yıldızlılar");
                for &tag in &crate::backend::file_tags::TAG_NAMES {
                    let has_tag = t.sidebar.show_tags || !crate::backend::file_tags::paths_matching_tag(tag).is_empty();
                    if has_tag {
                        tag_filter_row(
                            ui,
                            t,
                            state,
                            tag,
                            "●",
                            c.tag_color_by_name(tag),
                            crate::backend::file_tags::tag_label_tr(tag),
                        );
                    }
                }
            }

            // Sidebar sağ border
            let rect = ui.min_rect();
            ui.painter().vline(
                rect.right(),
                rect.top()..=rect.bottom(),
                Stroke::new(1.0_f32, c.border()),
            );
        });
}

// ── Section header ─────────────────────────────────────────────────────────

/// Harici SCSS/Lua teması `text-shadow: true` açarsa resimli arkaplanda okunabilirlik gölgesi çizer.
fn draw_sidebar_text(
    ui: &Ui,
    t: &AexTheme,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    if t.effects.text_shadow_enabled {
        let shadow_col = crate::theme::types::hex_to_color32(&t.effects.text_shadow_color);
        ui.painter().text(
            pos + Vec2::new(1.0, 1.0),
            align,
            text,
            font.clone(),
            shadow_col,
        );
    }
    ui.painter().text(pos, align, text, font, color);
}

fn tag_filter_row(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    tag_key: &str,
    glyph: &str,
    glyph_col: Color32,
    label: &str,
) {
    let c = &t.colors;
    let sp = &t.spacing;
    let is_active = state.active_tag_filter.as_deref() == Some(tag_key);
    let resp = sidebar_row(ui, t, is_active);
    let rect = resp.rect;

    ui.painter().text(
        rect.min + Vec2::new(sp.md + 2.0, rect.height() / 2.0),
        Align2::LEFT_CENTER,
        glyph,
        FontId::new(t.icons.size_sm, FontFamily::Proportional),
        glyph_col,
    );
    draw_sidebar_text(
        ui,
        t,
        rect.min + Vec2::new(sp.md + 22.0, rect.height() / 2.0),
        Align2::LEFT_CENTER,
        label,
        FontId::new(t.typography.size_sm, FontFamily::Proportional),
        if is_active { c.text_primary() } else { c.text_secondary() },
    );
    if resp.clicked() {
        state.open_tag_filter(tag_key);
    }
}

fn section_header(ui: &mut Ui, t: &AexTheme, label: &str) {
    let c = &t.colors;
    ui.horizontal(|ui| {
        ui.add_space(t.spacing.md);
        if t.effects.text_shadow_enabled {
            let galley = ui.painter().layout_no_wrap(
                label.to_string(),
                FontId::new(t.typography.size_xs, FontFamily::Proportional),
                c.text_hint(),
            );
            let _ = galley;
        }
        ui.label(
            RichText::new(label)
                .color(c.text_hint())
                .size(t.typography.size_xs)
                .strong()
        );
    });
}

// ── Bookmark item ──────────────────────────────────────────────────────────

pub fn find_matching_unmounted_device(
    devices: &[crate::backend::mounts::BlockDevice],
    bm_path: &str,
    bm_name: &str,
) -> Option<crate::backend::mounts::BlockDevice> {
    if bm_path.starts_with("adb://")
        || bm_path.starts_with("trash:")
        || crate::state::is_virtual_location(bm_path)
    {
        return None;
    }
    if std::path::Path::new(bm_path).exists() {
        return None;
    }
    let clean_bm = bm_path.trim_end_matches('/');
    let bm_name_l = bm_name.trim().to_lowercase();

    // /run/media/<user>/<LABEL>/... veya /mnt/<LABEL>/... veya /media/<LABEL>/...
    let mut candidate_tokens: Vec<String> = Vec::new();
    let comps: Vec<&str> = clean_bm.split('/').filter(|s| !s.is_empty()).collect();
    if comps.len() >= 4 && comps[0] == "run" && comps[1] == "media" {
        candidate_tokens.push(comps[3].to_lowercase());
    } else if comps.len() >= 2 && (comps[0] == "mnt" || comps[0] == "media") {
        candidate_tokens.push(comps[1].to_lowercase());
    }
    if let Some(last) = std::path::Path::new(clean_bm).file_name().and_then(|n| n.to_str()) {
        candidate_tokens.push(last.to_lowercase());
    }

    devices.iter().find(|d| {
        if d.is_mounted {
            return false;
        }
        if clean_bm == d.device {
            return true;
        }
        let lbl = d.label.trim().to_lowercase();
        let plbl = d.part_label.trim().to_lowercase();
        let friendly = d.friendly_name().trim().to_lowercase();
        let kname = d.device.rsplit('/').next().unwrap_or("").to_lowercase();

        for tok in &candidate_tokens {
            if !lbl.is_empty() && *tok == lbl { return true; }
            if !plbl.is_empty() && *tok == plbl { return true; }
            if !friendly.is_empty() && *tok == friendly { return true; }
            if !kname.is_empty() && *tok == kname { return true; }
        }
        if !bm_name_l.is_empty() {
            if !lbl.is_empty() && (bm_name_l == lbl || bm_name_l.contains(&lbl)) {
                return true;
            }
            if !plbl.is_empty() && bm_name_l == plbl {
                return true;
            }
        }
        false
    }).cloned()
}

fn bookmark_item(ui: &mut Ui, t: &AexTheme, state: &mut AppState, bm: &Bookmark, tx: &Sender<BackendMsg>) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    let bm_path  = bm.path.clone();
    let bm_name  = bm.name.clone();
    let bm_color = bm.color.clone();
    let bm_icon  = bm.icon.clone();

    let resp = ui.add_sized(
        Vec2::new(ui.available_width(), 28.0),
        egui::Button::new("") // invisible button for full-width click
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
    );

    let is_active = state.nav.current_path == bm.path;
    let item_rect = resp.rect;
    let pointer_over = ui.ctx().pointer_interact_pos()
        .or_else(|| ui.ctx().pointer_hover_pos())
        .map(|p| item_rect.contains(p))
        .unwrap_or(false);
    let is_self_dragged = state.drag.sources.iter().any(|s| {
        s == &bm.path || std::path::Path::new(&bm.path).starts_with(std::path::Path::new(s))
    });
    let is_drag_over = state.drag.dragging && pointer_over && !is_self_dragged;

    // Smooth hover animation
    let bm_hov_id = Id::new(format!("bm_hov_{}", bm.path));
    let bm_hov_factor = ui.ctx().animate_bool(bm_hov_id, resp.hovered() && !is_active && !is_drag_over);

    let bg = if is_active {
        Color32::from_rgba_unmultiplied(
            c.bg_surface2().r(), c.bg_surface2().g(), c.bg_surface2().b(),
            (t.effects.card_opacity * 255.0) as u8,
        )
    } else if is_drag_over {
        Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 45)
    } else if bm_hov_factor > 0.001 {
        let alpha = (255.0 * bm_hov_factor) as u8;
        Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), alpha)
    } else {
        Color32::TRANSPARENT
    };

    ui.painter().rect_filled(item_rect, Rounding::same(s.radius_sm), bg);

    if is_active {
        // Sol indicator çizgi + subtle border
        ui.painter().rect_filled(
            Rect::from_min_size(
                item_rect.min,
                Vec2::new(2.0, item_rect.height()),
            ),
            Rounding::same(1.0),
            c.accent(),
        );
        ui.painter().rect_stroke(
            item_rect,
            Rounding::same(s.radius_sm),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 120)),
        );
    }

    // Drag-over border
    if is_drag_over {
        state.drag.target_dir = Some(bm.path.clone());
        ui.painter().rect_stroke(item_rect, Rounding::same(s.radius_sm), Stroke::new(1.5_f32, c.accent()));
    }

    // Icon
    let icon_str = sidebar_icon(t, &bm_icon);
    let icon_color = if bm_color.is_empty() {
        if is_active || is_drag_over { c.accent() } else { c.text_secondary() }
    } else {
        crate::theme::types::hex_to_color32(&bm_color)
    };

    ui.painter().text(
        item_rect.min + Vec2::new(sp.md + 2.0, item_rect.height() / 2.0),
        Align2::LEFT_CENTER,
        icon_str,
        FontId::new(t.icons.size_sm, FontFamily::Monospace),
        icon_color,
    );

    // Label
    let text_color = if is_active || is_drag_over { c.text_primary() } else { c.text_secondary() };
    draw_sidebar_text(
        ui,
        t,
        item_rect.min + Vec2::new(sp.md + 22.0, item_rect.height() / 2.0),
        Align2::LEFT_CENTER,
        &bm_name,
        FontId::new(t.typography.size_sm, FontFamily::Proportional),
        text_color,
    );

    if resp.clicked() {
        state.panels.close_modal_or_canvas();
        if bm_name.to_lowercase() == "terminal" || bm_icon == "terminal" {
            let cur = state.active_context_path();
            state.open_terminal(Some(cur));
        } else if let Some(dev) = find_matching_unmounted_device(&state.sidebar.block_devices, &bm_path, &bm_name) {
            trigger_direct_mount_and_open(state, &dev, tx);
        } else {
            state.navigate(bm_path.clone());
        }
    }

    // Drag & Drop — dosya bu bookmark'a bırakıldı mı?
    if is_drag_over && ui.input(|i| i.pointer.any_released()) {
        let dest = bm.path.clone();
        let sources = state.drag.sources.clone();
        let copy = state.drag.copy_mode;
        state.drag.cancel();
        state.start_transfer_drag(sources, dest, copy);
    }

    // Context menu
    resp.context_menu(|ui| {
        if ui.button("Yeni Sekmede Aç / Open in New Tab").clicked() {
            state.panels.close_modal_or_canvas();
            state.open_in_new_tab(bm_path.clone());
            ui.close_menu();
        }
        if ui.button("Aç / Open").clicked() {
            state.panels.close_modal_or_canvas();
            if let Some(dev) = find_matching_unmounted_device(&state.sidebar.block_devices, &bm_path, &bm_name) {
                trigger_direct_mount_and_open(state, &dev, tx);
            } else {
                state.navigate(bm_path.clone());
            }
            ui.close_menu();
        }
        ui.separator();
        if ui.button(format!("{} Yer İmlerinden Kaldır / Remove Bookmark", icon(t, "trash"))).clicked() {
            crate::backend::fs_ops::remove_bookmark(bm_path).ok();
            state.sidebar.bookmarks = crate::backend::fs_ops::get_bookmarks();
            state.notify.info("Yer imi kaldırıldı".into());
            ui.close_menu();
        }
    });
}

// ── Device item (mounted or unmounted) matching screenshot ───────────────────

fn device_sidebar_item(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    dev: &crate::backend::mounts::BlockDevice,
    tx: &std::sync::mpsc::Sender<crate::app::BackendMsg>,
) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    let is_active = dev.is_mounted
        && dev.mount_point.as_ref().map(|mp| state.nav.current_path.starts_with(mp)).unwrap_or(false);

    // Eşleşen DriveInfo bul (doluluk oranı için)
    let drive_info = dev.mount_point.as_ref().and_then(|mp| {
        state.sidebar.drives.iter().find(|d| &d.mount_point == mp || &d.device == &dev.device)
    });

    let w = ui.available_width() - t.spacing.sm * 2.0;
    let has_usage = drive_info.is_some() && dev.is_mounted;
    let h = if has_usage { 38.0_f32 } else { 34.0_f32 };

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());

    if ui.is_rect_visible(rect) {
        let bg = if is_active {
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 36)
        } else if resp.hovered() {
            Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 210)
        } else if !t.assets.sidebar_image.trim().is_empty() {
            Color32::from_rgba_unmultiplied(c.bg_crust().r(), c.bg_crust().g(), c.bg_crust().b(), 145)
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), bg);

        if is_active {
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(2.0, rect.height())),
                Rounding::same(1.0),
                c.accent(),
            );
        }

        // Disk icon
        let is_ntfs = dev.is_windows || dev.fs_type.to_lowercase().contains("ntfs");
        let dev_icon = if is_ntfs {
            icon(t, "ntfs")
        } else if dev.mount_point.as_deref() == Some("/") {
            icon(t, "server")
        } else if dev.is_mounted {
            icon(t, "drive")
        } else {
            "○"
        };

        let icon_color = if is_active {
            c.accent()
        } else if dev.is_mounted {
            c.text_secondary()
        } else {
            c.text_disabled()
        };

        ui.painter().text(
            rect.min + Vec2::new(sp.md + 2.0, if has_usage { 15.0 } else { rect.height() / 2.0 }),
            Align2::LEFT_CENTER,
            dev_icon,
            FontId::new(if dev.is_windows { 13.0 } else { t.icons.size_sm }, FontFamily::Monospace),
            icon_color,
        );

        // Label (name) — uzun adları yapay 21 karakterde kesme, tam genişliğe göre kırp
        let friendly = dev.friendly_name();
        let display_name = if friendly.chars().count() > 28 {
            format!("{}…", friendly.chars().take(27).collect::<String>())
        } else {
            friendly.clone()
        };

        let name_color = if is_active || dev.is_mounted || resp.hovered() {
            c.text_primary()
        } else if !dev.is_hidden_utility() {
            c.text_primary().linear_multiply(0.92)
        } else {
            c.text_secondary()
        };

        let label_clip = Rect::from_min_max(
            Pos2::new(rect.min.x + sp.md + 20.0, rect.min.y),
            Pos2::new(rect.right() - sp.sm - 10.0, rect.max.y),
        );
        let lp = ui.painter().with_clip_rect(label_clip.intersect(ui.clip_rect()));
        lp.text(
            rect.min + Vec2::new(sp.md + 22.0, 9.0),
            Align2::LEFT_CENTER,
            &display_name,
            FontId::new(t.typography.size_sm, FontFamily::Proportional),
            name_color,
        );

        // Subtitle (size · fstype · status)
        let fs_str = if dev.fs_type.is_empty() { "?" } else { &dev.fs_type };
        let pretty_sz = dev.pretty_size();
        let sub_text = if dev.is_mounted {
            format!("{} · {}", pretty_sz, fs_str)
        } else if dev.is_hidden_utility() {
            format!("{} · {} · sistem", pretty_sz, fs_str)
        } else {
            format!("{} · {} · bağla", pretty_sz, fs_str)
        };

        lp.text(
            rect.min + Vec2::new(sp.md + 22.0, 22.0),
            Align2::LEFT_CENTER,
            &sub_text,
            FontId::new(9.0, FontFamily::Proportional),
            c.text_secondary(),
        );

        // Usage bar (eğer mounted ise ve drive_info varsa)
        if let Some(d) = drive_info {
            let bar_y = rect.min.y + 32.0;
            let bar_w = (rect.width() - (sp.md + 48.0)).max(30.0);
            let bar_rect = Rect::from_min_size(
                Pos2::new(rect.min.x + sp.md + 22.0, bar_y),
                Vec2::new(bar_w, 2.5),
            );
            let used_frac = if d.total > 0 { (d.used as f32 / d.total as f32).clamp(0.0, 1.0) } else { 0.0 };
            let bar_color = if used_frac > 0.90 {
                c.danger()
            } else if used_frac > 0.75 {
                c.warning()
            } else {
                c.accent()
            };

            ui.painter().rect_filled(bar_rect, Rounding::same(1.5), c.bg_surface1());
            if used_frac > 0.0 {
                let fill_w = bar_rect.width() * used_frac;
                ui.painter().rect_filled(
                    Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height())),
                    Rounding::same(1.5),
                    bar_color,
                );
            }
        }

        // Eject / Çıkar butonu (/, /home, /boot harici tüm bağlı disk & USB bölümleri için!)
        if dev.is_user_unmountable() {
            let eject_btn_rect = Rect::from_center_size(
                Pos2::new(rect.right() - sp.md - 6.0, rect.min.y + 16.0),
                Vec2::splat(20.0),
            );
            let eject_resp = ui.interact(
                eject_btn_rect,
                ui.id().with(format!("dev_eject_{}", dev.device)),
                Sense::click(),
            ).on_hover_text("Sürücüyü Çıkar / Unmount");

            let eject_color = if eject_resp.hovered() {
                ui.painter().rect_filled(eject_btn_rect, Rounding::same(4.0), c.warning().linear_multiply(0.25));
                c.warning()
            } else if resp.hovered() {
                c.text_secondary()
            } else {
                Color32::from_rgba_unmultiplied(c.text_hint().r(), c.text_hint().g(), c.text_hint().b(), 150)
            };

            ui.painter().text(
                eject_btn_rect.center(),
                Align2::CENTER_CENTER,
                "⏏",
                FontId::new(12.0, FontFamily::Proportional),
                eject_color,
            );

            if eject_resp.clicked() {
                spawn_unmount_device(dev.device.clone(), tx);
            }
        }
    }

    let tip = {
        let sm = dev.short_model();
        let fs_str = if dev.fs_type.is_empty() { "?" } else { dev.fs_type.as_str() };
        match (sm.is_empty(), &dev.mount_point) {
            (false, Some(mp)) => format!("{}\n{} ({}) · {} · {}", dev.friendly_name(), sm, dev.device, dev.pretty_size(), mp),
            (false, None) => format!("{}\n{} ({}) · {} · {}", dev.friendly_name(), sm, dev.device, dev.pretty_size(), fs_str),
            (true, Some(mp)) => format!("{}\n{} · {} · {}", dev.friendly_name(), dev.device, dev.pretty_size(), mp),
            (true, None) => format!("{}\n{} · {} · {}", dev.friendly_name(), dev.device, dev.pretty_size(), fs_str),
        }
    };
    let resp = resp.on_hover_text(tip);

    if resp.clicked() {
        if dev.is_mounted {
            if let Some(ref mp) = dev.mount_point {
                state.panels.close_modal_or_canvas();
                state.navigate(mp.clone());
            }
        } else {
            trigger_direct_mount_and_open(state, dev, tx);
        }
    }

    resp.context_menu(|ui| {
        render_disk_context_menu(ui, t, state, dev, tx);
    });

    // Drop files onto mounted block device
    let pointer_over_dev = ui.ctx().pointer_interact_pos()
        .or_else(|| ui.ctx().pointer_hover_pos())
        .map(|p| rect.contains(p))
        .unwrap_or(false);

    if dev.is_mounted && state.drag.dragging && pointer_over_dev {
        if let Some(ref mp) = dev.mount_point {
            state.drag.target_dir = Some(mp.clone());
        }
        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm),
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 40));
        ui.painter().rect_stroke(rect, Rounding::same(s.radius_sm), Stroke::new(1.5, c.accent()));
        if ui.input(|i| i.pointer.any_released()) {
            if let Some(ref mp) = dev.mount_point {
                let dest = mp.clone();
                let sources = state.drag.sources.clone();
                let copy = state.drag.copy_mode;
                state.drag.cancel();
                state.start_transfer_drag(sources, dest, copy);
            }
        }
    }
}

// ── ADB Device item ──────────────────────────────────────────────────────────

fn adb_sidebar_item(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    adb_dev: &crate::backend::adb::AdbDevice,
) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    let target_path = crate::backend::adb::make_adb_path(&adb_dev.serial, "/sdcard");
    let is_active = state.nav.current_path.starts_with(&format!("adb://{}", adb_dev.serial));

    let w = ui.available_width() - t.spacing.sm * 2.0;
    let has_usage = adb_dev.is_authorized && adb_dev.total_storage > 0;
    let h = if has_usage { 38.0_f32 } else { 34.0_f32 };

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());

    if ui.is_rect_visible(rect) {
        let bg = if is_active {
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 36)
        } else if resp.hovered() {
            Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 210)
        } else if !t.assets.sidebar_image.trim().is_empty() {
            Color32::from_rgba_unmultiplied(c.bg_crust().r(), c.bg_crust().g(), c.bg_crust().b(), 145)
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), bg);

        if is_active {
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(2.0, rect.height())),
                Rounding::same(1.0),
                c.accent(),
            );
        }

        // Android / Telefon ikonu
        let dev_icon = icon(t, "phone");
        let icon_color = if is_active {
            c.accent()
        } else if adb_dev.is_authorized {
            Color32::from_rgb(164, 198, 57) // Android green
        } else {
            c.warning()
        };

        ui.painter().text(
            rect.min + Vec2::new(sp.md + 2.0, if has_usage { 15.0 } else { rect.height() / 2.0 }),
            Align2::LEFT_CENTER,
            dev_icon,
            FontId::new(t.icons.size_sm + 1.0, FontFamily::Monospace),
            icon_color,
        );

        // Display Name
        let display_name = adb_dev.display_name();
        let name_color = if is_active {
            c.text_primary()
        } else if adb_dev.is_authorized {
            c.text_secondary()
        } else {
            c.text_hint()
        };

        ui.painter().text(
            rect.min + Vec2::new(sp.md + 22.0, 9.0),
            Align2::LEFT_CENTER,
            &display_name,
            FontId::new(t.typography.size_sm, FontFamily::Proportional),
            name_color,
        );

        // Subtitle (Depolama veya Yetki durumu)
        let sub_text = if adb_dev.is_authorized {
            if adb_dev.total_storage > 0 {
                let free_bytes = adb_dev.total_storage.saturating_sub(adb_dev.used_storage);
                format!("{} free · ADB", human_size(free_bytes))
            } else {
                "Connected · ADB".to_string()
            }
        } else {
            format!("{} (check phone)", adb_dev.state)
        };

        ui.painter().text(
            rect.min + Vec2::new(sp.md + 22.0, 22.0),
            Align2::LEFT_CENTER,
            &sub_text,
            FontId::new(9.0, FontFamily::Proportional),
            if adb_dev.is_authorized { c.text_disabled() } else { c.warning() },
        );

        // Usage bar (eğer yetkili ve alan bilgisi varsa)
        if has_usage {
            let bar_y = rect.min.y + 32.0;
            let bar_w = (rect.width() - (sp.md + 24.0)).max(30.0);
            let bar_rect = Rect::from_min_size(
                Pos2::new(rect.min.x + sp.md + 22.0, bar_y),
                Vec2::new(bar_w, 2.5),
            );
            let used_frac = (adb_dev.used_storage as f32 / adb_dev.total_storage as f32).clamp(0.0, 1.0);
            let bar_color = if used_frac > 0.90 {
                c.danger()
            } else if used_frac > 0.75 {
                c.warning()
            } else {
                Color32::from_rgb(164, 198, 57)
            };

            ui.painter().rect_filled(bar_rect, Rounding::same(1.5), c.bg_surface1());
            if used_frac > 0.0 {
                let fill_w = bar_rect.width() * used_frac;
                ui.painter().rect_filled(
                    Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height())),
                    Rounding::same(1.5),
                    bar_color,
                );
            }
        }
    }

    if resp.clicked() {
        if adb_dev.is_authorized {
            state.panels.close_modal_or_canvas();
            state.navigate(target_path.clone());
        } else {
            state.notify.warning("Lütfen telefondan USB Hata Ayıklama iznini onaylayın!".to_string());
        }
    }

    let adb_new_tab_path = format!("adb://{}/sdcard", adb_dev.serial);
    resp.context_menu(|ui| {
        if ui.button("Yeni Sekmede Aç / Open in New Tab").clicked() {
            if adb_dev.is_authorized {
                state.panels.close_modal_or_canvas();
                state.open_in_new_tab(adb_new_tab_path.clone());
            } else {
                state.notify.warning("Lütfen telefondan USB Hata Ayıklama iznini onaylayın!".to_string());
            }
            ui.close_menu();
        }
        if ui.button("Open").clicked() {
            if adb_dev.is_authorized {
                state.panels.close_modal_or_canvas();
                state.navigate(adb_new_tab_path.clone());
            } else {
                state.notify.warning("Lütfen telefondan USB Hata Ayıklama iznini onaylayın!".to_string());
            }
            ui.close_menu();
        }
    });

    // Drop files onto phone in sidebar (adb push!)
    let pointer_over_adb = ui.ctx().pointer_interact_pos()
        .or_else(|| ui.ctx().pointer_hover_pos())
        .map(|p| rect.contains(p))
        .unwrap_or(false);

    if adb_dev.is_authorized && state.drag.dragging && pointer_over_adb {
        state.drag.target_dir = Some(target_path.clone());
        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm),
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 40));
        ui.painter().rect_stroke(rect, Rounding::same(s.radius_sm), Stroke::new(1.5, c.accent()));
        if ui.input(|i| i.pointer.any_released()) {
            let dest = target_path.clone();
            let sources = state.drag.sources.clone();
            let copy = state.drag.copy_mode;
            state.drag.cancel();
            state.start_transfer_drag(sources, dest, copy);
        }
    }
}

// ── Quick item ─────────────────────────────────────────────────────────────

fn quick_item(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    icon_str: &str,
    label: &str,
    drop_target: Option<String>,
    on_click: impl FnOnce(&mut AppState),
) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    let resp = sidebar_row(ui, t, false);
    let rect = resp.rect;

    let is_dragging = state.drag.dragging;
    let pointer_over_quick = ui.ctx().pointer_interact_pos()
        .or_else(|| ui.ctx().pointer_hover_pos())
        .map(|p| rect.contains(p))
        .unwrap_or(false);
    let is_self_dragged = if let Some(ref target) = drop_target {
        state.drag.sources.iter().any(|s| {
            s == target || std::path::Path::new(target.as_str()).starts_with(std::path::Path::new(s))
        })
    } else {
        false
    };
    let is_drag_over = is_dragging && drop_target.is_some() && pointer_over_quick && !is_self_dragged;

    if is_drag_over {
        if let Some(ref target) = drop_target {
            state.drag.target_dir = Some(target.clone());
        }
        ui.painter().rect_filled(
            rect,
            Rounding::same(s.radius_sm),
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 45),
        );
        ui.painter().rect_stroke(rect, Rounding::same(s.radius_sm), Stroke::new(1.5, c.accent()));
    }

    ui.painter().text(
        rect.min + Vec2::new(sp.md + 2.0, rect.height() / 2.0),
        Align2::LEFT_CENTER,
        icon_str,
        FontId::new(t.icons.size_sm, FontFamily::Monospace),
        if is_drag_over { c.accent() } else { c.text_secondary() },
    );
    draw_sidebar_text(
        ui,
        t,
        rect.min + Vec2::new(sp.md + 22.0, rect.height() / 2.0),
        Align2::LEFT_CENTER,
        label,
        FontId::new(t.typography.size_sm, FontFamily::Proportional),
        if is_drag_over { c.text_primary() } else { c.text_secondary() },
    );

    if resp.clicked() { on_click(state); }

    if let Some(ref target_path) = drop_target {
        let tp = target_path.clone();
        resp.context_menu(|ui| {
            if ui.button("Yeni Sekmede Aç / Open in New Tab").clicked() {
                state.panels.close_modal_or_canvas();
                state.open_in_new_tab(tp.clone());
                ui.close_menu();
            }
            if ui.button("Open").clicked() {
                state.panels.close_modal_or_canvas();
                state.navigate(tp.clone());
                ui.close_menu();
            }
        });
    }

    // Drop files onto quick item (e.g. Home, Trash)
    if is_drag_over && ui.input(|i| i.pointer.any_released()) {
        if let Some(dest) = drop_target {
            let is_trash = dest == "trash:" || dest == "trash:///"
                || dest == crate::backend::fs_ops::resolve_trash_dir().to_string_lossy().as_ref()
                || dest.contains("/.local/share/Trash");
            if is_trash {
                let paths = state.drag.sources.clone();
                state.drag.cancel();
                for p in paths {
                    crate::backend::fs_ops::delete_item(p, false).ok();
                }
                state.refresh();
            } else {
                let sources = state.drag.sources.clone();
                let copy = state.drag.copy_mode;
                state.drag.cancel();
                state.start_transfer_drag(sources, dest, copy);
            }
        }
    }
}

// ── Shared row widget ──────────────────────────────────────────────────────

fn sidebar_row(ui: &mut Ui, t: &AexTheme, is_active: bool) -> Response {
    let c = &t.colors;
    let s = &t.shape;
    let w = ui.available_width() - t.spacing.sm * 2.0;
    let h = t.layout.item_height;

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hov_t = super::anim_hover(ui, resp.id.with("sb_row_hov"), resp.hovered());

    if ui.is_rect_visible(rect) {
        let bg = if is_active {
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), (36.0 + hov_t * 18.0) as u8)
        } else if hov_t > 0.01 {
            Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), (135.0 + hov_t * 85.0) as u8)
        } else if !t.assets.sidebar_image.trim().is_empty() {
            Color32::from_rgba_unmultiplied(c.bg_crust().r(), c.bg_crust().g(), c.bg_crust().b(), 145)
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), bg);

        if is_active {
            let bar_h = rect.height() * (0.65 + 0.35 * (1.0 - hov_t * 0.1));
            let bar_top = rect.center().y - bar_h / 2.0;
            ui.painter().rect_filled(
                Rect::from_min_size(Pos2::new(rect.min.x, bar_top), Vec2::new(2.5, bar_h)),
                Rounding::same(1.0),
                c.accent(),
            );
        }
    }

    resp
}

// ── Icon mapper ───────────────────────────────────────────────────────────

fn sidebar_icon<'a>(t: &AexTheme, key: &str) -> &'static str {
    match key {
        "home"      => icon(t, "home"),
        "downloads" => icon(t, "downloads"),
        "documents" => icon(t, "documents"),
        "pictures"  => icon(t, "pictures"),
        "music"     => icon(t, "music"),
        "videos"    => icon(t, "videos"),
        "desktop"   => icon(t, "desktop"),
        "hdd"       => icon(t, "drive"),
        "server"    => icon(t, "server"),
        "star"      => icon(t, "star"),
        _           => icon(t, "folder"),
    }
}

pub fn spawn_unmount_device(target: String, tx: &Sender<BackendMsg>) {
    let tx_thread = tx.clone();
    std::thread::spawn(move || {
        let r = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(crate::backend::mounts::unmount_device(target.clone()));
        match r {
            Ok(m) => {
                tx_thread
                    .send(crate::app::BackendMsg::UnmountDone {
                        success: true,
                        message: m,
                        target,
                    })
                    .ok();
            }
            Err(e) => {
                tx_thread
                    .send(crate::app::BackendMsg::UnmountDone {
                        success: false,
                        message: e,
                        target,
                    })
                    .ok();
            }
        }
    });
}

pub fn trigger_direct_mount_and_open(
    state: &mut AppState,
    dev: &crate::backend::mounts::BlockDevice,
    tx: &Sender<BackendMsg>,
) {
    state.pending_auto_open_mount = Some(dev.device.clone());
    state.notify.info(format!("Disk bağlanıyor: {}…", dev.friendly_name()));
    spawn_mount_device_ex(dev.device.clone(), dev.label.clone(), true, tx);
}

pub fn spawn_mount_device(device: String, label: String, tx: &Sender<BackendMsg>) {
    spawn_mount_device_ex(device, label, false, tx);
}

pub fn spawn_mount_device_ex(device: String, label: String, auto_open: bool, tx: &Sender<BackendMsg>) {
    let tx_thread = tx.clone();
    std::thread::spawn(move || {
        let lbl_opt = if label.is_empty() { None } else { Some(label.clone()) };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut r = rt.block_on(crate::backend::mounts::mount_device(device.clone(), lbl_opt.clone()));

        if let Ok(ref mr) = r {
            if !mr.success && mr.message.starts_with("PASSWORD_REQUIRED") {
                if let Some(cached_pw) = crate::backend::fs_ops::get_root_password() {
                    if let Ok(mr2) = rt.block_on(crate::backend::mounts::mount_ntfs_with_password(
                        device.clone(),
                        cached_pw,
                        lbl_opt,
                        None,
                    )) {
                        if mr2.success || mr2.message != "WRONG_PASSWORD" {
                            r = Ok(mr2);
                        } else {
                            crate::backend::fs_ops::clear_root_password();
                        }
                    }
                }
            }
        }

        match r {
            Ok(mr) if mr.success => {
                tx_thread
                    .send(crate::app::BackendMsg::MountDone {
                        success: true,
                        message: mr.message,
                        mount_point: mr.mount_point,
                    })
                    .ok();
            }
            Ok(mr) if crate::backend::mounts::is_ntfs_dirty_or_hibernated(&mr.message)
                || mr.message == "NTFS3G_MISSING" =>
            {
                tx_thread
                    .send(crate::app::BackendMsg::MountNeedsNtfsFix {
                        device,
                        label,
                        reason: mr.message,
                        has_ntfsfix: crate::backend::mounts::has_ntfs3g_tools(),
                        auto_open,
                    })
                    .ok();
            }
            Ok(mr) if mr.message.starts_with("PASSWORD_REQUIRED") => {
                tx_thread
                    .send(crate::app::BackendMsg::MountNeedsPassword {
                        device,
                        label,
                        error: mr.message,
                    })
                    .ok();
            }
            Ok(mr) => {
                tx_thread
                    .send(crate::app::BackendMsg::MountDone {
                        success: false,
                        message: mr.message,
                        mount_point: String::new(),
                    })
                    .ok();
            }
            Err(e) => {
                tx_thread
                    .send(crate::app::BackendMsg::MountDone {
                        success: false,
                        message: e,
                        mount_point: String::new(),
                    })
                    .ok();
            }
        }
    });
}

/// Sidebar ve Diskler sayfası için ortak sağ tık menüsü (Aç, Unmount/Mount, Rename, Özellikler)
pub fn render_disk_context_menu(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    dev: &crate::backend::mounts::BlockDevice,
    tx: &Sender<BackendMsg>,
) {
    if dev.is_mounted {
        if let Some(ref mp) = dev.mount_point {
            if ui.button(format!("{} Aç", icon(t, "folder_open"))).clicked() {
                state.panels.close_modal_or_canvas();
                state.navigate(mp.clone());
                ui.close_menu();
            }
            if ui.button(format!("{} Yeni Sekmede Aç", icon(t, "folder"))).clicked() {
                state.panels.close_modal_or_canvas();
                state.open_in_new_tab(mp.clone());
                ui.close_menu();
            }
            if state.dual_pane && ui.button("◫ Diğer Panelde Aç").clicked() {
                let target_mp = mp.clone();
                if let Some(ref mut rp) = state.right_pane {
                    rp.tabs.new_tab(target_mp.clone());
                    rp.nav.current_path = target_mp;
                    rp.needs_reload = true;
                }
                ui.close_menu();
            }
            if dev.is_user_unmountable() {
                ui.separator();
                if ui.button("⏏ Sürücüyü Çıkar (Unmount)").clicked() {
                    spawn_unmount_device(dev.device.clone(), tx);
                    ui.close_menu();
                }
            }
        }
    } else if !dev.fs_type.eq_ignore_ascii_case("swap") && !dev.device.is_empty() {
        if ui.button(format!("{} Sürücüyü Bağla (Mount)", icon(t, "mount"))).clicked() {
            spawn_mount_device(dev.device.clone(), dev.label.clone(), tx);
            ui.close_menu();
        }
    }

    if dev.can_rename_label() {
        ui.separator();
        if ui.button("✏ Disk Adını Değiştir (Rename)").clicked() {
            let init_lbl = if !dev.label.is_empty() && dev.label == dev.friendly_name() {
                dev.label.clone()
            } else {
                String::new()
            };
            state.disk_rename_dialog = Some(crate::state::DiskRenameDialogState {
                device: dev.device.clone(),
                fs_type: dev.fs_type.clone(),
                current_name: dev.friendly_name(),
                input_label: init_lbl,
                is_mounted: dev.is_mounted,
                password_buf: String::new(),
                needs_password: false,
                error: None,
                busy: false,
            });
            ui.close_menu();
        }
    }

    ui.separator();
    if ui.button(format!("{} Özellikler (Properties)", icon(t, "info"))).clicked() {
        state.disk_properties_dialog = Some(dev.clone());
        ui.close_menu();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sidebar_open_in_new_tab() {
        let mut state = AppState::new();
        state.nav.current_path = "/home/aiuser".to_string();
        let initial_tabs = state.tabs.len();

        // 1. Bookmark open in new tab
        let bm_path = "/home/aiuser/Downloads".to_string();
        state.open_in_new_tab(bm_path.clone());
        assert_eq!(state.tabs.len(), initial_tabs + 1);
        assert_eq!(state.nav.current_path, bm_path);

        // 2. Quick item open in new tab
        let quick_target = "/home/aiuser/Documents".to_string();
        state.open_in_new_tab(quick_target.clone());
        assert_eq!(state.tabs.len(), initial_tabs + 2);
        assert_eq!(state.nav.current_path, quick_target);

        // 3. Mounted device open in new tab
        let mount_point = "/media/usb".to_string();
        state.open_in_new_tab(mount_point.clone());
        assert_eq!(state.tabs.len(), initial_tabs + 3);
        assert_eq!(state.nav.current_path, mount_point);

        // 4. ADB device open in new tab
        let adb_path = "adb://device123/sdcard".to_string();
        state.open_in_new_tab(adb_path.clone());
        assert_eq!(state.tabs.len(), initial_tabs + 4);
        assert_eq!(state.nav.current_path, adb_path);
    }
}
