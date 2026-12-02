// src/ui/quick_overlays.rs
// Hızlı Bakış (Space QuickLook), 2-Dosya Metin Karşılaştırma (Diff Overlay) ve Komut Paleti (Ctrl+Shift+P)

use egui::*;
use std::path::Path;
use std::sync::mpsc::Sender;

use crate::app::BackendMsg;
use crate::backend::diff::{compute_text_diff, DiffKind, DiffResult};
use crate::state::{ActivePanel, AppState, ViewMode};
use crate::theme::types::AexTheme;
use crate::theme::ThemeEngine;
use super::icon;

// ── Ortak Modal Backdrop Yardımcıları ─────────────────────────────────────────

pub(crate) fn render_modal_backdrop(ctx: &Context, id_salt: &str, panel_rect: Rect, state: &mut AppState) -> (bool, f32) {
    let anim_t = super::anim_modal_progress(ctx);
    let mut should_close = false;
    let screen = ctx.screen_rect();
    egui::Area::new(Id::new(id_salt))
        .fixed_pos(screen.min)
        .order(Order::Middle)
        .show(ctx, |ui| {
            ui.painter().rect_filled(
                screen,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, (145.0 * anim_t).round() as u8),
            );
            let r = ui.allocate_rect(screen, Sense::click());
            let click_pos = ctx.input(|i| i.pointer.interact_pos());
            if r.clicked() && click_pos.map(|p| !panel_rect.contains(p) && p.y > 36.0).unwrap_or(false) {
                should_close = true;
            }
        });
    if should_close {
        state.media_player.stop();
        state.panels.close();
    }
    (should_close, anim_t)
}

fn overlay_frame(t: &AexTheme) -> egui::Frame {
    let c = &t.colors;
    let s = &t.shape;
    egui::Frame {
        fill: c.bg_mantle(),
        rounding: Rounding::same(s.radius_lg),
        stroke: Stroke::new(1.0_f32, c.border()),
        inner_margin: Margin::ZERO,
        shadow: epaint::Shadow {
            offset: Vec2::new(0.0, 10.0),
            blur: 28.0,
            spread: 0.0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 125),
        },
        ..Default::default()
    }
}

// ── 1. Hızlı Bakış (Space QuickLook) ─────────────────────────────────────────

