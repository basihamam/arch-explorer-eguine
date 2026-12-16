// src/ui/context_menu.rs
use egui::*;
use crate::theme::types::AexTheme;
use crate::state::AppState;
use super::icon;

pub trait CtxResponseExt {
    fn ctx_act(&self) -> bool;
}

impl CtxResponseExt for Response {
    fn ctx_act(&self) -> bool {
        self.clicked() || self.secondary_clicked()
    }
}

pub fn render(
    ctx: &Context,
    t: &AexTheme,
    state: &mut AppState,
    _tx: &std::sync::mpsc::Sender<crate::app::BackendMsg>,
    _rt: &tokio::runtime::Runtime,
) {
    let Some(ref cm) = state.panels.context_menu.clone() else { return };

    let c  = &t.colors;
    let s  = &t.shape;
    let sp = &t.spacing;
    let ih = t.context_menu.item_height;

    let screen  = ctx.screen_rect();
    let cm_scale = (ih / 28.0).clamp(0.75, 1.40);
    let menu_w  = (248.0_f32 * cm_scale).clamp(195.0, 340.0);

    let is_archive_ctx = cm.target.as_ref()
        .map(|e| {
            !e.is_dir && (crate::app::ArchExplorer::is_supported_archive(&e.path)
                || (e.is_symlink && std::fs::canonicalize(&e.path).ok().map(|rp| !rp.is_dir() && crate::app::ArchExplorer::is_supported_archive(&rp.to_string_lossy())).unwrap_or(false)))
        })
        .unwrap_or(false);
    let item_count = if cm.target.is_some() {
        if is_archive_ctx { 25.5 } else { 23.0 }
    } else {
        7.5
    };
    let menu_h  = (ih * item_count + sp.sm * 2.0).min((screen.height() - 16.0).max(160.0));
    let x = cm.x.min((screen.width() - menu_w - 8.0).max(4.0));
    let y = cm.y.min((screen.bottom() - menu_h - 8.0).max(4.0));
    let menu_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(menu_w, menu_h));

    // Open With & Tür Süzgeci hover state — submenu kontrolü
    let ow_hover_id = Id::new("ctx_ow_hover");
    let mut ow_hovered: bool = ctx.data_mut(|d| d.get_temp(ow_hover_id).unwrap_or(false));
    let flt_hover_id = Id::new("ctx_flt_hover");
    let mut flt_hovered: bool = ctx.data_mut(|d| d.get_temp(flt_hover_id).unwrap_or(false));

    let cm_comp = &t.components.context_menu;
    let menu_fill = cm_comp.bg_color().unwrap_or_else(|| {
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

    let area_resp = egui::Area::new(Id::new("ctx_menu_area"))
        .fixed_pos(Pos2::new(x, y))
        .order(Order::Tooltip)
        .show(ctx, |ui| {
            egui::Frame {
                fill: menu_fill,
                rounding: Rounding::same(cm_comp.radius.unwrap_or(s.radius_md)),
                stroke: Stroke::new(
                    cm_comp.border_width.unwrap_or(1.0_f32),
                    cm_comp.border_color_val().unwrap_or_else(|| c.border()),
                ),
                shadow: epaint::Shadow {
                    offset: Vec2::new(0.0, 4.0),
                    blur: cm_comp.shadow_blur.unwrap_or(12.0),
                    spread: 0.0,
                    color: if cm_comp.shadow_color.trim().is_empty() {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 80)
                    } else {
                        crate::theme::types::hex_to_color32(&cm_comp.shadow_color)
                    },
                },
                inner_margin: Margin::symmetric(cm_comp.padding_x.unwrap_or(sp.xs), cm_comp.padding_y.unwrap_or(sp.xs)),
                ..Default::default()
            }
            .show(ui, |ui| {
                ui.set_width(menu_w - sp.xs * 2.0);
                egui::ScrollArea::vertical()
                    .id_salt("ctx_menu_inner_scroll")
                    .max_height((screen.height() - 24.0).max(160.0))
                    .show(ui, |ui| {

                if let Some(ref entry) = cm.target.clone() {
                    // ── File/Folder context menu — sadece core items ─────────

                    // Open
                    if ctx_item(ui, t, icon(t, "folder_open"), "Open", None).ctx_act() {
                        if entry.is_dir { state.navigate(entry.path.clone()); }
                        else {
                            std::process::Command::new("xdg-open")
                                .env("GTK_USE_PORTAL", "1")
                                .arg(&entry.path)
                                .spawn()
                                .ok();
                        }
                        state.panels.close_context_menu();
                    }
                    if entry.is_dir {
                        if ctx_item(ui, t, icon(t, "folder_open"), "Open in New Tab", None).ctx_act() {
                            state.open_in_new_tab(entry.path.clone());
                            state.panels.close_context_menu();
                        }
                    }

                    // Open With — ana menüde doğrudan erişilebilir
                    let ow_resp = ctx_item(ui, t, icon(t, "open_with"), "Open With…", Some("▶"));
                    if ow_resp.hovered() {
                        ow_hovered = true;
                    }
                    if ow_resp.ctx_act() {
                        state.panels.open_open_with(entry.path.clone());
                        state.panels.close_context_menu();
                    }

                    // Hızlı Bakış (Space)
                    if ctx_item(ui, t, icon(t, "preview"), "Hızlı Bakış (QuickLook)", Some("Space")).ctx_act() {
                        state.panels.open_quick_look(entry.path.clone());
                        state.panels.close_context_menu();
                    }

                    // Çalıştırılabilir kod/betik için yerleşik terminalde hazır komut
                    if !entry.is_dir && state.file_chooser.is_none() {
                        if crate::ui::preview_panel::suggest_terminal_command_for_file(&entry.path, entry.is_executable).is_some() {
                            if ctx_item(ui, t, icon(t, "terminal"), "Terminalde Çalıştır (Hazırla)", None).ctx_act() {
                                crate::ui::preview_panel::prepare_terminal_command_for_file(state, &entry.path, entry.is_executable);
                                state.panels.close_context_menu();
                            }
                        }
                    }

                    // Arşiv dosyaları (.rar, .zip, .7z, .tar.*) için doğrudan sağ tık çıkarma seçenekleri
                    let resolved_archive_path = if !entry.is_dir {
                        if crate::app::ArchExplorer::is_supported_archive(&entry.path) {
                            Some(entry.path.clone())
                        } else if entry.is_symlink {
                            std::fs::canonicalize(&entry.path).ok().and_then(|rp| {
                                let rs = rp.to_string_lossy().to_string();
                                if !rp.is_dir() && crate::app::ArchExplorer::is_supported_archive(&rs) {
                                    Some(rs)
                                } else {
                                    None
                                }
                            })
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(arch_path) = resolved_archive_path {
                        let dest_dir = state.active_context_path();
                        let stem = crate::app::ArchExplorer::archive_folder_stem(&arch_path);
                        let cm_scale_lbl = (ih / 28.0).clamp(0.75, 1.35);
                        let lbl_sz = (t.typography.size_sm * cm_scale_lbl).clamp(9.5, 19.0);
                        let lbl_font = FontId::new(lbl_sz, FontFamily::Proportional);
                        let left_x = if t.context_menu.show_icons { sp.md + 20.0 } else { sp.md };
                        let max_lbl_w = (ui.available_width() - left_x - sp.md).max(32.0);
                        let (extract_to_lbl, extract_full_lbl, extract_trunc) =
                            fit_extract_folder_label(ui, &stem, &lbl_font, max_lbl_w);

                        if ctx_item_colored(ui, t, icon(t, "archive"), "Buraya Çıkart (Extract Here)", None, c.accent()).ctx_act() {
                            state.pending_extract = Some(crate::state::ExtractRequest {
                                archive_path: arch_path.clone(),
                                dest_dir: dest_dir.clone(),
                                into_subfolder: false,
                            });
                            state.panels.close_context_menu();
                        }
                        let mut ext_resp = ctx_item_colored(ui, t, icon(t, "folder_open"), &extract_to_lbl, None, c.accent());
                        if extract_trunc {
                            ext_resp = ext_resp.on_hover_text(extract_full_lbl);
                        }
                        if ext_resp.ctx_act() {
                            state.pending_extract = Some(crate::state::ExtractRequest {
                                archive_path: arch_path,
                                dest_dir,
                                into_subfolder: true,
                            });
                            state.panels.close_context_menu();
                        }
                    }

                    // ISO / IMG Kalıbını USB Sürücüye Yazdır
                    if !entry.is_dir {
                        let ext_l = std::path::Path::new(&entry.path)
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|s| s.to_lowercase())
                            .unwrap_or_default();
                        if ext_l == "iso" || ext_l == "img" {
                            if ctx_item(ui, t, icon(t, "usb"), "USB Sürücüye Yaz (ISO/IMG)…", None).ctx_act() {
                                state.storage_view.iso_writer_dialog = Some(crate::state::IsoWriterDialogState {
                                    iso_path: entry.path.clone(),
                                    iso_size_bytes: entry.size,
                                    selected_disk_device: state
                                        .storage_view
                                        .physical_disks
                                        .iter()
                                        .find(|d| d.removable)
                                        .map(|d| d.device.clone())
                                        .unwrap_or_default(),
                                    confirm_buf: String::new(),
                                    password_buf: String::new(),
                                    needs_password: crate::backend::fs_ops::get_root_password().is_none(),
                                    error: None,
                                    busy: false,
                                });
                                state.storage_view.tab = crate::state::StorageTab::Disks;
                                state.storage_view.disks_loaded_once = false;
                                state.open_storage_page(None);
                                state.panels.close_context_menu();
                            }
                        }
                    }

                    // 2 Dosya Seçiliyse veya Karşı Pane ile Karşılaştırma (Diff)
                    let diff_pair = state.diff_pair_candidates().filter(|(l, r)| !std::path::Path::new(l).is_dir() && !std::path::Path::new(r).is_dir());
                    if let Some((left_p, right_p)) = diff_pair {
                        if ctx_item(ui, t, icon(t, "compare"), "Karşılaştır (Diff)", None).ctx_act() {
                            state.panels.open_diff(left_p, right_p);
                            state.panels.close_context_menu();
                        }
                    }

                    ctx_sep(ui, t);

                    let mut selected = state.selected_paths();
                    if selected.is_empty() || !selected.contains(&entry.path) {
                        selected = vec![entry.path.clone()];
                    }
                    let has_selection = !selected.is_empty();
                    let has_clipboard = crate::backend::clipboard::clipboard_has_items_cached();

                    // Cut
                    if has_selection {
                        if ctx_item(ui, t, icon(t, "cut"), "Cut", Some("Ctrl+X")).ctx_act() {
                            let count = selected.len();
                            crate::backend::clipboard::clipboard_cut(selected.clone()).ok();
                            state.set_action_paths("Kesildi", &selected);
                            state.notify.info(format!("{} öğe panoya kesildi", count));
                            state.panels.close_context_menu();
                        }
                    } else {
                        ctx_item_disabled(ui, t, icon(t, "cut"), "Cut", Some("Ctrl+X"));
                    }

                    // Copy
                    if has_selection {
                        if ctx_item(ui, t, icon(t, "copy"), "Copy", Some("Ctrl+C")).ctx_act() {
                            let count = selected.len();
                            crate::backend::clipboard::clipboard_copy(selected.clone()).ok();
                            state.set_action_paths("Kopyalandı", &selected);
                            state.notify.info(format!("{} öğe panoya kopyalandı", count));
                            state.panels.close_context_menu();
                        }
                    } else {
                        ctx_item_disabled(ui, t, icon(t, "copy"), "Copy", Some("Ctrl+C"));
                    }

                    // Duplicate
                    if has_selection {
                        if ctx_item(ui, t, icon(t, "copy"), "Duplicate", Some("Ctrl+D")).ctx_act() {
                            state.duplicate_selected();
                            state.panels.close_context_menu();
                        }
                    } else {
                        ctx_item_disabled(ui, t, icon(t, "copy"), "Duplicate", Some("Ctrl+D"));
                    }

                    // Paste
                    if has_clipboard {
                        if ctx_item(ui, t, icon(t, "paste"), "Paste", Some("Ctrl+V")).ctx_act() {
                            let p = if entry.is_dir { entry.path.clone() } else { state.active_context_path() };
                            if let Some(cb) = crate::backend::clipboard::clipboard_get_fresh() {
                                let is_copy = cb.op == crate::backend::clipboard::ClipboardOp::Copy;
                                if !is_copy {
                                    let _ = crate::backend::clipboard::clipboard_clear();
                                }
                                state.set_action_paths("Yapıştırıldı", &cb.paths);
                                state.start_transfer(cb.paths, p, is_copy);
                            }
                            state.panels.close_context_menu();
                        }
                    } else {
                        ctx_item_disabled(ui, t, icon(t, "paste"), "Paste", Some("Ctrl+V"));
                    }

                    // Copy Path
                    if ctx_item(ui, t, icon(t, "copy"), "Copy Path", None).ctx_act() {
                        crate::backend::clipboard::copy_to_system_clipboard_async(entry.path.clone());
                        state.notify.info("Dosya yolu panoya kopyalandı".into());
                        state.panels.close_context_menu();
                    }

                    ctx_sep(ui, t);

                    // Rename / Bulk Rename + Doğrudan Arşivle (Sıkıştır)
                    let rename_label = if state.selection.count() >= 2 { "Bulk Rename…" } else { "Rename" };
                    if has_selection {
                        if ctx_item(ui, t, icon(t, "rename"), rename_label, Some("F2")).ctx_act() {
                            if state.selection.count() >= 2 { state.panels.open_bulk_rename(); }
                            else { state.start_rename(&entry.path.clone()); }
                            state.panels.close_context_menu();
                        }
                    } else {
                        ctx_item_disabled(ui, t, icon(t, "rename"), rename_label, Some("F2"));
                    }

                    if has_selection && !(state.nav.current_path.starts_with("trash:") || state.nav.current_path.contains("/.local/share/Trash")) {
                        if ctx_item(ui, t, icon(t, "archive"), "Arşivle / Sıkıştır…", None).ctx_act() {
                            state.panels.open_compress();
                            state.panels.close_context_menu();
                        }
                    }

                    ctx_sep(ui, t);

                    // New Folder / New File
                    if ctx_item(ui, t, icon(t, "new_folder"), "New Folder", Some("Ctrl+Shift+N")).ctx_act() {
                        let insert_idx = resolve_new_folder_insert_index(state, Some(ctx));
                        let path = unique_new_folder_path(&state.nav.current_path);
                        try_create_dir_or_elevate_at(state, path, insert_idx);
                        state.panels.close_context_menu();
                    }
                    if ctx_item(ui, t, icon(t, "new_file"), "New File", Some("Ctrl+N")).ctx_act() {
                        let path = unique_new_file_path(&state.nav.current_path);
                        try_create_file_or_elevate(state, path);
                        state.panels.close_context_menu();
                    }

                    ctx_sep(ui, t);

                    let is_current_in_trash = state.nav.current_path.starts_with("trash:")
                        || state.nav.current_path.contains("/.local/share/Trash");

                    // Delete / Restore (trash / permanent)
                    if has_selection {
                        if is_current_in_trash {
                            if ctx_item_colored(ui, t, icon(t, "refresh"), "Restore from Trash", None, c.accent()).ctx_act() {
                                let paths = selected.clone();
                                match crate::backend::fs_ops::restore_from_trash_batch(&paths) {
                                    Ok(restored) => {
                                        state.refresh();
                                        if !restored.is_empty() {
                                            let count = restored.len();
                                            state.notify.success(format!("{} öğe çöp kutusundan geri yüklendi", count));
                                            state.select_paths_and_queue(restored);
                                        }
                                    }
                                    Err(e) => {
                                        state.refresh();
                                        state.notify.error(format!("Geri yükleme hatası: {}", e));
                                    }
                                }
                                state.panels.close_context_menu();
                            }
                            if ctx_item_colored(ui, t, icon(t, "error"), "Delete Permanently", Some("Del"), c.danger()).ctx_act() {
                                let paths = selected.clone();
                                try_delete_or_elevate(state, paths, true);
                                state.panels.close_context_menu();
                            }
                        } else {
                            if ctx_item_colored(ui, t, icon(t, "delete"), "Move to Trash", Some("Del"), c.warning()).ctx_act() {
                                let paths = selected.clone();
                                try_delete_or_elevate(state, paths, false);
                                state.panels.close_context_menu();
                            }
                            if ctx_item_colored(ui, t, icon(t, "error"), "Delete Permanently", Some("Shift+Del"), c.danger()).ctx_act() {
                                let paths = selected.clone();
                                try_delete_or_elevate(state, paths, true);
                                state.panels.close_context_menu();
                            }
                        }
                    } else {
                        if is_current_in_trash {
                            ctx_item_disabled(ui, t, icon(t, "refresh"), "Restore from Trash", None);
                            ctx_item_disabled(ui, t, icon(t, "error"), "Delete Permanently", Some("Del"));
                        } else {
                            ctx_item_disabled(ui, t, icon(t, "delete"), "Move to Trash", Some("Del"));
                            ctx_item_disabled(ui, t, icon(t, "error"), "Delete Permanently", Some("Shift+Del"));
                        }
                    }

                    ctx_sep(ui, t);

                    // ── Renk Etiketi & Yıldız (renkler aktif SCSS/Lua temasından) ──
                    let cur_tag = crate::backend::file_tags::get_tag(&entry.path).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.add_space(sp.xs);
                        let star_col = if cur_tag.starred { c.warning() } else { c.text_hint() };
                        let (star_r, star_resp) = ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::click());
                        if star_resp.hovered() {
                            ui.painter().circle_filled(star_r.center(), 9.0, Color32::from_rgba_unmultiplied(star_col.r(), star_col.g(), star_col.b(), 35));
                        }
                        ui.painter().text(star_r.center(), Align2::CENTER_CENTER, if cur_tag.starred { "★" } else { "☆" }, FontId::proportional(13.0), star_col);
                        if star_resp.on_hover_text("Yıldızla / Yıldızı Kaldır").clicked() {
                            for p in &selected {
                                crate::backend::file_tags::toggle_star(p);
                            }
                            state.panels.close_context_menu();
                        }

                        for &tag_name in &crate::backend::file_tags::TAG_NAMES {
                            let dot_col = c.tag_color_by_name(tag_name);
                            let is_cur = cur_tag.color_tag.as_deref() == Some(tag_name);
                            let (dr, dresp) = ui.allocate_exact_size(Vec2::new(16.0, 20.0), Sense::click());
                            let r = if is_cur || dresp.hovered() { 5.8 } else { 4.8 };
                            ui.painter().circle_filled(dr.center(), r, dot_col);
                            if is_cur {
                                ui.painter().circle_stroke(dr.center(), 7.5, Stroke::new(1.2_f32, Color32::WHITE));
                            }
                            let tag_hover = if entry.is_dir {
                                format!("Klasör İkonu & Etiket Rengi: {}", crate::backend::file_tags::tag_label_tr(tag_name))
                            } else {
                                crate::backend::file_tags::tag_label_tr(tag_name).to_string()
                            };
                            if dresp.on_hover_text(tag_hover).clicked() {
                                let new_tag = if is_cur { None } else { Some(tag_name) };
                                for p in &selected {
                                    crate::backend::file_tags::set_color_tag(p, new_tag);
                                }
                                state.panels.close_context_menu();
                            }
                        }

                        if cur_tag.color_tag.is_some() {
                            let (cr, cresp) = ui.allocate_exact_size(Vec2::new(16.0, 20.0), Sense::click());
                            ui.painter().text(cr.center(), Align2::CENTER_CENTER, "×", FontId::proportional(12.0), c.text_hint());
                            if cresp.on_hover_text("Etiketi Temizle").clicked() {
                                for p in &selected {
                                    crate::backend::file_tags::set_color_tag(p, None);
                                }
                                state.panels.close_context_menu();
                            }
                        }
                    });

                    ctx_sep(ui, t);

                    // ── Other ▶ — hover veya tık ile SOL tarafta açılır ──────
                    let other_resp = ctx_item_arrow(ui, t, icon(t, "plugin"), "Other");
                    let other_id   = egui::Id::new("ctx_other_open");
                    let mut is_other_open: bool = ui.ctx().data_mut(|d| d.get_temp(other_id).unwrap_or(false));

                    if other_resp.hovered() || other_resp.clicked() {
                        is_other_open = true;
                        ui.ctx().data_mut(|d| d.insert_temp(other_id, true));
                    }

                    if is_other_open {
                        // Context menu'nun sol veya sağ tarafında aç (ekran taşmasını engelle)
                        let cm_rect = ui.min_rect();
                        let sub_w   = 244.0_f32;
                        let is_other_left = cm_rect.min.x >= sub_w + 8.0;
                        let sub_x   = if is_other_left { cm_rect.min.x - sub_w - 4.0 } else { cm_rect.max.x + 4.0 };
                        let sub_y   = other_resp.rect.min.y;

                        egui::Area::new(egui::Id::new("ctx_other_panel"))
                            .fixed_pos(egui::pos2(sub_x, sub_y))
                            .order(egui::Order::Foreground)
                            .show(ui.ctx(), |ui| {
                                egui::Frame {
                                    fill: menu_fill,
                                    rounding: egui::Rounding::same(s.radius_md),
                                    stroke: egui::Stroke::new(1.0_f32, c.border()),
                                    inner_margin: egui::Margin::same(sp.sm),
                                    shadow: epaint::Shadow {
                                        offset: egui::Vec2::new(0.0, 4.0),
                                        blur: 12.0, spread: 0.0,
                                        color: egui::Color32::from_rgba_unmultiplied(0,0,0,80),
                                    },
                                    ..Default::default()
                                }.show(ui, |ui| {
                                    ui.set_width(sub_w - sp.sm * 2.0);

                                    // Open With
                                    if ctx_item(ui, t, icon(t, "open_with"), "Open With…", None).ctx_act() {
                                        state.panels.open_open_with(entry.path.clone());
                                        state.panels.close_context_menu();
                                        ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                    }

                                    // Open Terminal Here
                                    let dir_path = if entry.is_dir { entry.path.clone() } else { state.active_context_path() };
                                    if ctx_item(ui, t, icon(t, "terminal"), "Open Terminal Here", None).ctx_act() {
                                        state.open_terminal(Some(dir_path));
                                        state.panels.close_context_menu();
                                        ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                    }

                                    ctx_sep(ui, t);

                                    // Create Symlink
                                    if ctx_item(ui, t, icon(t, "symlink"), "Create Symlink", None).ctx_act() {
                                        let src  = entry.path.clone();
                                        let dest = format!("{}/{}.lnk", state.active_context_path(), entry.name);
                                        std::os::unix::fs::symlink(&src, &dest).ok();
                                        state.refresh();
                                        state.panels.close_context_menu();
                                        ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                    }

                                    // Add to Bookmarks
                                    if ctx_item(ui, t, icon(t, "star"), "Add to Bookmarks", None).ctx_act() {
                                        crate::backend::fs_ops::add_bookmark(entry.name.clone(), entry.path.clone()).ok();
                                        state.sidebar.bookmarks = crate::backend::fs_ops::get_bookmarks();
                                        state.panels.close_context_menu();
                                        ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                    }

                                    ctx_sep(ui, t);

                                    // Archive ops
                                    let is_archive = !entry.is_dir && crate::app::ArchExplorer::is_supported_archive(&entry.path);
                                    if is_archive {
                                        let dest_dir = state.active_context_path();
                                        let stem = crate::app::ArchExplorer::archive_folder_stem(&entry.path);
                                        let cm_scale_lbl = (t.context_menu.item_height / 28.0).clamp(0.75, 1.35);
                                        let lbl_sz = (t.typography.size_sm * cm_scale_lbl).clamp(9.5, 19.0);
                                        let lbl_font = FontId::new(lbl_sz, FontFamily::Proportional);
                                        let left_x = if t.context_menu.show_icons { sp.md + 20.0 } else { sp.md };
                                        let max_lbl_w = (ui.available_width() - left_x - sp.md).max(32.0);
                                        let (extract_to_lbl, extract_full_lbl, extract_trunc) =
                                            fit_extract_folder_label(ui, &stem, &lbl_font, max_lbl_w);

                                        if ctx_item(ui, t, icon(t, "archive"), "Buraya Çıkart", None).ctx_act() {
                                            state.pending_extract = Some(crate::state::ExtractRequest {
                                                archive_path: entry.path.clone(),
                                                dest_dir: dest_dir.clone(),
                                                into_subfolder: false,
                                            });
                                            state.panels.close_context_menu();
                                            ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                        }
                                        let mut ext_resp = ctx_item(ui, t, icon(t, "folder_open"), &extract_to_lbl, None);
                                        if extract_trunc {
                                            ext_resp = ext_resp.on_hover_text(extract_full_lbl);
                                        }
                                        if ext_resp.ctx_act() {
                                            state.pending_extract = Some(crate::state::ExtractRequest {
                                                archive_path: entry.path.clone(),
                                                dest_dir,
                                                into_subfolder: true,
                                            });
                                            state.panels.close_context_menu();
                                            ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                        }
                                    }
                                    if ctx_item(ui, t, icon(t, "copy"), "Compress…", None).ctx_act() {
                                        state.panels.open_compress();
                                        state.panels.close_context_menu();
                                        ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                    }

                                    // Checksum (dosya için)
                                    if !entry.is_dir {
                                        if ctx_item(ui, t, icon(t, "info"), "Checksum", None).ctx_act() {
                                            state.pending_checksum_request = Some(entry.path.clone());
                                            state.panels.close_context_menu();
                                            ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                        }
                                    }

                                    ctx_sep(ui, t);

                                    // Properties
                                    if ctx_item(ui, t, icon(t, "info"), "Properties", None).ctx_act() {
                                        state.panels.open_properties(entry.path.clone());
                                        state.panels.close_context_menu();
                                        ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                    }

                                    // User commands (2sn TTL önbellekten oku — her karede disk TOML parse etme)
                                    let cmds_cache_id = egui::Id::new("ctx_user_cmds_cache");
                                    let cmds: Vec<crate::backend::commands::UserCommand> = ui.ctx().data_mut(|d| {
                                        let cached: Option<(std::time::Instant, Vec<crate::backend::commands::UserCommand>)> = d.get_temp(cmds_cache_id);
                                        if let Some((ts, loaded)) = cached {
                                            if ts.elapsed().as_secs() < 2 {
                                                return loaded;
                                            }
                                        }
                                        let loaded = crate::backend::commands::load_user_commands();
                                        d.insert_temp(cmds_cache_id, (std::time::Instant::now(), loaded.clone()));
                                        loaded
                                    });
                                    let ctx_cmds: Vec<_> = cmds.iter().filter(|c| c.show_in_context_menu).collect();
                                    if !ctx_cmds.is_empty() {
                                        ctx_sep(ui, t);
                                        for cmd in ctx_cmds {
                                            if ctx_item(ui, t, icon(t, &cmd.icon), &cmd.name, None).ctx_act() {
                                                let id  = cmd.id.clone();
                                                let sel = Some(entry.path.clone());
                                                let dir = state.nav.current_path.clone();
                                                std::thread::spawn(move || {
                                                    crate::backend::commands::run_user_command(id, sel, dir).ok();
                                                });
                                                state.panels.close_context_menu();
                                                ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                            }
                                        }
                                    }

                                    // Harici Eklentiler (Plugins — 2 sn cache)
                                    let plugs_cache_id = egui::Id::new("ctx_other_plugins_cache");
                                    let plugins: Vec<crate::backend::plugins::LoadedPlugin> = ui.ctx().data_mut(|d| {
                                        if let Some((ts, loaded)) = d.get_temp::<(std::time::Instant, Vec<crate::backend::plugins::LoadedPlugin>)>(plugs_cache_id) {
                                            if ts.elapsed().as_secs() < 2 {
                                                return loaded;
                                            }
                                        }
                                        let loaded = crate::backend::plugins::discover_plugins();
                                        d.insert_temp(plugs_cache_id, (std::time::Instant::now(), loaded.clone()));
                                        loaded
                                    });
                                    let ctx_plugins: Vec<_> = plugins
                                        .into_iter()
                                        .filter(|p| crate::backend::plugins::plugin_matches_target(p, entry.is_dir, &entry.extension))
                                        .collect();
                                    if !ctx_plugins.is_empty() {
                                        ctx_sep(ui, t);
                                        for plug in ctx_plugins {
                                            if ctx_item(ui, t, icon(t, &plug.manifest.icon), &plug.manifest.name, None).ctx_act() {
                                                let mut sel = state.selected_paths();
                                                if sel.is_empty() {
                                                    sel.push(entry.path.clone());
                                                }
                                                let dir = state.active_context_path();
                                                let p_name = plug.manifest.name.clone();
                                                std::thread::spawn(move || {
                                                    let _ = crate::backend::plugins::run_plugin(&plug, &sel, &dir);
                                                });
                                                state.notify.info(format!("Eklenti başlatıldı: {}", p_name));
                                                state.panels.close_context_menu();
                                                ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                            }
                                        }
                                    }
                                });

                                // Diğer panelin veya ana menünün üzerinde olup olmadığını kontrol et
                                let sub_min = ui.min_rect();
                                let pointer_in_sub = ui.ctx().input(|i| {
                                    i.pointer.hover_pos().map(|p| sub_min.expand(6.0).contains(p)).unwrap_or(false)
                                });
                                let pointer_in_main = ui.ctx().input(|i| {
                                    i.pointer.hover_pos().map(|p| cm_rect.expand(4.0).contains(p)).unwrap_or(false)
                                });

                                if !pointer_in_sub && !pointer_in_main {
                                    ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                                }
                            });
                    }

                    // Escape ile Other kapat
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        ui.ctx().data_mut(|d| d.insert_temp(other_id, false));
                    }

                } else {
                    // ── Background context menu ───────────────────────────
                    let is_current_in_trash = state.nav.current_path.starts_with("trash:")
                        || state.nav.current_path.contains("/.local/share/Trash");

                    if is_current_in_trash {
                        if ctx_item_colored(ui, t, icon(t, "refresh"), "Restore All Items", None, c.accent()).ctx_act() {
                            let entries = state.dir.entries.clone();
                            let paths: Vec<String> = entries.iter().map(|e| e.path.clone()).collect();
                            match crate::backend::fs_ops::restore_from_trash_batch(&paths) {
                                Ok(restored) => {
                                    state.refresh();
                                    if !restored.is_empty() {
                                        state.notify.success(format!("{} öğe çöp kutusundan geri yüklendi", restored.len()));
                                    }
                                }
                                Err(e) => {
                                    state.refresh();
                                    state.notify.error(format!("Geri yükleme hatası: {}", e));
                                }
                            }
                            state.panels.close_context_menu();
                        }
                        if ctx_item_colored(ui, t, icon(t, "delete"), "Empty Trash", None, c.danger()).ctx_act() {
                            match crate::backend::fs_ops::empty_trash() {
                                Ok(_) => {
                                    state.refresh();
                                    state.notify.success("Çöp kutusu boşaltıldı".into());
                                }
                                Err(e) => {
                                    state.notify.error(format!("Çöp kutusu boşaltılamadı: {}", e));
                                }
                            }
                            state.panels.close_context_menu();
                        }
                        ctx_sep(ui, t);
                    }

                    let has_clipboard = crate::backend::clipboard::clipboard_has_items_cached();

                    if !is_current_in_trash {
                        if has_clipboard {
                            if ctx_item(ui, t, icon(t, "paste"), "Paste", Some("Ctrl+V")).ctx_act() {
                                let p = state.active_context_path();
                                if let Some(cb) = crate::backend::clipboard::clipboard_get_fresh() {
                                    let is_copy = cb.op == crate::backend::clipboard::ClipboardOp::Copy;
                                    if !is_copy {
                                        let _ = crate::backend::clipboard::clipboard_clear();
                                    }
                                    state.start_transfer(cb.paths, p, is_copy);
                                }
                                state.panels.close_context_menu();
                            }
                        } else {
                            ctx_item_disabled(ui, t, icon(t, "paste"), "Paste", Some("Ctrl+V"));
                        }

                        if ctx_item(ui, t, icon(t, "new_folder"), "New Folder", Some("Ctrl+Shift+N")).ctx_act() {
                            let insert_idx = resolve_new_folder_insert_index(state, Some(ctx));
                            let path = unique_new_folder_path(&state.active_context_path());
                            try_create_dir_or_elevate_at(state, path, insert_idx);
                            state.panels.close_context_menu();
                        }

                        if ctx_item(ui, t, icon(t, "new_file"), "New File", Some("Ctrl+N")).ctx_act() {
                            let path = unique_new_file_path(&state.active_context_path());
                            try_create_file_or_elevate(state, path);
                            state.panels.close_context_menu();
                        }

                        ctx_sep(ui, t);
                    }

                    // Klasör İçi Hızlı Tür Süzgeci alt menüsü
                    let cur_path = state.active_context_path();
                    if !crate::state::is_virtual_location(&cur_path) {
                        let flt_resp = ctx_item(ui, t, "\u{f0b0}", "Tür Süzgeci…", Some("▶"));
                        ui.ctx().data_mut(|d| d.insert_temp(Id::new("ctx_flt_item_rect"), flt_resp.rect));
                        if flt_resp.hovered() {
                            flt_hovered = true;
                        }
                        if flt_resp.ctx_act() {
                            state.search.quick_filter_bar = !state.search.quick_filter_bar;
                            state.panels.close_context_menu();
                            flt_hovered = false;
                        }
                        ctx_sep(ui, t);
                    }

                    // Open Terminal in current dir
                    if ctx_item(ui, t, icon(t, "terminal"), "Open Terminal Here", None).ctx_act() {
                        state.open_terminal(Some(cur_path));
                        state.panels.close_context_menu();
                    }

                    if ctx_item(ui, t, icon(t, "refresh"), "Refresh", Some("F5")).ctx_act() {
                        state.manual_refresh();
                        state.panels.close_context_menu();
                    }
                }
                });
            });
        });

    // ── Open With submenu ─────────────────────────────────────────────────────
    if ow_hovered {
        if let Some(ref entry) = cm.target.clone() {
            let path = entry.path.clone();
            let cache_id = egui::Id::new("ctx_quick_apps_cache");
            let cached: Option<(String, Option<crate::backend::open_with::AppEntry>, Vec<crate::backend::open_with::AppEntry>)> =
                ctx.data_mut(|d| d.get_temp(cache_id));
            let (default_app, recommended) = match cached {
                Some((ref p, ref d, ref r)) if p == &path => (d.clone(), r.clone()),
                _ => {
                    let (d, r) = crate::backend::open_with::get_quick_apps(&path);
                    ctx.data_mut(|d_store| d_store.insert_temp(cache_id, (path.clone(), d.clone(), r.clone())));
                    (d, r)
                }
            };

            let sub_w = 230.0_f32;
            let sub_x = if x + menu_w + sub_w + 8.0 > screen.right() {
                (x - sub_w - 4.0).max(8.0)
            } else {
                x + menu_w + 4.0
            };
            let sub_item_h = (t.context_menu.item_height + 4.0).max(28.0);
            let sub_count  = 1 + default_app.is_some() as usize + recommended.len();
            let sub_h = sub_item_h * sub_count as f32 + sp.xs * 2.0 + 20.0;
            let sub_y = y.min((screen.bottom() - sub_h - 8.0).max(8.0));
            let sub_rect = Rect::from_min_size(
                Pos2::new(sub_x, sub_y), Vec2::new(sub_w, sub_h)
            );

            let sub_resp = egui::Area::new(Id::new("ctx_ow_submenu"))
                .fixed_pos(Pos2::new(sub_x, sub_y))
                .order(Order::Tooltip)
                .show(ctx, |ui| {
                    egui::Frame {
                        fill: menu_fill,
                        rounding: Rounding::same(s.radius_md),
                        stroke: Stroke::new(1.0_f32, c.border()),
                        shadow: epaint::Shadow {
                            offset: Vec2::new(2.0, 4.0), blur: 8.0, spread: 0.0,
                            color: Color32::from_rgba_unmultiplied(0,0,0,70),
                        },
                        inner_margin: Margin::same(sp.xs),
                        ..Default::default()
                    }
                    .show(ui, |ui| {
                        ui.set_width(sub_w - sp.xs * 2.0);

                        // Default
                        if let Some(ref app) = default_app {
                            let r = ctx_item_app(ui, t, app, true);
                            if r.clicked() {
                                let p = path.clone(); let id = app.id.clone();
                                std::thread::spawn(move || {
                                    crate::backend::open_with::open_with_app(p, id).ok();
                                });
                                state.panels.close_context_menu();
                                ow_hovered = false;
                            }
                        }

                        // Recommended
                        for app in &recommended {
                            let r = ctx_item_app(ui, t, app, false);
                            if r.clicked() {
                                let p = path.clone(); let id = app.id.clone();
                                std::thread::spawn(move || {
                                    crate::backend::open_with::open_with_app(p, id).ok();
                                });
                                state.panels.close_context_menu();
                                ow_hovered = false;
                            }
                        }

                        ctx_sep(ui, t);

                        // More…
                        let more_resp = ctx_item(ui, t, icon(t, "open_with"), "More Applications…", None);
                        if more_resp.clicked() {
                            state.panels.open_open_with(path.clone());
                            state.panels.close_context_menu();
                            ow_hovered = false;
                        }
                    });
                });

            let actual_sub_rect = sub_resp.response.rect.union(sub_rect);
            ctx.data_mut(|d| d.insert_temp(Id::new("ctx_ow_sub_rect"), actual_sub_rect));

            // Submenu veya ana menü dışına çıkınca kapat
            let sub_hovered = ctx.input(|i| {
                i.pointer.hover_pos()
                    .map(|p| actual_sub_rect.expand(16.0).contains(p) || menu_rect.expand(8.0).contains(p))
                    .unwrap_or(false)
            });
            if !sub_hovered { ow_hovered = false; }
        }
    }

    // ── Tür Süzgeci submenu (Blank area) ────────────────────────────────────
    if flt_hovered {
        let filters = crate::backend::fs_ops::SearchTypeFilter::all_filters();
        let sub_w = 185.0_f32;
        let sub_x = if x + menu_w + sub_w + 8.0 > screen.right() {
            (x - sub_w - 4.0).max(8.0)
        } else {
            x + menu_w + 4.0
        };
        let sub_item_h = (t.context_menu.item_height + 2.0).max(24.0);
        let sub_h = sub_item_h * (filters.len() as f32 + 1.0) + sp.xs * 2.0 + 12.0;
        let sub_y = y.min((screen.bottom() - sub_h - 8.0).max(8.0));
        let sub_rect = Rect::from_min_size(Pos2::new(sub_x, sub_y), Vec2::new(sub_w, sub_h));

        let sub_resp = egui::Area::new(Id::new("ctx_flt_submenu"))
            .fixed_pos(Pos2::new(sub_x, sub_y))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                egui::Frame {
                    fill: menu_fill,
                    rounding: Rounding::same(s.radius_md),
                    stroke: Stroke::new(1.0_f32, c.border()),
                    shadow: epaint::Shadow {
                        offset: Vec2::new(2.0, 4.0), blur: 8.0, spread: 0.0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 70),
                    },
                    inner_margin: Margin::same(sp.xs),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(sub_w - sp.xs * 2.0);
                    for &f in filters {
                        let active = state.dir.type_filter == f;
                        let ic = if active { "\u{f00c}" } else { "\u{f0b0}" };
                        let r = ctx_item_colored(
                            ui, t, ic, f.label(), None,
                            if active { c.accent() } else { c.text_primary() },
                        );
                        if r.clicked() {
                            state.set_dir_type_filter(f);
                            state.search.quick_filter_bar = f != crate::backend::fs_ops::SearchTypeFilter::All;
                            state.panels.close_context_menu();
                            flt_hovered = false;
                        }
                    }
                    ctx_sep(ui, t);
                    let bar_lbl = if state.search.quick_filter_bar { "Süzgeç Şeridini Gizle" } else { "Süzgeç Şeridini Göster" };
                    if ctx_item(ui, t, "\u{f0dc}", bar_lbl, None).clicked() {
                        state.search.quick_filter_bar = !state.search.quick_filter_bar;
                        state.panels.close_context_menu();
                        flt_hovered = false;
                    }
                });
            });

        let actual_sub_rect = sub_resp.response.rect.union(sub_rect);
        ctx.data_mut(|d| d.insert_temp(Id::new("ctx_flt_sub_rect"), actual_sub_rect));
        let item_rect = ctx.data_mut(|d| d.get_temp::<Rect>(Id::new("ctx_flt_item_rect"))).unwrap_or(menu_rect);
        let sub_hovered = ctx.input(|i| {
            i.pointer.hover_pos()
                .map(|p| actual_sub_rect.expand(16.0).contains(p) || item_rect.expand(6.0).contains(p))
                .unwrap_or(false)
        });
        if !sub_hovered { flt_hovered = false; }
    }

    // Close on click outside (ana menü veya açılan alt pencereler dışı)
    if ctx.input(|i| i.pointer.any_click()) {
        if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
            let is_other_open: bool = ctx.data_mut(|d| d.get_temp(egui::Id::new("ctx_other_open")).unwrap_or(false));
            let menu_rect_actual = area_resp.response.rect.union(menu_rect);
            let mut in_any_menu = menu_rect_actual.contains(pos);
            if ow_hovered {
                if let Some(ow_box) = ctx.data_mut(|d| d.get_temp::<Rect>(Id::new("ctx_ow_sub_rect"))) {
                    if ow_box.expand(4.0).contains(pos) {
                        in_any_menu = true;
                    }
                }
            }
            if flt_hovered {
                if let Some(flt_box) = ctx.data_mut(|d| d.get_temp::<Rect>(Id::new("ctx_flt_sub_rect"))) {
                    if flt_box.expand(4.0).contains(pos) {
                        in_any_menu = true;
                    }
                }
            }
            if is_other_open {
                let is_other_left = menu_rect_actual.min.x >= 228.0;
                let other_sub_rect = if is_other_left {
                    Rect::from_min_size(
                        Pos2::new(menu_rect_actual.min.x - 224.0, menu_rect_actual.min.y),
                        Vec2::new(224.0, 360.0),
                    )
                } else {
                    Rect::from_min_size(
                        Pos2::new(menu_rect_actual.max.x + 4.0, menu_rect_actual.min.y),
                        Vec2::new(224.0, 360.0),
                    )
                };
                if other_sub_rect.contains(pos) {
                    in_any_menu = true;
                }
            }
            if !in_any_menu {
                state.panels.close_context_menu();
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("ctx_other_open"), false));
                ow_hovered = false;
                flt_hovered = false;
            }
        }
    }

    ctx.data_mut(|d| {
        d.insert_temp(ow_hover_id, ow_hovered);
        d.insert_temp(flt_hover_id, flt_hovered);
    });
}

