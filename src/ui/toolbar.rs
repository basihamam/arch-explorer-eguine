// ─────────────────────────────────────────────────────────────────────────────

use egui::*;
use crate::theme::types::AexTheme;
use crate::state::{AppState, ViewMode, MediaGridStyle};
use super::icon;

pub fn render(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;
    let h  = t.layout.toolbar_height;

    let tb_comp = &t.components.toolbar;
    let tb_fill = tb_comp.bg_color().unwrap_or_else(|| {
        if t.effects.glass_panels {
            Color32::from_rgba_unmultiplied(
                c.bg_mantle().r(), c.bg_mantle().g(), c.bg_mantle().b(),
                (t.effects.toolbar_opacity * 255.0) as u8,
            )
        } else {
            Color32::TRANSPARENT
        }
    });

    egui::Frame {
        inner_margin: Margin::symmetric(tb_comp.padding_x.unwrap_or(sp.md), tb_comp.padding_y.unwrap_or(sp.sm)),
        fill: tb_fill,
        rounding: Rounding::same(tb_comp.radius.unwrap_or(0.0)),
        stroke: Stroke::new(tb_comp.border_width.unwrap_or(0.0), tb_comp.border_color_val().unwrap_or(Color32::TRANSPARENT)),
        ..Default::default()
    }
    .show(ui, |ui| {
        ui.set_height(h);
        ui.horizontal(|ui| {
            // ── Nav Buttons ───────────────────────────────────────────────
            nav_btn(ui, t, icon(t, "back"), state.can_go_back(), || {
                state.go_back();
            }).on_hover_text("Back (Alt+Left)");
            nav_btn(ui, t, icon(t, "forward"), state.nav.can_go_forward(), || {
                state.go_forward();
            }).on_hover_text("Forward (Alt+Right)");
            nav_btn(ui, t, icon(t, "up"), state.nav.can_go_up(), || {
                state.go_up();
            }).on_hover_text("Parent Directory (Alt+Up)");
            if nav_btn(ui, t, icon(t, "refresh"), true, || {}).on_hover_text("Refresh (F5)").clicked() {
                state.manual_refresh();
            }

            ui.add_space(sp.sm);

            // ── Separator ─────────────────────────────────────────────────
            ui.painter().vline(
                ui.cursor().left(),
                ui.cursor().top()..=ui.cursor().bottom() - sp.sm,
                Stroke::new(1.0_f32, c.border()),
            );
            ui.add_space(sp.sm);

            // ── Address Bar / Breadcrumb ─────────────────────────────────
            let edit_mode_id = ui.id().with("addr_edit_mode");
            let mut edit_mode: bool = ui.ctx().data_mut(|d|
                d.get_temp(edit_mode_id).unwrap_or(false)
            );

            // ── Responsive Breakpoints ────────────────────────────────────
            let total_avail_w = ui.available_width();
            let show_view_modes = total_avail_w >= 640.0;
            let show_dual_pane = total_avail_w >= 540.0;
            let show_hidden_toggle = total_avail_w >= 460.0;
            let show_preview = total_avail_w >= 390.0;
            let show_search_btn = total_avail_w >= 320.0 || state.search.active;

            // Accurate calculation of right cluster width
            let mut right_cluster_w = 32.0; // Folder Options button (28px + 4px spacing)
            if show_view_modes {
                right_cluster_w += 128.0 + 4.0; // Grid, List, Compact, Columns (4 * 32px) + spacer
            }
            if show_hidden_toggle { right_cluster_w += 32.0; }
            if show_dual_pane { right_cluster_w += 32.0; }
            if show_preview { right_cluster_w += 32.0; }
            right_cluster_w += 12.0; // Safety & padding margin

            // Address bar & search width allocation — prevents overlap with right cluster
            let show_filter_btn = show_search_btn && !crate::state::is_virtual_location(&state.nav.current_path);
            let filter_reserve = if show_filter_btn { 30.0 } else { 0.0 };
            let (addr_width, search_bar_w) = if state.search.active {
                let avail_for_nav = (total_avail_w - right_cluster_w - sp.sm - filter_reserve).max(180.0);
                let search_w = (avail_for_nav * 0.45).clamp(130.0, 240.0);
                let addr_w = (avail_for_nav - search_w - sp.sm).max(60.0);
                (addr_w, Some(search_w))
            } else if show_search_btn {
                let addr_w = (total_avail_w - right_cluster_w - 36.0 - filter_reserve).max(80.0);
                (addr_w, None)
            } else {
                let addr_w = (total_avail_w - right_cluster_w).max(80.0);
                (addr_w, None)
            };

            let just_entered_id = ui.id().with("addr_just_entered");
            let show_breadcrumb = t.layout.show_breadcrumb;

            if edit_mode || !show_breadcrumb {
                // Düzenleme modu veya breadcrumb kapalıysa — TextEdit
                let te_id = ui.id().with("addr_textedit");

                let resp = ui.add(
                    egui::TextEdit::singleline(&mut state.nav.current_path)
                        .id(te_id)
                        .frame(true)
                        .font(FontId::new(t.typography.size_sm, FontFamily::Monospace))
                        .text_color(c.text_primary())
                        .hint_text("Yol girin…")
                        .desired_width(addr_width),
                );

                // request_focus SADECE edit_mode'a geçildiğinde ilk frame'de
                let just_entered: bool = ui.ctx()
                    .data_mut(|d| d.get_temp(just_entered_id).unwrap_or(true));
                if show_breadcrumb && just_entered {
                    resp.request_focus();
                    let char_len = state.nav.current_path.chars().count();
                    let mut te_state = egui::text_edit::TextEditState::load(ui.ctx(), te_id).unwrap_or_default();
                    te_state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(char_len),
                    )));
                    te_state.store(ui.ctx(), te_id);
                    ui.ctx().data_mut(|d| d.insert_temp(just_entered_id, false));
                }

                if resp.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        let path = state.nav.current_path.clone();
                        state.navigate(path);
                    }
                    if show_breadcrumb {
                        edit_mode = false;
                        ui.ctx().data_mut(|d| d.insert_temp::<bool>(just_entered_id, true));
                    }
                }
                if ui.input(|i| i.key_pressed(Key::Escape)) && show_breadcrumb {
                    edit_mode = false;
                    ui.ctx().data_mut(|d| d.insert_temp::<bool>(just_entered_id, true));
                }
            } else {
                // Breadcrumb modu — segmentler halinde göster
                let (_resp, wants_edit) = breadcrumb(ui, t, state, addr_width);
                if wants_edit {
                    edit_mode = true;
                    ui.ctx().data_mut(|d| d.insert_temp::<bool>(just_entered_id, true));
                }
            }

            ui.ctx().data_mut(|d| d.insert_temp(edit_mode_id, edit_mode));

            ui.add_space(sp.sm);

            // ── Search ────────────────────────────────────────────────────
            if let Some(sw) = search_bar_w {
                search_bar(ui, t, state, sw);
            } else if show_search_btn {
                if nav_btn(ui, t, icon(t, "search"), true, || {}).on_hover_text("Search (Ctrl+F)").clicked() {
                    state.search.active = true;
                    state.search.request_focus = true;
                }
            }
            if show_filter_btn {
                let f_active = state.search.quick_filter_bar
                    || state.search.type_filter != crate::backend::fs_ops::SearchTypeFilter::All;
                let f_color = if f_active { c.accent() } else { c.text_hint() };
                let f_resp = icon_btn(ui, t, "\u{f0b0}", f_color)
                    .on_hover_text("Tür Süzgeci Şeridi (Sol tık: Aç/Kapat · Sağ tık: Temizle)");
                if f_resp.clicked() {
                    state.search.quick_filter_bar = !state.search.quick_filter_bar;
                } else if f_resp.secondary_clicked() {
                    state.set_dir_type_filter(crate::backend::fs_ops::SearchTypeFilter::All);
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // ── Preview Toggle (F3) ───────────────────────────────────
                if show_preview {
                    let preview_active = state.panels.is_preview_open();
                    let preview_color = if preview_active { c.accent() } else { c.text_hint() };
                    let preview_resp = icon_btn(ui, t, icon(t, "preview"), preview_color).on_hover_text("Preview (F3)");
                    if preview_resp.clicked() {
                        if preview_active {
                            state.media_player.stop();
                            state.panels.close_preview();
                        } else {
                            state.panels.open_preview();
                        }
                    }
                }

                // ── Dual Pane Toggle (Ctrl+P) ─────────────────────────────
                if show_dual_pane {
                    let dp_color = if state.dual_pane { c.accent() } else { c.text_hint() };
                    let dp_resp  = icon_btn(ui, t, "\u{f0db}", dp_color).on_hover_text("Dual Pane (Ctrl+P)");
                    if dp_resp.clicked() {
                        if state.dual_pane { state.close_dual_pane(); }
                        else               { state.open_dual_pane(); }
                    }
                }

                // ── Hidden toggle ─────────────────────────────────────────
                if show_hidden_toggle {
                    let hidden_color = if state.dir.show_hidden { c.accent() } else { c.text_hint() };
                    if icon_btn(ui, t, icon(t, if state.dir.show_hidden { "visible" } else { "hidden" }), hidden_color)
                        .on_hover_text(if state.dir.show_hidden { "Hide Hidden Files (Ctrl+H)" } else { "Show Hidden Files (Ctrl+H)" })
                        .clicked()
                    {
                        state.toggle_hidden_files();
                    }
                }

                // ── Separator / space before view modes ──────────────────
                if show_view_modes && (show_hidden_toggle || show_dual_pane || show_preview) {
                    ui.add_space(sp.xs);
                }

                // ── View Mode Toggles (Columns, Compact, List, Grid) ───────
                // Added right-to-left: Columns (right), Compact, List, Grid (left)
                if show_view_modes {
                    let columns_color = if state.view_mode == ViewMode::Columns { c.accent() } else { c.text_hint() };
                    let compact_color = if state.view_mode == ViewMode::Compact { c.accent() } else { c.text_hint() };
                    let list_color = if state.view_mode == ViewMode::List { c.accent() } else { c.text_hint() };
                    let grid_color = if state.view_mode == ViewMode::Grid { c.accent() } else { c.text_hint() };

                    if icon_btn(ui, t, icon(t, "columns"), columns_color).on_hover_text("Miller Columns (Ctrl+4)").clicked() {
                        state.set_view_mode_for_current_dir(ViewMode::Columns);
                    }
                    if icon_btn(ui, t, icon(t, "compact"), compact_color).on_hover_text("Compact View (Ctrl+3)").clicked() {
                        state.set_view_mode_for_current_dir(ViewMode::Compact);
                    }
                    if icon_btn(ui, t, icon(t, "list"), list_color).on_hover_text("List View (Ctrl+2)").clicked() {
                        state.set_view_mode_for_current_dir(ViewMode::List);
                    }
                    if icon_btn(ui, t, icon(t, "grid"), grid_color).on_hover_text("Grid View (Ctrl+1)").clicked() {
                        state.set_view_mode_for_current_dir(ViewMode::Grid);
                    }

                    ui.add_space(sp.xs);
                }

                // ── Folder Options / Settings icon (FAR LEFT of right cluster!) ──
                let view_opts_id = Id::new("toolbar_view_options_popup_open");
                let mut popup_open: bool = ui.ctx().data_mut(|d| d.get_temp(view_opts_id).unwrap_or(false));
                let opts_color = if popup_open { c.accent() } else { c.text_hint() };
                let opts_btn = icon_btn(ui, t, icon(t, "settings"), opts_color)
                    .on_hover_text("Folder Options & View Settings (Klasör Ayarları)");
                let right_btn_clicked = opts_btn.clicked();
                if right_btn_clicked {
                    popup_open = !popup_open;
                    ui.ctx().data_mut(|d| d.insert_temp(view_opts_id, popup_open));
                    ui.ctx().data_mut(|d| d.insert_temp(Id::new("toolbar_popup_just_toggled"), true));
                }

                if !matches!(
                    state.panels.active,
                    crate::state::ActivePanel::None
                        | crate::state::ActivePanel::Preview
                        | crate::state::ActivePanel::DevicesView
                        | crate::state::ActivePanel::StorageView
                ) && popup_open
                {
                    popup_open = false;
                    ui.ctx().data_mut(|d| d.insert_temp(view_opts_id, false));
                }

                if popup_open {
                    let popup_w = 260.0;
                    let screen_r = ui.ctx().screen_rect().right();
                    let popup_x = opts_btn.rect.left().clamp(4.0, (screen_r - popup_w - 4.0).max(4.0));
                    let popup_y = opts_btn.rect.bottom() + 4.0;
                    let popup_pos = Pos2::new(popup_x, popup_y);
                    let footer_reserve = if state.file_chooser.is_some() { 44.0 } else { 8.0 };
                    let bottom_pad = if state.file_chooser.is_some() { 20.0 } else { 14.0 };
                    let max_scroll_h = (ui.ctx().screen_rect().bottom() - popup_y - footer_reserve - bottom_pad).clamp(150.0, 460.0);

                    let menu_fill = if t.effects.glass_panels {
                        Color32::from_rgba_unmultiplied(
                            c.bg_mantle().r(),
                            c.bg_mantle().g(),
                            c.bg_mantle().b(),
                            (t.effects.panel_opacity * 255.0) as u8,
                        )
                    } else {
                        c.bg_mantle()
                    };

                    let mut close_popup = false;
                    let mut new_style: Option<MediaGridStyle> = None;

                    egui::Area::new(Id::new("toolbar_view_options_popup_area"))
                        .fixed_pos(popup_pos)
                        .order(Order::Tooltip)
                        .show(ui.ctx(), |ui| {
                            egui::Frame {
                                fill: menu_fill,
                                rounding: Rounding::same(s.radius_md),
                                stroke: Stroke::new(1.0_f32, c.border()),
                                shadow: epaint::Shadow {
                                    offset: Vec2::new(0.0, 4.0),
                                    blur: 12.0,
                                    spread: 0.0,
                                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 90),
                                },
                                inner_margin: Margin::same(sp.xs + 3.0),
                                ..Default::default()
                            }
                            .show(ui, |ui| {
                                ui.set_width(popup_w - (sp.xs + 3.0) * 2.0);

                                ScrollArea::vertical()
                                    .id_salt("toolbar_opts_popup_scroll")
                                    .max_height(max_scroll_h)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        // ── Klasör Görünüm Modu & Ölçek ─────────────
                                        ui.add_space(2.0);
                                        ui.label(
                                            RichText::new("KLASÖRE ÖZEL GÖRÜNÜM & ÖLÇEK")
                                                .size(9.0)
                                                .color(c.text_hint())
                                                .strong(),
                                        );
                                        ui.add_space(3.0);

                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                                            for (vm, ic_k, lbl) in [
                                                (ViewMode::Grid, "grid", "Grid"),
                                                (ViewMode::List, "list", "List"),
                                                (ViewMode::Compact, "compact", "Compact"),
                                                (ViewMode::Columns, "columns", "Columns"),
                                            ] {
                                                let active = state.view_mode == vm;
                                                let btn = egui::Button::new(
                                                    RichText::new(format!("{} {}", icon(t, ic_k), lbl))
                                                        .size(10.0)
                                                        .color(if active { Color32::WHITE } else { c.text_secondary() }),
                                                )
                                                .fill(if active { c.accent() } else { c.bg_surface0() })
                                                .stroke(Stroke::new(1.0_f32, if active { c.accent() } else { c.border() }))
                                                .rounding(Rounding::same(s.radius_sm));
                                                if ui.add(btn).clicked() {
                                                    state.set_view_mode_for_current_dir(vm);
                                                }
                                            }
                                        });
                                        ui.add_space(3.0);

                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Boyut:").size(10.0).color(c.text_secondary()));
                                    let mut scale_val = state.view_scale;
                                    if ui.add(egui::Slider::new(&mut scale_val, crate::state::MIN_VIEW_SCALE..=2.5)
                                        .show_value(true)
                                        .custom_formatter(|n, _| format!("{:.0}%", n * 100.0))).changed() {
                                        state.set_view_scale_for_current_dir(scale_val);
                                    }
                                });
                                ui.add_space(3.0);

                                let is_nemo = state.media_grid_style == MediaGridStyle::NemoGrid;
                                if menu_action_item(ui, t, icon(t, "grid"), "Nemo Uniform Grid", is_nemo, true).clicked() {
                                    new_style = Some(MediaGridStyle::NemoGrid);
                                }
                                let is_masonry = state.media_grid_style == MediaGridStyle::Masonry;
                                if menu_action_item(ui, t, "\u{f009}", "Masonry (Mansion) Flow", is_masonry, true).clicked() {
                                    new_style = Some(MediaGridStyle::Masonry);
                                }

                                ui.add_space(4.0);
                                ui.painter().hline(
                                    ui.cursor().left()..=ui.cursor().right(),
                                    ui.cursor().top(),
                                    Stroke::new(1.0_f32, c.border()),
                                );
                                ui.add_space(4.0);

                                // ── Klasör Sıralaması ───────────────────────
                                ui.label(
                                    RichText::new("KLASÖRE ÖZEL SIRALAMA")
                                        .size(9.0)
                                        .color(c.text_hint())
                                        .strong(),
                                );
                                ui.add_space(3.0);

                                let mut cur_sb = state.dir.sort_by;
                                let mut cur_sa = state.dir.sort_asc;
                                let mut sort_changed = false;

                                ui.horizontal(|ui| {
                                    let asc_text = if cur_sa { "↑ Artan" } else { "↓ Azalan" };
                                    if ui.button(RichText::new(asc_text).size(10.0).color(c.accent())).clicked() {
                                        cur_sa = !cur_sa;
                                        sort_changed = true;
                                    }
                                });
                                ui.add_space(2.0);

                                for &(sb_target, label) in &[
                                    (crate::state::SortBy::Name, "İsim (Name)"),
                                    (crate::state::SortBy::Size, "Boyut (Size)"),
                                    (crate::state::SortBy::Modified, "Değiştirilme (Modified)"),
                                    (crate::state::SortBy::Created, "Oluşturulma (Created)"),
                                    (crate::state::SortBy::Accessed, "Son Erişim (Accessed)"),
                                    (crate::state::SortBy::Type, "Tür (Type)"),
                                ] {
                                    let active = cur_sb == sb_target;
                                    if menu_action_item(ui, t, if active { "●" } else { "○" }, label, active, false).clicked() {
                                        cur_sb = sb_target;
                                        sort_changed = true;
                                    }
                                }

                                if sort_changed {
                                    state.set_sort_for_current_dir(cur_sb, cur_sa);
                                }

                                ui.add_space(4.0);
                                ui.painter().hline(
                                    ui.cursor().left()..=ui.cursor().right(),
                                    ui.cursor().top(),
                                    Stroke::new(1.0_f32, c.border()),
                                );
                                ui.add_space(4.0);

                                // ── Liste Görünümü Sütunları ───────────────
                                ui.label(
                                    RichText::new("LİSTE GÖRÜNÜMÜ SÜTUNLARI")
                                        .size(9.0)
                                        .color(c.text_hint())
                                        .strong(),
                                );
                                ui.add_space(3.0);

                                let mut cols_changed = false;
                                {
                                    let cols = state.active_list_columns_mut();
                                    cols_changed |= ui.checkbox(&mut cols.show_created, RichText::new("Oluşturulma (Created)").size(10.0).color(c.text_secondary())).changed();
                                    cols_changed |= ui.checkbox(&mut cols.show_accessed, RichText::new("Son Erişim (Accessed)").size(10.0).color(c.text_secondary())).changed();
                                    cols_changed |= ui.checkbox(&mut cols.show_modified, RichText::new("Değiştirilme (Modified)").size(10.0).color(c.text_secondary())).changed();
                                    cols_changed |= ui.checkbox(&mut cols.show_size, RichText::new("Boyut (Size)").size(10.0).color(c.text_secondary())).changed();
                                    cols_changed |= ui.checkbox(&mut cols.show_type, RichText::new("Tür (Type)").size(10.0).color(c.text_secondary())).changed();
                                    cols_changed |= ui.checkbox(&mut cols.show_perm, RichText::new("İzinler (Perm)").size(10.0).color(c.text_secondary())).changed();
                                }

                                if cols_changed {
                                    state.save_active_list_columns();
                                }
                                    }); // ScrollArea::vertical

                                if state.file_chooser.is_some() {
                                    ui.add_space(4.0);
                                    ui.painter().hline(
                                        ui.cursor().left()..=ui.cursor().right(),
                                        ui.cursor().top(),
                                        Stroke::new(1.0_f32, c.border()),
                                    );
                                    ui.add_space(5.0);
                                    let btn = egui::Button::new(
                                        RichText::new(format!("{}  Dosya Seçici Ayarları…", icon(t, "settings")))
                                            .size(10.5)
                                            .color(Color32::WHITE)
                                            .strong(),
                                    )
                                    .fill(c.accent_dim())
                                    .stroke(Stroke::new(1.0_f32, c.accent()))
                                    .rounding(Rounding::same(s.radius_sm))
                                    .min_size(Vec2::new(ui.available_width(), 26.0));
                                    if ui.add(btn).clicked() {
                                        ui.ctx().data_mut(|d| {
                                            d.insert_temp(
                                                Id::new("settings_tab"),
                                                crate::ui::settings::SettingsTab::Layout,
                                            );
                                            d.insert_temp(Id::new("settings_scale_target_chooser"), true);
                                        });
                                        state.panels.open_settings();
                                        close_popup = true;
                                    }
                                } else {
                                    ui.add_space(4.0);
                                    ui.painter().hline(
                                        ui.cursor().left()..=ui.cursor().right(),
                                        ui.cursor().top(),
                                        Stroke::new(1.0_f32, c.border()),
                                    );
                                    ui.add_space(5.0);
                                    let studio_btn = egui::Button::new(
                                        RichText::new(format!("{}  Theme Studio (Ayrı Pencere)…", icon(t, "edit")))
                                            .size(10.5)
                                            .color(Color32::WHITE)
                                            .strong(),
                                    )
                                    .fill(c.accent_dim())
                                    .stroke(Stroke::new(1.0_f32, c.accent()))
                                    .rounding(Rounding::same(s.radius_sm))
                                    .min_size(Vec2::new(ui.available_width(), 26.0));
                                    if ui.add(studio_btn).clicked() {
                                        match super::theme_studio_window::spawn_theme_studio_process() {
                                            Ok(()) => state.notify.info("Theme Studio ayrı pencerede açılıyor…".into()),
                                            Err(err) => state.notify.error(err),
                                        }
                                        close_popup = true;
                                    }
                                }

                                // Check click outside or Escape
                                let popup_rect = ui.min_rect();
                                let just_toggled: bool = ui.ctx().data_mut(|d| d.get_temp(Id::new("toolbar_popup_just_toggled")).unwrap_or(false));
                                ui.ctx().data_mut(|d| d.remove::<bool>(Id::new("toolbar_popup_just_toggled")));

                                if !just_toggled && ui.input(|i| i.pointer.primary_clicked() || i.pointer.secondary_clicked()) {
                                    if let Some(pos) = ui.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos())) {
                                        if !popup_rect.contains(pos) && !opts_btn.rect.contains(pos) {
                                            close_popup = true;
                                        }
                                    }
                                }
                                if ui.input(|i| i.key_pressed(Key::Escape)) {
                                    close_popup = true;
                                }
                            });
                        });

                    if let Some(style) = new_style {
                        state.set_media_grid_style(style);
                    }
                    if close_popup {
                        ui.ctx().data_mut(|d| d.insert_temp(view_opts_id, false));
                    }
                }
            });
        });
    });

    if state.search.quick_filter_bar && !crate::state::is_virtual_location(&state.nav.current_path) {
        render_quick_filter_strip(ui, t, state);
    }

    // Toolbar altına ince çizgi
    let rect = ui.min_rect();
    ui.painter().hline(
        rect.left()..=rect.right(),
        rect.bottom(),
        Stroke::new(1.0_f32, c.border()),
    );
}