pub fn render_quick_look(
    ctx: &Context,
    t: &AexTheme,
    state: &mut AppState,
    path: &str,
    tx: &Sender<BackendMsg>,
) {
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    let screen = ctx.screen_rect();
    let pw = (screen.width() * 0.68).clamp(440.0, 820.0);
    let ph = (screen.height() * 0.74).clamp(380.0, 620.0);
    let d_rect = Rect::from_center_size(screen.center(), Vec2::new(pw, ph));

    let (closed, anim_t) = render_modal_backdrop(ctx, "quick_look_backdrop", d_rect, state);
    if closed {
        return;
    }

    let entries = state.dir.visible_entries(&state.search.query);
    let cur_idx = entries.iter().position(|e| e.path == path);
    let step_sibling = |delta: isize| -> Option<String> {
        let len = entries.len();
        if len <= 1 {
            return None;
        }
        let idx = cur_idx.unwrap_or(0) as isize;
        let next = (idx + delta).rem_euclid(len as isize) as usize;
        Some(entries[next].path.clone())
    };

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.media_player.stop();
        state.panels.close();
        return;
    }

    let mut switch_to: Option<String> = None;
    if ctx.input(|i| i.key_pressed(Key::ArrowLeft) && !i.modifiers.ctrl && !i.modifiers.alt) {
        switch_to = step_sibling(-1);
    } else if ctx.input(|i| i.key_pressed(Key::ArrowRight) && !i.modifiers.ctrl && !i.modifiers.alt) {
        switch_to = step_sibling(1);
    }

    let fname = Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());

    let slide_y = (1.0 - anim_t) * 14.0;
    egui::Area::new(Id::new("quick_look_modal"))
        .fixed_pos(d_rect.min + Vec2::new(0.0, slide_y))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            overlay_frame(t).show(ui, |ui| {
                ui.set_width(pw);
                ui.set_height(ph);

                egui::Frame {
                    inner_margin: Margin::symmetric(sp.lg, sp.sm + 2.0),
                    fill: Color32::TRANSPARENT,
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}  {}", icon(t, "preview"), fname))
                                .color(c.text_primary())
                                .size(t.typography.size_lg)
                                .strong(),
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("✕").on_hover_text("Kapat (Space / Esc)").clicked() {
                                state.media_player.stop();
                                state.panels.close();
                            }

                            let open_txt_col = {
                                let ac = c.accent();
                                let lum = 0.2126 * (ac.r() as f32) + 0.7152 * (ac.g() as f32) + 0.0722 * (ac.b() as f32);
                                if lum > 155.0 { Color32::from_rgb(20, 22, 30) } else { Color32::WHITE }
                            };
                            if ui
                                .add(
                                    Button::new(RichText::new("Aç").color(open_txt_col).size(t.typography.size_xs).strong())
                                        .fill(c.accent())
                                        .rounding(Rounding::same(s.radius_sm)),
                                )
                                .clicked()
                            {
                                let p = Path::new(path);
                                if p.is_dir() {
                                    state.panels.close();
                                    state.navigate(path.to_string());
                                } else {
                                    let _ = crate::backend::open_with::open_file_smart(path);
                                }
                            }

                            if let Some(next_p) = step_sibling(1) {
                                if ui.small_button("›").on_hover_text("Sonraki (Sağ Ok)").clicked() {
                                    switch_to = Some(next_p);
                                }
                            }
                            if let Some(prev_p) = step_sibling(-1) {
                                if ui.small_button("‹").on_hover_text("Önceki (Sol Ok)").clicked() {
                                    switch_to = Some(prev_p);
                                }
                            }
                        });
                    });
                });

                let r = ui.min_rect();
                ui.painter().hline(r.left()..=r.right(), r.bottom(), Stroke::new(1.0_f32, c.border()));

                egui::Frame {
                    inner_margin: Margin::symmetric(sp.lg, sp.md),
                    fill: Color32::TRANSPARENT,
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(pw - sp.lg * 2.0);
                    ScrollArea::vertical()
                        .id_salt(Id::new("quick_look_scroll").with(path))
                        .max_height((ph - 70.0).max(180.0))
                        .show(ui, |ui| {
                            super::preview_panel::render_path_preview_into_ui(
                                ui,
                                t,
                                state,
                                path,
                                tx,
                                false,
                            );
                        });
                });
            });
        });

    if let Some(next_path) = switch_to {
        state.media_player.stop();
        state.selection.select_only(next_path.clone());
        state.active_preview_path = Some(next_path.clone());
        state.panels.open_quick_look(next_path);
    }
}

// ── 2. İki Dosya Metin Karşılaştırma (Diff Overlay) ───────────────────────────

#[derive(Clone)]
struct DiffUiState {
    left: String,
    right: String,
    only_changes: bool,
    filter: String,
    result: DiffResult,
}

