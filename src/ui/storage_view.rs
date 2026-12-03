// src/ui/storage_view.rs
// Depolama Analizi (Treemap), Birebir Yinelenen Dosyalar (Duplicate Finder) ve Temizlik / Boyut Açma Tuval Görünümü

use egui::*;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;

use crate::app::BackendMsg;
use crate::backend::disk_tools::{
    create_btrfs_readonly_snapshot, create_partition_and_format, check_or_repair_fs,
    delete_btrfs_snapshot, format_partition, list_btrfs_subvolumes,
    list_physical_disks_with_partitions, probe_recovery_tools, probe_smart_telemetry,
    read_fstab_automount_uuids, resize_partition_and_fs, toggle_fstab_automount,
    write_iso_to_usb, PartitionInfo, PhysicalDiskInfo,
};
use crate::backend::storage_cleaner::{
    analyze_storage_tree, apply_duplicate_keep_policy, execute_cleanup_targets, find_duplicates,
    scan_cleanup_targets, trash_duplicate_paths, CleanupKind, DuplicateGroup, ScanProgress,
    StorageAnalysisResult, StorageAsyncResult, StorageNode,
};
use crate::state::{
    AppState, BtrfsManagerState, IsoWriterDialogState, PartitionOpDialogState, PartitionOpKind,
    StorageFormatDialogState, StorageTab,
};
use crate::theme::types::AexTheme;
use super::{anim_modal_progress, human_size, icon};

const DUP_MIN_SIZE_OPTIONS: &[(u64, &str)] = &[
    (1024, ">= 1 KB"),
    (100 * 1024, ">= 100 KB"),
    (1024 * 1024, ">= 1 MB"),
    (10 * 1024 * 1024, ">= 10 MB"),
];

pub fn semantic_health_color(
    t: &AexTheme,
    ratio: f32,
    warn_at: f32,
    danger_at: f32,
    is_critical: bool,
) -> Color32 {
    let c = &t.colors;
    if is_critical || ratio >= danger_at {
        c.danger()
    } else if ratio >= warn_at {
        c.warning()
    } else if ratio >= (warn_at * 0.45) {
        c.info()
    } else {
        c.success()
    }
}

pub fn apply_async_result(state: &mut AppState, msg: StorageAsyncResult) {
    match msg {
        StorageAsyncResult::TreeDone(res) => {
            state.storage_view.tree_scanning = false;
            state.storage_view.tree_progress = None;
            state.storage_view.tree_last_root = Some(res.root_path.clone());
            if res.cancelled {
                state.notify.info("Alan analizi iptal edildi".into());
            }
            state.storage_view.tree_result = Some(res);
        }
        StorageAsyncResult::DuplicatesDone(res) => {
            state.storage_view.dup_scanning = false;
            state.storage_view.dup_progress = None;
            if res.cancelled {
                state.notify.info("Yinelenen taraması iptal edildi".into());
            } else {
                let g_cnt = res.groups.len();
                let waste: u64 = res.groups.iter().map(|g| g.max_reclaimable_bytes()).sum();
                state.notify.success(format!(
                    "Tarama tamamlandı: {} grup, {} potansiyel alan",
                    g_cnt,
                    human_size(waste)
                ));
            }
            state.storage_view.dup_result = Some(res);
        }
        StorageAsyncResult::DuplicatesTrashed {
            removed_paths,
            freed_bytes,
            errors,
        } => {
            state.storage_view.dup_deleting = false;
            if let Some(ref mut dup) = state.storage_view.dup_result {
                let removed_set: std::collections::HashSet<&str> =
                    removed_paths.iter().map(|s| s.as_str()).collect();
                for g in &mut dup.groups {
                    g.files.retain(|f| !removed_set.contains(f.path.as_str()));
                }
                dup.groups.retain(|g| g.files.len() >= 2);
            }
            if !removed_paths.is_empty() {
                state.notify.success(format!(
                    "{} kopya çöp kutusuna taşındı ({} açıldı)",
                    removed_paths.len(),
                    human_size(freed_bytes)
                ));
                state.needs_reload = true;
            }
            if let Some(first_err) = errors.first() {
                state.notify.warning(format!(
                    "{} dosya taşınamadı: {}",
                    errors.len(),
                    first_err
                ));
            }
        }
        StorageAsyncResult::CleanupScanDone(res) => {
            state.storage_view.clean_scanning = false;
            state.storage_view.clean_progress = None;
            state.storage_view.clean_result = Some(res);
        }
        StorageAsyncResult::CleanupExecDone { freed_bytes, errors } => {
            state.storage_view.clean_running = false;
            state.storage_view.clean_result = None;
            if freed_bytes > 0 {
                state.notify.success(format!("Temizlik tamamlandı: {} açıldı", human_size(freed_bytes)));
                state.needs_reload = true;
            } else if errors.is_empty() {
                state.notify.info("Temizlenecek veri bulunamadı".into());
            }
            if let Some(first_err) = errors.first() {
                state.notify.warning(format!("{} hedef temizlenemedi: {}", errors.len(), first_err));
            }
        }
        StorageAsyncResult::DisksLoaded(disks) => {
            state.storage_view.disks_loading = false;
            state.storage_view.disks_loaded_once = true;
            state.storage_view.fstab_auto_uuids = read_fstab_automount_uuids();
            if let Some(ref mut iso) = state.storage_view.iso_writer_dialog {
                if iso.selected_disk_device.is_empty() {
                    if let Some(usb) = disks.iter().find(|d| d.removable) {
                        iso.selected_disk_device = usb.device.clone();
                    }
                }
            }
            state.storage_view.physical_disks = disks;
        }
        StorageAsyncResult::DiskActionDone { title, success, output } => {
            state.storage_view.disk_busy = false;
            if let Some(ref mut fmt) = state.storage_view.format_dialog {
                fmt.busy = false;
                if success {
                    state.storage_view.format_dialog = None;
                } else {
                    fmt.error = Some(output.clone());
                }
            }
            if let Some(ref mut pop) = state.storage_view.partition_op_dialog {
                pop.busy = false;
                if success {
                    state.storage_view.partition_op_dialog = None;
                } else {
                    pop.error = Some(output.clone());
                }
            }
            if let Some(ref mut iso) = state.storage_view.iso_writer_dialog {
                iso.busy = false;
                if success {
                    state.storage_view.iso_writer_dialog = None;
                } else {
                    iso.error = Some(output.clone());
                }
            }
            if success {
                state.notify.success(format!("✓ {}", title));
                state.storage_view.disks_loaded_once = false;
            } else {
                state.notify.warning(format!("⚠ {}: {}", title, truncate(&output.replace('\n', " "), 80)));
            }
            state.storage_view.disk_action_output = Some((title, success, output));
        }
        StorageAsyncResult::SmartTelemetryLoaded(tel) => {
            state.storage_view.disk_busy = false;
            if state.storage_view.smart_loading_disk.as_deref() == Some(tel.disk_device.as_str()) {
                state.storage_view.smart_loading_disk = None;
            }
            let title = format!("SMART: {}", tel.disk_device);
            let ok = tel.health_passed;
            let raw = if tel.raw_report.is_empty() { tel.badge_text() } else { tel.raw_report.clone() };
            let badge = tel.badge_text();
            let dev = tel.disk_device.clone();
            state.storage_view.smart_cache.insert(dev, tel);
            state.storage_view.disk_action_output = Some((title, ok, raw));
            if ok {
                state.notify.info(format!("SMART güncellendi ({})", badge));
            } else {
                state.notify.warning(format!("SMART uyarısı ({})", badge));
            }
        }
        StorageAsyncResult::FstabToggled { uuid, enabled, success, message } => {
            state.storage_view.disk_busy = false;
            if success {
                if !uuid.is_empty() {
                    if enabled {
                        state.storage_view.fstab_auto_uuids.insert(uuid);
                    } else {
                        state.storage_view.fstab_auto_uuids.remove(&uuid);
                    }
                }
                state.notify.success(message);
            } else {
                state.notify.warning(truncate(&message, 100));
            }
        }
        StorageAsyncResult::BtrfsSubvolsLoaded { device, mount_point, subvols, error } => {
            state.storage_view.disk_busy = false;
            if let Some(ref mut dlg) = state.storage_view.btrfs_dialog {
                if dlg.mount_point == mount_point {
                    dlg.busy = false;
                    dlg.subvols = subvols;
                    dlg.error = error;
                    return;
                }
            }
            state.storage_view.btrfs_dialog = Some(BtrfsManagerState {
                device,
                mount_point,
                subvols,
                snapshot_name_buf: format!("snap_{}", chrono_like_stamp()),
                password_buf: String::new(),
                needs_password: crate::backend::fs_ops::get_root_password().is_none(),
                error,
                info: None,
                busy: false,
            });
        }
        StorageAsyncResult::BtrfsActionDone { mount_point, success, message, refreshed } => {
            state.storage_view.disk_busy = false;
            if let Some(ref mut dlg) = state.storage_view.btrfs_dialog {
                if dlg.mount_point == mount_point {
                    dlg.busy = false;
                    if let Some(list) = refreshed {
                        dlg.subvols = list;
                    }
                    if success {
                        dlg.info = Some(message.clone());
                        dlg.error = None;
                    } else {
                        dlg.error = Some(message.clone());
                    }
                }
            }
            if success {
                state.notify.success(message);
            } else {
                state.notify.warning(truncate(&message, 100));
            }
        }
        StorageAsyncResult::PickedScopePath(picked) => {
            if !picked.trim().is_empty() {
                state.storage_view.scope_path = picked.clone();
                state.storage_view.scope_edit_buf = picked;
                state.storage_view.tree_last_root = None;
            }
        }
        StorageAsyncResult::PickedIsoPath(picked) => {
            if !picked.trim().is_empty() {
                if let Some(ref mut iso) = state.storage_view.iso_writer_dialog {
                    iso.iso_size_bytes = std::fs::metadata(&picked).map(|m| m.len()).unwrap_or(0);
                    iso.iso_path = picked;
                    iso.error = None;
                }
            }
        }
    }
}

pub fn render(ui: &mut Ui, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    if state.storage_view.scope_path.is_empty()
        || crate::state::is_virtual_location(&state.storage_view.scope_path)
    {
        state.storage_view.scope_path = state.active_pane_dir();
    }
    if state.storage_view.scope_edit_buf.is_empty() {
        state.storage_view.scope_edit_buf = state.storage_view.scope_path.clone();
    }

    ui.add_space(sp.md);
    let scroll_w = (ui.available_width() - sp.md).max(160.0);
    let content_w = (scroll_w - sp.md * 2.0).max(160.0);
    ScrollArea::vertical().id_salt("storage_view_scroll").show(ui, |ui| {
        ui.set_width(scroll_w);

        // ── Birleşik Üst Başlık ve Hızlı Geçiş Kapsülü ───────────────────────
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            ui.vertical(|ui| {
                ui.set_width(content_w);
                ui.set_max_width(content_w);

                if content_w >= 540.0 {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}  Disk ve Depolama Merkezi", icon(t, "disk")))
                                .color(c.text_primary())
                                .size(t.typography.size_lg)
                                .strong(),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            render_top_nav_group(ui, t, state);
                        });
                    });
                } else {
                    ui.label(
                        RichText::new(format!("{}  Disk & Depolama", icon(t, "disk")))
                            .color(c.text_primary())
                            .size(t.typography.size_lg)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    render_top_nav_group(ui, t, state);
                }

                ui.add_space(sp.sm);

                // ── Bitişik Segmente Sekme Şeridi ─────────────────────────────
                Frame::none()
                    .fill(c.bg_crust())
                    .stroke(Stroke::new(1.0, c.border()))
                    .rounding(Rounding::same(s.radius_md))
                    .inner_margin(Margin::same(3.0))
                    .show(ui, |ui| {
                        ui.set_width((content_w - 8.0).max(140.0));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                            let tabs = [
                                (StorageTab::Disks, format!("{} Disk Yönetimi", icon(t, "drive"))),
                                (StorageTab::Tree, format!("{} Alan Analizi", icon(t, "chart"))),
                                (StorageTab::Duplicates, format!("{} Yinelenenler", icon(t, "copy"))),
                                (StorageTab::Cleanup, format!("{} Temizlik", icon(t, "trash"))),
                            ];
                            for (tab_id, label) in tabs {
                                let active = state.storage_view.tab == tab_id;
                                if segmented_tab_btn(ui, t, active, &label).clicked() {
                                    state.storage_view.tab = tab_id;
                                }
                            }
                        });
                    });

                ui.add_space(sp.sm);

                if state.storage_view.tab != StorageTab::Disks {
                    render_unified_scope_panel(ui, t, state, tx, content_w);
                    ui.add_space(sp.sm);
                }
            });
        });

        match state.storage_view.tab {
            StorageTab::Disks => render_disks_tab(ui, t, state, tx),
            StorageTab::Tree => render_tree_tab(ui, t, state, tx),
            StorageTab::Duplicates => render_duplicates_tab(ui, t, state, tx),
            StorageTab::Cleanup => render_cleanup_tab(ui, t, state, tx),
        }

        ui.add_space(sp.xl);
    });

    if state.storage_view.format_dialog.is_some() {
        render_format_dialog(ui.ctx(), t, state, tx);
    }
    if state.storage_view.btrfs_dialog.is_some() {
        render_btrfs_dialog(ui.ctx(), t, state, tx);
    }
    if state.storage_view.partition_op_dialog.is_some() {
        render_partition_op_dialog(ui.ctx(), t, state, tx);
    }
    if state.storage_view.iso_writer_dialog.is_some() {
        render_iso_writer_dialog(ui.ctx(), t, state, tx);
    }
}

fn chrono_like_stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn render_storage_modal_backdrop(ctx: &Context, id_salt: &str, anim: f32) -> Response {
    let screen = ctx.screen_rect();
    egui::Area::new(Id::new(id_salt))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, Rounding::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, (145.0 * anim) as u8));
            resp
        })
        .inner
}

fn spawn_smart_probe(state: &mut AppState, ctx: Context, tx: &Sender<BackendMsg>, disk_device: String) {
    state.storage_view.disk_busy = true;
    state.storage_view.smart_loading_disk = Some(disk_device.clone());
    state.notify.info(format!("SMART telemetrisi okunuyor: {}…", disk_device));
    let tx = tx.clone();
    std::thread::spawn(move || {
        match probe_smart_telemetry(&disk_device, None) {
            Ok(tel) => {
                let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::SmartTelemetryLoaded(tel)));
            }
            Err(err) => {
                let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::DiskActionDone {
                    title: format!("SMART: {}", disk_device),
                    success: false,
                    output: err,
                }));
            }
        }
        ctx.request_repaint();
    });
}

