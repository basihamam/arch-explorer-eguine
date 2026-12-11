// src/ui/settings.rs
// Settings paneli — .aex tema seçici, layout, görünüm ayarları
use egui::*;
use crate::theme::{types::AexTheme, ThemeEngine, ThemeMeta};
use crate::state::AppState;
use super::icon;

#[derive(Clone, Debug, PartialEq)]
pub enum SettingsTab { Appearance, Studio, Layout, Behavior, Keybinds, About }

pub fn render(ctx: &Context, t: &AexTheme, state: &mut AppState, engine: &mut ThemeEngine) {
    let c  = &t.colors;
    let s  = &t.shape;
    let sp = &t.spacing;

    let screen = ctx.screen_rect();
    let is_chooser_mode = state.file_chooser.is_some();

    // Active tab state (egui memory) — read before sizing so Studio has room for inspector + CSS
    let tab_id = Id::new("settings_tab");
    let mut active_tab = ctx.data_mut(|d| {
        d.get_temp::<SettingsTab>(tab_id)
            .unwrap_or(if is_chooser_mode { SettingsTab::Layout } else { SettingsTab::Appearance })
    });
    if is_chooser_mode && !matches!(active_tab, SettingsTab::Layout | SettingsTab::Appearance | SettingsTab::Studio) {
        active_tab = SettingsTab::Layout;
    }

    let (base_w, base_h) = if active_tab == SettingsTab::Studio { (780.0_f32, 600.0_f32) } else { (640.0_f32, 520.0_f32) };
    let pw = base_w.min((screen.width() - 28.0).max(360.0));
    let ph = base_h.min((screen.height() - 36.0).max(300.0));
    let px = screen.center().x - pw / 2.0;
    let py = screen.center().y - ph / 2.0;
    let d_rect = Rect::from_min_size(Pos2::new(px, py), Vec2::new(pw, ph));

    let close_settings = |state: &mut AppState, engine: &mut ThemeEngine| {
        if let Some((draft_base, draft_theme)) = ctx.data_mut(|d| d.remove_temp::<(String, AexTheme)>(Id::new("studio_chooser_draft"))) {
            engine.save_chooser_theme(&draft_base, &draft_theme);
            if state.perf_settings.chooser_theme_id.trim().is_empty() {
                state.perf_settings.chooser_theme_id = draft_base;
            }
        }
        if state.file_chooser.is_some() {
            state.save_perf_settings();
            state.save_chooser_list_columns();
        } else {
            engine.save_active_theme();
        }
        state.panels.close();
    };

    // Backdrop
    egui::Area::new(Id::new("settings_backdrop"))
        .fixed_pos(screen.min)
        .order(Order::Background)
        .show(ctx, |ui| {
            ui.painter().rect_filled(screen, Rounding::ZERO, Color32::from_rgba_unmultiplied(0,0,0,130));
            let r = ui.allocate_rect(screen, Sense::click());
            let click_pos = ctx.input(|i| i.pointer.interact_pos());
            if r.clicked() && click_pos.map(|p| !d_rect.contains(p) && p.y > 36.0).unwrap_or(false) {
                close_settings(state, engine);
            }
        });

    let modal_fill = if t.effects.glass_panels {
        Color32::from_rgba_unmultiplied(
            c.bg_mantle().r(), c.bg_mantle().g(), c.bg_mantle().b(),
            (t.effects.panel_opacity * 255.0) as u8,
        )
    } else {
        c.bg_mantle()
    };

    egui::Area::new(Id::new("settings_panel"))
        .fixed_pos(Pos2::new(px, py))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame {
                fill: modal_fill,
                rounding: Rounding::same(s.radius_lg),
                stroke: Stroke::new(1.0_f32, c.border()),
                shadow: epaint::Shadow {
                    offset: Vec2::new(0.0, 8.0),
                    blur: 24.0,
                    spread: 0.0,
                    color: Color32::from_rgba_unmultiplied(0,0,0,100),
                },
                inner_margin: Margin::ZERO,
                ..Default::default()
            }
            .show(ui, |ui| {
                ui.set_width(pw);
                ui.set_height(ph);

                // ── Header ────────────────────────────────────────────────
                egui::Frame {
                    inner_margin: Margin::symmetric(sp.xl, sp.md),
                    fill: Color32::TRANSPARENT,
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let header_title = if is_chooser_mode {
                            format!("{}  Dosya Seçici Ayarları", icon(t, "settings"))
                        } else {
                            format!("{}  Settings", icon(t, "settings"))
                        };
                        ui.label(
                            RichText::new(header_title)
                                .color(c.text_primary())
                                .size(t.typography.size_lg)
                                .strong()
                        );
                        if is_chooser_mode {
                            ui.add_space(sp.xs);
                            egui::Frame {
                                fill: Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 26),
                                rounding: Rounding::same(4.0),
                                stroke: Stroke::new(1.0_f32, c.accent_dim()),
                                inner_margin: Margin::symmetric(6.0, 2.0),
                                ..Default::default()
                            }
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Yalnızca Dosya Seçiciyi etkiler")
                                        .color(c.accent())
                                        .size(10.0)
                                        .strong(),
                                );
                            });
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(
                                egui::Button::new(RichText::new("✕").color(c.text_hint()).size(12.0))
                                    .fill(Color32::TRANSPARENT).stroke(Stroke::NONE)
                            ).clicked() { close_settings(state, engine); }
                        });
                    });
                });

                let rect = ui.min_rect();
                ui.painter().hline(rect.left()..=rect.right(), rect.bottom(), Stroke::new(1.0_f32, c.border()));

                // ── Tab bar ───────────────────────────────────────────────
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(sp.xl);
                    if is_chooser_mode {
                        tab_btn(ui, t, "Görünüm & Sütunlar", SettingsTab::Layout, &mut active_tab);
                        tab_btn(ui, t, "Tema & Ölçek", SettingsTab::Appearance, &mut active_tab);
                        tab_btn(ui, t, "Stüdyo / CSS", SettingsTab::Studio, &mut active_tab);
                    } else {
                        tab_btn(ui, t, "Appearance", SettingsTab::Appearance, &mut active_tab);
                        tab_btn(ui, t, "Studio / CSS", SettingsTab::Studio, &mut active_tab);
                        tab_btn(ui, t, "Layout",     SettingsTab::Layout,     &mut active_tab);
                        tab_btn(ui, t, "Behavior",   SettingsTab::Behavior,   &mut active_tab);
                        tab_btn(ui, t, "Keybinds",   SettingsTab::Keybinds,   &mut active_tab);
                        tab_btn(ui, t, "About",      SettingsTab::About,      &mut active_tab);
                    }
                });

                let rect = ui.min_rect();
                ui.painter().hline(rect.left()..=rect.right(), rect.bottom(), Stroke::new(1.0_f32, c.border()));
                ui.add_space(sp.sm);

                // ── Tab content ───────────────────────────────────────────
                egui::ScrollArea::vertical()
                    .max_height(ph - 130.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(pw - sp.xl * 2.0);
                        egui::Frame {
                            inner_margin: Margin::symmetric(sp.xl, sp.sm),
                            fill: Color32::TRANSPARENT,
                            ..Default::default()
                        }
                        .show(ui, |ui| {
                            if is_chooser_mode {
                                match active_tab {
                                    SettingsTab::Appearance => tab_chooser_appearance(ui, t, state, engine),
                                    SettingsTab::Studio     => tab_theme_studio(ui, t, state, engine, true),
                                    _ => tab_chooser_layout(ui, t, state, engine),
                                }
                            } else {
                                match active_tab {
                                    SettingsTab::Appearance => tab_appearance(ui, t, state, engine),
                                    SettingsTab::Studio     => tab_theme_studio(ui, t, state, engine, false),
                                    SettingsTab::Layout     => tab_layout(ui, t, state, engine),
                                    SettingsTab::Behavior   => tab_behavior(ui, t, state, engine),
                                    SettingsTab::Keybinds   => tab_keybinds(ui, t, engine),
                                    SettingsTab::About      => tab_about(ui, t, state),
                                }
                            }
                        });
                    });

                // ── Footer ────────────────────────────────────────────────
                let rect = ui.available_rect_before_wrap();
                ui.painter().hline(rect.left()..=rect.right(), rect.top(), Stroke::new(1.0_f32, c.border()));
                egui::Frame {
                    inner_margin: Margin::symmetric(sp.xl, sp.sm),
                    fill: Color32::TRANSPARENT,
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let studio_targets_chooser: bool = ui.ctx().data_mut(|d| {
                            d.get_temp(Id::new("settings_theme_target_chooser"))
                                .unwrap_or(is_chooser_mode)
                        });
                        let chooser_base = if state.perf_settings.chooser_theme_id.trim().is_empty() {
                            engine.active_id.as_str()
                        } else {
                            state.perf_settings.chooser_theme_id.as_str()
                        };
                        let footer_lbl = if is_chooser_mode || (active_tab == SettingsTab::Studio && studio_targets_chooser) {
                            format!(
                                "Seçici Dosyası: {} ({})",
                                crate::theme::chooser_theme_filename(chooser_base),
                                if state.perf_settings.chooser_theme_id.trim().is_empty() {
                                    engine.active.meta.name.as_str()
                                } else {
                                    state.perf_settings.chooser_theme_id.as_str()
                                }
                            )
                        } else {
                            format!(
                                "Ana Tema: {} ({})",
                                crate::theme::main_theme_filename(&engine.active_id),
                                engine.active.meta.name
                            )
                        };
                        ui.label(
                            RichText::new(footer_lbl)
                                .color(c.text_hint())
                                .size(t.typography.size_xs)
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let close_txt = if is_chooser_mode { "Kapat" } else { "Close" };
                            let save_txt = if is_chooser_mode { "Kaydet & Uygula" } else { "Save & Apply" };
                            if ui.add(
                                egui::Button::new(RichText::new(close_txt).size(t.typography.size_sm).color(c.text_secondary()))
                                    .fill(c.bg_surface0())
                                    .stroke(Stroke::new(1.0_f32, c.border()))
                                    .rounding(Rounding::same(s.radius_sm))
                            ).clicked() {
                                close_settings(state, engine);
                            }
                            ui.add_space(sp.sm);
                            if ui.add(
                                egui::Button::new(RichText::new(save_txt).size(t.typography.size_sm).color(Color32::WHITE))
                                    .fill(c.accent())
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(s.radius_sm))
                            ).clicked() {
                                if let Some((draft_base, draft_theme)) = ctx.data_mut(|d| d.remove_temp::<(String, AexTheme)>(Id::new("studio_chooser_draft"))) {
                                    engine.save_chooser_theme(&draft_base, &draft_theme);
                                    if state.perf_settings.chooser_theme_id.trim().is_empty() {
                                        state.perf_settings.chooser_theme_id = draft_base;
                                    }
                                    state.save_perf_settings();
                                }
                                if is_chooser_mode {
                                    state.save_perf_settings();
                                    state.save_chooser_list_columns();
                                    state.notify.success("Dosya Seçici ayarları kaydedildi".to_string());
                                } else {
                                    engine.save_active_theme();
                                    state.notify.success("Tasarım ayarları kaydedildi".to_string());
                                }
                            }
                        });
                    });
                });
            });
        });

    ctx.data_mut(|d| d.insert_temp(tab_id, active_tab));

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        close_settings(state, engine);
    }
}

// ── Tab button ───────────────────────────────────────────────────────────────

fn tab_btn(ui: &mut Ui, t: &AexTheme, label: &str, tab: SettingsTab, active: &mut SettingsTab) {
    let c = &t.colors;
    let is_active = *active == tab;
    let resp = ui.add(
        egui::Button::new(
            RichText::new(label)
                .color(if is_active { c.accent() } else { c.text_hint() })
                .size(t.typography.size_sm)
                .strong()
        )
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
    );
    if resp.clicked() { *active = tab; }
    if is_active {
        let r = resp.rect;
        ui.painter().hline(
            r.left()..=r.right(),
            r.bottom() + 2.0,
            Stroke::new(2.0_f32, c.accent()),
        );
    }
}

// ── Appearance Tab ────────────────────────────────────────────────────────────

