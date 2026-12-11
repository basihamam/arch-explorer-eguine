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
    let sb_comp = &t.components.sidebar;
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(
        rect,
        Rounding::same(sb_comp.radius.unwrap_or(0.0)),
        sb_comp.bg_color().unwrap_or_else(|| {
            if t.effects.glass_panels {
                Color32::from_rgba_unmultiplied(
                    c.bg_mantle().r(), c.bg_mantle().g(), c.bg_mantle().b(),
                    (t.effects.sidebar_opacity * 255.0) as u8,
                )
            } else {
                c.bg_mantle()
            }
        }),
    );
    if let Some(sb_bc) = sb_comp.border_color_val() {
        ui.painter().rect_stroke(
            rect,
            Rounding::same(sb_comp.radius.unwrap_or(0.0)),
            Stroke::new(sb_comp.border_width.unwrap_or(1.0_f32), sb_bc),
        );
    }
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

            // ── Bookmarks / Windows Explorer Navigation Pane ──────────────
            let effective_bookmarks: Vec<crate::backend::fs_ops::Bookmark> =
                if state.perf_settings.windows_style_bookmarks
                    || (state.file_chooser.is_some() && state.perf_settings.chooser_show_standard_places)
                {
                    crate::backend::fs_ops::merge_bookmarks_with_standard_places(&state.sidebar.bookmarks)
                } else {
                    state.sidebar.bookmarks.clone()
                };

            if state.perf_settings.windows_style_bookmarks {
                if t.sidebar.show_bookmarks && !effective_bookmarks.is_empty() {
                    render_windows_quick_access(ui, t, state, &effective_bookmarks, tx);
                }

                if t.sidebar.show_drives {
                    render_windows_this_pc(ui, t, state, tx);
                }

                // Windows Explorer alt ağaç öğeleri: Ağ ve Çöp Kutusu (dikey çizgisiz temiz satır)
                let is_net_active = state.panels.active == crate::state::ActivePanel::Network;
                if render_windows_nav_row(ui, t, icon(t, "network"), "Ağ", is_net_active).clicked() {
                    state.panels.open_network();
                }

                let trash_dir = crate::backend::fs_ops::resolve_trash_dir().to_string_lossy().to_string();
                let is_trash_active = state.nav.current_path == trash_dir;
                if render_windows_nav_row(ui, t, icon(t, "trash"), "Çöp Kutusu", is_trash_active).clicked() {
                    state.panels.close_modal_or_canvas();
                    state.navigate(trash_dir);
                }

                ui.add_space(sp.sm);
                if collapsible_section_header(
                    ui,
                    t,
                    "win_tools",
                    "ARAÇLAR",
                    &mut state.sidebar.windows_tools_expanded,
                    None,
                )
                .0
                {
                    ui.add_space(sp.xs);
                    render_shared_quick_items(ui, t, state);
                }
            } else {
                // ── My Computer (Nemo tarzı temel yerler) ─────────────────────
                let (comp_open, _) = collapsible_section_header(
                    ui,
                    t,
                    "mod_my_computer",
                    "MY COMPUTER",
                    &mut state.sidebar.modern_computer_expanded,
                    None,
                );
                if comp_open {
                    ui.add_space(sp.xs);

                    if let Some(home_pb) = dirs::home_dir() {
                        let home_str = home_pb.to_string_lossy().to_string();
                        let home_nav = home_str.clone();
                        let is_home_active = state.nav.current_path == home_str
                            && state.panels.active == crate::state::ActivePanel::None;
                        let home_usage = drive_usage_frac(state, &home_str);
                        nemo_place_row(
                            ui,
                            t,
                            state,
                            icon(t, "home"),
                            "Home",
                            Some(home_str),
                            is_home_active,
                            home_usage,
                            move |s| {
                                s.active_tag_filter = None;
                                s.panels.close_modal_or_canvas();
                                s.navigate(home_nav);
                            },
                        );
                    }

                    if let Some(desk_pb) = dirs::desktop_dir().or_else(|| dirs::home_dir().map(|h| h.join("Desktop"))) {
                        if desk_pb.exists() {
                            let desk_str = desk_pb.to_string_lossy().to_string();
                            let desk_nav = desk_str.clone();
                            let is_desk_active = state.nav.current_path == desk_str
                                && state.panels.active == crate::state::ActivePanel::None;
                            nemo_place_row(
                                ui,
                                t,
                                state,
                                icon(t, "desktop"),
                                "Desktop",
                                Some(desk_str),
                                is_desk_active,
                                None,
                                move |s| {
                                    s.active_tag_filter = None;
                                    s.panels.close_modal_or_canvas();
                                    s.navigate(desk_nav);
                                },
                            );
                        }
                    }

                    let is_fav_active = state.active_tag_filter.as_deref() == Some("starred");
                    nemo_place_row(
                        ui,
                        t,
                        state,
                        icon(t, "star"),
                        "Favorites",
                        None,
                        is_fav_active,
                        None,
                        |s| {
                            s.panels.close_modal_or_canvas();
                            s.open_tag_filter("starred");
                        },
                    );

                    let is_root_active = state.nav.current_path == "/"
                        && state.panels.active == crate::state::ActivePanel::None;
                    let root_usage = drive_usage_frac(state, "/");
                    nemo_place_row(
                        ui,
                        t,
                        state,
                        icon(t, "drive"),
                        "Dosya Sistemi (/)",
                        Some("/".to_string()),
                        is_root_active,
                        root_usage,
                        |s| {
                            s.active_tag_filter = None;
                            s.panels.close_modal_or_canvas();
                            s.navigate("/".to_string());
                        },
                    );

                    let trash_dir = crate::backend::fs_ops::resolve_trash_dir().to_string_lossy().to_string();
                    let is_trash_active = state.nav.current_path == trash_dir
                        && state.panels.active == crate::state::ActivePanel::None;
                    let trash_nav = trash_dir.clone();
                    nemo_place_row(
                        ui,
                        t,
                        state,
                        icon(t, "trash"),
                        "Trash",
                        Some(trash_dir),
                        is_trash_active,
                        None,
                        move |s| {
                            s.active_tag_filter = None;
                            s.panels.close_modal_or_canvas();
                            s.navigate(trash_nav);
                        },
                    );
                }
                ui.add_space(sp.md);

                // ── Bookmarks ─────────────────────────────────────────────────
                if t.sidebar.show_bookmarks && !effective_bookmarks.is_empty() {
                    let (bm_open, plus_clicked) = collapsible_section_header(
                        ui,
                        t,
                        "mod_bookmarks",
                        "BOOKMARKS",
                        &mut state.sidebar.modern_bookmarks_expanded,
                        Some(("+", "Mevcut klasörü yer imlerine ekle")),
                    );
                    if plus_clicked {
                        pin_current_dir_to_bookmarks(state);
                    }
                    if bm_open {
                        ui.add_space(sp.xs);
                        for bm in &effective_bookmarks {
                            bookmark_item(ui, t, state, bm, tx);
                        }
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
                    let (dev_open, hub_clicked) = collapsible_section_header(
                        ui,
                        t,
                        "mod_devices",
                        "DEVICES",
                        &mut state.sidebar.modern_devices_expanded,
                        Some(("◉", "Diskler & Aygıtlar görünümünü aç")),
                    );
                    if hub_clicked {
                        state.open_devices_page();
                    }
                    if dev_open {
                        ui.add_space(sp.xs);

                        let visible_devices: Vec<_> = if state.sidebar.devices_expanded || all_devices.len() <= 5 {
                            all_devices.clone()
                        } else {
                            all_devices.iter().take(5).cloned().collect()
                        };

                        let adb_devs = state.sidebar.adb_devices.clone();
                        for adb_dev in &adb_devs {
                            adb_sidebar_item(ui, t, state, adb_dev);
                        }

                        let active_mount_dev = active_mount_device_for_path(&all_devices, &state.nav.current_path);
                        for dev in &visible_devices {
                            let is_active = active_mount_dev.as_deref() == Some(dev.device.as_str());
                            device_sidebar_item(ui, t, state, dev, is_active, tx);
                        }

                        if all_devices.len() > 5 {
                            let text = if state.sidebar.devices_expanded {
                                "▲ Daha az".to_string()
                            } else {
                                format!("▼ +{} daha", all_devices.len() - 5)
                            };
                            let btn_w = (ui.available_width() - t.spacing.sm * 2.0).max(48.0);
                            let expand_btn = ui.add_sized(
                                Vec2::new(btn_w, 20.0),
                                egui::Button::new(RichText::new(text).color(c.text_hint()).size(10.0))
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE),
                            );
                            if expand_btn.clicked() {
                                state.sidebar.devices_expanded = !state.sidebar.devices_expanded;
                            }
                        }
                    }

                    ui.add_space(sp.md);
                }

                // ── Recent ────────────────────────────────────────────────────
                let (recent_open, _) = collapsible_section_header(
                    ui,
                    t,
                    "mod_recent",
                    "RECENT",
                    &mut state.sidebar.modern_recent_expanded,
                    None,
                );
                if recent_open {
                    ui.add_space(sp.xs);
                    let recent_list = state.sidebar.recent_dirs.clone();
                    if recent_list.is_empty() {
                        ui.horizontal(|ui| {
                            ui.add_space(sp.md + 4.0);
                            ui.label(
                                RichText::new("Henüz son klasör yok")
                                    .color(c.text_hint())
                                    .size(t.typography.size_xs),
                            );
                        });
                    } else {
                        for rpath in recent_list {
                            let label = std::path::Path::new(&rpath)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .filter(|s| !s.is_empty())
                                .unwrap_or(&rpath)
                                .to_string();
                            let is_r_active = state.nav.current_path == rpath
                                && state.panels.active == crate::state::ActivePanel::None;
                            let r_nav = rpath.clone();
                            nemo_place_row(
                                ui,
                                t,
                                state,
                                icon(t, "recent"),
                                &label,
                                Some(rpath.clone()),
                                is_r_active,
                                None,
                                move |s| {
                                    s.active_tag_filter = None;
                                    s.panels.close_modal_or_canvas();
                                    s.navigate(r_nav);
                                },
                            );
                        }
                    }
                }
                ui.add_space(sp.md);

                // ── Network (Nemo tarzı) ──────────────────────────────────────
                if collapsible_section_header(
                    ui,
                    t,
                    "mod_network",
                    "NETWORK",
                    &mut state.sidebar.modern_network_expanded,
                    None,
                )
                .0
                {
                    ui.add_space(sp.xs);
                    let is_net_active = state.panels.active == crate::state::ActivePanel::Network;
                    nemo_place_row(
                        ui,
                        t,
                        state,
                        icon(t, "network"),
                        "Network",
                        None,
                        is_net_active,
                        None,
                        |s| {
                            s.panels.open_network();
                        },
                    );
                }
                ui.add_space(sp.md);

                // ── Quick Tools ───────────────────────────────────────────────
                if collapsible_section_header(
                    ui,
                    t,
                    "mod_quick",
                    "QUICK",
                    &mut state.sidebar.modern_quick_expanded,
                    None,
                )
                .0
                {
                    ui.add_space(sp.xs);
                    quick_item(ui, t, state, icon(t, "drive"), "Devices", None, |s| {
                        s.open_devices_page();
                    });
                    quick_item(ui, t, state, icon(t, "disk"), "Depolama & Temizlik", None, |s| {
                        s.open_storage_page(None);
                    });
                    quick_item(ui, t, state, icon(t, "terminal"), "Terminal", None, |s| {
                        let cur = s.active_context_path();
                        s.toggle_terminal(Some(cur));
                    });
                }
            }

            // ── Etiketler & Yıldızlılar (SCSS/Lua `show-tags` veya kayıtlı etiket varsa) ─
            if t.sidebar.show_tags || crate::backend::file_tags::has_any_tags() {
                ui.add_space(sp.md);
                if collapsible_section_header(
                    ui,
                    t,
                    "sb_tags",
                    "TAGS",
                    &mut state.sidebar.modern_tags_expanded,
                    None,
                )
                .0
                {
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
/// Piksel genişliğine göre metni taşmadan üç nokta (`…`) ile kırpar.
fn truncate_sidebar_text_to_width(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    if max_w <= 6.0 {
        return String::new();
    }
    ui.fonts(|fonts| {
        let full_w = fonts.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE).rect.width();
        if full_w <= max_w {
            return text.to_string();
        }
        let ell_w = fonts.layout_no_wrap("…".to_string(), font.clone(), Color32::WHITE).rect.width();
        let target = (max_w - ell_w).max(0.0);
        let mut out = String::new();
        for ch in text.chars() {
            let mut cand = out.clone();
            cand.push(ch);
            let cw = fonts.layout_no_wrap(cand, font.clone(), Color32::WHITE).rect.width();
            if cw > target {
                break;
            }
            out.push(ch);
        }
        out.push('…');
        out
    })
}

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

fn draw_sidebar_text_truncated(
    ui: &Ui,
    t: &AexTheme,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) {
    let fitted = truncate_sidebar_text_to_width(ui, text, &font, max_w);
    draw_sidebar_text(ui, t, pos, align, &fitted, font, color);
}

fn drive_usage_frac(state: &AppState, mount_point: &str) -> Option<f32> {
    let mp = mount_point.trim_end_matches('/');
    let matched = state.sidebar.drives.iter().find(|d| {
        let dm = d.mount_point.trim_end_matches('/');
        (mp.is_empty() && dm.is_empty()) || (!mp.is_empty() && dm == mp)
    }).or_else(|| {
        if mount_point.starts_with("/home") {
            state.sidebar.drives.iter().find(|d| d.mount_point == "/")
        } else {
            None
        }
    });
    matched.and_then(|d| if d.total > 0 { Some((d.used as f32 / d.total as f32).clamp(0.0, 1.0)) } else { None })
}

fn resolve_bookmark_icon(t: &AexTheme, bm_path: &str, bm_icon: &str) -> &'static str {
    if bm_path == "/" && bm_icon == "server" {
        icon(t, "drive")
    } else {
        sidebar_icon(t, bm_icon)
    }
}

