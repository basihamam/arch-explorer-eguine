// src/ui/tab_bar.rs
use egui::*;
use crate::theme::types::AexTheme;
use crate::state::{AppState, TabState, PaneId};

/// Action triggered by interacting with the tab bar
pub enum TabBarAction {
    SwitchTab { pane_is_left: bool, tab_idx: usize },
    CloseTab { pane_is_left: bool, tab_idx: usize },
    NewTab { pane_is_left: bool },
    FocusPane { pane_is_left: bool },
    DropFiles { dest_path: String },
    OpenFoldersInNewTabs { pane_is_left: bool, paths: Vec<String> },
    ReorderTab { pane_is_left: bool, from_idx: usize, to_idx: usize },
}

pub fn apply_tab_action(state: &mut AppState, action: TabBarAction) {
    match action {
        TabBarAction::ReorderTab { pane_is_left, from_idx, to_idx } => {
            let left_active = state.active_pane == PaneId::Left;
            if pane_is_left == left_active {
                state.tabs.reorder_tab(from_idx, to_idx);
            } else if let Some(ref mut right) = state.right_pane {
                right.tabs.reorder_tab(from_idx, to_idx);
            }
        }
        TabBarAction::DropFiles { dest_path } => {
            // Taba bırakıldığında dosya aktarımı yapılmaz, yeni sekme olarak EN SAĞDA açılır!
            let sources = state.drag.sources.clone();
            state.drag.cancel();
            state.drag.last_drag_sources.clear();
            state.drag.last_drag_time = None;
            if !sources.is_empty() {
                for s in sources {
                    let p = std::path::Path::new(&s);
                    let target = if p.is_dir() {
                        s.clone()
                    } else if let Some(parent) = p.parent() {
                        parent.to_string_lossy().to_string()
                    } else {
                        s.clone()
                    };
                    let name = std::path::Path::new(&target).file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| target.clone());
                    state.open_in_new_tab_at_end(target);
                    state.notify.info(format!("Yeni sekme açıldı: {}", name));
                }
            } else {
                let name = std::path::Path::new(&dest_path).file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| dest_path.clone());
                state.open_in_new_tab_at_end(dest_path);
                state.notify.info(format!("Yeni sekme açıldı: {}", name));
            }
        }
        TabBarAction::OpenFoldersInNewTabs { pane_is_left, paths } => {
            let left_active = state.active_pane == PaneId::Left;
            if pane_is_left != left_active {
                state.switch_active_pane();
            }
            state.drag.cancel();
            state.drag.last_drag_sources.clear();
            state.drag.last_drag_time = None;
            for folder_path in paths {
                let p = std::path::Path::new(&folder_path);
                let target = if p.is_dir() {
                    folder_path.clone()
                } else if let Some(parent) = p.parent() {
                    parent.to_string_lossy().to_string()
                } else {
                    folder_path.clone()
                };
                let name = std::path::Path::new(&target).file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| target.clone());
                state.open_in_new_tab_at_end(target);
                state.notify.info(format!("Yeni sekme açıldı: {}", name));
            }
        }
        TabBarAction::FocusPane { pane_is_left } => {
            let left_active = state.active_pane == PaneId::Left;
            if pane_is_left != left_active {
                state.switch_active_pane();
            }
        }
        TabBarAction::SwitchTab { pane_is_left, tab_idx } => {
            let left_active = state.active_pane == PaneId::Left;
            if pane_is_left != left_active {
                state.switch_active_pane();
            }
            state.switch_tab(tab_idx);
        }
        TabBarAction::CloseTab { pane_is_left, tab_idx } => {
            let left_active = state.active_pane == PaneId::Left;
            if pane_is_left != left_active {
                state.switch_active_pane();
            }
            state.tabs.close_tab(tab_idx);
            let path = state.tabs.active().path.clone();
            state.nav.current_path = path;
            state.needs_reload = true;
        }
        TabBarAction::NewTab { pane_is_left } => {
            let left_active = state.active_pane == PaneId::Left;
            if pane_is_left != left_active {
                state.switch_active_pane();
            }
            let path = state.nav.current_path.clone();
            state.tabs.new_tab(path);
            let new_idx = state.tabs.active_idx;
            state.switch_tab(new_idx);
        }
    }
}

/// Renders tab bar as a top panel right beneath titlebar across the full window width
pub fn render_top_panel(ctx: &Context, t: &AexTheme, state: &mut AppState) {
    render_top_panel_tagged(ctx, t, state, "win_root");
}

