// src/ui/file_chooser.rs — Floating Dosya Seçici (GTK/Nemo yerine Arch Explorer portal dialog'u)

use egui::*;
use crate::portal::{FileChooserMode, FileChooserResult, FileChooserState, write_chooser_result};
use crate::state::AppState;
use crate::theme::types::AexTheme;
use super::icon;

pub fn render_titlebar(ctx: &Context, t: &AexTheme, state: &mut AppState) {
    let c = &t.colors;
    let sp = &t.spacing;
    let bar_h = 34.0_f32;

    let Some(fc_title) = state.file_chooser.as_ref().map(|fc| fc.spec.title.clone()) else {
        return;
    };
    let mode = state.file_chooser.as_ref().map(|fc| fc.spec.mode).unwrap_or_default();

    let bg = if t.effects.glass_panels {
        Color32::from_rgba_unmultiplied(
            c.bg_crust().r(),
            c.bg_crust().g(),
            c.bg_crust().b(),
            (t.effects.toolbar_opacity * 255.0) as u8,
        )
    } else {
        c.bg_crust()
    };

    egui::TopBottomPanel::top("file_chooser_titlebar")
        .exact_height(bar_h)
        .frame(egui::Frame {
            fill: bg,
            stroke: Stroke::new(1.0_f32, c.border()),
            inner_margin: Margin::symmetric(sp.md, 0.0),
            ..Default::default()
        })
        .show(ctx, |ui| {
            let drag_resp = ui.interact(
                ui.max_rect(),
                Id::new("chooser_titlebar_drag"),
                Sense::click_and_drag(),
            );
            if drag_resp.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }

            ui.horizontal_centered(|ui| {
                ui.label(RichText::new("◈").color(c.accent()).size(14.0).strong());
                ui.add_space(4.0);
                ui.label(
                    RichText::new(fc_title)
                        .color(c.text_primary())
                        .size(t.typography.size_base)
                        .strong(),
                );
                ui.add_space(6.0);

                let badge = match mode {
                    FileChooserMode::SaveFile | FileChooserMode::SaveFiles => "Farklı Kaydet",
                    FileChooserMode::SelectFolder => "Klasör Seç",
                    FileChooserMode::OpenFile => "Dosya Aç",
                };
                egui::Frame {
                    fill: Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 28),
                    rounding: Rounding::same(4.0),
                    stroke: Stroke::new(1.0_f32, c.accent_dim()),
                    inner_margin: Margin::symmetric(6.0, 2.0),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.label(RichText::new(badge).color(c.accent()).size(10.0).strong());
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("✕").color(c.danger()).size(12.5))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .min_size(Vec2::new(26.0, 22.0)),
                        )
                        .on_hover_text("İptal (Esc)")
                        .clicked()
                    {
                        cancel_chooser(ctx, state);
                    }

                    let prev_open = state.panels.is_preview_open();
                    let prev_col = if prev_open { c.accent() } else { c.text_hint() };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(format!("{} Önizleme", icon(t, "preview"))).color(prev_col).size(11.0))
                                .fill(if prev_open {
                                    Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 28)
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(4.0)),
                        )
                        .clicked()
                    {
                        state.panels.toggle_preview();
                    }
                });
            });
        });
}