fn nemo_place_row(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    icon_str: &str,
    label: &str,
    drop_or_nav_path: Option<String>,
    is_active: bool,
    usage_frac: Option<f32>,
    on_click: impl FnOnce(&mut AppState),
) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    let resp = sidebar_row(ui, t, is_active);
    let rect = resp.rect;

    let pointer_over = ui.ctx().pointer_interact_pos()
        .or_else(|| ui.ctx().pointer_hover_pos())
        .map(|p| rect.contains(p))
        .unwrap_or(false);
    let is_self_dragged = if let Some(ref target) = drop_or_nav_path {
        state.drag.sources.iter().any(|src| {
            src == target || std::path::Path::new(target.as_str()).starts_with(std::path::Path::new(src))
        })
    } else {
        false
    };
    let is_drag_over = state.drag.dragging && drop_or_nav_path.is_some() && pointer_over && !is_self_dragged;

    if is_drag_over {
        if let Some(ref target) = drop_or_nav_path {
            state.drag.target_dir = Some(target.clone());
        }
        ui.painter().rect_filled(
            rect,
            Rounding::same(s.radius_sm),
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 45),
        );
        ui.painter().rect_stroke(rect, Rounding::same(s.radius_sm), Stroke::new(1.5_f32, c.accent()));
    }

    let text_x = rect.min.x + sp.md + 22.0;
    let max_w = (rect.right() - sp.sm - text_x).max(16.0);
    let text_y = if usage_frac.is_some() { rect.center().y - 1.5 } else { rect.center().y };

    let tagged_ico_col = drop_or_nav_path
        .as_deref()
        .and_then(|p| crate::backend::file_tags::get_tag(p))
        .and_then(|m| m.color_tag)
        .map(|tn| c.tag_color_by_name(&tn));
    let ico_col = if is_active || is_drag_over {
        tagged_ico_col.unwrap_or_else(|| c.accent())
    } else {
        tagged_ico_col.unwrap_or_else(|| c.text_secondary())
    };
    ui.painter().text(
        Pos2::new(rect.min.x + sp.md + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        icon_str,
        FontId::new(t.icons.size_sm, FontFamily::Monospace),
        ico_col,
    );
    draw_sidebar_text_truncated(
        ui,
        t,
        Pos2::new(text_x, text_y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(t.typography.size_sm, FontFamily::Proportional),
        if is_active || is_drag_over { c.text_primary() } else { c.text_secondary() },
        max_w,
    );

    if let Some(frac) = usage_frac {
        let track_w = max_w.min(96.0);
        if track_w >= 18.0 {
            let track_rect = Rect::from_min_size(
                Pos2::new(text_x, rect.bottom() - 4.0),
                Vec2::new(track_w, 2.0),
            );
            ui.painter().rect_filled(track_rect, Rounding::same(1.0), c.bg_surface1());
            let fill_col = if frac >= 0.90 {
                c.danger()
            } else if frac >= 0.75 {
                c.warning()
            } else {
                c.accent()
            };
            if frac > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_min_size(track_rect.min, Vec2::new(track_w * frac, 2.0)),
                    Rounding::same(1.0),
                    fill_col,
                );
            }
        }
    }

    let resp = if let Some(ref p) = drop_or_nav_path {
        if p != label {
            resp.on_hover_text(p)
        } else {
            resp
        }
    } else {
        resp
    };

    if resp.clicked() {
        on_click(state);
    }

    if let Some(ref target_path) = drop_or_nav_path {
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

    if is_drag_over && ui.input(|i| i.pointer.any_released()) {
        if let Some(dest) = drop_or_nav_path {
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

fn collapsible_section_header(
    ui: &mut Ui,
    t: &AexTheme,
    id_salt: &str,
    label: &str,
    expanded: &mut bool,
    action_btn: Option<(&str, &str)>,
) -> (bool, bool) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let w = (ui.available_width() - sp.sm * 2.0).max(48.0);
    let (hdr_rect, hdr_resp) = ui.allocate_exact_size(Vec2::new(w + sp.sm, 21.0), Sense::click());
    let btn_rect = Rect::from_center_size(Pos2::new(hdr_rect.right() - 12.0, hdr_rect.center().y), Vec2::new(18.0, 18.0));
    let ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
    let btn_hov = action_btn.is_some() && ptr.map_or(false, |p| btn_rect.contains(p));

    if hdr_resp.hovered() && !btn_hov {
        ui.painter().rect_filled(
            hdr_rect.shrink2(Vec2::new(4.0, 1.0)),
            Rounding::same(s.radius_sm),
            Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 125),
        );
    }

    draw_tree_chevron(
        ui.painter(),
        Pos2::new(hdr_rect.min.x + sp.sm + 5.0, hdr_rect.center().y),
        *expanded,
        if hdr_resp.hovered() && !btn_hov { c.accent() } else { c.text_hint() },
    );
    let hdr_max_w = (hdr_rect.right() - if action_btn.is_some() { 26.0 } else { 8.0 } - (hdr_rect.min.x + sp.sm + 16.0)).max(16.0);
    draw_sidebar_text_truncated(
        ui,
        t,
        Pos2::new(hdr_rect.min.x + sp.sm + 16.0, hdr_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(t.typography.size_xs, FontFamily::Proportional),
        if *expanded { c.text_hint() } else { c.text_secondary() },
        hdr_max_w,
    );

    if let Some((glyph, _tip)) = action_btn {
        if btn_hov {
            ui.painter().rect_filled(
                btn_rect,
                Rounding::same(3.0),
                Color32::from_rgba_unmultiplied(c.bg_surface1().r(), c.bg_surface1().g(), c.bg_surface1().b(), 190),
            );
        }
        ui.painter().text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(12.5, FontFamily::Proportional),
            if btn_hov { c.accent() } else { c.text_hint() },
        );
    }

    let _ = id_salt;
    let hdr_resp = if let Some((_, tip)) = action_btn {
        if btn_hov { hdr_resp.on_hover_text(tip) } else { hdr_resp }
    } else {
        hdr_resp
    };
    let mut action_clicked = false;
    if hdr_resp.clicked() {
        if btn_hov {
            action_clicked = true;
        } else {
            *expanded = !*expanded;
        }
    }
    (*expanded, action_clicked)
}

fn render_windows_nav_row(ui: &mut Ui, t: &AexTheme, glyph: &str, label: &str, is_active: bool) -> Response {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let w = (ui.available_width() - sp.sm * 2.0).max(80.0);
    let resp = ui.add_sized(
        Vec2::new(w + sp.sm, 24.0),
        egui::Button::new("").fill(Color32::TRANSPARENT).stroke(Stroke::NONE),
    );
    let r = resp.rect;
    let bg_rect = r.shrink2(Vec2::new(4.0, 1.0));
    let bg = if is_active {
        Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 42)
    } else if resp.hovered() {
        Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 165)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(bg_rect, Rounding::same(s.radius_sm), bg);
    if is_active {
        ui.painter().rect_stroke(
            bg_rect,
            Rounding::same(s.radius_sm),
            Stroke::new(1.0_f32, c.accent().gamma_multiply(0.55)),
        );
    }
    ui.painter().text(
        Pos2::new(r.min.x + sp.sm + 16.0, r.center().y),
        Align2::LEFT_CENTER,
        glyph,
        FontId::new(t.icons.size_sm, FontFamily::Monospace),
        if is_active { c.accent() } else { c.text_secondary() },
    );
    draw_sidebar_text(
        ui,
        t,
        Pos2::new(r.min.x + sp.sm + 34.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(t.typography.size_sm, FontFamily::Proportional),
        if is_active { c.text_primary() } else { c.text_secondary() },
    );
    resp
}

fn render_shared_quick_items(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    quick_item(ui, t, state, icon(t, "drive"), "Devices", None, |s| {
        s.open_devices_page();
    });
    quick_item(ui, t, state, icon(t, "disk"), "Depolama & Temizlik", None, |s| {
        s.open_storage_page(None);
    });
    quick_item(ui, t, state, icon(t, "network"), "Network", None, |s| {
        s.panels.open_network();
    });
    let home_dir = dirs::home_dir().map(|h| h.to_string_lossy().to_string());
    quick_item(ui, t, state, icon(t, "home"), "Home", home_dir.clone(), move |s| {
        s.panels.close_modal_or_canvas();
        if let Some(h) = home_dir {
            s.navigate(h);
        }
    });
    let trash_dir = crate::backend::fs_ops::resolve_trash_dir().to_string_lossy().to_string();
    quick_item(ui, t, state, icon(t, "trash"), "Trash", Some(trash_dir.clone()), move |s| {
        s.panels.close_modal_or_canvas();
        s.navigate(trash_dir);
    });
    quick_item(ui, t, state, icon(t, "terminal"), "Terminal", None, |s| {
        let cur = s.active_context_path();
        s.toggle_terminal(Some(cur));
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

fn pin_current_dir_to_bookmarks(state: &mut AppState) {
    let cur_path = state.active_context_path();
    let name = std::path::Path::new(&cur_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| cur_path.clone());
    let _ = crate::backend::fs_ops::add_bookmark_full(crate::backend::fs_ops::Bookmark {
        path: cur_path,
        name,
        icon: "folder".to_string(),
        pinned: true,
        order: 99,
        color: String::new(),
    });
    state.sidebar.bookmarks = crate::backend::fs_ops::get_bookmarks();
    state.notify.success("Yer imlerine eklendi".into());
}

fn activate_bookmark(state: &mut AppState, bm_path: &str, bm_name: &str, bm_icon: &str, tx: &Sender<BackendMsg>) {
    state.panels.close_modal_or_canvas();
    if bm_name.to_lowercase() == "terminal" || bm_icon == "terminal" {
        let cur = state.active_context_path();
        state.open_terminal(Some(cur));
    } else if let Some(dev) = find_matching_unmounted_device(&state.sidebar.block_devices, bm_path, bm_name) {
        trigger_direct_mount_and_open(state, &dev, tx);
    } else {
        state.navigate(bm_path.to_string());
    }
}

fn attach_bookmark_dnd_and_menu(
    ui: &Ui,
    resp: &egui::Response,
    t: &AexTheme,
    state: &mut AppState,
    bm_path: &str,
    bm_name: &str,
    is_drag_over: bool,
    removable: bool,
    tx: &Sender<BackendMsg>,
) {
    if is_drag_over {
        state.drag.target_dir = Some(bm_path.to_string());
    }
    if is_drag_over && ui.input(|i| i.pointer.any_released()) {
        let dest = bm_path.to_string();
        let sources = state.drag.sources.clone();
        let copy = state.drag.copy_mode;
        state.drag.cancel();
        state.start_transfer_drag(sources, dest, copy);
    }

    let path_owned = bm_path.to_string();
    let name_owned = bm_name.to_string();
    let tx_cl = tx.clone();
    resp.context_menu(move |ui| {
        if ui.button("Yeni Sekmede Aç / Open in New Tab").clicked() {
            state.panels.close_modal_or_canvas();
            state.open_in_new_tab(path_owned.clone());
            ui.close_menu();
        }
        if ui.button("Aç / Open").clicked() {
            state.panels.close_modal_or_canvas();
            if let Some(dev) = find_matching_unmounted_device(&state.sidebar.block_devices, &path_owned, &name_owned) {
                trigger_direct_mount_and_open(state, &dev, &tx_cl);
            } else {
                state.navigate(path_owned.clone());
            }
            ui.close_menu();
        }
        if removable {
            ui.separator();
            if ui.button(format!("{} Yer İmlerinden Kaldır / Sabitlemeyi Kaldır", icon(t, "trash"))).clicked() {
                crate::backend::fs_ops::remove_bookmark(path_owned.clone()).ok();
                state.sidebar.bookmarks = crate::backend::fs_ops::get_bookmarks();
                state.notify.info("Yer imi kaldırıldı".into());
                ui.close_menu();
            }
        }
    });
}

fn draw_tree_chevron(painter: &egui::Painter, center: Pos2, expanded: bool, color: Color32) {
    let stroke = Stroke::new(1.3_f32, color);
    if expanded {
        painter.line_segment([Pos2::new(center.x - 3.0, center.y - 1.5), Pos2::new(center.x, center.y + 2.0)], stroke);
        painter.line_segment([Pos2::new(center.x, center.y + 2.0), Pos2::new(center.x + 3.0, center.y - 1.5)], stroke);
    } else {
        painter.line_segment([Pos2::new(center.x - 1.5, center.y - 3.0), Pos2::new(center.x + 2.0, center.y)], stroke);
        painter.line_segment([Pos2::new(center.x + 2.0, center.y), Pos2::new(center.x - 1.5, center.y + 3.0)], stroke);
    }
}

fn dir_has_subdirs_cached(state: &mut AppState, parent_path: &str) -> bool {
    if let Some(&has) = state.sidebar.tree_has_children_cache.get(parent_path) {
        return has;
    }
    if parent_path.is_empty()
        || crate::state::is_virtual_location(parent_path)
        || parent_path.starts_with("adb://")
        || parent_path.starts_with("trash:")
    {
        return false;
    }
    let show_hidden = state.dir.show_hidden;
    let mut found = false;
    if let Ok(rd) = std::fs::read_dir(parent_path) {
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if !ft.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            found = true;
            break;
        }
    }
    state.sidebar.tree_has_children_cache.insert(parent_path.to_string(), found);
    found
}

fn load_cached_quick_subdirs(state: &mut AppState, parent_path: &str) -> Vec<crate::backend::fs_ops::FileEntry> {
    if let Some(cached) = state.sidebar.tree_children_cache.get(parent_path) {
        state.sidebar.tree_has_children_cache.insert(parent_path.to_string(), !cached.is_empty());
        return cached.clone();
    }
    let show_hidden = state.dir.show_hidden;
    let mut dirs = Vec::new();
    if let Ok(rd) = std::fs::read_dir(parent_path) {
        for entry in rd.flatten() {
            let ft = match entry.file_type() {
                Ok(ft) => ft,
                Err(_) => continue,
            };
            if !ft.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            dirs.push(crate::backend::fs_ops::FileEntry {
                name,
                path: entry.path().to_string_lossy().to_string(),
                is_dir: true,
                is_symlink: ft.is_symlink(),
                size: 0,
                modified: String::new(),
                created: String::new(),
                accessed: String::new(),
                permissions: String::new(),
                mime_type: "inode/directory".into(),
                extension: String::new(),
                hidden: false,
                is_executable: false,
            });
        }
    }
    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    dirs.truncate(64);
    state.sidebar.tree_has_children_cache.insert(parent_path.to_string(), !dirs.is_empty());
    state.sidebar.tree_children_cache.insert(parent_path.to_string(), dirs.clone());
    dirs
}

/// Windows gezgini ağaç görünümü için sınırsız derinlikli ortak özyinelemeli alt klasör çizicisi.
fn render_windows_tree_children(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    parent_path: &str,
    scope: &str,
    guide_xs: &[f32],
    child_indent: f32,
    depth: usize,
    tx: &Sender<BackendMsg>,
) {
    if depth >= 12 {
        return;
    }
    let c = &t.colors;
    let s = &t.shape;
    let row_w = ui.available_width();
    let subdirs = load_cached_quick_subdirs(state, parent_path);

    for sub in subdirs {
        let can_expand = depth + 1 < 12 && !sub.is_symlink && dir_has_subdirs_cached(state, &sub.path);
        let is_expanded = can_expand && state.sidebar.is_tree_expanded(scope, &sub.path, false);

        let sub_resp = ui.add_sized(
            Vec2::new(row_w, 22.0),
            egui::Button::new("").fill(Color32::TRANSPARENT).stroke(Stroke::NONE),
        );
        let sr = sub_resp.rect;

        for &gx in guide_xs {
            ui.painter().vline(gx, sr.top()..=sr.bottom(), Stroke::new(1.0_f32, c.border()));
        }
        if let Some(&last_gx) = guide_xs.last() {
            ui.painter().hline(last_gx..=(last_gx + 5.0), sr.center().y, Stroke::new(1.0_f32, c.border()));
        }

        let max_indent = (sr.right() - 72.0).max(sr.min.x + 12.0);
        let chev_x = (child_indent + 6.0).min(max_indent);
        let sub_chev_rect = Rect::from_center_size(Pos2::new(chev_x, sr.center().y), Vec2::new(14.0, sr.height()));

        let s_ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
        let s_chev_hov = can_expand && s_ptr.map_or(false, |p| sub_chev_rect.contains(p));
        let s_over = s_ptr.map_or(false, |p| sr.contains(p));
        let s_self = state.drag.sources.iter().any(|src| {
            src == &sub.path || std::path::Path::new(&sub.path).starts_with(std::path::Path::new(src))
        });
        let s_drag = state.drag.dragging && s_over && !s_self;
        let s_active = state.nav.current_path == sub.path;

        let child_bg_rect = Rect::from_min_max(
            Pos2::new((chev_x - 7.0).max(sr.min.x + 4.0), sr.top() + 0.5),
            Pos2::new(sr.right() - 4.0, sr.bottom() - 0.5),
        );
        let s_bg = if s_active {
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 36)
        } else if s_drag {
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 48)
        } else if sub_resp.hovered() {
            Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 165)
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(child_bg_rect, Rounding::same(s.radius_sm), s_bg);
        if s_drag {
            ui.painter().rect_stroke(child_bg_rect, Rounding::same(s.radius_sm), Stroke::new(1.4_f32, c.accent()));
        } else if s_active {
            ui.painter().rect_stroke(
                child_bg_rect,
                Rounding::same(s.radius_sm),
                Stroke::new(1.0_f32, c.accent().gamma_multiply(0.55)),
            );
        }

        if can_expand {
            draw_tree_chevron(
                ui.painter(),
                sub_chev_rect.center(),
                is_expanded,
                if s_chev_hov || s_active { c.accent() } else { c.text_hint() },
            );
        }

        let tree_ico_col = if let Some(ref tn) = crate::backend::file_tags::get_tag(&sub.path).and_then(|m| m.color_tag) {
            c.tag_color_by_name(tn)
        } else if s_active || s_drag {
            c.accent()
        } else {
            c.text_hint()
        };
        ui.painter().text(
            Pos2::new(sub_chev_rect.right() + 2.0, sr.center().y),
            Align2::LEFT_CENTER,
            icon(t, "folder"),
            FontId::new((t.icons.size_sm * 0.90).max(10.0), FontFamily::Monospace),
            tree_ico_col,
        );
        draw_sidebar_text(
            ui,
            t,
            Pos2::new(sub_chev_rect.right() + 18.0, sr.center().y),
            Align2::LEFT_CENTER,
            &sub.name,
            FontId::new((t.typography.size_sm * 0.93).max(10.0), FontFamily::Proportional),
            if s_active || s_drag { c.text_primary() } else { c.text_secondary() },
        );

        if sub_resp.clicked() {
            if s_chev_hov && can_expand {
                state.sidebar.toggle_tree_dir(scope, &sub.path, false);
                if !is_expanded {
                    state.sidebar.tree_children_cache.remove(&sub.path);
                    state.sidebar.tree_has_children_cache.remove(&sub.path);
                }
            } else {
                state.panels.close_modal_or_canvas();
                state.navigate(sub.path.clone());
            }
        }
        attach_bookmark_dnd_and_menu(ui, &sub_resp, t, state, &sub.path, &sub.name, s_drag, false, tx);

        if is_expanded {
            let mut next_guides = guide_xs.to_vec();
            next_guides.push(chev_x);
            render_windows_tree_children(
                ui,
                t,
                state,
                &sub.path,
                scope,
                &next_guides,
                chev_x + 7.0,
                depth + 1,
                tx,
            );
        }
    }
}

fn render_windows_quick_access(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    bms: &[crate::backend::fs_ops::Bookmark],
    tx: &Sender<BackendMsg>,
) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    // Windows Explorer "Hızlı Erişim" katlanabilir üst başlık
    let header_w = (ui.available_width() - sp.sm * 2.0).max(80.0);
    let (hdr_rect, hdr_resp) = ui.allocate_exact_size(Vec2::new(header_w + sp.sm, 24.0), Sense::click());
    let plus_rect = Rect::from_center_size(Pos2::new(hdr_rect.right() - 12.0, hdr_rect.center().y), Vec2::new(20.0, 20.0));
    let pointer_pos = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
    let plus_hov = pointer_pos.map_or(false, |p| plus_rect.contains(p));

    if hdr_resp.hovered() && !plus_hov {
        ui.painter().rect_filled(
            hdr_rect.shrink2(Vec2::new(4.0, 1.0)),
            Rounding::same(s.radius_sm),
            Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 140),
        );
    }
    draw_tree_chevron(
        ui.painter(),
        Pos2::new(hdr_rect.min.x + sp.sm + 4.0, hdr_rect.center().y),
        state.sidebar.quick_access_expanded,
        c.text_hint(),
    );
    ui.painter().text(
        Pos2::new(hdr_rect.min.x + sp.sm + 16.0, hdr_rect.center().y),
        Align2::LEFT_CENTER,
        "★",
        FontId::new(11.5, FontFamily::Proportional),
        c.warning(),
    );
    ui.painter().text(
        Pos2::new(hdr_rect.min.x + sp.sm + 32.0, hdr_rect.center().y),
        Align2::LEFT_CENTER,
        "Hızlı Erişim",
        FontId::new(t.typography.size_sm, FontFamily::Proportional),
        c.text_primary(),
    );
    if plus_hov {
        ui.painter().rect_filled(
            plus_rect,
            Rounding::same(3.0),
            Color32::from_rgba_unmultiplied(c.bg_surface1().r(), c.bg_surface1().g(), c.bg_surface1().b(), 190),
        );
    }
    ui.painter().text(
        plus_rect.center(),
        Align2::CENTER_CENTER,
        "+",
        FontId::new(13.0, FontFamily::Proportional),
        if plus_hov { c.accent() } else { c.text_hint() },
    );

    if hdr_resp.clicked() {
        if plus_hov {
            pin_current_dir_to_bookmarks(state);
        } else {
            state.sidebar.quick_access_expanded = !state.sidebar.quick_access_expanded;
        }
    }

    if state.sidebar.quick_access_expanded {
        ui.add_space(2.0);
        for bm in bms {
            let can_expand = !crate::state::is_virtual_location(&bm.path)
                && !bm.path.starts_with("adb://")
                && !bm.path.starts_with("trash:")
                && bm.icon != "terminal"
                && std::path::Path::new(&bm.path).is_dir()
                && dir_has_subdirs_cached(state, &bm.path);
            let is_expanded = can_expand && state.sidebar.is_tree_expanded("qa", &bm.path, true);

            let row_w = ui.available_width();
            let row_resp = ui.add_sized(
                Vec2::new(row_w, 25.0),
                egui::Button::new("").fill(Color32::TRANSPARENT).stroke(Stroke::NONE),
            );
            let rect = row_resp.rect;
            let chevron_rect = Rect::from_min_size(
                Pos2::new(rect.min.x + sp.sm, rect.min.y),
                Vec2::new(16.0, rect.height()),
            );
            let ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
            let chevron_hov = can_expand && ptr.map_or(false, |p| chevron_rect.contains(p));
            let pointer_over = ptr.map_or(false, |p| rect.contains(p));
            let is_self_dragged = state.drag.sources.iter().any(|src| {
                src == &bm.path || std::path::Path::new(&bm.path).starts_with(std::path::Path::new(src))
            });
            let is_drag_over = state.drag.dragging && pointer_over && !is_self_dragged;
            let is_active = state.nav.current_path == bm.path;

            let bg_rect = rect.shrink2(Vec2::new(4.0, 0.5));
            let bg = if is_active {
                Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 38)
            } else if is_drag_over {
                Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 52)
            } else if row_resp.hovered() {
                Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 185)
            } else if !t.assets.sidebar_image.trim().is_empty() {
                Color32::from_rgba_unmultiplied(c.bg_crust().r(), c.bg_crust().g(), c.bg_crust().b(), 135)
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(bg_rect, Rounding::same(s.radius_sm), bg);

            if is_drag_over {
                ui.painter().rect_stroke(bg_rect, Rounding::same(s.radius_sm), Stroke::new(1.5_f32, c.accent()));
            } else if is_active {
                ui.painter().rect_stroke(
                    bg_rect,
                    Rounding::same(s.radius_sm),
                    Stroke::new(1.0_f32, c.accent().gamma_multiply(0.55)),
                );
            }

            if can_expand {
                draw_tree_chevron(
                    ui.painter(),
                    chevron_rect.center(),
                    is_expanded,
                    if chevron_hov || is_active { c.accent() } else { c.text_hint() },
                );
            }

            let icon_col = if bm.color.is_empty() {
                if is_active || is_drag_over { c.accent() } else { c.text_secondary() }
            } else {
                crate::theme::types::hex_to_color32(&bm.color)
            };
            ui.painter().text(
                Pos2::new(chevron_rect.right() + 4.0, rect.center().y),
                Align2::LEFT_CENTER,
                resolve_bookmark_icon(t, &bm.path, &bm.icon),
                FontId::new(t.icons.size_sm, FontFamily::Monospace),
                icon_col,
            );
            draw_sidebar_text(
                ui,
                t,
                Pos2::new(chevron_rect.right() + 23.0, rect.center().y),
                Align2::LEFT_CENTER,
                &bm.name,
                FontId::new(t.typography.size_sm, FontFamily::Proportional),
                if is_active || is_drag_over { c.text_primary() } else { c.text_secondary() },
            );

            // Sağ tarafta Windows Hızlı Erişim sabitleme rozeti
            if is_active || row_resp.hovered() {
                ui.painter().text(
                    Pos2::new(rect.right() - 10.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    "◆",
                    FontId::new(8.5, FontFamily::Proportional),
                    c.text_hint(),
                );
            }

            if row_resp.clicked() {
                if chevron_hov {
                    state.sidebar.toggle_tree_dir("qa", &bm.path, true);
                    if !is_expanded {
                        state.sidebar.tree_children_cache.remove(&bm.path);
                        state.sidebar.tree_has_children_cache.remove(&bm.path);
                    }
                } else {
                    activate_bookmark(state, &bm.path, &bm.name, &bm.icon, tx);
                }
            }
            attach_bookmark_dnd_and_menu(ui, &row_resp, t, state, &bm.path, &bm.name, is_drag_over, true, tx);

            // Genişletilmiş alt klasörler (Windows ağaç görünümü - özyinelemeli)
            if is_expanded {
                let guides = [chevron_rect.center().x];
                render_windows_tree_children(
                    ui,
                    t,
                    state,
                    &bm.path,
                    "qa",
                    &guides,
                    chevron_rect.center().x + 6.0,
                    1,
                    tx,
                );
            }
        }
    }

    ui.add_space(sp.sm);
}