pub fn render_diff_overlay(
    ctx: &Context,
    t: &AexTheme,
    state: &mut AppState,
    left: &str,
    right: &str,
) {
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    let screen = ctx.screen_rect();
    let pw = (screen.width() * 0.80).clamp(520.0, 980.0);
    let ph = (screen.height() * 0.80).clamp(400.0, 680.0);
    let d_rect = Rect::from_center_size(screen.center(), Vec2::new(pw, ph));

    let (closed, anim_t) = render_modal_backdrop(ctx, "diff_modal_backdrop", d_rect, state);
    if closed {
        return;
    }

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.panels.close();
        return;
    }

    let cache_id = Id::new("diff_overlay_cache");
    let mut ds: DiffUiState = ctx.data_mut(|d| {
        if let Some(existing) = d.get_temp::<DiffUiState>(cache_id) {
            if existing.left == left && existing.right == right {
                return existing;
            }
        }
        DiffUiState {
            left: left.to_string(),
            right: right.to_string(),
            only_changes: false,
            filter: String::new(),
            result: compute_text_diff(left, right),
        }
    });

    let left_name = Path::new(left).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| left.to_string());
    let right_name = Path::new(right).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| right.to_string());

    let mut swap_sides = false;
    let mut refresh_diff = false;

    egui::Area::new(Id::new("diff_overlay_modal"))
        .fixed_pos(d_rect.min + Vec2::new(0.0, (1.0 - anim_t) * 14.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            overlay_frame(t).show(ui, |ui| {
                ui.set_width(pw);
                ui.set_height(ph);

                egui::Frame {
                    inner_margin: Margin::symmetric(sp.lg, sp.sm + 2.0),
                    fill: Color32::TRANSPARENT,
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}  Karşılaştırma: {}  vs  {}", icon(t, "compare"), left_name, right_name))
                                .color(c.accent())
                                .size(t.typography.size_lg)
                                .strong(),
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                state.panels.close();
                            }
                            if ui
                                .add(
                                    Button::new(RichText::new("Yenile").color(c.text_secondary()).size(t.typography.size_xs))
                                        .fill(c.bg_surface0())
                                        .rounding(Rounding::same(s.radius_sm)),
                                )
                                .clicked()
                            {
                                refresh_diff = true;
                            }
                            if ui
                                .add(
                                    Button::new(RichText::new("Yönü Çevir").color(c.text_secondary()).size(t.typography.size_xs))
                                        .fill(c.bg_surface0())
                                        .rounding(Rounding::same(s.radius_sm)),
                                )
                                .clicked()
                            {
                                swap_sides = true;
                            }
                        });
                    });

                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("+{} eklenen", ds.result.added))
                                .color(c.success())
                                .size(t.typography.size_xs)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(format!("-{} silinen", ds.result.removed))
                                .color(c.danger())
                                .size(t.typography.size_xs)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(format!("{} aynı", ds.result.same))
                                .color(c.text_hint())
                                .size(t.typography.size_xs),
                        );
                        ui.separator();
                        ui.checkbox(&mut ds.only_changes, "Sadece Farklar");
                        ui.add_sized(
                            [180.0, 22.0],
                            TextEdit::singleline(&mut ds.filter).hint_text("Satır ara..."),
                        );
                        if ds.result.truncated {
                            ui.label(
                                RichText::new("(Büyük dosya — ilk kısım gösteriliyor)")
                                    .color(c.warning())
                                    .size(10.0),
                            );
                        }
                    });
                });

                let r = ui.min_rect();
                ui.painter().hline(r.left()..=r.right(), r.bottom(), Stroke::new(1.0_f32, c.border()));

                egui::Frame {
                    inner_margin: Margin::symmetric(sp.md, sp.sm),
                    fill: Color32::TRANSPARENT,
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(pw - sp.md * 2.0);
                    if let Some(ref err) = ds.result.error {
                        ui.add_space(20.0);
                        ui.label(RichText::new(err).color(c.danger()).size(t.typography.size_sm));
                        return;
                    }

                    let q = ds.filter.trim().to_lowercase();
                    ScrollArea::both()
                        .id_salt("diff_lines_scroll")
                        .max_height((ph - 108.0).max(180.0))
                        .show(ui, |ui| {
                            for line in &ds.result.lines {
                                if ds.only_changes && line.kind == DiffKind::Same {
                                    continue;
                                }
                                if !q.is_empty() && !line.text.to_lowercase().contains(&q) {
                                    continue;
                                }

                                let (bg, marker, txt_col) = match line.kind {
                                    DiffKind::Added => (
                                        Color32::from_rgba_unmultiplied(c.success().r(), c.success().g(), c.success().b(), 30),
                                        "+",
                                        c.success(),
                                    ),
                                    DiffKind::Removed => (
                                        Color32::from_rgba_unmultiplied(c.danger().r(), c.danger().g(), c.danger().b(), 30),
                                        "-",
                                        c.danger(),
                                    ),
                                    DiffKind::Same => (Color32::TRANSPARENT, " ", c.text_secondary()),
                                };

                                let lno = line.left_no.map(|n| format!("{:>4}", n)).unwrap_or_else(|| "    ".into());
                                let rno = line.right_no.map(|n| format!("{:>4}", n)).unwrap_or_else(|| "    ".into());
                                Frame::none().fill(bg).inner_margin(Margin::symmetric(6.0, 1.5)).show(ui, |ui| {
                                    ui.set_min_width(pw - sp.md * 2.0 - 20.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{} {} {}", lno, rno, marker))
                                                .color(c.text_hint())
                                                .size(11.5)
                                                .family(FontFamily::Monospace),
                                        );
                                        ui.label(
                                            RichText::new(&line.text)
                                                .color(txt_col)
                                                .size(11.5)
                                                .family(FontFamily::Monospace),
                                        );
                                    });
                                });
                            }
                        });
                });
            });
        });

    if refresh_diff {
        ds.result = compute_text_diff(left, right);
    }
    ctx.data_mut(|d| d.insert_temp(cache_id, ds));

    if swap_sides {
        state.panels.open_diff(right.to_string(), left.to_string());
    }
}