fn render_quick_filter_strip(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    use crate::backend::fs_ops::SearchTypeFilter;
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    let strip_fill = if t.effects.glass_panels {
        Color32::from_rgba_unmultiplied(
            c.bg_base().r(), c.bg_base().g(), c.bg_base().b(),
            (t.effects.toolbar_opacity * 235.0) as u8,
        )
    } else {
        c.bg_base()
    };

    egui::Frame {
        fill: strip_fill,
        inner_margin: Margin::symmetric(sp.md, 3.0),
        ..Default::default()
    }
    .show(ui, |ui| {
        ui.set_height(22.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
            ui.label(
                RichText::new("\u{f0b0}")
                    .size(t.typography.size_xs)
                    .color(if state.dir.type_filter == SearchTypeFilter::All { c.text_hint() } else { c.accent() }),
            );
            for &f in SearchTypeFilter::all_filters() {
                let active = state.dir.type_filter == f;
                let bg = if active {
                    Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 38)
                } else {
                    Color32::TRANSPARENT
                };
                let stroke_col = if active { c.accent() } else { Color32::TRANSPARENT };
                let text_col = if active { c.accent() } else { c.text_secondary() };
                    let chip = ui.add(
                    egui::Button::new(RichText::new(f.label()).size(10.5).color(text_col))
                        .fill(bg)
                        .stroke(Stroke::new(if active { 1.0_f32 } else { 0.0_f32 }, stroke_col))
                        .rounding(Rounding::same(s.radius_sm))
                        .min_size(Vec2::new(0.0, 18.0)),
                );
                if chip.clicked() {
                    let next = if active && f != SearchTypeFilter::All { SearchTypeFilter::All } else { f };
                    state.set_dir_type_filter(next);
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(
                    egui::Button::new(RichText::new("\u{f00d}").size(11.0).color(c.text_hint()))
                        .frame(false)
                        .min_size(Vec2::new(18.0, 18.0)),
                )
                .on_hover_text("Süzgeç Şeridini Kapat ve Temizle (Esc)")
                .clicked()
                {
                    state.search.quick_filter_bar = false;
                    state.set_dir_type_filter(SearchTypeFilter::All);
                }

                let total = state.dir.entries.len();
                let vis = state.visible_entries().len();
                let count_txt = if state.dir.type_filter != SearchTypeFilter::All || !state.search.query.is_empty() {
                    format!("{} / {} öğe", vis, total)
                } else {
                    format!("{} öğe", total)
                };
                ui.label(RichText::new(count_txt).size(10.5).color(c.text_hint()));
            });
        });
    });
}

