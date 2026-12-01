// src/ui/storage_view.rs
// Depolama Analizi (Treemap), Birebir Yinelenen Dosyalar (Duplicate Finder) ve Temizlik / Boyut Açma Tuval Görünümü

use egui::*;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;

use crate::app::BackendMsg;
use crate::backend::storage_cleaner::{
    analyze_storage_tree, apply_duplicate_keep_policy, execute_cleanup_targets, find_duplicates,
    scan_cleanup_targets, trash_duplicate_paths, CleanupKind, DuplicateGroup, ScanProgress,
    StorageAnalysisResult, StorageAsyncResult, StorageNode,
};
use crate::state::{AppState, StorageTab};
use crate::theme::types::AexTheme;
use super::{human_size, icon};

const DUP_MIN_SIZE_OPTIONS: &[(u64, &str)] = &[
    (1024, ">= 1 KB"),
    (100 * 1024, ">= 100 KB"),
    (1024 * 1024, ">= 1 MB"),
    (10 * 1024 * 1024, ">= 10 MB"),
];

pub fn apply_async_result(state: &mut AppState, msg: StorageAsyncResult) {
    match msg {
        StorageAsyncResult::TreeDone(res) => {
            state.storage_view.tree_scanning = false;
            state.storage_view.tree_progress = None;
            state.storage_view.tree_last_root = Some(res.root_path.clone());
            if res.cancelled {
                state.notify.info("Alan analizi iptal edildi".into());
            }
            state.storage_view.tree_result = Some(res);
        }
        StorageAsyncResult::DuplicatesDone(res) => {
            state.storage_view.dup_scanning = false;
            state.storage_view.dup_progress = None;
            if res.cancelled {
                state.notify.info("Yinelenen taraması iptal edildi".into());
            } else {
                let g_cnt = res.groups.len();
                let waste: u64 = res.groups.iter().map(|g| g.max_reclaimable_bytes()).sum();
                state.notify.success(format!(
                    "Tarama tamamlandı: {} grup, {} potansiyel alan",
                    g_cnt,
                    human_size(waste)
                ));
            }
            state.storage_view.dup_result = Some(res);
        }
        StorageAsyncResult::DuplicatesTrashed {
            removed_paths,
            freed_bytes,
            errors,
        } => {
            state.storage_view.dup_deleting = false;
            if let Some(ref mut dup) = state.storage_view.dup_result {
                let removed_set: std::collections::HashSet<&str> =
                    removed_paths.iter().map(|s| s.as_str()).collect();
                for g in &mut dup.groups {
                    g.files.retain(|f| !removed_set.contains(f.path.as_str()));
                }
                dup.groups.retain(|g| g.files.len() >= 2);
            }
            if !removed_paths.is_empty() {
                state.notify.success(format!(
                    "{} kopya çöp kutusuna taşındı ({} açıldı)",
                    removed_paths.len(),
                    human_size(freed_bytes)
                ));
                state.needs_reload = true;
            }
            if let Some(first_err) = errors.first() {
                state.notify.warning(format!(
                    "{} dosya taşınamadı: {}",
                    errors.len(),
                    first_err
                ));
            }
        }
        StorageAsyncResult::CleanupScanDone(res) => {
            state.storage_view.clean_scanning = false;
            state.storage_view.clean_progress = None;
            state.storage_view.clean_result = Some(res);
        }
        StorageAsyncResult::CleanupExecDone { freed_bytes, errors } => {
            state.storage_view.clean_running = false;
            state.storage_view.clean_result = None;
            if freed_bytes > 0 {
                state.notify.success(format!("Temizlik tamamlandı: {} açıldı", human_size(freed_bytes)));
                state.needs_reload = true;
            } else if errors.is_empty() {
                state.notify.info("Temizlenecek veri bulunamadı".into());
            }
            if let Some(first_err) = errors.first() {
                state.notify.warning(format!("{} hedef temizlenemedi: {}", errors.len(), first_err));
            }
        }
    }
}