fn tab_appearance(ui: &mut Ui, t: &AexTheme, state: &mut AppState, engine: &mut ThemeEngine) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    section(ui, t, "THEME");
    ui.add_space(sp.sm);

    // Tema listesi — her frame disk tarama yapma, sadece ilk açılışta yükle
    let themes_cache_id = egui::Id::new("settings_themes_cache");
    let themes: Vec<crate::theme::ThemeMeta> = {
        let cached = ui.ctx().data_mut(|d| d.get_temp::<Vec<crate::theme::ThemeMeta>>(themes_cache_id));
        if let Some(c) = cached { c } else {
            engine.refresh_available();
            let t_list = engine.available.clone();
            ui.ctx().data_mut(|d| d.insert_temp(themes_cache_id, t_list.clone()));
            t_list
        }
    };

    // Action buttons: Refresh themes + Open Themes Folder
    ui.horizontal(|ui| {
        if ui.add(egui::Button::new(
            RichText::new(format!("{} Refresh themes", icon(t, "refresh")))
                .color(t.colors.text_hint()).size(t.typography.size_xs))
            .fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).clicked() {
            engine.refresh_available();
            let t_list = engine.available.clone();
            ui.ctx().data_mut(|d| d.insert_temp(themes_cache_id, t_list));
        }

        ui.add_space(sp.sm);

        if ui.add(egui::Button::new(
            RichText::new(format!("{} Open Themes Folder", icon(t, "folder")))
                .color(t.colors.text_hint()).size(t.typography.size_xs))
            .fill(Color32::TRANSPARENT).stroke(Stroke::NONE))
            .on_hover_text("Open ~/.config/arch-explorer/themes/ to drop custom .aex theme files")
            .clicked() {
            if let Some(dir) = crate::theme::custom_themes_dir() {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::process::Command::new("xdg-open")
                    .env("GTK_USE_PORTAL", "1")
                    .arg(&dir)
                    .spawn();
            }
        }
    });
    ui.add_space(sp.xs);

    let theme_target_id = egui::Id::new("settings_theme_target_chooser");
    let mut edit_chooser_theme: bool = ui.ctx().data_mut(|d| {
        d.get_temp(theme_target_id)
            .unwrap_or(state.file_chooser.is_some())
    });

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Tema Hedefi:").color(c.text_hint()).size(t.typography.size_xs));
        for (lbl, is_fc_tgt) in [("Ana Dosya Yöneticisi", false), ("Dosya Seçici", true)] {
            let active = edit_chooser_theme == is_fc_tgt;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(lbl)
                            .color(if active { Color32::WHITE } else { c.text_secondary() })
                            .size(t.typography.size_xs),
                    )
                    .fill(if active { c.accent() } else { c.bg_surface0() })
                    .stroke(Stroke::new(1.0_f32, if active { c.accent() } else { c.border() }))
                    .rounding(Rounding::same(s.radius_sm)),
                )
                .clicked()
            {
                edit_chooser_theme = is_fc_tgt;
                ui.ctx().data_mut(|d| d.insert_temp(theme_target_id, edit_chooser_theme));
            }
        }
        let target_file_lbl = if edit_chooser_theme {
            let b = if state.perf_settings.chooser_theme_id.trim().is_empty() {
                engine.active_id.as_str()
            } else {
                state.perf_settings.chooser_theme_id.as_str()
            };
            format!("Dosya: {}", crate::theme::chooser_theme_filename(b))
        } else {
            format!("Dosya: {}", crate::theme::main_theme_filename(&engine.active_id))
        };
        ui.label(RichText::new(target_file_lbl).color(c.accent()).size(t.typography.size_xs));
        if edit_chooser_theme && !state.perf_settings.chooser_theme_id.trim().is_empty() {
            if ui
                .add(
                    egui::Button::new(RichText::new("↺ Ana Temayı Paylaş").size(t.typography.size_xs).color(c.text_secondary()))
                        .fill(c.bg_surface0())
                        .stroke(Stroke::new(1.0_f32, c.border()))
                        .rounding(Rounding::same(s.radius_sm)),
                )
                .clicked()
            {
                state.perf_settings.chooser_theme_id.clear();
                crate::theme::save_chooser_theme_name("");
                engine.invalidate_chooser_theme_cache();
                ui.ctx().data_mut(|d| {
                    d.remove_temp::<(String, AexTheme)>(Id::new("studio_chooser_draft"));
                });
                state.save_perf_settings();
            }
        }
    });
    if edit_chooser_theme && state.perf_settings.chooser_theme_id.trim().is_empty() {
        ui.label(
            RichText::new("Şu an ana uygulamanın teması paylaşılıyor. Seçiciden farklı bir tema seçerek bağımsızlaştırabilirsiniz.")
                .color(c.text_hint())
                .size(t.typography.size_xs)
                .italics(),
        );
    }
    ui.add_space(sp.xs);

    let ctx = ui.ctx().clone();
    let mut switched_theme: Option<String> = None;

    for theme_meta in &themes {
        let is_active = if edit_chooser_theme {
            if state.perf_settings.chooser_theme_id.trim().is_empty() {
                engine.active_id == theme_meta.id
            } else {
                state.perf_settings.chooser_theme_id == theme_meta.id
            }
        } else {
            engine.active_id == theme_meta.id
        };
        theme_card(ui, t, theme_meta, is_active, || {
            switched_theme = Some(theme_meta.id.clone());
        });
        ui.add_space(sp.xs);
    }

    if let Some(new_theme_id) = switched_theme {
        if edit_chooser_theme {
            state.perf_settings.chooser_theme_id = new_theme_id.clone();
            let chosen_theme = engine.chooser_theme_for_edit(&new_theme_id);
            engine.save_chooser_theme(&new_theme_id, &chosen_theme);
            ctx.data_mut(|d| {
                d.remove_temp::<(String, AexTheme)>(Id::new("studio_chooser_draft"));
            });
            state.save_perf_settings();
        } else {
            engine.switch_to(&new_theme_id, &ctx);
            // Refresh cache after switch
            ctx.data_mut(|d| {
                d.remove::<Vec<crate::theme::ThemeMeta>>(themes_cache_id);
                d.remove_by_type::<Vec<crate::theme::ThemeMeta>>();
            });
        }
        ctx.request_repaint();
    }

    ui.add_space(sp.md);
    ui.label(
        RichText::new(format!("{} Özel temalar (eww SCSS / Hyprland Lua / .aex + assets): ~/.config/arch-explorer/themes/<tema_adi>/", icon(t, "info")))
            .color(c.text_hint())
            .size(t.typography.size_xs)
    );
    if !t.assets.wallpaper.is_empty() || !t.assets.mascot_gif.is_empty() || !t.assets.sidebar_image.is_empty() {
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!(
                "   Aktif varlıklar: {} | {} | {}",
                if t.assets.wallpaper.is_empty() { "-" } else { &t.assets.wallpaper },
                if t.assets.sidebar_image.is_empty() { "-" } else { &t.assets.sidebar_image },
                if t.assets.mascot_gif.is_empty() { "-" } else { &t.assets.mascot_gif },
            ))
            .color(c.accent())
            .size(t.typography.size_xs)
        );
    }

    ui.add_space(sp.lg);
    section(ui, t, "ICON STYLE");
    ui.add_space(sp.sm);

    use crate::theme::types::IconStyle;
    ui.horizontal(|ui| {
        for (label, style) in [("Nerd Font", IconStyle::Nerd), ("Emoji", IconStyle::Emoji), ("Minimal", IconStyle::Minimal)] {
            let is_active = engine.active.icons.style == style;
            if ui.add(
                egui::Button::new(RichText::new(label).size(t.typography.size_sm)
                    .color(if is_active { Color32::WHITE } else { c.text_secondary() }))
                    .fill(if is_active { c.accent() } else { c.bg_surface0() })
                    .stroke(Stroke::new(1.0_f32, if is_active { c.accent() } else { c.border() }))
                    .rounding(Rounding::same(s.radius_sm))
            ).clicked() {
                engine.active.icons.style = style;
                engine.save_active_theme();
                ui.ctx().set_style(crate::theme::egui_bridge::aex_to_egui_style(&engine.active));
            }
            ui.add_space(sp.xs);
        }
    });

    ui.add_space(sp.md);
    section(ui, t, "BOYUTLANDIRMA & ÖLÇEKLEME");
    ui.add_space(sp.xs);
    {
        let target_id = Id::new("settings_scale_profile_target");
        let legacy_chooser_hint = ui.ctx().data_mut(|d| d.get_temp::<bool>(Id::new("settings_scale_target_chooser")).unwrap_or(false));
        let mut edit_chooser: bool = ui.ctx().data_mut(|d| d.get_temp(target_id).unwrap_or(legacy_chooser_hint));
        render_profile_scope_bar(ui, t, state, &mut edit_chooser);
        ui.ctx().data_mut(|d| d.insert_temp(target_id, edit_chooser));
        ui.add_space(sp.xs);

        let mut scale_changed = false;
        let mut save_scale_after = false;

        if edit_chooser {
            if render_chooser_scale_sliders(ui, t, state) {
                save_scale_after = true;
            }
        } else {
            let sliders: [(&str, &mut f32, std::ops::RangeInclusive<f32>); 4] = [
                ("Genel Arayüz Ölçeği", &mut state.perf_settings.ui_scale, 0.75..=1.50),
                ("Yazı Boyutu Çarpanı", &mut state.perf_settings.font_scale, 0.80..=1.40),
                ("İkon & Simge Boyutu", &mut state.perf_settings.icon_scale, 0.80..=1.50),
                ("Sağ Tık Menüsü Boyutu", &mut state.perf_settings.context_menu_scale, 0.75..=1.35),
            ];
            for (lbl, val, range) in sliders {
                ui.horizontal(|ui| {
                    ui.set_min_width(180.0);
                    ui.label(RichText::new(lbl).color(c.text_secondary()).size(t.typography.size_sm));
                    let r = ui.add(
                        egui::Slider::new(val, range)
                            .step_by(0.05)
                            .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
                    );
                    if r.changed() {
                        scale_changed = true;
                        if !r.dragged() {
                            save_scale_after = true;
                        }
                    }
                    if r.drag_stopped() {
                        save_scale_after = true;
                    }
                });
            }

            ui.horizontal(|ui| {
                ui.set_min_width(180.0);
                ui.label(RichText::new("Dosya Görünüm Ölçeği").color(c.text_secondary()).size(t.typography.size_sm));
                let mut vs = state.view_scale;
                let r = ui.add(
                    egui::Slider::new(&mut vs, 0.60..=2.00)
                        .step_by(0.05)
                        .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
                );
                if r.changed() {
                    state.set_view_scale_for_current_dir(vs);
                }
            });

            ui.add_space(sp.xs);
            if ui
                .add(
                    egui::Button::new(RichText::new("Ölçekleri %100'e Sıfırla").size(t.typography.size_xs).color(c.text_secondary()))
                        .fill(c.bg_surface0())
                        .stroke(Stroke::new(1.0_f32, c.border()))
                        .rounding(Rounding::same(s.radius_sm)),
                )
                .clicked()
            {
                state.perf_settings.ui_scale = 1.0;
                state.perf_settings.font_scale = 1.0;
                state.perf_settings.icon_scale = 1.0;
                state.perf_settings.context_menu_scale = 1.0;
                state.set_view_scale_for_current_dir(1.0);
                ui.ctx().set_zoom_factor(1.0);
                scale_changed = true;
                save_scale_after = true;
            }
        }

        if scale_changed {
            let scaled = state.perf_settings.apply_scales_to_theme(&engine.active);
            ui.ctx().set_zoom_factor(state.perf_settings.effective_ui_scale(state.file_chooser.is_some()));
            ui.ctx().set_style(crate::theme::egui_bridge::aex_to_egui_style(&scaled));
            ui.ctx().request_repaint();
        }
        if save_scale_after {
            state.save_perf_settings();
        }
    }

    ui.add_space(sp.md);
    section(ui, t, "EFFECTS & TRANSPARENCY");
    ui.add_space(sp.sm);

    let mut glass = engine.active.effects.glass_panels;
    if ui.checkbox(&mut glass, RichText::new("Glass panels (compositor blur)").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        engine.active.effects.glass_panels = glass;
        engine.save_active_theme();
        ui.ctx().set_style(crate::theme::egui_bridge::aex_to_egui_style(&engine.active));
        ui.ctx().request_repaint();
    }

    ui.add_space(sp.sm);

    let mut save_after_drag = false;
    let mut style_dirty = false;
    {
        let eff = &mut engine.active.effects;
        for (label, val) in [
            ("Window Opacity", &mut eff.window_opacity),
            ("Sidebar Opacity", &mut eff.sidebar_opacity),
            ("File Cards Opacity", &mut eff.card_opacity),
            ("Toolbar & Tabs Opacity", &mut eff.toolbar_opacity),
            ("Dialog & Panel Opacity", &mut eff.panel_opacity),
        ] {
            ui.horizontal(|ui| {
                ui.set_min_width(180.0);
                ui.label(RichText::new(label).color(c.text_secondary()).size(t.typography.size_sm));
                let r = ui.add(
                    egui::Slider::new(val, 0.00..=1.00)
                        .step_by(0.01)
                        .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
                );
                if r.changed() {
                    style_dirty = true;
                    if !r.dragged() {
                        save_after_drag = true;
                    }
                }
                if r.drag_stopped() {
                    save_after_drag = true;
                }
            });
        }
    }

    ui.add_space(sp.md);
    section(ui, t, "BACKGROUND & THEME ASSETS");
    ui.add_space(sp.xs);
    {
        let assets = &mut engine.active.assets;
        for (label, val) in [
            ("Wallpaper Opacity", &mut assets.wallpaper_opacity),
            ("Wallpaper Tint Opacity", &mut assets.wallpaper_tint_opacity),
            ("Sidebar Art Opacity", &mut assets.sidebar_image_opacity),
            ("Preview Art Opacity", &mut assets.preview_image_opacity),
            ("Mascot GIF Opacity", &mut assets.mascot_opacity),
        ] {
            ui.horizontal(|ui| {
                ui.set_min_width(180.0);
                ui.label(RichText::new(label).color(c.text_secondary()).size(t.typography.size_sm));
                let r = ui.add(
                    egui::Slider::new(val, 0.00..=1.00)
                        .step_by(0.01)
                        .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
                );
                if r.changed() {
                    style_dirty = true;
                    if !r.dragged() {
                        save_after_drag = true;
                    }
                }
                if r.drag_stopped() {
                    save_after_drag = true;
                }
            });
        }
        let mut mascot_box = assets.mascot_frame;
        if ui.checkbox(&mut mascot_box, RichText::new("Mascot GIF Frame Box").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
            assets.mascot_frame = mascot_box;
            style_dirty = true;
            save_after_drag = true;
        }
    }

    if style_dirty {
        ui.ctx().set_style(crate::theme::egui_bridge::aex_to_egui_style(&engine.active));
        ui.ctx().request_repaint();
    }
    if save_after_drag {
        engine.save_active_theme();
    }
}