fn spawn_fstab_toggle(
    state: &mut AppState,
    ctx: Context,
    tx: &Sender<BackendMsg>,
    part: &PartitionInfo,
    enable: bool,
) {
    let dev = part.device.clone();
    let uuid = part.uuid.clone();
    let fs_type = part.fs_type.clone();
    let label = part.display_name();
    let mp = part.mount_point.clone();
    state.storage_view.disk_busy = true;
    let tx = tx.clone();
    std::thread::spawn(move || {
        let (success, message, final_state) =
            toggle_fstab_automount(&dev, &uuid, &fs_type, &label, &mp, enable, None);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::FstabToggled {
            uuid,
            enabled: final_state,
            success,
            message,
        }));
        ctx.request_repaint();
    });
}

fn open_btrfs_manager(state: &mut AppState, ctx: Context, tx: &Sender<BackendMsg>, part: &PartitionInfo) {
    let dev = part.device.clone();
    let mp = part.mount_point.clone();
    state.storage_view.btrfs_dialog = Some(BtrfsManagerState {
        device: dev.clone(),
        mount_point: mp.clone(),
        subvols: Vec::new(),
        snapshot_name_buf: format!("snap_{}", chrono_like_stamp()),
        password_buf: String::new(),
        needs_password: crate::backend::fs_ops::get_root_password().is_none(),
        error: None,
        info: Some("Btrfs alt birimleri okunuyor…".into()),
        busy: true,
    });
    let tx = tx.clone();
    std::thread::spawn(move || {
        match list_btrfs_subvolumes(&mp, None) {
            Ok(subvols) => {
                let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::BtrfsSubvolsLoaded {
                    device: dev,
                    mount_point: mp,
                    subvols,
                    error: None,
                }));
            }
            Err(err) => {
                let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::BtrfsSubvolsLoaded {
                    device: dev,
                    mount_point: mp,
                    subvols: Vec::new(),
                    error: Some(err),
                }));
            }
        }
        ctx.request_repaint();
    });
}

fn render_top_nav_group(ui: &mut Ui, t: &AexTheme, state: &mut AppState) {
    let c = &t.colors;
    let s = &t.shape;
    Frame::none()
        .fill(card_bg(t, false))
        .stroke(Stroke::new(1.0, c.border()))
        .rounding(Rounding::same(s.radius_sm))
        .inner_margin(Margin::symmetric(4.0, 2.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if quiet_chip_btn(ui, t, &format!("{} Aygıtlar", icon(t, "drive")), false).clicked() {
                    state.open_devices_page();
                }
                ui.label(RichText::new("|").color(c.border()).size(11.0));
                if quiet_chip_btn(ui, t, &format!("{} Klasöre Dön", icon(t, "back")), false).clicked() {
                    if state.nav.can_go_back() {
                        state.go_back();
                    } else {
                        state.panels.close_modal_or_canvas();
                    }
                }
            });
        });
}

fn render_health_legend(ui: &mut Ui, t: &AexTheme, is_disk: bool) {
    let c = &t.colors;
    let items = if is_disk {
        [
            (c.success(), "<50%"),
            (c.info(), "50–74%"),
            (c.warning(), "75–89%"),
            (c.danger(), "≥90% / Kritik"),
        ]
    } else {
        [
            (c.success(), "<12%"),
            (c.info(), "12–29%"),
            (c.warning(), "30–54%"),
            (c.danger(), "≥55% Baskın"),
        ]
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (col, lbl) in items {
            let (dot_r, _) = ui.allocate_exact_size(Vec2::new(8.0, 12.0), Sense::hover());
            ui.painter().circle_filled(dot_r.center(), 3.8, col);
            ui.label(RichText::new(lbl).color(c.text_secondary()).size(11.0));
        }
    });
}

fn render_unified_scope_panel(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    tx: &Sender<BackendMsg>,
    panel_w: f32,
) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let inner_w = (panel_w - 22.0).max(140.0);
    let cur_scope = state.storage_view.scope_path.clone();

    Frame::none()
        .fill(card_bg(t, false))
        .stroke(Stroke::new(1.0, c.border()))
        .rounding(Rounding::same(s.radius_md))
        .inner_margin(Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_max_width(inner_w);
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.set_max_width(inner_w);

                // Satır 1: Yol girişi + Gözat + Uygula + Tek Birincil Tarama Düğmesi
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    ui.label(RichText::new("Hedef:").color(c.text_hint()).size(t.typography.size_xs).strong());
                    let edit_w = (inner_w - 310.0).clamp(130.0, 440.0);
                    let te = ui.add_sized(
                        Vec2::new(edit_w, 24.0),
                        TextEdit::singleline(&mut state.storage_view.scope_edit_buf)
                            .font(FontId::new(t.typography.size_xs, FontFamily::Monospace))
                            .text_color(c.text_primary()),
                    );
                    let enter_applied = te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if enter_applied || small_action_btn(ui, t, "Uygula", false).clicked() {
                        let trimmed = state.storage_view.scope_edit_buf.trim().to_string();
                        if !trimmed.is_empty() && std::path::Path::new(&trimmed).exists() {
                            state.storage_view.scope_path = trimmed;
                            state.storage_view.tree_last_root = None;
                        } else {
                            state.notify.warning(format!("Geçerli klasör bulunamadı: {}", trimmed));
                        }
                    }

                    if small_action_btn(ui, t, &format!("{} Gözat", icon(t, "folder")), false)
                        .on_hover_text("Özel bir klasör veya disk dizini seç")
                        .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        let tx2 = tx.clone();
                        let initial = state.storage_view.scope_path.clone();
                        std::thread::spawn(move || {
                            let picked = std::process::Command::new("zenity")
                                .args(["--file-selection", "--directory", "--filename", &format!("{}/", initial.trim_end_matches('/'))])
                                .output()
                                .ok()
                                .filter(|o| o.status.success())
                                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                                .or_else(|| {
                                    std::process::Command::new("kdialog")
                                        .args(["--getexistingdirectory", &initial])
                                        .output()
                                        .ok()
                                        .filter(|o| o.status.success())
                                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                                });
                            if let Some(p) = picked.filter(|s| !s.is_empty()) {
                                let _ = tx2.send(BackendMsg::StorageMsg(StorageAsyncResult::PickedScopePath(p)));
                                ctx.request_repaint();
                            }
                        });
                    }

                    // Aktif sekmeye göre tek Birincil Tarama CTA'sı
                    match state.storage_view.tab {
                        StorageTab::Tree => {
                            if state.storage_view.tree_scanning {
                                if small_action_btn(ui, t, "■ İptal Et", true).clicked() {
                                    if let Some(ref p) = state.storage_view.tree_progress {
                                        p.cancel.store(true, Ordering::Relaxed);
                                    }
                                }
                            } else if primary_action_btn(ui, t, &format!("{} Taramayı Başlat", icon(t, "search"))).clicked() {
                                start_tree_scan(state, ui.ctx().clone(), tx, state.storage_view.scope_path.clone());
                            }
                        }
                        StorageTab::Duplicates => {
                            if state.storage_view.dup_scanning {
                                if small_action_btn(ui, t, "■ İptal Et", true).clicked() {
                                    if let Some(ref p) = state.storage_view.dup_progress {
                                        p.cancel.store(true, Ordering::Relaxed);
                                    }
                                }
                            } else {
                                let min_b = DUP_MIN_SIZE_OPTIONS
                                    .get(state.storage_view.dup_min_size_idx)
                                    .map(|x| x.0)
                                    .unwrap_or(100 * 1024);
                                if primary_action_btn(ui, t, &format!("{} Yinelenenleri Tara", icon(t, "search"))).clicked() {
                                    start_dup_scan(state, ui.ctx().clone(), tx, state.storage_view.scope_path.clone(), min_b);
                                }
                            }
                        }
                        StorageTab::Cleanup => {
                            if state.storage_view.clean_scanning {
                                if small_action_btn(ui, t, "■ İptal Et", true).clicked() {
                                    if let Some(ref p) = state.storage_view.clean_progress {
                                        p.cancel.store(true, Ordering::Relaxed);
                                    }
                                }
                            } else if primary_action_btn(ui, t, &format!("{} Temizliği Tara", icon(t, "search"))).clicked() {
                                start_clean_scan(state, ui.ctx().clone(), tx, state.storage_view.scope_path.clone());
                            }
                        }
                        StorageTab::Disks => {}
                    }
                });

                ui.add_space(4.0);

                // Satır 2: Sakin Hızlı Konum Şeridi + İkincil Durum / Filtre
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    ui.label(RichText::new("Hızlı:").color(c.text_hint()).size(11.0));

                    if cur_scope != "/" {
                        if let Some(parent) = std::path::Path::new(&cur_scope).parent() {
                            let parent_str = parent.to_string_lossy().to_string();
                            let parent_clean = if parent_str.is_empty() { "/".to_string() } else { parent_str };
                            if quiet_chip_btn(ui, t, &format!("{} Üst", icon(t, "up")), false).clicked() {
                                state.storage_view.scope_path = parent_clean.clone();
                                state.storage_view.scope_edit_buf = parent_clean;
                                state.storage_view.tree_last_root = None;
                            }
                        }
                    }

                    let active_dir = state.active_pane_dir();
                    if quiet_chip_btn(ui, t, "Aktif", cur_scope == active_dir).on_hover_text(&active_dir).clicked() {
                        state.storage_view.scope_path = active_dir.clone();
                        state.storage_view.scope_edit_buf = active_dir;
                        state.storage_view.tree_last_root = None;
                    }

                    let home = std::env::var("HOME").unwrap_or_else(|_| "/home".to_string());
                    if quiet_chip_btn(ui, t, "Ev", cur_scope == home).on_hover_text(&home).clicked() {
                        state.storage_view.scope_path = home.clone();
                        state.storage_view.scope_edit_buf = home;
                        state.storage_view.tree_last_root = None;
                    }

                    if quiet_chip_btn(ui, t, "/", cur_scope == "/").clicked() {
                        state.storage_view.scope_path = "/".to_string();
                        state.storage_view.scope_edit_buf = "/".to_string();
                        state.storage_view.tree_last_root = None;
                    }

                    let drives = state.sidebar.drives.clone();
                    for d in drives.into_iter().take(4) {
                        if d.mount_point.is_empty() || d.mount_point == "/" {
                            continue;
                        }
                        let lbl = if d.name.trim().is_empty() {
                            d.mount_point.clone()
                        } else {
                            truncate(&d.name, 14)
                        };
                        if quiet_chip_btn(ui, t, &lbl, cur_scope == d.mount_point).on_hover_text(&d.mount_point).clicked() {
                            state.storage_view.scope_path = d.mount_point.clone();
                            state.storage_view.scope_edit_buf = d.mount_point;
                            state.storage_view.tree_last_root = None;
                        }
                    }
                });
                let _ = sp;
            });
        });
}

// ── Sekme 0: Windows Disk Yönetimi Tarzı Fiziksel Diskler & Araçlar ─────────────

fn spawn_refresh_disks(state: &mut AppState, ctx: Context, tx: &Sender<BackendMsg>) {
    state.storage_view.disks_loading = true;
    let tx = tx.clone();
    std::thread::spawn(move || {
        let disks = list_physical_disks_with_partitions();
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::DisksLoaded(disks)));
        ctx.request_repaint();
    });
}

fn spawn_disk_tool<F>(
    state: &mut AppState,
    ctx: Context,
    tx: &Sender<BackendMsg>,
    title: String,
    job: F,
) where
    F: FnOnce() -> (bool, String) + Send + 'static,
{
    state.storage_view.disk_busy = true;
    state.notify.info(format!("{} başlatıldı…", title));
    let tx = tx.clone();
    std::thread::spawn(move || {
        let (success, output) = job();
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::DiskActionDone {
            title,
            success,
            output,
        }));
        ctx.request_repaint();
    });
}