// ── 3. Komut Paleti (Ctrl+Shift+P) ───────────────────────────────────────────

#[derive(Clone)]
enum PaletteAction {
    Navigate(String),
    View(ViewMode),
    SwitchTheme(String),
    RunPlugin(crate::backend::plugins::LoadedPlugin),
    OpenStorage,
    OpenDevices,
    OpenPlugins,
    OpenCommands,
    OpenSettings,
    OpenNetwork,
    OpenMount,
    ToggleDualPane,
    TogglePreview,
    ToggleTerminal,
    ToggleHidden,
    ApplyPreset(crate::state::WorkspacePresetKind),
    SaveCustomPreset,
    QuickLookSelected,
    DiffSelected,
    Refresh,
}

struct PaletteEntry {
    category: &'static str,
    title: String,
    subtitle: String,
    icon_name: &'static str,
    action: PaletteAction,
}

#[derive(Clone, Default)]
struct PaletteUiState {
    query: String,
    selected_idx: usize,
    needs_focus: bool,
}

pub fn render_command_palette(
    ctx: &Context,
    t: &AexTheme,
    state: &mut AppState,
    theme_engine: &mut ThemeEngine,
    tx: &Sender<BackendMsg>,
) {
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    let screen = ctx.screen_rect();
    let pw = 580.0_f32.min((screen.width() - 40.0).max(320.0));
    let ph = 430.0_f32.min((screen.height() - 80.0).max(260.0));
    let top_pos = Pos2::new(screen.center().x - pw / 2.0, (screen.top() + 72.0).min(screen.center().y - ph / 2.0));
    let d_rect = Rect::from_min_size(top_pos, Vec2::new(pw, ph));

    let (closed, anim_t) = render_modal_backdrop(ctx, "cmd_palette_backdrop", d_rect, state);
    if closed {
        return;
    }

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.panels.close();
        return;
    }

    let ui_id = Id::new("command_palette_ui_state");
    let mut ps: PaletteUiState = ctx.data_mut(|d| {
        d.get_temp(ui_id).unwrap_or_else(|| PaletteUiState {
            query: String::new(),
            selected_idx: 0,
            needs_focus: true,
        })
    });

    let all_entries = build_palette_entries(state);
    let q = ps.query.trim().to_lowercase();
    let mut filtered: Vec<PaletteEntry> = all_entries
        .into_iter()
        .filter(|e| {
            q.is_empty()
                || e.title.to_lowercase().contains(&q)
                || e.subtitle.to_lowercase().contains(&q)
                || e.category.to_lowercase().contains(&q)
        })
        .collect();
    filtered.truncate(50);

    if filtered.is_empty() {
        ps.selected_idx = 0;
    } else if ps.selected_idx >= filtered.len() {
        ps.selected_idx = filtered.len() - 1;
    }

    if ctx.input(|i| i.key_pressed(Key::ArrowDown)) && !filtered.is_empty() {
        ps.selected_idx = (ps.selected_idx + 1) % filtered.len();
    } else if ctx.input(|i| i.key_pressed(Key::ArrowUp)) && !filtered.is_empty() {
        ps.selected_idx = if ps.selected_idx == 0 { filtered.len() - 1 } else { ps.selected_idx - 1 };
    }

    let enter_pressed = ctx.input(|i| i.key_pressed(Key::Enter));
    let mut triggered_action: Option<PaletteAction> = None;

    egui::Area::new(Id::new("cmd_palette_modal"))
        .fixed_pos(d_rect.min + Vec2::new(0.0, (1.0 - anim_t) * 14.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            overlay_frame(t).show(ui, |ui| {
                ui.set_width(pw);
                ui.set_height(ph);

                egui::Frame {
                    inner_margin: Margin::symmetric(sp.md, sp.sm + 2.0),
                    fill: Color32::TRANSPARENT,
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icon(t, "search")).color(c.accent()).size(16.0));
                        let te_resp = ui.add_sized(
                            [pw - 68.0, 28.0],
                            TextEdit::singleline(&mut ps.query)
                                .hint_text("Komut, klasör, görünüm, tema veya eklenti ara...")
                                .frame(false),
                        );
                        if ps.needs_focus {
                            te_resp.request_focus();
                            ps.needs_focus = false;
                        }
                        if te_resp.changed() {
                            ps.selected_idx = 0;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                state.panels.close();
                            }
                        });
                    });
                });

                let r = ui.min_rect();
                ui.painter().hline(r.left()..=r.right(), r.bottom(), Stroke::new(1.0_f32, c.border()));

                egui::Frame {
                    inner_margin: Margin::symmetric(sp.sm, sp.xs),
                    fill: Color32::TRANSPARENT,
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(pw - sp.sm * 2.0);
                    ScrollArea::vertical()
                        .id_salt("cmd_palette_results_scroll")
                        .max_height((ph - 62.0).max(160.0))
                        .show(ui, |ui| {
                            if filtered.is_empty() {
                                ui.add_space(24.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(RichText::new("Eşleşen komut bulunamadı").color(c.text_hint()));
                                });
                                return;
                            }

                            for (idx, item) in filtered.iter().enumerate() {
                                let selected = idx == ps.selected_idx;
                                let row_w = ui.available_width().max(240.0);
                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 34.0), Sense::click());
                                if ui.is_rect_visible(rect) {
                                    if selected {
                                        let bg = Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 50);
                                        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), bg);
                                        ui.painter().rect_stroke(rect, Rounding::same(s.radius_sm), Stroke::new(1.0_f32, c.accent()));
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), c.bg_surface0());
                                    }

                                    ui.painter().text(
                                        Pos2::new(rect.min.x + 10.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        icon(t, item.icon_name),
                                        FontId::new(14.0, FontFamily::Proportional),
                                        if selected { c.accent() } else { c.text_secondary() },
                                    );
                                    ui.painter().text(
                                        Pos2::new(rect.min.x + 34.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &item.title,
                                        FontId::new(t.typography.size_sm, FontFamily::Proportional),
                                        c.text_primary(),
                                    );
                                    ui.painter().text(
                                        Pos2::new(rect.max.x - 10.0, rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        format!("{} · {}", item.category, item.subtitle),
                                        FontId::new(10.5, FontFamily::Proportional),
                                        c.text_hint(),
                                    );
                                }
                                if resp.hovered() {
                                    ps.selected_idx = idx;
                                }
                                if resp.clicked() {
                                    triggered_action = Some(item.action.clone());
                                }
                                ui.add_space(2.0);
                            }
                        });
                });
            });
        });

    if triggered_action.is_none() && enter_pressed {
        if let Some(item) = filtered.get(ps.selected_idx) {
            triggered_action = Some(item.action.clone());
        }
    }

    if let Some(act) = triggered_action {
        ps.query.clear();
        ps.selected_idx = 0;
        ps.needs_focus = true;
        ctx.data_mut(|d| d.insert_temp(ui_id, ps));
        state.panels.close();
        execute_palette_action(act, state, theme_engine, ctx, tx);
    } else if state.panels.active != ActivePanel::CommandPalette {
        ps.query.clear();
        ps.selected_idx = 0;
        ps.needs_focus = true;
        ctx.data_mut(|d| d.insert_temp(ui_id, ps));
    } else {
        ctx.data_mut(|d| d.insert_temp(ui_id, ps));
    }
}