pub fn render(ui: &mut Ui, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    if state.storage_view.scope_path.is_empty() {
        state.storage_view.scope_path = state.nav.current_path.clone();
    }

    ui.add_space(sp.md);
    ScrollArea::vertical().id_salt("storage_view_scroll").show(ui, |ui| {
        ui.set_width(ui.available_width() - sp.lg);

        // ── Başlık ve Hızlı Geçiş ─────────────────────────────────────────────
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            ui.label(
                RichText::new(format!("{}  Depolama, Duplicate & Temizlik", icon(t, "disk")))
                    .color(c.text_primary())
                    .size(t.typography.size_lg)
                    .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        Button::new(
                            RichText::new(format!("{} Klasöre Dön", icon(t, "back")))
                                .color(c.text_secondary())
                                .size(t.typography.size_xs),
                        )
                        .fill(card_bg(t, false))
                        .stroke(Stroke::new(1.0, c.border()))
                        .rounding(Rounding::same(s.radius_sm)),
                    )
                    .clicked()
                {
                    state.panels.close();
                }

                if ui
                    .add(
                        Button::new(
                            RichText::new(format!("{} Devices", icon(t, "drive")))
                                .color(c.accent())
                                .size(t.typography.size_xs),
                        )
                        .fill(card_bg(t, false))
                        .stroke(Stroke::new(1.0, c.border()))
                        .rounding(Rounding::same(s.radius_sm)),
                    )
                    .clicked()
                {
                    state.panels.open_devices_view();
                }
            });
        });

        ui.add_space(sp.sm);

        // ── Kapsam (Scope) Çubuğu: Aktif Klasör / Home / / / Diskler ─────────
        render_scope_bar(ui, t, state);
        ui.add_space(sp.sm);

        // ── Üst Sekmeler (Treemap / Yinelenenler / Temizlik) ─────────────────
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            let tabs = [
                (StorageTab::Tree, format!("{} Alan Analizi (Treemap)", icon(t, "chart"))),
                (StorageTab::Duplicates, format!("{} Yinelenen Dosyalar", icon(t, "copy"))),
                (StorageTab::Cleanup, format!("{} Temizlik / Boyut Aç", icon(t, "trash"))),
            ];
            for (tab_id, label) in tabs {
                let active = state.storage_view.tab == tab_id;
                if pill_button(ui, t, active, &label).clicked() {
                    state.storage_view.tab = tab_id;
                }
            }
        });

        ui.add_space(sp.md);

        match state.storage_view.tab {
            StorageTab::Tree => render_tree_tab(ui, t, state, tx),
            StorageTab::Duplicates => render_duplicates_tab(ui, t, state, tx),
            StorageTab::Cleanup => render_cleanup_tab(ui, t, state, tx),
        }

        ui.add_space(sp.xl);
    });
}

fn render_scope_bar(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    ui.horizontal_wrapped(|ui| {
        ui.add_space(sp.md);
        ui.label(
            RichText::new("Kapsam:")
                .color(c.text_hint())
                .size(t.typography.size_xs)
                .strong(),
        );

        let cur_scope = state.storage_view.scope_path.clone();
        if cur_scope != "/" {
            if let Some(parent) = std::path::Path::new(&cur_scope).parent() {
                let parent_str = parent.to_string_lossy().to_string();
                let parent_clean = if parent_str.is_empty() { "/".to_string() } else { parent_str };
                if small_action_btn(ui, t, &format!("{} Üst", icon(t, "up")), false).clicked() {
                    state.storage_view.scope_path = parent_clean;
                    state.storage_view.tree_last_root = None;
                }
            }
        }

        let active_dir = state.nav.current_path.clone();
        if small_action_btn(
            ui,
            t,
            "Aktif Klasör",
            cur_scope == active_dir,
        )
        .on_hover_text(&active_dir)
        .clicked()
        {
            state.storage_view.scope_path = active_dir;
            state.storage_view.tree_last_root = None;
        }

        let home = std::env::var("HOME").unwrap_or_else(|_| "/home".to_string());
        if small_action_btn(ui, t, "Home", cur_scope == home)
            .on_hover_text(&home)
            .clicked()
        {
            state.storage_view.scope_path = home;
            state.storage_view.tree_last_root = None;
        }

        if small_action_btn(ui, t, "/", cur_scope == "/").clicked() {
            state.storage_view.scope_path = "/".to_string();
            state.storage_view.tree_last_root = None;
        }

        let drives = state.sidebar.drives.clone();
        for d in drives.into_iter().take(6) {
            if d.mount_point.is_empty() || d.mount_point == "/" {
                continue;
            }
            let lbl = if d.name.trim().is_empty() {
                d.mount_point.clone()
            } else {
                truncate(&d.name, 18)
            };
            if small_action_btn(ui, t, &lbl, cur_scope == d.mount_point)
                .on_hover_text(&d.mount_point)
                .clicked()
            {
                state.storage_view.scope_path = d.mount_point;
                state.storage_view.tree_last_root = None;
            }
        }

        ui.add_space(sp.xs);
        Frame::none()
            .fill(card_bg(t, false))
            .stroke(Stroke::new(1.0, c.border()))
            .rounding(Rounding::same(s.radius_sm))
            .inner_margin(Margin::symmetric(8.0, 3.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(truncate(&state.storage_view.scope_path, 52))
                        .color(c.text_secondary())
                        .size(t.typography.size_xs)
                        .family(FontFamily::Monospace),
                );
            });
    });
}

// ── Sekme 1: Alan Analizi (Treemap) ───────────────────────────────────────────