fn render_disks_tab(ui: &mut Ui, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    if !state.storage_view.disks_loaded_once && !state.storage_view.disks_loading {
        spawn_refresh_disks(state, ui.ctx().clone(), tx);
    }

    let full_w = (ui.available_width() - sp.md * 2.0).max(160.0);
    let card_inner_w = (full_w - 26.0).max(140.0);

    // ── Tek Birleşik Disk Araç Çubuğu ────────────────────────────────────────
    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        Frame::none()
            .fill(card_bg(t, false))
            .stroke(Stroke::new(1.0, c.border()))
            .rounding(Rounding::same(s.radius_md))
            .inner_margin(Margin::symmetric(10.0, 6.0))
            .show(ui, |ui| {
                ui.set_max_width(card_inner_w);
                ui.vertical(|ui| {
                    ui.set_width(card_inner_w);
                    ui.set_max_width(card_inner_w);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                        if small_action_btn(ui, t, &format!("{} Yenile", icon(t, "refresh")), false).clicked() {
                            spawn_refresh_disks(state, ui.ctx().clone(), tx);
                        }
                        if state.storage_view.disks_loading || state.storage_view.disk_busy {
                            ui.spinner();
                            ui.label(RichText::new("İşlem yürütülüyor…").color(c.accent()).size(11.0));
                        }
                        ui.label(RichText::new("|").color(c.border()).size(12.0));
                        render_health_legend(ui, t, true);
                        ui.label(RichText::new("|").color(c.border()).size(12.0));
                        ui.label(
                            RichText::new("ⓘ Sağ tık → Disk Araçları")
                                .color(c.text_hint())
                                .size(11.0),
                        )
                        .on_hover_text(
                            "Herhangi bir bölüm kutusuna veya satırına sağ tıklayarak (ya da seçip) Bağla, Analiz Et, Denetle (fsck/ntfsfix), Onar, SMART Testi, Veri Kurtarma ve Biçimlendir araçlarını açabilirsiniz.",
                        );
                    });
                });
            });
    });

    ui.add_space(sp.sm);

    let disks = state.storage_view.physical_disks.clone();
    if disks.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            Frame::none()
                .fill(card_bg(t, false))
                .stroke(Stroke::new(1.0, c.border()))
                .rounding(Rounding::same(s.radius_md))
                .inner_margin(Margin::same(16.0))
                .show(ui, |ui| {
                    if state.storage_view.disks_loading {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Fiziksel disk ve bölümler okunuyor (tarama başlatılmaz)…").color(c.text_secondary()));
                        });
                    } else {
                        ui.label(RichText::new("Gösterilecek fiziksel disk bulunamadı. 'Yenile' deneyin.").color(c.text_hint()));
                    }
                });
        });
        return;
    }

    let mut selected_part: Option<PartitionInfo> = None;

    for (disk_idx, disk) in disks.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            Frame::none()
                .fill(card_bg(t, false))
                .stroke(Stroke::new(1.0, c.border()))
                .rounding(Rounding::same(s.radius_md))
                .inner_margin(Margin::same(12.0))
                .show(ui, |ui| {
                    ui.set_max_width(card_inner_w);
                    ui.vertical(|ui| {
                        ui.set_width(card_inner_w);
                        ui.set_max_width(card_inner_w);
                        render_single_physical_disk_card(ui, t, state, tx, disk_idx, disk, &mut selected_part);
                    });
                });
        });
        ui.add_space(sp.sm);
    }

    // Seçili bölüm düzenli gruplu araç çubuğu
    if let Some(ref part) = selected_part {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            Frame::none()
                .fill(card_bg(t, false))
                .stroke(Stroke::new(1.0, c.accent_dim()))
                .rounding(Rounding::same(s.radius_md))
                .inner_margin(Margin::symmetric(12.0, 8.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(card_inner_w);
                        ui.set_max_width(card_inner_w);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                            ui.label(
                                RichText::new(format!("Seçili: {} ({})", part.display_name(), part.name))
                                    .color(c.accent())
                                    .strong()
                                    .size(t.typography.size_xs),
                            );
                            ui.label(RichText::new("|").color(c.border()).size(12.0));
                            if part.is_mounted() {
                                if small_action_btn(ui, t, "Aç", false).clicked() {
                                    state.panels.close_modal_or_canvas();
                                    state.navigate(part.mount_point.clone());
                                }
                                if small_action_btn(ui, t, "Alan Analizi", true).clicked() {
                                    state.storage_view.scope_path = part.mount_point.clone();
                                    state.storage_view.scope_edit_buf = part.mount_point.clone();
                                    state.storage_view.tab = StorageTab::Tree;
                                    start_tree_scan(state, ui.ctx().clone(), tx, part.mount_point.clone());
                                }
                            } else if !part.is_swap {
                                if small_action_btn(ui, t, "Bağla ve Aç", true).clicked() {
                                    let dev = part.to_block_device();
                                    crate::ui::sidebar::trigger_direct_mount_and_open(state, &dev, tx);
                                }
                            }
                            ui.label(RichText::new("|").color(c.border()).size(12.0));
                            if small_action_btn(ui, t, "Denetle", false).clicked() {
                                let d = part.device.clone();
                                let fs = part.fs_type.clone();
                                let mp = part.mount_point.clone();
                                spawn_disk_tool(state, ui.ctx().clone(), tx, format!("Denetim: {}", d), move || {
                                    check_or_repair_fs(&d, &fs, &mp, false, None)
                                });
                            }
                            if !part.is_system && small_action_btn(ui, t, "Onar", false).clicked() {
                                let d = part.device.clone();
                                let fs = part.fs_type.clone();
                                let mp = part.mount_point.clone();
                                spawn_disk_tool(state, ui.ctx().clone(), tx, format!("Onarım: {}", d), move || {
                                    check_or_repair_fs(&d, &fs, &mp, true, None)
                                });
                            }
                            if small_action_btn(ui, t, "Kurtarma", false).clicked() {
                                let d = part.device.clone();
                                let fs = part.fs_type.clone();
                                let mp = part.mount_point.clone();
                                spawn_disk_tool(state, ui.ctx().clone(), tx, format!("Veri Kurtarma: {}", d), move || {
                                    probe_recovery_tools(&d, &mp, &fs)
                                });
                            }
                            if !part.is_system && !part.is_swap && small_action_btn(ui, t, "Biçimlendir…", false).clicked() {
                                open_format_modal(state, part);
                            }
                        });
                    });
                });
        });
        ui.add_space(sp.sm);
    }

    // Araç Çıktı Konsolu (SMART / Denetim / Onarım / Kurtarma / Format sonucu)
    if let Some((title, success, output)) = state.storage_view.disk_action_output.clone() {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            let border_col = if success { c.success() } else { c.warning() };
            Frame::none()
                .fill(c.bg_crust())
                .stroke(Stroke::new(1.1, border_col))
                .rounding(Rounding::same(s.radius_md))
                .inner_margin(Margin::same(12.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(card_inner_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{} {}", if success { "✓" } else { "⚠" }, title))
                                    .color(border_col)
                                    .strong()
                                    .size(t.typography.size_sm),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if small_action_btn(ui, t, "✕ Kapat", false).clicked() {
                                    state.storage_view.disk_action_output = None;
                                }
                                if small_action_btn(ui, t, "Terminali Aç", false).clicked() {
                                    state.open_terminal(None);
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ScrollArea::vertical()
                            .id_salt("disk_tool_output_scroll")
                            .max_height(160.0)
                            .show(ui, |ui| {
                                let mut txt = output.clone();
                                ui.add(
                                    TextEdit::multiline(&mut txt)
                                        .font(FontId::new(11.5, FontFamily::Monospace))
                                        .text_color(c.text_primary())
                                        .desired_width(f32::INFINITY)
                                        .frame(false),
                                );
                            });
                    });
                });
        });
    }
}

fn open_format_modal(state: &mut AppState, part: &PartitionInfo) {
    let default_fs = match part.fs_type.to_lowercase().as_str() {
        "ntfs" | "ntfs-3g" => "ntfs",
        "exfat" => "exfat",
        "vfat" | "fat32" | "fat" => "fat32",
        "btrfs" => "btrfs",
        _ => "ext4",
    };
    state.storage_view.format_dialog = Some(StorageFormatDialogState {
        device: part.device.clone(),
        display_name: part.display_name(),
        current_fs: part.fs_type.clone(),
        mount_point: part.mount_point.clone(),
        target_fs: default_fs.to_string(),
        new_label: part.label.clone(),
        confirm_text: String::new(),
        password_buf: String::new(),
        show_password: false,
        error: None,
        busy: false,
    });
}

fn render_single_physical_disk_card(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    tx: &Sender<BackendMsg>,
    disk_idx: usize,
    disk: &PhysicalDiskInfo,
    selected_part: &mut Option<PartitionInfo>,
) {
    let c = &t.colors;
    let s = &t.shape;

    // Disk başlığı: Disk 0 · Model  (/dev/nvme0n1 · NVMe · GPT · 1.82 TB)  [SMART]
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
        let dev_ico = if disk.removable { icon(t, "usb") } else { icon(t, "drive") };
        let title_model = if disk.model.is_empty() { "Fiziksel Disk" } else { disk.model.as_str() };
        ui.label(
            RichText::new(format!("{} Disk {}: {}", dev_ico, disk_idx, title_model))
                .color(c.text_primary())
                .strong()
                .size(t.typography.size_sm),
        );
        let meta_parts: String = if disk.part_table.is_empty() {
            format!("{} · {} · {}", disk.device, disk.transport, human_size(disk.size_bytes))
        } else {
            format!("{} · {} · {} · {}", disk.device, disk.transport, disk.part_table, human_size(disk.size_bytes))
        };
        ui.label(
            RichText::new(meta_parts)
                .color(c.text_hint())
                .size(11.0)
                .family(FontFamily::Monospace),
        );

        if let Some(tel) = state.storage_view.smart_cache.get(&disk.device) {
            let tel_col = if !tel.health_passed {
                c.danger()
            } else if tel.temp_c.unwrap_or(0) >= 65 {
                c.warning()
            } else {
                c.success()
            };
            let tip = format!(
                "Model: {}\nSağlık: {}{}{}",
                if tel.model.is_empty() { title_model } else { tel.model.as_str() },
                if tel.health_passed { "İyi" } else { "Uyarı!" },
                tel.power_on_hours.map(|h| format!("\nÇalışma Saati: {} saat", h)).unwrap_or_default(),
                tel.remaining_life_pct().map(|l| format!("\nTahmini SSD Ömrü: %{}", l)).unwrap_or_default(),
            );
            Frame::none()
                .fill(Color32::from_rgba_unmultiplied(tel_col.r(), tel_col.g(), tel_col.b(), 26))
                .stroke(Stroke::new(0.9_f32, tel_col))
                .rounding(Rounding::same(s.radius_sm))
                .inner_margin(Margin::symmetric(6.0, 2.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(tel.badge_text()).color(tel_col).size(10.5).strong());
                })
                .response
                .on_hover_text(tip);
        }

        let smart_busy = state.storage_view.smart_loading_disk.as_deref() == Some(disk.device.as_str());
        if quiet_chip_btn(ui, t, if smart_busy { "⏳ SMART…" } else { "❤ SMART" }, smart_busy)
            .on_hover_text(format!("{} üzerinde SMART sağlık, sıcaklık ve ömür bilgisini çek (isteğe bağlı)", disk.device))
            .clicked()
        {
            spawn_smart_probe(state, ui.ctx().clone(), tx, disk.device.clone());
        }

        if disk.removable {
            if quiet_chip_btn(ui, t, "💿 ISO Yaz", false)
                .on_hover_text(format!("{} çıkarılabilir USB sürücüsüne .iso / .img yaz", disk.device))
                .clicked()
            {
                open_iso_writer_modal(state, String::new(), disk.device.clone());
            }
        }
    });

    ui.add_space(6.0);

    // Windows Disk Yönetimi Orantılı Bölüm Şeridi
    let bar_w = ui.available_width().max(120.0);
    let has_unalloc = disk.unallocated_bytes > 64 * 1024 * 1024;
    let mut seg_weights: Vec<f32> = disk
        .partitions
        .iter()
        .map(|p| ((p.size_bytes as f64 / disk.size_bytes.max(1) as f64) as f32).max(0.08))
        .collect();
    if has_unalloc {
        seg_weights.push(((disk.unallocated_bytes as f64 / disk.size_bytes.max(1) as f64) as f32).max(0.08));
    }
    let w_sum: f32 = seg_weights.iter().sum::<f32>().max(0.01);
    let total_segs = seg_weights.len().max(1);
    let usable_w = (bar_w - ((total_segs.saturating_sub(1)) as f32 * 4.0)).max(40.0);
    let min_seg_w = (36.0_f32).min(usable_w / total_segs as f32);
    let flex_w = (usable_w - min_seg_w * total_segs as f32).max(0.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (p_idx, part) in disk.partitions.iter().enumerate() {
            let tile_w = min_seg_w + (seg_weights[p_idx] / w_sum) * flex_w;
            let is_sel = state.storage_view.selected_partition.as_deref() == Some(part.device.as_str());
            if is_sel {
                *selected_part = Some(part.clone());
            }

            let health_col = semantic_health_color(t, part.used_pct, 0.72, 0.88, false);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(tile_w, 56.0), Sense::click());
            if ui.is_rect_visible(rect) {
                let fill = Color32::from_rgba_unmultiplied(
                    health_col.r(),
                    health_col.g(),
                    health_col.b(),
                    if is_sel || resp.hovered() { 46 } else { 24 },
                );
                ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), fill);
                ui.painter().rect_stroke(
                    rect,
                    Rounding::same(s.radius_sm),
                    Stroke::new(if is_sel { 2.0 } else { 1.0 }, if is_sel { c.accent() } else { health_col }),
                );

                // Alt doluluk metre çizgisi (tema semantik sağlık rengi)
                let meter_h = 5.0_f32;
                let meter_bg = Rect::from_min_max(
                    Pos2::new(rect.left() + 2.0, rect.bottom() - meter_h - 2.0),
                    Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
                );
                ui.painter().rect_filled(meter_bg, Rounding::same(2.0), c.bg_crust());
                let fill_frac = if part.is_mounted() { part.used_pct.clamp(0.04, 1.0) } else { 0.14 };
                let meter_fg = Rect::from_min_size(meter_bg.min, Vec2::new(meter_bg.width() * fill_frac, meter_h));
                ui.painter().rect_filled(meter_fg, Rounding::same(2.0), health_col);

                if tile_w >= 64.0 {
                    let max_ch = ((tile_w - 10.0) / 6.8).floor().max(4.0) as usize;
                    ui.painter().text(
                        rect.min + Vec2::new(6.0, 7.0),
                        Align2::LEFT_TOP,
                        truncate(&part.display_name(), max_ch),
                        FontId::new(11.5, FontFamily::Proportional),
                        c.text_primary(),
                    );
                    let meta_str = if part.is_mounted() {
                        format!("{} · {} ({:.0}%)", part.fs_type.to_uppercase(), human_size(part.size_bytes), part.used_pct * 100.0)
                    } else if part.is_swap {
                        format!("SWAP · {}", human_size(part.size_bytes))
                    } else {
                        format!("{} · {}", if part.fs_type.is_empty() { "RAW" } else { &part.fs_type }, human_size(part.size_bytes))
                    };
                    ui.painter().text(
                        rect.min + Vec2::new(6.0, 24.0),
                        Align2::LEFT_TOP,
                        truncate(&meta_str, max_ch),
                        FontId::new(10.0, FontFamily::Monospace),
                        c.text_secondary(),
                    );
                }
            }

            if resp.clicked() {
                state.storage_view.selected_partition = Some(part.device.clone());
                *selected_part = Some(part.clone());
            }
            if resp.double_clicked() {
                if part.is_mounted() {
                    state.panels.close_modal_or_canvas();
                    state.navigate(part.mount_point.clone());
                } else if !part.is_swap {
                    let dev = part.to_block_device();
                    crate::ui::sidebar::trigger_direct_mount_and_open(state, &dev, tx);
                }
            }
            let hover_txt = format!(
                "{} ({})\nTür: {} · Boyut: {}\nBağlama: {}\nKullanım: {} / {} ({:.1}%)",
                part.display_name(),
                part.device,
                if part.fs_type.is_empty() { "RAW" } else { &part.fs_type },
                human_size(part.size_bytes),
                if part.is_mounted() { &part.mount_point } else if part.is_swap { "Swap" } else { "Bağlı değil" },
                human_size(part.used_bytes),
                human_size(part.size_bytes),
                part.used_pct * 100.0
            );
            resp.clone().on_hover_text(hover_txt);
            resp.context_menu(|ui| {
                render_partition_context_menu(ui, t, state, tx, disk, part);
            });
        }

        if has_unalloc {
            let unalloc_w = min_seg_w + (seg_weights[disk.partitions.len()] / w_sum) * flex_w;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(unalloc_w, 56.0), Sense::click());
            if ui.is_rect_visible(rect) {
                ui.painter().rect_filled(
                    rect,
                    Rounding::same(s.radius_sm),
                    if resp.hovered() { c.bg_surface0() } else { c.bg_crust() },
                );
                ui.painter().rect_stroke(
                    rect,
                    Rounding::same(s.radius_sm),
                    Stroke::new(1.0_f32, if resp.hovered() { c.accent() } else { c.border() }),
                );
                if unalloc_w >= 62.0 {
                    ui.painter().text(
                        rect.center() - Vec2::new(0.0, 6.0),
                        Align2::CENTER_CENTER,
                        "Ayrılmamış",
                        FontId::new(10.5, FontFamily::Proportional),
                        if resp.hovered() { c.accent() } else { c.text_hint() },
                    );
                    ui.painter().text(
                        rect.center() + Vec2::new(0.0, 8.0),
                        Align2::CENTER_CENTER,
                        human_size(disk.unallocated_bytes),
                        FontId::new(10.0, FontFamily::Monospace),
                        c.text_hint(),
                    );
                }
            }
            if resp.double_clicked() {
                open_create_partition_modal(state, disk);
            }
            let tip = format!(
                "Ayrılmamış alan: {}\nSağ tık veya çift tık → Yeni Bölüm Oluştur",
                human_size(disk.unallocated_bytes)
            );
            resp.clone().on_hover_text(tip);
            resp.context_menu(|ui| {
                ui.set_min_width(210.0 * (t.context_menu.item_height / 28.0).clamp(0.75, 1.35));
                if storage_ctx_item(ui, t, "➕ Yeni Bölüm Oluştur…", t.colors.text_primary(), true).clicked() {
                    open_create_partition_modal(state, disk);
                    ui.close_menu();
                }
                if disk.removable && storage_ctx_item(ui, t, "💿 Bu USB Sürücüye ISO Yaz…", t.colors.text_primary(), true).clicked() {
                    open_iso_writer_modal(state, String::new(), disk.device.clone());
                    ui.close_menu();
                }
            });
        }
    });

    ui.add_space(6.0);

    // Tablo başlığı
    let (hdr_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    if ui.is_rect_visible(hdr_rect) {
        ui.painter().text(
            Pos2::new(hdr_rect.left() + 20.0, hdr_rect.center().y),
            Align2::LEFT_CENTER,
            "Bölüm",
            FontId::new(10.5, FontFamily::Proportional),
            c.text_hint(),
        );
        ui.painter().text(
            Pos2::new(hdr_rect.right() - 8.0, hdr_rect.center().y),
            Align2::RIGHT_CENTER,
            "Tür · Kullanım · Bağlama",
            FontId::new(10.5, FontFamily::Proportional),
            c.text_hint(),
        );
        ui.painter().hline(hdr_rect.left()..=hdr_rect.right(), hdr_rect.bottom(), Stroke::new(0.8, c.border()));
    }

    // Bölümler alt tablo satırları (net okuma & kolay sağ tık)
    for part in &disk.partitions {
        let is_sel = state.storage_view.selected_partition.as_deref() == Some(part.device.as_str());
        let health_col = semantic_health_color(t, part.used_pct, 0.72, 0.88, false);
        let (row_rect, row_resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::click());
        if ui.is_rect_visible(row_rect) {
            if is_sel || row_resp.hovered() {
                ui.painter().rect_filled(
                    row_rect,
                    Rounding::same(s.radius_sm),
                    if is_sel { c.bg_surface2() } else { c.bg_surface1() },
                );
            }
            let left_max = if row_rect.width() < 420.0 { 12 } else { 22 };
            let mp_max = if row_rect.width() < 420.0 { 12 } else { 26 };
            ui.painter().circle_filled(Pos2::new(row_rect.left() + 10.0, row_rect.center().y), 4.0, health_col);
            ui.painter().text(
                Pos2::new(row_rect.left() + 20.0, row_rect.center().y),
                Align2::LEFT_CENTER,
                if row_rect.width() < 420.0 {
                    truncate(&part.display_name(), left_max)
                } else {
                    format!("{}  ({})", truncate(&part.display_name(), left_max), part.name)
                },
                FontId::new(11.5, FontFamily::Proportional),
                c.text_primary(),
            );
            let fs_badge = if part.fs_type.is_empty() { "RAW".into() } else { part.fs_type.to_uppercase() };
            let auto_note = if !part.uuid.is_empty() && state.storage_view.fstab_auto_uuids.contains(&part.uuid) {
                " · Oto-Bağla"
            } else {
                ""
            };
            let status_txt = if part.is_mounted() {
                if row_rect.width() < 420.0 {
                    format!("{} · {}{}", human_size(part.size_bytes), truncate(&part.mount_point, mp_max), auto_note)
                } else {
                    format!("{} · {} / {} · {}{}", fs_badge, human_size(part.used_bytes), human_size(part.size_bytes), truncate(&part.mount_point, mp_max), auto_note)
                }
            } else if part.is_swap {
                format!("SWAP · {}", human_size(part.size_bytes))
            } else if row_rect.width() < 420.0 {
                format!("{} · {}{}", fs_badge, human_size(part.size_bytes), auto_note)
            } else {
                format!("{} · {} · Bağlı Değil{}", fs_badge, human_size(part.size_bytes), auto_note)
            };
            ui.painter().text(
                Pos2::new(row_rect.right() - 8.0, row_rect.center().y),
                Align2::RIGHT_CENTER,
                status_txt,
                FontId::new(11.0, FontFamily::Monospace),
                if part.is_system { c.warning() } else { c.text_secondary() },
            );
        }
        if row_resp.clicked() {
            state.storage_view.selected_partition = Some(part.device.clone());
            *selected_part = Some(part.clone());
        }
        if row_resp.double_clicked() && part.is_mounted() {
            state.panels.close_modal_or_canvas();
            state.navigate(part.mount_point.clone());
        }
        row_resp.context_menu(|ui| {
            render_partition_context_menu(ui, t, state, tx, disk, part);
        });
    }
}