pub fn render_top_panel_tagged(ctx: &Context, t: &AexTheme, state: &mut AppState, window_tag: &str) {
    ctx.data_mut(|d| {
        d.insert_temp(Id::new("is_file_dragging"), state.drag.dragging);
        d.insert_temp(Id::new("drag_sources"), state.drag.sources.clone());
        d.insert_temp(Id::new(format!("is_file_dragging_{}", window_tag)), state.drag.dragging);
        d.insert_temp(Id::new(format!("drag_sources_{}", window_tag)), state.drag.sources.clone());
    });

    let tab_h = 34.0_f32;
    let c = &t.colors;

    let fill_color = if t.effects.glass_panels {
        Color32::from_rgba_unmultiplied(
            c.bg_crust().r(), c.bg_crust().g(), c.bg_crust().b(),
            (t.effects.toolbar_opacity * 255.0) as u8,
        )
    } else {
        c.bg_crust()
    };

    egui::TopBottomPanel::top(format!("top_tab_bar_{}", window_tag))
        .exact_height(tab_h)
        .show_separator_line(false)
        .frame(egui::Frame {
            fill: fill_color,
            inner_margin: egui::Margin::ZERO,
            outer_margin: egui::Margin::ZERO,
            stroke: egui::Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(c.border().r(), c.border().g(), c.border().b(), 140),
            ),
            ..Default::default()
        })
        .show(ctx, |ui| {
            ui.set_height(tab_h);
            ui.ctx().data_mut(|d| {
                d.insert_temp(Id::new("tab_bar_rect"), ui.max_rect());
                d.insert_temp(Id::new(format!("tab_bar_rect_{}", window_tag)), ui.max_rect());
            });
            render_tab_bar_ui(ui, t, state);
        });
}

/// Renders either dual pane or single pane tab bar inside a given Ui
pub fn render_tab_bar_ui(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    ui.ctx().data_mut(|d| {
        d.insert_temp(Id::new("is_file_dragging"), state.drag.dragging);
        d.insert_temp(Id::new("drag_sources"), state.drag.sources.clone());
    });

    if state.dual_pane {
        render_dual_pane_tab_bar(ui, t, state);
    } else {
        render_single_pane_tab_bar(ui, t, state);
    }
}

/// Main fallback render function for embedding in a Ui
pub fn render(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    render_tab_bar_ui(ui, t, state);
}

/// Dual pane tab bar — Sol pane tabs on left, 6px modern divider in middle (aligned with pane splitter), Sağ pane tabs on right
pub fn render_dual_pane_tab_bar(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    let tab_h = 34.0_f32;
    let avail_w = ui.available_width();
    let divider_w = 6.0_f32;
    let half_w = ((avail_w - divider_w) / 2.0).max(50.0);

    let left_active = state.active_pane == PaneId::Left;
    let snap_clone = state.right_pane.clone();
    let mut action: Option<TabBarAction> = None;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;

        // ── Sol Pane Tabs (Left Half) ──
        let (left_rect, _) = ui.allocate_exact_size(Vec2::new(half_w, tab_h), Sense::hover());
        let left_strip_bg = if left_active {
            Color32::from_rgba_unmultiplied(t.colors.accent().r(), t.colors.accent().g(), t.colors.accent().b(), 14)
        } else {
            Color32::from_rgba_unmultiplied(t.colors.bg_crust().r(), t.colors.bg_crust().g(), t.colors.bg_crust().b(), 95)
        };
        ui.painter().rect_filled(left_rect, Rounding::ZERO, left_strip_bg);

        let mut left_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(left_rect)
                .layout(Layout::left_to_right(Align::Min)),
        );

        if left_active {
            render_tab_half(
                &mut left_ui,
                t,
                &state.tabs,
                true,
                true,
                half_w,
                tab_h,
                &mut action,
            );
        } else if let Some(ref snap) = snap_clone {
            render_tab_half(
                &mut left_ui,
                t,
                &snap.tabs,
                true,
                false,
                half_w,
                tab_h,
                &mut action,
            );
        }

        // ── Ortadaki ayraç (Center Divider — pane splitter ile 1:1 hizalı) ──
        let (div_rect, _) = ui.allocate_exact_size(Vec2::new(divider_w, tab_h), Sense::hover());
        if ui.is_rect_visible(div_rect) {
            let gutter_bg = Color32::from_rgba_unmultiplied(
                t.colors.bg_crust().r(), t.colors.bg_crust().g(), t.colors.bg_crust().b(), 120,
            );
            ui.painter().rect_filled(div_rect, Rounding::ZERO, gutter_bg);
            ui.painter().vline(
                div_rect.center().x,
                div_rect.top()..=div_rect.bottom(),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(t.colors.border().r(), t.colors.border().g(), t.colors.border().b(), 170)),
            );
            let pill_col = Color32::from_rgba_unmultiplied(
                t.colors.accent().r(), t.colors.accent().g(), t.colors.accent().b(), 145,
            );
            ui.painter().rect_filled(
                Rect::from_center_size(div_rect.center(), Vec2::new(2.5, 16.0)),
                Rounding::same(1.5),
                pill_col,
            );
        }

        // ── Sağ Pane Tabs (Right Half) ──
        let (right_rect, _) = ui.allocate_exact_size(Vec2::new(half_w, tab_h), Sense::hover());
        let right_strip_bg = if !left_active {
            Color32::from_rgba_unmultiplied(t.colors.accent().r(), t.colors.accent().g(), t.colors.accent().b(), 14)
        } else {
            Color32::from_rgba_unmultiplied(t.colors.bg_crust().r(), t.colors.bg_crust().g(), t.colors.bg_crust().b(), 95)
        };
        ui.painter().rect_filled(right_rect, Rounding::ZERO, right_strip_bg);

        let mut right_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(right_rect)
                .layout(Layout::left_to_right(Align::Min)),
        );

        if !left_active {
            render_tab_half(
                &mut right_ui,
                t,
                &state.tabs,
                false,
                true,
                half_w,
                tab_h,
                &mut action,
            );
        } else if let Some(ref snap) = snap_clone {
            render_tab_half(
                &mut right_ui,
                t,
                &snap.tabs,
                false,
                false,
                half_w,
                tab_h,
                &mut action,
            );
        }
    });

    if let Some(act) = action {
        apply_tab_action(state, act);
    }
}