fn theme_card(ui: &mut Ui, t: &AexTheme, meta: &ThemeMeta, is_active: bool, mut on_select: impl FnMut()) {
    let c  = &t.colors;
    let s  = &t.shape;
    let sp = &t.spacing;

    ui.push_id(&meta.id, |ui| {
        let row_height = 54.0_f32;
        let (card_rect, card_resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_height), Sense::click());

        let is_hovered = card_resp.hovered();
        if !is_active {
            card_resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
        }

        let bg = if is_active {
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 28)
        } else if is_hovered {
            c.bg_surface1()
        } else {
            c.bg_surface0()
        };

        let stroke = if is_active {
            Stroke::new(1.5_f32, c.accent())
        } else if is_hovered {
            Stroke::new(1.0_f32, c.accent_dim())
        } else {
            Stroke::new(1.0_f32, c.border())
        };

        ui.painter().rect(card_rect, Rounding::same(s.radius_md), bg, stroke);

        if is_active {
            let bar = Rect::from_min_size(
                card_rect.min + Vec2::new(0.0, 6.0),
                Vec2::new(3.0, card_rect.height() - 12.0),
            );
            ui.painter().rect_filled(bar, Rounding::same(1.5), c.accent());
        }

        let content_rect = card_rect.shrink2(Vec2::new(sp.md, sp.sm));
        let mut child_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(content_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );

        child_ui.vertical(|ui| {
            ui.label(
                RichText::new(&meta.name)
                    .color(if is_active { c.accent() } else { c.text_primary() })
                    .size(t.typography.size_sm)
                    .strong(),
            );
            ui.label(
                RichText::new(format!(
                    "by {}  {}",
                    meta.author,
                    if meta.builtin { "• built-in" } else { "• custom" }
                ))
                .color(c.text_hint())
                .size(t.typography.size_xs),
            );
        });

        let mut apply_clicked = false;
        child_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if is_active {
                ui.label(
                    RichText::new(format!("{} Active", super::icon(t, "check")))
                        .color(c.accent())
                        .size(t.typography.size_xs)
                        .strong(),
                );
            } else {
                let apply_btn = egui::Button::new(RichText::new("Apply").size(t.typography.size_sm))
                    .fill(if is_hovered { c.bg_surface2() } else { c.bg_surface1() })
                    .stroke(Stroke::new(1.0_f32, c.border()))
                    .rounding(Rounding::same(s.radius_sm));

                if ui.add(apply_btn).clicked() {
                    apply_clicked = true;
                }
            }
        });

        if (card_resp.clicked() || apply_clicked) && !is_active {
            on_select();
        }
    });
}

// ── Layout Tab ────────────────────────────────────────────────────────────────

fn render_profile_scope_bar(ui: &mut Ui, t: &AexTheme, state: &mut AppState, edit_chooser: &mut bool) {
    let c = &t.colors;
    let s = &t.shape;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Hedef:").color(c.text_hint()).size(t.typography.size_xs));
        for (lbl, is_ch) in [("Ana Pencere", false), ("Dosya Seçici", true)] {
            let active = *edit_chooser == is_ch;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(lbl)
                            .color(if active { c.bg_base() } else { c.text_secondary() })
                            .size(t.typography.size_xs)
                            .strong(),
                    )
                    .fill(if active { c.accent() } else { c.bg_surface0() })
                    .stroke(Stroke::new(1.0_f32, if active { c.accent() } else { c.border() }))
                    .rounding(Rounding::same(s.radius_sm)),
                )
                .clicked()
            {
                *edit_chooser = is_ch;
            }
        }
        ui.add_space(6.0);
        let mut share = state.perf_settings.chooser_share_main_settings;
        if ui
            .checkbox(
                &mut share,
                RichText::new("Ana Pencereyle Aynı Ayarları Paylaş")
                    .color(c.text_secondary())
                    .size(t.typography.size_xs),
            )
            .changed()
        {
            state.perf_settings.chooser_share_main_settings = share;
            state.save_perf_settings();
        }
    });
}

fn tab_layout(ui: &mut Ui, t: &AexTheme, state: &mut AppState, engine: &mut ThemeEngine) {
    let c  = &t.colors;
    let sp = &t.spacing;

    render_chooser_layout_card(ui, t, state, engine);
    ui.add_space(sp.md);

    section(ui, t, "PANELS");
    ui.add_space(sp.sm);

    let mut sidebar_visible = engine.active.layout.sidebar_visible;
    if ui.checkbox(&mut sidebar_visible, RichText::new("Show sidebar").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        engine.active.layout.sidebar_visible = sidebar_visible;
    }

    let mut show_breadcrumb = engine.active.layout.show_breadcrumb;
    if ui.checkbox(&mut show_breadcrumb, RichText::new("Use breadcrumb navigation (Address bar)").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        engine.active.layout.show_breadcrumb = show_breadcrumb;
    }

    ui.add_space(sp.xs);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Yer İmleri Görünümü:").color(c.text_secondary()).size(t.typography.size_sm));
        ui.add_space(sp.sm);
        if ui.radio(!state.perf_settings.windows_style_bookmarks,
            RichText::new("Modern (Mevcut)").color(c.text_secondary()).size(t.typography.size_sm)).clicked()
        {
            state.perf_settings.windows_style_bookmarks = false;
            state.save_perf_settings();
        }
        ui.add_space(sp.sm);
        if ui.radio(state.perf_settings.windows_style_bookmarks,
            RichText::new("Windows Tarzı (Hızlı Erişim Ağacı)").color(c.text_secondary()).size(t.typography.size_sm)).clicked()
        {
            state.perf_settings.windows_style_bookmarks = true;
            state.save_perf_settings();
        }
    });

    ui.add_space(sp.xs);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Sidebar width").color(c.text_secondary()).size(t.typography.size_sm));
        ui.add_space(sp.md);
        let mut w = engine.active.layout.sidebar_width;
        if ui.add(egui::Slider::new(&mut w, 120.0..=320.0)).changed() {
            engine.active.layout.sidebar_width = w;
        }
    });

    ui.add_space(sp.md);
    section(ui, t, "FILE GRID");
    ui.add_space(sp.sm);

    ui.horizontal(|ui| {
        ui.label(RichText::new("Grid item size").color(c.text_secondary()).size(t.typography.size_sm));
        ui.add_space(sp.md);
        let mut size = engine.active.layout.grid_item_size;
        if ui.add(egui::Slider::new(&mut size, 60.0..=160.0)).changed() {
            engine.active.layout.grid_item_size = size;
        }
    });

    ui.add_space(sp.xs);
    let mut group_dirs = engine.active.file_grid.group_dirs_first;
    if ui.checkbox(&mut group_dirs, RichText::new("Folders first").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        engine.active.file_grid.group_dirs_first = group_dirs;
        state.dir.sort();
    }

    let mut show_ext = engine.active.file_grid.show_extensions;
    if ui.checkbox(&mut show_ext, RichText::new("Show extensions").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        engine.active.file_grid.show_extensions = show_ext;
    }

    let mut thumbnails = engine.active.file_grid.thumbnail_enabled;
    if ui.checkbox(&mut thumbnails, RichText::new("Show thumbnails").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        engine.active.file_grid.thumbnail_enabled = thumbnails;
    }

    ui.add_space(sp.md);
    section(ui, t, "LIST VIEW COLUMNS");
    ui.add_space(sp.sm);

    let mut sticky_hdrs = state.perf_settings.sticky_list_headers;
    if ui.checkbox(&mut sticky_hdrs, RichText::new("Liste görünümünde sütun başlıklarını yukarıda şeffaf sabitle").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        state.perf_settings.sticky_list_headers = sticky_hdrs;
        state.save_perf_settings();
    }
    ui.add_space(sp.xs);

    let mut cols_changed = false;
    ui.label(RichText::new("Liste görünümünde görüntülenecek sütunlar:").color(c.text_hint()).size(t.typography.size_xs));
    ui.add_space(sp.xs);

    cols_changed |= ui.checkbox(&mut state.list_columns.show_type, RichText::new("Dosya Türü (Type)").color(c.text_secondary()).size(t.typography.size_sm)).changed();
    cols_changed |= ui.checkbox(&mut state.list_columns.show_size, RichText::new("Boyut (Size)").color(c.text_secondary()).size(t.typography.size_sm)).changed();
    cols_changed |= ui.checkbox(&mut state.list_columns.show_perm, RichText::new("İzinler (Permissions)").color(c.text_secondary()).size(t.typography.size_sm)).changed();
    cols_changed |= ui.checkbox(&mut state.list_columns.show_created, RichText::new("Oluşturulma Tarihi (Created)").color(c.text_secondary()).size(t.typography.size_sm)).changed();
    cols_changed |= ui.checkbox(&mut state.list_columns.show_accessed, RichText::new("Son Erişim Tarihi (Accessed)").color(c.text_secondary()).size(t.typography.size_sm)).changed();
    cols_changed |= ui.checkbox(&mut state.list_columns.show_modified, RichText::new("Değiştirilme Tarihi (Modified)").color(c.text_secondary()).size(t.typography.size_sm)).changed();

    if cols_changed {
        state.save_list_columns();
    }
}

fn render_chooser_layout_card(ui: &mut Ui, t: &AexTheme, state: &mut AppState, engine: &mut ThemeEngine) {
    let c = &t.colors;
    let sp = &t.spacing;

    section(ui, t, "DOSYA SEÇİCİ (FILE CHOOSER)");
    ui.add_space(sp.xs);
    egui::Frame {
        fill: c.bg_surface0(),
        rounding: Rounding::same(t.shape.radius_md),
        stroke: Stroke::new(1.0_f32, c.border()),
        inner_margin: Margin::same(10.0),
        ..Default::default()
    }
    .show(ui, |ui| {
        let mut save_after = false;

        ui.label(
            RichText::new("Dosya Seçici profili bağımsızdır: sekme, sütun, sıralama ve görünüm değişiklikleri ana dosya yöneticisine geçmez.")
                .color(c.text_hint())
                .size(t.typography.size_xs)
                .italics(),
        );

        ui.add_space(sp.xs);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Görünüm Modu:").color(c.text_secondary()).size(t.typography.size_sm));
            for (lbl, mode_key) in [("Izgara", "grid"), ("Liste", "list"), ("Kompakt", "compact"), ("Sütunlar", "columns")] {
                let active = state.perf_settings.chooser_view_mode.eq_ignore_ascii_case(mode_key);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(lbl)
                                .color(if active { c.bg_base() } else { c.text_secondary() })
                                .size(t.typography.size_xs),
                        )
                        .fill(if active { c.accent() } else { c.bg_surface1() })
                        .stroke(Stroke::new(1.0_f32, if active { c.accent() } else { c.border() }))
                        .rounding(Rounding::same(t.shape.radius_sm)),
                    )
                    .clicked()
                {
                    state.perf_settings.chooser_view_mode = mode_key.to_string();
                    state.perf_settings.chooser_share_main_settings = false;
                    save_after = true;
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label(RichText::new("Seçici Öğe Ölçeği:").color(c.text_secondary()).size(t.typography.size_sm));
            let r = ui.add(
                egui::Slider::new(&mut state.perf_settings.chooser_view_scale, 0.50..=1.50)
                    .step_by(0.02)
                    .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
            );
            if r.changed() {
                state.perf_settings.chooser_share_main_settings = false;
                if !r.dragged() {
                    save_after = true;
                }
            }
            if r.drag_stopped() {
                save_after = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label(RichText::new("Seçici Pencere Ölçeği:").color(c.text_secondary()).size(t.typography.size_sm));
            let r = ui.add(
                egui::Slider::new(&mut state.perf_settings.chooser_ui_scale, 0.70..=1.35)
                    .step_by(0.02)
                    .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
            );
            if r.changed() {
                state.perf_settings.chooser_share_main_settings = false;
                if !r.dragged() {
                    save_after = true;
                }
            }
            if r.drag_stopped() {
                save_after = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label(RichText::new("Kenar Çubuğu Genişliği:").color(c.text_secondary()).size(t.typography.size_sm));
            let r = ui.add(
                egui::Slider::new(&mut state.perf_settings.chooser_sidebar_width, 120.0..=260.0)
                    .step_by(4.0)
                    .custom_formatter(|n, _| format!("{:.0} px", n)),
            );
            if r.changed() {
                state.perf_settings.chooser_share_main_settings = false;
                if !r.dragged() {
                    save_after = true;
                }
            }
            if r.drag_stopped() {
                save_after = true;
            }
        });

        if ui
            .checkbox(
                &mut state.perf_settings.chooser_show_standard_places,
                RichText::new("Temel klasörleri her zaman göster (Desktop, Downloads, Pictures, Videos)")
                    .color(c.text_secondary())
                    .size(t.typography.size_xs),
            )
            .changed()
        {
            save_after = true;
        }

        if ui
            .checkbox(
                &mut state.perf_settings.chooser_auto_preview,
                RichText::new("Dosya Seçicide dosya (PNG, PDF, metin…) seçilince Önizlemeyi otomatik aç")
                    .color(c.text_secondary())
                    .size(t.typography.size_xs),
            )
            .on_hover_text("Açıkken pencere boşta kapalı başlar; önizlenebilir bir dosya seçtiğinizde Önizleme otomatik açılır, seçim kalkınca kapanır.")
            .changed()
        {
            save_after = true;
        }

        if ui
            .checkbox(
                &mut state.perf_settings.chooser_expand_window_on_preview,
                RichText::new("Önizleme açıldığında pencereyi dışa doğru genişlet (Deneysel)")
                    .color(c.text_secondary())
                    .size(t.typography.size_xs),
            )
            .on_hover_text("Önizleme açıldığında dosya seçici penceresi önizleme paneli kadar büyür; kapanınca eski boyutuna döner.")
            .changed()
        {
            save_after = true;
        }

        ui.add_space(sp.xs);
        if engine.available.is_empty() {
            engine.refresh_available();
        }
        let mut clicked_chooser_theme: Option<Option<String>> = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Seçici Teması:").color(c.text_secondary()).size(t.typography.size_sm));
            let share_active = state.perf_settings.chooser_theme_id.trim().is_empty();
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Ana Temayı Paylaş")
                            .color(if share_active { c.bg_base() } else { c.text_secondary() })
                            .size(t.typography.size_xs),
                    )
                    .fill(if share_active { c.accent() } else { c.bg_surface1() })
                    .stroke(Stroke::new(1.0_f32, if share_active { c.accent() } else { c.border() }))
                    .rounding(Rounding::same(t.shape.radius_sm)),
                )
                .clicked()
            {
                clicked_chooser_theme = Some(None);
            }
            for meta in &engine.available {
                let active = !share_active && state.perf_settings.chooser_theme_id == meta.id;
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(&meta.name)
                                .color(if active { c.bg_base() } else { c.text_secondary() })
                                .size(t.typography.size_xs),
                        )
                        .fill(if active { c.accent() } else { c.bg_surface1() })
                        .stroke(Stroke::new(1.0_f32, if active { c.accent() } else { c.border() }))
                        .rounding(Rounding::same(t.shape.radius_sm)),
                    )
                    .clicked()
                {
                    clicked_chooser_theme = Some(Some(meta.id.clone()));
                }
            }
        });
        if let Some(choice) = clicked_chooser_theme {
            match choice {
                None => state.perf_settings.chooser_theme_id.clear(),
                Some(id) => state.perf_settings.chooser_theme_id = id,
            }
            engine.invalidate_chooser_theme_cache();
            save_after = true;
        }

        ui.add_space(sp.xs);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("Kompakt Varsayılan (%88 / %72)").size(t.typography.size_xs))
                        .fill(c.bg_surface1())
                        .stroke(Stroke::new(1.0_f32, c.border())),
                )
                .clicked()
            {
                state.perf_settings.reset_chooser_compact_defaults();
                save_after = true;
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("Temel Klasörleri Yer İmlerine Ekle").size(t.typography.size_xs))
                        .fill(c.bg_surface1())
                        .stroke(Stroke::new(1.0_f32, c.border())),
                )
                .clicked()
            {
                if let Ok(merged) = crate::backend::fs_ops::ensure_standard_places_in_bookmarks() {
                    state.sidebar.bookmarks = merged;
                    state.notify.info("Desktop, Downloads, Pictures, Videos yer imlerine eklendi".into());
                }
            }
        });

        if save_after {
            state.save_perf_settings();
            if state.file_chooser.is_some() {
                let cur = state.nav.current_path.clone();
                state.apply_dir_view_settings(&cur);
            }
        }
    });
}

