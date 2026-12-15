// src/ui/columns_view.rs
// Miller Columns (ViewMode::Columns, Ctrl+4) — Hiyerarşik çok sütunlu gezinme ve anlık alt klasör / dosya önizleme sütunu

use egui::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::backend::fs_ops::{list_directory, FileEntry};
use crate::state::AppState;
use crate::theme::types::AexTheme;
use super::{file_icon, human_size, icon};

#[derive(Clone)]
struct CachedColDir {
    entries: Arc<Vec<FileEntry>>,
    fetched_at: Instant,
    loading: bool,
    error: Option<String>,
}

static COL_DIR_CACHE: std::sync::LazyLock<Mutex<HashMap<(String, bool), CachedColDir>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

fn get_cached_column_entries(
    ctx: &Context,
    dir_path: &str,
    show_hidden: bool,
) -> (Arc<Vec<FileEntry>>, bool, Option<String>) {
    let key = (dir_path.to_string(), show_hidden);
    let now = Instant::now();

    if let Ok(guard) = COL_DIR_CACHE.lock() {
        if let Some(entry) = guard.get(&key) {
            if entry.loading || now.duration_since(entry.fetched_at) < Duration::from_secs(12) {
                return (entry.entries.clone(), entry.loading, entry.error.clone());
            }
        }
    }

    if let Ok(mut guard) = COL_DIR_CACHE.lock() {
        if let Some(entry) = guard.get(&key) {
            if entry.loading || now.duration_since(entry.fetched_at) < Duration::from_secs(12) {
                return (entry.entries.clone(), entry.loading, entry.error.clone());
            }
        }
        guard.insert(
            key.clone(),
            CachedColDir {
                entries: Arc::new(Vec::new()),
                fetched_at: now,
                loading: true,
                error: None,
            },
        );
    }

    let path_owned = dir_path.to_string();
    let ctx_clone = ctx.clone();
    std::thread::spawn(move || {
        let res = list_directory(path_owned.clone(), show_hidden);
        if let Ok(mut guard) = COL_DIR_CACHE.lock() {
            if guard.len() > 96 {
                guard.clear();
            }
            match res {
                Ok(listing) => {
                    guard.insert(
                        (path_owned, show_hidden),
                        CachedColDir {
                            entries: Arc::new(listing.entries),
                            fetched_at: Instant::now(),
                            loading: false,
                            error: None,
                        },
                    );
                }
                Err(e) => {
                    guard.insert(
                        (path_owned, show_hidden),
                        CachedColDir {
                            entries: Arc::new(Vec::new()),
                            fetched_at: Instant::now(),
                            loading: false,
                            error: Some(e),
                        },
                    );
                }
            }
        }
        ctx_clone.request_repaint();
    });

    (Arc::new(Vec::new()), true, None)
}