fn storage_ctx_item(ui: &mut Ui, t: &AexTheme, label: &str, text_col: Color32, enabled: bool) -> Response {
    let c = &t.colors;
    let s = &t.shape;
    let cm_scale = (t.context_menu.item_height / 28.0).clamp(0.75, 1.35);
    let h = (21.5 * cm_scale).clamp(16.0, 32.0);
    let w = ui.available_width().max(160.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), sense);
    if ui.is_rect_visible(rect) {
        if enabled && resp.hovered() {
            ui.painter().rect_filled(rect, Rounding::same(s.radius_sm), c.bg_surface1());
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let fg = if enabled { text_col } else { c.text_disabled() };
        let font_sz = (t.typography.size_xs * cm_scale).clamp(9.0, 14.5);
        ui.painter().text(
            Pos2::new(rect.min.x + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::new(font_sz, FontFamily::Proportional),
            fg,
        );
    }
    resp
}

fn render_partition_context_menu(
    ui: &mut Ui,
    t: &AexTheme,
    state: &mut AppState,
    tx: &Sender<BackendMsg>,
    disk: &PhysicalDiskInfo,
    part: &PartitionInfo,
) {
    let ctx = ui.ctx().clone();
    let cm_scale = (t.context_menu.item_height / 28.0).clamp(0.75, 1.35);
    ui.set_min_width((225.0 * cm_scale).clamp(170.0, 320.0));
    let fg = t.colors.text_primary();

    if part.is_mounted() {
        if storage_ctx_item(ui, t, "📂 Klasörde Aç", fg, true).clicked() {
            state.panels.close_modal_or_canvas();
            state.navigate(part.mount_point.clone());
            ui.close_menu();
        }
        if !part.is_system && storage_ctx_item(ui, t, "⏏ Güvenli Ayır (Unmount)", fg, true).clicked() {
            let dev_path = part.device.clone();
            let tx2 = tx.clone();
            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
                match rt.block_on(crate::backend::mounts::unmount_device(dev_path.clone())) {
                    Ok(m) => { tx2.send(BackendMsg::UnmountDone { success: true, message: m, target: dev_path }).ok(); }
                    Err(e) => { tx2.send(BackendMsg::UnmountDone { success: false, message: e, target: dev_path }).ok(); }
                }
            });
            state.storage_view.disks_loaded_once = false;
            ui.close_menu();
        }
        ui.separator();
        if storage_ctx_item(ui, t, "📊 Bu Bölümü Analiz Et (Treemap)", fg, true).clicked() {
            state.storage_view.scope_path = part.mount_point.clone();
            state.storage_view.scope_edit_buf = part.mount_point.clone();
            state.storage_view.tab = StorageTab::Tree;
            start_tree_scan(state, ctx.clone(), tx, part.mount_point.clone());
            ui.close_menu();
        }
        if storage_ctx_item(ui, t, "📑 Bu Bölümde Yinelenenleri Bul", fg, true).clicked() {
            state.storage_view.scope_path = part.mount_point.clone();
            state.storage_view.scope_edit_buf = part.mount_point.clone();
            state.storage_view.tab = StorageTab::Duplicates;
            start_dup_scan(state, ctx.clone(), tx, part.mount_point.clone(), 100 * 1024);
            ui.close_menu();
        }
    } else if !part.is_swap {
        if storage_ctx_item(ui, t, "⏏ Doğrudan Bağla ve Aç", fg, true).clicked() {
            let dev = part.to_block_device();
            crate::ui::sidebar::trigger_direct_mount_and_open(state, &dev, tx);
            state.storage_view.disks_loaded_once = false;
            ui.close_menu();
        }
    }

    if !part.is_system && !part.is_swap && !part.uuid.is_empty() {
        let is_auto = state.storage_view.fstab_auto_uuids.contains(&part.uuid);
        let lbl = if is_auto {
            "✓ Oto-Bağla Aktif (fstab'dan Kaldır)"
        } else {
            "⚡ Açılışta Otomatik Bağla (fstab · nofail)"
        };
        if storage_ctx_item(ui, t, lbl, if is_auto { t.colors.accent() } else { fg }, true).clicked() {
            spawn_fstab_toggle(state, ctx.clone(), tx, part, !is_auto);
            ui.close_menu();
        }
    }

    if part.fs_type.eq_ignore_ascii_case("btrfs") && part.is_mounted() {
        if storage_ctx_item(ui, t, "🌿 Btrfs Alt Birimler & Snapshotlar…", fg, true).clicked() {
            open_btrfs_manager(state, ctx.clone(), tx, part);
            ui.close_menu();
        }
    }

    ui.separator();
    if storage_ctx_item(ui, t, "🩺 Dosya Sistemi Denetle (Salt-Okunur)", fg, true).clicked() {
        let d = part.device.clone();
        let fs = part.fs_type.clone();
        let mp = part.mount_point.clone();
        spawn_disk_tool(state, ctx.clone(), tx, format!("Denetim: {}", d), move || {
            check_or_repair_fs(&d, &fs, &mp, false, None)
        });
        ui.close_menu();
    }
    if storage_ctx_item(ui, t, "🛠 Onar (ntfsfix -d / fsck -p)", fg, !part.is_system).clicked() {
        let d = part.device.clone();
        let fs = part.fs_type.clone();
        let mp = part.mount_point.clone();
        spawn_disk_tool(state, ctx.clone(), tx, format!("Onarım: {}", d), move || {
            check_or_repair_fs(&d, &fs, &mp, true, None)
        });
        ui.close_menu();
    }
    if storage_ctx_item(ui, t, "❤ SMART Sağlık & Sıcaklık Testi", fg, true).clicked() {
        spawn_smart_probe(state, ctx.clone(), tx, disk.device.clone());
        ui.close_menu();
    }
    if storage_ctx_item(ui, t, "🛡 Veri Kurtarma Araçları (TestDisk / PhotoRec)", fg, true).clicked() {
        let d = part.device.clone();
        let fs = part.fs_type.clone();
        let mp = part.mount_point.clone();
        spawn_disk_tool(state, ctx.clone(), tx, format!("Veri Kurtarma: {}", d), move || {
            probe_recovery_tools(&d, &mp, &fs)
        });
        ui.close_menu();
    }

    if disk.removable && storage_ctx_item(ui, t, "💿 Bu USB Sürücüye ISO Yaz…", fg, true).clicked() {
        open_iso_writer_modal(state, String::new(), disk.device.clone());
        ui.close_menu();
    }

    let bdev = part.to_block_device();
    if bdev.can_rename_label() && storage_ctx_item(ui, t, "✏ Bölüm Adını Değiştir (Rename)", fg, true).clicked() {
        state.disk_rename_dialog = Some(crate::state::DiskRenameDialogState {
            device: bdev.device.clone(),
            fs_type: bdev.fs_type.clone(),
            current_name: bdev.friendly_name(),
            input_label: bdev.label.clone(),
            is_mounted: bdev.is_mounted,
            password_buf: String::new(),
            needs_password: !bdev.fs_type.is_empty(),
            error: None,
            busy: false,
        });
        ui.close_menu();
    }
    if storage_ctx_item(ui, t, "ℹ Özellikler (Properties)", fg, true).clicked() {
        state.disk_properties_dialog = Some(bdev);
        ui.close_menu();
    }

    ui.separator();
    let resize_fs_ok = matches!(part.fs_type.to_lowercase().as_str(), "ext4" | "ext3" | "ext2" | "ntfs" | "btrfs");
    let resize_enabled = !part.is_system && !part.is_swap && resize_fs_ok;
    if storage_ctx_item(ui, t, "↔ Bölümü Yeniden Boyutlandır…", fg, resize_enabled)
        .on_disabled_hover_text("Sistem dışı ext4/ntfs/btrfs bölümlerde kullanılabilir.")
        .clicked()
    {
        open_resize_partition_modal(state, disk, part);
        ui.close_menu();
    }

    let fmt_enabled = !part.is_system && !part.is_swap;
    if storage_ctx_item(ui, t, "⚠ Bölümü Biçimlendir (Format)…", t.colors.danger(), fmt_enabled).clicked() {
        open_format_modal(state, part);
        ui.close_menu();
    }
}