fn render_chooser_scale_sliders(ui: &mut Ui, t: &AexTheme, state: &mut AppState) -> bool {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let mut save_scale_after = false;

    if false {
        ui.label(
            RichText::new("Ortak mod açık:")
                .color(c.text_hint())
                .size(t.typography.size_xs)
                .italics(),
        );
    }
    ui.horizontal(|ui| {
        ui.set_min_width(180.0);
        ui.label(RichText::new("Seçici Pencere Ölçeği").color(c.text_secondary()).size(t.typography.size_sm));
        let mut ui_sc = state.perf_settings.chooser_ui_scale;
        let r = ui.add(
            egui::Slider::new(&mut ui_sc, 0.70..=1.35)
                .step_by(0.02)
                .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
        );
        if r.changed() {
            state.perf_settings.chooser_ui_scale = ui_sc;
            state.perf_settings.chooser_share_main_settings = false;
            if !r.dragged() {
                save_scale_after = true;
            }
        }
        if r.drag_stopped() {
            save_scale_after = true;
        }
    });
    ui.horizontal(|ui| {
        ui.set_min_width(180.0);
        ui.label(RichText::new("Seçici Öğe Ölçeği").color(c.text_secondary()).size(t.typography.size_sm));
        let mut vs = state.perf_settings.chooser_view_scale;
        let r = ui.add(
            egui::Slider::new(&mut vs, 0.50..=1.50)
                .step_by(0.02)
                .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
        );
        if r.changed() {
            state.perf_settings.chooser_view_scale = vs;
            state.perf_settings.chooser_share_main_settings = false;
            if !r.dragged() {
                save_scale_after = true;
            }
        }
        if r.drag_stopped() {
            save_scale_after = true;
        }
    });
    ui.add_space(sp.xs);
    if ui
        .add(
            egui::Button::new(RichText::new("Kompakt Varsayılana Döndür (%88 / %72)").size(t.typography.size_xs).color(c.text_secondary()))
                .fill(c.bg_surface0())
                .stroke(Stroke::new(1.0_f32, c.border()))
                .rounding(Rounding::same(s.radius_sm)),
        )
        .clicked()
    {
        state.perf_settings.reset_chooser_compact_defaults();
        save_scale_after = true;
    }
    save_scale_after
}

/// Dosya Seçici penceresinden açıldığında yalnızca Dosya Seçicinin kendi ayarlarını değiştirir.
fn tab_chooser_layout(ui: &mut Ui, t: &AexTheme, state: &mut AppState, engine: &mut ThemeEngine) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    render_chooser_layout_card(ui, t, state, engine);
    ui.add_space(sp.md);

    section(ui, t, "DOSYA SEÇİCİ LİSTE SÜTUNLARI");
    ui.add_space(sp.xs);
    ui.label(
        RichText::new("Burada yapılan tüm sütun ayarları yalnızca Dosya Seçici için saklanır ve pencere boyutuna göre bozulmaz.")
            .color(c.text_hint())
            .size(t.typography.size_xs)
            .italics(),
    );
    ui.add_space(sp.xs);

    let mut sticky_hdrs = state.perf_settings.chooser_sticky_list_headers;
    if ui
        .checkbox(
            &mut sticky_hdrs,
            RichText::new("Liste görünümünde sütun başlıklarını yukarıda şeffaf sabitle")
                .color(c.text_secondary())
                .size(t.typography.size_sm),
        )
        .changed()
    {
        state.perf_settings.chooser_sticky_list_headers = sticky_hdrs;
        state.perf_settings.chooser_share_main_settings = false;
        state.save_perf_settings();
    }
    ui.add_space(sp.xs);

    let mut cols_changed = false;
    cols_changed |= ui.checkbox(&mut state.chooser_list_columns.show_type, RichText::new("Dosya Türü (Type)").color(c.text_secondary()).size(t.typography.size_sm)).changed();
    cols_changed |= ui.checkbox(&mut state.chooser_list_columns.show_size, RichText::new("Boyut (Size)").color(c.text_secondary()).size(t.typography.size_sm)).changed();
    cols_changed |= ui.checkbox(&mut state.chooser_list_columns.show_perm, RichText::new("İzinler (Permissions)").color(c.text_secondary()).size(t.typography.size_sm)).changed();
    cols_changed |= ui.checkbox(&mut state.chooser_list_columns.show_created, RichText::new("Oluşturulma Tarihi (Created)").color(c.text_secondary()).size(t.typography.size_sm)).changed();
    cols_changed |= ui.checkbox(&mut state.chooser_list_columns.show_accessed, RichText::new("Son Erişim Tarihi (Accessed)").color(c.text_secondary()).size(t.typography.size_sm)).changed();
    cols_changed |= ui.checkbox(&mut state.chooser_list_columns.show_modified, RichText::new("Değiştirilme Tarihi (Modified)").color(c.text_secondary()).size(t.typography.size_sm)).changed();

    ui.add_space(sp.xs);
    cols_changed |= ui
        .checkbox(
            &mut state.chooser_list_columns.name_col_locked,
            RichText::new("Ad sütunu genişliğini sabitle (pencere boyutundan bağımsız tut)")
                .color(c.text_secondary())
                .size(t.typography.size_xs),
        )
        .changed();

    ui.add_space(sp.xs);
    ui.label(
        RichText::new(format!(
            "Kayıtlı genişlikler — Ad: {:.0} px · Tür: {:.0} px · Boyut: {:.0} px · İzinler: {:.0} px · Değiştirilme: {:.0} px",
            state.chooser_list_columns.name_col_min_w,
            state.chooser_list_columns.type_w,
            state.chooser_list_columns.size_w,
            state.chooser_list_columns.perm_w,
            state.chooser_list_columns.modified_w,
        ))
        .color(c.text_hint())
        .size(t.typography.size_xs),
    );
    ui.add_space(sp.xs);
    if ui
        .add(
            egui::Button::new(
                RichText::new("Seçici Sütun Genişliklerini Varsayılana Döndür")
                    .color(c.text_secondary())
                    .size(t.typography.size_xs),
            )
            .fill(c.bg_surface0())
            .stroke(Stroke::new(1.0_f32, c.border()))
            .rounding(Rounding::same(s.radius_sm)),
        )
        .clicked()
    {
        state.chooser_list_columns = crate::state::ListViewColumns::chooser_default();
        cols_changed = true;
    }

    if cols_changed {
        if state.perf_settings.chooser_share_main_settings {
            state.perf_settings.chooser_share_main_settings = false;
            state.save_perf_settings();
        }
        state.save_chooser_list_columns();
    }
}

/// Dosya Seçici Tema & Ölçek sekmesi — ana dosya yöneticisinin temasına ve ölçeğine dokunmaz.
fn tab_chooser_appearance(ui: &mut Ui, t: &AexTheme, state: &mut AppState, engine: &mut ThemeEngine) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    section(ui, t, "DOSYA SEÇİCİ TEMASI");
    ui.add_space(sp.xs);
    ui.label(
        RichText::new("Buradan seçilen tema yalnızca Dosya Seçici penceresine uygulanır; ana uygulamanın temasını değiştirmez.")
            .color(c.text_hint())
            .size(t.typography.size_xs)
            .italics(),
    );
    ui.add_space(sp.xs);

    let themes_cache_id = egui::Id::new("settings_themes_cache");
    let themes: Vec<crate::theme::ThemeMeta> = {
        let cached = ui.ctx().data_mut(|d| d.get_temp::<Vec<crate::theme::ThemeMeta>>(themes_cache_id));
        if let Some(c) = cached {
            c
        } else {
            engine.refresh_available();
            let t_list = engine.available.clone();
            ui.ctx().data_mut(|d| d.insert_temp(themes_cache_id, t_list.clone()));
            t_list
        }
    };

    ui.horizontal(|ui| {
        if ui
            .add(
                egui::Button::new(
                    RichText::new(format!("{} Temaları Yenile", icon(t, "refresh")))
                        .color(c.text_hint())
                        .size(t.typography.size_xs),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE),
            )
            .clicked()
        {
            engine.refresh_available();
            let t_list = engine.available.clone();
            ui.ctx().data_mut(|d| d.insert_temp(themes_cache_id, t_list));
        }

        let chooser_base = if state.perf_settings.chooser_theme_id.trim().is_empty() {
            engine.active_id.as_str()
        } else {
            state.perf_settings.chooser_theme_id.as_str()
        };
        ui.label(
            RichText::new(format!("Dosya: {}", crate::theme::chooser_theme_filename(chooser_base)))
                .color(c.accent())
                .size(t.typography.size_xs),
        );

        if !state.perf_settings.chooser_theme_id.trim().is_empty()
            && ui
                .add(
                    egui::Button::new(
                        RichText::new("↺ Ana Temayı Paylaş")
                            .size(t.typography.size_xs)
                            .color(c.text_secondary()),
                    )
                    .fill(c.bg_surface0())
                    .stroke(Stroke::new(1.0_f32, c.border()))
                    .rounding(Rounding::same(s.radius_sm)),
                )
                .clicked()
        {
            state.perf_settings.chooser_theme_id.clear();
            crate::theme::save_chooser_theme_name("");
            engine.invalidate_chooser_theme_cache();
            ui.ctx().data_mut(|d| {
                d.remove_temp::<(String, AexTheme)>(Id::new("studio_chooser_draft"));
            });
            state.save_perf_settings();
            ui.ctx().request_repaint();
        }
    });

    ui.add_space(sp.xs);
    let share_active = state.perf_settings.chooser_theme_id.trim().is_empty();
    let mut switched_theme: Option<String> = None;
    for theme_meta in &themes {
        let is_active = if share_active {
            engine.active_id == theme_meta.id
        } else {
            state.perf_settings.chooser_theme_id == theme_meta.id
        };
        theme_card(ui, t, theme_meta, is_active, || {
            switched_theme = Some(theme_meta.id.clone());
        });
        ui.add_space(sp.xs);
    }

    if let Some(new_theme_id) = switched_theme {
        state.perf_settings.chooser_theme_id = new_theme_id.clone();
        let chosen_theme = engine.chooser_theme_for_edit(&new_theme_id);
        engine.save_chooser_theme(&new_theme_id, &chosen_theme);
        ui.ctx().data_mut(|d| {
            d.remove_temp::<(String, AexTheme)>(Id::new("studio_chooser_draft"));
        });
        state.save_perf_settings();
        ui.ctx().request_repaint();
    }

    ui.add_space(sp.md);
    section(ui, t, "DOSYA SEÇİCİ BOYUTLANDIRMA & ÖLÇEKLEME");
    ui.add_space(sp.xs);
    if render_chooser_scale_sliders(ui, t, state) {
        state.save_perf_settings();
        let cur = state.nav.current_path.clone();
        state.apply_dir_view_settings(&cur);
        ui.ctx().request_repaint();
    }
}

// ── Behavior Tab ──────────────────────────────────────────────────────────────

