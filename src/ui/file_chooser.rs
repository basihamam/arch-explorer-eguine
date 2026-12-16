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
                let title_display = format_chooser_titlebar_name(&fc_title);
                ui.label(
                    RichText::new(title_display)
                        .color(c.text_primary())
                        .size(t.typography.size_base)
                        .strong(),
                );
                ui.add_space(6.0);

                let badge = match mode {
                    FileChooserMode::SaveFile | FileChooserMode::SaveFiles => "Farklı Kaydet",
                    FileChooserMode::SelectFolder => "Klasör Seç",
                    FileChooserMode::OpenFile => "Dosya Seçici",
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
                let filter_w = if has_filters { 216.0_f32 } else { 0.0_f32 };
                let input_w = (ui.available_width() - filter_w - 16.0).max(160.0);

                let te = ui.add_sized(
                    Vec2::new(input_w, 26.0),
                    egui::TextEdit::singleline(&mut new_filename)
                        .id(Id::new("fc_filename_edit"))
                        .hint_text(if fc_snapshot.spec.mode == FileChooserMode::SaveFile {
                            "Kaydedilecek dosya adını girin…"
                        } else if fc_snapshot.spec.directory {
                            "Açık klasör veya alt klasör…"
                        } else {
                            "Dosya seçin veya yol yazın…"
                        })
                        .font(FontId::new(t.typography.size_sm, FontFamily::Proportional)),
                );
                // Dosya listesine tıklanınca alt isim kutusunun odağını bırak ki Ctrl+C / Ctrl+V çalışsın
                if te.has_focus() && ui.ctx().input(|i| i.pointer.any_pressed()) {
                    if let Some(p) = ui.ctx().input(|i| i.pointer.interact_pos()) {
                        if !te.rect.expand(4.0).contains(p) {
                            te.surrender_focus();
                        }
                    }
                }
                if te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    confirm_clicked = true;
                }

                if has_filters {
                    ui.add_space(6.0);
                    let cur_name = new_filter_idx
                        .and_then(|i| fc_snapshot.spec.filters.get(i))
                        .map(|f| f.name.as_str())
                        .unwrap_or("Tüm Dosyalar");
                    ui.scope(|ui| {
                        ui.spacing_mut().interact_size.y = 26.0;
                        ui.spacing_mut().button_padding = Vec2::new(8.0, 4.0);
                        egui::ComboBox::from_id_salt("chooser_filter_combo")
                            .width(210.0)
                            .height(210.0)
                            .wrap_mode(egui::TextWrapMode::Truncate)
                            .selected_text(RichText::new(truncate_chars(cur_name, 22)).size(t.typography.size_sm))
                            .show_ui(ui, |ui| {
                                ui.set_min_width(210.0);
                                ui.set_max_width(276.0);
                                ui.spacing_mut().button_padding = Vec2::new(8.0, 5.0);
                                ui.selectable_value(
                                    &mut new_filter_idx,
                                    None,
                                    RichText::new("Tüm Dosyalar (*)").size(t.typography.size_sm),
                                );
                                for (idx, flt) in fc_snapshot.spec.filters.iter().enumerate() {
                                    let (label, full_hint) = format_filter_combo_option(&flt.name, &flt.patterns);
                                    let r = ui.selectable_value(
                                        &mut new_filter_idx,
                                        Some(idx),
                                        RichText::new(label).size(t.typography.size_sm),
                                    );
                                    if !full_hint.is_empty() {
                                        r.on_hover_text(full_hint);
                                    }
                                }
                            });
                    });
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

    let is_save_ready = fc_snapshot.spec.mode == FileChooserMode::SaveFile
        || fc_snapshot.spec.mode == FileChooserMode::SaveFiles;
    if !ctx_wants_kbd
        && state.rename_target.is_none()
        && !state.search.active
        && ui_confirm_key_pressed(ctx)
        && (state.selected_paths().len() > 1
            || (is_save_ready && !fc_snapshot.filename_input.trim().is_empty()))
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
        FileChooserMode::SaveFiles => {
            if !fc.spec.save_files_names.is_empty() {
                let target_dir = if sel_paths.len() == 1 && std::path::Path::new(&sel_paths[0]).is_dir() {
                    sel_paths[0].clone()
                } else {
                    cur_dir.clone()
                };
                let out: Vec<String> = fc
                    .spec
                    .save_files_names
                    .iter()
                    .map(|name| {
                        let clean = std::path::Path::new(name)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| name.clone());
                        std::path::Path::new(&target_dir).join(clean).to_string_lossy().to_string()
                    })
                    .collect();
                finish_with_paths(ctx, fc, out);
                return;
            }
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
        FileChooserMode::SaveFile => {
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

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let head: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", head)
    }
}