// ── Widget helpers ────────────────────────────────────────────────────────────

/// Fits arbitrary context menu label text into `max_w` with a single-line ellipsis.
pub(crate) fn truncate_ctx_label(ui: &Ui, text: &str, font_id: &FontId, max_w: f32) -> (String, bool) {
    if max_w <= 6.0 {
        return ("…".to_string(), !text.is_empty());
    }
    let full_w = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font_id.clone(), Color32::WHITE).size().x);
    if full_w <= max_w {
        return (text.to_string(), false);
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        let w = ui.fonts(|f| f.layout_no_wrap(candidate, font_id.clone(), Color32::WHITE).size().x);
        if w <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        ("…".to_string(), true)
    } else {
        let mut out: String = chars[..lo].iter().collect();
        out.push('…');
        (out, true)
    }
}

/// Formats `"Klasöre Çıkart (<stem>/)"` so it never overflows `max_w`, preserving the trailing `/)`.
pub(crate) fn fit_extract_folder_label(ui: &Ui, stem: &str, font_id: &FontId, max_w: f32) -> (String, String, bool) {
    let full = format!("Klasöre Çıkart ({}/)", stem);
    let full_w = ui.fonts(|f| f.layout_no_wrap(full.clone(), font_id.clone(), Color32::WHITE).size().x);
    if full_w <= max_w {
        return (full.clone(), full, false);
    }
    let chars: Vec<char> = stem.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let part: String = chars[..mid].iter().collect();
        let candidate = format!("Klasöre Çıkart ({}…/)", part);
        let w = ui.fonts(|f| f.layout_no_wrap(candidate, font_id.clone(), Color32::WHITE).size().x);
        if w <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo > 0 {
        let part: String = chars[..lo].iter().collect();
        return (format!("Klasöre Çıkart ({}…/)", part), full, true);
    }
    let (short_fallback, _) = truncate_ctx_label(ui, "Klasöre Çıkart", font_id, max_w);
    (short_fallback, full, true)
}

