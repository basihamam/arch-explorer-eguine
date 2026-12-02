// ─────────────────────────────────────────────────────────────────────────────

use egui::*;
use crate::theme::types::AexTheme;
use crate::state::AppState;
use super::human_size;

pub fn render_bottom_panel(ctx: &Context, t: &AexTheme, state: &mut AppState) {
    render_bottom_panel_tagged(ctx, t, state, "win_root");
}

pub fn render_bottom_panel_tagged(ctx: &Context, t: &AexTheme, state: &mut AppState, window_tag: &str) {
    let c = &t.colors;
    let sp = &t.spacing;
    let h = t.layout.statusbar_height.max(24.0);

    let panel_fill = if t.effects.glass_panels {
        Color32::from_rgba_unmultiplied(
            c.bg_mantle().r(),
            c.bg_mantle().g(),
            c.bg_mantle().b(),
            (t.effects.panel_opacity * 255.0) as u8,
        )
    } else {
        c.bg_mantle()
    };

    egui::TopBottomPanel::bottom(format!("app_status_bar_{}", window_tag))
        .exact_height(h)
        .resizable(false)
        .frame(egui::Frame {
            fill: panel_fill,
            stroke: Stroke::new(1.0_f32, c.border()),
            inner_margin: Margin::symmetric(sp.md, 0.0),
            ..Default::default()
        })
        .show(ctx, |ui| {
            render_content(ui, t, state);
        });
}