fn render_tree_tab(ui: &mut Ui, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let scope = state.storage_view.scope_path.clone();

    // İlk açılışta veya kapsam değiştiğinde henüz tarama yoksa otomatik başlat
    let needs_auto = !state.storage_view.tree_scanning
        && state.storage_view.tree_last_root.as_deref() != Some(scope.as_str());
    if needs_auto {
        start_tree_scan(state, ui.ctx().clone(), tx, scope.clone());
    }

    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        if state.storage_view.tree_scanning {
            if small_action_btn(ui, t, "Taramayı İptal Et", true).clicked() {
                if let Some(ref p) = state.storage_view.tree_progress {
                    p.cancel.store(true, Ordering::Relaxed);
                }
            }
            if let Some(ref p) = state.storage_view.tree_progress {
                let f = p.files_seen.load(Ordering::Relaxed);
                let b = p.bytes_seen.load(Ordering::Relaxed);
                ui.label(
                    RichText::new(format!("Taranıyor... {} dosya · {}", f, human_size(b)))
                        .color(c.accent())
                        .size(t.typography.size_xs),
                );
            }
        } else if small_action_btn(
            ui,
            t,
            &format!("{} Alanı Yeniden Analiz Et", icon(t, "refresh")),
            false,
        )
        .clicked()
        {
            start_tree_scan(state, ui.ctx().clone(), tx, scope);
        }
    });

    ui.add_space(sp.sm);

    let Some(res) = state.storage_view.tree_result.clone() else {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            ui.spinner();
            ui.label(RichText::new("Klasör boyutları hesaplanıyor...").color(c.text_hint()));
        });
        return;
    };

    // Özet kartı
    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        Frame::none()
            .fill(card_bg(t, false))
            .stroke(Stroke::new(1.0, c.border()))
            .rounding(Rounding::same(s.radius_md))
            .inner_margin(Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Toplam Boyut: {}", human_size(res.total_bytes)))
                            .color(c.text_primary())
                            .size(t.typography.size_sm)
                            .strong(),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{} dosya · {} alt öğe", res.total_files, res.children.len()))
                            .color(c.text_secondary())
                            .size(t.typography.size_xs),
                    );
                });
            });
    });

    ui.add_space(sp.sm);

    // Görsel Orantılı Treemap
    let treemap_w = (ui.available_width() - sp.md * 2.0).max(260.0);
    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        if let Some(clicked_node) = render_treemap_canvas(ui, t, &res, treemap_w, 210.0) {
            if clicked_node.is_dir {
                state.storage_view.scope_path = clicked_node.path.clone();
                state.storage_view.tree_last_root = None;
                start_tree_scan(state, ui.ctx().clone(), tx, clicked_node.path);
            } else {
                reveal_in_files(state, &clicked_node.path);
            }
        }
    });

    ui.add_space(sp.md);

    // Alt tablo: Sol = Alt Öğe Dağılımı | Sağ = En Büyük 25 Dosya
    let half_w = ((treemap_w - sp.md) / 2.0).max(220.0);
    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        // Sol: Alt klasörler/dosyalar
        ui.vertical(|ui| {
            ui.set_width(half_w);
            ui.label(
                RichText::new("Alt Öğe Dağılımı (Tıkla → Derine İn)")
                    .color(c.text_hint())
                    .size(t.typography.size_xs)
                    .strong(),
            );
            ui.add_space(sp.xs);
            for (idx, child) in res.children.iter().take(24).enumerate() {
                let col = palette_color(t, idx);
                let pct = (child.fraction * 100.0).clamp(0.0, 100.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(half_w, 34.0), Sense::click());
                if ui.is_rect_visible(rect) {
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(s.radius_sm),
                        card_bg(t, resp.hovered()),
                    );
                    let bar_w = (rect.width() * child.fraction).clamp(2.0, rect.width());
                    let bar_rect = Rect::from_min_size(
                        Pos2::new(rect.min.x, rect.max.y - 3.0),
                        Vec2::new(bar_w, 3.0),
                    );
                    ui.painter().rect_filled(bar_rect, Rounding::same(1.5), col);

                    let ico = if child.is_dir { icon(t, "folder") } else { icon(t, "file") };
                    ui.painter().text(
                        Pos2::new(rect.min.x + 8.0, rect.center().y - 1.5),
                        Align2::LEFT_CENTER,
                        format!("{} {}", ico, truncate(&child.name, 26)),
                        FontId::new(t.typography.size_xs, FontFamily::Proportional),
                        c.text_primary(),
                    );
                    ui.painter().text(
                        Pos2::new(rect.max.x - 8.0, rect.center().y - 1.5),
                        Align2::RIGHT_CENTER,
                        format!("{} ({:.1}%)", human_size(child.bytes), pct),
                        FontId::new(t.typography.size_xs, FontFamily::Monospace),
                        c.text_secondary(),
                    );
                }
                if resp.clicked() {
                    if child.is_dir {
                        state.storage_view.scope_path = child.path.clone();
                        state.storage_view.tree_last_root = None;
                        start_tree_scan(state, ui.ctx().clone(), tx, child.path.clone());
                    } else {
                        reveal_in_files(state, &child.path);
                    }
                }
                if resp.secondary_clicked() {
                    state.panels.close();
                    state.navigate(child.path.clone());
                }
                ui.add_space(3.0);
            }
        });

        ui.add_space(sp.md);

        // Sağ: En Büyük 25 Dosya
        ui.vertical(|ui| {
            ui.set_width(half_w);
            ui.label(
                RichText::new("En Büyük 25 Dosya (Tıkla → Dosyayı Göster)")
                    .color(c.text_hint())
                    .size(t.typography.size_xs)
                    .strong(),
            );
            ui.add_space(sp.xs);
            for (rank, lf) in res.largest_files.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(half_w, 34.0), Sense::click());
                if ui.is_rect_visible(rect) {
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(s.radius_sm),
                        card_bg(t, resp.hovered()),
                    );
                    ui.painter().text(
                        Pos2::new(rect.min.x + 8.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        format!("#{}  {}", rank + 1, truncate(&lf.name, 26)),
                        FontId::new(t.typography.size_xs, FontFamily::Proportional),
                        c.text_primary(),
                    );
                    ui.painter().text(
                        Pos2::new(rect.max.x - 8.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        human_size(lf.bytes),
                        FontId::new(t.typography.size_xs, FontFamily::Monospace),
                        c.accent(),
                    );
                }
                let clicked = resp.clicked();
                resp.on_hover_text(&lf.path);
                if clicked {
                    reveal_in_files(state, &lf.path);
                }
                ui.add_space(3.0);
            }
        });
    });
}