fn render_format_dialog(ctx: &Context, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let Some(mut dlg) = state.storage_view.format_dialog.clone() else { return; };
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let anim = anim_modal_progress(ctx);
    let screen = ctx.screen_rect();
    let backdrop = egui::Area::new(Id::new("storage_format_backdrop"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, Rounding::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, (145.0 * anim) as u8));
            resp
        });
    if backdrop.inner.clicked() && !dlg.busy {
        state.storage_view.format_dialog = None;
        return;
    }

    let mut close_now = false;
    let win_w = 460.0_f32.min(screen.width() - 32.0);
    egui::Window::new("storage_format_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(win_w, 0.0))
        .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, (1.0 - anim) * 14.0))
        .order(egui::Order::Foreground)
        .frame(
            Frame::window(&ctx.style())
                .fill(c.bg_mantle())
                .stroke(Stroke::new(1.3, c.danger()))
                .rounding(Rounding::same(s.radius_lg))
                .inner_margin(Margin::same(sp.lg)),
        )
        .show(ctx, |ui| {
            ui.label(RichText::new("⚠ Bölümü Biçimlendir (KALICI VERİ SİLİNİR)").color(c.danger()).strong().size(t.typography.size_base));
            ui.add_space(4.0);
            ui.label(RichText::new(format!("{} ({}) — Mevcut: {}", dlg.display_name, dlg.device, dlg.current_fs)).color(c.text_primary()).size(t.typography.size_sm));
            ui.add_space(sp.sm);

            ui.label(RichText::new("Hedef Dosya Sistemi:").color(c.text_secondary()).size(t.typography.size_xs));
            ui.horizontal_wrapped(|ui| {
                for fs in ["ext4", "btrfs", "exfat", "fat32", "ntfs"] {
                    if small_action_btn(ui, t, &fs.to_uppercase(), dlg.target_fs == fs).clicked() {
                        dlg.target_fs = fs.to_string();
                    }
                }
            });
            ui.add_space(sp.xs);
            ui.label(RichText::new("Yeni Bölüm Etiketi (opsiyonel):").color(c.text_secondary()).size(t.typography.size_xs));
            ui.add_sized(Vec2::new(ui.available_width(), 24.0), TextEdit::singleline(&mut dlg.new_label).hint_text("Disk etiketi…"));
            ui.add_space(sp.xs);
            ui.label(RichText::new("Onay için kutuya büyük harfle FORMAT yazın:").color(c.warning()).strong().size(t.typography.size_xs));
            ui.add_sized(Vec2::new(ui.available_width(), 24.0), TextEdit::singleline(&mut dlg.confirm_text).hint_text("FORMAT"));
            if crate::backend::fs_ops::get_root_password().is_none() {
                ui.add_space(sp.xs);
                ui.label(RichText::new("Yönetici (sudo) Şifresi (pkexec yoksa):").color(c.text_secondary()).size(t.typography.size_xs));
                ui.add_sized(Vec2::new(ui.available_width(), 24.0), TextEdit::singleline(&mut dlg.password_buf).password(!dlg.show_password).hint_text("sudo şifresi…"));
            }
            if let Some(ref err) = dlg.error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).color(c.danger()).size(t.typography.size_xs));
            }
            ui.add_space(sp.md);
            ui.horizontal(|ui| {
                let confirmed = dlg.confirm_text.trim() == "FORMAT" && !dlg.busy;
                if ui.add_enabled(confirmed, Button::new(RichText::new(if dlg.busy { "Biçimlendiriliyor…" } else { "⚠ Biçimlendir" }).color(Color32::WHITE)).fill(if confirmed { c.danger() } else { c.bg_surface1() })).clicked() {
                    dlg.busy = true;
                    dlg.error = None;
                    let d = dlg.device.clone();
                    let fs = dlg.target_fs.clone();
                    let lbl = dlg.new_label.clone();
                    let mp = dlg.mount_point.clone();
                    let conf = dlg.confirm_text.clone();
                    let pw = if dlg.password_buf.is_empty() { None } else { Some(dlg.password_buf.clone()) };
                    let ctx2 = ctx.clone();
                    spawn_disk_tool(state, ctx2, tx, format!("Format: {} ({})", d, fs), move || {
                        format_partition(&d, &fs, &lbl, &mp, &conf, pw.as_deref())
                    });
                }
                if ui.add_enabled(!dlg.busy, Button::new("İptal")).clicked() {
                    close_now = true;
                }
            });
        });

    if close_now {
        state.storage_view.format_dialog = None;
    } else {
        state.storage_view.format_dialog = Some(dlg);
    }
}

fn render_btrfs_dialog(ctx: &Context, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let Some(mut dlg) = state.storage_view.btrfs_dialog.clone() else { return; };
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let anim = anim_modal_progress(ctx);
    let backdrop = render_storage_modal_backdrop(ctx, "storage_btrfs_backdrop", anim);
    if backdrop.clicked() && !dlg.busy {
        state.storage_view.btrfs_dialog = None;
        return;
    }

    let mut close_now = false;
    let mut open_snap_dir: Option<String> = None;
    let screen = ctx.screen_rect();
    let win_w = 560.0_f32.min(screen.width() - 32.0);
    egui::Window::new("storage_btrfs_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(win_w, 0.0))
        .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, (1.0 - anim) * 14.0))
        .order(egui::Order::Foreground)
        .frame(
            Frame::window(&ctx.style())
                .fill(c.bg_mantle())
                .stroke(Stroke::new(1.2_f32, c.accent()))
                .rounding(Rounding::same(s.radius_lg))
                .inner_margin(Margin::same(sp.lg)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("🌿 Btrfs Alt Birimler & Snapshot Yönetimi")
                        .color(c.accent())
                        .strong()
                        .size(t.typography.size_base),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled(!dlg.busy, Button::new("✕")).clicked() {
                        close_now = true;
                    }
                    if ui.add_enabled(!dlg.busy, Button::new("↻ Yenile")).clicked() {
                        dlg.busy = true;
                        dlg.error = None;
                        let dev = dlg.device.clone();
                        let mp = dlg.mount_point.clone();
                        let pw = if dlg.password_buf.is_empty() { None } else { Some(dlg.password_buf.clone()) };
                        let tx2 = tx.clone();
                        let ctx2 = ctx.clone();
                        std::thread::spawn(move || {
                            match list_btrfs_subvolumes(&mp, pw.as_deref()) {
                                Ok(subvols) => {
                                    let _ = tx2.send(BackendMsg::StorageMsg(StorageAsyncResult::BtrfsSubvolsLoaded {
                                        device: dev,
                                        mount_point: mp,
                                        subvols,
                                        error: None,
                                    }));
                                }
                                Err(err) => {
                                    let _ = tx2.send(BackendMsg::StorageMsg(StorageAsyncResult::BtrfsSubvolsLoaded {
                                        device: dev,
                                        mount_point: mp,
                                        subvols: Vec::new(),
                                        error: Some(err),
                                    }));
                                }
                            }
                            ctx2.request_repaint();
                        });
                    }
                });
            });
            ui.label(
                RichText::new(format!("{} → Bağlama: {}", dlg.device, dlg.mount_point))
                    .color(c.text_secondary())
                    .size(t.typography.size_xs)
                    .family(FontFamily::Monospace),
            );
            ui.add_space(sp.sm);

            ui.horizontal(|ui| {
                let sw = (ui.available_width() - 165.0).max(120.0);
                ui.add_sized(
                    Vec2::new(sw, 24.0),
                    TextEdit::singleline(&mut dlg.snapshot_name_buf).hint_text("snapshot_adi…"),
                );
                let can_snap = !dlg.busy && !dlg.snapshot_name_buf.trim().is_empty();
                if ui
                    .add_enabled(
                        can_snap,
                        Button::new(RichText::new("📸 Salt-Okunur Snapshot Al").color(Color32::WHITE).size(t.typography.size_xs))
                            .fill(if can_snap { c.accent() } else { c.bg_surface1() }),
                    )
                    .clicked()
                {
                    dlg.busy = true;
                    dlg.error = None;
                    let mp = dlg.mount_point.clone();
                    let name = dlg.snapshot_name_buf.clone();
                    let pw = if dlg.password_buf.is_empty() { None } else { Some(dlg.password_buf.clone()) };
                    let tx2 = tx.clone();
                    let ctx2 = ctx.clone();
                    std::thread::spawn(move || {
                        let (success, message) = match create_btrfs_readonly_snapshot(&mp, &name, pw.as_deref()) {
                            Ok(dest) => (true, format!("✓ Salt-okunur snapshot oluşturuldu: {}", dest)),
                            Err(e) => (false, e),
                        };
                        let refreshed = list_btrfs_subvolumes(&mp, pw.as_deref()).ok();
                        let _ = tx2.send(BackendMsg::StorageMsg(StorageAsyncResult::BtrfsActionDone {
                            mount_point: mp,
                            success,
                            message,
                            refreshed,
                        }));
                        ctx2.request_repaint();
                    });
                }
            });

            if dlg.needs_password && crate::backend::fs_ops::get_root_password().is_none() {
                ui.add_space(sp.xs);
                ui.add_sized(
                    Vec2::new(ui.available_width(), 24.0),
                    TextEdit::singleline(&mut dlg.password_buf).password(true).hint_text("Yönetici (sudo) şifresi (gerekirse)…"),
                );
            }
            if let Some(ref info) = dlg.info {
                ui.add_space(4.0);
                ui.label(RichText::new(info).color(c.info()).size(t.typography.size_xs));
            }
            if let Some(ref err) = dlg.error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).color(c.danger()).size(t.typography.size_xs));
            }

            ui.add_space(sp.sm);
            ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                if dlg.subvols.is_empty() {
                    ui.label(RichText::new(if dlg.busy { "Alt birimler yükleniyor…" } else { "Listelenen alt birim yok." }).color(c.text_hint()).size(t.typography.size_xs));
                } else {
                    for sv in &dlg.subvols {
                        Frame::none()
                            .fill(c.bg_surface0())
                            .stroke(Stroke::new(0.8_f32, c.border()))
                            .rounding(Rounding::same(s.radius_sm))
                            .inner_margin(Margin::symmetric(8.0, 5.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let badge = if sv.is_snapshot { "📸 SNAP" } else { "📁 SUBVOL" };
                                    ui.label(RichText::new(badge).size(10.0).color(if sv.is_snapshot { c.accent() } else { c.text_hint() }).strong());
                                    ui.label(
                                        RichText::new(format!("{} (ID {})", sv.path, sv.id))
                                            .size(t.typography.size_xs)
                                            .color(c.text_primary())
                                            .family(FontFamily::Monospace),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if sv.is_snapshot && ui.add_enabled(!dlg.busy, Button::new(RichText::new("Sil").color(c.danger()).size(10.5))).clicked() {
                                            dlg.busy = true;
                                            dlg.error = None;
                                            let mp = dlg.mount_point.clone();
                                            let spath = sv.path.clone();
                                            let pw = if dlg.password_buf.is_empty() { None } else { Some(dlg.password_buf.clone()) };
                                            let tx2 = tx.clone();
                                            let ctx2 = ctx.clone();
                                            std::thread::spawn(move || {
                                                let (success, message) = match delete_btrfs_snapshot(&mp, &spath, pw.as_deref()) {
                                                    Ok(full) => (true, format!("✓ Snapshot silindi: {}", full)),
                                                    Err(e) => (false, e),
                                                };
                                                let refreshed = list_btrfs_subvolumes(&mp, pw.as_deref()).ok();
                                                let _ = tx2.send(BackendMsg::StorageMsg(StorageAsyncResult::BtrfsActionDone {
                                                    mount_point: mp,
                                                    success,
                                                    message,
                                                    refreshed,
                                                }));
                                                ctx2.request_repaint();
                                            });
                                        }
                                        let candidate_dir = format!("{}/{}", dlg.mount_point.trim_end_matches('/'), sv.path.trim_start_matches('/'));
                                        if std::path::Path::new(&candidate_dir).exists() && ui.button(RichText::new("📂 Aç").size(10.5)).clicked() {
                                            open_snap_dir = Some(candidate_dir);
                                        }
                                    });
                                });
                            });
                        ui.add_space(3.0);
                    }
                }
            });
        });

    if let Some(dir_path) = open_snap_dir {
        state.storage_view.btrfs_dialog = None;
        state.panels.close_modal_or_canvas();
        state.navigate(dir_path);
        return;
    }

    if close_now {
        state.storage_view.btrfs_dialog = None;
    } else {
        state.storage_view.btrfs_dialog = Some(dlg);
    }
}

fn open_create_partition_modal(state: &mut AppState, disk: &PhysicalDiskInfo) {
    let unalloc_mb = (disk.unallocated_bytes / (1024 * 1024)).max(64);
    state.storage_view.partition_op_dialog = Some(PartitionOpDialogState {
        kind: PartitionOpKind::CreateUnallocated,
        disk_device: disk.device.clone(),
        disk_size_bytes: disk.size_bytes,
        part_device: String::new(),
        part_number: 0,
        part_start_mb: 0,
        current_size_mb: unalloc_mb,
        max_available_mb: unalloc_mb,
        target_size_mb: unalloc_mb,
        fs_type: "ext4".into(),
        label: String::new(),
        mount_point: String::new(),
        confirm_buf: String::new(),
        password_buf: String::new(),
        needs_password: crate::backend::fs_ops::get_root_password().is_none(),
        error: None,
        busy: false,
    });
}

fn open_resize_partition_modal(state: &mut AppState, disk: &PhysicalDiskInfo, part: &PartitionInfo) {
    let cur_mb = (part.size_bytes / (1024 * 1024)).max(64);
    let extra_mb = disk.unallocated_bytes / (1024 * 1024);
    let max_mb = cur_mb.saturating_add(extra_mb).max(cur_mb);
    state.storage_view.partition_op_dialog = Some(PartitionOpDialogState {
        kind: PartitionOpKind::ResizePartition,
        disk_device: disk.device.clone(),
        disk_size_bytes: disk.size_bytes,
        part_device: part.device.clone(),
        part_number: crate::backend::disk_tools::parse_partition_number(&part.device).unwrap_or(0),
        part_start_mb: 0,
        current_size_mb: cur_mb,
        max_available_mb: max_mb,
        target_size_mb: cur_mb,
        fs_type: part.fs_type.clone(),
        label: part.label.clone(),
        mount_point: part.mount_point.clone(),
        confirm_buf: String::new(),
        password_buf: String::new(),
        needs_password: crate::backend::fs_ops::get_root_password().is_none(),
        error: None,
        busy: false,
    });
}