/// Başlık çubuğunda her zaman "Arch Explorer" uygulama adını gösterir;
/// çağıran uygulama "Dosya Aç" / "Open File" dışında özgün bir başlık göndermişse sonuna ekler.
pub fn format_chooser_titlebar_name(title: &str) -> String {
    let trimmed = title.trim().trim_end_matches(|ch| ch == '.' || ch == '…').trim();
    let low = trimmed.to_lowercase();
    let is_generic = trimmed.is_empty()
        || matches!(
            low.as_str(),
            "dosya aç"
                | "dosya seç"
                | "dosya seçin"
                | "dosya yükle"
                | "dosyaları aç"
                | "farklı kaydet"
                | "dosya kaydet"
                | "klasör seç"
                | "open file"
                | "open files"
                | "choose file"
                | "select file"
                | "save file"
                | "save files"
                | "select folder"
                | "all files"
        );
    if is_generic {
        "Arch Explorer".to_string()
    } else {
        format!("Arch Explorer — {}", trimmed)
    }
}

/// Dosya Seçici'de seçildiğinde sağ önizleme panelini otomatik açmaya değer önizlenebilir dosya mı?
/// Klasörler, çoklu seçim ve bilinmeyen ham ikili dosyalar için `false` döner (boştayken kapalı kalır).
pub fn is_previewable_chooser_entry(entry: &crate::backend::fs_ops::FileEntry) -> bool {
    if entry.is_dir {
        return false;
    }
    let ext = entry.extension.to_lowercase();
    if crate::backend::cad3d::is_cad_or_3d_extension(&ext) {
        return true;
    }
    if matches!(
        ext.as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "bmp"
            | "gif"
            | "ico"
            | "svg"
            | "tiff"
            | "avif"
            | "pdf"
            | "txt"
            | "md"
            | "markdown"
            | "log"
            | "json"
            | "toml"
            | "yaml"
            | "yml"
            | "rs"
            | "py"
            | "js"
            | "mjs"
            | "cjs"
            | "ts"
            | "svelte"
            | "html"
            | "htm"
            | "css"
            | "scss"
            | "less"
            | "go"
            | "c"
            | "h"
            | "cpp"
            | "cc"
            | "cxx"
            | "hpp"
            | "java"
            | "kt"
            | "dart"
            | "sql"
            | "lua"
            | "sh"
            | "bash"
            | "zsh"
            | "xml"
            | "conf"
            | "cfg"
            | "ini"
            | "env"
            | "csv"
            | "mp4"
            | "mkv"
            | "avi"
            | "mov"
            | "webm"
            | "flv"
            | "wmv"
            | "m4v"
            | "mp3"
            | "flac"
            | "ogg"
            | "wav"
            | "aac"
            | "m4a"
            | "opus"
    ) {
        return true;
    }
    let mime = entry.mime_type.to_lowercase();
    mime.starts_with("image/")
        || mime.starts_with("text/")
        || mime == "application/pdf"
        || mime.starts_with("video/")
        || mime.starts_with("audio/")
}

/// Dosya Seçici penceresine harici bir yerden sürüklenip bırakılan dosya/klasörleri kopyalamak yerine seçer.
pub fn handle_dropped_paths_in_chooser(state: &mut AppState, paths: &[String]) {
    let valid: Vec<String> = paths
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && std::path::Path::new(s).exists())
        .collect();
    if valid.is_empty() {
        return;
    }

    let first_path = std::path::Path::new(&valid[0]);
    let is_dir_mode = state
        .file_chooser
        .as_ref()
        .map(|fc| fc.spec.directory || fc.spec.mode == FileChooserMode::SelectFolder)
        .unwrap_or(false);

    if is_dir_mode {
        let dir_target = if first_path.is_dir() {
            valid[0].clone()
        } else {
            first_path
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| valid[0].clone())
        };
        state.navigate(dir_target.clone());
        if let Some(ref mut fc) = state.file_chooser {
            fc.filename_input = dir_target.clone();
            fc.error = None;
        }
        state.notify.info(format!("Klasör açıldı: {}", dir_target));
        return;
    }

    if first_path.is_dir() {
        state.navigate(valid[0].clone());
        return;
    }

    let target_dir = first_path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| state.nav.current_path.clone());

    let same_dir = target_dir.trim_end_matches('/') == state.nav.current_path.trim_end_matches('/');
    if same_dir {
        state.selection.clear();
        for p in &valid {
            state.selection.selected.insert(p.clone());
        }
        state.selection.last_clicked = valid.first().cloned();
    } else {
        state.navigate(target_dir);
        state.pending_select_paths = Some(valid.clone());
    }
    state.active_preview_path = valid.first().cloned();
    sync_chooser_filename_from_selection(state, &valid);
    if let Some(fname) = first_path.file_name() {
        state.notify.info(format!("Seçildi: {}", fname.to_string_lossy()));
    }
}

/// ComboBox satırlarını hem ne çok uzun ne çok küçük olmayacak dengeli uzunlukta biçimlendirir;
/// tüm uzantı listesi hover tooltip olarak döner.
pub fn format_filter_combo_option(name: &str, patterns: &[String]) -> (String, String) {
    let clean_name = truncate_chars(name.trim(), 18);
    if patterns.is_empty() {
        return (clean_name, String::new());
    }
    let full = format!("{} ({})", name.trim(), patterns.join(", "));
    let summary = if patterns.len() <= 2 {
        patterns.join(", ")
    } else {
        format!("{}, {}, +{}", patterns[0], patterns[1], patterns.len() - 2)
    };
    let short = truncate_chars(&format!("{} ({})", clean_name, summary), 34);
    (short, full)
}