fn render_treemap_canvas(
    ui: &mut Ui,
    t: &AexTheme,
    res: &StorageAnalysisResult,
    width: f32,
    height: f32,
) -> Option<StorageNode> {
    let c = &t.colors;
    let s = &t.shape;
    let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    ui.painter().rect_filled(outer_rect, Rounding::same(s.radius_md), card_bg(t, false));
    ui.painter().rect_stroke(outer_rect, Rounding::same(s.radius_md), Stroke::new(1.0, c.border()));

    if res.children.is_empty() || res.total_bytes == 0 {
        ui.painter().text(
            outer_rect.center(),
            Align2::CENTER_CENTER,
            "Bu klasör boş veya erişilebilen dosya yok",
            FontId::new(t.typography.size_sm, FontFamily::Proportional),
            c.text_hint(),
        );
        return None;
    }

    // Top 14 öğeyi ve kalanlar için özet kutuyu bölüştür
    let inner = outer_rect.shrink(4.0);
    let max_tiles = 14;
    let mut tiles: Vec<(StorageNode, Color32)> = Vec::new();
    let mut other_bytes = 0u64;
    for (idx, ch) in res.children.iter().enumerate() {
        if idx < max_tiles && ch.bytes > 0 {
            tiles.push((ch.clone(), palette_color(t, idx)));
        } else {
            other_bytes = other_bytes.saturating_add(ch.bytes);
        }
    }
    if other_bytes > 0 {
        tiles.push((
            StorageNode {
                name: "Diğerleri".into(),
                path: res.root_path.clone(),
                is_dir: true,
                bytes: other_bytes,
                file_count: 0,
                fraction: other_bytes as f32 / res.total_bytes.max(1) as f32,
            },
            c.bg_surface1(),
        ));
    }

    // İki katmanlı orantılı dilimleme (büyük öğeler sol/üst blokta net okunur)
    let total_tile_bytes: f64 = tiles.iter().map(|(n, _)| n.bytes as f64).sum::<f64>().max(1.0);
    let split_idx = if tiles.len() > 5 { (tiles.len() / 2).max(2) } else { tiles.len() };
    let top_bytes: f64 = tiles[..split_idx].iter().map(|(n, _)| n.bytes as f64).sum();
    let top_ratio = (top_bytes / total_tile_bytes).clamp(0.32, 1.0) as f32;

    let top_rect = if split_idx < tiles.len() {
        Rect::from_min_size(inner.min, Vec2::new(inner.width(), inner.height() * top_ratio - 2.0))
    } else {
        inner
    };
    let bot_rect = Rect::from_min_max(
        Pos2::new(inner.min.x, top_rect.max.y + 4.0),
        inner.max,
    );

    let mut clicked_node = None;
    if let Some(n) = paint_treemap_strip(ui, t, &tiles[..split_idx], top_rect, true) {
        clicked_node = Some(n);
    }
    if split_idx < tiles.len() && bot_rect.height() > 16.0 {
        if let Some(n) = paint_treemap_strip(ui, t, &tiles[split_idx..], bot_rect, false) {
            clicked_node = Some(n);
        }
    }
    clicked_node
}

fn paint_treemap_strip(
    ui: &mut Ui,
    t: &AexTheme,
    slice: &[(StorageNode, Color32)],
    area: Rect,
    allow_vertical_stack: bool,
) -> Option<StorageNode> {
    let sum: f64 = slice.iter().map(|(n, _)| n.bytes as f64).sum::<f64>().max(1.0);
    let mut cursor_x = area.min.x;
    let mut clicked = None;

    for (idx, (node, base_col)) in slice.iter().enumerate() {
        let is_last = idx + 1 == slice.len();
        let w = if is_last {
            (area.max.x - cursor_x).max(4.0)
        } else {
            ((node.bytes as f64 / sum) as f32 * area.width() - 2.0).max(10.0)
        };
        let tile_rect = Rect::from_min_size(
            Pos2::new(cursor_x, area.min.y),
            Vec2::new(w.min((area.max.x - cursor_x).max(2.0)), area.height()),
        );
        cursor_x = tile_rect.max.x + 2.0;

        let resp = ui.interact(tile_rect, ui.id().with(("tm", &node.path, allow_vertical_stack, idx)), Sense::click());
        let alpha = if resp.hovered() { 235 } else { 190 };
        let fill = Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), alpha);
        ui.painter().rect_filled(tile_rect, Rounding::same(4.0), fill);
        if resp.hovered() {
            ui.painter().rect_stroke(tile_rect, Rounding::same(4.0), Stroke::new(1.5, Color32::WHITE));
        }

        if tile_rect.width() >= 58.0 && tile_rect.height() >= 30.0 {
            let max_chars = ((tile_rect.width() - 12.0) / 7.0).floor().max(4.0) as usize;
            let text_col = readable_on(*base_col);
            ui.painter().text(
                tile_rect.min + Vec2::new(6.0, 6.0),
                Align2::LEFT_TOP,
                truncate(&node.name, max_chars),
                FontId::new(t.typography.size_xs, FontFamily::Proportional),
                text_col,
            );
            if tile_rect.height() >= 46.0 {
                ui.painter().text(
                    tile_rect.min + Vec2::new(6.0, 22.0),
                    Align2::LEFT_TOP,
                    human_size(node.bytes),
                    FontId::new((t.typography.size_xs - 1.0).max(10.0), FontFamily::Monospace),
                    text_col,
                );
            }
        }

        let was_clicked = resp.clicked();
        resp.on_hover_text(format!(
            "{}\nBoyut: {} ({:.1}%)",
            node.path,
            human_size(node.bytes),
            node.fraction * 100.0
        ));
        if was_clicked && node.name != "Diğerleri" {
            clicked = Some(node.clone());
        }
    }
    clicked
}

