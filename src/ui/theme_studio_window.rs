// src/ui/theme_studio_window.rs
// Bağımsız yeniden boyutlandırılabilir Theme Studio / HTML-CSS-Bootstrap Editor penceresi (`--theme-studio`)

use egui::*;
use crate::theme::{types::{AexTheme, COMPONENT_META, ElementStyle, hex_to_color32}, ThemeEngine};
use super::icon;

pub fn spawn_theme_studio_process() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Uygulama yolu bulunamadı: {}", e))?;
    std::process::Command::new(exe)
        .arg("--theme-studio")
        .spawn()
        .map_err(|e| format!("Theme Studio penceresi başlatılamadı: {}", e))?;
    Ok(())
}

fn format_color32_hex(c32: Color32) -> String {
    if c32.a() < 255 {
        format!("#{:02x}{:02x}{:02x}{:02x}", c32.r(), c32.g(), c32.b(), c32.a())
    } else {
        format!("#{:02x}{:02x}{:02x}", c32.r(), c32.g(), c32.b())
    }
}

fn bootstrap_css_sample(accent_hex: &str) -> String {
    format!(
        ":root {{\n  --bs-primary: {};\n  --bs-border-radius: 12px;\n}}\n\n.file-card {{\n  border-radius: var(--bs-border-radius);\n  border: 1px solid #3c3f58;\n  padding: 8px;\n}}\n\n.file-card:hover {{\n  border-color: var(--bs-primary);\n}}\n\n.btn {{\n  border-radius: 999px;\n  padding: 6px 14px;\n}}\n\n.ext-rs {{\n  color: #dea584;\n  badge: \"RUST\";\n}}\n",
        accent_hex
    )
}