fn tab_behavior(ui: &mut Ui, t: &AexTheme, state: &mut AppState, engine: &mut ThemeEngine) {
    let c  = &t.colors;
    let sp = &t.spacing;

    section(ui, t, "FILE OPERATIONS");
    ui.add_space(sp.sm);

    let mut show_hidden = state.dir.show_hidden;
    if ui.checkbox(&mut show_hidden, RichText::new("Show hidden files by default").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        state.dir.show_hidden = show_hidden;
        if let Some(ref mut rp) = state.right_pane {
            rp.dir.show_hidden = show_hidden;
            rp.needs_reload = true;
        }
        crate::theme::save_show_hidden(show_hidden);
        state.refresh();
    }

    ui.add_space(sp.md);
    section(ui, t, "PREVIEW PANEL BEHAVIOR");
    ui.add_space(sp.sm);

    ui.horizontal(|ui| {
        if ui.radio(state.preview_mode == crate::state::PreviewBehaviorMode::AlwaysOpen,
            RichText::new("Her Zaman Açık (Always Open)").color(c.text_secondary()).size(t.typography.size_sm)).clicked() {
            state.preview_mode = crate::state::PreviewBehaviorMode::AlwaysOpen;
            state.save_preview_settings();
        }
    });
    ui.horizontal(|ui| {
        if ui.radio(state.preview_mode == crate::state::PreviewBehaviorMode::AutoOnSelect,
            RichText::new("Otomatik (Dosya/Klasör Seçilince Aç / Auto on Select)").color(c.text_secondary()).size(t.typography.size_sm)).clicked() {
            state.preview_mode = crate::state::PreviewBehaviorMode::AutoOnSelect;
            state.save_preview_settings();
        }
    });
    ui.horizontal(|ui| {
        if ui.radio(state.preview_mode == crate::state::PreviewBehaviorMode::Custom,
            RichText::new("Özel Mod (Türe Göre Seçim / Custom by Type)").color(c.text_secondary()).size(t.typography.size_sm)).clicked() {
            state.preview_mode = crate::state::PreviewBehaviorMode::Custom;
            state.save_preview_settings();
        }
    });

    if state.preview_mode == crate::state::PreviewBehaviorMode::Custom {
        ui.add_space(sp.xs);
        ui.indent("preview_custom_types", |ui| {
            ui.label(RichText::new("Önizlemenin otomatik açılacağı türler:").color(c.text_hint()).size(t.typography.size_xs));
            ui.add_space(sp.xs);
            let mut changed = false;
            changed |= ui.checkbox(&mut state.preview_custom_image, RichText::new("🖼 Resimler (Images)").color(c.text_secondary()).size(t.typography.size_xs)).changed();
            changed |= ui.checkbox(&mut state.preview_custom_video, RichText::new("🎬 Videolar (Videos)").color(c.text_secondary()).size(t.typography.size_xs)).changed();
            changed |= ui.checkbox(&mut state.preview_custom_audio, RichText::new("🎵 Sesler (Audio)").color(c.text_secondary()).size(t.typography.size_xs)).changed();
            changed |= ui.checkbox(&mut state.preview_custom_text,  RichText::new("📝 Metin & Kod (Text & Code)").color(c.text_secondary()).size(t.typography.size_xs)).changed();
            changed |= ui.checkbox(&mut state.preview_custom_doc,   RichText::new("📄 Belgeler / PDF (Documents)").color(c.text_secondary()).size(t.typography.size_xs)).changed();
            changed |= ui.checkbox(&mut state.preview_custom_dir,   RichText::new("📁 Klasörler (Directories)").color(c.text_secondary()).size(t.typography.size_xs)).changed();
            if changed {
                state.save_preview_settings();
            }
        });
    }

    ui.add_space(sp.md);
    section(ui, t, "SIDEBAR");
    ui.add_space(sp.sm);

    let mut show_drives = engine.active.sidebar.show_drives;
    if ui.checkbox(&mut show_drives, RichText::new("Show drives").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        engine.active.sidebar.show_drives = show_drives;
    }

    let mut show_bm = engine.active.sidebar.show_bookmarks;
    if ui.checkbox(&mut show_bm, RichText::new("Show bookmarks").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        engine.active.sidebar.show_bookmarks = show_bm;
    }

    ui.add_space(sp.xs);
    let mut show_sys_disks = state.perf_settings.show_system_disks;
    if ui.checkbox(&mut show_sys_disks, RichText::new("Sistem disklerini görüntüle (Ana sistem /)").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        state.perf_settings.show_system_disks = show_sys_disks;
        state.save_perf_settings();
    }

    let mut show_all_disks = state.perf_settings.show_all_disks;
    if ui.checkbox(&mut show_all_disks, RichText::new("Tüm diskleri ve gizli bölümleri görüntüle (/boot, EFI, Swap, Ayrılmış)").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        state.perf_settings.show_all_disks = show_all_disks;
        state.save_perf_settings();
    }

    ui.add_space(sp.md);
    section(ui, t, "ANIMATIONS");
    ui.add_space(sp.sm);

    let mut anim = engine.active.animations.enabled;
    if ui.checkbox(&mut anim, RichText::new("Enable animations").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        engine.active.animations.enabled = anim;
    }

    ui.add_space(sp.md);
    section(ui, t, "FOLDER SIZE CACHE");
    ui.add_space(sp.sm);

    let count = crate::backend::du_cache::cache_entry_count();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} directories cached", count))
            .color(c.text_hint()).size(t.typography.size_xs));
        ui.add_space(sp.sm);
        if ui.add(egui::Button::new(
            RichText::new("Clear Cache").color(c.danger()).size(t.typography.size_xs))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0_f32, c.danger()))).clicked() {
            crate::backend::du_cache::clear_all();
            state.du_sizes.clear();
        }
    });
    ui.label(RichText::new("Cache is auto-invalidated by inotify on file changes")
        .color(c.text_disabled()).size(t.typography.size_xs).italics());

    ui.add_space(sp.md);
    section(ui, t, "THUMBNAIL CACHE");
    ui.add_space(sp.sm);
    let thumb_count = crate::backend::thumbnails::cache_entry_count();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} thumbnails cached  (~{})",
            thumb_count,
            {
                let kb = thumb_count * 20; // rough 20KB avg
                if kb > 1024 { format!("{} MB", kb/1024) } else { format!("{} KB", kb) }
            }))
            .color(c.text_hint()).size(t.typography.size_xs));
        ui.add_space(sp.sm);
        if ui.add(egui::Button::new(
            RichText::new("Clear").color(c.danger()).size(t.typography.size_xs))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0_f32, c.danger()))).clicked() {
            crate::backend::thumbnails::clear_cache();
        }
    });

    ui.add_space(sp.md);
    section(ui, t, "PERFORMANCE & RAM OPTIMIZATION");
    ui.add_space(sp.sm);

    let mut fast_load = state.perf_settings.fast_directory_load;
    if ui.checkbox(&mut fast_load, RichText::new("Hızlı Dizin Taraması (Fast Directory Load)").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        state.perf_settings.fast_directory_load = fast_load;
        state.save_perf_settings();
    }
    ui.label(RichText::new("Aşırı fazla dosya olan klasörlerde gereksiz sistem çağrılarını atlayarak anında yükler")
        .color(c.text_disabled()).size(t.typography.size_xs).italics());

    ui.add_space(sp.xs);
    let mut low_mem = state.perf_settings.low_memory_mode;
    if ui.checkbox(&mut low_mem, RichText::new("Düşük RAM Modu (Low Memory Mode)").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        state.perf_settings.low_memory_mode = low_mem;
        state.save_perf_settings();
    }
    ui.label(RichText::new("Ekrandan çıkan thumbnail ve önizleme dokularını anında bellekten boşaltır")
        .color(c.text_disabled()).size(t.typography.size_xs).italics());

    ui.add_space(sp.xs);
    let mut anim_gifs = state.perf_settings.animate_grid_gifs;
    if ui.checkbox(&mut anim_gifs, RichText::new("Animasyonlu Izgara GIF'leri (Animate Grid GIFs)").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        state.perf_settings.animate_grid_gifs = anim_gifs;
        state.save_perf_settings();
    }
    ui.label(RichText::new("Açıkken ızgaradaki tüm GIF'ler sınırsız oynatılır; kapatılırsa performans için statik küçük resim gösterilir")
        .color(c.text_disabled()).size(t.typography.size_xs).italics());

    ui.add_space(sp.xs);
    let mut pause_unfocused = state.perf_settings.pause_when_unfocused;
    if ui.checkbox(&mut pause_unfocused, RichText::new("Bakılmıyorken Durdur (Pause When Unfocused)").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        state.perf_settings.pause_when_unfocused = pause_unfocused;
        state.save_perf_settings();
    }
    ui.label(RichText::new("Açıkken imleç pencereden çıktığında animasyonlar durur; kapalıyken aynı çalışma alanında çalışmayı sürdürür, yalnızca başka çalışma alanına geçince durur")
        .color(c.text_disabled()).size(t.typography.size_xs).italics());

    ui.add_space(sp.xs);
    let mut fake_prog = state.perf_settings.fake_search_progress;
    if ui.checkbox(&mut fake_prog, RichText::new("Yalancı Arama İlerleme Çubuğu (Windows Tarzı Çubuk)").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        state.perf_settings.fake_search_progress = fake_prog;
        state.save_perf_settings();
    }
    ui.label(RichText::new("Açıkken durum çubuğunun üstünde Windows Gezgini gibi akıcı arama animasyonu ilerler; kapalıyken taranan gerçek dosya sayısına göre ilerler")
        .color(c.text_disabled()).size(t.typography.size_xs).italics());

    ui.add_space(sp.xs);
    ui.horizontal(|ui| {
        ui.label(RichText::new("RAM Belleğini Temizle:").color(c.text_secondary()).size(t.typography.size_sm));
        ui.add_space(sp.sm);
        if ui.add(egui::Button::new(
            RichText::new("Önizleme & Doku Belleğini Boşalt").size(t.typography.size_xs))
            .fill(c.bg_surface1())
            .stroke(Stroke::new(1.0_f32, c.border()))).clicked() {
            state.preview_cache.clear();
            ui.ctx().data_mut(|d| {
                d.remove::<std::collections::VecDeque<String>>(egui::Id::new("grid_thumb_lru_keys"));
                d.remove::<std::collections::VecDeque<String>>(egui::Id::new("list_thumb_lru_keys"));
                if let Some(gif_keys) = d.get_temp::<std::collections::HashSet<String>>(egui::Id::new("grid_gif_keys")) {
                    for p in gif_keys {
                        d.remove::<Vec<egui::TextureHandle>>(egui::Id::new(format!("gif_cache_{}", p)));
                        d.remove::<Vec<u64>>(egui::Id::new(format!("gif_delays_{}", p)));
                        d.remove::<std::time::Instant>(egui::Id::new(format!("gif_time_{}", p)));
                        d.remove::<bool>(egui::Id::new(format!("gif_req_{}", p)));
                    }
                    d.remove::<std::collections::HashSet<String>>(egui::Id::new("grid_gif_keys"));
                }
            });
            state.notify.info("Önizleme ve doku bellek havuzu boşaltıldı".into());
        }
    });

    ui.add_space(sp.md);
    section(ui, t, "SİSTEM DOSYA SEÇİCİ PORTALI (FIREFOX / TARAYICILAR)");
    ui.add_space(sp.sm);
    egui::Frame {
        fill: c.bg_surface0(),
        rounding: Rounding::same(t.shape.radius_md),
        stroke: Stroke::new(1.0_f32, c.border()),
        inner_margin: Margin::same(10.0),
        ..Default::default()
    }
    .show(ui, |ui| {
        let (has_portal, has_dbus, has_conf) = crate::portal::portal_install_status();
        let all_ok = has_portal && has_dbus && has_conf;
        let status_txt = if all_ok {
            "Aktif: XDG Desktop Portal ve Hyprland portal yapılandırması kurulu."
        } else {
            "Tarayıcı / uygulama dosya seçicilerinin Nemo yerine Arch Explorer açması için sistem portalı kurulumu gerekli."
        };
        let status_col = if all_ok { c.success() } else { c.warning() };
        ui.label(RichText::new(status_txt).color(status_col).size(t.typography.size_xs).strong());
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "Durum: arch-explorer.portal [{}]  |  D-Bus servisi [{}]  |  hyprland-portals.conf [{}]",
                if has_portal { "OK" } else { "Eksik" },
                if has_dbus { "OK" } else { "Eksik" },
                if has_conf { "OK" } else { "Eksik" },
            ))
            .color(c.text_hint())
            .size(10.5),
        );
        ui.add_space(sp.sm);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Dosya Seçici Penceresini Test Et").size(t.typography.size_xs),
                    )
                    .fill(c.bg_surface1())
                    .stroke(Stroke::new(1.0_f32, c.accent())),
                )
                .clicked()
            {
                if let Ok(exe) = std::env::current_exe() {
                    let dir = state.nav.current_path.clone();
                    let _ = std::process::Command::new(exe)
                        .args(["--file-chooser", "--title", "Arch Explorer — Test Seçici", "--dir", &dir])
                        .spawn();
                }
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Portal Kurulum Komutunu Kopyala").size(t.typography.size_xs),
                    )
                    .fill(c.bg_surface1())
                    .stroke(Stroke::new(1.0_f32, c.border())),
                )
                .clicked()
            {
                let cmd = "bash \"/home/aiuser/arch-explorer(euguine)/scripts/install_portal.sh\"";
                ui.ctx().copy_text(cmd.to_string());
                state.notify.info("Kurulum komutu panoya kopyalandı".into());
            }
        });
    });

    ui.add_space(sp.md);
    section(ui, t, "ROOT PRIVILEGES");
    ui.add_space(sp.sm);

    let mut always_root = state.always_root;
    if ui.checkbox(&mut always_root, RichText::new("Her Zaman Root Olarak Aç (Always Open as Root)").color(c.text_secondary()).size(t.typography.size_sm)).changed() {
        state.always_root = always_root;
        state.save_root_settings();
    }
    ui.label(RichText::new("Etkinleştirildiğinde Arch Explorer her açılışta root yetkisi ister")
        .color(c.text_disabled()).size(t.typography.size_xs).italics());

    ui.add_space(sp.xs);
    ui.horizontal(|ui| {
        let rem_secs = crate::backend::fs_ops::root_session_remaining_secs();
        let is_elevated = state.is_root_active || rem_secs.is_some();
        if is_elevated {
            let status_txt = if let Some(secs) = rem_secs {
                format!("🔐 Root Yetkisi Aktif ({:02}:{:02} kaldı)", secs / 60, secs % 60)
            } else {
                "🔐 Root Yetkisi Aktif (Geçici · maks 5 dk)".to_string()
            };
            ui.label(RichText::new(status_txt).color(c.accent()).size(t.typography.size_sm).strong());
            ui.add_space(sp.sm);
            if ui.add(egui::Button::new(RichText::new("Yetkiyi Bırak").size(t.typography.size_xs))
                .fill(c.bg_surface1())
                .stroke(Stroke::new(1.0, c.border()))).clicked() {
                crate::backend::fs_ops::clear_root_password();
                crate::backend::thumbnails::clear_elevated_cache_files();
                state.preview_cache.clear();
                state.is_root_active = false;
                state.notify.info("Root yetkisi kaldırıldı".into());
                state.refresh();
            }
        } else {
            if ui.add(egui::Button::new(RichText::new("🔑 Root Ol (Bu Oturum İçin · 5 dk)").color(Color32::WHITE).size(t.typography.size_sm).strong())
                .fill(c.accent())
                .stroke(Stroke::NONE)
                .rounding(Rounding::same(t.shape.radius_sm))).clicked() {
                state.pending_root_auth = Some(crate::state::RootAuthRequest {
                    title: "Bu oturum için Root yetkisi al".to_string(),
                    cmd: "true".to_string(),
                    args: vec![],
                    reload: true,
                    auth_type: Some("become_root".to_string()),
                    step: 1,
                });
                state.pending_root_wrong = false;
            }
        }
    });
    ui.label(RichText::new("Geçici root yetkisi 5 dakika sonra (veya uygulama kapatıldığında) kendiliğinden sonlanır; ardından yeniden şifre ister")
        .color(c.text_disabled()).size(t.typography.size_xs).italics());

    ui.add_space(sp.md);
    section(ui, t, "SESSION & WINDOW MEMORY (OTURUM & PENCERE HAFIZASI)");
    ui.add_space(sp.sm);

    let mut smart_cfg = crate::state::load_smart_memory_config();
    let mut smart_enabled = smart_cfg.enabled;
    if ui.checkbox(
        &mut smart_enabled,
        RichText::new("Akıllı Hatırlama (Smart Memory)").color(c.text_secondary()).size(t.typography.size_sm),
    ).changed() {
        smart_cfg.enabled = smart_enabled;
        crate::state::save_smart_memory_config(&smart_cfg);
        if smart_enabled {
            state.notify.info("Akıllı Hatırlama açıldı (Kapatılan son 5 pencerenin sekme ve ayarları hatırlanır)".into());
        } else {
            state.notify.info("Akıllı Hatırlama kapatıldı".into());
        }
    }
    ui.label(
        RichText::new("Kapatılan pencerelerin tüm sekmelerini ve görünüm ayarlarını hafızada tutar (maksimum 5 pencere). Yeni pencere açtığınızda önceki oturumları sırayla geri yükler.")
            .color(c.text_disabled())
            .size(t.typography.size_xs)
            .italics(),
    );

    ui.add_space(sp.sm);
    ui.label(
        RichText::new("Pencere & Sekme Hatırlama Önceliği:")
            .color(c.text_secondary())
            .size(t.typography.size_sm)
            .strong(),
    );

    let mut priority = smart_cfg.restore_priority;
    let mut priority_changed = false;

    ui.horizontal(|ui| {
        if ui.radio_value(
            &mut priority,
            crate::state::SessionRestorePriority::LastClosed,
            RichText::new("En Son Kapatılan Pencere (Varsayılan)").size(t.typography.size_xs),
        ).clicked() {
            priority_changed = true;
        }
        ui.add_space(sp.sm);
        if ui.radio_value(
            &mut priority,
            crate::state::SessionRestorePriority::MostTabs,
            RichText::new("En Fazla Sekmeye Sahip Pencere").size(t.typography.size_xs),
        ).clicked() {
            priority_changed = true;
        }
    });

    if priority_changed {
        smart_cfg.restore_priority = priority;
        crate::state::save_smart_memory_config(&smart_cfg);
        match priority {
            crate::state::SessionRestorePriority::LastClosed => {
                state.notify.info("Geri yükleme önceliği: En son kapatılan pencere".into());
            }
            crate::state::SessionRestorePriority::MostTabs => {
                state.notify.info("Geri yükleme önceliği: En fazla sekmeye sahip pencere".into());
            }
        }
    }

    ui.label(
        RichText::new("Pencereler yeniden açılırken hangi pencerenin sekmelerinin ve ayarlarının önce getirileceğini belirler.")
            .color(c.text_disabled())
            .size(t.typography.size_xs)
            .italics(),
    );

    ui.add_space(sp.md);
    section(ui, t, "FACTORY RESET (HER ŞEYİ SIFIRLA)");
    ui.add_space(sp.sm);

    ui.horizontal(|ui| {
        let reset_btn = ui.add(
            egui::Button::new(
                RichText::new("⚠️ Her Şeyi Sıfırla (Reset All)")
                    .color(Color32::WHITE)
                    .size(t.typography.size_sm)
                    .strong(),
            )
            .fill(c.danger())
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(t.shape.radius_sm)),
        );

        if reset_btn.clicked() {
            // 1. Önbellekleri temizle (Thumbnails & du_cache)
            crate::backend::thumbnails::clear_cache();
            crate::backend::du_cache::clear_all();
            state.du_sizes.clear();
            state.preview_cache.clear();
            let _ = crate::backend::clipboard::clear_undo_stack();

            // 2. Yapılandırma ve önbellek dosyalarını temizle
            if let Some(cfg_dir) = dirs::config_dir() {
                let ae_cfg = cfg_dir.join("arch-explorer");
                let _ = std::fs::remove_dir_all(&ae_cfg);
                let _ = std::fs::create_dir_all(&ae_cfg);
            }
            if let Some(cache_dir) = dirs::cache_dir() {
                let ae_cache = cache_dir.join("arch-explorer");
                let _ = std::fs::remove_dir_all(&ae_cache);
            }

            // 3. Tema ayarlarını varsayılana döndür
            engine.active = crate::theme::defaults::default_theme();
            engine.active_id = "default".to_string();
            ui.ctx().set_style(crate::theme::egui_bridge::aex_to_egui_style(&engine.active));
            engine.save_active_theme();

            // 4. State ayarlarını varsayılana döndür
            state.view_mode = crate::state::ViewMode::Grid;
            state.view_scale = 1.0;
            state.media_grid_style = crate::state::MediaGridStyle::NemoGrid;
            state.preview_mode = crate::state::PreviewBehaviorMode::AutoOnSelect;
            state.dir.show_hidden = false;
            state.dual_pane_ratio = 0.5;
            state.always_root = false;
            state.perf_settings = crate::state::PerfSettings::default();
            state.list_columns = crate::state::ListViewColumns::default();
            state.chooser_list_columns = crate::state::ListViewColumns::chooser_default();
            ui.ctx().set_zoom_factor(1.0);

            // Sekmeleri ana dizine sıfırla
            let default_home = dirs::home_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "/".to_string());
            state.tabs = crate::state::TabState::new(default_home.clone());
            state.dual_pane = false;
            state.right_pane = None;
            state.navigate(default_home);

            state.notify.success("Tüm ayarlar, önbellekler (thumbnails, disk usage) ve oturum başarıyla sıfırlandı!".into());
        }
    });
    ui.label(
        RichText::new("Tüm önbellekleri, disk kullanım verilerini (du), küçük resimleri, sekmeleri ve özel tema/görünüm ayarlarını fabrika ayarlarına döndürür.")
            .color(c.text_disabled())
            .size(t.typography.size_xs)
            .italics(),
    );
}