fn render_content(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let bar_rect = ui.max_rect();

    // ── En son gerçekleştirilen eylem ve ilgili öğe (Merkez Göstergesi) ────
    let action_text = if state.drag.dragging && !state.drag.sources.is_empty() {
        let first_name = std::path::Path::new(&state.drag.sources[0])
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| state.drag.sources[0].clone());
        let mode = if state.drag.copy_mode { "Kopyalanıyor" } else { "Sürükleniyor" };
        if state.drag.sources.len() == 1 {
            format!("{}: {}", mode, first_name)
        } else {
            format!("{}: {} (+{} öğe)", mode, first_name, state.drag.sources.len() - 1)
        }
    } else if let Some(ref act) = state.last_action {
        act.clone()
    } else if state.selection.count() > 0 {
        let sel_paths = state.selected_paths();
        if !sel_paths.is_empty() {
            let first_name = std::path::Path::new(&sel_paths[0])
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| sel_paths[0].clone());
            if sel_paths.len() == 1 {
                format!("Seçildi: {}", first_name)
            } else {
                format!("Seçildi: {} (+{} öğe)", first_name, sel_paths.len() - 1)
            }
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    if !action_text.is_empty() {
        let max_chars = 50;
        let display_text = if action_text.chars().count() > max_chars {
            let truncated: String = action_text.chars().take(max_chars - 3).collect();
            format!("{}...", truncated)
        } else {
            action_text
        };

        let font_id = FontId::new(t.typography.size_xs, FontFamily::Proportional);
        let text_color = if state.drag.dragging { c.accent() } else { c.text_primary() };

        // Arka plan kutusu tamamen kaldırıldı; metin doğrudan merkezde temizce süzülüyor
        ui.painter().text(
            bar_rect.center(),
            Align2::CENTER_CENTER,
            display_text,
            font_id,
            text_color,
        );
    }

    ui.horizontal_centered(|ui| {
        let total = state.dir.entries.len();
        let sel_count = state.selection.count();
        let sel_size: u64 = state.selected_files_size();

        // Search / type filter indicator
        if state.search.active && !state.search.query.is_empty() {
            let match_count = state.dir.visible_entries(&state.search.query).len();
            let f_note = if state.dir.type_filter != crate::backend::fs_ops::SearchTypeFilter::All {
                format!(" [{}]", state.dir.type_filter.label())
            } else {
                String::new()
            };
            ui.label(RichText::new(format!("Arama: \"{}\"{}  —  {} sonuç",
                state.search.query, f_note, match_count))
                .color(c.accent()).size(t.typography.size_xs));
        } else if state.dir.type_filter != crate::backend::fs_ops::SearchTypeFilter::All {
            let match_count = state.dir.visible_entries("").len();
            ui.label(RichText::new(format!("Süzgeç: {}  —  {} / {} öğe",
                state.dir.type_filter.label(), match_count, total))
                .color(c.accent()).size(t.typography.size_xs));
        } else if state.dir.is_loading {
            ui.spinner();
            ui.label(RichText::new("Yükleniyor…")
                .color(c.accent()).size(t.typography.size_xs));
        } else {
            // Item count & Selected count clearly shown at bottom-left
            if sel_count == 1 {
                let paths = state.selected_paths();
                let mut rendered = false;
                if let Some(p) = paths.first() {
                    if let Some(e) = state.dir.entries.iter().find(|e| &e.path == p) {
                        if e.is_dir {
                            let du_override = state.du_sizes.get(p).copied();
                            let (cnt_opt, size_opt, calculating) = crate::backend::du_cache::resolve_dir_display(
                                p,
                                du_override,
                                ui.ctx(),
                                true,
                            );

                            let extra = match (cnt_opt, size_opt, calculating) {
                                (Some(cnt), Some(real_sz), _) => {
                                    format!("  •  {} öğe  •  {}", cnt, human_size(real_sz))
                                }
                                (Some(cnt), None, true) => {
                                    format!("  •  {} öğe  •  Hesaplanıyor…", cnt)
                                }
                                (Some(cnt), None, false) => {
                                    format!("  •  {} öğe", cnt)
                                }
                                (None, Some(real_sz), _) => {
                                    format!("  •  {}", human_size(real_sz))
                                }
                                (None, None, true) => "  •  Hesaplanıyor…".to_string(),
                                (None, None, false) => String::new(),
                            };

                            ui.label(RichText::new(format!("1 / {} seçildi (Klasör{})", total, extra))
                                .color(c.accent())
                                .size(t.typography.size_xs)
                                .strong());
                            rendered = true;
                        }
                    }
                }
                if !rendered {
                    ui.label(RichText::new(format!("1 / {} seçildi", total))
                        .color(c.accent())
                        .size(t.typography.size_xs)
                        .strong());
                    if sel_size > 0 {
                        ui.label(RichText::new(format!("  •  {}", human_size(sel_size)))
                            .color(c.text_hint()).size(t.typography.size_xs));
                    }
                }
            } else if sel_count > 1 {
                ui.label(RichText::new(format!("{} / {} seçildi", sel_count, total))
                    .color(c.accent())
                    .size(t.typography.size_xs)
                    .strong());
                if sel_size > 0 {
                    ui.label(RichText::new(format!("  •  {}", human_size(sel_size)))
                        .color(c.text_hint()).size(t.typography.size_xs));
                }
            } else {
                let total_size: u64 = state.dir.entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
                if total_size > 0 {
                    ui.label(RichText::new(format!("{} öğe  •  {}", total, human_size(total_size)))
                        .color(c.text_hint())
                        .size(t.typography.size_xs));
                } else {
                    ui.label(RichText::new(format!("{} öğe", total))
                        .color(c.text_hint())
                        .size(t.typography.size_xs));
                }
            }

            // Git status (eğer repo içindeyse)
            if state.git_status.is_repo {
                ui.add_space(sp.sm);
                ui.label(RichText::new(format!("⎇ {}", state.git_status.branch))
                    .color(c.accent()).font(FontId::new(10.0, FontFamily::Monospace)).strong());

                let counts = state.git_status.counts;
                if counts.modified > 0 {
                    ui.label(RichText::new(format!("{}M", counts.modified))
                        .color(Color32::from_rgb(255, 209, 102)).size(10.0).strong());
                }
                if counts.added > 0 {
                    ui.label(RichText::new(format!("{}A", counts.added))
                        .color(Color32::from_rgb(90, 255, 142)).size(10.0).strong());
                }
                if counts.untracked > 0 {
                    ui.label(RichText::new(format!("{}?", counts.untracked))
                        .color(c.text_hint()).size(10.0).strong());
                }
            }
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Loading
            if state.dir.is_loading {
                ui.label(RichText::new("Yükleniyor…")
                    .color(c.accent()).size(t.typography.size_xs));
                ui.add_space(sp.sm);
            }
            // Drag mode
            if state.drag.dragging {
                let mode = if state.drag.copy_mode { "Kopyala" } else { "Taşı" };
                ui.label(RichText::new(format!("{} {} öğe…",
                    mode, state.drag.sources.len()))
                    .color(c.accent()).size(t.typography.size_xs));
                ui.add_space(sp.sm);
            }
            // Zoom level (≠ 1.0 olunca göster)
            if (state.view_scale - 1.0).abs() > 0.05 {
                ui.label(RichText::new(format!("{:.0}%", state.view_scale * 100.0))
                    .color(c.text_hint()).size(t.typography.size_xs));
                ui.add_space(sp.sm);
            }
            // Tab count
            if state.tabs.len() > 1 {
                ui.label(RichText::new(format!("Sekme {}/{}",
                    state.tabs.active_idx + 1, state.tabs.len()))
                    .color(c.text_hint()).size(t.typography.size_xs));
            }
        });
    });
}

// ─────────────────────────────────────────────────────────────────────────────