/// Windows "Bu Bilgisayar" için net monitör + ayak vektör simgesi çizer (fonta bağlı değildir).
fn draw_pc_monitor_icon(painter: &egui::Painter, center: Pos2, accent: Color32, frame_col: Color32) {
    let screen_rect = Rect::from_center_size(Pos2::new(center.x, center.y - 1.5), Vec2::new(13.0, 9.0));
    painter.rect_filled(screen_rect, Rounding::same(1.5), Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 175));
    painter.rect_stroke(screen_rect, Rounding::same(1.5), Stroke::new(1.2_f32, frame_col));
    // Parlak ekran vurgusu
    painter.line_segment(
        [Pos2::new(screen_rect.min.x + 2.5, screen_rect.min.y + 2.5), Pos2::new(screen_rect.max.x - 3.5, screen_rect.min.y + 2.5)],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 160)),
    );
    // Ayak ve taban
    painter.line_segment(
        [Pos2::new(center.x, screen_rect.max.y), Pos2::new(center.x, screen_rect.max.y + 2.5)],
        Stroke::new(1.5_f32, frame_col),
    );
    painter.line_segment(
        [Pos2::new(center.x - 4.0, screen_rect.max.y + 2.5), Pos2::new(center.x + 4.0, screen_rect.max.y + 2.5)],
        Stroke::new(1.4_f32, frame_col),
    );
}