// ── Sekme 2: Yinelenen Dosyalar (Duplicate Finder) ────────────────────────────

fn render_duplicates_tab(ui: &mut Ui, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let scope = state.storage_view.scope_path.clone();

    ui.horizontal_wrapped(|ui| {
        ui.add_space(sp.md);
        ui.label(RichText::new("Min Boyut:").color(c.text_hint()).size(t.typography.size_xs));
        for (idx, &(_, lbl)) in DUP_MIN_SIZE_OPTIONS.iter().enumerate() {
            if small_action_btn(ui, t, lbl, state.storage_view.dup_min_size_idx == idx).clicked() {
                state.storage_view.dup_min_size_idx = idx;
            }
        }

        ui.add_space(sp.sm);
        if state.storage_view.dup_scanning {
            if small_action_btn(ui, t, "İptal Et", true).clicked() {
                if let Some(ref p) = state.storage_view.dup_progress {
                    p.cancel.store(true, Ordering::Relaxed);
                }
            }
            if let Some(ref p) = state.storage_view.dup_progress {
                let f = p.files_seen.load(Ordering::Relaxed);
                ui.label(
                    RichText::new(format!("{} dosya incelendi...", f))
                        .color(c.accent())
                        .size(t.typography.size_xs),
                );
            }
        } else {
            let min_b = DUP_MIN_SIZE_OPTIONS
                .get(state.storage_view.dup_min_size_idx)
                .map(|x| x.0)
                .unwrap_or(100 * 1024);
            if small_action_btn(
                ui,
                t,
                &format!("{} Yinelenenleri Tara (Sıfır Yanlış-Pozitif)", icon(t, "search")),
                true,
            )
            .clicked()
            {
                start_dup_scan(state, ui.ctx().clone(), tx, scope, min_b);
            }
        }
    });

    ui.add_space(sp.sm);

    let (group_count, total_waste, selected_to_trash) = {
        let Some(ref dup_res) = state.storage_view.dup_result else {
            ui.horizontal(|ui| {
                ui.add_space(sp.md);
                ui.label(
                    RichText::new(
                        "Boyut + Örnek Parmak İzi + Bayt-Bayt Karşılaştırma ile birebir aynı dosyaları güvenle bulun.",
                    )
                    .color(c.text_hint())
                    .size(t.typography.size_sm),
                );
            });
            return;
        };

        let mut selected = Vec::new();
        let mut waste = 0u64;
        for g in &dup_res.groups {
            waste = waste.saturating_add(g.max_reclaimable_bytes());
            for f in &g.files {
                if f.selected {
                    selected.push((f.path.clone(), g.file_size));
                }
            }
        }
        (dup_res.groups.len(), waste, selected)
    };
    let selected_bytes: u64 = selected_to_trash.iter().map(|(_, sz)| *sz).sum();

    let mut policy_to_apply: Option<&'static str> = None;
    let mut clear_sel = false;
    let mut launch_trash = false;

    ui.horizontal_wrapped(|ui| {
        ui.add_space(sp.md);
        ui.label(
            RichText::new(format!(
                "{} grup · Maks. kazanım: {}",
                group_count,
                human_size(total_waste)
            ))
            .color(c.text_primary())
            .size(t.typography.size_sm)
            .strong(),
        );
        ui.separator();

        if small_action_btn(ui, t, "En Yeniyi Koru", false).clicked() {
            policy_to_apply = Some("newest");
        }
        if small_action_btn(ui, t, "En Eskiyi Koru", false).clicked() {
            policy_to_apply = Some("oldest");
        }
        if small_action_btn(ui, t, "En Kısa Yolu Koru", false).clicked() {
            policy_to_apply = Some("shortest");
        }
        if small_action_btn(ui, t, "Seçimi Temizle", false).clicked() {
            clear_sel = true;
        }

        ui.add_sized(
            [170.0, 24.0],
            TextEdit::singleline(&mut state.storage_view.dup_filter_text)
                .hint_text("Ad/yol filtrele..."),
        );

        let can_trash = !selected_to_trash.is_empty() && !state.storage_view.dup_deleting;
        let trash_lbl = if state.storage_view.dup_deleting {
            "Çöpe Taşınıyor...".to_string()
        } else {
            format!(
                "{} Seçilileri Çöpe Taşı ({} · {})",
                icon(t, "trash"),
                selected_to_trash.len(),
                human_size(selected_bytes)
            )
        };
        if ui
            .add_enabled(
                can_trash,
                Button::new(RichText::new(trash_lbl).color(Color32::WHITE).size(t.typography.size_xs).strong())
                    .fill(if can_trash { c.danger() } else { c.bg_surface1() })
                    .rounding(Rounding::same(s.radius_sm)),
            )
            .clicked()
        {
            launch_trash = true;
        }
    });

    if let Some(mode) = policy_to_apply {
        if let Some(ref mut dup) = state.storage_view.dup_result {
            apply_duplicate_keep_policy(&mut dup.groups, mode);
        }
    }
    if clear_sel {
        if let Some(ref mut dup) = state.storage_view.dup_result {
            for g in &mut dup.groups {
                for f in &mut g.files {
                    f.selected = false;
                }
            }
        }
    }
    if launch_trash {
        start_trash_duplicates(state, ui.ctx().clone(), tx, selected_to_trash);
    }

    ui.add_space(sp.sm);

    if group_count == 0 {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            ui.label(RichText::new("Bu kapsamda yinelenen dosya bulunamadı!").color(c.success()));
        });
        return;
    }

    let filter_q = state.storage_view.dup_filter_text.trim().to_lowercase();
    let mut reveal_path: Option<String> = None;

    if let Some(ref mut dup_mut) = state.storage_view.dup_result {
        for (g_idx, group) in dup_mut.groups.iter_mut().enumerate() {
            if !filter_q.is_empty()
                && !group.files.iter().any(|f| f.path.to_lowercase().contains(&filter_q))
            {
                continue;
            }
            if let Some(p) = render_duplicate_group_card(ui, t, g_idx, group) {
                reveal_path = Some(p);
            }
            ui.add_space(sp.xs);
        }
    }

    if let Some(p) = reveal_path {
        reveal_in_files(state, &p);
    }
}