pub fn render(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    entries: &[FileEntry],
    pane_tag: &str,
) {
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    let avail_w = ui.available_width().max(320.0);
    let avail_h = ui.available_height().max(200.0);
    let row_h = (28.0 * state.view_scale).clamp(22.0, 44.0);

    // Ata dizinleri hesapla (en fazla 1-2 üst sütun + aktif sütun + sağda alt/önizleme sütunu)
    let cur_path = state.nav.current_path.clone();
    let parent_opt = Path::new(&cur_path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .map(|s| if s.is_empty() { "/".to_string() } else { s });
    let grandparent_opt = parent_opt.as_ref().and_then(|par| {
        if par == "/" {
            None
        } else {
            Path::new(par)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .map(|s| if s.is_empty() { "/".to_string() } else { s })
        }
    });

    let selected_entry: Option<FileEntry> = state
        .selection
        .last_clicked
        .as_ref()
        .and_then(|lp| entries.iter().find(|e| &e.path == lp).cloned())
        .or_else(|| {
            let sel = state.selected_paths();
            sel.first()
                .and_then(|fp| entries.iter().find(|e| &e.path == fp).cloned())
        });

    let mut total_cols = 2; // Aktif + Sağ Inspector/Alt
    if parent_opt.is_some() {
        total_cols += 1;
    }
    if grandparent_opt.is_some() && avail_w >= 860.0 {
        total_cols += 1;
    }

    let col_w = ((avail_w - (total_cols as f32 - 1.0) * 6.0 - 8.0) / total_cols as f32).clamp(170.0, 320.0);
    let mut pending_nav: Option<(String, Option<String>)> = None;

    ScrollArea::horizontal()
        .id_salt(Id::new(format!("miller_cols_h_{}", pane_tag)))
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            let col_box_h = (avail_h - 12.0).max(200.0);
            ui.set_min_height(col_box_h);
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);

                // 1. Büyükbaba sütunu (geniş pencerede)
                if let (Some(ref gp), Some(ref par)) = (&grandparent_opt, &parent_opt) {
                    if avail_w >= 860.0 {
                        if let Some((nav_dir, sel)) = render_async_column(
                            ui,
                            t,
                            gp,
                            Some(par.as_str()),
                            col_w,
                            col_box_h,
                            row_h,
                            state.dir.show_hidden,
                            format!("{}_gp", pane_tag),
                            "Üst Üst Klasör",
                        ) {
                            pending_nav = Some((nav_dir, sel));
                        }
                    }
                }

                // 2. Üst (Parent) sütun
                if let Some(ref par) = parent_opt {
                    if let Some((nav_dir, sel)) = render_async_column(
                        ui,
                        t,
                        par,
                        Some(cur_path.as_str()),
                        col_w,
                        col_box_h,
                        row_h,
                        state.dir.show_hidden,
                        format!("{}_par", pane_tag),
                        "Üst Klasör",
                    ) {
                        pending_nav = Some((nav_dir, sel));
                    }
                }

                // 3. Aktif Dizin Sütunu
                Frame::none()
                    .fill(col_bg(t, true))
                    .stroke(Stroke::new(1.5_f32, c.accent()))
                    .rounding(Rounding::same(s.radius_md))
                    .inner_margin(Margin::symmetric(6.0, 6.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width((col_w - 14.0).max(160.0));
                            ui.set_height((col_box_h - 14.0).max(180.0));

                            let title = Path::new(&cur_path)
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "/".to_string());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{} {}", icon(t, "folder_open"), truncate(&title, 22)))
                                        .color(c.accent())
                                        .size(t.typography.size_xs)
                                        .strong(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("{} öğe", entries.len()))
                                            .color(c.text_hint())
                                            .size(10.0),
                                    );
                                });
                            });
                            ui.add_space(4.0);

                            ScrollArea::vertical()
                                .id_salt(Id::new(format!("miller_cur_{}", pane_tag)).with(&cur_path))
                                .max_height((col_box_h - 46.0).max(130.0))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let mut col_slots: Vec<(String, Rect)> = Vec::with_capacity(entries.len());
                                    for entry in entries {
                                        let is_sel = state.selection.is_selected(&entry.path);
                                        let is_renaming = state.rename_target.as_deref() == Some(&entry.path);
                                        let row_w = ui.available_width().max(120.0);
                                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::click_and_drag());
                                        col_slots.push((entry.path.clone(), rect));
                                        if ui.is_rect_visible(rect) {
                                            draw_column_row(ui, t, entry, rect, is_sel, resp.hovered(), !is_renaming, is_renaming);
                                        }
                                        if is_renaming {
                                            let te_rect = Rect::from_min_max(
                                                Pos2::new(rect.min.x + 26.0, rect.min.y + 2.0),
                                                Pos2::new((rect.max.x - 6.0).max(rect.min.x + 86.0), rect.max.y - 2.0),
                                            );
                                            crate::ui::file_grid::render_inline_rename_edit(
                                                ui,
                                                t,
                                                state,
                                                "col_rename",
                                                pane_tag,
                                                entry,
                                                te_rect,
                                                FontId::new(t.typography.size_xs, FontFamily::Proportional),
                                            );
                                        } else {
                                            if !state.drag.dragging && resp.hovered() {
                                                crate::ui::file_grid::attach_delayed_hover_tooltip(&resp, ui, t, entry, is_sel);
                                            }

                                            if resp.clicked() {
                                                let mods = ui.input(|i| i.modifiers);
                                                if mods.ctrl {
                                                    state.selection.toggle(entry.path.clone());
                                                } else {
                                                    state.selection.select_only(entry.path.clone());
                                                }
                                                state.active_preview_path = Some(entry.path.clone());
                                            }
                                            if resp.double_clicked() {
                                                if entry.is_dir {
                                                    pending_nav = Some((entry.path.clone(), None));
                                                } else {
                                                    let _ = crate::backend::open_with::open_file_smart(&entry.path);
                                                }
                                            }
                                        }
                                        if resp.secondary_clicked() {
                                            if !state.selection.is_selected(&entry.path) {
                                                state.selection.select_only(entry.path.clone());
                                            }
                                            let pos = ui.ctx().pointer_latest_pos().unwrap_or(rect.center());
                                            state.panels.context_menu = Some(crate::state::ContextMenuState {
                                                x: pos.x,
                                                y: pos.y,
                                                target: Some(entry.clone()),
                                            });
                                        }
                                        let press_orig = ui.ctx().input(|i| i.pointer.press_origin());
                                        let drag_orig = press_orig.map_or(false, |p| rect.contains(p));
                                        if super::file_grid::should_begin_item_drag(ui, state, &resp, drag_orig, is_renaming) {
                                            super::file_grid::begin_item_drag(ui, t, state, entry, None);
                                        }
                                        let is_pointer_over = ui.ctx().pointer_interact_pos()
                                            .or_else(|| ui.ctx().pointer_hover_pos())
                                            .or_else(|| ui.ctx().pointer_latest_pos())
                                            .map(|p| rect.contains(p))
                                            .unwrap_or(false);
                                        super::file_grid::handle_folder_drop_target(ui, t, state, entry, rect, s.radius_sm, is_pointer_over);
                                        ui.add_space(2.0);
                                    }
                                    super::file_grid::record_pane_item_slots(ui.ctx(), col_slots);
                                });
                        });
                    });

                // 4. Sağdaki Dinamik Sütun: Seçili Klasör İçeriği veya Dosya Önizleme/Bilgi Kartı
                if let Some(ref sel) = selected_entry {
                    if sel.is_dir {
                        if let Some((nav_dir, sub_sel)) = render_async_column(
                            ui,
                            t,
                            &sel.path,
                            None,
                            col_w,
                            col_box_h,
                            row_h,
                            state.dir.show_hidden,
                            format!("{}_child", pane_tag),
                            "Alt Klasör",
                        ) {
                            pending_nav = Some((nav_dir, sub_sel));
                        }
                    } else {
                        render_file_inspector_column(ui, t, state, sel, col_w.max(200.0), col_box_h);
                    }
                } else {
                    Frame::none()
                        .fill(col_bg(t, false))
                        .stroke(Stroke::new(1.0_f32, c.border()))
                        .rounding(Rounding::same(s.radius_md))
                        .inner_margin(Margin::symmetric(sp.md, sp.md))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width((col_w - 16.0).max(160.0));
                                ui.set_height((col_box_h - sp.md * 2.0 - 4.0).max(140.0));
                                ui.vertical_centered(|ui| {
                                    ui.add_space(40.0);
                                    ui.label(
                                        RichText::new("Önizlemek veya içine geçmek için\nbir dosya veya klasör seçin")
                                            .color(c.text_hint())
                                            .size(t.typography.size_xs),
                                    );
                                });
                            });
                        });
                }
            });
        });

    if let Some((target_dir, sub_select)) = pending_nav {
        state.navigate(target_dir);
        if let Some(sel) = sub_select {
            state.select_paths_and_queue(vec![sel]);
        }
    }
}

