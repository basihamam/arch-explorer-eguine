// src/ui/theme_studio_window.rs
// Bağımsız yeniden boyutlandırılabilir Arch Explorer Theme Studio uygulaması (`--theme-studio`)
// Tüm CSS / Bootstrap kodlaması, saydamlık/varlık efektleri, 14 UI bileşeni ve Ana / Dosya Seçici tema yönetimi buradan yürütülür.

use egui::*;
use crate::theme::{
    types::{AexTheme, COMPONENT_META, ElementStyle, IconStyle, hex_to_color32},
    ThemeEngine,
};
use super::icon;

pub fn spawn_theme_studio_process() -> Result<(), String> {
    spawn_theme_studio_process_with_target(false)
}

pub fn spawn_theme_studio_process_with_target(for_chooser: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Uygulama yolu bulunamadı: {}", e))?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--theme-studio");
    if for_chooser {
        cmd.arg("--chooser-theme");
    }
    cmd.spawn()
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
        ":root {{\n  --bs-primary: {};\n  --bs-border-radius: 12px;\n}}\n\n.file-card {{\n  border-radius: var(--bs-border-radius);\n  border: 1px solid #3c3f58;\n  padding: 8px;\n}}\n\n.file-card:hover {{\n  border-color: var(--bs-primary);\n}}\n\n.btn {{\n  border-radius: 999px;\n  padding: 6px 14px;\n}}\n\n.sidebar-item.active {{\n  border-color: var(--bs-primary);\n  border-width: 2px;\n}}\n\n.ext-rs {{\n  color: #dea584;\n  badge: \"RUST\";\n}}\n",
        accent_hex
    )
}