fn render_duplicate_group_card(
    ui: &mut Ui,
    t: &AexTheme,
    g_idx: usize,
    group: &mut DuplicateGroup,
) -> Option<String> {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let mut reveal_path = None;
    let all_checked = group.files.iter().all(|f| f.selected);

    let outer_avail = ui.available_width();
    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        Frame::none()
            .fill(card_bg(t, false))
            .stroke(Stroke::new(
                1.0,
                if all_checked { c.danger() } else { c.border() },
            ))
            .rounding(Rounding::same(s.radius_md))
            .inner_margin(Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width((outer_avail - sp.md * 2.0 - 28.0).max(260.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Grup #{} · Tek dosya: {} · {} kopya · Seçili kazanç: {}",
                                g_idx + 1,
                                human_size(group.file_size),
                                group.files.len(),
                                human_size(group.reclaimable_bytes())
                            ))
                            .color(c.text_primary())
                            .size(t.typography.size_xs)
                            .strong(),
                        );
                        if all_checked {
                            ui.label(
                                RichText::new("Dikkat: Tüm kopyalar seçili!")
                                    .color(c.danger())
                                    .size(t.typography.size_xs)
                                    .strong(),
                            );
                        }
                    });
                    ui.add_space(4.0);

                    for item in &mut group.files {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut item.selected, "");
                            let status_badge = if item.selected {
                                RichText::new("[ÇÖPE]").color(c.danger()).size(10.0).strong()
                            } else {
                                RichText::new("[KORU]").color(c.success()).size(10.0).strong()
                            };
                            ui.label(status_badge);
                            ui.label(
                                RichText::new(truncate(&item.path, 62))
                                    .color(if item.selected { c.text_secondary() } else { c.text_primary() })
                                    .size(t.typography.size_xs)
                                    .family(FontFamily::Monospace),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if small_action_btn(ui, t, "Göster", false).clicked() {
                                    reveal_path = Some(item.path.clone());
                                }
                            });
                        });
                    }
                });
            });
    });

    reveal_path
}

// ── Sekme 3: Temizlik / Boyut Aç ──────────────────────────────────────────────