fn render_async_column(
    ui: &mut Ui,
    t: &AexTheme,
    dir_path: &str,
    highlight_path: Option<&str>,
    col_w: f32,
    col_h: f32,
    row_h: f32,
    show_hidden: bool,
    col_id: String,
    fallback_label: &str,
) -> Option<(String, Option<String>)> {
    let c = &t.colors;
    let s = &t.shape;
    let (entries, loading, err) = get_cached_column_entries(ui.ctx(), dir_path, show_hidden);
    let mut action: Option<(String, Option<String>)> = None;

    Frame::none()
        .fill(col_bg(t, false))
        .stroke(Stroke::new(1.0_f32, c.border()))
        .rounding(Rounding::same(s.radius_md))
        .inner_margin(Margin::symmetric(6.0, 6.0))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width((col_w - 14.0).max(150.0));
                ui.set_height((col_h - 14.0).max(180.0));

                let title = Path::new(dir_path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| if dir_path == "/" { "/".to_string() } else { fallback_label.to_string() });
                ui.label(
                    RichText::new(format!("{} {}", icon(t, "folder"), truncate(&title, 22)))
                        .color(c.text_secondary())
                        .size(t.typography.size_xs)
                        .strong(),
                );
                ui.add_space(4.0);

                if loading && entries.is_empty() {
                    ui.spinner();
                    return;
                }
                if let Some(ref e) = err {
                    ui.label(RichText::new(truncate(e, 60)).color(c.danger()).size(10.0));
                    return;
                }

                ScrollArea::vertical()
                    .id_salt(Id::new(col_id).with(dir_path))
                    .max_height((col_h - 46.0).max(130.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for entry in entries.iter().take(250) {
                            let is_hl = highlight_path
                                .map(|hp| hp.trim_end_matches('/') == entry.path.trim_end_matches('/'))
                                .unwrap_or(false);
                            let row_w = ui.available_width().max(110.0);
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::click());
                            if ui.is_rect_visible(rect) {
                                draw_column_row(ui, t, entry, rect, is_hl, resp.hovered(), false, false);
                            }
                            if resp.clicked() {
                                if entry.is_dir {
                                    action = Some((entry.path.clone(), None));
                                } else {
                                    action = Some((dir_path.to_string(), Some(entry.path.clone())));
                                }
                            }
                            ui.add_space(2.0);
                        }
                    });
            });
        });

    action
}