/// Single pane tab bar (full width)
pub fn render_single_pane_tab_bar(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    let tab_h = 34.0_f32;
    let avail_w = ui.available_width();
    let mut action: Option<TabBarAction> = None;

    render_tab_half(
        ui,
        t,
        &state.tabs,
        true,
        true,
        avail_w,
        tab_h,
        &mut action,
    );

    if let Some(act) = action {
        apply_tab_action(state, act);
    }
}

/// Helper to render one half of the dual pane tabs (or single pane)
pub fn render_tab_half(
    ui: &mut Ui,
    t: &AexTheme,
    tabs: &TabState,
    is_left: bool,
    is_pane_active: bool,
    half_w: f32,
    tab_h: f32,
    action: &mut Option<TabBarAction>,
) {
    let c = &t.colors;
    let plus_w = 34.0_f32;
    let n = tabs.len();
    let active_idx = tabs.active_idx;

    let drag_sources: Vec<String> = ui.ctx().data_mut(|d| d.get_temp(Id::new("drag_sources")).unwrap_or_default());
    let is_dragging = ui.ctx().data_mut(|d| d.get_temp::<bool>(Id::new("is_file_dragging")).unwrap_or(false)) || !drag_sources.is_empty();
    if !is_dragging {
        ui.ctx().data_mut(|d| d.remove_temp::<(bool, usize, f64)>(Id::new("spring_loaded_tab_hover")));
    }
    let folder_sources: Vec<String> = if is_dragging {
        drag_sources.iter().filter(|s| {
            let p = std::path::Path::new(s);
            p.is_dir() || (s.starts_with("adb://") && (s.ends_with('/') || !s.split('/').last().unwrap_or("").contains('.')))
        }).cloned().collect()
    } else {
        Vec::new()
    };
    let has_folders = !folder_sources.is_empty();

    let pointer_pos = ui.ctx().pointer_interact_pos()
        .or_else(|| ui.ctx().pointer_hover_pos())
        .or_else(|| ui.ctx().pointer_latest_pos())
        .or_else(|| ui.input(|i| i.pointer.latest_pos()));

    let tabs_avail = (half_w - plus_w).max(0.0);

    // Calculate desired widths based on label text length (natural sizing clamped between 100 and 200)
    let mut desired_widths: Vec<f32> = tabs.tabs.iter()
        .map(|tab| (40.0 + tab.label.chars().count() as f32 * 8.0).clamp(100.0, 200.0))
        .collect();

    let total_desired: f32 = desired_widths.iter().sum();
    if total_desired > tabs_avail && total_desired > 0.0 {
        let scale = tabs_avail / total_desired;
        for w in &mut desired_widths {
            *w = (*w * scale).max(48.0);
        }
    }

    let tab_drag_id = Id::new("tab_reorder_source");
    let mut tab_drag_source: Option<(bool, usize)> = ui.ctx().data_mut(|d| d.get_temp(tab_drag_id));
    if ui.input(|i| i.pointer.any_released()) {
        tab_drag_source = None;
        ui.ctx().data_mut(|d| d.remove_temp::<(bool, usize)>(tab_drag_id));
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;

        for i in 0..n {
            let tab = &tabs.tabs[i];
            let is_active_tab = i == active_idx;
            let tab_w = desired_widths.get(i).copied().unwrap_or(100.0);

            let (rect, resp) = ui.allocate_exact_size(Vec2::new(tab_w, tab_h), Sense::click_and_drag());
            if !ui.is_rect_visible(rect) { continue; }

            // Tab Drag & Drop Reordering (dosya sürüklenmiyorken)
            let is_this_tab_drag_source = tab_drag_source == Some((is_left, i));
            if !is_dragging {
                if resp.drag_started() {
                    tab_drag_source = Some((is_left, i));
                    ui.ctx().data_mut(|d| d.insert_temp(tab_drag_id, (is_left, i)));
                } else if let Some((drag_left, drag_idx)) = tab_drag_source {
                    if drag_left == is_left && drag_idx != i {
                        if pointer_pos.map_or(false, |p| rect.contains(p)) && action.is_none() {
                            *action = Some(TabBarAction::ReorderTab {
                                pane_is_left: is_left,
                                from_idx: drag_idx,
                                to_idx: i,
                            });
                            tab_drag_source = Some((is_left, i));
                            ui.ctx().data_mut(|d| d.insert_temp(tab_drag_id, (is_left, i)));
                            ui.ctx().request_repaint();
                        }
                    }
                }
            }

            // Drag & Drop onto Tab: Highlight and Drop
            let is_pointer_in_tab = pointer_pos.map_or(false, |p| rect.contains(p));
            let is_tab_hovered = resp.hovered() || is_pointer_in_tab;
            let is_drag_over = is_dragging && is_pointer_in_tab;

            // 1. Modern üstten yuvarlatılmış sekme arka planı (tema paleti ile birebir uyumlu)
            let tab_card_rect = Rect::from_min_max(
                rect.min + Vec2::new(2.0, 3.0),
                rect.max - Vec2::new(2.0, 0.0),
            );
            let tab_round = Rounding {
                nw: t.shape.radius_md.min(7.0),
                ne: t.shape.radius_md.min(7.0),
                sw: 0.0,
                se: 0.0,
            };
            let bg = if is_this_tab_drag_source {
                Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 110)
            } else if is_drag_over {
                Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 80)
            } else if is_active_tab && is_pane_active {
                Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 235)
            } else if is_active_tab {
                Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), 145)
            } else if is_tab_hovered && !is_dragging {
                Color32::from_rgba_unmultiplied(c.bg_surface1().r(), c.bg_surface1().g(), c.bg_surface1().b(), 115)
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(tab_card_rect, tab_round, bg);

            if is_this_tab_drag_source {
                ui.painter().rect_stroke(tab_card_rect, tab_round, Stroke::new(2.0_f32, c.accent()));
            } else if is_drag_over {
                ui.painter().rect_stroke(tab_card_rect, tab_round, Stroke::new(1.5_f32, c.accent()));
            } else if is_active_tab {
                let border_alpha = if is_pane_active { 165 } else { 95 };
                ui.painter().rect_stroke(
                    tab_card_rect,
                    tab_round,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(c.border().r(), c.border().g(), c.border().b(), border_alpha)),
                );
            }

            // Drop release on tab: Taba bırakıldığında dosya aktarımı yapılmaz, yeni sekme olarak EN SAĞDA açılır!
            if is_dragging && is_pointer_in_tab && ui.input(|i| i.pointer.any_released()) && action.is_none() {
                let to_open = if !folder_sources.is_empty() {
                    folder_sources.clone()
                } else if !drag_sources.is_empty() {
                    drag_sources.clone()
                } else {
                    vec![]
                };
                if !to_open.is_empty() {
                    *action = Some(TabBarAction::OpenFoldersInNewTabs {
                        pane_is_left: is_left,
                        paths: to_open,
                    });
                }
                ui.ctx().data_mut(|d| d.remove_temp::<(bool, usize, f64)>(Id::new("spring_loaded_tab_hover")));
            } else if is_drag_over && !(is_active_tab && is_pane_active) {
                // Spring-loaded tab switch (~400ms hover)
                let current_time = ui.input(|i| i.time);
                let spring_id = Id::new("spring_loaded_tab_hover");
                let prev_hover = ui.ctx().data_mut(|d| d.get_temp::<(bool, usize, f64)>(spring_id));
                match prev_hover {
                    Some((h_left, h_idx, start_time)) if h_left == is_left && h_idx == i => {
                        let elapsed = current_time - start_time;
                        if elapsed >= 0.400 && action.is_none() {
                            *action = Some(TabBarAction::SwitchTab { pane_is_left: is_left, tab_idx: i });
                            ui.ctx().data_mut(|d| d.remove_temp::<(bool, usize, f64)>(spring_id));
                            ui.ctx().request_repaint();
                        } else if elapsed < 0.400 {
                            let remaining = ((0.400 - elapsed) * 1000.0).max(10.0) as u64;
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(remaining));
                        }
                    }
                    _ => {
                        ui.ctx().data_mut(|d| d.insert_temp(spring_id, (is_left, i, current_time)));
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
                    }
                }
            }

            // 2. Alt vurgu çizgisi — aktif panel güçlü accent, pasif paneldeki aktif sekme yumuşak secondary/accent_dim
            if is_active_tab {
                let (line_w, line_col) = if is_pane_active {
                    (2.0_f32, c.accent())
                } else {
                    (1.5_f32, Color32::from_rgba_unmultiplied(c.accent_dim().r(), c.accent_dim().g(), c.accent_dim().b(), 145))
                };
                ui.painter().hline(
                    (rect.left() + 4.0)..=(rect.right() - 4.0),
                    rect.bottom() - 1.0,
                    Stroke::new(line_w, line_col),
                );
            }

            // 3. Sekmeler arası ince ayraç (kutusal tam yükseklik yerine sade ortalanmış çizgi)
            if !is_active_tab {
                ui.painter().vline(
                    rect.right() - 0.5,
                    (rect.top() + 8.0)..=(rect.bottom() - 8.0),
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(c.border().r(), c.border().g(), c.border().b(), 80)),
                );
            }

            // 4. Diamond icon ◈ (\u{25C8}) — her iki panelde güncel tema paleti (`accent` / `accent_dim`) kullanılır
            let icon_color = if is_pane_active {
                if is_active_tab { c.accent() } else { c.accent().linear_multiply(0.75) }
            } else if is_active_tab {
                Color32::from_rgba_unmultiplied(c.accent_dim().r(), c.accent_dim().g(), c.accent_dim().b(), 200)
            } else {
                Color32::from_rgba_unmultiplied(c.text_hint().r(), c.text_hint().g(), c.text_hint().b(), 140)
            };

            ui.painter().text(
                rect.min + Vec2::new(12.0, tab_h / 2.0 + 1.0),
                Align2::LEFT_CENTER,
                "\u{25C8}",
                FontId::new(11.0, FontFamily::Proportional),
                icon_color,
            );

            // 5. Label — pasif panelde de okunaklı renkler
            let text_color = if is_active_tab && is_pane_active {
                c.text_primary()
            } else if is_active_tab || is_pane_active {
                c.text_secondary()
            } else {
                c.text_hint()
            };

            let max_chars = ((tab_w - 36.0) / 7.2).max(3.0) as usize;
            let label_text = truncate_tab_label(&tab.label, max_chars);
            ui.painter().text(
                rect.min + Vec2::new(24.0, tab_h / 2.0),
                Align2::LEFT_CENTER,
                &label_text,
                FontId::new(11.5, FontFamily::Proportional),
                text_color,
            );

            // 6. Close button ✕
            if tabs.len() > 1 && !is_dragging && (is_tab_hovered || (is_active_tab && is_pane_active)) {
                let close_size = 20.0_f32;
                let close_rect = Rect::from_center_size(
                    Pos2::new(rect.right() - 14.0, rect.center().y),
                    Vec2::splat(close_size),
                );
                let close_resp = ui.interact(
                    close_rect,
                    ui.id().with(format!("close_{}_{}", if is_left { "l" } else { "r" }, i)),
                    Sense::click(),
                ).on_hover_text("Close Tab (Ctrl+W)");
                if close_resp.hovered() {
                    ui.painter().rect_filled(
                        close_rect.shrink(2.0),
                        Rounding::same(t.shape.radius_sm),
                        Color32::from_rgba_unmultiplied(c.danger().r(), c.danger().g(), c.danger().b(), 45),
                    );
                }
                let close_color = if close_resp.hovered() {
                    c.danger()
                } else {
                    c.text_disabled()
                };
                ui.painter().text(
                    close_rect.center(),
                    Align2::CENTER_CENTER,
                    "✕",
                    FontId::new(10.0, FontFamily::Proportional),
                    close_color,
                );
                if close_resp.clicked() && action.is_none() {
                    *action = Some(TabBarAction::CloseTab { pane_is_left: is_left, tab_idx: i });
                }
            }

            // 7. Click interactions
            if resp.clicked() && action.is_none() && tab_drag_source.is_none() {
                *action = Some(TabBarAction::SwitchTab { pane_is_left: is_left, tab_idx: i });
            }
            if resp.middle_clicked() && action.is_none() {
                *action = Some(TabBarAction::CloseTab { pane_is_left: is_left, tab_idx: i });
            }
        }

        // ── Empty space between tabs and + button ──
        let used_w: f32 = desired_widths.iter().sum::<f32>() + plus_w;
        let flex_w = (half_w - used_w).max(0.0);
        if flex_w > 0.0 {
            let (empty_rect, empty_resp) = ui.allocate_exact_size(Vec2::new(flex_w, tab_h), Sense::click());
            let is_empty_hovered = pointer_pos.map_or(false, |p| empty_rect.contains(p));
            let is_empty_drag_over = is_dragging && has_folders && is_empty_hovered;

            if is_empty_drag_over {
                let bg = Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 45);
                ui.painter().rect_filled(empty_rect.shrink(2.0), Rounding::same(4.0), bg);
                ui.painter().rect_stroke(
                    empty_rect.shrink(2.0),
                    Rounding::same(4.0),
                    Stroke::new(1.5, c.accent()),
                );

                let folder_count = folder_sources.len();
                let hint_text = if folder_count > 1 {
                    format!("+ {} Klasörü Yeni Sekmede Aç", folder_count)
                } else {
                    "+ Yeni Sekme Olarak Aç".to_string()
                };
                ui.painter().text(
                    empty_rect.center(),
                    Align2::CENTER_CENTER,
                    &hint_text,
                    FontId::new(11.0, FontFamily::Proportional),
                    c.accent(),
                );

                if ui.input(|i| i.pointer.any_released()) && action.is_none() {
                    *action = Some(TabBarAction::OpenFoldersInNewTabs {
                        pane_is_left: is_left,
                        paths: folder_sources.clone(),
                    });
                }
            }

            if empty_resp.clicked() && action.is_none() && !is_dragging {
                *action = Some(TabBarAction::FocusPane { pane_is_left: is_left });
            }
        }

        // ── + (New tab) Button at the FAR RIGHT of this half ──
        let (plus_rect, plus_resp) = ui.allocate_exact_size(Vec2::new(plus_w, tab_h), Sense::click());
        let plus_resp = plus_resp.on_hover_text("New Tab (Ctrl+T)");
        let is_plus_hovered = pointer_pos.map_or(false, |p| plus_rect.contains(p));
        let is_plus_drag_over = is_dragging && has_folders && is_plus_hovered;

        if ui.is_rect_visible(plus_rect) {
            let plus_pill = plus_rect.shrink(4.0);
            let plus_bg = if is_plus_drag_over {
                Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 80)
            } else if plus_resp.hovered() && !is_dragging {
                Color32::from_rgba_unmultiplied(c.bg_surface1().r(), c.bg_surface1().g(), c.bg_surface1().b(), 160)
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(plus_pill, Rounding::same(t.shape.radius_sm), plus_bg);

            if is_plus_drag_over {
                ui.painter().rect_stroke(plus_pill, Rounding::same(t.shape.radius_sm), Stroke::new(1.5_f32, c.accent()));
            }

            let plus_color = if is_plus_drag_over {
                c.accent()
            } else if plus_resp.hovered() {
                c.text_primary()
            } else if is_pane_active {
                c.text_secondary()
            } else {
                c.text_hint()
            };

            ui.painter().text(
                plus_rect.center(),
                Align2::CENTER_CENTER,
                "+",
                FontId::new(16.0, FontFamily::Proportional),
                plus_color,
            );
        }

        if is_plus_drag_over && ui.input(|i| i.pointer.any_released()) && action.is_none() {
            *action = Some(TabBarAction::OpenFoldersInNewTabs {
                pane_is_left: is_left,
                paths: folder_sources.clone(),
            });
        }

        if plus_resp.clicked() && action.is_none() && !is_dragging {
            *action = Some(TabBarAction::NewTab { pane_is_left: is_left });
        }
    });
}