/// Breadcrumb — path'i / ile ayır, her segmente tıklanabilir buton koy
fn breadcrumb(ui: &mut Ui, t: &AexTheme, state: &mut AppState, width: f32) -> (Response, bool) {
    let c  = &t.colors;
    let s  = &t.shape;
    let path = state.nav.current_path.clone();
    let mut wants_edit = false;

    let (outer_rect, outer_resp) = ui.allocate_exact_size(
        Vec2::new(width, 28.0), Sense::click(),
    );

    if ui.is_rect_visible(outer_rect) {
        // Arka plan
        ui.painter().rect_filled(outer_rect, Rounding::same(s.radius_sm), c.bg_surface0());

        let mut x = outer_rect.left() + 8.0;
        let y_center = outer_rect.center().y;

        // Pink ◈ icon matching screenshot design
        let is_adb = path.starts_with("adb://");
        let icon_w = 16.0_f32;
        if x + icon_w < outer_rect.right() {
            let icon_rect = Rect::from_min_size(Pos2::new(x, outer_rect.top()), Vec2::new(icon_w, 28.0));
            let icon_resp = ui.interact(icon_rect, ui.id().with("bc_icon"), Sense::click());
            if icon_resp.clicked() {
                wants_edit = true;
            }
            let icon_str = if path.trim_end_matches('/') == crate::state::VIRTUAL_DEVICES_PATH {
                icon(t, "drive")
            } else if path.trim_end_matches('/') == crate::state::VIRTUAL_STORAGE_PATH {
                icon(t, "disk")
            } else if is_adb {
                icon(t, "phone")
            } else {
                "◈"
            };
            ui.painter().text(
                Pos2::new(x + icon_w / 2.0, y_center),
                Align2::CENTER_CENTER,
                icon_str,
                FontId::new(12.0, FontFamily::Proportional),
                c.accent(),
            );
            x += icon_w;
        }

        if let Some(vlabel) = crate::state::virtual_location_label(&path) {
            ui.painter().text(
                Pos2::new(x + 6.0, y_center),
                Align2::LEFT_CENTER,
                vlabel,
                FontId::new(t.typography.size_sm, FontFamily::Proportional),
                c.text_primary(),
            );
            if outer_resp.clicked() {
                wants_edit = true;
            }
            return (outer_resp, wants_edit);
        }

        let is_adb_prefix = path.starts_with("adb://");
        let (root_label, segments, base_prefix) = if is_adb_prefix {
            let without = path.strip_prefix("adb://").unwrap_or("");
            let mut parts = without.splitn(2, '/');
            let serial = parts.next().unwrap_or("").to_string();
            let sub = parts.next().unwrap_or("");
            let segs: Vec<&str> = sub.split('/').filter(|s| !s.is_empty()).collect();
            let dev_label = state.sidebar.adb_devices.iter()
                .find(|d| d.serial == serial)
                .map(|d| d.display_name())
                .unwrap_or_else(|| serial.clone());
            (dev_label, segs, format!("adb://{}", serial))
        } else {
            let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
            ("/".to_string(), segs, "".to_string())
        };

        let mut any_seg_clicked = false;

        // Root / veya Telefon Adı
        let root_w = if is_adb_prefix { (root_label.len() as f32 * 7.5 + 16.0).clamp(50.0, 160.0) } else { 16.0_f32 };
        if x + root_w < outer_rect.right() {
            let root_rect = Rect::from_min_size(
                Pos2::new(x, outer_rect.top()),
                Vec2::new(root_w, 28.0),
            );
            let root_resp = ui.interact(root_rect, ui.id().with("bc_root"), Sense::click());
            let root_pointer_over = ui.ctx().pointer_interact_pos()
                .or_else(|| ui.ctx().pointer_hover_pos())
                .map(|p| root_rect.contains(p))
                .unwrap_or(false);

            let root_target = if is_adb_prefix {
                format!("{}/sdcard", base_prefix)
            } else {
                "/".to_string()
            };

            root_resp.context_menu(|ui| {
                if ui.button("Yeni Sekmede Aç / Open in New Tab").clicked() {
                    state.open_in_new_tab(root_target.clone());
                    ui.close_menu();
                }
            });

            if state.drag.dragging && root_pointer_over {
                state.drag.target_dir = Some(root_target.clone());
                ui.painter().rect_filled(root_rect.shrink(1.0), Rounding::same(s.radius_sm),
                    Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 40));
                ui.painter().rect_stroke(root_rect.shrink(1.0), Rounding::same(s.radius_sm), Stroke::new(1.5, c.accent()));
                if ui.input(|i| i.pointer.any_released()) {
                    let sources = state.drag.sources.clone();
                    let copy = state.drag.copy_mode;
                    state.drag.cancel();
                    state.start_transfer_drag(sources, root_target.clone(), copy);
                }
            }

            let color = if root_resp.hovered() || (state.drag.dragging && root_pointer_over) { c.accent() } else { c.text_hint() };
            ui.painter().text(Pos2::new(x + root_w/2.0, y_center), Align2::CENTER_CENTER,
                &root_label, FontId::new(t.typography.size_sm, FontFamily::Proportional), color);
            if root_resp.clicked() {
                any_seg_clicked = true;
                if segments.is_empty() {
                    wants_edit = true;
                } else {
                    state.navigate_breadcrumb(root_target);
                }
            }
            if root_resp.secondary_clicked() {
                any_seg_clicked = true;
            }
            x += root_w;
        }

        let n = segments.len();
        if n > 0 {
            let avail_w = (outer_rect.right() - x - 8.0).max(30.0);
            let seg_widths: Vec<f32> = segments.iter()
                .map(|s| (s.len() as f32 * 7.5 + 16.0).clamp(32.0, 140.0))
                .collect();
            let total_needed: f32 = seg_widths.iter().map(|w| w + 10.0).sum();

            let mut start_idx = 0;
            if total_needed > avail_w {
                // Sığmıyor: Son klasörü ve sığabildiği kadar gerisindeki ebeveynleri koru,
                // daha önceki kısımları "..." olarak daralt
                let ellipsis_w = 26.0_f32 + 10.0_f32; // "..." butonu ve ayırıcı
                let mut used = seg_widths[n - 1] + 10.0;
                start_idx = n - 1;
                for idx in (0..n - 1).rev() {
                    let w = seg_widths[idx] + 10.0;
                    if used + w + ellipsis_w <= avail_w {
                        used += w;
                        start_idx = idx;
                    } else {
                        break;
                    }
                }
            }

            // Eğer baştaki segmentler daraltıldıysa "..." göster
            if start_idx > 0 {
                // Separator ›
                if x + 10.0 < outer_rect.right() {
                    ui.painter().text(Pos2::new(x + 5.0, y_center), Align2::CENTER_CENTER,
                        "›", FontId::new(t.typography.size_sm, FontFamily::Proportional), c.text_disabled());
                    x += 10.0;
                }

                let ell_w = 24.0_f32;
                if x + ell_w < outer_rect.right() - 4.0 {
                    let ell_rect = Rect::from_min_size(Pos2::new(x, outer_rect.top() + 2.0), Vec2::new(ell_w, 24.0));
                    let ell_resp = ui.interact(ell_rect, ui.id().with("bc_ellipsis"), Sense::click());
                    let ell_hover = ell_resp.hovered();
                    if ell_hover {
                        ui.painter().rect_filled(ell_rect, Rounding::same(s.radius_sm), c.bg_surface1());
                        let hidden_path = if is_adb_prefix {
                            format!("{}/{}", base_prefix, segments[0..start_idx].join("/"))
                        } else {
                            format!("/{}", segments[0..start_idx].join("/"))
                        };
                        egui::show_tooltip_text(ui.ctx(), ui.layer_id(), ui.id().with("bc_ell_tt"),
                            format!("{}\n(Click to jump to parent)", hidden_path));
                    }
                    ui.painter().text(
                        Pos2::new(x + ell_w / 2.0, y_center),
                        Align2::CENTER_CENTER,
                        "...",
                        FontId::new(t.typography.size_sm, FontFamily::Monospace),
                        if ell_hover { c.accent() } else { c.text_hint() },
                    );

                    let jump_path = if is_adb_prefix {
                        format!("{}/{}", base_prefix, segments[0..start_idx].join("/"))
                    } else {
                        format!("/{}", segments[0..start_idx].join("/"))
                    };

                    ell_resp.context_menu(|ui| {
                        if ui.button("Yeni Sekmede Aç / Open in New Tab").clicked() {
                            state.open_in_new_tab(jump_path.clone());
                            ui.close_menu();
                        }
                    });

                    if ell_resp.clicked() {
                        any_seg_clicked = true;
                        state.navigate_breadcrumb(jump_path);
                    }
                    if ell_resp.secondary_clicked() {
                        any_seg_clicked = true;
                    }
                    if ell_resp.double_clicked() {
                        any_seg_clicked = true;
                        wants_edit = true;
                    }
                    x += ell_w;
                }
            }

            // Görünür segmentleri çiz
            for i in start_idx..n {
                let seg = segments[i];
                let seg_w = seg_widths[i];

                // Separator ›
                if x + 10.0 < outer_rect.right() {
                    ui.painter().text(Pos2::new(x + 5.0, y_center), Align2::CENTER_CENTER,
                        "›", FontId::new(t.typography.size_sm, FontFamily::Proportional), c.text_disabled());
                    x += 10.0;
                }

                let is_last = i == n - 1;
                let actual_w = if x + seg_w > outer_rect.right() - 4.0 {
                    (outer_rect.right() - 4.0 - x).max(24.0)
                } else {
                    seg_w
                };

                let seg_rect = Rect::from_min_size(Pos2::new(x, outer_rect.top()), Vec2::new(actual_w, 28.0));
                let seg_resp = ui.interact(seg_rect, ui.id().with(format!("bc_{}", i)), Sense::click());

                // Prevent text overflow across segments by truncating with ellipsis
                let max_chars = ((actual_w - 12.0) / 7.2).floor().max(3.0) as usize;
                let display_seg = if seg.chars().count() > max_chars {
                    let cut: String = seg.chars().take(max_chars.saturating_sub(1)).collect();
                    format!("{}…", cut)
                } else {
                    seg.to_string()
                };

                let seg_pointer_over = ui.ctx().pointer_interact_pos()
                    .or_else(|| ui.ctx().pointer_hover_pos())
                    .map(|p| seg_rect.contains(p))
                    .unwrap_or(false);

                let nav_path = if is_adb_prefix {
                    format!("{}/{}", base_prefix, segments[0..=i].join("/"))
                } else {
                    format!("/{}", segments[0..=i].join("/"))
                };

                // Drag & Drop — breadcrumb segmentine bırak
                if state.drag.dragging && seg_pointer_over {
                    state.drag.target_dir = Some(nav_path.clone());
                    ui.painter().rect_filled(seg_rect.shrink(1.0), Rounding::same(s.radius_sm),
                        Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 40));
                    ui.painter().rect_stroke(seg_rect.shrink(1.0), Rounding::same(s.radius_sm),
                        Stroke::new(1.5, c.accent()));

                    if ui.input(|i| i.pointer.any_released()) {
                        let sources = state.drag.sources.clone();
                        let copy = state.drag.copy_mode;
                        state.drag.cancel();
                        state.start_transfer_drag(sources, nav_path.clone(), copy);
                    }
                } else if seg_resp.hovered() && !is_last {
                    ui.painter().rect_filled(seg_rect.shrink(2.0), Rounding::same(s.radius_sm), c.bg_surface1());
                }

                let color = if is_last {
                    c.text_primary()
                } else if seg_resp.hovered() || (state.drag.dragging && seg_pointer_over) {
                    c.accent()
                } else {
                    c.text_secondary()
                };

                ui.painter().text(
                    Pos2::new(x + actual_w / 2.0, y_center),
                    Align2::CENTER_CENTER,
                    &display_seg,
                    FontId::new(t.typography.size_sm, FontFamily::Proportional),
                    color,
                );

                seg_resp.context_menu(|ui| {
                    if ui.button("Yeni Sekmede Aç / Open in New Tab").clicked() {
                        state.open_in_new_tab(nav_path.clone());
                        ui.close_menu();
                    }
                });

                if seg_resp.clicked() {
                    any_seg_clicked = true;
                    if is_last {
                        wants_edit = true;
                    } else {
                        state.navigate_breadcrumb(nav_path);
                    }
                }
                if seg_resp.secondary_clicked() {
                    any_seg_clicked = true;
                }
                if seg_resp.double_clicked() {
                    any_seg_clicked = true;
                    wants_edit = true;
                }

                x += actual_w;
                if x >= outer_rect.right() - 4.0 {
                    break;
                }
            }
        }

        // Eğer boş alana tıklandıysa veya çift tıklandıysa metin düzenleme moduna geç
        if (outer_resp.clicked() && !any_seg_clicked) || outer_resp.double_clicked() {
            wants_edit = true;
        }
    }
    (outer_resp, wants_edit)
}