fn render_file_inspector_column(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    entry: &FileEntry,
    col_w: f32,
    col_h: f32,
) {
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    Frame::none()
        .fill(col_bg(t, false))
        .stroke(Stroke::new(1.0_f32, c.border()))
        .rounding(Rounding::same(s.radius_md))
        .inner_margin(Margin::symmetric(sp.md, sp.md))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width((col_w - sp.md * 2.0).max(180.0));
                ui.set_height((col_h - sp.md * 2.0 - 4.0).max(160.0));

                ui.vertical_centered(|ui| {
                    ui.add_space(sp.sm);
                    ui.label(
                        RichText::new(file_icon(t, entry))
                            .size(40.0)
                            .color(super::icon_color_for_entry(t, entry)),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&entry.name)
                            .color(c.text_primary())
                            .size(t.typography.size_sm)
                            .strong(),
                    );
                    let ext_type_lbl = if let Some((ref badge_lbl, _)) = super::extension_badge_for_entry(t, &entry.extension) {
                        badge_lbl.clone()
                    } else if entry.extension.is_empty() {
                        "Dosya".to_string()
                    } else {
                        entry.extension.to_uppercase()
                    };
                    ui.label(
                        RichText::new(ext_type_lbl)
                        .color(c.text_hint())
                        .size(10.0),
                    );
                });

                ui.add_space(sp.md);
                ui.separator();
                ui.add_space(sp.sm);

                info_kv(ui, t, "Boyut", &human_size(entry.size));
                info_kv(ui, t, "Değiştirildi", &entry.modified);
                info_kv(ui, t, "İzinler", &entry.permissions);

                if let Some(meta) = crate::backend::file_tags::get_tag(&entry.path) {
                    if meta.starred || meta.color_tag.is_some() {
                        let tag_lbl = match meta.color_tag.as_deref() {
                            Some(col) => crate::backend::file_tags::tag_label_tr(col).to_string(),
                            None => "Yıldızlı".to_string(),
                        };
                        info_kv(ui, t, "Etiket", &tag_lbl);
                    }
                }

                ui.add_space(sp.md);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            Button::new(
                                RichText::new("Aç")
                                    .color(c.text_primary())
                                    .size(t.typography.size_xs)
                                    .strong(),
                            )
                            .fill(c.bg_surface0())
                            .stroke(Stroke::new(1.0_f32, c.accent()))
                            .rounding(Rounding::same(s.radius_sm)),
                        )
                        .clicked()
                    {
                        let _ = crate::backend::open_with::open_file_smart(&entry.path);
                    }

                    if ui
                        .add(
                            Button::new(
                                RichText::new("Hızlı Bakış (Space)")
                                    .color(c.text_primary())
                                    .size(t.typography.size_xs),
                            )
                            .fill(c.bg_surface0())
                            .stroke(Stroke::new(1.0_f32, c.border()))
                            .rounding(Rounding::same(s.radius_sm)),
                        )
                        .clicked()
                    {
                        state.panels.open_quick_look(entry.path.clone());
                    }
                });
            });
        });
}