fn build_palette_entries(state: &AppState) -> Vec<PaletteEntry> {
    let mut items = vec![
        PaletteEntry { category: "Araç", title: "Depolama, Duplicate & Temizlik".into(), subtitle: "Treemap, yinelenen dosya ve temizlik".into(), icon_name: "disk", action: PaletteAction::OpenStorage },
        PaletteEntry { category: "Araç", title: "Devices (Diskler & Aygıtlar)".into(), subtitle: "Bağlı sürücüler".into(), icon_name: "drive", action: PaletteAction::OpenDevices },
        PaletteEntry { category: "Araç", title: "Harici Eklentiler (Plugins)".into(), subtitle: "Yüklü eklentileri yönet/çalıştır".into(), icon_name: "plugin", action: PaletteAction::OpenPlugins },
        PaletteEntry { category: "Görünüm", title: "Grid Görünümü (Ctrl+1)".into(), subtitle: "Izgara".into(), icon_name: "grid", action: PaletteAction::View(ViewMode::Grid) },
        PaletteEntry { category: "Görünüm", title: "List Görünümü (Ctrl+2)".into(), subtitle: "Ayrıntılı liste".into(), icon_name: "list", action: PaletteAction::View(ViewMode::List) },
        PaletteEntry { category: "Görünüm", title: "Compact Görünümü (Ctrl+3)".into(), subtitle: "Sıkışık sütun".into(), icon_name: "compact", action: PaletteAction::View(ViewMode::Compact) },
        PaletteEntry { category: "Görünüm", title: "Miller Columns (Ctrl+4)".into(), subtitle: "Hiyerarşik sütunlar".into(), icon_name: "columns", action: PaletteAction::View(ViewMode::Columns) },
        PaletteEntry { category: "Panel", title: "Dual Pane Aç / Kapat (Ctrl+P)".into(), subtitle: "Çift panel".into(), icon_name: "folder_open", action: PaletteAction::ToggleDualPane },
        PaletteEntry { category: "Panel", title: "Önizleme Panelini Aç / Kapat".into(), subtitle: "Sağ önizleme".into(), icon_name: "preview", action: PaletteAction::TogglePreview },
        PaletteEntry { category: "Panel", title: "Terminal Aç / Kapat".into(), subtitle: "Alt terminal".into(), icon_name: "terminal", action: PaletteAction::ToggleTerminal },
        PaletteEntry { category: "Düzen", title: "Sade Düzen (Tek Panel)".into(), subtitle: "Temiz çalışma alanı".into(), icon_name: "grid", action: PaletteAction::ApplyPreset(crate::state::WorkspacePresetKind::Simple) },
        PaletteEntry { category: "Düzen", title: "Kodlama Düzeni (Çift Panel + Terminal)".into(), subtitle: "Geliştirici profili".into(), icon_name: "columns", action: PaletteAction::ApplyPreset(crate::state::WorkspacePresetKind::Coding) },
        PaletteEntry { category: "Düzen", title: "Medya Düzeni (Büyük Izgara + Önizleme)".into(), subtitle: "Görsel / video profili".into(), icon_name: "preview", action: PaletteAction::ApplyPreset(crate::state::WorkspacePresetKind::Media) },
        PaletteEntry { category: "Düzen", title: "Özel Düzeni Uygula".into(), subtitle: "Kayıtlı profil".into(), icon_name: "star", action: PaletteAction::ApplyPreset(crate::state::WorkspacePresetKind::Custom) },
        PaletteEntry { category: "Düzen", title: "Geçerli Düzeni 'Özel' Olarak Kaydet".into(), subtitle: "Ayarlara kaydet".into(), icon_name: "star", action: PaletteAction::SaveCustomPreset },
        PaletteEntry { category: "Eylem", title: "Seçili Öğede Hızlı Bakış (Space)".into(), subtitle: "QuickLook modal".into(), icon_name: "preview", action: PaletteAction::QuickLookSelected },
        PaletteEntry { category: "Eylem", title: "Seçili 2 Dosyayı Karşılaştır (Diff)".into(), subtitle: "Satır bazlı fark".into(), icon_name: "compare", action: PaletteAction::DiffSelected },
        PaletteEntry { category: "Eylem", title: "Gizli Dosyaları Göster / Gizle (Ctrl+H)".into(), subtitle: "Dotfiles".into(), icon_name: "visible", action: PaletteAction::ToggleHidden },
        PaletteEntry { category: "Eylem", title: "Yenile (F5)".into(), subtitle: "Dizini yeniden yükle".into(), icon_name: "refresh", action: PaletteAction::Refresh },
        PaletteEntry { category: "Panel", title: "Özel Komutlar (Commands)".into(), subtitle: "commands.toml".into(), icon_name: "terminal", action: PaletteAction::OpenCommands },
        PaletteEntry { category: "Panel", title: "Ağ & Uzak Bağlantılar".into(), subtitle: "SFTP / SMB / FTP".into(), icon_name: "network", action: PaletteAction::OpenNetwork },
        PaletteEntry { category: "Panel", title: "Disk Bağlama (Mount)".into(), subtitle: "Disk yöneticisi".into(), icon_name: "mount", action: PaletteAction::OpenMount },
        PaletteEntry { category: "Panel", title: "Ayarlar (Settings)".into(), subtitle: "Tema ve tercihler".into(), icon_name: "settings", action: PaletteAction::OpenSettings },
    ];

    if let Some(home) = dirs::home_dir() {
        let hs = home.to_string_lossy().to_string();
        items.push(PaletteEntry { category: "Konum", title: "Ev Dizini (Home)".into(), subtitle: hs.clone(), icon_name: "home", action: PaletteAction::Navigate(hs) });
    }
    items.push(PaletteEntry { category: "Konum", title: "Kök Dizin (/)".into(), subtitle: "/".into(), icon_name: "folder", action: PaletteAction::Navigate("/".into()) });

    for bm in &state.sidebar.bookmarks {
        items.push(PaletteEntry {
            category: "Yer İmi",
            title: bm.name.clone(),
            subtitle: bm.path.clone(),
            icon_name: "star",
            action: PaletteAction::Navigate(bm.path.clone()),
        });
    }

    for drv in &state.sidebar.drives {
        if !drv.mount_point.is_empty() {
            items.push(PaletteEntry {
                category: "Disk",
                title: if drv.name.trim().is_empty() { drv.mount_point.clone() } else { drv.name.clone() },
                subtitle: drv.mount_point.clone(),
                icon_name: "drive",
                action: PaletteAction::Navigate(drv.mount_point.clone()),
            });
        }
    }

    for tm in crate::theme::list_available_themes() {
        items.push(PaletteEntry {
            category: "Tema",
            title: format!("Tema: {}", tm.name),
            subtitle: tm.id.clone(),
            icon_name: "settings",
            action: PaletteAction::SwitchTheme(tm.id),
        });
    }

    for plug in crate::backend::plugins::discover_plugins() {
        if plug.enabled {
            let sub = if plug.manifest.description.is_empty() {
                plug.manifest.kind.clone()
            } else {
                plug.manifest.description.clone()
            };
            items.push(PaletteEntry {
                category: "Eklenti",
                title: plug.manifest.name.clone(),
                subtitle: sub,
                icon_name: "plugin",
                action: PaletteAction::RunPlugin(plug),
            });
        }
    }

    items
}