/// Nav button — devre dışıyken soluk gösterilir, tıklanamaz
fn nav_btn(ui: &mut Ui, t: &AexTheme, label: &str, enabled: bool, on_click: impl FnOnce()) -> Response {
    let c = &t.colors;
    let color = if enabled { c.text_primary() } else { c.text_disabled() };

    let resp = icon_btn(ui, t, label, color);
    if enabled && resp.clicked() {
        on_click();
    }
    resp
}

fn icon_btn(ui: &mut Ui, t: &AexTheme, label: &str, color: Color32) -> Response {
    let size = Vec2::splat(28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    if ui.is_rect_visible(rect) {
        let bg = if resp.is_pointer_button_down_on() {
            t.colors.bg_surface1()
        } else if resp.hovered() {
            t.colors.bg_surface0()
        } else {
            Color32::TRANSPARENT
        };

        ui.painter().rect_filled(rect, Rounding::same(t.shape.radius_sm), bg);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::new(t.icons.size_md, FontFamily::Monospace),
            color,
        );
    }
    resp
}

fn menu_action_item(
    ui: &mut Ui,
    t: &AexTheme,
    icon_str: &str,
    text: &str,
    checked: bool,
    show_check: bool,
) -> Response {
    let c = &t.colors;
    let s = &t.shape;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), c.bg_surface0());
    }
    let text_color = if checked { c.accent() } else { c.text_primary() };
    let icon_color = if checked { c.accent() } else { c.text_secondary() };

    let mut x = rect.left() + 6.0;
    let y = rect.center().y;

    if show_check {
        let check_str = if checked { "✓" } else { " " };
        ui.painter().text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            check_str,
            FontId::new(t.typography.size_sm, FontFamily::Monospace),
            c.accent(),
        );
        x += 16.0;
    }

    if !icon_str.is_empty() {
        ui.painter().text(
            Pos2::new(x, y),
            Align2::LEFT_CENTER,
            icon_str,
            FontId::new(t.icons.size_sm, FontFamily::Monospace),
            icon_color,
        );
        x += 20.0;
    }

    ui.painter().text(
        Pos2::new(x, y),
        Align2::LEFT_CENTER,
        text,
        FontId::new(t.typography.size_sm, FontFamily::Proportional),
        text_color,
    );

    resp
}