fn info_kv(ui: &mut Ui, t: &AexTheme, k: &str, v: &str) {
    let c = &t.colors;
    let w = ui.available_width().max(120.0);
    ui.allocate_ui_with_layout(
        Vec2::new(w, 16.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.label(RichText::new(format!("{}:", k)).color(c.text_hint()).size(t.typography.size_xs));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(truncate(v, 18))
                        .color(c.text_secondary())
                        .size(t.typography.size_xs),
                );
            });
        },
    );
    ui.add_space(2.0);
}

fn draw_column_row(
    ui: &mut Ui,
    t: &AexTheme,
    entry: &FileEntry,
    rect: Rect,
    selected: bool,
    hovered: bool,
    show_tag: bool,
    hide_name: bool,
) {
    let c = &t.colors;
    let s = &t.shape;
    let hov_t = super::anim_hover(ui, ui.id().with(("col_row", &entry.path)), hovered);
    if selected {
        let bg = Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), (52.0 + hov_t * 22.0) as u8);
        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), bg);
        ui.painter().rect_stroke(rect, Rounding::same(s.radius_sm), Stroke::new(1.0_f32, c.accent()));
    } else if hov_t > 0.01 {
        let bg = Color32::from_rgba_unmultiplied(c.bg_surface1().r(), c.bg_surface1().g(), c.bg_surface1().b(), (150.0 * hov_t) as u8);
        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), bg);
    }

    let ico = file_icon(t, entry);
    let ico_col = super::icon_color_for_entry(t, entry);
    ui.painter().text(
        Pos2::new(rect.min.x + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        ico,
        FontId::new(14.0, FontFamily::Proportional),
        ico_col,
    );

    if hide_name {
        return;
    }

    let right_reserve = if entry.is_dir { 18.0 } else { 52.0 };
    let max_chars = ((rect.width() - 34.0 - right_reserve) / 7.2).floor().max(6.0) as usize;
    ui.painter().text(
        Pos2::new(rect.min.x + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        truncate(&entry.name, max_chars),
        FontId::new(t.typography.size_xs, FontFamily::Proportional),
        if selected { c.accent() } else { c.text_primary() },
    );

    if entry.is_dir {
        ui.painter().text(
            Pos2::new(rect.max.x - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "›",
            FontId::new(14.0, FontFamily::Proportional),
            if selected { c.accent() } else { c.text_hint() },
        );
    } else {
        ui.painter().text(
            Pos2::new(rect.max.x - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            human_size(entry.size),
            FontId::new(10.0, FontFamily::Monospace),
            c.text_hint(),
        );
    }

    if show_tag {
        super::file_grid::draw_entry_tag_badges(
            ui.painter(),
            t,
            &entry.path,
            Pos2::new((rect.max.x - 68.0).max(rect.min.x + 28.0), rect.center().y - 3.0),
        );
    }
}

fn col_bg(t: &AexTheme, active: bool) -> Color32 {
    let c = &t.colors;
    if t.effects.glass_panels {
        let base = if active { c.bg_surface0() } else { c.bg_mantle() };
        let alpha = if active {
            (t.effects.card_opacity * 215.0) as u8
        } else {
            (t.effects.card_opacity * 175.0) as u8
        };
        Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha)
    } else if active {
        c.bg_surface0()
    } else {
        c.bg_mantle()
    }
}

fn truncate(s: &str, max: usize) -> String {
    if max <= 1 || s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    }
}