fn studio_glass_css_sample(accent_hex: &str) -> String {
    format!(
        ":root {{\n  --bs-primary: {};\n}}\n\n.sidebar {{\n  opacity: 0.72;\n  border-radius: 14px;\n}}\n\n.file-card {{\n  opacity: 0.85;\n  border-radius: 14px;\n  border: 1px solid #45475a;\n}}\n\n.file-card:hover {{\n  border-color: var(--bs-primary);\n  border-width: 2px;\n}}\n\n.context-menu {{\n  border-radius: 12px;\n  opacity: 0.92;\n}}\n",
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

fn studio_pct_slider(
    ui: &mut Ui,
    t: &AexTheme,
    label: &str,
    val: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    dirty: &mut bool,
    save_now: &mut bool,
) {
    let c = &t.colors;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(152.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(RichText::new(label).color(c.text_secondary()).size(11.5));
        });
        let r = ui.add(
            egui::Slider::new(val, range)
                .step_by(0.01)
                .custom_formatter(|n, _| format!("{:.0}%", n * 100.0)),
        );
        if r.changed() {
            *dirty = true;
            if !r.dragged() {
                *save_now = true;
            }
        }
        if r.drag_stopped() {
            *save_now = true;
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StudioTarget {
    Main,
    Chooser,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StudioPaneTab {
    ThemesAndEffects,
    Visual,
    CssEditor,
    Extensions,
    Bundles,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PreviewMode {
    MainCards,
    MainList,
    FileChooser,
}

pub struct ThemeStudioApp {
    pub engine: ThemeEngine,
    pub target: StudioTarget,
    pub chooser_working: AexTheme,
    pub perf: crate::state::PerfSettings,
    pub selected_component: String,
    pub active_tab: StudioPaneTab,
    pub preview_mode: PreviewMode,
    pub preview_context_menu: bool,
    pub auto_apply_css: bool,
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
        let mut engine = ThemeEngine::init();
        let perf = crate::state::load_perf_settings();
        let chooser_base = if perf.chooser_theme_id.trim().is_empty() {
            engine.active_id.clone()
        } else {
            perf.chooser_theme_id.clone()
        };
        let chooser_working = engine.chooser_theme_for_edit(&chooser_base);
        let accent = engine.active.colors.accent.clone();
        Self {
            engine,
            target: StudioTarget::Main,
            chooser_working,
            perf,
            selected_component: "file_card".to_string(),
            active_tab: StudioPaneTab::ThemesAndEffects,
            preview_mode: PreviewMode::MainCards,
            preview_context_menu: false,
            auto_apply_css: true,
            new_ext: String::new(),
            new_ext_color: accent,
            new_ext_badge: String::new(),
            import_path: String::new(),
            status_msg: Some((
                "Canlı Senkron Aktif — Tüm değişiklikler açık Arch Explorer ve Dosya Seçici pencerelerine anında yansır".into(),
                true,
            )),
            discovered_bundles: crate::theme::discover_importable_bundles(),
            hover_preview_card: false,
        }
    }

    pub fn set_target_mode(&mut self, tgt: StudioTarget, ctx: &Context) {
        self.target = tgt;
        if tgt == StudioTarget::Chooser {
            let base = self.chooser_base_id();
            self.chooser_working = self.engine.chooser_theme_for_edit(&base);
            self.preview_mode = PreviewMode::FileChooser;
            ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.chooser_working));
        } else {
            self.preview_mode = PreviewMode::MainCards;
            ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.engine.active));
        }
        ctx.request_repaint();
    }

    fn chooser_base_id(&self) -> String {
        if self.perf.chooser_theme_id.trim().is_empty() {
            self.engine.active_id.trim().trim_end_matches(".aex").to_string()
        } else {
            self.perf.chooser_theme_id.trim().trim_end_matches(".aex").to_string()
        }
    }

    pub fn render_workspace(&mut self, ctx: &Context) {
        ctx.tessellation_options_mut(|o| {
            o.feathering = !self.perf.crisp_fonts;
            o.round_text_to_pixels = true;
        });

        let mut working = match self.target {
            StudioTarget::Main => self.engine.active.clone(),
            StudioTarget::Chooser => self.chooser_working.clone(),
        };
        let ui_theme = working.clone();
        let c = ui_theme.colors.clone();
        let s = ui_theme.shape.clone();
        let mut dirty = false;
        let mut save_now = false;
        let mut perf_dirty = false;

        // ── Top Bar: Target Switcher + Theme Picker + Save ────────────────────
        egui::TopBottomPanel::top("studio_top_bar")
            .exact_height(50.0)
            .frame(egui::Frame {
                fill: c.bg_crust(),
                stroke: Stroke::new(1.0_f32, c.border()),
                inner_margin: Margin::symmetric(14.0, 8.0),
                ..Default::default()
            })
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("◈  Theme Studio").color(c.accent()).size(14.5).strong());
                    ui.add_space(10.0);

                    // Target switch: Ana Pencere vs Dosya Seçici
                    for (tgt, lbl) in [
                        (StudioTarget::Main, "Ana Uygulama"),
                        (StudioTarget::Chooser, "Dosya Seçici"),
                    ] {
                        let active = self.target == tgt;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(lbl)
                                        .color(if active { Color32::WHITE } else { c.text_secondary() })
                                        .size(11.5)
                                        .strong(),
                                )
                                .fill(if active { c.accent() } else { c.bg_surface0() })
                                .stroke(Stroke::new(1.0_f32, if active { c.accent() } else { c.border() }))
                                .rounding(Rounding::same(s.radius_sm)),
                            )
                            .clicked()
                            && !active
                        {
                            self.set_target_mode(tgt, ctx);
                            working = match self.target {
                                StudioTarget::Main => self.engine.active.clone(),
                                StudioTarget::Chooser => self.chooser_working.clone(),
                            };
                        }
                    }

                    ui.add_space(8.0);
                    let file_badge = match self.target {
                        StudioTarget::Main => crate::theme::main_theme_filename(&self.engine.active_id),
                        StudioTarget::Chooser => crate::theme::chooser_theme_filename(&self.chooser_base_id()),
                    };
                    egui::ComboBox::from_id_salt("studio_theme_picker")
                        .width(210.0)
                        .selected_text(format!("{} ({})", working.meta.name, file_badge))
                        .show_ui(ui, |ui| {
                            let avail = self.engine.available.clone();
                            for meta in avail {
                                let is_cur = match self.target {
                                    StudioTarget::Main => self.engine.active_id == meta.id,
                                    StudioTarget::Chooser => self.chooser_base_id() == meta.id,
                                };
                                if ui.selectable_label(is_cur, format!("{} [{}]", meta.name, meta.id)).clicked() {
                                    if self.target == StudioTarget::Main {
                                        self.engine.switch_to(&meta.id, ctx);
                                        working = self.engine.active.clone();
                                    } else {
                                        self.perf.chooser_theme_id = meta.id.clone();
                                        crate::state::save_perf_settings_to_disk(&self.perf);
                                        self.chooser_working = self.engine.chooser_theme_for_edit(&meta.id);
                                        self.engine.save_chooser_theme(&meta.id, &self.chooser_working);
                                        working = self.chooser_working.clone();
                                    }
                                    self.status_msg = Some((format!("Tema açıldı: {}", meta.name), true));
                                }
                            }
                        });

                    if self.target == StudioTarget::Chooser && !self.perf.chooser_theme_id.trim().is_empty() {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("↺ Ana Temayı Paylaş").size(11.0).color(c.text_secondary()))
                                    .fill(c.bg_surface0())
                                    .stroke(Stroke::new(1.0_f32, c.border()))
                                    .rounding(Rounding::same(s.radius_sm)),
                            )
                            .clicked()
                        {
                            self.perf.chooser_theme_id.clear();
                            crate::theme::save_chooser_theme_name("");
                            crate::state::save_perf_settings_to_disk(&self.perf);
                            self.engine.invalidate_chooser_theme_cache();
                            self.chooser_working = self.engine.active.clone();
                            working = self.chooser_working.clone();
                            self.status_msg = Some(("Dosya Seçici ana temayı paylaşacak şekilde sıfırlandı".into(), true));
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Kaydet & Canlı Uygula").color(Color32::WHITE).size(12.0).strong())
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
                                egui::Button::new(RichText::new("Tema Klasörü").color(c.text_secondary()).size(11.5))
                                    .fill(c.bg_surface0())
                                    .stroke(Stroke::new(1.0_f32, c.border()))
                                    .rounding(Rounding::same(s.radius_sm)),
                            )
                            .clicked()
                        {
                            if let Some(dir) = crate::theme::custom_themes_dir() {
                                let _ = std::fs::create_dir_all(&dir);
                                let _ = std::process::Command::new("xdg-open")
                                    .env("GTK_USE_PORTAL", "1")
                                    .arg(dir)
                                    .spawn();
                            }
                        }
                    });
                });
            });

        // ── Right Live Application Preview Stage (Geniş İnteraktif Sahne) ────
        egui::SidePanel::right("studio_live_preview_stage")
            .resizable(true)
            .default_width(550.0)
            .width_range(420.0..=780.0)
            .frame(egui::Frame {
                fill: c.bg_mantle(),
                stroke: Stroke::new(1.0_f32, c.border()),
                inner_margin: Margin::same(14.0),
                ..Default::default()
            })
            .show(ctx, |ui| {
                self.render_live_preview_stage(ui, &working);
            });

        // ── Left/Center Control Workspace ─────────────────────────────────────
        egui::CentralPanel::default()
            .frame(egui::Frame {
                fill: c.bg_base(),
                inner_margin: Margin::same(14.0),
                ..Default::default()
            })
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (tab, lbl) in [
                        (StudioPaneTab::ThemesAndEffects, "Tema, Opaklık & Varlıklar"),
                        (StudioPaneTab::Visual, "Görsel Öğeler & Bootstrap"),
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
                                        .size(11.5)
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
                            StudioPaneTab::ThemesAndEffects => {
                                self.render_themes_and_effects_tab(ui, &ui_theme, &mut working, &mut dirty, &mut save_now, &mut perf_dirty, ctx);
                            }
                            StudioPaneTab::Visual => {
                                self.render_visual_tab(ui, &ui_theme, &mut working, &mut dirty, &mut save_now);
                            }
                            StudioPaneTab::CssEditor => {
                                self.render_css_editor_tab(ui, &ui_theme, &mut working, &mut dirty, &mut save_now);
                            }
                            StudioPaneTab::Extensions => {
                                self.render_extensions_tab(ui, &ui_theme, &mut working, &mut dirty, &mut save_now);
                            }
                            StudioPaneTab::Bundles => {
                                self.render_bundles_tab(ui, &ui_theme, &mut working, &mut dirty, &mut save_now, ctx);
                            }
                        }
                    });
            });

        if perf_dirty {
            crate::state::save_perf_settings_to_disk(&self.perf);
        }

        if dirty {
            if self.target == StudioTarget::Main {
                self.engine.active = working.clone();
                ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.engine.active));
            } else {
                self.chooser_working = working.clone();
                ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.chooser_working));
            }
            ctx.request_repaint();
        }
        if save_now {
            if self.target == StudioTarget::Main {
                self.engine.save_active_theme();
                self.status_msg = Some((
                    format!(
                        "Ana tema kaydedildi ({}) — Açık Arch Explorer penceresi <0.5sn içinde güncellenir",
                        crate::theme::main_theme_filename(&self.engine.active_id)
                    ),
                    true,
                ));
            } else {
                let chooser_base = self.chooser_base_id();
                if self.perf.chooser_theme_id.trim().is_empty() {
                    self.perf.chooser_theme_id = chooser_base.clone();
                    crate::state::save_perf_settings_to_disk(&self.perf);
                }
                self.engine.save_chooser_theme(&chooser_base, &self.chooser_working);
                self.status_msg = Some((
                    format!(
                        "Seçici teması kaydedildi ({}) — Açık Dosya Seçici <0.5sn içinde güncellenir",
                        crate::theme::chooser_theme_filename(&chooser_base)
                    ),
                    true,
                ));
            }
        }
    }

    fn render_themes_and_effects_tab(
        &mut self,
        ui: &mut Ui,
        ui_theme: &AexTheme,
        working: &mut AexTheme,
        dirty: &mut bool,
        save_now: &mut bool,
        perf_dirty: &mut bool,
        ctx: &Context,
    ) {
        let c = &ui_theme.colors;
        let s = &ui_theme.shape;

        studio_section(ui, ui_theme, "HAZIR & ÖZEL TEMALAR");
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add(egui::Button::new(RichText::new("Temaları Yenile").size(11.5)).fill(c.bg_surface0()).stroke(Stroke::new(1.0_f32, c.border()))).clicked() {
                self.engine.refresh_available();
            }
            let avail = self.engine.available.clone();
            for meta in avail {
                let is_cur = match self.target {
                    StudioTarget::Main => self.engine.active_id == meta.id,
                    StudioTarget::Chooser => self.chooser_base_id() == meta.id,
                };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(&meta.name)
                                .color(if is_cur { Color32::WHITE } else { c.text_primary() })
                                .size(11.5),
                        )
                        .fill(if is_cur { c.accent() } else { c.bg_surface0() })
                        .stroke(Stroke::new(1.0_f32, if is_cur { c.accent() } else { c.border() }))
                        .rounding(Rounding::same(s.radius_sm)),
                    )
                    .clicked()
                    && !is_cur
                {
                    if self.target == StudioTarget::Main {
                        self.engine.switch_to(&meta.id, ctx);
                        *working = self.engine.active.clone();
                    } else {
                        self.perf.chooser_theme_id = meta.id.clone();
                        *perf_dirty = true;
                        self.chooser_working = self.engine.chooser_theme_for_edit(&meta.id);
                        self.engine.save_chooser_theme(&meta.id, &self.chooser_working);
                        *working = self.chooser_working.clone();
                    }
                    self.status_msg = Some((format!("Tema seçildi: {}", meta.name), true));
                }
            }
        });

        ui.add_space(12.0);
        studio_section(ui, ui_theme, "İKON STİLİ & ŞEFFAFLIK / BLUR");
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (lbl, style) in [
                ("Nerd Font", IconStyle::Nerd),
                ("Emoji", IconStyle::Emoji),
                ("Minimal", IconStyle::Minimal),
            ] {
                let active = working.icons.style == style;
                if ui
                    .add(
                        egui::Button::new(RichText::new(lbl).color(if active { Color32::WHITE } else { c.text_secondary() }).size(11.5))
                            .fill(if active { c.accent() } else { c.bg_surface0() })
                            .stroke(Stroke::new(1.0_f32, if active { c.accent() } else { c.border() }))
                            .rounding(Rounding::same(s.radius_sm)),
                    )
                    .clicked()
                {
                    working.icons.style = style;
                    *dirty = true;
                    *save_now = true;
                }
            }
            ui.add_space(10.0);
            if ui.checkbox(&mut working.effects.glass_panels, RichText::new("Glass panels (compositor blur)").color(c.text_secondary()).size(12.0)).changed() {
                *dirty = true;
                *save_now = true;
            }
        });
        ui.add_space(6.0);
        studio_pct_slider(ui, ui_theme, "Window Opacity", &mut working.effects.window_opacity, 0.0..=1.0, dirty, save_now);
        studio_pct_slider(ui, ui_theme, "Sidebar Opacity", &mut working.effects.sidebar_opacity, 0.0..=1.0, dirty, save_now);
        studio_pct_slider(ui, ui_theme, "File Cards Opacity", &mut working.effects.card_opacity, 0.0..=1.0, dirty, save_now);
        studio_pct_slider(ui, ui_theme, "Toolbar & Tabs Opacity", &mut working.effects.toolbar_opacity, 0.0..=1.0, dirty, save_now);
        studio_pct_slider(ui, ui_theme, "Dialog & Panel Opacity", &mut working.effects.panel_opacity, 0.0..=1.0, dirty, save_now);

        ui.add_space(12.0);
        studio_section(ui, ui_theme, "ARKA PLAN, DUVAR KAĞIDI & MASKOT VARLIKLARI");
        ui.add_space(6.0);
        studio_pct_slider(ui, ui_theme, "Wallpaper Opacity", &mut working.assets.wallpaper_opacity, 0.0..=1.0, dirty, save_now);
        studio_pct_slider(ui, ui_theme, "Wallpaper Tint", &mut working.assets.wallpaper_tint_opacity, 0.0..=1.0, dirty, save_now);
        studio_pct_slider(ui, ui_theme, "Sidebar Art Opacity", &mut working.assets.sidebar_image_opacity, 0.0..=1.0, dirty, save_now);
        studio_pct_slider(ui, ui_theme, "Preview Art Opacity", &mut working.assets.preview_image_opacity, 0.0..=1.0, dirty, save_now);
        studio_pct_slider(ui, ui_theme, "Mascot GIF Opacity", &mut working.assets.mascot_opacity, 0.0..=1.0, dirty, save_now);

        for (lbl, path_val) in [
            ("Wallpaper Dosyası", &mut working.assets.wallpaper),
            ("Sidebar Görseli", &mut working.assets.sidebar_image),
            ("Önizleme Görseli", &mut working.assets.preview_image),
            ("Mascot GIF / Görsel", &mut working.assets.mascot_gif),
        ] {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(152.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.label(RichText::new(lbl).color(c.text_secondary()).size(11.5));
                });
                let te = ui.add(egui::TextEdit::singleline(path_val).desired_width(240.0).hint_text("assets/... veya tam yol"));
                if te.changed() { *dirty = true; }
                if te.lost_focus() { *save_now = true; }
                if !path_val.is_empty() && ui.button("Temizle").clicked() {
                    path_val.clear();
                    *dirty = true;
                    *save_now = true;
                }
            });
        }
        if ui.checkbox(&mut working.assets.mascot_frame, RichText::new("Mascot GIF Frame Box").color(c.text_secondary()).size(12.0)).changed() {
            *dirty = true;
            *save_now = true;
        }

        ui.add_space(12.0);
        let scale_hdr = if self.target == StudioTarget::Chooser {
            "DOSYA SEÇİCİ ÖLÇEĞİ & YAZI NETLİĞİ"
        } else {
            "ANA PENCERE ÖLÇEĞİ & YAZI NETLİĞİ"
        };
        studio_section(ui, ui_theme, scale_hdr);
        ui.add_space(6.0);
        let mut scale_save = false;
        let sliders: [(&str, &mut f32, std::ops::RangeInclusive<f32>, bool); 4] = if self.target == StudioTarget::Chooser {
            [
                ("Seçici UI Ölçeği", &mut self.perf.chooser_ui_scale, 0.75..=1.50, false),
                ("Seçici Dosya Ölçeği", &mut self.perf.chooser_view_scale, 0.60..=2.00, false),
                ("Yazı Boyutu Çarpanı", &mut self.perf.font_scale, 0.80..=1.40, false),
                ("Seçici Kenar Çubuğu (px)", &mut self.perf.chooser_sidebar_width, 130.0..=340.0, true),
            ]
        } else {
            [
                ("Genel Arayüz Ölçeği", &mut self.perf.ui_scale, 0.75..=1.50, false),
                ("Yazı Boyutu Çarpanı", &mut self.perf.font_scale, 0.80..=1.40, false),
                ("İkon & Simge Boyutu", &mut self.perf.icon_scale, 0.80..=1.50, false),
                ("Sağ Tık Menüsü", &mut self.perf.context_menu_scale, 0.75..=1.35, false),
            ]
        };
        for (lbl, val, range, is_px) in sliders {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(152.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.label(RichText::new(lbl).color(c.text_secondary()).size(11.5));
                });
                let step = if is_px { 4.0 } else { 0.05 };
                let r = ui.add(
                    egui::Slider::new(val, range)
                        .step_by(step)
                        .custom_formatter(move |n, _| {
                            if is_px {
                                format!("{:.0} px", n)
                            } else {
                                format!("{:.0}%", n * 100.0)
                            }
                        }),
                );
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    scale_save = true;
                }
            });
        }
        if ui
            .checkbox(
                &mut self.perf.crisp_fonts,
                RichText::new("Keskin Yazı Modu (Feathering Kapat + Tam Piksel Font)").color(c.text_secondary()).size(12.0),
            )
            .changed()
        {
            scale_save = true;
        }
        if scale_save {
            *perf_dirty = true;
        }
    }

    fn render_visual_tab(
        &mut self,
        ui: &mut Ui,
        ui_theme: &AexTheme,
        working: &mut AexTheme,
        dirty: &mut bool,
        save_now: &mut bool,
    ) {
        let c = &ui_theme.colors;
        let s = &ui_theme.shape;

        studio_section(ui, ui_theme, "BOOTSTRAP HAZIR BİÇİMLER");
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
                    crate::theme::external_style::apply_custom_css_rules(working);
                    *dirty = true;
                    *save_now = true;
                }
            }
        });

        ui.add_space(12.0);
        studio_section(ui, ui_theme, "GENEL PALET & KÖŞE YUVARLAKLIĞI");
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
                studio_color_row(&mut cols[0], ui_theme, lbl, fld, false, dirty, save_now);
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
                studio_color_row(&mut cols[1], ui_theme, lbl, fld, false, dirty, save_now);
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
                if r.changed() { *dirty = true; }
                if r.drag_stopped() { *save_now = true; }
            }
        });

        ui.add_space(12.0);
        studio_section(ui, ui_theme, "ÖĞE BAZLI DENETÇİ (14 UI BİLEŞENİ)");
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
                            *dirty = true;
                            *save_now = true;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.columns(2, |cols| {
                    studio_color_row(&mut cols[0], ui_theme, "Arka Plan", &mut el.bg, true, dirty, save_now);
                    studio_color_row(&mut cols[0], ui_theme, "Hover Arka", &mut el.bg_hover, true, dirty, save_now);
                    studio_color_row(&mut cols[0], ui_theme, "Aktif/Seçili", &mut el.bg_active, true, dirty, save_now);
                    studio_color_row(&mut cols[0], ui_theme, "Kenar Rengi", &mut el.border_color, true, dirty, save_now);

                    studio_color_row(&mut cols[1], ui_theme, "Metin Rengi", &mut el.fg, true, dirty, save_now);
                    studio_color_row(&mut cols[1], ui_theme, "Hover Metin", &mut el.fg_hover, true, dirty, save_now);
                    studio_color_row(&mut cols[1], ui_theme, "Aktif Metin", &mut el.fg_active, true, dirty, save_now);
                    studio_color_row(&mut cols[1], ui_theme, "Gölge Rengi", &mut el.shadow_color, true, dirty, save_now);
                });
                ui.add_space(6.0);
                studio_opt_slider(ui, ui_theme, "Köşe Yuvarlaklık", &mut el.radius, 10.0, 0.0..=32.0, "px", dirty, save_now);
                studio_opt_slider(ui, ui_theme, "Kenarlık Kalınlığı", &mut el.border_width, 1.5, 0.0..=6.0, "px", dirty, save_now);
                studio_opt_slider(ui, ui_theme, "Yatay Dolgu (px)", &mut el.padding_x, 8.0, 0.0..=32.0, "px", dirty, save_now);
                studio_opt_slider(ui, ui_theme, "Dikey Dolgu (py)", &mut el.padding_y, 6.0, 0.0..=24.0, "px", dirty, save_now);
                studio_opt_slider(ui, ui_theme, "Yazı Boyutu", &mut el.font_size, 13.0, 9.0..=24.0, "px", dirty, save_now);
                studio_opt_slider(ui, ui_theme, "Opaklık", &mut el.opacity, 0.90, 0.15..=1.0, "", dirty, save_now);
                studio_opt_slider(ui, ui_theme, "Gölge Bulanıklık", &mut el.shadow_blur, 12.0, 0.0..=36.0, "px", dirty, save_now);
            });
        }
    }

    fn render_css_editor_tab(
        &mut self,
        ui: &mut Ui,
        ui_theme: &AexTheme,
        working: &mut AexTheme,
        dirty: &mut bool,
        save_now: &mut bool,
    ) {
        let c = &ui_theme.colors;
        let s = &ui_theme.shape;

        studio_section(ui, ui_theme, "CANLI HTML / CSS / BOOTSTRAP KOD EDİTÖRÜ");
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(egui::Button::new(RichText::new("Örnek Bootstrap CSS").size(11.5)).fill(c.bg_surface0()).stroke(Stroke::new(1.0_f32, c.border())))
                .clicked()
            {
                working.components.custom_css = bootstrap_css_sample(&working.colors.accent);
                crate::theme::external_style::apply_custom_css_rules(working);
                *dirty = true;
                *save_now = true;
            }
            if ui
                .add(egui::Button::new(RichText::new("Cam Efekt Şablonu").size(11.5)).fill(c.bg_surface0()).stroke(Stroke::new(1.0_f32, c.border())))
                .clicked()
            {
                working.components.custom_css = studio_glass_css_sample(&working.colors.accent);
                crate::theme::external_style::apply_custom_css_rules(working);
                *dirty = true;
                *save_now = true;
            }
            if ui
                .add(egui::Button::new(RichText::new("CSS Uygula & Kaydet").size(11.5).color(Color32::WHITE)).fill(c.accent()))
                .clicked()
            {
                crate::theme::external_style::apply_custom_css_rules(working);
                *dirty = true;
                *save_now = true;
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
                *dirty = true;
                *save_now = true;
            }
            if ui
                .add(egui::Button::new(RichText::new("Tüm Stilleri Sıfırla").size(11.5).color(c.danger())).fill(c.bg_surface0()).stroke(Stroke::new(1.0_f32, c.border())))
                .clicked()
            {
                working.components = crate::theme::types::AexComponents::default();
                *dirty = true;
                *save_now = true;
            }
            ui.checkbox(&mut self.auto_apply_css, RichText::new("Yazarken Canlı Önizle").color(c.text_secondary()).size(11.5));
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Hızlı Blok Ekle:").color(c.text_hint()).size(10.5));
            for (lbl, snippet) in [
                ("+ .file-card", "\n.file-card {\n  border-radius: 12px;\n  border: 1px solid #45475a;\n}\n"),
                ("+ .sidebar", "\n.sidebar {\n  opacity: 0.85;\n}\n"),
                ("+ .sidebar-item.active", "\n.sidebar-item.active {\n  border-color: var(--bs-primary);\n  border-width: 2px;\n}\n"),
                ("+ .btn", "\n.btn {\n  border-radius: 999px;\n  padding: 6px 14px;\n}\n"),
                ("+ .context-menu", "\n.context-menu {\n  border-radius: 10px;\n}\n"),
                ("+ .ext-py", "\n.ext-py {\n  color: #4b8bbe;\n  badge: \"PY\";\n}\n"),
            ] {
                if ui
                    .add(
                        egui::Button::new(RichText::new(lbl).color(c.accent()).size(10.5))
                            .fill(c.bg_surface0())
                            .rounding(Rounding::same(s.radius_sm)),
                    )
                    .clicked()
                {
                    working.components.custom_css.push_str(snippet);
                    crate::theme::external_style::apply_custom_css_rules(working);
                    *dirty = true;
                    *save_now = true;
                }
            }
        });

        ui.add_space(8.0);
        let editor_h = (ui.available_height() - 16.0).max(400.0);
        let te = ui.add_sized(
            [ui.available_width(), editor_h],
            egui::TextEdit::multiline(&mut working.components.custom_css)
                .code_editor()
                .hint_text(":root { --bs-primary: #ff6b9d; }\n.file-card { border-radius: 14px; }\n.file-card:hover { border-color: var(--bs-primary); }"),
        );
        if te.changed() {
            if self.auto_apply_css {
                crate::theme::external_style::apply_custom_css_rules(working);
            }
            *dirty = true;
        }
        if te.lost_focus() {
            crate::theme::external_style::apply_custom_css_rules(working);
            *dirty = true;
            *save_now = true;
        }
    }

    fn render_extensions_tab(
        &mut self,
        ui: &mut Ui,
        ui_theme: &AexTheme,
        working: &mut AexTheme,
        dirty: &mut bool,
        save_now: &mut bool,
    ) {
        let c = &ui_theme.colors;
        studio_section(ui, ui_theme, "UZANTI BAZLI ÖZEL ROZET & RENK KURALLARI (.ext-*)");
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
                    *dirty = true;
                    *save_now = true;
                }
            }
            if ui.add(egui::Button::new(RichText::new("Örnek Kurallar Ekle").size(11.5)).fill(c.bg_surface0())).clicked() {
                working.components.upsert_extension_rule("rs", "#dea584", "RUST");
                working.components.upsert_extension_rule("py", "#4b8bbe", "PY");
                working.components.upsert_extension_rule("blend", "#f5792a", "3D");
                working.components.upsert_extension_rule("stl", "#2de2cf", "CAD");
                *dirty = true;
                *save_now = true;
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
                    *dirty = true;
                    if !sw.dragged() { *save_now = true; }
                }
                if sw.drag_stopped() { *save_now = true; }
                if ui.add(egui::TextEdit::singleline(&mut rule.color).desired_width(82.0).font(FontId::monospace(11.0))).changed() {
                    *dirty = true;
                }
                if ui.add(egui::TextEdit::singleline(&mut rule.badge).desired_width(80.0)).changed() {
                    *dirty = true;
                }
                if ui.add(egui::Button::new(RichText::new("×").color(c.danger()))).clicked() {
                    rm_key = Some(rule.extension.clone());
                }
            });
        }
        if let Some(k) = rm_key {
            working.components.remove_extension_rule(&k);
            *dirty = true;
            *save_now = true;
        }
    }

    fn render_bundles_tab(
        &mut self,
        ui: &mut Ui,
        ui_theme: &AexTheme,
        working: &mut AexTheme,
        _dirty: &mut bool,
        _save_now: &mut bool,
        ctx: &Context,
    ) {
        let c = &ui_theme.colors;
        studio_section(ui, ui_theme, "HAZIR TEMA PAKETİ (.aexpack + VARLIKLAR) DIŞA / İÇE AKTAR");
        ui.add_space(6.0);
        let clean_id = match self.target {
            StudioTarget::Main => self.engine.active_id.trim_end_matches(".aex").to_string(),
            StudioTarget::Chooser => crate::theme::chooser_theme_id_for(&self.chooser_base_id()),
        };
        let exp_path = crate::theme::default_bundle_export_path(&clean_id);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(egui::Button::new(RichText::new("Paketi Dışa Aktar (.aexpack)").color(Color32::WHITE).size(12.0)).fill(c.accent()))
                .clicked()
            {
                match crate::theme::export_theme_bundle(&clean_id, working, &exp_path) {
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
                    self.apply_imported_bundle(std::path::Path::new(&p), working, ctx);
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
                    self.apply_imported_bundle(&bp, working, ctx);
                }
            }
        }
    }

    fn apply_imported_bundle(&mut self, bundle_path: &std::path::Path, working: &mut AexTheme, ctx: &Context) {
        match crate::theme::import_theme_bundle(bundle_path) {
            Ok((new_id, _)) => {
                self.engine.refresh_available();
                if self.target == StudioTarget::Main {
                    self.engine.switch_to(&new_id, ctx);
                    *working = self.engine.active.clone();
                } else {
                    self.perf.chooser_theme_id = new_id.clone();
                    crate::state::save_perf_settings_to_disk(&self.perf);
                    self.chooser_working = self.engine.chooser_theme_for_edit(&new_id);
                    self.engine.save_chooser_theme(&new_id, &self.chooser_working);
                    *working = self.chooser_working.clone();
                }
                self.status_msg = Some((format!("Tema paketi yüklendi ve uygulandı: {}", new_id), true));
            }
            Err(err) => self.status_msg = Some((err, false)),
        }
    }

    fn render_live_preview_stage(&mut self, ui: &mut Ui, w: &AexTheme) {
        let wc = &w.colors;
        let ws = &w.shape;

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("CANLI UYGULAMA ÖNİZLEMESİ").color(wc.accent()).size(11.5).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(&mut self.preview_context_menu, RichText::new("Sağ Tık Menüsü").color(wc.text_secondary()).size(10.5));
                for (m, lbl) in [
                    (PreviewMode::FileChooser, "Seçici"),
                    (PreviewMode::MainList, "Liste"),
                    (PreviewMode::MainCards, "Kartlar"),
                ] {
                    let act = self.preview_mode == m;
                    if ui
                        .add(
                            egui::Button::new(RichText::new(lbl).color(if act { Color32::WHITE } else { wc.text_secondary() }).size(10.5))
                                .fill(if act { wc.accent() } else { wc.bg_surface0() })
                                .rounding(Rounding::same(ws.radius_sm)),
                        )
                        .clicked()
                    {
                        self.preview_mode = m;
                    }
                }
            });
        });
        ui.add_space(8.0);

        let win_c = &w.components.window;
        let base_bg = win_c.bg_color().unwrap_or_else(|| wc.bg_base());
        let alpha = (w.effects.window_opacity.clamp(0.25, 1.0) * 255.0) as u8;
        let win_fill = Color32::from_rgba_unmultiplied(base_bg.r(), base_bg.g(), base_bg.b(), alpha);

        egui::Frame {
            fill: win_fill,
            stroke: Stroke::new(win_c.border_width.unwrap_or(1.2), win_c.border_color_val().unwrap_or_else(|| wc.border())),
            rounding: Rounding::same(win_c.radius.unwrap_or(ws.radius_lg)),
            inner_margin: Margin::same(10.0),
            ..Default::default()
        }
        .show(ui, |ui| {
            // Mock OS Titlebar + Tab Bar
            let tb_bar = &w.components.tab_bar;
            egui::Frame {
                fill: tb_bar.bg_color().unwrap_or_else(|| wc.bg_crust()),
                stroke: Stroke::new(tb_bar.border_width.unwrap_or(1.0), tb_bar.border_color_val().unwrap_or_else(|| wc.border())),
                rounding: Rounding::same(tb_bar.radius.unwrap_or(ws.radius_sm)),
                inner_margin: Margin::symmetric(10.0, 6.0),
                ..Default::default()
            }
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let title = if self.preview_mode == PreviewMode::FileChooser {
                        "Arch Explorer — Dosya Seçici"
                    } else {
                        "Arch Explorer"
                    };
                    ui.label(RichText::new(format!("{} {}", icon(w, "folder"), title)).color(wc.text_primary()).size(12.0).strong());
                    ui.add_space(10.0);
                    if self.preview_mode != PreviewMode::FileChooser {
                        egui::Frame {
                            fill: wc.bg_surface1(),
                            rounding: Rounding::same(ws.radius_sm),
                            inner_margin: Margin::symmetric(8.0, 3.0),
                            ..Default::default()
                        }
                        .show(ui, |ui| {
                            ui.label(RichText::new("Projeler").color(wc.accent()).size(10.5).strong());
                        });
                        ui.label(RichText::new("İndirilenler").color(wc.text_hint()).size(10.5));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.5, wc.danger());
                        let (y, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                        ui.painter().circle_filled(y.center(), 4.5, wc.warning());
                        let (g, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                        ui.painter().circle_filled(g.center(), 4.5, wc.success());
                    });
                });
            });

            ui.add_space(6.0);

            // Toolbar + Breadcrumb + Form Control + Button
            let tb_comp = &w.components.toolbar;
            let bc_comp = &w.components.breadcrumb;
            let inp_comp = &w.components.input;
            let btn_comp = &w.components.button;
            egui::Frame {
                fill: tb_comp.bg_color().unwrap_or_else(|| wc.bg_surface0()),
                stroke: Stroke::new(tb_comp.border_width.unwrap_or(1.0), tb_comp.border_color_val().unwrap_or_else(|| wc.border())),
                rounding: Rounding::same(tb_comp.radius.unwrap_or(ws.radius_sm)),
                inner_margin: Margin::symmetric(tb_comp.padding_x.unwrap_or(8.0), tb_comp.padding_y.unwrap_or(5.0)),
                ..Default::default()
            }
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    egui::Frame {
                        fill: bc_comp.bg_color().unwrap_or_else(|| wc.bg_mantle()),
                        rounding: Rounding::same(bc_comp.radius.unwrap_or(ws.radius_sm)),
                        inner_margin: Margin::symmetric(8.0, 3.0),
                        ..Default::default()
                    }
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("/home / lordblue / Projeler")
                                .color(bc_comp.fg_color().unwrap_or_else(|| wc.text_primary()))
                                .size(bc_comp.font_size.unwrap_or(11.0)),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let _ = ui.add(
                            egui::Button::new(RichText::new("Yeni (.btn)").color(btn_comp.fg_color().unwrap_or(Color32::WHITE)).size(btn_comp.font_size.unwrap_or(10.5)))
                                .fill(btn_comp.bg_color().unwrap_or_else(|| wc.accent()))
                                .stroke(Stroke::new(btn_comp.border_width.unwrap_or(1.0), btn_comp.border_color_val().unwrap_or_else(|| wc.accent())))
                                .rounding(Rounding::same(btn_comp.radius.unwrap_or(ws.radius_sm))),
                        );
                        egui::Frame {
                            fill: inp_comp.bg_color().unwrap_or_else(|| wc.bg_base()),
                            stroke: Stroke::new(inp_comp.border_width.unwrap_or(1.0), inp_comp.border_color_val().unwrap_or_else(|| wc.border())),
                            rounding: Rounding::same(inp_comp.radius.unwrap_or(ws.radius_sm)),
                            inner_margin: Margin::symmetric(8.0, 3.0),
                            ..Default::default()
                        }
                        .show(ui, |ui| {
                            ui.label(RichText::new("Ara...").color(wc.text_hint()).size(10.5));
                        });
                    });
                });
            });

            ui.add_space(6.0);

            // Split body: Sidebar + Center Files + Optional Preview Pane
            ui.horizontal(|ui| {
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
                    ui.set_min_height(240.0);
                    ui.label(RichText::new("YER İMLERİ").color(wc.text_hint()).size(9.5).strong());
                    for (active, lbl) in [(true, "Ev Dizini"), (false, "İndirilenler"), (false, "Belgeler"), (false, "USB Disk")] {
                        egui::Frame {
                            fill: if active { sbi_c.bg_active_color().unwrap_or_else(|| wc.bg_surface2()) } else { sbi_c.bg_color().unwrap_or(Color32::TRANSPARENT) },
                            rounding: Rounding::same(sbi_c.radius.unwrap_or(ws.radius_sm)),
                            stroke: if active { Stroke::new(sbi_c.border_width.unwrap_or(1.0), sbi_c.border_color_val().unwrap_or_else(|| wc.accent())) } else { Stroke::NONE },
                            inner_margin: Margin::symmetric(6.0, 4.0),
                            ..Default::default()
                        }
                        .show(ui, |ui| {
                            ui.set_width(106.0);
                            ui.label(
                                RichText::new(lbl)
                                    .color(if active { sbi_c.fg_active_color().unwrap_or_else(|| wc.accent()) } else { sbi_c.fg_color().unwrap_or_else(|| wc.text_secondary()) })
                                    .size(sbi_c.font_size.unwrap_or(11.0)),
                            );
                        });
                    }
                    if !w.assets.sidebar_image.is_empty() {
                        ui.add_space(10.0);
                        ui.label(RichText::new(format!("Sidebar Art: {:.0}%", w.assets.sidebar_image_opacity * 100.0)).color(wc.accent_dim()).size(9.5));
                    }
                });

                ui.add_space(6.0);

                ui.vertical(|ui| {
                    let fc_c = &w.components.file_card;
                    let fr_c = &w.components.file_row;
                    let bdg_c = &w.components.badge;

                    if self.preview_mode == PreviewMode::MainCards {
                        ui.horizontal_wrapped(|ui| {
                            let rs_col = crate::ui::extension_badge_for_entry(w, "rs").and_then(|(_, c)| c).unwrap_or_else(|| Color32::from_rgb(222, 114, 60));
                            let rs_badge = crate::ui::extension_badge_for_entry(w, "rs").map(|(l, _)| l).unwrap_or_else(|| "RS".to_string());
                            let py_col = crate::ui::extension_badge_for_entry(w, "py").and_then(|(_, c)| c).unwrap_or_else(|| Color32::from_rgb(75, 139, 190));
                            let py_badge = crate::ui::extension_badge_for_entry(w, "py").map(|(l, _)| l).unwrap_or_else(|| "PY".to_string());

                            for (state_kind, title, ico, icol, bdg) in [
                                (0u8, "Projeler", icon(w, "folder"), wc.tag_color_by_name("purple"), None),
                                (1u8, "main.rs", icon(w, "code"), rs_col, Some(rs_badge)),
                                (2u8, "app.py", icon(w, "code"), py_col, Some(py_badge)),
                            ] {
                                let fill = match state_kind {
                                    1 => fc_c.bg_hover_color().unwrap_or_else(|| wc.bg_surface1()),
                                    2 => fc_c.bg_active_color().unwrap_or_else(|| wc.bg_surface2()),
                                    _ => fc_c.bg_color().unwrap_or_else(|| wc.bg_surface0()),
                                };
                                let border_col = if state_kind > 0 {
                                    fc_c.border_color_val().unwrap_or_else(|| wc.accent())
                                } else {
                                    fc_c.border_color_val().unwrap_or_else(|| wc.border())
                                };
                                let resp = egui::Frame {
                                    fill,
                                    stroke: Stroke::new(fc_c.border_width.unwrap_or(if state_kind > 0 { 1.5 } else { 1.0 }), border_col),
                                    rounding: Rounding::same(fc_c.radius.unwrap_or(ws.radius_md)),
                                    inner_margin: Margin::symmetric(fc_c.padding_x.unwrap_or(10.0), fc_c.padding_y.unwrap_or(8.0)),
                                    ..Default::default()
                                }
                                .show(ui, |ui| {
                                    ui.set_min_size(Vec2::new(82.0, 74.0));
                                    ui.vertical_centered(|ui| {
                                        ui.label(RichText::new(ico).color(icol).size(22.0));
                                        ui.label(RichText::new(title).color(if state_kind == 1 { fc_c.fg_hover_color().unwrap_or_else(|| wc.text_primary()) } else { fc_c.fg_color().unwrap_or_else(|| wc.text_primary()) }).size(fc_c.font_size.unwrap_or(11.0)));
                                        if let Some(b) = bdg {
                                            egui::Frame {
                                                fill: bdg_c.bg_color().unwrap_or_else(|| Color32::from_rgba_unmultiplied(icol.r(), icol.g(), icol.b(), 36)),
                                                rounding: Rounding::same(bdg_c.radius.unwrap_or(4.0)),
                                                inner_margin: Margin::symmetric(4.0, 1.0),
                                                ..Default::default()
                                            }
                                            .show(ui, |ui| {
                                                ui.label(RichText::new(b).color(bdg_c.fg_color().unwrap_or(icol)).size(9.0).strong());
                                            });
                                        }
                                    });
                                });
                                if resp.response.hovered() {
                                    self.hover_preview_card = state_kind == 1;
                                }
                            }
                        });
                        ui.add_space(6.0);
                    }

                    // List Rows preview (always shown cleanly in List/Chooser or under cards)
                    for (active_r, fname, sz) in [
                        (false, "tasarim_dokumani.pdf", "1.4 MB"),
                        (true, "örnek_kod.rs  (.file-row)", "18.2 KB"),
                        (false, "yedek_arsiv.zip", "24.8 MB"),
                    ] {
                        egui::Frame {
                            fill: if active_r { fr_c.bg_active_color().unwrap_or_else(|| wc.bg_surface2()) } else { fr_c.bg_color().unwrap_or_else(|| wc.bg_surface0()) },
                            stroke: Stroke::new(fr_c.border_width.unwrap_or(1.0), if active_r { wc.accent() } else { fr_c.border_color_val().unwrap_or_else(|| wc.border()) }),
                            rounding: Rounding::same(fr_c.radius.unwrap_or(ws.radius_sm)),
                            inner_margin: Margin::symmetric(fr_c.padding_x.unwrap_or(8.0), fr_c.padding_y.unwrap_or(5.0)),
                            ..Default::default()
                        }
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(fname).color(fr_c.fg_color().unwrap_or_else(|| wc.text_primary())).size(fr_c.font_size.unwrap_or(11.0)));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(sz).color(wc.text_hint()).size(10.0));
                                });
                            });
                        });
                        ui.add_space(3.0);
                    }

                    if self.preview_context_menu {
                        ui.add_space(4.0);
                        let cm_c = &w.components.context_menu;
                        egui::Frame {
                            fill: cm_c.bg_color().unwrap_or_else(|| wc.bg_mantle()),
                            stroke: Stroke::new(cm_c.border_width.unwrap_or(1.0), cm_c.border_color_val().unwrap_or_else(|| wc.border())),
                            rounding: Rounding::same(cm_c.radius.unwrap_or(ws.radius_md)),
                            inner_margin: Margin::same(8.0),
                            ..Default::default()
                        }
                        .show(ui, |ui| {
                            ui.set_width(180.0);
                            for (hl, item) in [(false, "Copy (Ctrl+C)"), (true, "Arşivle / Sıkıştır…"), (false, "Buraya Çıkart")] {
                                ui.label(RichText::new(item).color(if hl { cm_c.fg_hover_color().unwrap_or_else(|| wc.accent()) } else { cm_c.fg_color().unwrap_or_else(|| wc.text_primary()) }).size(11.0));
                            }
                        });
                    }
                });

                ui.add_space(6.0);

                // Preview Panel + Mascot Box preview
                let pv_c = &w.components.preview_panel;
                egui::Frame {
                    fill: pv_c.bg_color().unwrap_or_else(|| wc.bg_mantle()),
                    stroke: Stroke::new(pv_c.border_width.unwrap_or(1.0), pv_c.border_color_val().unwrap_or_else(|| wc.border())),
                    rounding: Rounding::same(pv_c.radius.unwrap_or(ws.radius_sm)),
                    inner_margin: Margin::same(8.0),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(116.0);
                    ui.set_min_height(240.0);
                    ui.label(RichText::new("ÖNİZLEME PANELİ").color(wc.text_hint()).size(9.5).strong());
                    ui.add_space(4.0);
                    ui.label(RichText::new("main.rs").color(pv_c.fg_color().unwrap_or_else(|| wc.text_primary())).size(11.0).strong());
                    ui.label(RichText::new(format!("Blur: {}", if w.effects.glass_panels { "Açık" } else { "Kapalı" })).color(wc.text_hint()).size(9.5));
                    ui.label(RichText::new(format!("Opaklık: {:.0}%", w.effects.window_opacity * 100.0)).color(wc.accent()).size(9.5));
                    if !w.assets.wallpaper.is_empty() {
                        ui.label(RichText::new(format!("WP: {:.0}%", w.assets.wallpaper_opacity * 100.0)).color(wc.info()).size(9.5));
                    }
                    ui.add_space(12.0);
                    if w.assets.mascot_frame {
                        egui::Frame {
                            fill: wc.bg_surface0(),
                            stroke: Stroke::new(1.0_f32, wc.accent_dim()),
                            rounding: Rounding::same(ws.radius_sm),
                            inner_margin: Margin::same(6.0),
                            ..Default::default()
                        }
                        .show(ui, |ui| {
                            ui.label(RichText::new(format!("Mascot ({:.0}%)", w.assets.mascot_opacity * 100.0)).color(wc.text_secondary()).size(9.5));
                        });
                    }
                });
            });

            ui.add_space(6.0);

            if self.preview_mode == PreviewMode::FileChooser {
                ui.horizontal(|ui| {
                    egui::Frame {
                        fill: w.components.input.bg_color().unwrap_or_else(|| wc.bg_base()),
                        stroke: Stroke::new(1.0_f32, wc.border()),
                        rounding: Rounding::same(ws.radius_sm),
                        inner_margin: Margin::symmetric(8.0, 5.0),
                        ..Default::default()
                    }
                    .show(ui, |ui| {
                        ui.set_min_width(240.0);
                        ui.label(RichText::new("Dosya adı: örnek_kod.rs").color(wc.text_primary()).size(11.0));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let _ = ui.add(egui::Button::new(RichText::new("Aç").color(Color32::WHITE).size(11.0)).fill(wc.accent()));
                        let _ = ui.add(egui::Button::new(RichText::new("İptal").color(wc.text_secondary()).size(11.0)).fill(wc.bg_surface0()));
                    });
                });
                ui.add_space(6.0);
            }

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
                    let tgt_txt = if self.target == StudioTarget::Chooser { "Dosya Seçici Teması" } else { "Ana Pencere Teması" };
                    ui.label(RichText::new(format!("{} • .statusbar • 3 öğe", tgt_txt)).color(sb.fg_color().unwrap_or_else(|| wc.text_hint())).size(sb.font_size.unwrap_or(10.5)));
                });
            });
        });
    }
}

impl eframe::App for ThemeStudioApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.render_workspace(ctx);
    }
}