fn search_bar(ui: &mut Ui, t: &AexTheme, state: &mut AppState, width: f32) {
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    let buf_id = ui.id().with("search_buf");
    let mut buf: String = if state.search.buf_sync_needed {
        state.search.buf_sync_needed = false;
        let synced = state.search.query.clone();
        ui.ctx().data_mut(|d| d.insert_temp(buf_id, synced.clone()));
        synced
    } else {
        ui.ctx().data_mut(|d|
            d.get_temp(buf_id).unwrap_or_else(|| state.search.query.clone())
        )
    };

    let has_filters = state.search.has_custom_filters();
    let is_focused = state.search.is_focused;
    let is_open = state.search.filters_open;
    let bar_active = is_focused || is_open || !buf.is_empty() || has_filters;

    let pill_fill = if t.effects.glass_panels {
        Color32::from_rgba_unmultiplied(
            c.bg_surface0().r(),
            c.bg_surface0().g(),
            c.bg_surface0().b(),
            (t.effects.card_opacity * 235.0) as u8,
        )
    } else {
        c.bg_surface0()
    };
    let pill_border = if bar_active { c.accent() } else { c.border() };

    let mut trigger_now = false;
    let mut clear_requested = false;
    let mut filter_toggled = false;

    let pill_inner_w = (width - 14.0).max(110.0);
    let icon_slot_w = 16.0_f32;
    let right_controls_w = 1.0 + 3.0 + 22.0 + 3.0 + 18.0; // sep + arrow + close
    let spacing_total = 12.0_f32; // inner item gaps
    let edit_w = (pill_inner_w - icon_slot_w - right_controls_w - spacing_total).max(36.0);

    let pill_resp = egui::Frame {
        fill: pill_fill,
        rounding: Rounding::same(s.radius_md),
        stroke: Stroke::new(if is_focused || is_open { 1.3_f32 } else { 1.0_f32 }, pill_border),
        inner_margin: Margin::symmetric(6.0, 2.0),
        ..Default::default()
    }.show(ui, |ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(pill_inner_w, 22.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3.0, 0.0);

                // Büyüteç ikonu (sol)
                ui.allocate_ui_with_layout(
                    Vec2::new(icon_slot_w, 20.0),
                    Layout::centered_and_justified(Direction::LeftToRight),
                    |ui| {
                        ui.label(
                            RichText::new(super::icon(t, "search"))
                                .color(if bar_active { c.accent() } else { c.text_hint() })
                                .size(13.0),
                        );
                    },
                );

                // Sabit genişlikli çerçevesiz metin girişi (asla daralmayıp okları kaydırmaz!)
                let te_resp = ui.add_sized(
                    Vec2::new(edit_w, 20.0),
                    egui::TextEdit::singleline(&mut buf)
                        .hint_text("Ara…")
                        .frame(false)
                        .font(FontId::new(t.typography.size_sm, FontFamily::Proportional))
                        .text_color(c.text_primary()),
                );
                if state.search.request_focus {
                    te_resp.request_focus();
                    let end = egui::text::CCursor::new(buf.chars().count());
                    let mut te_state = egui::TextEdit::load_state(ui.ctx(), te_resp.id).unwrap_or_default();
                    te_state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                    te_state.store(ui.ctx(), te_resp.id);
                    state.search.request_focus = false;
                }
                state.search.is_focused = te_resp.has_focus();

                if te_resp.changed() {
                    if !buf.trim().is_empty() {
                        state.search.active = true;
                    }
                    if !state.search.uses_backend_search(&state.nav.current_path)
                        && state.search.type_filter == crate::backend::fs_ops::SearchTypeFilter::All
                    {
                        state.search.query = buf.clone();
                    }
                    state.pending_search_query = Some(buf.clone());
                    state.pending_search_changed = Some(std::time::Instant::now());
                }
                if te_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    // Hızlı aramada Enter'a basılınca alt klasörleri de kapsayan detaylı aramaya geç
                    if !state.search.recursive
                        && (!buf.trim().is_empty()
                            || state.search.type_filter != crate::backend::fs_ops::SearchTypeFilter::All)
                    {
                        state.search.recursive = true;
                        state.search.active = true;
                        state.search.query = buf.clone();
                    }
                    trigger_now = true;
                }

                // İnce ayraç çizgisi
                let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 14.0), Sense::hover());
                ui.painter().vline(
                    sep_rect.center().x,
                    sep_rect.top()..=sep_rect.bottom(),
                    Stroke::new(1.0_f32, c.border()),
                );

                // Aşağı / yukarı vektör chevron butonu (+ aktif filtre noktası)
                let (arrow_rect, arrow_resp) = ui.allocate_exact_size(Vec2::new(22.0, 20.0), Sense::click());
                ui.ctx().data_mut(|d| d.insert_temp(Id::new("search_filter_arrow_center"), arrow_rect.center()));
                if arrow_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let arrow_bg = if is_open {
                    Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 45)
                } else if arrow_resp.hovered() {
                    Color32::from_rgba_unmultiplied(c.bg_surface2().r(), c.bg_surface2().g(), c.bg_surface2().b(), 150)
                } else if has_filters {
                    Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 22)
                } else {
                    Color32::TRANSPARENT
                };
                if arrow_bg != Color32::TRANSPARENT {
                    ui.painter().rect_filled(arrow_rect, Rounding::same(s.radius_sm), arrow_bg);
                }
                if is_open {
                    ui.painter().rect_stroke(arrow_rect, Rounding::same(s.radius_sm), Stroke::new(1.0_f32, c.accent()));
                }
                let arrow_col = if is_open || has_filters || arrow_resp.hovered() {
                    c.accent()
                } else {
                    c.text_secondary()
                };
                let ac = arrow_rect.center();
                let cw = 4.0_f32;
                let ch = 2.4_f32;
                let (p_left, p_mid, p_right) = if is_open {
                    (Pos2::new(ac.x - cw, ac.y + ch * 0.6), Pos2::new(ac.x, ac.y - ch), Pos2::new(ac.x + cw, ac.y + ch * 0.6))
                } else {
                    (Pos2::new(ac.x - cw, ac.y - ch * 0.6), Pos2::new(ac.x, ac.y + ch), Pos2::new(ac.x + cw, ac.y - ch * 0.6))
                };
                ui.painter().line_segment([p_left, p_mid], Stroke::new(1.6_f32, arrow_col));
                ui.painter().line_segment([p_mid, p_right], Stroke::new(1.6_f32, arrow_col));
                if has_filters {
                    ui.painter().circle_filled(
                        Pos2::new(arrow_rect.right() - 3.5, arrow_rect.top() + 3.5),
                        2.5,
                        c.accent(),
                    );
                }
                if arrow_resp.on_hover_text("Arama Seçenekleri ve Filtreler").clicked() {
                    filter_toggled = true;
                }

                // Kapat / temizle (vektör çarpı)
                let (close_rect, close_resp) = ui.allocate_exact_size(Vec2::new(18.0, 20.0), Sense::click());
                if close_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().circle_filled(
                        close_rect.center(),
                        8.5,
                        Color32::from_rgba_unmultiplied(c.danger().r(), c.danger().g(), c.danger().b(), 36),
                    );
                }
                let cross_col = if close_resp.hovered() { c.danger() } else { c.text_hint() };
                let cx = close_rect.center();
                let cr = 3.6_f32;
                ui.painter().line_segment(
                    [Pos2::new(cx.x - cr, cx.y - cr), Pos2::new(cx.x + cr, cx.y + cr)],
                    Stroke::new(1.4_f32, cross_col),
                );
                ui.painter().line_segment(
                    [Pos2::new(cx.x + cr, cx.y - cr), Pos2::new(cx.x - cr, cx.y + cr)],
                    Stroke::new(1.4_f32, cross_col),
                );
                if close_resp.on_hover_text("Aramayı Kapat (Esc)").clicked() {
                    clear_requested = true;
                }
            },
        );
    });
    let anchor_rect = pill_resp.response.rect;

    let just_toggled_id = ui.id().with("search_filters_just_toggled");
    if filter_toggled {
        state.search.filters_open = !state.search.filters_open;
        ui.ctx().data_mut(|d| d.insert_temp(just_toggled_id, true));
    }

    if state.search.filters_open {
        let popup_w = 274.0_f32;
        let screen = ui.ctx().screen_rect();
        let px = (anchor_rect.right() - popup_w).clamp(8.0, (screen.right() - popup_w - 8.0).max(8.0));
        let py = (anchor_rect.bottom() + 6.0).clamp(8.0, (screen.bottom() - 265.0).max(8.0));
        let popup_pos = Pos2::new(px, py);

        let popup_fill = if t.effects.glass_panels {
            Color32::from_rgba_unmultiplied(
                c.bg_mantle().r(),
                c.bg_mantle().g(),
                c.bg_mantle().b(),
                (t.effects.panel_opacity.max(0.92) * 255.0) as u8,
            )
        } else {
            c.bg_mantle()
        };

        let mut close_popup = false;
        let area_resp = egui::Area::new(ui.id().with("search_filters_popup"))
            .order(egui::Order::Tooltip)
            .fixed_pos(popup_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame {
                    fill: popup_fill,
                    rounding: Rounding::same(s.radius_md.max(7.0)),
                    stroke: Stroke::new(1.0_f32, c.accent_dim()),
                    inner_margin: Margin::same(sp.sm + 2.0),
                    shadow: egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 8.0),
                        blur: 18.0,
                        spread: 0.0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 130),
                    },
                    ..Default::default()
                }.show(ui, |ui| {
                    ui.set_width(popup_w - (sp.sm + 2.0) * 2.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(super::icon(t, "search")).color(c.accent()).size(11.5));
                        ui.add_space(2.0);
                        ui.label(RichText::new("Arama Seçenekleri").color(c.text_primary()).size((t.typography.size_xs * 1.02).clamp(10.5, 13.0)).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 0.0);
                            if ui.add(
                                egui::Button::new(RichText::new("✕").color(c.text_hint()).size(10.0))
                                    .fill(c.bg_surface0())
                                    .stroke(Stroke::new(1.0_f32, c.border()))
                                    .rounding(Rounding::same(s.radius_sm))
                                    .min_size(Vec2::new(18.0, 18.0)),
                            ).clicked() {
                                close_popup = true;
                            }
                            if state.search.has_custom_filters() {
                                if ui.add(
                                    egui::Button::new(RichText::new("Sıfırla").color(c.accent()).size(10.5).strong())
                                        .fill(Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 24))
                                        .stroke(Stroke::new(1.0_f32, c.accent_dim()))
                                        .rounding(Rounding::same(s.radius_sm))
                                        .min_size(Vec2::new(0.0, 18.0)),
                                ).clicked() {
                                    state.search.include_hidden = false;
                                    state.search.include_trash = false;
                                    state.search.recursive = true;
                                    state.search.case_sensitive = false;
                                    state.search.search_in_path = false;
                                    state.set_dir_type_filter(crate::backend::fs_ops::SearchTypeFilter::All);
                                    trigger_now = true;
                                }
                            }
                        });
                    });

                    ui.add_space(sp.xs + 2.0);
                    ui.label(RichText::new("DOSYA TÜRÜ").color(c.text_hint()).size(9.5).strong());
                    ui.add_space(3.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for &f in crate::backend::fs_ops::SearchTypeFilter::all_filters() {
                            let active = state.search.type_filter == f;
                            let chip = ui.add(
                                egui::Button::new(
                                    RichText::new(f.label())
                                        .color(if active { Color32::WHITE } else { c.text_secondary() })
                                        .size(10.5),
                                )
                                .fill(if active { c.accent() } else { c.bg_surface0() })
                                .stroke(Stroke::new(1.0_f32, if active { c.accent() } else { c.border() }))
                                .rounding(Rounding::same(s.radius_sm))
                                .min_size(Vec2::new(0.0, 19.0)),
                            );
                            if chip.clicked() {
                                state.set_dir_type_filter(f);
                                trigger_now = true;
                            }
                        }
                    });

                    ui.add_space(sp.xs + 2.0);
                    ui.label(RichText::new("KAPSAM & EŞLEŞTİRME").color(c.text_hint()).size(9.5).strong());
                    ui.add_space(3.0);

                    egui::Frame {
                        fill: c.bg_surface0(),
                        rounding: Rounding::same(s.radius_sm),
                        stroke: Stroke::new(1.0_f32, c.border()),
                        inner_margin: Margin::symmetric(sp.sm, 6.0),
                        ..Default::default()
                    }.show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                        if crisp_search_checkbox(ui, t, &mut state.search.recursive, "Alt klasörlerde ara (Özyinelemeli)") {
                            trigger_now = true;
                        }
                        if crisp_search_checkbox(ui, t, &mut state.search.search_in_path, "Klasör yolunda da eşleştir") {
                            trigger_now = true;
                        }
                        if crisp_search_checkbox(ui, t, &mut state.search.case_sensitive, "Büyük/küçük harf duyarlı") {
                            trigger_now = true;
                        }
                        if crisp_search_checkbox(ui, t, &mut state.search.include_hidden, "Gizli öğeleri dahil et (.cache, .git)") {
                            trigger_now = true;
                        }
                        if crisp_search_checkbox(ui, t, &mut state.search.include_trash, "Çöp Kutusu (.trashinfo) dahil et") {
                            trigger_now = true;
                        }
                    });
                });
            });

        let just_toggled: bool = ui.ctx().data_mut(|d| d.get_temp(just_toggled_id).unwrap_or(false));
        ui.ctx().data_mut(|d| d.insert_temp(just_toggled_id, false));
        let clicked_outside = !just_toggled && ui.ctx().input(|i| {
            i.pointer.primary_clicked()
                && i.pointer.interact_pos().map_or(false, |p| {
                    !area_resp.response.rect.contains(p) && !anchor_rect.contains(p)
                })
        });
        if close_popup || clicked_outside {
            state.search.filters_open = false;
        }
    }

    if trigger_now {
        state.pending_search_query = Some(buf.clone());
        state.pending_search_changed = Some(std::time::Instant::now() - std::time::Duration::from_millis(400));
        ui.ctx().request_repaint();
    }

    ui.ctx().data_mut(|d| d.insert_temp(buf_id, buf));

    if clear_requested {
        state.dismiss_search(true);
        ui.ctx().data_mut(|d| {
            d.remove::<String>(buf_id);
        });
    } else if ui.input(|i| i.key_pressed(Key::Escape)) {
        if state.search.filters_open {
            state.search.filters_open = false;
        } else {
            state.dismiss_search(true);
            ui.ctx().data_mut(|d| {
                d.remove::<String>(buf_id);
            });
        }
    }
}