fn render_partition_op_dialog(ctx: &Context, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let Some(mut dlg) = state.storage_view.partition_op_dialog.clone() else { return; };
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let anim = anim_modal_progress(ctx);
    let backdrop = render_storage_modal_backdrop(ctx, "storage_part_op_backdrop", anim);
    if backdrop.clicked() && !dlg.busy {
        state.storage_view.partition_op_dialog = None;
        return;
    }

    let is_create = dlg.kind == PartitionOpKind::CreateUnallocated;
    let mut close_now = false;
    let screen = ctx.screen_rect();
    let win_w = 470.0_f32.min(screen.width() - 32.0);
    egui::Window::new("storage_part_op_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(win_w, 0.0))
        .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, (1.0 - anim) * 14.0))
        .order(egui::Order::Foreground)
        .frame(
            Frame::window(&ctx.style())
                .fill(c.bg_mantle())
                .stroke(Stroke::new(1.3_f32, c.warning()))
                .rounding(Rounding::same(s.radius_lg))
                .inner_margin(Margin::same(sp.lg)),
        )
        .show(ctx, |ui| {
            let heading = if is_create {
                "➕ Ayrılmamış Alanda Yeni Bölüm Oluştur"
            } else {
                "↔ Bölümü Yeniden Boyutlandır (parted / fs resize)"
            };
            ui.label(RichText::new(heading).color(c.warning()).strong().size(t.typography.size_base));
            ui.add_space(4.0);
            let sub = if is_create {
                format!("Hedef Disk: {} · Kullanılabilir Alan: {} MiB", dlg.disk_device, dlg.max_available_mb)
            } else {
                format!(
                    "Bölüm: {} ({}) · Mevcut: {} MiB · Azami: {} MiB",
                    dlg.part_device, dlg.fs_type, dlg.current_size_mb, dlg.max_available_mb
                )
            };
            ui.label(RichText::new(sub).color(c.text_primary()).size(t.typography.size_xs).family(FontFamily::Monospace));
            ui.add_space(sp.sm);

            let min_mb = if is_create { 32 } else { 64 };
            let max_mb = dlg.max_available_mb.max(min_mb);
            ui.label(
                RichText::new(format!("Hedef Boyut: {} MiB ({:.2} GiB)", dlg.target_size_mb, dlg.target_size_mb as f64 / 1024.0))
                    .color(c.text_secondary())
                    .size(t.typography.size_xs),
            );
            ui.add(Slider::new(&mut dlg.target_size_mb, min_mb..=max_mb).suffix(" MiB"));

            if is_create {
                ui.add_space(sp.xs);
                ui.label(RichText::new("Dosya Sistemi:").color(c.text_secondary()).size(t.typography.size_xs));
                ui.horizontal_wrapped(|ui| {
                    for fs in ["ext4", "btrfs", "exfat", "fat32", "ntfs"] {
                        if small_action_btn(ui, t, &fs.to_uppercase(), dlg.fs_type == fs).clicked() {
                            dlg.fs_type = fs.to_string();
                        }
                    }
                });
                ui.add_space(sp.xs);
                ui.add_sized(
                    Vec2::new(ui.available_width(), 24.0),
                    TextEdit::singleline(&mut dlg.label).hint_text("Bölüm etiketi (opsiyonel)…"),
                );
            }

            ui.add_space(sp.xs);
            ui.label(RichText::new("Onay için kutuya UYGULA yazın:").color(c.warning()).strong().size(t.typography.size_xs));
            ui.add_sized(Vec2::new(ui.available_width(), 24.0), TextEdit::singleline(&mut dlg.confirm_buf).hint_text("UYGULA"));
            if crate::backend::fs_ops::get_root_password().is_none() {
                ui.add_space(sp.xs);
                ui.add_sized(
                    Vec2::new(ui.available_width(), 24.0),
                    TextEdit::singleline(&mut dlg.password_buf).password(true).hint_text("Yönetici (sudo) şifresi (pkexec yoksa)…"),
                );
            }
            if let Some(ref err) = dlg.error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).color(c.danger()).size(t.typography.size_xs));
            }
            ui.add_space(sp.md);
            ui.horizontal(|ui| {
                let confirmed = dlg.confirm_buf.trim() == "UYGULA" && !dlg.busy;
                let action_lbl = if dlg.busy {
                    "İşleniyor…"
                } else if is_create {
                    "✓ Bölümü Oluştur ve Biçimlendir"
                } else {
                    "✓ Boyutu Uygula"
                };
                if ui
                    .add_enabled(
                        confirmed,
                        Button::new(RichText::new(action_lbl).color(Color32::WHITE))
                            .fill(if confirmed { c.warning() } else { c.bg_surface1() }),
                    )
                    .clicked()
                {
                    dlg.busy = true;
                    dlg.error = None;
                    let pw = if dlg.password_buf.is_empty() { None } else { Some(dlg.password_buf.clone()) };
                    let conf = dlg.confirm_buf.clone();
                    let ctx2 = ctx.clone();
                    if is_create {
                        let ddev = dlg.disk_device.clone();
                        let unalloc_b = dlg.max_available_mb * 1024 * 1024;
                        let sz_mb = dlg.target_size_mb;
                        let fs = dlg.fs_type.clone();
                        let lbl = dlg.label.clone();
                        spawn_disk_tool(state, ctx2, tx, format!("Yeni Bölüm: {} ({})", ddev, fs), move || {
                            create_partition_and_format(&ddev, unalloc_b, sz_mb, &fs, &lbl, &conf, pw.as_deref())
                        });
                    } else {
                        let ddev = dlg.disk_device.clone();
                        let pdev = dlg.part_device.clone();
                        let fs = dlg.fs_type.clone();
                        let mp = dlg.mount_point.clone();
                        let cur_mb = dlg.current_size_mb;
                        let tgt_mb = dlg.target_size_mb;
                        let mx_mb = dlg.max_available_mb;
                        spawn_disk_tool(state, ctx2, tx, format!("Boyutlandır: {}", pdev), move || {
                            resize_partition_and_fs(&ddev, &pdev, &fs, &mp, cur_mb, tgt_mb, mx_mb, &conf, pw.as_deref())
                        });
                    }
                }
                if ui.add_enabled(!dlg.busy, Button::new("İptal")).clicked() {
                    close_now = true;
                }
            });
        });

    if close_now {
        state.storage_view.partition_op_dialog = None;
    } else {
        state.storage_view.partition_op_dialog = Some(dlg);
    }
}

fn open_iso_writer_modal(state: &mut AppState, iso_path: String, preselected_usb: String) {
    let iso_size = if !iso_path.is_empty() {
        std::fs::metadata(&iso_path).map(|m| m.len()).unwrap_or(0)
    } else {
        0
    };
    state.storage_view.iso_writer_dialog = Some(IsoWriterDialogState {
        iso_path,
        iso_size_bytes: iso_size,
        selected_disk_device: preselected_usb,
        confirm_buf: String::new(),
        password_buf: String::new(),
        needs_password: crate::backend::fs_ops::get_root_password().is_none(),
        error: None,
        busy: false,
    });
}

fn render_iso_writer_dialog(ctx: &Context, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let Some(mut dlg) = state.storage_view.iso_writer_dialog.clone() else { return; };
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let anim = anim_modal_progress(ctx);
    let backdrop = render_storage_modal_backdrop(ctx, "storage_iso_backdrop", anim);
    if backdrop.clicked() && !dlg.busy {
        state.storage_view.iso_writer_dialog = None;
        return;
    }

    let usb_disks: Vec<PhysicalDiskInfo> = state
        .storage_view
        .physical_disks
        .iter()
        .filter(|d| d.removable)
        .cloned()
        .collect();
    if dlg.selected_disk_device.is_empty() {
        if let Some(first_usb) = usb_disks.first() {
            dlg.selected_disk_device = first_usb.device.clone();
        }
    }

    let mut close_now = false;
    let screen = ctx.screen_rect();
    let win_w = 500.0_f32.min(screen.width() - 32.0);
    egui::Window::new("storage_iso_writer_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(win_w, 0.0))
        .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, (1.0 - anim) * 14.0))
        .order(egui::Order::Foreground)
        .frame(
            Frame::window(&ctx.style())
                .fill(c.bg_mantle())
                .stroke(Stroke::new(1.3_f32, c.danger()))
                .rounding(Rounding::same(s.radius_lg))
                .inner_margin(Margin::same(sp.lg)),
        )
        .show(ctx, |ui| {
            ui.label(
                RichText::new("💿 USB Sürücüye ISO / Disk Kalıbı Yaz (dd)")
                    .color(c.danger())
                    .strong()
                    .size(t.typography.size_base),
            );
            ui.label(
                RichText::new("Hedef USB bellekteki TÜM veriler silinecektir. Dahili sabit diskler güvenlik için gizlenir.")
                    .color(c.text_secondary())
                    .size(t.typography.size_xs),
            );
            ui.add_space(sp.sm);

            ui.label(RichText::new("Kalıp Dosyası (.iso / .img):").color(c.text_secondary()).size(t.typography.size_xs));
            ui.horizontal(|ui| {
                let pw = (ui.available_width() - 95.0).max(120.0);
                if ui.add_sized(Vec2::new(pw, 24.0), TextEdit::singleline(&mut dlg.iso_path).hint_text("/home/.../archlinux.iso")).changed() {
                    dlg.iso_size_bytes = std::fs::metadata(dlg.iso_path.trim()).map(|m| m.len()).unwrap_or(0);
                }
                if ui.add_enabled(!dlg.busy, Button::new("Dosya Seç…")).clicked() {
                    let tx2 = tx.clone();
                    let ctx2 = ctx.clone();
                    std::thread::spawn(move || {
                        let picked = std::process::Command::new("zenity")
                            .args(["--file-selection", "--title=ISO veya IMG Seç", "--file-filter=*.iso *.img *.ISO *.IMG"])
                            .output()
                            .ok()
                            .filter(|o| o.status.success())
                            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                            .or_else(|| {
                                std::process::Command::new("kdialog")
                                    .args(["--getopenfilename", ".", "*.iso *.img|Disk Kalıpları"])
                                    .output()
                                    .ok()
                                    .filter(|o| o.status.success())
                                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                            });
                        if let Some(p) = picked.filter(|s| !s.is_empty()) {
                            let _ = tx2.send(BackendMsg::StorageMsg(StorageAsyncResult::PickedIsoPath(p)));
                            ctx2.request_repaint();
                        }
                    });
                }
            });
            if dlg.iso_size_bytes > 0 {
                ui.label(RichText::new(format!("Dosya Boyutu: {}", human_size(dlg.iso_size_bytes))).color(c.text_hint()).size(10.5));
            }

            ui.add_space(sp.sm);
            ui.label(RichText::new("Hedef Çıkarılabilir USB Sürücü:").color(c.text_secondary()).size(t.typography.size_xs));
            if usb_disks.is_empty() {
                Frame::none()
                    .fill(c.bg_surface0())
                    .rounding(Rounding::same(s.radius_sm))
                    .inner_margin(Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Bağlı çıkarılabilir USB bellek bulunamadı.").color(c.warning()).size(t.typography.size_xs));
                            if ui.button("↻ Tara").clicked() {
                                spawn_refresh_disks(state, ctx.clone(), tx);
                            }
                        });
                    });
            } else {
                for usb in &usb_disks {
                    let selected = dlg.selected_disk_device == usb.device;
                    let label = format!(
                        "{}  ({}) — {} {}",
                        usb.device,
                        if usb.model.is_empty() { "USB Bellek" } else { usb.model.as_str() },
                        human_size(usb.size_bytes),
                        if selected { "✓" } else { "" }
                    );
                    if small_action_btn(ui, t, &label, selected).clicked() {
                        dlg.selected_disk_device = usb.device.clone();
                    }
                    ui.add_space(2.0);
                }
            }

            ui.add_space(sp.xs);
            ui.label(RichText::new("Onay için kutuya büyük harfle YAZ yazın:").color(c.warning()).strong().size(t.typography.size_xs));
            ui.add_sized(Vec2::new(ui.available_width(), 24.0), TextEdit::singleline(&mut dlg.confirm_buf).hint_text("YAZ"));
            if crate::backend::fs_ops::get_root_password().is_none() {
                ui.add_space(sp.xs);
                ui.add_sized(
                    Vec2::new(ui.available_width(), 24.0),
                    TextEdit::singleline(&mut dlg.password_buf).password(true).hint_text("Yönetici (sudo) şifresi (pkexec yoksa)…"),
                );
            }
            if let Some(ref err) = dlg.error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).color(c.danger()).size(t.typography.size_xs));
            }
            ui.add_space(sp.md);
            ui.horizontal(|ui| {
                let target_usb = usb_disks.iter().find(|u| u.device == dlg.selected_disk_device).cloned();
                let confirmed = dlg.confirm_buf.trim() == "YAZ" && !dlg.busy && target_usb.is_some() && !dlg.iso_path.trim().is_empty();
                if ui
                    .add_enabled(
                        confirmed,
                        Button::new(RichText::new(if dlg.busy { "USB'ye Yazılıyor…" } else { "💿 USB Sürücüye Yaz" }).color(Color32::WHITE))
                            .fill(if confirmed { c.danger() } else { c.bg_surface1() }),
                    )
                    .clicked()
                {
                    if let Some(usb) = target_usb {
                        dlg.busy = true;
                        dlg.error = None;
                        let iso = dlg.iso_path.trim().to_string();
                        let conf = dlg.confirm_buf.clone();
                        let pw = if dlg.password_buf.is_empty() { None } else { Some(dlg.password_buf.clone()) };
                        let ctx2 = ctx.clone();
                        spawn_disk_tool(state, ctx2, tx, format!("ISO Yaz: → {}", usb.device), move || {
                            write_iso_to_usb(&iso, &usb, &conf, pw.as_deref())
                        });
                    }
                }
                if ui.add_enabled(!dlg.busy, Button::new("İptal")).clicked() {
                    close_now = true;
                }
            });
        });

    if close_now {
        state.storage_view.iso_writer_dialog = None;
    } else {
        state.storage_view.iso_writer_dialog = Some(dlg);
    }
}

// ── Sekme 1: Alan Analizi (Treemap) ───────────────────────────────────────────