pub fn render_bottom_bar(ctx: &Context, t: &AexTheme, state: &mut AppState) {
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    if let Some(ref mut fc) = state.file_chooser {
        if fc.finished {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if !fc.accepted_paths.is_empty() {
            let paths = std::mem::take(&mut fc.accepted_paths);
            finish_with_paths(ctx, fc, paths);
            return;
        }
    }

    let ctx_wants_kbd = ctx.wants_keyboard_input();
    let Some(fc_snapshot) = state.file_chooser.clone() else {
        return;
    };

    let bg = if t.effects.glass_panels {
        Color32::from_rgba_unmultiplied(
            c.bg_mantle().r(),
            c.bg_mantle().g(),
            c.bg_mantle().b(),
            (t.effects.panel_opacity * 255.0).max(230.0) as u8,
        )
    } else {
        c.bg_mantle()
    };

    let mut confirm_clicked = false;
    let mut cancel_clicked = false;
    let mut new_filter_idx = fc_snapshot.selected_filter_idx;
    let mut new_filename = fc_snapshot.filename_input.clone();

    egui::TopBottomPanel::bottom("file_chooser_bottom_bar")
        .exact_height(88.0)
        .frame(egui::Frame {
            fill: bg,
            stroke: Stroke::new(1.0_f32, c.border()),
            inner_margin: Margin::symmetric(sp.md, 10.0),
            ..Default::default()
        })
        .show(ctx, |ui| {
            // Üst satır: Dosya Adı / Seçim Kutusu + Tür Filtresi Combo
            ui.horizontal(|ui| {
                let lbl = match fc_snapshot.spec.mode {
                    FileChooserMode::SelectFolder => "Klasör:",
                    FileChooserMode::SaveFile | FileChooserMode::SaveFiles => "Dosya adı:",
                    FileChooserMode::OpenFile => "Seçilen:",
                };
                ui.label(RichText::new(lbl).color(c.text_secondary()).size(t.typography.size_sm).strong());
                ui.add_space(4.0);

                let has_filters = !fc_snapshot.spec.filters.is_empty();
                let filter_w = if has_filters { 210.0_f32 } else { 0.0_f32 };
                let input_w = (ui.available_width() - filter_w - 16.0).max(160.0);

                let te = ui.add_sized(
                    Vec2::new(input_w, 26.0),
                    egui::TextEdit::singleline(&mut new_filename)
                        .hint_text(if fc_snapshot.spec.mode == FileChooserMode::SaveFile {
                            "Kaydedilecek dosya adını girin…"
                        } else if fc_snapshot.spec.directory {
                            "Açık klasör veya alt klasör…"
                        } else {
                            "Dosya seçin veya yol yazın…"
                        })
                        .font(FontId::new(t.typography.size_sm, FontFamily::Proportional)),
                );
                if te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    confirm_clicked = true;
                }

                if has_filters {
                    ui.add_space(6.0);
                    render_filter_dropdown_button(
                        ui,
                        t,
                        &fc_snapshot.spec.filters,
                        &mut new_filter_idx,
                        filter_w - 8.0,
                    );
                }
            });

            ui.add_space(8.0);

            // Alt satır: Seçili bilgi/hata + İptal / Onay butonları
            ui.horizontal(|ui| {
                if let Some(ref err) = fc_snapshot.error {
                    ui.label(RichText::new(err).color(c.danger()).size(t.typography.size_xs));
                } else {
                    let sel_count = state.selection.count();
                    let status_txt = if fc_snapshot.spec.directory {
                        format!("Hedef: {}", state.nav.current_path)
                    } else if sel_count > 1 {
                        format!("{} dosya seçildi", sel_count)
                    } else if sel_count == 1 {
                        format!("Seçildi: {}", state.selected_paths().first().cloned().unwrap_or_default())
                    } else {
                        format!("Konum: {}", state.nav.current_path)
                    };
                    ui.label(
                        RichText::new(status_txt)
                            .color(c.text_hint())
                            .size(t.typography.size_xs),
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let confirm_btn = egui::Button::new(
                        RichText::new(&fc_snapshot.spec.accept_label)
                            .color(c.bg_base())
                            .size(t.typography.size_sm)
                            .strong(),
                    )
                    .fill(c.accent())
                    .rounding(Rounding::same(s.radius_sm))
                    .min_size(Vec2::new(96.0, 28.0));

                    if ui.add(confirm_btn).clicked() {
                        confirm_clicked = true;
                    }

                    ui.add_space(6.0);
                    let cancel_btn = egui::Button::new(
                        RichText::new("İptal")
                            .color(c.text_secondary())
                            .size(t.typography.size_sm),
                    )
                    .fill(c.bg_surface1())
                    .stroke(Stroke::new(1.0_f32, c.border()))
                    .rounding(Rounding::same(s.radius_sm))
                    .min_size(Vec2::new(76.0, 28.0));
                    if ui.add(cancel_btn).clicked() {
                        cancel_clicked = true;
                    }
                });
            });
        });

    if let Some(ref mut fc) = state.file_chooser {
        if new_filter_idx != fc.selected_filter_idx {
            fc.selected_filter_idx = new_filter_idx;
            state.dir.last_entries_ptr = 0;
        }
        if new_filename != fc.filename_input {
            fc.filename_input = new_filename;
            fc.error = None;
        }
    }

    if !ctx_wants_kbd
        && state.rename_target.is_none()
        && !state.search.active
        && ui_confirm_key_pressed(ctx)
        && state.selected_paths().len() > 1
    {
        confirm_clicked = true;
    }

    if cancel_clicked {
        cancel_chooser(ctx, state);
    } else if confirm_clicked {
        confirm_chooser(ctx, state);
    }
}