// ── Keybinds Tab ─────────────────────────────────────────────────────────────

fn tab_keybinds(ui: &mut Ui, t: &AexTheme, engine: &mut ThemeEngine) {
    let c  = &t.colors;
    let sp = &t.spacing;

    section(ui, t, "KEYBOARD SHORTCUTS");
    ui.add_space(sp.sm);
    ui.label(RichText::new("Edit ~/.config/arch-explorer/themes/your-theme.aex to customize keybinds").color(c.text_hint()).size(t.typography.size_xs));
    ui.add_space(sp.md);

    let kb = &engine.active.keybinds;
    let rows = [
        ("Back",           &kb.back),
        ("Forward",        &kb.forward),
        ("Go Up",          &kb.go_up),
        ("Home",           &kb.go_home),
        ("New Folder",     &kb.new_folder),
        ("New File",       &kb.new_file),
        ("Copy",           &kb.copy),
        ("Cut",            &kb.cut),
        ("Paste",          &kb.paste),
        ("Undo",           &kb.undo),
        ("Rename",         &kb.rename),
        ("Delete",         &kb.delete),
        ("Select All",     &kb.select_all),
        ("Search",         &kb.search),
        ("Toggle Hidden",  &kb.toggle_hidden),
        ("Toggle Preview", &kb.toggle_preview),
        ("Settings",       &kb.settings),
        ("Refresh",        &kb.refresh),
        ("Terminal",       &kb.open_terminal),
    ];

    for (label, binding) in &rows {
        ui.horizontal(|ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(*label).color(c.text_secondary()).size(t.typography.size_sm));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                egui::Frame {
                    fill: c.bg_surface0(),
                    rounding: Rounding::same(t.shape.radius_sm),
                    stroke: Stroke::new(1.0_f32, c.border()),
                    inner_margin: Margin::symmetric(sp.sm, 2.0),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.label(RichText::new(*binding).color(c.text_hint()).size(t.typography.size_xs).monospace());
                });
            });
        });
        ui.add_space(sp.xs);
    }
}

// ── About Tab ─────────────────────────────────────────────────────────────────

fn tab_about(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    let c  = &t.colors;
    let sp = &t.spacing;
    let s  = &t.shape;

    ui.add_space(sp.lg);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new("Arch Explorer").color(c.text_primary()).size(t.typography.size_2xl).strong());
        ui.add_space(sp.xs);
        ui.label(RichText::new("v0.2.0 — egui native").color(c.text_hint()).size(t.typography.size_sm));
        ui.add_space(sp.lg);

        let stats = [
            ("Renderer",  "egui + wgpu (Wayland native)"),
            ("RAM",       "~50-60mb PSS (no webkit)"),
            ("Theming",   ".aex format (TOML based)"),
            ("Backend",   "Pure Rust, async tokio"),
            ("Mounts",    "zbus → ntfs3 → ntfs-3g → pkexec → sudo"),
        ];

        for (k, v) in &stats {
            ui.horizontal(|ui| {
                ui.label(RichText::new(*k).color(c.text_hint()).size(t.typography.size_sm));
                ui.add_space(sp.md);
                ui.label(RichText::new(*v).color(c.text_secondary()).size(t.typography.size_sm));
            });
            ui.add_space(sp.xs);
        }

        ui.add_space(sp.lg);
        section(ui, t, "SİSTEM PAKET KONTROLÜ (HAFTALIK · ARCH / DEBIAN)");
        ui.add_space(sp.xs);
        if let Some(ref rep) = state.sys_deps_report {
            let req_m = rep.missing_required_count();
            let rec_m = rep.missing_recommended_count();
            let status_line = if req_m == 0 && rec_m == 0 {
                format!("{} — Tüm zorunlu ve önerilen paketler kurulu ✓", rep.distro_pretty)
            } else {
                format!("{} — {} zorunlu, {} önerilen paket eksik", rep.distro_pretty, req_m, rec_m)
            };
            ui.label(
                RichText::new(status_line)
                    .color(if req_m > 0 { c.danger() } else if rec_m > 0 { c.warning() } else { c.success() })
                    .size(t.typography.size_xs),
            );
        } else {
            ui.label(RichText::new("Haftalık otomatik kontrol her 7 günde bir açılışta çalışır.").color(c.text_hint()).size(t.typography.size_xs));
        }
        ui.add_space(sp.xs);
        if ui.add(
            egui::Button::new(RichText::new("Sistem Paketlerini Kontrol Et (Arch / Debian)").color(Color32::WHITE).size(t.typography.size_sm))
                .fill(c.accent())
                .rounding(Rounding::same(s.radius_sm)),
        ).clicked() {
            state.sys_deps_report = Some(crate::backend::sys_deps::check_system_dependencies(true));
            state.show_sys_deps_modal = true;
        }

        ui.add_space(sp.xl);
        ui.label(RichText::new("by lordblue").color(c.text_hint()).size(t.typography.size_xs));
        ui.label(RichText::new("AEX theme engine — extractable as standalone crate").color(c.text_hint()).size(t.typography.size_xs));
    });
}

// ── Theme Studio / Bootstrap & HTML/CSS Editor Tab ───────────────────────────

fn format_color32_hex(c32: Color32) -> String {
    if c32.a() < 255 {
        format!("#{:02x}{:02x}{:02x}{:02x}", c32.r(), c32.g(), c32.b(), c32.a())
    } else {
        format!("#{:02x}{:02x}{:02x}", c32.r(), c32.g(), c32.b())
    }
}

fn studio_color_row(
    ui: &mut Ui,
    t: &AexTheme,
    label: &str,
    hex_val: &mut String,
    allow_clear: bool,
    dirty: &mut bool,
    save_now: &mut bool,
) {
    let c = &t.colors;
    let s = &t.shape;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(112.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(RichText::new(label).color(c.text_secondary()).size(t.typography.size_xs));
        });
        let mut col = if hex_val.trim().is_empty() {
            c.bg_surface0()
        } else {
            crate::theme::types::hex_to_color32(hex_val)
        };
        let swatch = ui.color_edit_button_srgba(&mut col);
        if swatch.changed() {
            *hex_val = format_color32_hex(col);
            *dirty = true;
            if !swatch.dragged() {
                *save_now = true;
            }
        }
        if swatch.drag_stopped() {
            *save_now = true;
        }
        let te = ui.add(
            egui::TextEdit::singleline(hex_val)
                .desired_width(82.0)
                .hint_text(if allow_clear { "oto (#hex)" } else { "#hex" })
                .font(FontId::monospace(11.0)),
        );
        if te.changed() {
            *dirty = true;
        }
        if te.lost_focus() {
            if let Some(norm) = crate::theme::external_style::normalize_color_token(hex_val) {
                *hex_val = norm;
            }
            *save_now = true;
        }
        if allow_clear && !hex_val.trim().is_empty() {
            if ui
                .add(
                    egui::Button::new(RichText::new("×").size(11.0).color(c.text_hint()))
                        .fill(c.bg_surface0())
                        .stroke(Stroke::new(1.0_f32, c.border()))
                        .rounding(Rounding::same(s.radius_sm)),
                )
                .on_hover_text("Varsayılan tema rengine dön")
                .clicked()
            {
                hex_val.clear();
                *dirty = true;
                *save_now = true;
            }
        }
    });
}

fn studio_opt_slider(
    ui: &mut Ui,
    t: &AexTheme,
    label: &str,
    field: &mut Option<f32>,
    default_val: f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    dirty: &mut bool,
    save_now: &mut bool,
) {
    let c = &t.colors;
    ui.horizontal(|ui| {
        let mut enabled = field.is_some();
        if ui.checkbox(&mut enabled, "").changed() {
            *field = if enabled { Some(default_val) } else { None };
            *dirty = true;
            *save_now = true;
        }
        ui.allocate_ui_with_layout(Vec2::new(112.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(RichText::new(label).color(c.text_secondary()).size(t.typography.size_xs));
        });
        if let Some(val) = field.as_mut() {
            let sfx = suffix.to_string();
            let resp = ui.add(
                egui::Slider::new(val, range)
                    .step_by(if suffix.is_empty() { 0.02 } else { 0.5 })
                    .custom_formatter(move |n, _| {
                        if sfx.is_empty() {
                            format!("{:.2}", n)
                        } else {
                            format!("{:.1}{}", n, sfx)
                        }
                    }),
            );
            if resp.changed() {
                *dirty = true;
            }
            if resp.drag_stopped() {
                *save_now = true;
            }
        } else {
            ui.label(RichText::new("Otomatik (tema varsayılanı)").color(c.text_hint()).size(t.typography.size_xs).italics());
        }
    });
}