fn ctx_item(ui: &mut Ui, t: &AexTheme, icon_str: &str, label: &str, shortcut: Option<&str>) -> Response {
    ctx_item_colored(ui, t, icon_str, label, shortcut, t.colors.text_secondary())
}

fn ctx_item_arrow(ui: &mut Ui, t: &AexTheme, icon_str: &str, label: &str) -> Response {
    let c  = &t.colors;
    let s  = &t.shape;
    let h  = t.context_menu.item_height;
    let w  = ui.available_width();
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let mut was_trunc = false;
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let bg = if resp.hovered() { c.bg_surface1() } else { Color32::TRANSPARENT };
        painter.rect_filled(rect, Rounding::same(s.radius_sm), bg);
        painter.text(
            rect.min + Vec2::new(t.spacing.md, h / 2.0),
            Align2::LEFT_CENTER, icon_str,
            FontId::new(t.icons.size_sm, FontFamily::Monospace), c.text_secondary(),
        );
        let lx = t.spacing.md + 20.0;
        let lbl_sz = (t.typography.size_sm * (h / 28.0).clamp(0.75, 1.35)).clamp(9.5, 19.0);
        let lbl_font = FontId::new(lbl_sz, FontFamily::Proportional);
        let max_lbl_w = (w - lx - t.spacing.md - 14.0).max(20.0);
        let (disp_label, truncated) = truncate_ctx_label(ui, label, &lbl_font, max_lbl_w);
        was_trunc = truncated;
        painter.text(
            rect.min + Vec2::new(lx, h / 2.0),
            Align2::LEFT_CENTER, &disp_label,
            lbl_font, c.text_secondary(),
        );
        // Arrow ▶
        painter.text(
            rect.max - Vec2::new(t.spacing.md, h / 2.0),
            Align2::RIGHT_CENTER, "▶",
            FontId::new(8.0, FontFamily::Proportional), c.text_hint(),
        );
    }
    if was_trunc {
        resp = resp.on_hover_text(label);
    }
    resp
}