/// Windows Gezgini sol gezinti bölmesindeki "Bu Bilgisayar" ağacı:
/// Bilgisayar simgesine tıklayınca diskler altında açılır/kapanır ve doğrudan seçilebilir.
fn render_windows_this_pc(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    tx: &Sender<BackendMsg>,
) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    let all_devices = crate::backend::mounts::filter_and_sort_block_devices(
        &state.sidebar.block_devices,
        state.perf_settings.show_system_disks,
        state.perf_settings.show_all_disks,
    );
    let adb_devs = state.sidebar.adb_devices.clone();

    let header_w = (ui.available_width() - sp.sm * 2.0).max(80.0);
    let (hdr_rect, hdr_resp) = ui.allocate_exact_size(Vec2::new(header_w + sp.sm, 26.0), Sense::click());
    let view_btn_rect = Rect::from_center_size(Pos2::new(hdr_rect.right() - 12.0, hdr_rect.center().y), Vec2::new(20.0, 20.0));
    let ptr = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
    let view_btn_hov = ptr.map_or(false, |p| view_btn_rect.contains(p));
    let is_dev_page_active = state.panels.active == crate::state::ActivePanel::DevicesView;

    let hdr_bg = if is_dev_page_active {
        Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 34)
    } else if hdr_resp.hovered() && !view_btn_hov {
        Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 155)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(hdr_rect.shrink2(Vec2::new(4.0, 1.0)), Rounding::same(s.radius_sm), hdr_bg);

    let chevron_center = Pos2::new(hdr_rect.min.x + sp.sm + 4.0, hdr_rect.center().y);
    draw_tree_chevron(
        ui.painter(),
        chevron_center,
        state.sidebar.this_pc_expanded,
        if state.sidebar.this_pc_expanded { c.accent() } else { c.text_hint() },
    );

    let pc_icon_center = Pos2::new(hdr_rect.min.x + sp.sm + 20.0, hdr_rect.center().y);
    draw_pc_monitor_icon(
        ui.painter(),
        pc_icon_center,
        c.accent(),
        if state.sidebar.this_pc_expanded || is_dev_page_active { c.text_primary() } else { c.text_secondary() },
    );

    draw_sidebar_text(
        ui,
        t,
        Pos2::new(hdr_rect.min.x + sp.sm + 34.0, hdr_rect.center().y),
        Align2::LEFT_CENTER,
        "Bu Bilgisayar",
        FontId::new(t.typography.size_sm, FontFamily::Proportional),
        if state.sidebar.this_pc_expanded || is_dev_page_active { c.text_primary() } else { c.text_secondary() },
    );

    if view_btn_hov {
        ui.painter().rect_filled(
            view_btn_rect,
            Rounding::same(3.0),
            Color32::from_rgba_unmultiplied(c.bg_surface1().r(), c.bg_surface1().g(), c.bg_surface1().b(), 200),
        );
    }
    ui.painter().text(
        view_btn_rect.center(),
        Align2::CENTER_CENTER,
        "◫",
        FontId::new(11.5, FontFamily::Proportional),
        if view_btn_hov || is_dev_page_active { c.accent() } else { c.text_hint() },
    );

    let hdr_resp = hdr_resp.on_hover_text("Tıkla: Diskleri aç/kapat · Çift tık / ◫: Tüm Diskler Görünümü");
    if hdr_resp.double_clicked() {
        state.sidebar.this_pc_expanded = true;
        state.open_devices_page();
    } else if hdr_resp.clicked() {
        if view_btn_hov {
            state.sidebar.this_pc_expanded = true;
            state.open_devices_page();
        } else {
            state.sidebar.this_pc_expanded = !state.sidebar.this_pc_expanded;
        }
    }

    hdr_resp.context_menu(|ui| {
        if ui.button(format!("{} Tüm Sürücüler Sayfası", icon(t, "drive"))).clicked() {
            state.sidebar.this_pc_expanded = true;
            state.open_devices_page();
            ui.close_menu();
        }
        if ui.button(format!("{} Depolama & Temizlik", icon(t, "disk"))).clicked() {
            state.open_storage_page(None);
            ui.close_menu();
        }
        if ui.button(format!("{} Diskleri Yenile", icon(t, "refresh"))).clicked() {
            let tx2 = tx.clone();
            std::thread::spawn(move || {
                let devs = crate::backend::mounts::list_block_devices();
                tx2.send(BackendMsg::BlockDevicesLoaded(devs)).ok();
            });
            ui.close_menu();
        }
    });

    if state.sidebar.this_pc_expanded {
        ui.add_space(2.0);
        let guide_x = chevron_center.x;
        let row_w = ui.available_width();
        let active_mount_dev = active_mount_device_for_path(&all_devices, &state.nav.current_path);

        for adb_dev in &adb_devs {
            let adb_rect_before = ui.cursor().min;
            adb_sidebar_item(ui, t, state, adb_dev);
            let adb_rect_after = ui.cursor().min;
            ui.painter().vline(guide_x, adb_rect_before.y..=adb_rect_after.y, Stroke::new(1.0_f32, c.border()));
        }

        for dev in &all_devices {
            let is_active = active_mount_dev.as_deref() == Some(dev.device.as_str());
            let mp_key = dev.mount_point.clone().unwrap_or_default();
            let can_expand = dev.is_mounted && !mp_key.is_empty() && dir_has_subdirs_cached(state, &mp_key);
            let is_sub_expanded = can_expand && state.sidebar.is_tree_expanded("pc", &mp_key, false);

            let drive_info = dev.mount_point.as_ref().and_then(|mp| {
                state.sidebar.drives.iter().find(|d| &d.mount_point == mp)
            });
            let has_usage = drive_info.map(|d| d.total > 0).unwrap_or(false);
            let h = if has_usage { 32.0_f32 } else { 25.0_f32 };
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, h), Sense::click());

            ui.painter().vline(guide_x, rect.top()..=rect.bottom(), Stroke::new(1.0_f32, c.border()));
            ui.painter().hline(guide_x..=(guide_x + 6.0), rect.center().y, Stroke::new(1.0_f32, c.border()));

            let sub_chev_rect = Rect::from_min_size(Pos2::new(guide_x + 5.0, rect.min.y), Vec2::new(14.0, rect.height()));
            let p_pos = ui.ctx().pointer_interact_pos().or_else(|| ui.ctx().pointer_hover_pos());
            let sub_chev_hov = can_expand && p_pos.map_or(false, |p| sub_chev_rect.contains(p));
            let pointer_over = p_pos.map_or(false, |p| rect.contains(p));
            let is_drag_over = dev.is_mounted && state.drag.dragging && pointer_over;

            let row_bg_rect = Rect::from_min_max(Pos2::new(guide_x + 6.0, rect.top() + 0.5), Pos2::new(rect.right() - 4.0, rect.bottom() - 0.5));
            let bg = if is_active {
                Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 38)
            } else if is_drag_over {
                Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 52)
            } else if resp.hovered() {
                Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 185)
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(row_bg_rect, Rounding::same(s.radius_sm), bg);
            if is_drag_over {
                ui.painter().rect_stroke(row_bg_rect, Rounding::same(s.radius_sm), Stroke::new(1.4_f32, c.accent()));
            } else if is_active {
                ui.painter().rect_stroke(
                    row_bg_rect,
                    Rounding::same(s.radius_sm),
                    Stroke::new(1.0_f32, c.accent().gamma_multiply(0.55)),
                );
            }

            if can_expand {
                draw_tree_chevron(
                    ui.painter(),
                    sub_chev_rect.center(),
                    is_sub_expanded,
                    if sub_chev_hov || is_active { c.accent() } else { c.text_hint() },
                );
            }

            let is_ntfs = dev.is_windows || dev.fs_type.to_lowercase().contains("ntfs");
            let d_icon = if dev.is_removable {
                icon(t, "usb")
            } else if is_ntfs {
                icon(t, "ntfs")
            } else if dev.mount_point.as_deref() == Some("/") {
                icon(t, "drive")
            } else if dev.is_mounted {
                icon(t, "drive")
            } else {
                icon(t, "disk")
            };
            let d_icon_col = if dev.is_mounted {
                if is_active { c.accent() } else { c.text_secondary() }
            } else {
                c.text_hint()
            };
            ui.painter().text(
                Pos2::new(sub_chev_rect.right() + 2.0, rect.min.y + 12.0),
                Align2::LEFT_CENTER,
                d_icon,
                FontId::new(t.icons.size_sm, FontFamily::Monospace),
                d_icon_col,
            );

            let label_max_x = if dev.is_user_unmountable() { rect.right() - 28.0 } else { rect.right() - 8.0 };
            let name_txt = dev.friendly_name();
            draw_sidebar_text(
                ui,
                t,
                Pos2::new(sub_chev_rect.right() + 20.0, rect.min.y + 12.0),
                Align2::LEFT_CENTER,
                &name_txt,
                FontId::new((t.typography.size_sm * 0.94).max(10.5), FontFamily::Proportional),
                if is_active { c.text_primary() } else if dev.is_mounted { c.text_secondary() } else { c.text_hint() },
            );

            // Sağda kompakt kapasite ve Windows mavi/kırmızı doluluk çubuğu
            if let Some(d) = drive_info {
                if d.total > 0 {
                    let frac = (d.used as f32 / d.total as f32).clamp(0.0, 1.0);
                    let bar_left = sub_chev_rect.right() + 20.0;
                    let bar_right = (label_max_x - 44.0).max(bar_left + 30.0);
                    let bar_y = rect.min.y + 24.0;
                    let bar_rect = Rect::from_min_max(Pos2::new(bar_left, bar_y - 2.0), Pos2::new(bar_right, bar_y + 2.0));
                    ui.painter().rect_filled(bar_rect, Rounding::same(2.0), c.bg_crust());
                    let fill_col = if frac >= 0.90 {
                        c.danger()
                    } else {
                        Color32::from_rgb(38, 160, 218) // Windows Explorer klasik mavi disk çubuğu
                    };
                    let fill_w = (bar_rect.width() * frac).min(bar_rect.width());
                    if fill_w > 0.0 {
                        ui.painter().rect_filled(Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, 4.0)), Rounding::same(2.0), fill_col);
                    }
                    ui.painter().text(
                        Pos2::new(label_max_x, bar_y),
                        Align2::RIGHT_CENTER,
                        &dev.pretty_size(),
                        FontId::new(8.5, FontFamily::Proportional),
                        c.text_hint(),
                    );
                }
            } else if !dev.pretty_size().is_empty() {
                ui.painter().text(
                    Pos2::new(label_max_x, rect.center().y),
                    Align2::RIGHT_CENTER,
                    &dev.pretty_size(),
                    FontId::new(8.5, FontFamily::Proportional),
                    c.text_hint(),
                );
            }

            if dev.is_user_unmountable() {
                let eject_rect = Rect::from_center_size(Pos2::new(rect.right() - 15.0, rect.min.y + 12.0), Vec2::splat(18.0));
                let eject_resp = ui.interact(eject_rect, ui.id().with(format!("win_eject_{}", dev.device)), Sense::click())
                    .on_hover_text("Sürücüyü Çıkar / Unmount");
                let e_col = if eject_resp.hovered() { c.warning() } else { c.text_hint() };
                ui.painter().text(eject_rect.center(), Align2::CENTER_CENTER, "⏏", FontId::new(11.0, FontFamily::Proportional), e_col);
                if eject_resp.clicked() {
                    spawn_unmount_device(dev.device.clone(), tx);
                }
            }

            let tip = match &dev.mount_point {
                Some(mp) => format!("{}\n{} · {} · {}", dev.friendly_name(), dev.device, dev.pretty_size(), mp),
                None => format!("{}\n{} · {} (Bağlamak için tıkla)", dev.friendly_name(), dev.device, dev.pretty_size()),
            };
            let resp = resp.on_hover_text(tip);
            if resp.clicked() {
                if sub_chev_hov && can_expand {
                    state.sidebar.toggle_tree_dir("pc", &mp_key, false);
                    if !is_sub_expanded {
                        state.sidebar.tree_children_cache.remove(&mp_key);
                        state.sidebar.tree_has_children_cache.remove(&mp_key);
                    }
                } else if dev.is_mounted {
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

            if dev.is_mounted && state.drag.dragging && pointer_over {
                if let Some(ref mp) = dev.mount_point {
                    state.drag.target_dir = Some(mp.clone());
                }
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

            // Bağlı diskin alt klasörleri ağaç görünümüyle açılmışsa özyinelemeli çiz
            if is_sub_expanded {
                let guides = [guide_x, sub_chev_rect.center().x];
                render_windows_tree_children(
                    ui,
                    t,
                    state,
                    &mp_key,
                    "pc",
                    &guides,
                    sub_chev_rect.center().x + 6.0,
                    1,
                    tx,
                );
            }
        }
    }

    ui.add_space(sp.sm);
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
    let icon_str = resolve_bookmark_icon(t, &bm_path, &bm_icon);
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
    let bm_text_x = item_rect.min.x + sp.md + 22.0;
    let bm_max_w = (item_rect.right() - sp.sm - bm_text_x).max(16.0);
    draw_sidebar_text_truncated(
        ui,
        t,
        Pos2::new(bm_text_x, item_rect.center().y),
        Align2::LEFT_CENTER,
        &bm_name,
        FontId::new(t.typography.size_sm, FontFamily::Proportional),
        text_color,
        bm_max_w,
    );

    if resp.clicked() {
        activate_bookmark(state, &bm_path, &bm_name, &bm_icon, tx);
    }

    attach_bookmark_dnd_and_menu(ui, &resp, t, state, &bm_path, &bm_name, is_drag_over, true, tx);
}