fn render_tree_tab(ui: &mut Ui, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let scope = state.storage_view.scope_path.clone();

    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        ui.horizontal_wrapped(|ui| {
            render_health_legend(ui, t, false);
            if state.storage_view.tree_scanning {
                ui.add_space(sp.sm);
                if let Some(ref p) = state.storage_view.tree_progress {
                    let f = p.files_seen.load(Ordering::Relaxed);
                    let b = p.bytes_seen.load(Ordering::Relaxed);
                    ui.spinner();
                    ui.label(
                        RichText::new(format!("Taranıyor: {} dosya · {}", f, human_size(b)))
                            .color(c.accent())
                            .size(t.typography.size_xs),
                    );
                }
            }
        });
    });

    ui.add_space(sp.sm);

    let Some(res) = state.storage_view.tree_result.clone() else {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            Frame::none()
                .fill(card_bg(t, false))
                .stroke(Stroke::new(1.0, c.border()))
                .rounding(Rounding::same(s.radius_md))
                .inner_margin(Margin::same(16.0))
                .show(ui, |ui| {
                    if state.storage_view.tree_scanning {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Klasör boyutları hesaplanıyor...").color(c.text_hint()));
                        });
                    } else {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Alan Analizi (Treemap) Hazır")
                                    .color(c.text_primary())
                                    .strong()
                                    .size(t.typography.size_sm),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("Seçili hedef: {} — Başlamak için yukarıdaki 'Taramayı Başlat' düğmesine tıklayın.", scope))
                                    .color(c.text_secondary())
                                    .size(t.typography.size_xs),
                            );
                        });
                    }
                });
        });
        return;
    };

    // Özet kartı
    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        Frame::none()
            .fill(card_bg(t, false))
            .stroke(Stroke::new(1.0, c.border()))
            .rounding(Rounding::same(s.radius_md))
            .inner_margin(Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Toplam Boyut: {}", human_size(res.total_bytes)))
                            .color(c.text_primary())
                            .size(t.typography.size_sm)
                            .strong(),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{} dosya · {} alt öğe", res.total_files, res.children.len()))
                            .color(c.text_secondary())
                            .size(t.typography.size_xs),
                    );
                });
            });
    });

    ui.add_space(sp.sm);

    // Görsel Orantılı Treemap
    let treemap_w = (ui.available_width() - sp.md * 2.0).max(160.0);
    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        if let Some(clicked_node) = render_treemap_canvas(ui, t, &res, treemap_w, 210.0) {
            if clicked_node.is_dir {
                state.storage_view.scope_path = clicked_node.path.clone();
                state.storage_view.scope_edit_buf = clicked_node.path.clone();
                state.storage_view.tree_last_root = None;
                start_tree_scan(state, ui.ctx().clone(), tx, clicked_node.path);
            } else {
                reveal_in_files(state, &clicked_node.path);
            }
        }
    });

    ui.add_space(sp.md);

    // Alt tablo: Sol = Alt Öğe Dağılımı | Sağ = En Büyük 25 Dosya
    let half_w = ((treemap_w - sp.md) / 2.0).max(140.0);
    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        // Sol: Alt klasörler/dosyalar
        ui.vertical(|ui| {
            ui.set_width(half_w);
            ui.label(
                RichText::new("Alt Öğe Dağılımı (Tıkla → Derine İn)")
                    .color(c.text_hint())
                    .size(t.typography.size_xs)
                    .strong(),
            );
            ui.add_space(sp.xs);
            for child in res.children.iter().take(24) {
                let col = semantic_health_color(t, child.fraction, 0.30, 0.55, false);
                let pct = (child.fraction * 100.0).clamp(0.0, 100.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(half_w, 34.0), Sense::click());
                if ui.is_rect_visible(rect) {
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(s.radius_sm),
                        card_bg(t, resp.hovered()),
                    );
                    let bar_w = (rect.width() * child.fraction).clamp(2.0, rect.width());
                    let bar_rect = Rect::from_min_size(
                        Pos2::new(rect.min.x, rect.max.y - 3.0),
                        Vec2::new(bar_w, 3.0),
                    );
                    ui.painter().rect_filled(bar_rect, Rounding::same(1.5), col);

                    let ico = if child.is_dir { icon(t, "folder") } else { icon(t, "file") };
                    ui.painter().text(
                        Pos2::new(rect.min.x + 8.0, rect.center().y - 1.5),
                        Align2::LEFT_CENTER,
                        format!("{} {}", ico, truncate(&child.name, 26)),
                        FontId::new(t.typography.size_xs, FontFamily::Proportional),
                        c.text_primary(),
                    );
                    ui.painter().text(
                        Pos2::new(rect.max.x - 8.0, rect.center().y - 1.5),
                        Align2::RIGHT_CENTER,
                        format!("{} ({:.1}%)", human_size(child.bytes), pct),
                        FontId::new(t.typography.size_xs, FontFamily::Monospace),
                        c.text_secondary(),
                    );
                }
                if resp.clicked() {
                    if child.is_dir {
                        state.storage_view.scope_path = child.path.clone();
                        state.storage_view.scope_edit_buf = child.path.clone();
                        state.storage_view.tree_last_root = None;
                        start_tree_scan(state, ui.ctx().clone(), tx, child.path.clone());
                    } else {
                        reveal_in_files(state, &child.path);
                    }
                }
                if resp.secondary_clicked() {
                    state.panels.close_modal_or_canvas();
                    state.navigate(child.path.clone());
                }
                ui.add_space(3.0);
            }
        });

        ui.add_space(sp.md);

        // Sağ: En Büyük 25 Dosya
        ui.vertical(|ui| {
            ui.set_width(half_w);
            ui.label(
                RichText::new("En Büyük 25 Dosya (Tıkla → Dosyayı Göster)")
                    .color(c.text_hint())
                    .size(t.typography.size_xs)
                    .strong(),
            );
            ui.add_space(sp.xs);
            for (rank, lf) in res.largest_files.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(half_w, 34.0), Sense::click());
                if ui.is_rect_visible(rect) {
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(s.radius_sm),
                        card_bg(t, resp.hovered()),
                    );
                    ui.painter().text(
                        Pos2::new(rect.min.x + 8.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        format!("#{}  {}", rank + 1, truncate(&lf.name, 26)),
                        FontId::new(t.typography.size_xs, FontFamily::Proportional),
                        c.text_primary(),
                    );
                    ui.painter().text(
                        Pos2::new(rect.max.x - 8.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        human_size(lf.bytes),
                        FontId::new(t.typography.size_xs, FontFamily::Monospace),
                        c.accent(),
                    );
                }
                let clicked = resp.clicked();
                resp.on_hover_text(&lf.path);
                if clicked {
                    reveal_in_files(state, &lf.path);
                }
                ui.add_space(3.0);
            }
        });
    });
}

fn render_treemap_canvas(
    ui: &mut Ui,
    t: &AexTheme,
    res: &StorageAnalysisResult,
    width: f32,
    height: f32,
) -> Option<StorageNode> {
    let c = &t.colors;
    let s = &t.shape;
    let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    ui.painter().rect_filled(outer_rect, Rounding::same(s.radius_md), card_bg(t, false));
    ui.painter().rect_stroke(outer_rect, Rounding::same(s.radius_md), Stroke::new(1.0, c.border()));

    if res.children.is_empty() || res.total_bytes == 0 {
        ui.painter().text(
            outer_rect.center(),
            Align2::CENTER_CENTER,
            "Bu klasör boş veya erişilebilen dosya yok",
            FontId::new(t.typography.size_sm, FontFamily::Proportional),
            c.text_hint(),
        );
        return None;
    }

    let inner = outer_rect.shrink(4.0);
    let max_tiles = 14;
    let mut tiles: Vec<(StorageNode, Color32)> = Vec::new();
    let mut other_bytes = 0u64;
    for (idx, ch) in res.children.iter().enumerate() {
        if idx < max_tiles && ch.bytes > 0 {
            tiles.push((ch.clone(), semantic_health_color(t, ch.fraction, 0.30, 0.55, false)));
        } else {
            other_bytes = other_bytes.saturating_add(ch.bytes);
        }
    }
    if other_bytes > 0 {
        tiles.push((
            StorageNode {
                name: "Diğerleri".into(),
                path: res.root_path.clone(),
                is_dir: true,
                bytes: other_bytes,
                file_count: 0,
                fraction: other_bytes as f32 / res.total_bytes.max(1) as f32,
            },
            c.bg_surface1(),
        ));
    }

    // İki katmanlı orantılı dilimleme (büyük öğeler sol/üst blokta net okunur)
    let total_tile_bytes: f64 = tiles.iter().map(|(n, _)| n.bytes as f64).sum::<f64>().max(1.0);
    let split_idx = if tiles.len() > 5 { (tiles.len() / 2).max(2) } else { tiles.len() };
    let top_bytes: f64 = tiles[..split_idx].iter().map(|(n, _)| n.bytes as f64).sum();
    let top_ratio = (top_bytes / total_tile_bytes).clamp(0.32, 1.0) as f32;

    let top_rect = if split_idx < tiles.len() {
        Rect::from_min_size(inner.min, Vec2::new(inner.width(), inner.height() * top_ratio - 2.0))
    } else {
        inner
    };
    let bot_rect = Rect::from_min_max(
        Pos2::new(inner.min.x, top_rect.max.y + 4.0),
        inner.max,
    );

    let mut clicked_node = None;
    if let Some(n) = paint_treemap_strip(ui, t, &tiles[..split_idx], top_rect, true) {
        clicked_node = Some(n);
    }
    if split_idx < tiles.len() && bot_rect.height() > 16.0 {
        if let Some(n) = paint_treemap_strip(ui, t, &tiles[split_idx..], bot_rect, false) {
            clicked_node = Some(n);
        }
    }
    clicked_node
}

fn paint_treemap_strip(
    ui: &mut Ui,
    t: &AexTheme,
    slice: &[(StorageNode, Color32)],
    area: Rect,
    allow_vertical_stack: bool,
) -> Option<StorageNode> {
    let sum: f64 = slice.iter().map(|(n, _)| n.bytes as f64).sum::<f64>().max(1.0);
    let mut cursor_x = area.min.x;
    let mut clicked = None;

    for (idx, (node, base_col)) in slice.iter().enumerate() {
        let is_last = idx + 1 == slice.len();
        let w = if is_last {
            (area.max.x - cursor_x).max(4.0)
        } else {
            ((node.bytes as f64 / sum) as f32 * area.width() - 2.0).max(10.0)
        };
        let tile_rect = Rect::from_min_size(
            Pos2::new(cursor_x, area.min.y),
            Vec2::new(w.min((area.max.x - cursor_x).max(2.0)), area.height()),
        );
        cursor_x = tile_rect.max.x + 2.0;

        let resp = ui.interact(tile_rect, ui.id().with(("tm", &node.path, allow_vertical_stack, idx)), Sense::click());
        let alpha = if resp.hovered() { 235 } else { 190 };
        let fill = Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), alpha);
        ui.painter().rect_filled(tile_rect, Rounding::same(4.0), fill);
        if resp.hovered() {
            ui.painter().rect_stroke(tile_rect, Rounding::same(4.0), Stroke::new(1.5, Color32::WHITE));
        }

        if tile_rect.width() >= 58.0 && tile_rect.height() >= 30.0 {
            let max_chars = ((tile_rect.width() - 12.0) / 7.0).floor().max(4.0) as usize;
            let text_col = readable_on(*base_col);
            ui.painter().text(
                tile_rect.min + Vec2::new(6.0, 6.0),
                Align2::LEFT_TOP,
                truncate(&node.name, max_chars),
                FontId::new(t.typography.size_xs, FontFamily::Proportional),
                text_col,
            );
            if tile_rect.height() >= 46.0 {
                ui.painter().text(
                    tile_rect.min + Vec2::new(6.0, 22.0),
                    Align2::LEFT_TOP,
                    human_size(node.bytes),
                    FontId::new((t.typography.size_xs - 1.0).max(10.0), FontFamily::Monospace),
                    text_col,
                );
            }
        }

        let was_clicked = resp.clicked();
        resp.on_hover_text(format!(
            "{}\nBoyut: {} ({:.1}%)",
            node.path,
            human_size(node.bytes),
            node.fraction * 100.0
        ));
        if was_clicked && node.name != "Diğerleri" {
            clicked = Some(node.clone());
        }
    }
    clicked
}

// ── Sekme 2: Yinelenen Dosyalar (Duplicate Finder) ────────────────────────────

fn render_duplicates_tab(ui: &mut Ui, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;

    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            ui.label(RichText::new("Min Boyut:").color(c.text_hint()).size(t.typography.size_xs));
            for (idx, &(_, lbl)) in DUP_MIN_SIZE_OPTIONS.iter().enumerate() {
                if quiet_chip_btn(ui, t, lbl, state.storage_view.dup_min_size_idx == idx).clicked() {
                    state.storage_view.dup_min_size_idx = idx;
                }
            }
            if state.storage_view.dup_scanning {
                if let Some(ref p) = state.storage_view.dup_progress {
                    let f = p.files_seen.load(Ordering::Relaxed);
                    ui.spinner();
                    ui.label(
                        RichText::new(format!("{} dosya incelendi...", f))
                            .color(c.accent())
                            .size(t.typography.size_xs),
                    );
                }
            }
        });
    });

    ui.add_space(sp.sm);

    let (group_count, total_waste, selected_to_trash) = {
        let Some(ref dup_res) = state.storage_view.dup_result else {
            ui.horizontal(|ui| {
                ui.add_space(sp.md);
                Frame::none()
                    .fill(card_bg(t, false))
                    .stroke(Stroke::new(1.0, c.border()))
                    .rounding(Rounding::same(s.radius_md))
                    .inner_margin(Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Boyut + Parmak İzi + Bayt-Bayt Karşılaştırma ile birebir kopya dosyaları bulmak için yukarıdan 'Yinelenenleri Tara'ya tıklayın.")
                                .color(c.text_secondary())
                                .size(t.typography.size_xs),
                        );
                    });
            });
            return;
        };

        let mut selected = Vec::new();
        let mut waste = 0u64;
        for g in &dup_res.groups {
            waste = waste.saturating_add(g.max_reclaimable_bytes());
            for f in &g.files {
                if f.selected {
                    selected.push((f.path.clone(), g.file_size));
                }
            }
        }
        (dup_res.groups.len(), waste, selected)
    };
    let selected_bytes: u64 = selected_to_trash.iter().map(|(_, sz)| *sz).sum();

    let mut policy_to_apply: Option<&'static str> = None;
    let mut clear_sel = false;
    let mut launch_trash = false;

    ui.horizontal_wrapped(|ui| {
        ui.add_space(sp.md);
        ui.label(
            RichText::new(format!(
                "{} grup · Maks. kazanım: {}",
                group_count,
                human_size(total_waste)
            ))
            .color(c.text_primary())
            .size(t.typography.size_sm)
            .strong(),
        );
        ui.separator();

        if small_action_btn(ui, t, "En Yeniyi Koru", false).clicked() {
            policy_to_apply = Some("newest");
        }
        if small_action_btn(ui, t, "En Eskiyi Koru", false).clicked() {
            policy_to_apply = Some("oldest");
        }
        if small_action_btn(ui, t, "En Kısa Yolu Koru", false).clicked() {
            policy_to_apply = Some("shortest");
        }
        if small_action_btn(ui, t, "Seçimi Temizle", false).clicked() {
            clear_sel = true;
        }

        ui.add_sized(
            [170.0, 24.0],
            TextEdit::singleline(&mut state.storage_view.dup_filter_text)
                .hint_text("Ad/yol filtrele..."),
        );

        let can_trash = !selected_to_trash.is_empty() && !state.storage_view.dup_deleting;
        let trash_lbl = if state.storage_view.dup_deleting {
            "Çöpe Taşınıyor...".to_string()
        } else {
            format!(
                "{} Seçilileri Çöpe Taşı ({} · {})",
                icon(t, "trash"),
                selected_to_trash.len(),
                human_size(selected_bytes)
            )
        };
        if ui
            .add_enabled(
                can_trash,
                Button::new(RichText::new(trash_lbl).color(Color32::WHITE).size(t.typography.size_xs).strong())
                    .fill(if can_trash { c.danger() } else { c.bg_surface1() })
                    .rounding(Rounding::same(s.radius_sm)),
            )
            .clicked()
        {
            launch_trash = true;
        }
    });

    if let Some(mode) = policy_to_apply {
        if let Some(ref mut dup) = state.storage_view.dup_result {
            apply_duplicate_keep_policy(&mut dup.groups, mode);
        }
    }
    if clear_sel {
        if let Some(ref mut dup) = state.storage_view.dup_result {
            for g in &mut dup.groups {
                for f in &mut g.files {
                    f.selected = false;
                }
            }
        }
    }
    if launch_trash {
        start_trash_duplicates(state, ui.ctx().clone(), tx, selected_to_trash);
    }

    ui.add_space(sp.sm);

    if group_count == 0 {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            ui.label(RichText::new("Bu kapsamda yinelenen dosya bulunamadı!").color(c.success()));
        });
        return;
    }

    let filter_q = state.storage_view.dup_filter_text.trim().to_lowercase();
    let mut reveal_path: Option<String> = None;

    if let Some(ref mut dup_mut) = state.storage_view.dup_result {
        for (g_idx, group) in dup_mut.groups.iter_mut().enumerate() {
            if !filter_q.is_empty()
                && !group.files.iter().any(|f| f.path.to_lowercase().contains(&filter_q))
            {
                continue;
            }
            if let Some(p) = render_duplicate_group_card(ui, t, g_idx, group) {
                reveal_path = Some(p);
            }
            ui.add_space(sp.xs);
        }
    }

    if let Some(p) = reveal_path {
        reveal_in_files(state, &p);
    }
}