fn ui_confirm_key_pressed(ctx: &Context) -> bool {
    ctx.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.alt)
}

pub fn sync_chooser_filename_from_selection(state: &mut AppState, sel_paths: &[String]) {
    let Some(ref mut fc) = state.file_chooser else { return; };
    if sel_paths.is_empty() {
        return;
    }
    if fc.spec.mode == FileChooserMode::SaveFile || fc.spec.mode == FileChooserMode::SaveFiles {
        if sel_paths.len() == 1 {
            let p = std::path::Path::new(&sel_paths[0]);
            if !p.is_dir() {
                if let Some(name) = p.file_name() {
                    fc.filename_input = name.to_string_lossy().to_string();
                    fc.error = None;
                }
            }
        }
    } else if fc.spec.directory {
        if sel_paths.len() == 1 {
            fc.filename_input = sel_paths[0].clone();
            fc.error = None;
        }
    } else if sel_paths.len() == 1 {
        let p = std::path::Path::new(&sel_paths[0]);
        if !p.is_dir() {
            if let Some(name) = p.file_name() {
                fc.filename_input = name.to_string_lossy().to_string();
                fc.error = None;
            }
        }
    } else {
        let names: Vec<String> = sel_paths
            .iter()
            .filter(|s| !std::path::Path::new(s).is_dir())
            .filter_map(|s| std::path::Path::new(s).file_name().map(|n| format!("\"{}\"", n.to_string_lossy())))
            .collect();
        if !names.is_empty() {
            fc.filename_input = names.join(" ");
            fc.error = None;
        }
    }
}

pub fn confirm_chooser(ctx: &Context, state: &mut AppState) {
    let sel_paths = state.selected_paths();
    let cur_dir = state.nav.current_path.clone();

    let Some(ref mut fc) = state.file_chooser else { return; };

    match fc.spec.mode {
        FileChooserMode::SelectFolder => {
            let chosen = if sel_paths.len() == 1 && std::path::Path::new(&sel_paths[0]).is_dir() {
                sel_paths[0].clone()
            } else {
                let raw = fc.filename_input.trim();
                if !raw.is_empty() && std::path::Path::new(raw).is_dir() {
                    raw.to_string()
                } else {
                    cur_dir
                }
            };
            finish_with_paths(ctx, fc, vec![chosen]);
        }
        FileChooserMode::SaveFile | FileChooserMode::SaveFiles => {
            let raw = fc.filename_input.trim();
            if raw.is_empty() {
                fc.error = Some("Lütfen bir dosya adı girin.".to_string());
                return;
            }
            let target = if raw.starts_with('/') {
                std::path::PathBuf::from(raw)
            } else {
                std::path::Path::new(&cur_dir).join(raw)
            };
            finish_with_paths(ctx, fc, vec![target.to_string_lossy().to_string()]);
        }
        FileChooserMode::OpenFile => {
            // Eğer seçilenler içinde dosya varsa onları döndür
            let selected_files: Vec<String> = sel_paths
                .iter()
                .filter(|p| !std::path::Path::new(p).is_dir())
                .cloned()
                .collect();
            if !selected_files.is_empty() {
                let out = if fc.spec.multiple {
                    selected_files
                } else {
                    vec![selected_files[0].clone()]
                };
                finish_with_paths(ctx, fc, out);
                return;
            }

            // Yalnızca tek klasör seçiliyse içine gir
            if sel_paths.len() == 1 && std::path::Path::new(&sel_paths[0]).is_dir() {
                let nav_target = sel_paths[0].clone();
                state.navigate(nav_target);
                return;
            }

            // Metin kutusunda geçerli bir dosya varsa onu aç
            let raw = fc.filename_input.trim();
            if !raw.is_empty() && !raw.starts_with('"') {
                let candidate = if raw.starts_with('/') {
                    std::path::PathBuf::from(raw)
                } else {
                    std::path::Path::new(&cur_dir).join(raw)
                };
                if candidate.is_file() {
                    finish_with_paths(ctx, fc, vec![candidate.to_string_lossy().to_string()]);
                    return;
                } else if candidate.is_dir() {
                    state.navigate(candidate.to_string_lossy().to_string());
                    return;
                }
            }

            fc.error = Some("Lütfen en az bir dosya seçin.".to_string());
        }
    }
}