fn ctx_item_app(ui: &mut Ui, t: &AexTheme, app: &crate::backend::open_with::AppEntry, is_default: bool) -> Response {
    let c = &t.colors; let s = &t.shape;
    let h = (t.context_menu.item_height + 4.0).max(28.0);
    let w = ui.available_width();
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let full_label = if is_default { format!("★ {}", app.name) } else { app.name.clone() };
    let mut was_trunc = false;
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let bg = if resp.hovered() { c.bg_surface1() } else { Color32::TRANSPARENT };
        painter.rect_filled(rect, Rounding::same(s.radius_sm), bg);

        // App Icon
        let icon_size = 18.0_f32;
        let icon_rect = Rect::from_center_size(
            rect.min + Vec2::new(t.spacing.md + icon_size / 2.0, h / 2.0),
            Vec2::splat(icon_size),
        );

        if let Some(tex) = crate::ui::open_with::get_or_load_app_icon(ui.ctx(), app) {
            painter.image(
                tex.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            let fb_char = app.name.chars().next().unwrap_or('A').to_uppercase().to_string();
            painter.rect_filled(icon_rect, Rounding::same(4.0), c.bg_surface2());
            painter.text(
                icon_rect.center(),
                Align2::CENTER_CENTER,
                &fb_char,
                FontId::new(10.0, FontFamily::Proportional),
                c.text_primary(),
            );
        }

        let color = if is_default { c.accent() } else { c.text_secondary() };
        let text_x = t.spacing.md + icon_size + 8.0;
        let lbl_font = FontId::new(t.typography.size_sm, FontFamily::Proportional);
        let max_lbl_w = (w - text_x - t.spacing.md).max(20.0);
        let (disp_label, truncated) = truncate_ctx_label(ui, &full_label, &lbl_font, max_lbl_w);
        was_trunc = truncated;
        painter.text(
            rect.min + Vec2::new(text_x, h / 2.0),
            Align2::LEFT_CENTER, &disp_label,
            lbl_font, color,
        );
    }
    if was_trunc {
        resp = resp.on_hover_text(full_label);
    }
    resp
}


