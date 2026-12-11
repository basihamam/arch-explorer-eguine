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

    let st_comp = &t.components.statusbar;
    let panel_fill = st_comp.bg_color().unwrap_or_else(|| {
        if t.effects.glass_panels {
            Color32::from_rgba_unmultiplied(
                c.bg_mantle().r(),
                c.bg_mantle().g(),
                c.bg_mantle().b(),
                (t.effects.panel_opacity * 255.0) as u8,
            )
        } else {
            c.bg_mantle()
        }
    });

    let panel_resp = egui::TopBottomPanel::bottom(format!("app_status_bar_{}", window_tag))
        .exact_height(h)
        .resizable(false)
        .frame(egui::Frame {
            fill: panel_fill,
            rounding: Rounding::same(st_comp.radius.unwrap_or(0.0)),
            stroke: Stroke::new(st_comp.border_width.unwrap_or(1.0_f32), st_comp.border_color_val().unwrap_or_else(|| c.border())),
            inner_margin: Margin::symmetric(st_comp.padding_x.unwrap_or(sp.md), st_comp.padding_y.unwrap_or(0.0)),
            ..Default::default()
        })
        .show(ctx, |ui| {
            render_content(ui, t, state);
        });

    if let Some((prog, fade)) = compute_search_bar_progress(state) {
        let p_rect = panel_resp.response.rect;
        let fill_w = (p_rect.width() * prog.clamp(0.0, 1.0)).max(6.0);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            Id::new(format!("statusbar_search_bar_{}", window_tag)),
        ));
        let bar_col = Color32::from_rgba_unmultiplied(
            c.accent().r(),
            c.accent().g(),
            c.accent().b(),
            (235.0 * fade) as u8,
        );
        let glow_col = Color32::from_rgba_unmultiplied(
            c.accent().r(),
            c.accent().g(),
            c.accent().b(),
            (65.0 * fade) as u8,
        );
        let bar_rect = Rect::from_min_size(
            Pos2::new(p_rect.left(), p_rect.top()),
            Vec2::new(fill_w, 2.5),
        );
        let glow_rect = Rect::from_min_size(
            Pos2::new(p_rect.left(), p_rect.top()),
            Vec2::new(fill_w, 5.0),
        );
        painter.rect_filled(glow_rect, Rounding::same(1.5), glow_col);
        painter.rect_filled(bar_rect, Rounding::same(1.25), bar_col);
        // Parlak ön uç (Windows Explorer arama barı gibi ilerleyen yumuşak başlık)
        let tip_w = fill_w.min(34.0);
        let tip_rect = Rect::from_min_size(
            Pos2::new((bar_rect.right() - tip_w).max(p_rect.left()), p_rect.top()),
            Vec2::new(tip_w, 2.5),
        );
        let tip_col = Color32::from_rgba_unmultiplied(255, 255, 255, (145.0 * fade) as u8);
        painter.rect_filled(tip_rect, Rounding::same(1.25), tip_col);
        ctx.request_repaint();
    }
}

pub fn compute_search_bar_progress(state: &mut AppState) -> Option<(f32, f32)> {
    if !state.search.active {
        return None;
    }

    if state.dir.is_loading {
        let elapsed = state
            .search
            .started_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0);

        let target = if state.perf_settings.fake_search_progress {
            // Windows Explorer tarzı "Yalancı Bar":
            // İlk saniyeler hızlı başlar, yeni eşleşmelerle hızlanır, eşleşme gelmezse asimptotik yavaşlar (~0.94)
            let time_curve = if elapsed < 1.5 {
                (elapsed / 1.5) * 0.36
            } else {
                0.36 + 0.50 * (1.0 - (-(elapsed - 1.5) / 6.0).exp())
            };
            let hits = state.search.matched_count as f32;
            let hit_boost = (hits / (hits + 28.0)) * 0.42;
            let recent_boost = state
                .search
                .last_match_at
                .map(|lm| {
                    let s = lm.elapsed().as_secs_f32();
                    if s < 0.4 { (0.4 - s) * 0.14 } else { 0.0 }
                })
                .unwrap_or(0.0);
            (time_curve + hit_boost + recent_boost).clamp(0.05, 0.94)
        } else {
            // Gerçek sistem dosya tarama oranına göre ilerleme
            let est = state.search.estimated_total.max(state.search.scanned_count.max(1)) as f32;
            (state.search.scanned_count as f32 / est).clamp(0.04, 0.96)
        };

        let next = state.search.visual_progress.max(0.04)
            + (target - state.search.visual_progress.max(0.04)) * 0.24;
        state.search.visual_progress = next.max(state.search.visual_progress).min(0.97);
        return Some((state.search.visual_progress, 1.0));
    }

    if let Some(fin) = state.search.finished_at {
        let fin_secs = fin.elapsed().as_secs_f32();
        if fin_secs < 0.72 {
            let p = state.search.visual_progress + (1.0 - state.search.visual_progress) * 0.35;
            state.search.visual_progress = p.clamp(0.0, 1.0);
            let fade = if fin_secs < 0.24 {
                1.0
            } else {
                (1.0 - (fin_secs - 0.24) / 0.48).clamp(0.0, 1.0)
            };
            return Some((state.search.visual_progress, fade));
        }
        state.search.finished_at = None;
        state.search.visual_progress = 0.0;
    }

    None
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
            let match_count = state.visible_entries().len();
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn test_search_progress_fake_vs_real_modes() {
        let mut st = AppState::new();
        assert!(compute_search_bar_progress(&mut st).is_none());

        // 1. Yalancı (Windows tarzı) mod açık: eşleşme geldikçe ileri atlar, < 0.96 sınırında kalır
        st.search.active = true;
        st.dir.is_loading = true;
        st.perf_settings.fake_search_progress = true;
        st.search.started_at = Some(Instant::now() - Duration::from_millis(600));
        st.search.matched_count = 0;
        let (p_initial, fade0) = compute_search_bar_progress(&mut st).expect("fake progress active");
        assert_eq!(fade0, 1.0);
        assert!(p_initial > 0.0 && p_initial < 0.96);

        st.search.matched_count = 120;
        st.search.last_match_at = Some(Instant::now());
        for _ in 0..8 {
            let _ = compute_search_bar_progress(&mut st);
        }
        let (p_boosted, _) = compute_search_bar_progress(&mut st).unwrap();
        assert!(p_boosted > p_initial && p_boosted <= 0.97, "p_boosted={} p_initial={}", p_boosted, p_initial);

        // 2. Gerçek tarama oranı modu (fake_search_progress = false)
        st.perf_settings.fake_search_progress = false;
        st.search.visual_progress = 0.0;
        st.search.scanned_count = 500;
        st.search.estimated_total = 1000;
        for _ in 0..25 {
            let _ = compute_search_bar_progress(&mut st);
        }
        let (p_half, _) = compute_search_bar_progress(&mut st).unwrap();
        assert!((p_half - 0.5).abs() < 0.05, "expected ~0.50 real scan progress, got {}", p_half);

        // 3. Arama bitince 1.0'a yaklaşır ve yumuşak söner
        st.dir.is_loading = false;
        st.search.finished_at = Some(Instant::now());
        let (p_fin, fade_fin) = compute_search_bar_progress(&mut st).expect("completion fade");
        assert!(p_fin > p_half);
        assert_eq!(fade_fin, 1.0);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