// ── Legacy / compatibility helpers for tests ──────────────────────────────────
pub fn render_pane(ui: &mut Ui, t: &AexTheme, state: &mut AppState, is_left: bool, pane_is_active: bool) {
    ui.ctx().data_mut(|d| {
        d.insert_temp(Id::new("is_file_dragging"), state.drag.dragging);
        d.insert_temp(Id::new("drag_sources"), state.drag.sources.clone());
    });
    let half_w = ui.available_width();
    let tab_h = ui.available_height().max(32.0);
    let mut action = None;
    render_tab_half(
        ui,
        t,
        &state.tabs,
        is_left,
        pane_is_active,
        half_w,
        tab_h,
        &mut action,
    );
    if let Some(act) = action {
        apply_tab_action(state, act);
    }
}

pub fn render_snapshot_tabs(
    ui: &mut Ui,
    t: &AexTheme,
    snap: &crate::state::PaneSnapshot,
    is_left: bool,
    mut on_activate: impl FnMut(),
) {
    let half_w = ui.available_width();
    let tab_h = ui.available_height().max(32.0);
    let mut action = None;
    render_tab_half(
        ui,
        t,
        &snap.tabs,
        is_left,
        false,
        half_w,
        tab_h,
        &mut action,
    );
    if action.is_some() {
        on_activate();
    }
}