// ── Device item (mounted or unmounted) matching screenshot ───────────────────

pub(crate) fn path_matches_mount_prefix(path: &str, mount_point: &str) -> bool {
    if path.is_empty()
        || !path.starts_with('/')
        || crate::state::is_virtual_location(path)
        || path.starts_with("adb://")
    {
        return false;
    }
    let mp = mount_point.trim_end_matches('/');
    let p = path.trim_end_matches('/');
    if mp.is_empty() {
        true
    } else {
        p == mp || path.starts_with(&format!("{}/", mp))
    }
}

pub(crate) fn active_mount_device_for_path(
    devices: &[crate::backend::mounts::BlockDevice],
    current_path: &str,
) -> Option<String> {
    if crate::state::is_virtual_location(current_path) || current_path.starts_with("adb://") {
        return None;
    }
    devices
        .iter()
        .filter(|d| d.is_mounted)
        .filter_map(|d| {
            let mp = d.mount_point.as_deref()?;
            if path_matches_mount_prefix(current_path, mp) {
                Some((mp.trim_end_matches('/').len(), d.device.clone()))
            } else {
                None
            }
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, dev)| dev)
}

fn device_sidebar_item(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    dev: &crate::backend::mounts::BlockDevice,
    is_active: bool,
    tx: &std::sync::mpsc::Sender<crate::app::BackendMsg>,
) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    // Eşleşen DriveInfo bul (doluluk oranı için)
    let drive_info = dev.mount_point.as_ref().and_then(|mp| {
        state.sidebar.drives.iter().find(|d| &d.mount_point == mp || &d.device == &dev.device)
    });

    let w = (ui.available_width() - t.spacing.sm * 2.0).max(48.0);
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
            icon(t, "drive")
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

        let right_pad = if dev.is_user_unmountable() { sp.md + 20.0 } else { sp.sm + 6.0 };
        let text_x = rect.min.x + sp.md + 22.0;
        let text_max_w = (rect.right() - right_pad - text_x).max(16.0);

        let name_color = if is_active || dev.is_mounted || resp.hovered() {
            c.text_primary()
        } else if !dev.is_hidden_utility() {
            c.text_primary().linear_multiply(0.92)
        } else {
            c.text_secondary()
        };

        let name_font = FontId::new(t.typography.size_sm, FontFamily::Proportional);
        let fitted_name = truncate_sidebar_text_to_width(ui, &dev.friendly_name(), &name_font, text_max_w);
        ui.painter().text(
            Pos2::new(text_x, rect.min.y + 9.0),
            Align2::LEFT_CENTER,
            &fitted_name,
            name_font,
            name_color,
        );

        // Subtitle (size · fstype · status) — dar ekranda otomatik sadeleşir ve kırpılır
        let fs_str = if dev.fs_type.is_empty() { "?" } else { &dev.fs_type };
        let pretty_sz = dev.pretty_size();
        let sub_text = if dev.is_mounted || text_max_w < 86.0 {
            format!("{} · {}", pretty_sz, fs_str)
        } else if dev.is_hidden_utility() {
            format!("{} · {} · sistem", pretty_sz, fs_str)
        } else {
            format!("{} · {} · bağla", pretty_sz, fs_str)
        };

        let sub_font = FontId::new(9.0, FontFamily::Proportional);
        let fitted_sub = truncate_sidebar_text_to_width(ui, &sub_text, &sub_font, text_max_w);
        ui.painter().text(
            Pos2::new(text_x, rect.min.y + 22.0),
            Align2::LEFT_CENTER,
            &fitted_sub,
            sub_font,
            c.text_secondary(),
        );

        // Usage bar (eğer mounted ise ve drive_info varsa; dar alanda asla taşmaz)
        if let Some(d) = drive_info {
            let bar_y = rect.min.y + 32.0;
            let bar_w = (rect.right() - right_pad - text_x).max(0.0);
            if bar_w >= 14.0 {
                let bar_rect = Rect::from_min_size(
                    Pos2::new(text_x, bar_y),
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

    let w = (ui.available_width() - t.spacing.sm * 2.0).max(48.0);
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

        // Display Name (piksel genişliğine göre taşmadan kırp)
        let adb_text_x = rect.min.x + sp.md + 22.0;
        let adb_max_w = (rect.right() - sp.sm - 6.0 - adb_text_x).max(16.0);
        let display_name = adb_dev.display_name();
        let name_color = if is_active {
            c.text_primary()
        } else if adb_dev.is_authorized {
            c.text_secondary()
        } else {
            c.text_hint()
        };

        let name_font = FontId::new(t.typography.size_sm, FontFamily::Proportional);
        let fitted_name = truncate_sidebar_text_to_width(ui, &display_name, &name_font, adb_max_w);
        ui.painter().text(
            Pos2::new(adb_text_x, rect.min.y + 9.0),
            Align2::LEFT_CENTER,
            &fitted_name,
            name_font,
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

        let sub_font = FontId::new(9.0, FontFamily::Proportional);
        let fitted_sub = truncate_sidebar_text_to_width(ui, &sub_text, &sub_font, adb_max_w);
        ui.painter().text(
            Pos2::new(adb_text_x, rect.min.y + 22.0),
            Align2::LEFT_CENTER,
            &fitted_sub,
            sub_font,
            if adb_dev.is_authorized { c.text_disabled() } else { c.warning() },
        );

        // Usage bar (eğer yetkili ve alan bilgisi varsa; dar alanda taşmaz)
        if has_usage {
            let bar_y = rect.min.y + 32.0;
            let bar_w = adb_max_w.max(0.0);
            if bar_w >= 14.0 {
                let bar_rect = Rect::from_min_size(
                    Pos2::new(adb_text_x, bar_y),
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
    let q_text_x = rect.min.x + sp.md + 22.0;
    let q_max_w = (rect.right() - sp.sm - q_text_x).max(16.0);
    draw_sidebar_text_truncated(
        ui,
        t,
        Pos2::new(q_text_x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(t.typography.size_sm, FontFamily::Proportional),
        if is_drag_over { c.text_primary() } else { c.text_secondary() },
        q_max_w,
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
    let item_comp = &t.components.sidebar_item;
    let w = (ui.available_width() - t.spacing.sm * 2.0).max(48.0);
    let h = t.layout.item_height;
    let item_rad = Rounding::same(item_comp.radius.unwrap_or(s.radius_sm));

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hov_t = super::anim_hover(ui, resp.id.with("sb_row_hov"), resp.hovered());

    if ui.is_rect_visible(rect) {
        let bg = if is_active {
            item_comp.bg_active_color().unwrap_or_else(|| {
                Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), (36.0 + hov_t * 18.0) as u8)
            })
        } else if hov_t > 0.01 {
            item_comp.bg_hover_color().unwrap_or_else(|| {
                Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), (135.0 + hov_t * 85.0) as u8)
            })
        } else if let Some(base_bg) = item_comp.bg_color() {
            base_bg
        } else if !t.assets.sidebar_image.trim().is_empty() {
            Color32::from_rgba_unmultiplied(c.bg_crust().r(), c.bg_crust().g(), c.bg_crust().b(), 145)
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, item_rad, bg);
        if let Some(bc) = item_comp.border_color_val() {
            ui.painter().rect_stroke(rect, item_rad, Stroke::new(item_comp.border_width.unwrap_or(1.0_f32), bc));
        }

        if is_active {
            let bar_h = rect.height() * (0.65 + 0.35 * (1.0 - hov_t * 0.1));
            let bar_top = rect.center().y - bar_h / 2.0;
            ui.painter().rect_filled(
                Rect::from_min_size(Pos2::new(rect.min.x, bar_top), Vec2::new(2.5, bar_h)),
                Rounding::same(1.0),
                item_comp.fg_active_color().unwrap_or_else(|| c.accent()),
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

    #[test]
    fn test_active_mount_longest_prefix_single_highlight() {
        use crate::backend::mounts::BlockDevice;
        let mk = |dev: &str, mp: &str| BlockDevice {
            name: dev.rsplit('/').next().unwrap_or(dev).to_string(),
            device: dev.to_string(),
            size: "100G".into(),
            fs_type: "ext4".into(),
            label: mp.into(),
            model: String::new(),
            part_label: String::new(),
            is_system: mp == "/",
            mount_point: Some(mp.to_string()),
            is_mounted: true,
            is_windows: false,
            uuid: "u".into(),
            is_removable: false,
        };
        let devs = vec![
            mk("/dev/nvme0n1p2", "/"),
            mk("/dev/nvme0n1p3", "/home"),
            mk("/dev/sdb1", "/mnt"),
            mk("/dev/sda1", "/mnt/Depo"),
        ];

        assert_eq!(active_mount_device_for_path(&devs, "/mnt/Depo/projeler/src").as_deref(), Some("/dev/sda1"));
        assert_eq!(active_mount_device_for_path(&devs, "/mnt/Depo").as_deref(), Some("/dev/sda1"));
        // Boundary check: /mnt/Depo2 must match /mnt, NOT /mnt/Depo
        assert_eq!(active_mount_device_for_path(&devs, "/mnt/Depo2/file").as_deref(), Some("/dev/sdb1"));
        assert_eq!(active_mount_device_for_path(&devs, "/home/aiuser/Downloads").as_deref(), Some("/dev/nvme0n1p3"));
        assert_eq!(active_mount_device_for_path(&devs, "/usr/bin").as_deref(), Some("/dev/nvme0n1p2"));
        assert_eq!(active_mount_device_for_path(&devs, "devices://"), None);
        assert_eq!(active_mount_device_for_path(&devs, "adb://dev1/sdcard"), None);
    }
}