fn render_cleanup_tab(ui: &mut Ui, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let scope = state.storage_view.scope_path.clone();

    if !state.storage_view.clean_scanning
        && state.storage_view.clean_result.is_none()
        && !state.storage_view.clean_running
    {
        start_clean_scan(state, ui.ctx().clone(), tx, scope.clone());
    }

    ui.horizontal_wrapped(|ui| {
        ui.add_space(sp.md);
        if state.storage_view.clean_scanning {
            if small_action_btn(ui, t, "Taramayı İptal Et", true).clicked() {
                if let Some(ref p) = state.storage_view.clean_progress {
                    p.cancel.store(true, Ordering::Relaxed);
                }
            }
            ui.spinner();
            ui.label(RichText::new("Temizlenebilir hedefler taranıyor...").color(c.accent()));
        } else if small_action_btn(
            ui,
            t,
            &format!("{} Yeniden Tara", icon(t, "refresh")),
            false,
        )
        .clicked()
        {
            start_clean_scan(state, ui.ctx().clone(), tx, scope);
        }

        if let Some(ref mut clean_res) = state.storage_view.clean_result {
            if small_action_btn(ui, t, "Güvenli Önerilenler (Çöp + Thumbnail)", false).clicked() {
                for tgt in &mut clean_res.targets {
                    tgt.selected = matches!(tgt.kind, CleanupKind::Trash | CleanupKind::Thumbnails);
                }
            }
            if small_action_btn(ui, t, "Tümünü Seç", false).clicked() {
                for tgt in &mut clean_res.targets {
                    tgt.selected = true;
                }
            }
            if small_action_btn(ui, t, "Hiçbiri", false).clicked() {
                for tgt in &mut clean_res.targets {
                    tgt.selected = false;
                }
            }
        }
    });

    ui.add_space(sp.sm);

    let Some(ref mut clean_res) = state.storage_view.clean_result else {
        return;
    };

    if clean_res.targets.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            ui.label(RichText::new("Temizlenecek büyük önbellek, çöp veya build artığı bulunamadı!").color(c.success()));
        });
        return;
    }

    let selected_targets: Vec<_> = clean_res.targets.iter().filter(|tgt| tgt.selected).cloned().collect();
    let total_reclaim: u64 = selected_targets.iter().map(|tgt| tgt.bytes).sum();

    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        let can_clean = !selected_targets.is_empty() && !state.storage_view.clean_running;
        let btn_txt = if state.storage_view.clean_running {
            "Temizleniyor...".to_string()
        } else {
            format!(
                "{} Seçili {} Hedefi Temizle ({} Kazanılacak)",
                icon(t, "trash"),
                selected_targets.len(),
                human_size(total_reclaim)
            )
        };
        if ui
            .add_enabled(
                can_clean,
                Button::new(RichText::new(btn_txt).color(Color32::WHITE).size(t.typography.size_sm).strong())
                    .fill(if can_clean { c.danger() } else { c.bg_surface1() })
                    .rounding(Rounding::same(s.radius_md)),
            )
            .clicked()
        {
            start_clean_exec(state, ui.ctx().clone(), tx, selected_targets);
        }
    });

    ui.add_space(sp.sm);

    let mut nav_target: Option<String> = None;
    let outer_avail = ui.available_width();
    if let Some(ref mut clean_mut) = state.storage_view.clean_result {
        for tgt in &mut clean_mut.targets {
            ui.horizontal(|ui| {
                ui.add_space(sp.md);
                Frame::none()
                    .fill(card_bg(t, false))
                    .stroke(Stroke::new(1.0, if tgt.selected { c.accent() } else { c.border() }))
                    .rounding(Rounding::same(s.radius_md))
                    .inner_margin(Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width((outer_avail - sp.md * 2.0 - 28.0).max(260.0));
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut tgt.selected, "");
                                let kind_ico = match tgt.kind {
                                    CleanupKind::Trash => icon(t, "trash"),
                                    CleanupKind::Thumbnails => icon(t, "image"),
                                    CleanupKind::UserCacheDir => icon(t, "folder"),
                                    CleanupKind::DevBuildArtifact => icon(t, "code"),
                                    CleanupKind::PacmanCache => icon(t, "archive"),
                                };
                                ui.label(
                                    RichText::new(format!("{}  {}", kind_ico, tgt.label))
                                        .color(c.text_primary())
                                        .size(t.typography.size_sm)
                                        .strong(),
                                );
                                if tgt.needs_root {
                                    ui.label(
                                        RichText::new("ROOT").color(c.warning()).size(10.0).strong(),
                                    );
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if !tgt.path.is_empty() && small_action_btn(ui, t, "Klasöre Git", false).clicked() {
                                        nav_target = Some(tgt.path.clone());
                                    }
                                    ui.label(
                                        RichText::new(human_size(tgt.bytes))
                                            .color(c.accent())
                                            .size(t.typography.size_sm)
                                            .family(FontFamily::Monospace)
                                            .strong(),
                                    );
                                    ui.label(
                                        RichText::new(format!("({} öğe)", tgt.item_count))
                                            .color(c.text_hint())
                                            .size(t.typography.size_xs),
                                    );
                                });
                            });
                            if !tgt.subtitle.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.add_space(26.0);
                                    ui.label(
                                        RichText::new(&tgt.subtitle)
                                            .color(c.text_secondary())
                                            .size(t.typography.size_xs),
                                    );
                                });
                            }
                        });
                    });
            });
            ui.add_space(sp.xs);
        }
    }

    if let Some(dir) = nav_target {
        state.panels.close();
        state.navigate(dir);
    }
}

// ── Arka Plan İşlem Başlatıcıları ──────────────────────────────────────────────

fn start_tree_scan(state: &mut AppState, ctx: Context, tx: &Sender<BackendMsg>, scope: String) {
    if let Some(ref prev) = state.storage_view.tree_progress {
        prev.cancel.store(true, Ordering::Relaxed);
    }
    let prog = ScanProgress::new();
    state.storage_view.tree_progress = Some(prog.clone());
    state.storage_view.tree_scanning = true;
    state.storage_view.tree_last_root = Some(scope.clone());
    let tx = tx.clone();
    std::thread::spawn(move || {
        let res = analyze_storage_tree(&scope, &prog);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::TreeDone(res)));
        ctx.request_repaint();
    });
}