fn truncate_tab_label(s: &str, max_chars: usize) -> String {
    if max_chars < 3 { return "…".to_string(); }
    if s.chars().count() <= max_chars { return s.to_string(); }
    let truncated: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tab_bar_rects() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let t = AexTheme::default();
                let mut state = AppState::new();
                state.open_dual_pane();

                let make_entry = |name: &str| crate::backend::fs_ops::FileEntry {
                    name: name.to_string(),
                    path: format!("/tmp/{}", name),
                    is_dir: false,
                    is_symlink: false,
                    size: 1024,
                    modified: "now".to_string(),
                    created: "now".to_string(),
                    accessed: "now".to_string(),
                    permissions: "rwx".to_string(),
                    mime_type: "text/plain".to_string(),
                    extension: "txt".to_string(),
                    hidden: false,
                    is_executable: false,
                };

                state.dir.entries = std::sync::Arc::new(vec![make_entry("file1.txt"), make_entry("file2.txt")]);
                if let Some(ref mut snap) = state.right_pane {
                    snap.dir.entries = std::sync::Arc::new(vec![make_entry("file1.txt"), make_entry("file2.txt")]);
                }

                let avail_w = 800.0;
                let splitter = 1.0;
                let pane_w = (avail_w - splitter) / 2.0;
                let tab_h = 32.0;
                let body_h = 400.0;

                // When Left is active:
                let _left_active = true;
                let snap = state.right_pane.clone().unwrap();

                let tabs_row = ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;

                    let (left_rect, _) = ui.allocate_exact_size(egui::Vec2::new(pane_w, tab_h), Sense::hover());
                    let mut left_ui = ui.new_child(UiBuilder::new().max_rect(left_rect).layout(Layout::left_to_right(Align::Min)));
                    render_pane(&mut left_ui, &t, &mut state, true, true);

                    ui.add_space(splitter);

                    let (right_rect, _) = ui.allocate_exact_size(egui::Vec2::new(pane_w, tab_h), Sense::hover());
                    let mut right_ui = ui.new_child(UiBuilder::new().max_rect(right_rect).layout(Layout::left_to_right(Align::Min)));
                    render_snapshot_tabs(&mut right_ui, &t, &snap, false, || {});

                    assert_eq!(left_rect.min.x, 8.0);
                    assert_eq!(left_rect.max.x, 8.0 + pane_w);
                    assert_eq!(right_rect.min.x, 8.0 + pane_w + splitter);
                    assert_eq!(right_rect.max.x, 8.0 + 2.0 * pane_w + splitter);
                });
                assert_eq!(tabs_row.response.rect.height(), tab_h);

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;

                    let (active_rect, _) = ui.allocate_exact_size(egui::Vec2::new(pane_w, body_h), Sense::hover());
                    let mut active_ui = ui.new_child(UiBuilder::new().max_rect(active_rect).layout(Layout::top_down(Align::Min)));
                    let (dummy_tx, _) = std::sync::mpsc::channel();
                    crate::app::render_active_pane(&mut active_ui, &t, &mut state, "left", &dummy_tx);

                    ui.add_space(splitter);

                    let (inactive_rect, _) = ui.allocate_exact_size(egui::Vec2::new(pane_w, body_h), Sense::hover());
                    let mut inactive_ui = ui.new_child(UiBuilder::new().max_rect(inactive_rect).layout(Layout::top_down(Align::Min)));
                    crate::app::render_inactive_pane(&mut inactive_ui, &t, &snap, "right", &mut state, &dummy_tx);

                    assert_eq!(active_rect.min.x, 8.0);
                    assert_eq!(active_rect.max.x, 8.0 + pane_w);
                    assert_eq!(inactive_rect.min.x, 8.0 + pane_w + splitter);
                    assert_eq!(inactive_rect.max.x, 8.0 + 2.0 * pane_w + splitter);
                    assert_eq!(active_rect.min.y, inactive_rect.min.y);
                });

                // When Right is active:
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;

                    let (left_rect, _) = ui.allocate_exact_size(egui::Vec2::new(pane_w, tab_h), Sense::hover());
                    let mut left_ui = ui.new_child(UiBuilder::new().max_rect(left_rect).layout(Layout::left_to_right(Align::Min)));
                    render_snapshot_tabs(&mut left_ui, &t, &snap, true, || {});

                    ui.add_space(splitter);

                    let (right_rect, _) = ui.allocate_exact_size(egui::Vec2::new(pane_w, tab_h), Sense::hover());
                    let mut right_ui = ui.new_child(UiBuilder::new().max_rect(right_rect).layout(Layout::left_to_right(Align::Min)));
                    render_pane(&mut right_ui, &t, &mut state, false, true);

                    assert_eq!(left_rect.min.x, 8.0);
                    assert_eq!(left_rect.max.x, 8.0 + pane_w);
                    assert_eq!(right_rect.min.x, 8.0 + pane_w + splitter);
                    assert_eq!(right_rect.max.x, 8.0 + 2.0 * pane_w + splitter);
                });
            });
        });
    }

    #[test]
    fn test_dual_pane_tab_bar_full() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            let t = AexTheme::default();
            let mut state = AppState::new();
            state.open_dual_pane();

            // Add tabs to left and right
            state.tabs.new_tab("/home/lordblue".to_string());
            if let Some(ref mut snap) = state.right_pane {
                snap.tabs.new_tab("/home/lordblue/Android".to_string());
            }

            render_top_panel(ctx, &t, &mut state);
        });
    }

    #[test]
    fn test_tab_actions() {
        let mut state = AppState::new();
        state.open_dual_pane();
        assert_eq!(state.active_pane, PaneId::Left);

        // Add tabs to right pane
        if let Some(ref mut snap) = state.right_pane {
            snap.tabs.new_tab("/home/lordblue/Android".to_string());
            assert_eq!(snap.tabs.len(), 2);
        }

        // Action 1: SwitchTab on inactive pane (Right) -> should switch pane and select tab
        apply_tab_action(&mut state, TabBarAction::SwitchTab { pane_is_left: false, tab_idx: 1 });
        assert_eq!(state.active_pane, PaneId::Right);
        assert_eq!(state.tabs.active_idx, 1);

        // Action 2: NewTab on inactive pane (Left) -> should switch pane and add tab
        apply_tab_action(&mut state, TabBarAction::NewTab { pane_is_left: true });
        assert_eq!(state.active_pane, PaneId::Left);
        assert_eq!(state.tabs.len(), 2);

        // Action 3: CloseTab
        apply_tab_action(&mut state, TabBarAction::CloseTab { pane_is_left: true, tab_idx: 1 });
        assert_eq!(state.tabs.len(), 1);

        // Action 4: FocusPane
        apply_tab_action(&mut state, TabBarAction::FocusPane { pane_is_left: false });
        assert_eq!(state.active_pane, PaneId::Right);
    }

    #[test]
    fn test_single_pane_tab_bar() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let t = AexTheme::default();
                let mut state = AppState::new();
                state.tabs.new_tab("/home/user/docs".to_string());
                render_single_pane_tab_bar(ui, &t, &mut state);
            });
        });
    }

    #[test]
    fn test_tab_drop_action() {
        let mut state = AppState::new();
        state.drag.start(vec!["/tmp/test.txt".into()], true);
        assert!(state.drag.dragging);
        apply_tab_action(&mut state, TabBarAction::DropFiles { dest_path: "/home/user".into() });
        assert!(!state.drag.dragging);
    }

    #[test]
    fn test_inactive_tab_close_hover_no_flicker() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let t = AexTheme::default();
                let mut state = AppState::new();
                state.tabs.new_tab("/home/user/tab2".to_string());
                assert_eq!(state.tabs.len(), 2);
                assert_eq!(state.tabs.active_idx, 1);

                // Render with inactive tab (idx 0)
                let mut action = None;
                render_tab_half(ui, &t, &state.tabs, true, true, 400.0, 34.0, &mut action);
            });
        });
    }

    #[test]
    fn test_open_folders_in_new_tabs_action() {
        let mut state = AppState::new();
        state.open_dual_pane();
        assert_eq!(state.active_pane, PaneId::Left);
        let _initial_tabs = state.tabs.len();

        // Drag a folder
        let temp_dir = std::env::temp_dir().to_string_lossy().to_string();
        state.drag.start(vec![temp_dir.clone()], false);
        assert!(state.drag.dragging);

        // Drop on right pane empty area -> should switch to right pane and open tab
        apply_tab_action(&mut state, TabBarAction::OpenFoldersInNewTabs {
            pane_is_left: false,
            paths: vec![temp_dir.clone()],
        });

        assert!(!state.drag.dragging);
        assert_eq!(state.active_pane, PaneId::Right);
        assert_eq!(state.tabs.active().path, temp_dir);
    }

    #[test]
    fn test_tab_drag_drop_simulation() {
        let ctx = egui::Context::default();
        let t = AexTheme::default();
        let mut state = AppState::new();
        state.tabs.new_tab("/home/user/tab2".to_string());
        assert_eq!(state.tabs.len(), 2);

        // Start dragging a file
        state.drag.start(vec!["/tmp/test.txt".to_string()], false);

        // Sync ctx data
        ctx.data_mut(|d| {
            d.insert_temp(Id::new("is_file_dragging"), true);
            d.insert_temp(Id::new("drag_sources"), vec!["/tmp/test.txt".to_string()]);
        });

        // Frame 1: Pointer inside tab 0 (x=50, y=17) with button released
        let mut raw_input = egui::RawInput::default();
        raw_input.events.push(egui::Event::PointerMoved(egui::pos2(50.0, 17.0)));
        raw_input.events.push(egui::Event::PointerButton {
            pos: egui::pos2(50.0, 17.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        });

        let _ = ctx.run(raw_input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut action = None;
                // Render tab bar with pointer over first tab
                render_tab_half(ui, &t, &state.tabs, true, true, 400.0, 34.0, &mut action);
                assert!(action.is_some(), "OpenFoldersInNewTabs action should be triggered on drop release over tab");
                if let Some(TabBarAction::OpenFoldersInNewTabs { paths, .. }) = action {
                    assert_eq!(paths, vec!["/tmp/test.txt".to_string()]);
                } else {
                    panic!("Expected TabBarAction::OpenFoldersInNewTabs");
                }
            });
        });
    }

    #[test]
    fn test_empty_tab_bar_folder_drop_simulation() {
        let ctx = egui::Context::default();
        let t = AexTheme::default();
        let mut state = AppState::new();
        let temp_dir = std::env::temp_dir().to_string_lossy().to_string();
        state.drag.start(vec![temp_dir.clone()], false);

        // Sync ctx data
        ctx.data_mut(|d| {
            d.insert_temp(Id::new("is_file_dragging"), true);
            d.insert_temp(Id::new("drag_sources"), vec![temp_dir.clone()]);
        });

        // Pointer released at x=300 (empty space after the tabs), y=17
        let mut raw_input = egui::RawInput::default();
        raw_input.events.push(egui::Event::PointerMoved(egui::pos2(300.0, 17.0)));
        raw_input.events.push(egui::Event::PointerButton {
            pos: egui::pos2(300.0, 17.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        });

        let _ = ctx.run(raw_input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut action = None;
                render_tab_half(ui, &t, &state.tabs, true, true, 400.0, 34.0, &mut action);
                assert!(action.is_some(), "OpenFoldersInNewTabs action should be triggered on empty area");
                if let Some(TabBarAction::OpenFoldersInNewTabs { pane_is_left, paths }) = action {
                    assert!(pane_is_left);
                    assert_eq!(paths, vec![temp_dir.clone()]);
                } else {
                    panic!("Expected TabBarAction::OpenFoldersInNewTabs");
                }
            });
        });
    }
}