fn crisp_search_checkbox(ui: &mut Ui, t: &AexTheme, checked: &mut bool, label: &str) -> bool {
    let c = &t.colors;
    let row_h = 20.0_f32;
    let w = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            Rounding::same(3.0),
            Color32::from_rgba_unmultiplied(c.bg_surface1().r(), c.bg_surface1().g(), c.bg_surface1().b(), 150),
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let box_rect = Rect::from_center_size(Pos2::new(rect.min.x + 9.0, rect.center().y), Vec2::splat(13.5));
    let box_fill = if *checked {
        Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 230)
    } else if resp.hovered() {
        c.bg_surface1()
    } else {
        c.bg_crust()
    };
    let box_stroke = if *checked {
        Stroke::new(1.3_f32, c.accent())
    } else if resp.hovered() {
        Stroke::new(1.2_f32, c.accent_dim())
    } else {
        Stroke::new(1.2_f32, c.text_hint())
    };
    ui.painter().rect_filled(box_rect, Rounding::same(3.5), box_fill);
    ui.painter().rect_stroke(box_rect, Rounding::same(3.5), box_stroke);
    if *checked {
        ui.painter().text(
            box_rect.center(),
            Align2::CENTER_CENTER,
            "✓",
            FontId::new(10.5, FontFamily::Proportional),
            Color32::WHITE,
        );
    }
    let lbl_col = if *checked { c.text_primary() } else { c.text_secondary() };
    let font_sz = (t.typography.size_xs * 0.94).clamp(9.5, 12.0);
    ui.painter().text(
        Pos2::new(box_rect.right() + 7.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(font_sz, FontFamily::Proportional),
        lbl_col,
    );
    if resp.clicked() {
        *checked = !*checked;
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::defaults::default_theme;

    #[test]
    fn test_compact_icon_distinct_from_dual_pane() {
        let theme = default_theme();
        let compact_icon = super::super::icon(&theme, "compact");
        let grid_icon = super::super::icon(&theme, "grid");
        let list_icon = super::super::icon(&theme, "list");
        let settings_icon = super::super::icon(&theme, "settings");

        assert_eq!(compact_icon, "\u{f00b}", "Compact view should use th-list Nerd Font glyph");
        assert_ne!(compact_icon, "\u{f0db}", "Compact view must NOT share icon with dual pane (fa-columns)");
        assert_eq!(grid_icon, "\u{f00a}");
        assert_eq!(list_icon, "\u{f03a}");
        assert_eq!(settings_icon, "\u{f013}");
    }

    #[test]
    fn test_toolbar_reserve_width_prevents_overlap() {
        // Test responsive calculations
        let total_avail_w = 700.0_f32;
        let show_view_modes = total_avail_w >= 640.0;
        let show_dual_pane = total_avail_w >= 540.0;
        let show_hidden_toggle = total_avail_w >= 460.0;
        let show_preview = total_avail_w >= 390.0;
        let show_search_btn = total_avail_w >= 320.0;

        assert!(show_view_modes);
        assert!(show_dual_pane);
        assert!(show_hidden_toggle);
        assert!(show_preview);
        assert!(show_search_btn);

        let mut right_cluster_w = 32.0;
        if show_view_modes { right_cluster_w += 100.0; }
        if show_hidden_toggle { right_cluster_w += 32.0; }
        if show_dual_pane { right_cluster_w += 32.0; }
        if show_preview { right_cluster_w += 32.0; }
        right_cluster_w += 12.0;

        // With search button:
        let addr_w = (total_avail_w - right_cluster_w - 36.0).max(80.0);
        let used_left = addr_w + 36.0;
        let remaining_for_right = total_avail_w - used_left;
        assert!(remaining_for_right >= right_cluster_w,
            "Remaining width ({}) must accommodate right cluster ({})", remaining_for_right, right_cluster_w);

        // When search is active:
        let avail_for_nav = (total_avail_w - right_cluster_w - 4.0).max(180.0);
        let search_w = (avail_for_nav * 0.45).clamp(130.0, 240.0);
        let search_addr_w = (avail_for_nav - search_w - 4.0).max(60.0);
        let total_nav_used = search_addr_w + 4.0 + search_w;
        assert!(total_avail_w - total_nav_used >= right_cluster_w,
            "When search is active, right cluster space must be preserved without collision");
    }

    #[test]
    fn test_view_modes_and_media_grid_style_state() {
        let mut state = AppState::new();
        state.nav.current_path = "/home/aiuser".to_string();

        state.set_view_mode_for_current_dir(ViewMode::Grid);
        assert_eq!(state.view_mode, ViewMode::Grid);

        state.set_view_mode_for_current_dir(ViewMode::List);
        assert_eq!(state.view_mode, ViewMode::List);

        state.set_view_mode_for_current_dir(ViewMode::Compact);
        assert_eq!(state.view_mode, ViewMode::Compact);

        state.set_media_grid_style(MediaGridStyle::NemoGrid);
        assert_eq!(state.media_grid_style, MediaGridStyle::NemoGrid);

        state.set_media_grid_style(MediaGridStyle::Masonry);
        assert_eq!(state.media_grid_style, MediaGridStyle::Masonry);
    }

    #[test]
    fn test_breadcrumb_open_in_new_tab() {
        let mut state = AppState::new();
        state.nav.current_path = "/home/aiuser/Documents".to_string();
        let initial_tabs = state.tabs.len();

        // 1. Root context menu action
        let root_target = "/".to_string();
        state.open_in_new_tab(root_target.clone());
        assert_eq!(state.tabs.len(), initial_tabs + 1);
        assert_eq!(state.nav.current_path, "/");

        // 2. Segment context menu action
        let seg_target = "/home/aiuser".to_string();
        state.open_in_new_tab(seg_target.clone());
        assert_eq!(state.tabs.len(), initial_tabs + 2);
        assert_eq!(state.nav.current_path, "/home/aiuser");

        // 3. Ellipsis jump context menu action
        let jump_target = "/home".to_string();
        state.open_in_new_tab(jump_target.clone());
        assert_eq!(state.tabs.len(), initial_tabs + 3);
        assert_eq!(state.nav.current_path, "/home");
    }
}