fn studio_bootstrap_css_template(accent_hex: &str) -> String {
    format!(
        ":root {{\n  --bs-primary: {};\n  --bs-border-radius: 12px;\n}}\n\n.file-card {{\n  border-radius: var(--bs-border-radius);\n  border: 1px solid #3c3f58;\n  padding: 8px;\n}}\n\n.file-card:hover {{\n  border-color: var(--bs-primary);\n}}\n\n.btn {{\n  border-radius: 999px;\n  padding: 6px 14px;\n}}\n\n.sidebar-item.active {{\n  border-color: var(--bs-primary);\n  border-width: 2px;\n}}\n",
        accent_hex
    )
}

fn studio_apply_imported_bundle(
    ctx: &Context,
    state: &mut AppState,
    engine: &mut ThemeEngine,
    bundle_path: &std::path::Path,
    edit_chooser: bool,
    is_chooser_mode: bool,
    draft_id: Id,
) {
    match crate::theme::import_theme_bundle(bundle_path) {
        Ok((new_id, _dir)) => {
            engine.refresh_available();
            ctx.data_mut(|d| {
                d.remove::<Vec<crate::theme::ThemeMeta>>(Id::new("settings_themes_cache"));
                d.remove_by_type::<Vec<crate::theme::ThemeMeta>>();
                d.remove_temp::<(String, AexTheme)>(draft_id);
            });
            if edit_chooser {
                state.perf_settings.chooser_theme_id = new_id.clone();
                engine.invalidate_chooser_theme_cache();
                state.save_perf_settings();
                if is_chooser_mode {
                    let resolved = engine.resolve_chooser_theme(&new_id);
                    ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&resolved));
                }
            } else {
                engine.switch_to(&new_id, ctx);
            }
            state.notify.success(format!("Tema paketi içe aktarıldı ve uygulandı: {}", new_id));
        }
        Err(err) => state.notify.error(err),
    }
}