fn start_dup_scan(
    state: &mut AppState,
    ctx: Context,
    tx: &Sender<BackendMsg>,
    scope: String,
    min_bytes: u64,
) {
    if let Some(ref prev) = state.storage_view.dup_progress {
        prev.cancel.store(true, Ordering::Relaxed);
    }
    let prog = ScanProgress::new();
    state.storage_view.dup_progress = Some(prog.clone());
    state.storage_view.dup_scanning = true;
    let tx = tx.clone();
    std::thread::spawn(move || {
        let res = find_duplicates(&scope, min_bytes, &prog);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::DuplicatesDone(res)));
        ctx.request_repaint();
    });
}

fn start_trash_duplicates(
    state: &mut AppState,
    ctx: Context,
    tx: &Sender<BackendMsg>,
    items: Vec<(String, u64)>,
) {
    state.storage_view.dup_deleting = true;
    let tx = tx.clone();
    std::thread::spawn(move || {
        let (removed_paths, freed_bytes, errors) = trash_duplicate_paths(&items);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::DuplicatesTrashed {
            removed_paths,
            freed_bytes,
            errors,
        }));
        ctx.request_repaint();
    });
}

fn start_clean_scan(state: &mut AppState, ctx: Context, tx: &Sender<BackendMsg>, scope: String) {
    if let Some(ref prev) = state.storage_view.clean_progress {
        prev.cancel.store(true, Ordering::Relaxed);
    }
    let prog = ScanProgress::new();
    state.storage_view.clean_progress = Some(prog.clone());
    state.storage_view.clean_scanning = true;
    let tx = tx.clone();
    std::thread::spawn(move || {
        let res = scan_cleanup_targets(&scope, &prog);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::CleanupScanDone(res)));
        ctx.request_repaint();
    });
}

fn start_clean_exec(
    state: &mut AppState,
    ctx: Context,
    tx: &Sender<BackendMsg>,
    targets: Vec<crate::backend::storage_cleaner::CleanupTarget>,
) {
    state.storage_view.clean_running = true;
    let tx = tx.clone();
    std::thread::spawn(move || {
        let (freed_bytes, errors) = execute_cleanup_targets(&targets);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::CleanupExecDone {
            freed_bytes,
            errors,
        }));
        ctx.request_repaint();
    });
}

// ── Yardımcı Fonksiyonlar ────────────────────────────────────────────────────

fn reveal_in_files(state: &mut AppState, file_path: &str) {
    let p = std::path::Path::new(file_path);
    let parent = p
        .parent()
        .map(|d| d.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/".to_string());
    state.panels.close();
    state.navigate(parent);
    state.select_paths_and_queue(vec![file_path.to_string()]);
}

fn card_bg(t: &AexTheme, hovered: bool) -> Color32 {
    let c = &t.colors;
    if t.effects.glass_panels {
        let base = if hovered { c.bg_surface1() } else { c.bg_surface0() };
        let alpha = if hovered {
            (t.effects.card_opacity * 240.0) as u8
        } else {
            (t.effects.card_opacity * 185.0) as u8
        };
        Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha)
    } else if hovered {
        c.bg_surface0()
    } else {
        c.bg_mantle()
    }
}

fn pill_button(ui: &mut Ui, t: &AexTheme, active: bool, label: &str) -> Response {
    let c = &t.colors;
    let s = &t.shape;
    ui.add(
        Button::new(
            RichText::new(label)
                .color(if active { readable_on(c.accent()) } else { c.text_secondary() })
                .size(t.typography.size_sm)
                .strong(),
        )
        .fill(if active { c.accent() } else { card_bg(t, false) })
        .stroke(Stroke::new(1.0, if active { c.accent() } else { c.border() }))
        .rounding(Rounding::same(s.radius_md))
        .min_size(Vec2::new(0.0, 30.0)),
    )
}

fn small_action_btn(ui: &mut Ui, t: &AexTheme, label: &str, active: bool) -> Response {
    let c = &t.colors;
    let s = &t.shape;
    ui.add(
        Button::new(
            RichText::new(label)
                .color(if active { readable_on(c.accent()) } else { c.text_secondary() })
                .size(t.typography.size_xs)
                .strong(),
        )
        .fill(if active { c.accent() } else { card_bg(t, false) })
        .stroke(Stroke::new(1.0, if active { c.accent() } else { c.border() }))
        .rounding(Rounding::same(s.radius_sm)),
    )
}

fn palette_color(t: &AexTheme, idx: usize) -> Color32 {
    let c = &t.colors;
    let list = [
        c.accent(),
        c.info(),
        c.tag_color_by_name("blue"),
        c.tag_color_by_name("purple"),
        c.tag_color_by_name("pink"),
        c.tag_color_by_name("amber"),
        c.success(),
        c.tag_color_by_name("red"),
    ];
    list[idx % list.len()]
}

fn readable_on(bg: Color32) -> Color32 {
    let lum = 0.2126 * (bg.r() as f32) + 0.7152 * (bg.g() as f32) + 0.0722 * (bg.b() as f32);
    if lum > 155.0 {
        Color32::from_rgb(20, 22, 30)
    } else {
        Color32::from_rgb(245, 245, 252)
    }
}

fn truncate(s: &str, max: usize) -> String {
    if max <= 1 || s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    }
}