fn studio_section(ui: &mut Ui, t: &AexTheme, label: &str) {
    let c = &t.colors;
    ui.label(RichText::new(label).color(c.text_hint()).size(10.5).strong());
    let rect = ui.min_rect();
    ui.painter().hline(
        rect.left()..=rect.right(),
        rect.bottom(),
        Stroke::new(1.0_f32, c.border()),
    );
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
        ui.allocate_ui_with_layout(Vec2::new(108.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(RichText::new(label).color(c.text_secondary()).size(11.5));
        });
        let mut col = if hex_val.trim().is_empty() {
            c.bg_surface0()
        } else {
            hex_to_color32(hex_val)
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
            ui.label(RichText::new(label).color(c.text_secondary()).size(11.5));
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
            ui.label(RichText::new("Otomatik").color(c.text_hint()).size(11.0).italics());
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StudioPaneTab {
    Visual,
    CssEditor,
    Extensions,
    Bundles,
}

pub struct ThemeStudioApp {
    pub engine: ThemeEngine,
    pub selected_component: String,
    pub active_tab: StudioPaneTab,
    pub new_ext: String,
    pub new_ext_color: String,
    pub new_ext_badge: String,
    pub import_path: String,
    pub status_msg: Option<(String, bool)>,
    pub discovered_bundles: Vec<std::path::PathBuf>,
    pub hover_preview_card: bool,
}

impl ThemeStudioApp {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let _ = crate::font_loader::load_fonts(&cc.egui_ctx);
        let s = Self::new_headless();
        cc.egui_ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&s.engine.active));
        s
    }

    pub fn new_headless() -> Self {
        let engine = ThemeEngine::init();
        let accent = engine.active.colors.accent.clone();
        Self {
            engine,
            selected_component: "file_card".to_string(),
            active_tab: StudioPaneTab::Visual,
            new_ext: String::new(),
            new_ext_color: accent,
            new_ext_badge: String::new(),
            import_path: String::new(),
            status_msg: Some(("Canlı Bağlı — Değişiklikler Arch Explorer penceresine otomatik aktarılır".into(), true)),
            discovered_bundles: crate::theme::discover_importable_bundles(),
            hover_preview_card: false,
        }
    }

    pub fn render_workspace(&mut self, ctx: &Context) {
        let perf = crate::state::load_perf_settings();
        ctx.tessellation_options_mut(|o| {
            o.feathering = !perf.crisp_fonts;
            o.round_text_to_pixels = true;
        });

        let mut working = self.engine.active.clone();
        let c = self.engine.active.colors.clone();
        let s = self.engine.active.shape.clone();
        let mut dirty = false;
        let mut save_now = false;

        // Top Bar
        egui::TopBottomPanel::top("studio_top_bar")
            .exact_height(46.0)
            .frame(egui::Frame {
                fill: c.bg_crust(),
                stroke: Stroke::new(1.0_f32, c.border()),
                inner_margin: Margin::symmetric(14.0, 8.0),
                ..Default::default()
            })
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("◈  Arch Explorer Theme Studio").color(c.accent()).size(14.5).strong());
                    ui.add_space(10.0);

                    let cur_name = self.engine.active.meta.name.clone();
                    egui::ComboBox::from_id_salt("studio_theme_picker")
                        .width(190.0)
                        .selected_text(format!("{} ({})", cur_name, crate::theme::main_theme_filename(&self.engine.active_id)))
                        .show_ui(ui, |ui| {
                            let avail = self.engine.available.clone();
                            for meta in avail {
                                let is_cur = self.engine.active_id == meta.id;
                                if ui.selectable_label(is_cur, format!("{} [{}]", meta.name, meta.id)).clicked() {
                                    self.engine.switch_to(&meta.id, ctx);
                                    working = self.engine.active.clone();
                                    self.status_msg = Some((format!("Tema açıldı: {}", meta.name), true));
                                }
                            }
                        });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Kaydet & Ana Uygulamaya Uygula").color(Color32::WHITE).size(12.0).strong())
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
                                egui::Button::new(RichText::new("Tema Klasörünü Aç").color(c.text_secondary()).size(11.5))
                                    .fill(c.bg_surface0())
                                    .stroke(Stroke::new(1.0_f32, c.border()))
                                    .rounding(Rounding::same(s.radius_sm)),
                            )
                            .clicked()
                        {
                            if let Some(dir) = crate::theme::custom_themes_dir() {
                                let _ = std::process::Command::new("xdg-open")
                                    .env("GTK_USE_PORTAL", "1")
                                    .arg(dir)
                                    .spawn();
                            }
                        }
                    });
                });
            });

        // Right Live Preview Canvas
        egui::SidePanel::right("studio_live_preview_stage")
            .resizable(true)
            .default_width(430.0)
            .width_range(320.0..=640.0)
            .frame(egui::Frame {
                fill: c.bg_mantle(),
                stroke: Stroke::new(1.0_f32, c.border()),
                inner_margin: Margin::same(14.0),
                ..Default::default()
            })
            .show(ctx, |ui| {
                self.render_live_preview_stage(ui, &working);
            });

        // Left Control Workspace
        egui::CentralPanel::default()
            .frame(egui::Frame {
                fill: c.bg_base(),
                inner_margin: Margin::same(14.0),
                ..Default::default()
            })
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (tab, lbl) in [
                        (StudioPaneTab::Visual, "Görsel Stüdyo & Öğeler"),
                        (StudioPaneTab::CssEditor, "HTML / CSS / Bootstrap Editörü"),
                        (StudioPaneTab::Extensions, "Uzantı Rozetleri (.ext-*)"),
                        (StudioPaneTab::Bundles, "Tema Paketi (.aexpack)"),
                    ] {
                        let act = self.active_tab == tab;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(lbl)
                                        .color(if act { Color32::WHITE } else { c.text_secondary() })
                                        .size(12.0)
                                        .strong(),
                                )
                                .fill(if act { c.accent() } else { c.bg_surface0() })
                                .stroke(Stroke::new(1.0_f32, if act { c.accent() } else { c.border() }))
                                .rounding(Rounding::same(s.radius_sm)),
                            )
                            .clicked()
                        {
                            self.active_tab = tab;
                        }
                    }
                });

                if let Some((ref msg, ok)) = self.status_msg {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(msg)
                            .color(if ok { c.success() } else { c.danger() })
                            .size(11.0),
                    );
                }
                ui.add_space(8.0);

                egui::ScrollArea::vertical()
                    .id_salt("standalone_studio_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match self.active_tab {
                            StudioPaneTab::Visual => {
                                studio_section(ui, &working, "BOOTSTRAP HAZIR BİÇİMLER");
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    for (pid, plbl) in [
                                        ("default", "Varsayılan"),
                                        ("bootstrap-rounded", "Rounded (.rounded-3)"),
                                        ("bootstrap-pill", "Pill (.rounded-pill)"),
                                        ("brutalist-sharp", "Sharp (0px)"),
                                        ("glass-morph", "Glassmorphism"),
                                        ("compact-dense", "Compact (.btn-sm)"),
                                    ] {
                                        let active = working.components.bootstrap_preset == pid;
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new(plbl).color(if active { Color32::WHITE } else { c.text_primary() }).size(11.5))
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

                                ui.add_space(12.0);
                                studio_section(ui, &working, "GENEL PALET & KÖŞE YUVARLAKLIĞI");
                                ui.add_space(6.0);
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
                                        studio_color_row(&mut cols[0], &self.engine.active, lbl, fld, false, &mut dirty, &mut save_now);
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
                                        studio_color_row(&mut cols[1], &self.engine.active, lbl, fld, false, &mut dirty, &mut save_now);
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    for (rlbl, rval) in [
                                        ("Köşe S", &mut working.shape.radius_sm),
                                        ("Köşe M", &mut working.shape.radius_md),
                                        ("Köşe L", &mut working.shape.radius_lg),
                                    ] {
                                        ui.label(RichText::new(rlbl).color(c.text_secondary()).size(11.5));
                                        let r = ui.add(egui::Slider::new(rval, 0.0..=28.0).step_by(1.0).custom_formatter(|v, _| format!("{:.0}px", v)));
                                        if r.changed() { dirty = true; }
                                        if r.drag_stopped() { save_now = true; }
                                    }
                                });

                                ui.add_space(12.0);
                                studio_section(ui, &working, "ÖĞE BAZLI DENETÇİ (14 UI BİLEŞENİ)");
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    for (key, css_sel, label_tr) in COMPONENT_META {
                                        let is_sel = self.selected_component == *key;
                                        let customized = working
                                            .components
                                            .element_mut(key)
                                            .map(|el| !el.is_empty())
                                            .unwrap_or(false);
                                        let txt = if customized { format!("{} •", label_tr) } else { (*label_tr).to_string() };
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new(txt).color(if is_sel { Color32::WHITE } else if customized { c.accent() } else { c.text_secondary() }).size(11.0))
                                                    .fill(if is_sel { c.accent() } else { c.bg_surface0() })
                                                    .stroke(Stroke::new(1.0_f32, if is_sel { c.accent() } else { c.border() }))
                                                    .rounding(Rounding::same(s.radius_sm)),
                                            )
                                            .on_hover_text(format!("CSS seçicisi: {}", css_sel))
                                            .clicked()
                                        {
                                            self.selected_component = (*key).to_string();
                                        }
                                    }
                                });
                                ui.add_space(6.0);

                                let sel_title = COMPONENT_META
                                    .iter()
                                    .find(|(k, _, _)| *k == self.selected_component.as_str())
                                    .map(|(_, s, l)| format!("{}  ({})", l, s))
                                    .unwrap_or_else(|| self.selected_component.clone());

                                if let Some(el) = working.components.element_mut(&self.selected_component) {
                                    egui::Frame {
                                        fill: c.bg_surface0(),
                                        stroke: Stroke::new(1.0_f32, c.border()),
                                        rounding: Rounding::same(s.radius_md),
                                        inner_margin: Margin::same(10.0),
                                        ..Default::default()
                                    }
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(sel_title).color(c.accent()).size(12.5).strong());
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ui
                                                    .add(egui::Button::new(RichText::new("Bu Öğeyi Sıfırla").size(11.0).color(c.text_secondary())).fill(c.bg_mantle()))
                                                    .clicked()
                                                {
                                                    *el = ElementStyle::default();
                                                    dirty = true;
                                                    save_now = true;
                                                }
                                            });
                                        });
                                        ui.add_space(6.0);
                                        ui.columns(2, |cols| {
                                            studio_color_row(&mut cols[0], &self.engine.active, "Arka Plan", &mut el.bg, true, &mut dirty, &mut save_now);
                                            studio_color_row(&mut cols[0], &self.engine.active, "Hover Arka", &mut el.bg_hover, true, &mut dirty, &mut save_now);
                                            studio_color_row(&mut cols[0], &self.engine.active, "Aktif/Seçili", &mut el.bg_active, true, &mut dirty, &mut save_now);
                                            studio_color_row(&mut cols[0], &self.engine.active, "Kenar Rengi", &mut el.border_color, true, &mut dirty, &mut save_now);

                                            studio_color_row(&mut cols[1], &self.engine.active, "Metin Rengi", &mut el.fg, true, &mut dirty, &mut save_now);
                                            studio_color_row(&mut cols[1], &self.engine.active, "Hover Metin", &mut el.fg_hover, true, &mut dirty, &mut save_now);
                                            studio_color_row(&mut cols[1], &self.engine.active, "Aktif Metin", &mut el.fg_active, true, &mut dirty, &mut save_now);
                                            studio_color_row(&mut cols[1], &self.engine.active, "Gölge Rengi", &mut el.shadow_color, true, &mut dirty, &mut save_now);
                                        });
                                        ui.add_space(6.0);
                                        studio_opt_slider(ui, &self.engine.active, "Köşe Yuvarlaklık", &mut el.radius, 10.0, 0.0..=32.0, "px", &mut dirty, &mut save_now);
                                        studio_opt_slider(ui, &self.engine.active, "Kenarlık Kalınlığı", &mut el.border_width, 1.5, 0.0..=6.0, "px", &mut dirty, &mut save_now);
                                        studio_opt_slider(ui, &self.engine.active, "Yatay Dolgu (px)", &mut el.padding_x, 8.0, 0.0..=32.0, "px", &mut dirty, &mut save_now);
                                        studio_opt_slider(ui, &self.engine.active, "Dikey Dolgu (py)", &mut el.padding_y, 6.0, 0.0..=24.0, "px", &mut dirty, &mut save_now);
                                        studio_opt_slider(ui, &self.engine.active, "Yazı Boyutu", &mut el.font_size, 13.0, 9.0..=24.0, "px", &mut dirty, &mut save_now);
                                        studio_opt_slider(ui, &self.engine.active, "Opaklık", &mut el.opacity, 0.90, 0.15..=1.0, "", &mut dirty, &mut save_now);
                                        studio_opt_slider(ui, &self.engine.active, "Gölge Bulanıklık", &mut el.shadow_blur, 12.0, 0.0..=36.0, "px", &mut dirty, &mut save_now);
                                    });
                                }
                            }
                            StudioPaneTab::CssEditor => {
                                studio_section(ui, &working, "CANLI HTML / CSS / BOOTSTRAP KOD EDİTÖRÜ");
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("Desteklenenler: :root { --bs-primary: #...; }, .file-card, .file-row, .sidebar, .sidebar-item, .toolbar, .tab-bar, .breadcrumb, .btn, .badge, .form-control, .context-menu, .preview-panel, .statusbar, body, .ext-<uzanti> + :hover / .active")
                                        .color(c.text_hint())
                                        .size(11.0),
                                );
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("Örnek Bootstrap CSS").size(11.5)).fill(c.bg_surface0()).stroke(Stroke::new(1.0_f32, c.border())))
                                        .clicked()
                                    {
                                        working.components.custom_css = bootstrap_css_sample(&working.colors.accent);
                                        crate::theme::external_style::apply_custom_css_rules(&mut working);
                                        dirty = true;
                                        save_now = true;
                                    }
                                    if ui
                                        .add(egui::Button::new(RichText::new("CSS Canlı Uygula & Kaydet").size(11.5).color(Color32::WHITE)).fill(c.accent()))
                                        .clicked()
                                    {
                                        crate::theme::external_style::apply_custom_css_rules(&mut working);
                                        dirty = true;
                                        save_now = true;
                                    }
                                    if ui
                                        .add(egui::Button::new(RichText::new("CSS Temizle").size(11.5)).fill(c.bg_surface0()).stroke(Stroke::new(1.0_f32, c.border())))
                                        .clicked()
                                    {
                                        working.components.custom_css.clear();
                                        let acc = working.colors.accent.clone();
                                        let rules = std::mem::take(&mut working.components.extension_rules);
                                        working.components.apply_bootstrap_preset(&working.components.bootstrap_preset.clone(), &acc);
                                        working.components.extension_rules = rules;
                                        dirty = true;
                                        save_now = true;
                                    }
                                    if ui
                                        .add(egui::Button::new(RichText::new("Tüm Stilleri Sıfırla").size(11.5).color(c.danger())).fill(c.bg_surface0()).stroke(Stroke::new(1.0_f32, c.border())))
                                        .clicked()
                                    {
                                        working.components = crate::theme::types::AexComponents::default();
                                        dirty = true;
                                        save_now = true;
                                    }
                                });
                                ui.add_space(8.0);
                                let te = ui.add_sized(
                                    [ui.available_width(), (ui.available_height() - 12.0).max(280.0)],
                                    egui::TextEdit::multiline(&mut working.components.custom_css)
                                        .code_editor()
                                        .hint_text(":root { --bs-primary: #ff6b9d; }\n.file-card { border-radius: 14px; }"),
                                );
                                if te.changed() {
                                    dirty = true;
                                }
                                if te.lost_focus() {
                                    crate::theme::external_style::apply_custom_css_rules(&mut working);
                                    dirty = true;
                                    save_now = true;
                                }
                            }
                            StudioPaneTab::Extensions => {
                                studio_section(ui, &working, "UZANTI BAZLI ÖZEL ROZET & RENK KURALLARI (.ext-*)");
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("Uzantı:").color(c.text_secondary()).size(11.5));
                                    ui.add(egui::TextEdit::singleline(&mut self.new_ext).desired_width(70.0).hint_text("rs"));
                                    let mut pc = hex_to_color32(&self.new_ext_color);
                                    if ui.color_edit_button_srgba(&mut pc).changed() {
                                        self.new_ext_color = format_color32_hex(pc);
                                    }
                                    ui.add(egui::TextEdit::singleline(&mut self.new_ext_color).desired_width(82.0).font(FontId::monospace(11.0)));
                                    ui.label(RichText::new("Rozet:").color(c.text_secondary()).size(11.5));
                                    ui.add(egui::TextEdit::singleline(&mut self.new_ext_badge).desired_width(76.0).hint_text("RUST"));
                                    if ui.add(egui::Button::new(RichText::new("+ Ekle").color(Color32::WHITE).size(11.5)).fill(c.accent())).clicked() {
                                        let key = crate::theme::types::AexComponents::normalize_ext_key(&self.new_ext);
                                        if !key.is_empty() {
                                            let badge = if self.new_ext_badge.trim().is_empty() { key.to_uppercase() } else { self.new_ext_badge.trim().to_string() };
                                            working.components.upsert_extension_rule(&key, &self.new_ext_color, &badge);
                                            self.new_ext.clear();
                                            self.new_ext_badge.clear();
                                            dirty = true;
                                            save_now = true;
                                        }
                                    }
                                    if ui.add(egui::Button::new(RichText::new("Örnek Kurallar Ekle").size(11.5)).fill(c.bg_surface0())).clicked() {
                                        working.components.upsert_extension_rule("rs", "#dea584", "RUST");
                                        working.components.upsert_extension_rule("py", "#4b8bbe", "PY");
                                        working.components.upsert_extension_rule("blend", "#f5792a", "3D");
                                        working.components.upsert_extension_rule("stl", "#2de2cf", "CAD");
                                        dirty = true;
                                        save_now = true;
                                    }
                                });
                                ui.add_space(8.0);
                                let mut rm_key: Option<String> = None;
                                for rule in &mut working.components.extension_rules {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(format!(".{}", rule.extension)).color(c.accent()).monospace().strong());
                                        let mut rc = hex_to_color32(&rule.color);
                                        let sw = ui.color_edit_button_srgba(&mut rc);
                                        if sw.changed() {
                                            rule.color = format_color32_hex(rc);
                                            dirty = true;
                                            if !sw.dragged() { save_now = true; }
                                        }
                                        if sw.drag_stopped() { save_now = true; }
                                        if ui.add(egui::TextEdit::singleline(&mut rule.color).desired_width(82.0).font(FontId::monospace(11.0))).changed() {
                                            dirty = true;
                                        }
                                        if ui.add(egui::TextEdit::singleline(&mut rule.badge).desired_width(80.0)).changed() {
                                            dirty = true;
                                        }
                                        if ui.add(egui::Button::new(RichText::new("×").color(c.danger()))).clicked() {
                                            rm_key = Some(rule.extension.clone());
                                        }
                                    });
                                }
                                if let Some(k) = rm_key {
                                    working.components.remove_extension_rule(&k);
                                    dirty = true;
                                    save_now = true;
                                }
                            }
                            StudioPaneTab::Bundles => {
                                studio_section(ui, &working, "HAZIR TEMA PAKETİ (.aexpack + VARLIKLAR) DIŞA / İÇE AKTAR");
                                ui.add_space(6.0);
                                let clean_id = self.engine.active_id.trim_end_matches(".aex").to_string();
                                let exp_path = crate::theme::default_bundle_export_path(&clean_id);
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("Paketi Dışa Aktar (.aexpack)").color(Color32::WHITE).size(12.0)).fill(c.accent()))
                                        .clicked()
                                    {
                                        match crate::theme::export_theme_bundle(&clean_id, &working, &exp_path) {
                                            Ok(out) => {
                                                self.import_path = out.to_string_lossy().to_string();
                                                self.discovered_bundles = crate::theme::discover_importable_bundles();
                                                self.status_msg = Some((format!("Paket dışa aktarıldı: {}", out.display()), true));
                                            }
                                            Err(err) => self.status_msg = Some((err, false)),
                                        }
                                    }
                                    if ui
                                        .add(egui::Button::new(RichText::new("Paketleri Tara").size(11.5)).fill(c.bg_surface0()).stroke(Stroke::new(1.0_f32, c.border())))
                                        .clicked()
                                    {
                                        self.discovered_bundles = crate::theme::discover_importable_bundles();
                                    }
                                });
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("Paket Yolu:").color(c.text_secondary()).size(11.5));
                                    ui.add(egui::TextEdit::singleline(&mut self.import_path).desired_width(300.0).hint_text("/home/.../tema.aexpack"));
                                    if ui.add(egui::Button::new(RichText::new("İçe Aktar & Uygula").color(Color32::WHITE).size(11.5)).fill(c.accent_dim())).clicked() {
                                        let p = self.import_path.trim().to_string();
                                        if !p.is_empty() {
                                            match crate::theme::import_theme_bundle(std::path::Path::new(&p)) {
                                                Ok((new_id, _)) => {
                                                    self.engine.refresh_available();
                                                    self.engine.switch_to(&new_id, ctx);
                                                    working = self.engine.active.clone();
                                                    self.status_msg = Some((format!("Tema paketi yüklendi: {}", new_id), true));
                                                }
                                                Err(err) => self.status_msg = Some((err, false)),
                                            }
                                        }
                                    }
                                });
                                ui.add_space(8.0);
                                if self.discovered_bundles.is_empty() {
                                    ui.label(
                                        RichText::new("Yüklenecek doğrulanmış .aexpack veya tema içeren .zip paketi bulunamadı.")
                                            .color(c.text_hint())
                                            .size(11.0)
                                            .italics(),
                                    );
                                } else {
                                    ui.label(RichText::new("Doğrulanmış Tema Paketleri (.aexpack / içe aktarma uyumlu .zip):").color(c.text_hint()).size(11.0));
                                    for bp in self.discovered_bundles.clone() {
                                        let lbl = bp.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                        if ui.add(egui::Button::new(RichText::new(lbl).color(c.accent()).size(11.5)).fill(c.bg_surface0())).clicked() {
                                            match crate::theme::import_theme_bundle(&bp) {
                                                Ok((new_id, _)) => {
                                                    self.engine.refresh_available();
                                                    self.engine.switch_to(&new_id, ctx);
                                                    working = self.engine.active.clone();
                                                    self.status_msg = Some((format!("Paket yüklendi: {}", new_id), true));
                                                }
                                                Err(err) => self.status_msg = Some((err, false)),
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    });
            });

        if dirty {
            self.engine.active = working.clone();
            ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.engine.active));
            ctx.request_repaint();
        }
        if save_now {
            self.engine.save_active_theme();
            self.status_msg = Some((
                format!(
                    "Kaydedildi ({}) — Açık Arch Explorer penceresi <0.5sn içinde güncellenir",
                    crate::theme::main_theme_filename(&self.engine.active_id)
                ),
                true,
            ));
        }
    }

    fn render_live_preview_stage(&mut self, ui: &mut Ui, w: &AexTheme) {
        let wc = &w.colors;
        let ws = &w.shape;
        ui.label(RichText::new("CANLI ÖNİZLEME SAHNESİ").color(wc.accent()).size(11.5).strong());
        ui.add_space(6.0);

        let tb_comp = &w.components.toolbar;
        egui::Frame {
            fill: tb_comp.bg_color().unwrap_or_else(|| wc.bg_surface0()),
            stroke: Stroke::new(tb_comp.border_width.unwrap_or(1.0), tb_comp.border_color_val().unwrap_or_else(|| wc.border())),
            rounding: Rounding::same(tb_comp.radius.unwrap_or(ws.radius_sm)),
            inner_margin: Margin::symmetric(tb_comp.padding_x.unwrap_or(8.0), tb_comp.padding_y.unwrap_or(5.0)),
            ..Default::default()
        }
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} /home/ALX/Projeler", icon(w, "folder"))).color(tb_comp.fg_color().unwrap_or_else(|| wc.text_primary())).size(tb_comp.font_size.unwrap_or(12.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let btn_c = &w.components.button;
                    let _ = ui.add(
                        egui::Button::new(RichText::new("Araçlar (.btn)").color(btn_c.fg_color().unwrap_or(Color32::WHITE)).size(btn_c.font_size.unwrap_or(11.0)))
                            .fill(btn_c.bg_color().unwrap_or_else(|| wc.accent()))
                            .stroke(Stroke::new(btn_c.border_width.unwrap_or(1.0), btn_c.border_color_val().unwrap_or_else(|| wc.accent())))
                            .rounding(Rounding::same(btn_c.radius.unwrap_or(ws.radius_sm))),
                    );
                });
            });
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            // Miniature Sidebar
            let sb_c = &w.components.sidebar;
            let sbi_c = &w.components.sidebar_item;
            egui::Frame {
                fill: sb_c.bg_color().unwrap_or_else(|| wc.bg_mantle()),
                stroke: Stroke::new(sb_c.border_width.unwrap_or(1.0), sb_c.border_color_val().unwrap_or_else(|| wc.border())),
                rounding: Rounding::same(sb_c.radius.unwrap_or(ws.radius_sm)),
                inner_margin: Margin::same(8.0),
                ..Default::default()
            }
            .show(ui, |ui| {
                ui.set_width(126.0);
                for (active, lbl) in [(true, "Ev Dizini"), (false, "İndirilenler"), (false, "Belgeler")] {
                    egui::Frame {
                        fill: if active { sbi_c.bg_active_color().unwrap_or_else(|| wc.bg_surface2()) } else { sbi_c.bg_color().unwrap_or(Color32::TRANSPARENT) },
                        rounding: Rounding::same(sbi_c.radius.unwrap_or(ws.radius_sm)),
                        stroke: if active { Stroke::new(sbi_c.border_width.unwrap_or(1.0), sbi_c.border_color_val().unwrap_or_else(|| wc.accent())) } else { Stroke::NONE },
                        inner_margin: Margin::symmetric(6.0, 4.0),
                        ..Default::default()
                    }
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(lbl)
                                .color(if active { sbi_c.fg_active_color().unwrap_or_else(|| wc.accent()) } else { sbi_c.fg_color().unwrap_or_else(|| wc.text_secondary()) })
                                .size(sbi_c.font_size.unwrap_or(11.5)),
                        );
                    });
                }
            });

            ui.add_space(8.0);

            // Miniature File Cards (hoverable!)
            let fc_c = &w.components.file_card;
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    let rs_col = crate::ui::extension_badge_for_entry(w, "rs")
                        .and_then(|(_, c)| c)
                        .unwrap_or_else(|| Color32::from_rgb(222, 114, 60));
                    let rs_badge = crate::ui::extension_badge_for_entry(w, "rs")
                        .map(|(l, _)| l)
                        .unwrap_or_else(|| "RS".to_string());

                    for (is_hov, title, ico, icol, bdg) in [
                        (false, "Projeler", icon(w, "folder"), wc.tag_color_by_name("purple"), None),
                        (true, "main.rs", icon(w, "code"), rs_col, Some(rs_badge)),
                    ] {
                        let fill = if is_hov {
                            fc_c.bg_hover_color().unwrap_or_else(|| wc.bg_surface1())
                        } else {
                            fc_c.bg_color().unwrap_or_else(|| wc.bg_surface0())
                        };
                        let resp = egui::Frame {
                            fill,
                            stroke: Stroke::new(
                                fc_c.border_width.unwrap_or(if is_hov { 1.4 } else { 1.0 }),
                                fc_c.border_color_val().unwrap_or_else(|| if is_hov { wc.accent() } else { wc.border() }),
                            ),
                            rounding: Rounding::same(fc_c.radius.unwrap_or(ws.radius_md)),
                            inner_margin: Margin::symmetric(fc_c.padding_x.unwrap_or(10.0), fc_c.padding_y.unwrap_or(8.0)),
                            ..Default::default()
                        }
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new(82.0, 68.0));
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new(ico).color(icol).size(22.0));
                                ui.label(RichText::new(title).color(if is_hov { fc_c.fg_hover_color().unwrap_or_else(|| wc.text_primary()) } else { fc_c.fg_color().unwrap_or_else(|| wc.text_primary()) }).size(fc_c.font_size.unwrap_or(11.5)));
                                if let Some(b) = bdg {
                                    ui.label(RichText::new(b).color(icol).size(9.5).strong());
                                }
                            });
                        });
                        if resp.response.hovered() {
                            self.hover_preview_card = is_hov;
                        }
                    }
                });

                ui.add_space(6.0);
                // List Row preview
                let fr_c = &w.components.file_row;
                egui::Frame {
                    fill: fr_c.bg_color().unwrap_or_else(|| wc.bg_surface0()),
                    stroke: Stroke::new(fr_c.border_width.unwrap_or(1.0), fr_c.border_color_val().unwrap_or_else(|| wc.border())),
                    rounding: Rounding::same(fr_c.radius.unwrap_or(ws.radius_sm)),
                    inner_margin: Margin::symmetric(fr_c.padding_x.unwrap_or(8.0), fr_c.padding_y.unwrap_or(5.0)),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("notlar.txt  (.file-row)").color(fr_c.fg_color().unwrap_or_else(|| wc.text_primary())).size(fr_c.font_size.unwrap_or(11.5)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new("12.4 KB").color(wc.text_hint()).size(10.5));
                        });
                    });
                });
            });
        });

        ui.add_space(8.0);
        // Statusbar preview
        let sb = &w.components.statusbar;
        egui::Frame {
            fill: sb.bg_color().unwrap_or_else(|| wc.bg_crust()),
            stroke: Stroke::new(sb.border_width.unwrap_or(1.0), sb.border_color_val().unwrap_or_else(|| wc.border())),
            rounding: Rounding::same(sb.radius.unwrap_or(ws.radius_sm)),
            inner_margin: Margin::symmetric(sb.padding_x.unwrap_or(8.0), sb.padding_y.unwrap_or(4.0)),
            ..Default::default()
        }
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("2 öğe • .statusbar").color(sb.fg_color().unwrap_or_else(|| wc.text_hint())).size(sb.font_size.unwrap_or(11.0)));
            });
        });
    }
}

impl eframe::App for ThemeStudioApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.render_workspace(ctx);
    }
}