fn finish_with_paths(ctx: &Context, fc: &mut FileChooserState, paths: Vec<String>) {
    let filter_name = fc.active_filter().map(|f| f.name.clone());
    fc.accepted_paths = paths.clone();
    fc.finished = true;
    write_chooser_result(
        &fc.spec,
        &FileChooserResult {
            accepted: !paths.is_empty(),
            paths,
            current_filter: filter_name,
        },
    );
    ctx.send_viewport_cmd(ViewportCommand::Close);
}

pub fn cancel_chooser(ctx: &Context, state: &mut AppState) {
    if let Some(ref mut fc) = state.file_chooser {
        if !fc.finished {
            fc.finished = true;
            fc.accepted_paths.clear();
            write_chooser_result(
                &fc.spec,
                &FileChooserResult {
                    accepted: false,
                    paths: Vec::new(),
                    current_filter: None,
                },
            );
        }
    }
    ctx.send_viewport_cmd(ViewportCommand::Close);
}

const CHOOSER_FILTER_POPUP_OPEN_KEY: &str = "chooser_filter_popup_open";
const CHOOSER_FILTER_POPUP_JUST_TOGGLED_KEY: &str = "chooser_filter_popup_just_toggled";

pub fn is_filter_popup_open(ctx: &Context) -> bool {
    ctx.data_mut(|d| d.get_temp::<bool>(Id::new(CHOOSER_FILTER_POPUP_OPEN_KEY)).unwrap_or(false))
}

pub fn close_filter_popup(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(Id::new(CHOOSER_FILTER_POPUP_OPEN_KEY), false));
}

fn summarize_filter_patterns(patterns: &[String]) -> (String, String) {
    if patterns.is_empty() {
        return ("*".to_string(), "Tüm dosyalar".to_string());
    }
    let full = patterns.join(", ");
    let compact = if patterns.len() <= 2 {
        let joined = patterns.join(" ");
        truncate_chars(&joined, 18)
    } else {
        format!("{} +{}", truncate_chars(&patterns[0], 9), patterns.len() - 1)
    };
    (compact, full)
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let head: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", head)
    }
}