fn ctx_item_colored(ui: &mut Ui, t: &AexTheme, icon_str: &str, label: &str, shortcut: Option<&str>, color: Color32) -> Response {
    let c  = &t.colors;
    let s  = &t.shape;
    let h  = t.context_menu.item_height;
    let w  = ui.available_width();
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let mut was_trunc = false;
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let bg = if resp.hovered() { c.bg_surface1() } else { Color32::TRANSPARENT };
        painter.rect_filled(rect, Rounding::same(s.radius_sm), bg);
        if t.context_menu.show_icons {
            painter.text(
                rect.min + Vec2::new(t.spacing.md, h / 2.0),
                Align2::LEFT_CENTER, icon_str,
                FontId::new(t.icons.size_sm, FontFamily::Monospace), color,
            );
        }
        let cm_scale = (h / 28.0).clamp(0.75, 1.35);
        let lbl_sz = (t.typography.size_sm * cm_scale).clamp(9.5, 19.0);
        let sc_sz = (t.typography.size_xs * cm_scale).clamp(8.5, 16.0);
        let sc_font = FontId::new(sc_sz, FontFamily::Monospace);
        let sc_reserve = if t.context_menu.show_shortcuts {
            shortcut.map(|sc| {
                ui.fonts(|f| f.layout_no_wrap(sc.to_string(), sc_font.clone(), Color32::WHITE).size().x) + 8.0
            }).unwrap_or(0.0)
        } else {
            0.0
        };
        let lx = if t.context_menu.show_icons { t.spacing.md + 20.0 } else { t.spacing.md };
        let lbl_font = FontId::new(lbl_sz, FontFamily::Proportional);
        let max_lbl_w = (w - lx - t.spacing.md - sc_reserve).max(20.0);
        let (disp_label, truncated) = truncate_ctx_label(ui, label, &lbl_font, max_lbl_w);
        was_trunc = truncated;
        painter.text(
            rect.min + Vec2::new(lx, h / 2.0),
            Align2::LEFT_CENTER, &disp_label,
            lbl_font, color,
        );
        if t.context_menu.show_shortcuts {
            if let Some(sc) = shortcut {
                painter.text(
                    rect.max - Vec2::new(t.spacing.md, h / 2.0),
                    Align2::RIGHT_CENTER, sc,
                    sc_font, c.text_hint(),
                );
            }
        }
    }
    if was_trunc {
        resp = resp.on_hover_text(label);
    }
    resp
}