fn render_duplicate_group_card(
    ui: &mut Ui,
    t: &AexTheme,
    g_idx: usize,
    group: &mut DuplicateGroup,
) -> Option<String> {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let mut reveal_path = None;
    let all_checked = group.files.iter().all(|f| f.selected);

    let outer_avail = ui.available_width();
    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        Frame::none()
            .fill(card_bg(t, false))
            .stroke(Stroke::new(
                1.0,
                if all_checked { c.danger() } else { c.border() },
            ))
            .rounding(Rounding::same(s.radius_md))
            .inner_margin(Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width((outer_avail - sp.md * 2.0 - 28.0).max(260.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Grup #{} · Tek dosya: {} · {} kopya · Seçili kazanç: {}",
                                g_idx + 1,
                                human_size(group.file_size),
                                group.files.len(),
                                human_size(group.reclaimable_bytes())
                            ))
                            .color(c.text_primary())
                            .size(t.typography.size_xs)
                            .strong(),
                        );
                        if all_checked {
                            ui.label(
                                RichText::new("Dikkat: Tüm kopyalar seçili!")
                                    .color(c.danger())
                                    .size(t.typography.size_xs)
                                    .strong(),
                            );
                        }
                    });
                    ui.add_space(4.0);

                    for item in &mut group.files {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut item.selected, "");
                            let status_badge = if item.selected {
                                RichText::new("[ÇÖPE]").color(c.danger()).size(10.0).strong()
                            } else {
                                RichText::new("[KORU]").color(c.success()).size(10.0).strong()
                            };
                            ui.label(status_badge);
                            ui.label(
                                RichText::new(truncate(&item.path, 62))
                                    .color(if item.selected { c.text_secondary() } else { c.text_primary() })
                                    .size(t.typography.size_xs)
                                    .family(FontFamily::Monospace),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if small_action_btn(ui, t, "Göster", false).clicked() {
                                    reveal_path = Some(item.path.clone());
                                }
                            });
                        });
                    }
                });
            });
    });

    reveal_path
}

// ── Sekme 3: Temizlik / Boyut Aç ──────────────────────────────────────────────

fn render_cleanup_tab(ui: &mut Ui, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let c = &t.colors;
    let sp = &t.spacing;
    let s = &t.shape;
    let scope = state.storage_view.scope_path.clone();

    if state.storage_view.clean_scanning || state.storage_view.clean_result.is_some() {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                if state.storage_view.clean_scanning {
                    ui.spinner();
                    ui.label(RichText::new("Temizlenebilir hedefler taranıyor...").color(c.accent()));
                }
                if let Some(ref mut clean_res) = state.storage_view.clean_result {
                    ui.label(RichText::new("Seçim:").color(c.text_hint()).size(t.typography.size_xs));
                    if quiet_chip_btn(ui, t, "Güvenli Önerilenler", false).clicked() {
                        for tgt in &mut clean_res.targets {
                            tgt.selected = matches!(tgt.kind, CleanupKind::Trash | CleanupKind::Thumbnails);
                        }
                    }
                    if quiet_chip_btn(ui, t, "Tümü", false).clicked() {
                        for tgt in &mut clean_res.targets {
                            tgt.selected = true;
                        }
                    }
                    if quiet_chip_btn(ui, t, "Hiçbiri", false).clicked() {
                        for tgt in &mut clean_res.targets {
                            tgt.selected = false;
                        }
                    }
                }
            });
        });
        ui.add_space(sp.sm);
    }

    let Some(ref mut clean_res) = state.storage_view.clean_result else {
        if !state.storage_view.clean_scanning {
            ui.horizontal(|ui| {
                ui.add_space(sp.md);
                Frame::none()
                    .fill(card_bg(t, false))
                    .stroke(Stroke::new(1.0, c.border()))
                    .rounding(Rounding::same(s.radius_md))
                    .inner_margin(Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Temizlik Tarayıcısı Hazır — Çöp kutusu, küçük resim önbellekleri ve {} içindeki build artıklarını incelemek için yukarıdaki 'Temizliği Tara' düğmesine tıklayın.",
                                scope
                            ))
                            .color(c.text_secondary())
                            .size(t.typography.size_xs),
                        );
                    });
            });
        }
        return;
    };

    if clean_res.targets.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(sp.md);
            ui.label(RichText::new("Temizlenecek büyük önbellek, çöp veya build artığı bulunamadı!").color(c.success()));
        });
        return;
    }

    let selected_targets: Vec<_> = clean_res.targets.iter().filter(|tgt| tgt.selected).cloned().collect();
    let total_reclaim: u64 = selected_targets.iter().map(|tgt| tgt.bytes).sum();

    ui.horizontal(|ui| {
        ui.add_space(sp.md);
        let can_clean = !selected_targets.is_empty() && !state.storage_view.clean_running;
        let btn_txt = if state.storage_view.clean_running {
            "Temizleniyor...".to_string()
        } else {
            format!(
                "{} Seçili {} Hedefi Temizle ({} Kazanılacak)",
                icon(t, "trash"),
                selected_targets.len(),
                human_size(total_reclaim)
            )
        };
        if ui
            .add_enabled(
                can_clean,
                Button::new(RichText::new(btn_txt).color(Color32::WHITE).size(t.typography.size_sm).strong())
                    .fill(if can_clean { c.danger() } else { c.bg_surface1() })
                    .rounding(Rounding::same(s.radius_md)),
            )
            .clicked()
        {
            start_clean_exec(state, ui.ctx().clone(), tx, selected_targets);
        }
    });

    ui.add_space(sp.sm);

    let mut nav_target: Option<String> = None;
    let outer_avail = ui.available_width();
    if let Some(ref mut clean_mut) = state.storage_view.clean_result {
        for tgt in &mut clean_mut.targets {
            ui.horizontal(|ui| {
                ui.add_space(sp.md);
                Frame::none()
                    .fill(card_bg(t, false))
                    .stroke(Stroke::new(1.0, if tgt.selected { c.accent() } else { c.border() }))
                    .rounding(Rounding::same(s.radius_md))
                    .inner_margin(Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width((outer_avail - sp.md * 2.0 - 28.0).max(260.0));
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut tgt.selected, "");
                                let kind_ico = match tgt.kind {
                                    CleanupKind::Trash => icon(t, "trash"),
                                    CleanupKind::Thumbnails => icon(t, "image"),
                                    CleanupKind::UserCacheDir => icon(t, "folder"),
                                    CleanupKind::DevBuildArtifact => icon(t, "code"),
                                    CleanupKind::PacmanCache => icon(t, "archive"),
                                };
                                ui.label(
                                    RichText::new(format!("{}  {}", kind_ico, tgt.label))
                                        .color(c.text_primary())
                                        .size(t.typography.size_sm)
                                        .strong(),
                                );
                                if tgt.needs_root {
                                    ui.label(
                                        RichText::new("ROOT").color(c.warning()).size(10.0).strong(),
                                    );
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if !tgt.path.is_empty() && small_action_btn(ui, t, "Klasöre Git", false).clicked() {
                                        nav_target = Some(tgt.path.clone());
                                    }
                                    ui.label(
                                        RichText::new(human_size(tgt.bytes))
                                            .color(c.accent())
                                            .size(t.typography.size_sm)
                                            .family(FontFamily::Monospace)
                                            .strong(),
                                    );
                                    ui.label(
                                        RichText::new(format!("({} öğe)", tgt.item_count))
                                            .color(c.text_hint())
                                            .size(t.typography.size_xs),
                                    );
                                });
                            });
                            if !tgt.subtitle.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.add_space(26.0);
                                    ui.label(
                                        RichText::new(&tgt.subtitle)
                                            .color(c.text_secondary())
                                            .size(t.typography.size_xs),
                                    );
                                });
                            }
                        });
                    });
            });
            ui.add_space(sp.xs);
        }
    }

    if let Some(dir) = nav_target {
        state.panels.close_modal_or_canvas();
        state.navigate(dir);
    }
}

// ── Arka Plan İşlem Başlatıcıları ──────────────────────────────────────────────

fn start_tree_scan(state: &mut AppState, ctx: Context, tx: &Sender<BackendMsg>, scope: String) {
    if let Some(ref prev) = state.storage_view.tree_progress {
        prev.cancel.store(true, Ordering::Relaxed);
    }
    let prog = ScanProgress::new();
    state.storage_view.tree_progress = Some(prog.clone());
    state.storage_view.tree_scanning = true;
    state.storage_view.tree_last_root = Some(scope.clone());
    let tx = tx.clone();
    std::thread::spawn(move || {
        let res = analyze_storage_tree(&scope, &prog);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::TreeDone(res)));
        ctx.request_repaint();
    });
}

fn start_dup_scan(
    state: &mut AppState,
    ctx: Context,
    tx: &Sender<BackendMsg>,
    scope: String,
    min_bytes: u64,
) {
    if let Some(ref prev) = state.storage_view.dup_progress {
        prev.cancel.store(true, Ordering::Relaxed);
    }
    let prog = ScanProgress::new();
    state.storage_view.dup_progress = Some(prog.clone());
    state.storage_view.dup_scanning = true;
    let tx = tx.clone();
    std::thread::spawn(move || {
        let res = find_duplicates(&scope, min_bytes, &prog);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::DuplicatesDone(res)));
        ctx.request_repaint();
    });
}

fn start_trash_duplicates(
    state: &mut AppState,
    ctx: Context,
    tx: &Sender<BackendMsg>,
    items: Vec<(String, u64)>,
) {
    state.storage_view.dup_deleting = true;
    let tx = tx.clone();
    std::thread::spawn(move || {
        let (removed_paths, freed_bytes, errors) = trash_duplicate_paths(&items);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::DuplicatesTrashed {
            removed_paths,
            freed_bytes,
            errors,
        }));
        ctx.request_repaint();
    });
}

fn start_clean_scan(state: &mut AppState, ctx: Context, tx: &Sender<BackendMsg>, scope: String) {
    if let Some(ref prev) = state.storage_view.clean_progress {
        prev.cancel.store(true, Ordering::Relaxed);
    }
    let prog = ScanProgress::new();
    state.storage_view.clean_progress = Some(prog.clone());
    state.storage_view.clean_scanning = true;
    let tx = tx.clone();
    std::thread::spawn(move || {
        let res = scan_cleanup_targets(&scope, &prog);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::CleanupScanDone(res)));
        ctx.request_repaint();
    });
}

fn start_clean_exec(
    state: &mut AppState,
    ctx: Context,
    tx: &Sender<BackendMsg>,
    targets: Vec<crate::backend::storage_cleaner::CleanupTarget>,
) {
    state.storage_view.clean_running = true;
    let tx = tx.clone();
    std::thread::spawn(move || {
        let (freed_bytes, errors) = execute_cleanup_targets(&targets);
        let _ = tx.send(BackendMsg::StorageMsg(StorageAsyncResult::CleanupExecDone {
            freed_bytes,
            errors,
        }));
        ctx.request_repaint();
    });
}

// ── Yardımcı Fonksiyonlar ────────────────────────────────────────────────────

fn reveal_in_files(state: &mut AppState, file_path: &str) {
    let p = std::path::Path::new(file_path);
    let parent = p
        .parent()
        .map(|d| d.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/".to_string());
    state.panels.close_modal_or_canvas();
    state.navigate(parent);
    state.select_paths_and_queue(vec![file_path.to_string()]);
}

fn card_bg(t: &AexTheme, hovered: bool) -> Color32 {
    let c = &t.colors;
    if t.effects.glass_panels {
        let base = if hovered { c.bg_surface1() } else { c.bg_surface0() };
        let alpha = if hovered {
            (t.effects.card_opacity * 240.0) as u8
        } else {
            (t.effects.card_opacity * 185.0) as u8
        };
        Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha)
    } else if hovered {
        c.bg_surface0()
    } else {
        c.bg_mantle()
    }
}

fn segmented_tab_btn(ui: &mut Ui, t: &AexTheme, active: bool, label: &str) -> Response {
    let c = &t.colors;
    let s = &t.shape;
    ui.add(
        Button::new(
            RichText::new(label)
                .color(if active { readable_on(c.accent()) } else { c.text_secondary() })
                .size(t.typography.size_xs)
                .strong(),
        )
        .fill(if active { c.accent() } else { Color32::TRANSPARENT })
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(s.radius_sm))
        .min_size(Vec2::new(0.0, 26.0)),
    )
}

fn primary_action_btn(ui: &mut Ui, t: &AexTheme, label: &str) -> Response {
    let c = &t.colors;
    let s = &t.shape;
    ui.add(
        Button::new(
            RichText::new(label)
                .color(readable_on(c.accent()))
                .size(t.typography.size_xs)
                .strong(),
        )
        .fill(c.accent())
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(s.radius_sm))
        .min_size(Vec2::new(0.0, 24.0)),
    )
}

fn quiet_chip_btn(ui: &mut Ui, t: &AexTheme, label: &str, active: bool) -> Response {
    let c = &t.colors;
    let s = &t.shape;
    ui.add(
        Button::new(
            RichText::new(label)
                .color(if active { c.accent() } else { c.text_secondary() })
                .size(11.5),
        )
        .fill(if active {
            Color32::from_rgba_unmultiplied(c.accent().r(), c.accent().g(), c.accent().b(), 28)
        } else {
            Color32::TRANSPARENT
        })
        .stroke(if active {
            Stroke::new(1.0, c.accent_dim())
        } else {
            Stroke::NONE
        })
        .rounding(Rounding::same(s.radius_sm)),
    )
}

fn small_action_btn(ui: &mut Ui, t: &AexTheme, label: &str, active: bool) -> Response {
    let c = &t.colors;
    let s = &t.shape;
    ui.add(
        Button::new(
            RichText::new(label)
                .color(if active { readable_on(c.accent()) } else { c.text_secondary() })
                .size(t.typography.size_xs)
                .strong(),
        )
        .fill(if active { c.accent() } else { card_bg(t, false) })
        .stroke(Stroke::new(1.0, if active { c.accent() } else { c.border() }))
        .rounding(Rounding::same(s.radius_sm)),
    )
}

fn readable_on(bg: Color32) -> Color32 {
    let lum = 0.2126 * (bg.r() as f32) + 0.7152 * (bg.g() as f32) + 0.0722 * (bg.b() as f32);
    if lum > 155.0 {
        Color32::from_rgb(20, 22, 30)
    } else {
        Color32::from_rgb(245, 245, 252)
    }
}

fn truncate(s: &str, max: usize) -> String {
    if max <= 1 || s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    }
}