fn render_filter_option_row(
    ui: &mut Ui,
    t: &AexTheme,
    label: &str,
    badge: &str,
    hover_full: &str,
    active: bool,
) -> bool {
    let c = &t.colors;
    let s = &t.shape;
    let row_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 26.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if active {
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 32)
        } else if resp.hovered() {
            c.bg_surface1()
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if active {
            Stroke::new(1.0_f32, c.accent())
        } else {
            Stroke::NONE
        };
        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), fill);
        if stroke != Stroke::NONE {
            ui.painter().rect_stroke(rect, Rounding::same(s.radius_sm), stroke);
        }

        let check_col = if active { c.accent() } else { Color32::TRANSPARENT };
        ui.painter().text(
            Pos2::new(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            "✓",
            FontId::new(11.0, FontFamily::Proportional),
            check_col,
        );

        let badge_w = if badge.is_empty() { 0.0 } else { (badge.chars().count() as f32 * 5.8 + 14.0).min(108.0) };
        let label_max_chars = ((rect.width() - badge_w - 32.0) / 6.2).floor().max(8.0) as usize;
        let lbl_col = if active { c.text_primary() } else { c.text_secondary() };
        ui.painter().text(
            Pos2::new(rect.left() + 24.0, rect.center().y),
            Align2::LEFT_CENTER,
            truncate_chars(label, label_max_chars),
            FontId::new(t.typography.size_xs, FontFamily::Proportional),
            lbl_col,
        );

        if !badge.is_empty() {
            let b_rect = Rect::from_min_max(
                Pos2::new((rect.right() - badge_w - 4.0).max(rect.left() + 80.0), rect.center().y - 8.5),
                Pos2::new(rect.right() - 4.0, rect.center().y + 8.5),
            );
            ui.painter().rect_filled(
                b_rect,
                Rounding::same(s.radius_sm),
                if active {
                    Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 24)
                } else {
                    c.bg_surface0()
                },
            );
            ui.painter().text(
                b_rect.center(),
                Align2::CENTER_CENTER,
                badge,
                FontId::new(9.5, FontFamily::Monospace),
                if active { c.accent() } else { c.text_hint() },
            );
        }
    }

    if !hover_full.is_empty() && hover_full != label {
        resp.on_hover_text(format!("{}\n{}", label, hover_full)).clicked()
    } else {
        resp.clicked()
    }
}