fn ctx_item_disabled(ui: &mut Ui, t: &AexTheme, icon_str: &str, label: &str, shortcut: Option<&str>) -> Response {
    let c  = &t.colors;
    let h  = t.context_menu.item_height;
    let w  = ui.available_width();
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let mut was_trunc = false;
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        if t.context_menu.show_icons {
            painter.text(
                rect.min + Vec2::new(t.spacing.md, h / 2.0),
                Align2::LEFT_CENTER, icon_str,
                FontId::new(t.icons.size_sm, FontFamily::Monospace), c.text_disabled(),
            );
        }
        let sc_font = FontId::new(t.typography.size_xs, FontFamily::Monospace);
        let sc_reserve = if t.context_menu.show_shortcuts {
            shortcut.map(|sc| {
                ui.fonts(|f| f.layout_no_wrap(sc.to_string(), sc_font.clone(), Color32::WHITE).size().x) + 8.0
            }).unwrap_or(0.0)
        } else {
            0.0
        };
        let lx = if t.context_menu.show_icons { t.spacing.md + 20.0 } else { t.spacing.md };
        let lbl_font = FontId::new(t.typography.size_sm, FontFamily::Proportional);
        let max_lbl_w = (w - lx - t.spacing.md - sc_reserve).max(20.0);
        let (disp_label, truncated) = truncate_ctx_label(ui, label, &lbl_font, max_lbl_w);
        was_trunc = truncated;
        painter.text(
            rect.min + Vec2::new(lx, h / 2.0),
            Align2::LEFT_CENTER, &disp_label,
            lbl_font, c.text_disabled(),
        );
        if t.context_menu.show_shortcuts {
            if let Some(sc) = shortcut {
                painter.text(
                    rect.max - Vec2::new(t.spacing.md, h / 2.0),
                    Align2::RIGHT_CENTER, sc,
                    sc_font, c.text_disabled(),
                );
            }
        }
    }
    if was_trunc {
        resp = resp.on_hover_text(label);
    }
    resp
}

