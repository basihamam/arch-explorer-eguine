// src/ui/theme_studio_window.rs
// Bağımsız yeniden boyutlandırılabilir Arch Explorer Theme Studio uygulaması (`--theme-studio`)
// Tüm CSS / Bootstrap kodlaması, saydamlık/varlık efektleri, 14 UI bileşeni ve Ana / Dosya Seçici tema yönetimi buradan yürütülür.

use egui::*;
use crate::theme::{
    types::{AexTheme, COMPONENT_META, ElementStyle, IconStyle, hex_to_color32},
    ThemeEngine,
};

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

pub fn studio_heartbeat_path() -> std::path::PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join(".theme_studio_live")
}

pub fn touch_studio_heartbeat() {
    let p = studio_heartbeat_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let _ = std::fs::write(&p, format!("{}", ts));
}

pub fn is_studio_heartbeat_active() -> bool {
    let p = studio_heartbeat_path();
    match p.metadata().and_then(|m| m.modified()) {
        Ok(mt) => mt
            .elapsed()
            .map(|d| d < std::time::Duration::from_secs(4))
            .unwrap_or(false),
        Err(_) => false,
    }
}

pub fn clear_studio_heartbeat() {
    let _ = std::fs::remove_file(studio_heartbeat_path());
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

pub struct ThemeStudioApp {
    pub engine: ThemeEngine,
    pub target: StudioTarget,
    pub draft_main_id: String,
    pub draft_main_theme: AexTheme,
    pub chooser_working: AexTheme,
    pub saved_main_checkpoint: (String, AexTheme),
    pub saved_chooser_checkpoint: (String, AexTheme),
    pub perf: crate::state::PerfSettings,
    pub saved_perf: crate::state::PerfSettings,
    pub main_dirty: bool,
    pub chooser_dirty: bool,
    pub main_theme_edited: bool,
    pub chooser_theme_edited: bool,
    pub css_edit_pending: bool,
    pub selected_component: String,
    pub active_tab: StudioPaneTab,
    pub auto_apply_css: bool,
    pub new_ext: String,
    pub new_ext_color: String,
    pub new_ext_badge: String,
    pub import_path: String,
    pub status_msg: Option<(String, bool)>,
    pub discovered_bundles: Vec<std::path::PathBuf>,
    pub is_live_window: bool,
    pub pending_live_sync_at: Option<std::time::Instant>,
    pub pending_perf_sync_at: Option<std::time::Instant>,
    pub last_heartbeat_at: Option<std::time::Instant>,
}

impl ThemeStudioApp {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let _ = crate::font_loader::load_fonts(&cc.egui_ctx);
        let mut s = Self::new_headless();
        s.is_live_window = true;
        touch_studio_heartbeat();
        s.last_heartbeat_at = Some(std::time::Instant::now());
        cc.egui_ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&s.draft_main_theme));
        s
    }

    pub fn new_headless() -> Self {
        let mut engine = ThemeEngine::init();
        let perf = crate::state::load_perf_settings();
        let main_id = engine.active_id.clone();
        let main_theme = engine.active.clone();
        let chooser_saved_id = perf.chooser_theme_id.clone();
        let chooser_base = if chooser_saved_id.trim().is_empty() {
            main_id.clone()
        } else {
            chooser_saved_id.clone()
        };
        let chooser_working = engine.chooser_theme_for_edit(&chooser_base);
        let accent = main_theme.colors.accent.clone();
        Self {
            engine,
            target: StudioTarget::Main,
            draft_main_id: main_id.clone(),
            draft_main_theme: main_theme.clone(),
            chooser_working: chooser_working.clone(),
            saved_main_checkpoint: (main_id, main_theme),
            saved_chooser_checkpoint: (chooser_saved_id, chooser_working),
            saved_perf: perf.clone(),
            perf,
            main_dirty: false,
            chooser_dirty: false,
            main_theme_edited: false,
            chooser_theme_edited: false,
            css_edit_pending: false,
            selected_component: "file_card".to_string(),
            active_tab: StudioPaneTab::ThemesAndEffects,
            auto_apply_css: true,
            new_ext: String::new(),
            new_ext_color: accent,
            new_ext_badge: String::new(),
            import_path: String::new(),
            status_msg: Some((
                "Canlı Önizleme Aktif — Değişiklikler açık pencerede önizlenir; kalıcı olması için Kaydet'e basın".into(),
                true,
            )),
            discovered_bundles: crate::theme::discover_importable_bundles(),
            is_live_window: false,
            pending_live_sync_at: None,
            pending_perf_sync_at: None,
            last_heartbeat_at: None,
        }
    }

    pub fn set_target_mode(&mut self, tgt: StudioTarget, ctx: &Context) {
        self.target = tgt;
        if tgt == StudioTarget::Chooser {
            ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.chooser_working));
        } else {
            ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.draft_main_theme));
        }
        ctx.request_repaint();
    }

    fn chooser_base_id(&self) -> String {
        if self.perf.chooser_theme_id.trim().is_empty() {
            self.draft_main_id.trim().trim_end_matches(".aex").to_string()
        } else {
            self.perf.chooser_theme_id.trim().trim_end_matches(".aex").to_string()
        }
    }

    /// Ana temalar (`default`, `agnes-tachyon`, `kasane-teto` vb.) değiştirilmek istendiğinde
    /// orijinal temayı korumak için otomatik `<id>-1` taslağına dallandırır.
    pub fn fork_active_draft_if_protected(&mut self, working: &mut AexTheme) -> bool {
        let cur_id = match self.target {
            StudioTarget::Main => self.draft_main_id.clone(),
            StudioTarget::Chooser => self.chooser_base_id(),
        };
        if !crate::theme::is_protected_base_theme(&cur_id) {
            return false;
        }
        let forked = crate::theme::next_forked_theme_id(&cur_id, &self.engine.available);
        crate::theme::absolutize_relative_assets(working);
        working.meta.name = forked.clone();
        match self.target {
            StudioTarget::Main => self.draft_main_id = forked.clone(),
            StudioTarget::Chooser => self.perf.chooser_theme_id = forked.clone(),
        }
        self.status_msg = Some((
            format!("Ana tema korundu — yeni kopya üzerinde düzenleniyor: {}", forked),
            true,
        ));
        true
    }

    /// Seçili hedefteki (Ana Uygulama veya Dosya Seçici) değişiklikleri en son kayıt noktasına geri alır.
    pub fn reset_active_target_to_checkpoint(&mut self, ctx: &Context) {
        match self.target {
            StudioTarget::Main => {
                self.draft_main_id = self.saved_main_checkpoint.0.clone();
                self.draft_main_theme = self.saved_main_checkpoint.1.clone();
                self.perf.ui_scale = self.saved_perf.ui_scale;
                self.perf.font_scale = self.saved_perf.font_scale;
                self.perf.icon_scale = self.saved_perf.icon_scale;
                self.perf.context_menu_scale = self.saved_perf.context_menu_scale;
                self.main_dirty = false;
                self.main_theme_edited = false;
                self.css_edit_pending = false;
                if self.is_live_window {
                    crate::theme::clear_studio_preview_main();
                }
                ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.draft_main_theme));
                self.status_msg = Some((
                    format!("Ana tema son kayıt noktasına sıfırlandı: {}", self.draft_main_id),
                    true,
                ));
            }
            StudioTarget::Chooser => {
                self.perf.chooser_theme_id = self.saved_chooser_checkpoint.0.clone();
                self.chooser_working = self.saved_chooser_checkpoint.1.clone();
                self.perf.chooser_ui_scale = self.saved_perf.chooser_ui_scale;
                self.perf.chooser_view_scale = self.saved_perf.chooser_view_scale;
                self.perf.chooser_sidebar_width = self.saved_perf.chooser_sidebar_width;
                self.perf.font_scale = self.saved_perf.font_scale;
                self.chooser_dirty = false;
                self.chooser_theme_edited = false;
                self.css_edit_pending = false;
                if self.is_live_window {
                    crate::theme::clear_studio_preview_chooser();
                }
                ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.chooser_working));
                let disp = if self.perf.chooser_theme_id.trim().is_empty() {
                    "Ana Tema Paylaşımı".to_string()
                } else {
                    self.perf.chooser_theme_id.clone()
                };
                self.status_msg = Some((
                    format!("Dosya Seçici son kayıt noktasına sıfırlandı: {}", disp),
                    true,
                ));
            }
        }
        self.pending_live_sync_at = None;
        self.pending_perf_sync_at = None;
        if self.is_live_window {
            if !self.main_dirty && !self.chooser_dirty {
                crate::state::clear_studio_preview_perf();
            } else {
                crate::state::save_studio_preview_perf(&self.perf);
            }
        }
        ctx.request_repaint();
    }

    fn select_theme_without_fork(&mut self, theme_id: &str) -> AexTheme {
        self.css_edit_pending = false;
        if self.target == StudioTarget::Main {
            let (th, _) = crate::theme::load_theme_with_watches(theme_id)
                .unwrap_or_else(|| (crate::theme::defaults::default_theme(), Vec::new()));
            self.draft_main_id = theme_id.to_string();
            self.draft_main_theme = th.clone();
            self.main_theme_edited = false;
            th
        } else {
            self.perf.chooser_theme_id = theme_id.to_string();
            let th = self.engine.chooser_theme_for_edit(theme_id);
            self.chooser_working = th.clone();
            self.chooser_theme_edited = false;
            th
        }
    }

    pub fn commit_save_active_target(&mut self, working: &mut AexTheme, ctx: &Context) {
        self.css_edit_pending = false;
        crate::theme::external_style::apply_custom_css_rules(working);
        match self.target {
            StudioTarget::Main => {
                if self.main_theme_edited && crate::theme::is_protected_base_theme(&self.draft_main_id) {
                    let _ = self.fork_active_draft_if_protected(working);
                }
                if self.main_theme_edited {
                    crate::theme::absolutize_relative_assets(working);
                    self.draft_main_theme = working.clone();
                    self.engine.active_id = self.draft_main_id.clone();
                    self.engine.active = working.clone();
                    self.engine.save_active_theme();
                } else {
                    // Ana tema içeriğinde değişiklik yapılmadan yalnızca başka tema seçilip Kaydet'e
                    // basıldıysa, orijinal temayı `<id>-1` olarak kopyalamadan doğrudan aktif et.
                    self.engine.switch_to(&self.draft_main_id, ctx);
                    self.draft_main_theme = self.engine.active.clone();
                }
                self.saved_perf.ui_scale = self.perf.ui_scale;
                self.saved_perf.font_scale = self.perf.font_scale;
                self.saved_perf.icon_scale = self.perf.icon_scale;
                self.saved_perf.context_menu_scale = self.perf.context_menu_scale;
                crate::state::save_perf_settings_to_disk(&self.saved_perf);
                self.saved_main_checkpoint = (self.draft_main_id.clone(), self.draft_main_theme.clone());
                self.main_dirty = false;
                self.main_theme_edited = false;
                if self.is_live_window {
                    crate::theme::clear_studio_preview_main();
                }
                self.engine.refresh_available();
                ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.draft_main_theme));
                self.status_msg = Some((
                    format!(
                        "Kalıcı olarak kaydedildi: {} ({})",
                        self.draft_main_theme.meta.name,
                        crate::theme::main_theme_filename(&self.draft_main_id)
                    ),
                    true,
                ));
            }
            StudioTarget::Chooser => {
                let chooser_base = self.chooser_base_id();
                if self.chooser_theme_edited && crate::theme::is_protected_base_theme(&chooser_base) {
                    let _ = self.fork_active_draft_if_protected(working);
                }
                crate::theme::absolutize_relative_assets(working);
                self.chooser_working = working.clone();
                let save_id = self.perf.chooser_theme_id.trim().to_string();
                if save_id.is_empty() {
                    crate::theme::save_chooser_theme_name("");
                    self.engine.invalidate_chooser_theme_cache();
                } else if self.chooser_theme_edited {
                    self.engine.save_chooser_theme(&save_id, &self.chooser_working);
                } else {
                    crate::theme::save_chooser_theme_name(&save_id);
                    self.engine.invalidate_chooser_theme_cache();
                    self.chooser_working = self.engine.resolve_chooser_theme(&save_id);
                }
                self.saved_perf.chooser_theme_id = save_id.clone();
                self.saved_perf.chooser_ui_scale = self.perf.chooser_ui_scale;
                self.saved_perf.chooser_view_scale = self.perf.chooser_view_scale;
                self.saved_perf.chooser_sidebar_width = self.perf.chooser_sidebar_width;
                self.saved_perf.font_scale = self.perf.font_scale;
                crate::state::save_perf_settings_to_disk(&self.saved_perf);
                self.saved_chooser_checkpoint = (save_id.clone(), self.chooser_working.clone());
                self.chooser_dirty = false;
                self.chooser_theme_edited = false;
                if self.is_live_window {
                    crate::theme::clear_studio_preview_chooser();
                }
                self.engine.refresh_available();
                ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.chooser_working));
                let badge = if save_id.is_empty() {
                    "Ana Tema Paylaşımı".to_string()
                } else {
                    crate::theme::chooser_theme_filename(&save_id)
                };
                self.status_msg = Some((
                    format!("Dosya Seçici teması kalıcı kaydedildi: {}", badge),
                    true,
                ));
            }
        }
        self.pending_live_sync_at = None;
        self.pending_perf_sync_at = None;
        if self.is_live_window {
            if !self.main_dirty && !self.chooser_dirty {
                crate::state::clear_studio_preview_perf();
            } else {
                crate::state::save_studio_preview_perf(&self.perf);
            }
        }
        ctx.request_repaint();
    }

    pub fn render_workspace(&mut self, ctx: &Context) {
        ctx.tessellation_options_mut(|o| {
            o.feathering = true;
            o.round_text_to_pixels = true;
        });

        let mut working = match self.target {
            StudioTarget::Main => self.draft_main_theme.clone(),
            StudioTarget::Chooser => self.chooser_working.clone(),
        };
        let ui_theme = working.clone();
        let c = ui_theme.colors.clone();
        let s = ui_theme.shape.clone();
        let mut dirty = false;
        let mut flush_preview_now = false;
        let mut commit_save_now = false;
        let mut reset_now = false;
        let mut perf_dirty = false;
        let mut switched_base_theme_only = false;

        // ── Top Bar: Target Switcher + Theme Picker + Reset + Save ────────────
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
                                StudioTarget::Main => self.draft_main_theme.clone(),
                                StudioTarget::Chooser => self.chooser_working.clone(),
                            };
                        }
                    }

                    ui.add_space(8.0);
                    let cur_dirty = match self.target {
                        StudioTarget::Main => self.main_dirty,
                        StudioTarget::Chooser => self.chooser_dirty,
                    };
                    let file_badge = match self.target {
                        StudioTarget::Main => crate::theme::main_theme_filename(&self.draft_main_id),
                        StudioTarget::Chooser => crate::theme::chooser_theme_filename(&self.chooser_base_id()),
                    };
                    let picker_txt = if cur_dirty {
                        format!("{} ({}) *", working.meta.name, file_badge)
                    } else {
                        format!("{} ({})", working.meta.name, file_badge)
                    };
                    egui::ComboBox::from_id_salt("studio_theme_picker")
                        .width(220.0)
                        .selected_text(picker_txt)
                        .show_ui(ui, |ui| {
                            let avail = self.engine.available.clone();
                            for meta in avail {
                                let is_cur = match self.target {
                                    StudioTarget::Main => self.draft_main_id == meta.id,
                                    StudioTarget::Chooser => self.chooser_base_id() == meta.id,
                                };
                                if ui.selectable_label(is_cur, format!("{} [{}]", meta.name, meta.id)).clicked() && !is_cur {
                                    working = self.select_theme_without_fork(&meta.id);
                                    switched_base_theme_only = true;
                                    dirty = true;
                                    flush_preview_now = true;
                                    if self.target == StudioTarget::Chooser {
                                        perf_dirty = true;
                                    }
                                    self.status_msg = Some((
                                        format!("Tema önizleniyor: {} (Kaydet'e basılmadan diske yazılmaz)", meta.name),
                                        true,
                                    ));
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
                            self.chooser_working = self.draft_main_theme.clone();
                            self.chooser_theme_edited = false;
                            working = self.chooser_working.clone();
                            switched_base_theme_only = true;
                            dirty = true;
                            flush_preview_now = true;
                            perf_dirty = true;
                            self.status_msg = Some(("Ana temayı paylaşma önizleniyor — kaydetmek için Kaydet'e basın".into(), true));
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let save_lbl = if cur_dirty { "Kaydet *" } else { "Kaydet" };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(save_lbl).color(Color32::WHITE).size(12.0).strong())
                                    .fill(c.accent())
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(s.radius_sm)),
                            )
                            .clicked()
                        {
                            commit_save_now = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Sıfırla")
                                        .color(if cur_dirty { c.warning() } else { c.text_secondary() })
                                        .size(11.5)
                                        .strong(),
                                )
                                .fill(c.bg_surface0())
                                .stroke(Stroke::new(1.0_f32, if cur_dirty { c.warning() } else { c.border() }))
                                .rounding(Rounding::same(s.radius_sm)),
                            )
                            .on_hover_text("Yapılan değişiklikleri en son kayıt noktasına geri alır")
                            .clicked()
                        {
                            reset_now = true;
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

        if self.is_live_window {
            let now = std::time::Instant::now();
            if self.last_heartbeat_at.map_or(true, |t| now.duration_since(t) >= std::time::Duration::from_millis(1000)) {
                touch_studio_heartbeat();
                self.last_heartbeat_at = Some(now);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(
                if self.pending_live_sync_at.is_some() || self.pending_perf_sync_at.is_some() { 70 } else { 900 },
            ));
        }

        // ── Tam Ekran Çalışma Alanı (Canlı önizleme açık Arch Explorer penceresinde) ──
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
                                self.render_themes_and_effects_tab(
                                    ui,
                                    &ui_theme,
                                    &mut working,
                                    &mut dirty,
                                    &mut flush_preview_now,
                                    &mut perf_dirty,
                                    &mut switched_base_theme_only,
                                    ctx,
                                );
                            }
                            StudioPaneTab::Visual => {
                                self.render_visual_tab(ui, &ui_theme, &mut working, &mut dirty, &mut flush_preview_now);
                            }
                            StudioPaneTab::CssEditor => {
                                self.render_css_editor_tab(ui, &ui_theme, &mut working, &mut dirty, &mut flush_preview_now);
                            }
                            StudioPaneTab::Extensions => {
                                self.render_extensions_tab(ui, &ui_theme, &mut working, &mut dirty, &mut flush_preview_now);
                            }
                            StudioPaneTab::Bundles => {
                                self.render_bundles_tab(ui, &ui_theme, &mut working, &mut dirty, &mut flush_preview_now, ctx);
                            }
                        }
                    });
            });

        if reset_now {
            self.reset_active_target_to_checkpoint(ctx);
            return;
        }

        if commit_save_now {
            self.commit_save_active_target(&mut working, ctx);
            return;
        }

        if perf_dirty {
            match self.target {
                StudioTarget::Main => self.main_dirty = true,
                StudioTarget::Chooser => self.chooser_dirty = true,
            }
            if self.is_live_window {
                crate::state::save_studio_preview_perf(&self.perf);
            }
            self.pending_perf_sync_at = None;
        } else if let Some(t0) = self.pending_perf_sync_at {
            if t0.elapsed() >= std::time::Duration::from_millis(90) {
                match self.target {
                    StudioTarget::Main => self.main_dirty = true,
                    StudioTarget::Chooser => self.chooser_dirty = true,
                }
                if self.is_live_window {
                    crate::state::save_studio_preview_perf(&self.perf);
                }
                self.pending_perf_sync_at = None;
            }
        }

        if dirty {
            if !switched_base_theme_only {
                let _ = self.fork_active_draft_if_protected(&mut working);
                if self.target == StudioTarget::Main {
                    self.main_theme_edited = true;
                } else {
                    self.chooser_theme_edited = true;
                }
            }
            if self.target == StudioTarget::Main {
                self.draft_main_theme = working.clone();
                self.main_dirty = true;
                ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.draft_main_theme));
            } else {
                self.chooser_working = working.clone();
                self.chooser_dirty = true;
                ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&self.chooser_working));
            }
            if !flush_preview_now {
                self.pending_live_sync_at.get_or_insert_with(std::time::Instant::now);
            }
            ctx.request_repaint();
        }
        if !flush_preview_now {
            if let Some(t0) = self.pending_live_sync_at {
                if t0.elapsed() >= std::time::Duration::from_millis(90) {
                    flush_preview_now = true;
                }
            }
        }
        if flush_preview_now {
            self.pending_live_sync_at = None;
            if self.is_live_window {
                if self.target == StudioTarget::Main {
                    crate::theme::save_studio_preview_main(&self.draft_main_id, &self.draft_main_theme);
                } else {
                    let chooser_base = self.chooser_base_id();
                    crate::theme::save_studio_preview_chooser(&chooser_base, &self.chooser_working);
                    crate::state::save_studio_preview_perf(&self.perf);
                }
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
        switched_base_theme_only: &mut bool,
        _ctx: &Context,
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
                    StudioTarget::Main => self.draft_main_id == meta.id,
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
                    *working = self.select_theme_without_fork(&meta.id);
                    if self.target == StudioTarget::Chooser {
                        *perf_dirty = true;
                    }
                    *switched_base_theme_only = true;
                    *dirty = true;
                    *save_now = true;
                    self.status_msg = Some((
                        format!("Tema önizleniyor: {} (kalıcı yapmak için Kaydet'e basın)", meta.name),
                        true,
                    ));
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
        ui.columns(2, |cols| {
            studio_pct_slider(&mut cols[0], ui_theme, "Window Opacity", &mut working.effects.window_opacity, 0.0..=1.0, dirty, save_now);
            studio_pct_slider(&mut cols[0], ui_theme, "Sidebar Opacity", &mut working.effects.sidebar_opacity, 0.0..=1.0, dirty, save_now);
            studio_pct_slider(&mut cols[0], ui_theme, "File Cards Opacity", &mut working.effects.card_opacity, 0.0..=1.0, dirty, save_now);
            studio_pct_slider(&mut cols[0], ui_theme, "Toolbar & Tabs Opacity", &mut working.effects.toolbar_opacity, 0.0..=1.0, dirty, save_now);
            studio_pct_slider(&mut cols[0], ui_theme, "Dialog & Panel Opacity", &mut working.effects.panel_opacity, 0.0..=1.0, dirty, save_now);

            studio_pct_slider(&mut cols[1], ui_theme, "Wallpaper Opacity", &mut working.assets.wallpaper_opacity, 0.0..=1.0, dirty, save_now);
            studio_pct_slider(&mut cols[1], ui_theme, "Wallpaper Tint", &mut working.assets.wallpaper_tint_opacity, 0.0..=1.0, dirty, save_now);
            studio_pct_slider(&mut cols[1], ui_theme, "Sidebar Art Opacity", &mut working.assets.sidebar_image_opacity, 0.0..=1.0, dirty, save_now);
            studio_pct_slider(&mut cols[1], ui_theme, "Preview Art Opacity", &mut working.assets.preview_image_opacity, 0.0..=1.0, dirty, save_now);
            studio_pct_slider(&mut cols[1], ui_theme, "Mascot GIF Opacity", &mut working.assets.mascot_opacity, 0.0..=1.0, dirty, save_now);
        });

        ui.add_space(12.0);
        studio_section(ui, ui_theme, "DUVAR KAĞIDI & MASKOT VARLIK YOLLARI");
        ui.add_space(6.0);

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
            "DOSYA SEÇİCİ ÖLÇEĞİ"
        } else {
            "ANA PENCERE ÖLÇEĞİ"
        };
        studio_section(ui, ui_theme, scale_hdr);
        ui.add_space(6.0);
        let mut scale_save = false;
        let sliders: [(&str, &mut f32, std::ops::RangeInclusive<f32>, bool); 4] = if self.target == StudioTarget::Chooser {
            [
                ("Seçici UI Ölçeği", &mut self.perf.chooser_ui_scale, 0.75..=1.50, false),
                ("Seçici Dosya Ölçeği", &mut self.perf.chooser_view_scale, 0.22..=2.00, false),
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
                if r.changed() && r.dragged() {
                    self.pending_perf_sync_at.get_or_insert_with(std::time::Instant::now);
                }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    scale_save = true;
                }
            });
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
                ui.columns(2, |cols| {
                    studio_opt_slider(&mut cols[0], ui_theme, "Köşe Yuvarlaklık", &mut el.radius, 10.0, 0.0..=32.0, "px", dirty, save_now);
                    studio_opt_slider(&mut cols[0], ui_theme, "Kenarlık Kalınlığı", &mut el.border_width, 1.5, 0.0..=6.0, "px", dirty, save_now);
                    studio_opt_slider(&mut cols[0], ui_theme, "Yatay Dolgu (px)", &mut el.padding_x, 8.0, 0.0..=32.0, "px", dirty, save_now);
                    studio_opt_slider(&mut cols[0], ui_theme, "Dikey Dolgu (py)", &mut el.padding_y, 6.0, 0.0..=24.0, "px", dirty, save_now);

                    studio_opt_slider(&mut cols[1], ui_theme, "Yazı Boyutu", &mut el.font_size, 13.0, 9.0..=24.0, "px", dirty, save_now);
                    studio_opt_slider(&mut cols[1], ui_theme, "Opaklık", &mut el.opacity, 0.90, 0.15..=1.0, "", dirty, save_now);
                    studio_opt_slider(&mut cols[1], ui_theme, "Gölge Bulanıklık", &mut el.shadow_blur, 12.0, 0.0..=36.0, "px", dirty, save_now);
                });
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
                .add(egui::Button::new(RichText::new("CSS Kurallarını Uygula").size(11.5).color(Color32::WHITE)).fill(c.accent()))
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
            ui.checkbox(&mut self.auto_apply_css, RichText::new("Yazarken Canlı Uygula (Açık Pencerede)").color(c.text_secondary()).size(11.5));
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
        let editor_h = (ui.available_height() - 12.0).max(460.0);
        let te = ui.add_sized(
            [ui.available_width(), editor_h],
            egui::TextEdit::multiline(&mut working.components.custom_css)
                .code_editor()
                .hint_text(":root { --bs-primary: #ff6b9d; }\n.file-card { border-radius: 14px; }\n.file-card:hover { border-color: var(--bs-primary); }"),
        );
        if te.changed() {
            self.css_edit_pending = true;
            if self.auto_apply_css {
                crate::theme::external_style::apply_custom_css_rules(working);
                *dirty = true;
            }
        }
        if te.lost_focus() && self.css_edit_pending {
            self.css_edit_pending = false;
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
            StudioTarget::Main => self.draft_main_id.trim_end_matches(".aex").to_string(),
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

    fn apply_imported_bundle(&mut self, bundle_path: &std::path::Path, working: &mut AexTheme, _ctx: &Context) {
        match crate::theme::import_theme_bundle(bundle_path) {
            Ok((new_id, _)) => {
                self.engine.refresh_available();
                if self.target == StudioTarget::Main {
                    let (th, _) = crate::theme::load_theme_with_watches(&new_id)
                        .unwrap_or_else(|| (crate::theme::defaults::default_theme(), Vec::new()));
                    self.draft_main_id = new_id.clone();
                    self.draft_main_theme = th.clone();
                    *working = th;
                    self.main_dirty = true;
                    self.main_theme_edited = false;
                    if self.is_live_window {
                        crate::theme::save_studio_preview_main(&self.draft_main_id, &self.draft_main_theme);
                    }
                } else {
                    self.perf.chooser_theme_id = new_id.clone();
                    self.chooser_working = self.engine.chooser_theme_for_edit(&new_id);
                    *working = self.chooser_working.clone();
                    self.chooser_dirty = true;
                    self.chooser_theme_edited = false;
                    if self.is_live_window {
                        crate::theme::save_studio_preview_chooser(&new_id, &self.chooser_working);
                        crate::state::save_studio_preview_perf(&self.perf);
                    }
                }
                self.status_msg = Some((
                    format!("Tema paketi önizleniyor: {} (kalıcı yapmak için Kaydet'e basın)", new_id),
                    true,
                ));
            }
            Err(err) => self.status_msg = Some((err, false)),
        }
    }
}

impl eframe::App for ThemeStudioApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.render_workspace(ctx);
    }

    fn on_exit(&mut self) {
        if self.is_live_window {
            clear_studio_heartbeat();
            crate::theme::clear_studio_previews();
        }
    }
}