fn tab_theme_studio(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    engine: &mut ThemeEngine,
    is_chooser_mode: bool,
) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let ctx = ui.ctx().clone();

    let theme_target_id = Id::new("settings_theme_target_chooser");
    let mut edit_chooser: bool = ctx.data_mut(|d| {
        d.get_temp(theme_target_id).unwrap_or(is_chooser_mode)
    });

    section(ui, t, "HEDEF TEMA DOSYASI & KONTROL");
    ui.add_space(sp.xs);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Düzenlenen Pencere:").color(c.text_hint()).size(t.typography.size_xs));
        for (lbl, is_fc_tgt) in [("Ana Pencere", false), ("Dosya Seçici (Ayrı Dosya)", true)] {
            let active = edit_chooser == is_fc_tgt;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(lbl)
                            .color(if active { Color32::WHITE } else { c.text_secondary() })
                            .size(t.typography.size_xs),
                    )
                    .fill(if active { c.accent() } else { c.bg_surface0() })
                    .stroke(Stroke::new(1.0_f32, if active { c.accent() } else { c.border() }))
                    .rounding(Rounding::same(s.radius_sm)),
                )
                .clicked()
            {
                edit_chooser = is_fc_tgt;
                ctx.data_mut(|d| d.insert_temp(theme_target_id, edit_chooser));
            }
        }
    });
    ui.add_space(sp.xs);

    let chooser_base = if state.perf_settings.chooser_theme_id.trim().is_empty() {
        engine.active_id.trim_end_matches(".aex").to_string()
    } else {
        state.perf_settings.chooser_theme_id.trim_end_matches(".aex").to_string()
    };
    let target_filename = if edit_chooser {
        crate::theme::chooser_theme_filename(&chooser_base)
    } else {
        crate::theme::main_theme_filename(&engine.active_id)
    };

    let draft_id = Id::new("studio_chooser_draft");
    let mut working: AexTheme = if edit_chooser {
        let cached = ctx.data_mut(|d| d.get_temp::<(String, AexTheme)>(draft_id));
        if let Some((ref b, ref th)) = cached {
            if b == &chooser_base {
                th.clone()
            } else {
                engine.chooser_theme_for_edit(&chooser_base)
            }
        } else {
            engine.chooser_theme_for_edit(&chooser_base)
        }
    } else {
        engine.active.clone()
    };

    let mut dirty = false;
    let mut save_now = false;

    ui.horizontal_wrapped(|ui| {
        egui::Frame {
            fill: c.bg_surface0(),
            stroke: Stroke::new(1.0_f32, c.accent_dim()),
            rounding: Rounding::same(s.radius_sm),
            inner_margin: Margin::symmetric(8.0, 3.0),
            ..Default::default()
        }
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!("Aktif Dosya: {}", target_filename))
                    .color(c.accent())
                    .size(t.typography.size_xs)
                    .monospace(),
            );
        });
        ui.label(
            RichText::new(format!(
                "(Ana: {}  |  Seçici: {})",
                crate::theme::main_theme_filename(&engine.active_id),
                crate::theme::chooser_theme_filename(&chooser_base)
            ))
            .color(c.text_hint())
            .size(10.5),
        );
    });
    ui.add_space(sp.sm);

    // 1. Bootstrap Presets
    section(ui, t, "BOOTSTRAP HAZIR BİÇİMLER (TEK TIKLA ŞEKİL & SINIFLAR)");
    ui.add_space(sp.xs);
    ui.horizontal_wrapped(|ui| {
        let presets = [
            ("default", "Varsayılan"),
            ("bootstrap-rounded", "Rounded (.rounded-3)"),
            ("bootstrap-pill", "Pill (.rounded-pill)"),
            ("brutalist-sharp", "Sharp (0px)"),
            ("glass-morph", "Glassmorphism"),
            ("compact-dense", "Compact (.btn-sm)"),
        ];
        for (pid, plbl) in presets {
            let active = working.components.bootstrap_preset == pid;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(plbl)
                            .color(if active { Color32::WHITE } else { c.text_primary() })
                            .size(t.typography.size_xs),
                    )
                    .fill(if active { c.accent() } else { c.bg_surface0() })
                    .stroke(Stroke::new(1.0_f32, if active { c.accent() } else { c.border() }))
                    .rounding(Rounding::same(s.radius_sm)),
                )
                .clicked()
            {
                let acc = working.colors.accent.clone();
                let preserved_css = working.components.custom_css.clone();
                working.components.apply_bootstrap_preset(pid, &acc);
                working.components.custom_css = preserved_css;
                crate::theme::external_style::apply_custom_css_rules(&mut working);
                dirty = true;
                save_now = true;
            }
        }
    });
    ui.add_space(sp.md);

    // 2. Global Palette & Corner Radii
    section(ui, t, "GENEL PALET & KÖŞE YUVARLAKLIĞI");
    ui.add_space(sp.xs);
    ui.columns(2, |cols| {
        let left_pairs: Vec<(&str, &mut String)> = vec![
            ("Ana Zemin", &mut working.colors.bg_base),
            ("Panel Zemini", &mut working.colors.bg_mantle),
            ("Kart / Öğe", &mut working.colors.bg_surface0),
            ("Hover Zemin", &mut working.colors.bg_surface1),
            ("Seçili Zemin", &mut working.colors.bg_surface2),
            ("Vurgu (Accent)", &mut working.colors.accent),
            ("İkincil Vurgu", &mut working.colors.accent_dim),
        ];
        for (lbl, fld) in left_pairs {
            studio_color_row(&mut cols[0], t, lbl, fld, false, &mut dirty, &mut save_now);
        }

        let right_pairs: Vec<(&str, &mut String)> = vec![
            ("Ana Metin", &mut working.colors.text_primary),
            ("İkincil Metin", &mut working.colors.text_secondary),
            ("Kenarlık", &mut working.colors.border),
            ("Başarılı", &mut working.colors.success),
            ("Uyarı", &mut working.colors.warning),
            ("Hata", &mut working.colors.danger),
            ("Bilgi", &mut working.colors.info),
        ];
        for (lbl, fld) in right_pairs {
            studio_color_row(&mut cols[1], t, lbl, fld, false, &mut dirty, &mut save_now);
        }
    });
    ui.add_space(sp.xs);
    ui.horizontal_wrapped(|ui| {
        for (rlbl, rval) in [
            ("Köşe S", &mut working.shape.radius_sm),
            ("Köşe M", &mut working.shape.radius_md),
            ("Köşe L", &mut working.shape.radius_lg),
        ] {
            ui.label(RichText::new(rlbl).color(c.text_secondary()).size(t.typography.size_xs));
            let r = ui.add(egui::Slider::new(rval, 0.0..=28.0).step_by(1.0).custom_formatter(|v, _| format!("{:.0}px", v)));
            if r.changed() { dirty = true; }
            if r.drag_stopped() { save_now = true; }
        }
    });
    ui.add_space(sp.md);

    // 3. Per-Item Inspector (Every UI Element!)
    section(ui, t, "ÖĞE BAZLI TASARIM STÜDYOSU (HER ÖĞENİN RENGİ, ŞEKLİ, GÖLGESİ)");
    ui.add_space(sp.xs);

    let sel_comp_id = Id::new("studio_selected_component");
    let mut selected_key: String = ctx.data_mut(|d| {
        d.get_temp::<String>(sel_comp_id)
            .unwrap_or_else(|| "file_card".to_string())
    });
    ui.horizontal_wrapped(|ui| {
        for (key, css_sel, label_tr) in crate::theme::types::COMPONENT_META {
            let is_sel = selected_key == *key;
            let customized = working
                .components
                .element_mut(key)
                .map(|el| !el.is_empty())
                .unwrap_or(false);
            let txt = if customized {
                format!("{} •", label_tr)
            } else {
                label_tr.to_string()
            };
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(txt)
                            .color(if is_sel { Color32::WHITE } else if customized { c.accent() } else { c.text_secondary() })
                            .size(11.0),
                    )
                    .fill(if is_sel { c.accent() } else { c.bg_surface0() })
                    .stroke(Stroke::new(1.0_f32, if is_sel { c.accent() } else { c.border() }))
                    .rounding(Rounding::same(s.radius_sm)),
                )
                .on_hover_text(format!("CSS seçicisi: {}", css_sel))
                .clicked()
            {
                selected_key = (*key).to_string();
                ctx.data_mut(|d| d.insert_temp(sel_comp_id, selected_key.clone()));
            }
        }
    });
    ui.add_space(sp.xs);

    let css_name = crate::theme::types::COMPONENT_META
        .iter()
        .find(|(k, _, _)| *k == selected_key.as_str())
        .map(|(_, s, l)| format!("{}  ({})", l, s))
        .unwrap_or_else(|| selected_key.clone());

    if let Some(el) = working.components.element_mut(&selected_key) {
        egui::Frame {
            fill: c.bg_surface0(),
            stroke: Stroke::new(1.0_f32, c.border()),
            rounding: Rounding::same(s.radius_md),
            inner_margin: Margin::same(10.0),
            ..Default::default()
        }
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(css_name).color(c.accent()).size(t.typography.size_sm).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Bu Öğeyi Sıfırla").size(11.0).color(c.text_secondary()))
                                .fill(c.bg_mantle())
                                .stroke(Stroke::new(1.0_f32, c.border()))
                                .rounding(Rounding::same(s.radius_sm)),
                        )
                        .clicked()
                    {
                        *el = crate::theme::types::ElementStyle::default();
                        dirty = true;
                        save_now = true;
                    }
                });
            });
            ui.add_space(sp.xs);
            ui.columns(2, |cols| {
                studio_color_row(&mut cols[0], t, "Arka Plan", &mut el.bg, true, &mut dirty, &mut save_now);
                studio_color_row(&mut cols[0], t, "Hover Arka", &mut el.bg_hover, true, &mut dirty, &mut save_now);
                studio_color_row(&mut cols[0], t, "Aktif/Seçili", &mut el.bg_active, true, &mut dirty, &mut save_now);
                studio_color_row(&mut cols[0], t, "Kenar Rengi", &mut el.border_color, true, &mut dirty, &mut save_now);

                studio_color_row(&mut cols[1], t, "Metin Rengi", &mut el.fg, true, &mut dirty, &mut save_now);
                studio_color_row(&mut cols[1], t, "Hover Metin", &mut el.fg_hover, true, &mut dirty, &mut save_now);
                studio_color_row(&mut cols[1], t, "Aktif Metin", &mut el.fg_active, true, &mut dirty, &mut save_now);
                studio_color_row(&mut cols[1], t, "Gölge Rengi", &mut el.shadow_color, true, &mut dirty, &mut save_now);
            });
            ui.add_space(sp.xs);
            studio_opt_slider(ui, t, "Köşe Yuvarlaklık", &mut el.radius, 10.0, 0.0..=32.0, "px", &mut dirty, &mut save_now);
            studio_opt_slider(ui, t, "Kenarlık Kalınlığı", &mut el.border_width, 1.5, 0.0..=6.0, "px", &mut dirty, &mut save_now);
            studio_opt_slider(ui, t, "Yatay Dolgu (px)", &mut el.padding_x, 8.0, 0.0..=32.0, "px", &mut dirty, &mut save_now);
            studio_opt_slider(ui, t, "Dikey Dolgu (py)", &mut el.padding_y, 6.0, 0.0..=24.0, "px", &mut dirty, &mut save_now);
            studio_opt_slider(ui, t, "Yazı Boyutu", &mut el.font_size, 13.0, 9.0..=24.0, "px", &mut dirty, &mut save_now);
            studio_opt_slider(ui, t, "Opaklık", &mut el.opacity, 0.90, 0.15..=1.0, "", &mut dirty, &mut save_now);
            studio_opt_slider(ui, t, "Gölge Bulanıklık", &mut el.shadow_blur, 12.0, 0.0..=36.0, "px", &mut dirty, &mut save_now);
        });
    }
    ui.add_space(sp.md);

    // 4. Live HTML / CSS / SCSS / Bootstrap Editor
    section(ui, t, "HTML / CSS / BOOTSTRAP CANLI STİL EDİTÖRÜ");
    ui.add_space(sp.xs);
    ui.label(
        RichText::new("Desteklenenler: :root { --bs-primary: #...; }, .file-card, .file-row, .sidebar, .sidebar-item, .toolbar, .tab-bar, .breadcrumb, .btn, .badge, .form-control, .context-menu, .preview-panel, .statusbar, body + :hover / .active")
            .color(c.text_hint())
            .size(10.5),
    );
    ui.add_space(sp.xs);

    ui.horizontal_wrapped(|ui| {
        if ui
            .add(
                egui::Button::new(RichText::new("Örnek Bootstrap CSS").size(11.0).color(c.text_secondary()))
                    .fill(c.bg_surface0())
                    .stroke(Stroke::new(1.0_f32, c.border()))
                    .rounding(Rounding::same(s.radius_sm)),
            )
            .clicked()
        {
            working.components.custom_css = studio_bootstrap_css_template(&working.colors.accent);
            crate::theme::external_style::apply_custom_css_rules(&mut working);
            dirty = true;
            save_now = true;
        }
        if ui
            .add(
                egui::Button::new(RichText::new("CSS Canlı Uygula").size(11.0).color(Color32::WHITE))
                    .fill(c.accent())
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(s.radius_sm)),
            )
            .clicked()
        {
            crate::theme::external_style::apply_custom_css_rules(&mut working);
            dirty = true;
            save_now = true;
        }
        if ui
            .add(
                egui::Button::new(RichText::new("CSS Temizle").size(11.0).color(c.text_secondary()))
                    .fill(c.bg_surface0())
                    .stroke(Stroke::new(1.0_f32, c.border()))
                    .rounding(Rounding::same(s.radius_sm)),
            )
            .clicked()
        {
            working.components.custom_css.clear();
            let acc = working.colors.accent.clone();
            working.components.apply_bootstrap_preset(&working.components.bootstrap_preset.clone(), &acc);
            dirty = true;
            save_now = true;
        }
        if ui
            .add(
                egui::Button::new(RichText::new("Tüm Öğeleri Sıfırla").size(11.0).color(c.danger()))
                    .fill(c.bg_surface0())
                    .stroke(Stroke::new(1.0_f32, c.border()))
                    .rounding(Rounding::same(s.radius_sm)),
            )
            .clicked()
        {
            working.components = crate::theme::types::AexComponents::default();
            dirty = true;
            save_now = true;
        }
    });
    ui.add_space(sp.xs);

    egui::Frame {
        fill: c.bg_crust(),
        stroke: Stroke::new(1.0_f32, c.border()),
        rounding: Rounding::same(s.radius_sm),
        inner_margin: Margin::same(6.0),
        ..Default::default()
    }
    .show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("studio_custom_css_scroll")
            .max_height(150.0)
            .show(ui, |ui| {
                let css_te = ui.add_sized(
                    [ui.available_width(), 140.0],
                    egui::TextEdit::multiline(&mut working.components.custom_css)
                        .code_editor()
                        .hint_text(":root { --bs-primary: #ff6b9d; }\n.file-card { border-radius: 14px; }"),
                );
                if css_te.changed() {
                    dirty = true;
                }
                if css_te.lost_focus() {
                    crate::theme::external_style::apply_custom_css_rules(&mut working);
                    dirty = true;
                    save_now = true;
                }
            });
    });
    ui.add_space(sp.md);

    // 5. Extension Badge & Color Rules
    section(ui, t, "UZANTI BAZLI ÖZEL ROZET & RENK KURALLARI (.ext-*)");
    ui.add_space(sp.xs);
    ui.label(
        RichText::new("Örnek: .rs -> #dea584 / RUST, .blend -> #ea7600 / 3D. CSS kutusunda `.ext-rs { color: #...; badge: \"RUST\"; }` de yazılabilir.")
            .color(c.text_hint())
            .size(10.5),
    );
    ui.add_space(sp.xs);

    let ext_draft_id = Id::new("studio_ext_rule_draft");
    let (mut new_ext, mut new_col, mut new_badge): (String, String, String) = ctx.data_mut(|d| {
        d.get_temp(ext_draft_id)
            .unwrap_or_else(|| (String::new(), working.colors.accent.clone(), String::new()))
    });

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Uzantı:").color(c.text_secondary()).size(t.typography.size_xs));
        ui.add(egui::TextEdit::singleline(&mut new_ext).desired_width(64.0).hint_text("rs"));

        let mut pick_col = crate::theme::types::hex_to_color32(&new_col);
        if ui.color_edit_button_srgba(&mut pick_col).changed() {
            new_col = format_color32_hex(pick_col);
        }
        ui.add(egui::TextEdit::singleline(&mut new_col).desired_width(76.0).font(FontId::monospace(11.0)));

        ui.label(RichText::new("Rozet:").color(c.text_secondary()).size(t.typography.size_xs));
        ui.add(egui::TextEdit::singleline(&mut new_badge).desired_width(72.0).hint_text("RUST"));

        if ui
            .add(
                egui::Button::new(RichText::new("+ Kural Ekle").size(11.0).color(Color32::WHITE))
                    .fill(c.accent())
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(s.radius_sm)),
            )
            .clicked()
        {
            let clean_e = crate::theme::types::AexComponents::normalize_ext_key(&new_ext);
            if !clean_e.is_empty() {
                let col_norm = crate::theme::external_style::normalize_color_token(&new_col)
                    .unwrap_or_else(|| new_col.clone());
                let badge_val = if new_badge.trim().is_empty() {
                    clean_e.to_uppercase()
                } else {
                    new_badge.trim().to_string()
                };
                working.components.upsert_extension_rule(&clean_e, &col_norm, &badge_val);
                new_ext.clear();
                new_badge.clear();
                dirty = true;
                save_now = true;
            }
        }

        if ui
            .add(
                egui::Button::new(RichText::new("Örnek Kurallar (rs/py/blend)").size(11.0).color(c.text_secondary()))
                    .fill(c.bg_surface0())
                    .stroke(Stroke::new(1.0_f32, c.border()))
                    .rounding(Rounding::same(s.radius_sm)),
            )
            .clicked()
        {
            working.components.upsert_extension_rule("rs", "#dea584", "RUST");
            working.components.upsert_extension_rule("py", "#4b8bbe", "PY");
            working.components.upsert_extension_rule("blend", "#f5792a", "3D");
            working.components.upsert_extension_rule("stl", "#2de2cf", "CAD");
            dirty = true;
            save_now = true;
        }
    });
    ctx.data_mut(|d| d.insert_temp(ext_draft_id, (new_ext, new_col, new_badge)));

    if !working.components.extension_rules.is_empty() {
        ui.add_space(sp.xs);
        let mut to_remove: Option<String> = None;
        for rule in &mut working.components.extension_rules {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(".{}", rule.extension))
                        .color(c.accent())
                        .size(t.typography.size_xs)
                        .monospace()
                        .strong(),
                );
                let mut rc = if rule.color.trim().is_empty() {
                    c.text_secondary()
                } else {
                    crate::theme::types::hex_to_color32(&rule.color)
                };
                let sw = ui.color_edit_button_srgba(&mut rc);
                if sw.changed() {
                    rule.color = format_color32_hex(rc);
                    dirty = true;
                    if !sw.dragged() {
                        save_now = true;
                    }
                }
                if sw.drag_stopped() {
                    save_now = true;
                }
                if ui.add(egui::TextEdit::singleline(&mut rule.color).desired_width(74.0).font(FontId::monospace(10.5))).changed() {
                    dirty = true;
                }
                if ui.add(egui::TextEdit::singleline(&mut rule.badge).desired_width(72.0).hint_text("ROZET")).changed() {
                    dirty = true;
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("×").size(11.0).color(c.danger()))
                            .fill(c.bg_surface0())
                            .stroke(Stroke::new(1.0_f32, c.border()))
                            .rounding(Rounding::same(s.radius_sm)),
                    )
                    .clicked()
                {
                    to_remove = Some(rule.extension.clone());
                }
            });
        }
        if let Some(rm_ext) = to_remove {
            working.components.remove_extension_rule(&rm_ext);
            dirty = true;
            save_now = true;
        }
    }
    ui.add_space(sp.md);

    // 6. Theme Bundle (.aexpack) Export / Import with Assets
    section(ui, t, "HAZIR TEMA PAKETİ DIŞA / İÇE AKTAR (.aexpack + VARLIKLAR)");
    ui.add_space(sp.xs);

    let bundle_id = if edit_chooser {
        crate::theme::chooser_theme_id_for(&chooser_base)
    } else {
        engine.active_id.trim_end_matches(".aex").to_string()
    };
    let suggested_out = crate::theme::default_bundle_export_path(&bundle_id);

    let import_path_id = Id::new("studio_bundle_import_path");
    let mut import_path_str: String = ctx.data_mut(|d| d.get_temp(import_path_id).unwrap_or_default());

    ui.horizontal_wrapped(|ui| {
        if ui
            .add(
                egui::Button::new(RichText::new("Bu Temayı Paketle & Dışa Aktar (.aexpack)").size(11.0).color(Color32::WHITE))
                    .fill(c.accent())
                    .stroke(Stroke::NONE)
                    .rounding(Rounding::same(s.radius_sm)),
            )
            .on_hover_text(format!("Tüm renkler, CSS kuralları ve duvar kağıdı/GIF varlıklarını paketler:\n{}", suggested_out.display()))
            .clicked()
        {
            match crate::theme::export_theme_bundle(&bundle_id, &working, &suggested_out) {
                Ok(written) => {
                    import_path_str = written.to_string_lossy().to_string();
                    state.notify.success(format!("Tema paketi dışa aktarıldı: {}", written.display()));
                }
                Err(err) => {
                    state.notify.error(err);
                }
            }
        }
        if let Some(parent_dir) = suggested_out.parent() {
            if ui
                .add(
                    egui::Button::new(RichText::new("Çıktı Klasörünü Aç").size(11.0).color(c.text_secondary()))
                        .fill(c.bg_surface0())
                        .stroke(Stroke::new(1.0_f32, c.border()))
                        .rounding(Rounding::same(s.radius_sm)),
                )
                .clicked()
            {
                let _ = std::fs::create_dir_all(parent_dir);
                let _ = std::process::Command::new("xdg-open")
                    .env("GTK_USE_PORTAL", "1")
                    .arg(parent_dir)
                    .spawn();
            }
        }
    });

    ui.add_space(sp.xs);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Paket Yolu:").color(c.text_secondary()).size(t.typography.size_xs));
        ui.add(
            egui::TextEdit::singleline(&mut import_path_str)
                .desired_width(320.0)
                .hint_text("/home/.../tema.aexpack veya .zip"),
        );
        if ui
            .add(
                egui::Button::new(RichText::new("İçe Aktar & Uygula").size(11.0).color(Color32::WHITE))
                    .fill(c.accent_dim())
                    .stroke(Stroke::new(1.0_f32, c.accent()))
                    .rounding(Rounding::same(s.radius_sm)),
            )
            .clicked()
        {
            let trimmed = import_path_str.trim();
            if trimmed.is_empty() {
                state.notify.error("Önce bir .aexpack veya .zip dosya yolu girin".to_string());
            } else {
                studio_apply_imported_bundle(
                    &ctx,
                    state,
                    engine,
                    std::path::Path::new(trimmed),
                    edit_chooser,
                    is_chooser_mode,
                    draft_id,
                );
            }
        }
    });
    ctx.data_mut(|d| d.insert_temp(import_path_id, import_path_str));

    let discovered = crate::theme::discover_importable_bundles();
    if !discovered.is_empty() {
        ui.add_space(sp.xs);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Bulunan Paketler:").color(c.text_hint()).size(10.5));
            for bundle_p in discovered.iter().take(6) {
                let lbl = bundle_p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if ui
                    .add(
                        egui::Button::new(RichText::new(lbl).size(10.5).color(c.accent()))
                            .fill(c.bg_surface0())
                            .stroke(Stroke::new(1.0_f32, c.border()))
                            .rounding(Rounding::same(s.radius_sm)),
                    )
                    .on_hover_text(bundle_p.to_string_lossy().to_string())
                    .clicked()
                {
                    studio_apply_imported_bundle(
                        &ctx,
                        state,
                        engine,
                        bundle_p,
                        edit_chooser,
                        is_chooser_mode,
                        draft_id,
                    );
                }
            }
        });
    }

    if dirty {
        if edit_chooser {
            ctx.data_mut(|d| d.insert_temp(draft_id, (chooser_base.clone(), working.clone())));
            engine.set_chooser_preview(&state.perf_settings.chooser_theme_id, working.clone());
            if is_chooser_mode {
                ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&working));
            }
        } else {
            engine.active = working.clone();
            engine.invalidate_chooser_theme_cache();
            ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&engine.active));
        }
        ctx.request_repaint();
    }
    if save_now {
        if edit_chooser {
            engine.save_chooser_theme(&chooser_base, &working);
            if state.perf_settings.chooser_theme_id.trim().is_empty() {
                state.perf_settings.chooser_theme_id = chooser_base.clone();
            }
            state.save_perf_settings();
            ctx.data_mut(|d| {
                d.remove_temp::<(String, AexTheme)>(draft_id);
            });
            state.notify.success(format!(
                "Seçici teması kaydedildi: {}",
                crate::theme::chooser_theme_filename(&chooser_base)
            ));
        } else {
            engine.save_active_theme();
            state.notify.success(format!(
                "Ana tema kaydedildi: {}",
                crate::theme::main_theme_filename(&engine.active_id)
            ));
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn section(ui: &mut Ui, t: &AexTheme, label: &str) {
    let c = &t.colors;
    ui.label(
        RichText::new(label)
            .color(c.text_hint())
            .size(t.typography.size_xs)
            .strong()
    );
    let rect = ui.min_rect();
    ui.painter().hline(
        rect.left()..=rect.right(),
        rect.bottom(),
        Stroke::new(1.0_f32, c.border()),
    );
}