fn ctx_sep(ui: &mut Ui, t: &AexTheme) {
    let rect = ui.available_rect_before_wrap();
    let y = rect.top() + t.spacing.xs;
    ui.painter().hline(rect.left()..=rect.right(), y, Stroke::new(0.5_f32, t.colors.border()));
    ui.add_space(t.spacing.xs * 2.0 + 0.5);
}

pub fn unique_new_folder_path(parent: &str) -> String {
    if parent.starts_with("adb://") {
        return format!("{}/New Folder", parent.trim_end_matches('/'));
    }
    let base = format!("{}/New Folder", parent.trim_end_matches('/'));
    if !std::path::Path::new(&base).exists() {
        return base;
    }
    let mut i = 2;
    loop {
        let p = format!("{}/New Folder ({})", parent.trim_end_matches('/'), i);
        if !std::path::Path::new(&p).exists() {
            return p;
        }
        i += 1;
    }
}

pub fn unique_new_file_path(parent: &str) -> String {
    if parent.starts_with("adb://") {
        return format!("{}/New File.txt", parent.trim_end_matches('/'));
    }
    let base = format!("{}/New File.txt", parent.trim_end_matches('/'));
    if !std::path::Path::new(&base).exists() {
        return base;
    }
    let mut i = 2;
    loop {
        let p = format!("{}/New File ({}).txt", parent.trim_end_matches('/'), i);
        if !std::path::Path::new(&p).exists() {
            return p;
        }
        i += 1;
    }
}

/// İmlecin bulunduğu konuma göre yeni klasörün sıralamadaki (yerinde) eklenme indeksini hesaplar.
pub fn compute_slot_index_from_cursor(
    slots: &[(String, Rect)],
    entries: &[crate::backend::fs_ops::FileEntry],
    pos: Option<Pos2>,
) -> Option<usize> {
    let pos = pos?;
    if slots.is_empty() || entries.is_empty() {
        return Some(0);
    }

    // İmleç doğrudan bir öğenin kutusunun içindeyse hemen onun sağına/sonrasına yerleştir
    for (path, rect) in slots {
        if rect.contains(pos) {
            if let Some(idx) = entries.iter().position(|e| &e.path == path) {
                return Some(idx + 1);
            }
        }
    }

    // Görsel olarak imleçten önce gelen son öğeyi bul (üst satırlar veya aynı satırda solda kalanlar)
    let mut best_idx: Option<usize> = None;
    for (path, rect) in slots {
        let before = rect.bottom() < pos.y - 2.0
            || (pos.y >= rect.top() - 2.0 && pos.y <= rect.bottom() + 2.0 && rect.center().x <= pos.x);
        if before {
            if let Some(idx) = entries.iter().position(|e| &e.path == path) {
                best_idx = Some(best_idx.map_or(idx, |cur| cur.max(idx)));
            }
        }
    }

    match best_idx {
        Some(idx) => Some((idx + 1).min(entries.len())),
        None => Some(0),
    }
}

pub fn resolve_new_folder_insert_index(state: &AppState, ctx: Option<&egui::Context>) -> usize {
    let fallback_ptr = ctx.and_then(|c| c.pointer_latest_pos().or_else(|| c.pointer_hover_pos()));
    resolve_new_folder_insert_index_with_pos(state, ctx, fallback_ptr)
}

pub fn resolve_new_folder_insert_index_with_pos(
    state: &AppState,
    ctx: Option<&egui::Context>,
    explicit_ptr: Option<Pos2>,
) -> usize {
    if let Some(ref cm) = state.panels.context_menu {
        if let Some(ref target) = cm.target {
            if let Some(idx) = state.dir.entries.iter().position(|e| e.path == target.path) {
                return (idx + 1).min(state.dir.entries.len());
            }
        }
        let pos = Pos2::new(cm.x, cm.y);
        if let Some(c) = ctx {
            let slots: Vec<(String, Rect)> =
                c.data_mut(|d| d.get_temp(egui::Id::new("last_rendered_item_slots"))).unwrap_or_default();
            if let Some(idx) = compute_slot_index_from_cursor(&slots, &state.dir.entries, Some(pos)) {
                return idx;
            }
        }
    }

    if let (Some(c), Some(pos)) = (ctx, explicit_ptr) {
        let slots: Vec<(String, Rect)> =
            c.data_mut(|d| d.get_temp(egui::Id::new("last_rendered_item_slots"))).unwrap_or_default();
        if !slots.is_empty() {
            if let Some(idx) = compute_slot_index_from_cursor(&slots, &state.dir.entries, Some(pos)) {
                return idx;
            }
        }
    }

    if let Some(ref sel) = state.selection.last_clicked {
        if let Some(idx) = state.dir.entries.iter().position(|e| &e.path == sel) {
            return (idx + 1).min(state.dir.entries.len());
        }
    }
    0
}

fn synthetic_new_dir_entry(dir_path: &str) -> crate::backend::fs_ops::FileEntry {
    let p = std::path::Path::new(dir_path);
    if !dir_path.starts_with("adb://") {
        if let Some(e) = crate::backend::fs_ops::build_entry(p) {
            return e;
        }
    }
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "New Folder".to_string());
    crate::backend::fs_ops::FileEntry {
        name,
        path: dir_path.to_string(),
        is_dir: true,
        is_symlink: false,
        size: 0,
        modified: String::new(),
        created: String::new(),
        accessed: String::new(),
        permissions: "rwxr-xr-x".to_string(),
        mime_type: "inode/directory".to_string(),
        extension: String::new(),
        hidden: false,
        is_executable: true,
    }
}

pub fn try_create_dir_or_elevate(state: &mut AppState, dir_path: String) {
    let idx = resolve_new_folder_insert_index(state, None);
    try_create_dir_or_elevate_at(state, dir_path, idx);
}

pub fn try_create_dir_or_elevate_at(state: &mut AppState, dir_path: String, insert_idx: usize) {
    if dir_path.starts_with("adb://") {
        if let Some((serial, dev_path)) = crate::backend::adb::parse_adb_path(&dir_path) {
            if let Err(e) = crate::backend::adb::adb_mkdir(&serial, &dev_path) {
                state.notify.error(format!("ADB klasör oluşturma hatası: {}", e));
            } else {
                let entry = synthetic_new_dir_entry(&dir_path);
                state.dir.insert_pinned_entry(entry, insert_idx);
                state.selection.select_only(dir_path.clone());
                state.start_rename(&dir_path);
            }
        }
        return;
    }

    if let Err(e) = crate::backend::clipboard::tracked_create_dir(dir_path.clone()) {
        let lower = e.to_lowercase();
        if lower.contains("permission denied")
            || lower.contains("işlem engellendi")
            || lower.contains("access denied")
            || lower.contains("operation not permitted")
            || lower.contains("yetki")
        {
            // 3 Kademeli Yetkilendirme (Polkit -> bash pkexec -> Dahili diyalog)
            if crate::backend::fs_ops::run_elevated_3tier("mkdir", &["-p", &dir_path]).is_ok() {
                state.notify.success("Klasör root yetkisiyle oluşturuldu".into());
                let entry = synthetic_new_dir_entry(&dir_path);
                state.dir.insert_pinned_entry(entry, insert_idx);
                state.selection.select_only(dir_path.clone());
                state.start_rename(&dir_path);
                return;
            }

            // 3. Kademe: Fallback to sudo password dialog
            state.pending_root_auth = Some(crate::state::RootAuthRequest {
                title: "Yeni Klasör Oluştur (Root)".to_string(),
                cmd: "mkdir".to_string(),
                args: vec!["-p".to_string(), dir_path],
                reload: true,
                auth_type: None,
                step: 1,
            });
            state.pending_root_wrong = false;
        } else {
            state.notify.error(format!("Klasör oluşturma hatası: {}", e));
        }
    } else {
        let entry = synthetic_new_dir_entry(&dir_path);
        state.dir.insert_pinned_entry(entry, insert_idx);
        state.selection.select_only(dir_path.clone());
        state.start_rename(&dir_path);
    }
}