fn render_filter_dropdown_button(
    ui: &mut Ui,
    t: &AexTheme,
    filters: &[crate::portal::FileFilterSpec],
    selected_idx: &mut Option<usize>,
    btn_w: f32,
) {
    let c = &t.colors;
    let s = &t.shape;
    let open_id = Id::new(CHOOSER_FILTER_POPUP_OPEN_KEY);
    let toggled_id = Id::new(CHOOSER_FILTER_POPUP_JUST_TOGGLED_KEY);

    let mut is_open: bool = ui.ctx().data_mut(|d| d.get_temp(open_id).unwrap_or(false));
    let cur_flt = selected_idx.and_then(|i| filters.get(i));
    let cur_name = cur_flt.map(|f| f.name.as_str()).unwrap_or("Tüm Dosyalar");
    let (_, cur_full) = cur_flt
        .map(|f| summarize_filter_patterns(&f.patterns))
        .unwrap_or_else(|| ("*".into(), "Tüm dosyalar (*)".into()));

    let (btn_rect, btn_resp) = ui.allocate_exact_size(Vec2::new(btn_w.max(120.0), 26.0), Sense::click());
    if ui.is_rect_visible(btn_rect) {
        let fill = if is_open || btn_resp.hovered() {
            c.bg_surface2()
        } else {
            c.bg_surface1()
        };
        let border = if is_open { c.accent() } else { c.border() };
        ui.painter().rect_filled(btn_rect, Rounding::same(s.radius_sm), fill);
        ui.painter().rect_stroke(btn_rect, Rounding::same(s.radius_sm), Stroke::new(1.0_f32, border));

        ui.painter().text(
            Pos2::new(btn_rect.left() + 9.0, btn_rect.center().y),
            Align2::LEFT_CENTER,
            "\u{f0b0}",
            FontId::new(10.5, FontFamily::Monospace),
            if is_open { c.accent() } else { c.text_hint() },
        );

        let max_chars = ((btn_rect.width() - 46.0) / 6.2).floor().max(8.0) as usize;
        ui.painter().text(
            Pos2::new(btn_rect.left() + 26.0, btn_rect.center().y),
            Align2::LEFT_CENTER,
            truncate_chars(cur_name, max_chars),
            FontId::new(t.typography.size_xs, FontFamily::Proportional),
            c.text_primary(),
        );

        ui.painter().text(
            Pos2::new(btn_rect.right() - 10.0, btn_rect.center().y),
            Align2::CENTER_CENTER,
            if is_open { "▴" } else { "▾" },
            FontId::new(11.0, FontFamily::Proportional),
            if is_open { c.accent() } else { c.text_hint() },
        );
    }

    let clicked = btn_resp
        .on_hover_text(format!("Filtre: {} ({})", cur_name, cur_full))
        .clicked();
    if clicked {
        is_open = !is_open;
        ui.ctx().data_mut(|d| {
            d.insert_temp(open_id, is_open);
            d.insert_temp(toggled_id, true);
        });
    }

    if !is_open {
        return;
    }

    let screen = ui.ctx().screen_rect();
    let popup_w = 276.0_f32.clamp(btn_w, (screen.width() - 16.0).max(btn_w));
    let popup_x = (btn_rect.right() - popup_w).clamp(8.0, (screen.width() - popup_w - 8.0).max(8.0));
    let anchor_y = (btn_rect.top() - 6.0).max(76.0);
    let max_scroll_h = (anchor_y - 44.0).clamp(96.0, 230.0);

    let mut close_now = false;
    let mut popup_outer_rect = Rect::NOTHING;

    egui::Area::new(Id::new("chooser_filter_popup_area"))
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(Pos2::new(popup_x, anchor_y))
        .order(Order::Foreground)
        .show(ui.ctx(), |ui| {
            let frame_resp = egui::Frame {
                fill: c.bg_mantle(),
                rounding: Rounding::same(s.radius_md),
                stroke: Stroke::new(1.0_f32, c.accent_dim()),
                shadow: epaint::Shadow {
                    offset: Vec2::new(0.0, 4.0),
                    blur: 14.0,
                    spread: 0.0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 100),
                },
                inner_margin: Margin::same(7.0),
                ..Default::default()
            }
            .show(ui, |ui| {
                ui.set_width(popup_w - 14.0);
                ui.label(
                    RichText::new("DOSYA TÜRÜ FİLTRESİ")
                        .size(9.5)
                        .color(c.text_hint())
                        .strong(),
                );
                ui.add_space(3.0);
                ui.painter().hline(
                    ui.cursor().left()..=ui.cursor().right(),
                    ui.cursor().top(),
                    Stroke::new(1.0_f32, c.border()),
                );
                ui.add_space(4.0);

                ScrollArea::vertical()
                    .id_salt("chooser_filter_popup_scroll")
                    .max_height(max_scroll_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if render_filter_option_row(
                            ui,
                            t,
                            "Tüm Dosyalar",
                            "*",
                            "Tüm dosyalar (*)",
                            selected_idx.is_none(),
                        ) {
                            *selected_idx = None;
                            close_now = true;
                        }
                        for (idx, flt) in filters.iter().enumerate() {
                            let (badge, full) = summarize_filter_patterns(&flt.patterns);
                            if render_filter_option_row(
                                ui,
                                t,
                                &flt.name,
                                &badge,
                                &full,
                                *selected_idx == Some(idx),
                            ) {
                                *selected_idx = Some(idx);
                                close_now = true;
                            }
                        }
                    });
            });
            popup_outer_rect = frame_resp.response.rect;
        });

    let just_toggled: bool = ui.ctx().data_mut(|d| d.get_temp(toggled_id).unwrap_or(false));
    ui.ctx().data_mut(|d| d.remove::<bool>(toggled_id));

    if !just_toggled && ui.input(|i| i.pointer.primary_clicked() || i.pointer.secondary_clicked()) {
        if let Some(pos) = ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos())) {
            if !popup_outer_rect.contains(pos) && !btn_rect.contains(pos) {
                close_now = true;
            }
        }
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        close_now = true;
    }
    if close_now {
        close_filter_popup(ui.ctx());
    }
}