fn execute_palette_action(
    action: PaletteAction,
    state: &mut AppState,
    theme_engine: &mut ThemeEngine,
    ctx: &Context,
    tx: &Sender<BackendMsg>,
) {
    match action {
        PaletteAction::Navigate(path) => state.navigate(path),
        PaletteAction::View(vm) => state.set_view_mode_for_current_dir(vm),
        PaletteAction::SwitchTheme(id) => {
            theme_engine.switch_to(&id, ctx);
            state.notify.info(format!("Tema değiştirildi: {}", id));
        }
        PaletteAction::RunPlugin(plug) => {
            super::plugins_panel::launch_plugin_async(
                plug,
                state.selected_paths(),
                state.active_context_path(),
                tx.clone(),
                ctx.clone(),
            );
        }
        PaletteAction::OpenStorage => state.open_storage_page(None),
        PaletteAction::OpenDevices => state.open_devices_page(),
        PaletteAction::OpenPlugins => state.panels.open_plugins(),
        PaletteAction::OpenCommands => state.panels.open_commands(),
        PaletteAction::OpenSettings => state.panels.open_settings(),
        PaletteAction::OpenNetwork => state.panels.open_network(),
        PaletteAction::OpenMount => state.panels.open_mount(),
        PaletteAction::ToggleDualPane => {
            if state.dual_pane { state.close_dual_pane(); } else { state.open_dual_pane(); }
        }
        PaletteAction::TogglePreview => state.panels.toggle_preview(),
        PaletteAction::ToggleTerminal => {
            let cwd = state.active_context_path();
            state.terminal.toggle(Some(cwd));
        }
        PaletteAction::ToggleHidden => {
            state.dir.show_hidden = !state.dir.show_hidden;
            state.refresh();
        }
        PaletteAction::ApplyPreset(kind) => state.apply_workspace_preset(kind),
        PaletteAction::SaveCustomPreset => {
            state.save_custom_workspace_preset();
        }
        PaletteAction::QuickLookSelected => {
            let target = state.selection.last_clicked.clone().or_else(|| state.selected_paths().into_iter().next());
            if let Some(p) = target {
                state.panels.open_quick_look(p);
            } else {
                state.notify.info("Hızlı Bakış için önce bir dosya seçin".into());
            }
        }
        PaletteAction::DiffSelected => {
            if let Some((l, r)) = state.diff_pair_candidates() {
                state.panels.open_diff(l, r);
            } else {
                state.notify.warning("Karşılaştırmak için 2 dosya seçin (veya çift panelde 1'er dosya seçin)".into());
            }
        }
        PaletteAction::Refresh => state.refresh(),
    }
}