pub fn try_create_file_or_elevate(state: &mut AppState, file_path: String) {
    if file_path.starts_with("adb://") {
        if let Some((serial, dev_path)) = crate::backend::adb::parse_adb_path(&file_path) {
            if let Err(e) = crate::backend::adb::adb_touch(&serial, &dev_path) {
                state.notify.error(format!("ADB dosya oluşturma hatası: {}", e));
            } else {
                state.refresh();
                state.selection.select_only(file_path.clone());
                state.start_rename(&file_path);
            }
        }
        return;
    }

    if let Err(e) = crate::backend::clipboard::tracked_create_file(file_path.clone()) {
        let lower = e.to_lowercase();
        if lower.contains("permission denied")
            || lower.contains("işlem engellendi")
            || lower.contains("access denied")
            || lower.contains("operation not permitted")
            || lower.contains("yetki")
        {
            // 3 Kademeli Yetkilendirme (Polkit -> bash pkexec -> Dahili diyalog)
            if crate::backend::fs_ops::run_elevated_3tier("touch", &[&file_path]).is_ok() {
                state.notify.success("Dosya root yetkisiyle oluşturuldu".into());
                state.refresh();
                state.selection.select_only(file_path.clone());
                state.start_rename(&file_path);
                return;
            }

            // 3. Kademe: Fallback to sudo password dialog
            state.pending_root_auth = Some(crate::state::RootAuthRequest {
                title: "Yeni Dosya Oluştur (Root)".to_string(),
                cmd: "touch".to_string(),
                args: vec![file_path],
                reload: true,
                auth_type: None,
                step: 1,
            });
            state.pending_root_wrong = false;
        } else {
            state.notify.error(format!("Dosya oluşturma hatası: {}", e));
        }
    } else {
        state.refresh();
        state.selection.select_only(file_path.clone());
        state.start_rename(&file_path);
    }
}


pub(crate) fn try_delete_or_elevate(state: &mut AppState, paths: Vec<String>, permanent: bool) {
    let mut need_root = vec![];
    let mut deleted_undos = vec![];

    let any_adb = paths.iter().any(|p| p.starts_with("adb://"));
    if any_adb {
        let mut count = 0;
        for p in &paths {
            if let Some((serial, dev_path)) = crate::backend::adb::parse_adb_path(p) {
                if let Err(e) = crate::backend::adb::adb_delete(&serial, &dev_path) {
                    state.notify.error(format!("ADB silme hatası: {}", e));
                } else {
                    count += 1;
                }
            }
        }
        state.refresh();
        if count > 0 {
            state.notify.success(format!("{} öğe telefondan kalıcı olarak silindi", count));
        }
        return;
    }

    for (idx, p) in paths.iter().enumerate() {
        let is_dir = std::path::Path::new(p).is_dir();
        if let Err(e) = crate::backend::fs_ops::delete_item(p.clone(), permanent) {
            let lower = e.to_lowercase();
            if lower.contains("permission denied")
                || lower.contains("işlem engellendi")
                || lower.contains("access denied")
                || lower.contains("operation not permitted")
                || lower.contains("yetki")
            {
                need_root.push(p.clone());
            } else {
                state.delete_error_dialog = Some(crate::state::DeleteErrorDialogState {
                    failed_path: p.clone(),
                    error_msg: e,
                    remaining_paths: paths.iter().skip(idx + 1).cloned().collect(),
                    permanent,
                });
                break;
            }
        } else {
            // Silinen öğeyi hemen seçimden ve önizlemeden kaldır
            state.selection.deselect(p);
            if !permanent {
                deleted_undos.push(crate::backend::clipboard::UndoAction::Delete {
                    path: p.clone(),
                    was_dir: is_dir,
                });
            }
        }
    }

    if !deleted_undos.is_empty() {
        let _ = crate::backend::clipboard::push_undo_batch(deleted_undos);
    }

    if !need_root.is_empty() {
        // Eğer kalıcı silme değilse (Del tuşu / Çöp Kutusuna Gönder), rm -rf çalıştırma!
        // Freedesktop trash standartlarına göre ~/.local/share/Trash altına taşı ve .trashinfo oluştur!
        if !permanent {
            let trash_dir = crate::backend::fs_ops::resolve_trash_dir();
            let trash_info_dir = trash_dir.parent().map(|p| p.join("info")).unwrap_or_else(|| {
                dirs::data_local_dir().unwrap_or_else(|| std::path::PathBuf::from("/home/aiuser/.local/share")).join("Trash/info")
            });
            let _ = std::fs::create_dir_all(&trash_dir);
            let _ = std::fs::create_dir_all(&trash_info_dir);

            let mut root_mv_undos = Vec::new();
            let mut script_lines = Vec::new();

            for item_path in &need_root {
                let p = std::path::Path::new(item_path);
                let was_dir = p.is_dir();
                if let Some(fname) = p.file_name() {
                    let base_name = fname.to_string_lossy().to_string();
                    let target_in_trash = crate::backend::clipboard::resolve_conflict(&trash_dir, &base_name);
                    let final_name = target_in_trash.file_name().unwrap_or(fname).to_string_lossy().to_string();

                    let info_file = trash_info_dir.join(format!("{}.trashinfo", final_name));
                    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
                    let info_content = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", item_path, now);
                    let _ = std::fs::write(&info_file, info_content);

                    root_mv_undos.push(crate::backend::clipboard::UndoAction::Delete {
                        path: item_path.clone(),
                        was_dir,
                    });

                    let src_s = item_path.clone();
                    let dst_s = target_in_trash.to_string_lossy().to_string();
                    script_lines.push(format!("mv {:?} {:?}", src_s, dst_s));
                    script_lines.push(format!("chown -R $(id -u):$(id -g) {:?}", dst_s));
                    state.selection.deselect(item_path);
                }
            }

            if !script_lines.is_empty() {
                let full_cmd = script_lines.join(" && ");
                // 3 Kademeli Yetkilendirme (Polkit -> bash pkexec -> Dahili diyalog)
                let elevated_ok = crate::backend::fs_ops::run_elevated_3tier("bash", &["-c", &full_cmd]).is_ok();

                if elevated_ok {
                    if !root_mv_undos.is_empty() {
                        let _ = crate::backend::clipboard::push_undo_batch(root_mv_undos);
                    }
                    state.notify.success(format!("{} öğe çöp kutusuna taşındı (Root)", need_root.len()));
                    state.refresh();
                    return;
                } else {
                    state.pending_root_auth = Some(crate::state::RootAuthRequest {
                        title: format!("{} öğeyi çöp kutusuna taşımak için Root yetkisi gerekiyor", need_root.len()),
                        cmd: "bash".to_string(),
                        args: vec!["-c".to_string(), full_cmd],
                        reload: true,
                        auth_type: None,
                        step: 1,
                    });
                    state.pending_root_wrong = false;
                    return;
                }
            }
            return;
        }

        let mut args = vec!["-rf".to_string()];
        args.extend(need_root);
        let title = "Kalıcı Olarak Sil (Root)";

        // 3 Kademeli Yetkilendirme (Polkit -> bash pkexec -> Dahili diyalog)
        let str_args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        if args.len() <= 500 && crate::backend::fs_ops::run_elevated_3tier("rm", &str_args).is_ok() {
            state.notify.success("Dosyalar root yetkisiyle silindi".into());
            state.refresh();
            return;
        }

        // 3. Kademe: Fallback to sudo password dialog
        state.pending_root_auth = Some(crate::state::RootAuthRequest {
            title: title.to_string(),
            cmd: "rm".to_string(),
            args,
            reload: true,
            auth_type: None,
            step: 1,
        });
        state.pending_root_wrong = false;
    } else {
        state.refresh();
    }
}
