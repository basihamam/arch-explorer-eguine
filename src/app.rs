// ─────────────────────────────────────────────────────────────────────────────
// src/app.rs
// ─────────────────────────────────────────────────────────────────────────────

use eframe::egui::{self, Color32};
use std::sync::mpsc::{channel, Receiver, Sender};

use crate::backend::fs_ops::{get_bookmarks, get_drives, list_directory};
use crate::backend::mounts::list_block_devices;
use crate::state::AppState;
use crate::theme::ThemeEngine;

// Async task'lardan gelen mesajlar
pub enum BackendMsg {
    DirectoryLoaded(crate::backend::fs_ops::DirectoryListing),
    DirectoryError(String),
    DirectoryPermissionDenied(String),
    RightPaneDirectoryLoaded(crate::backend::fs_ops::DirectoryListing),
    RightPaneDirectoryError(String),
    BookmarksLoaded(Vec<crate::backend::fs_ops::Bookmark>),
    DrivesLoaded(Vec<crate::backend::fs_ops::DriveInfo>),
    BlockDevicesLoaded(Vec<crate::backend::mounts::BlockDevice>),
    AdbDevicesLoaded(Vec<crate::backend::adb::AdbDevice>),
    // Mount paneli mesajları
    MountDone {
        success: bool,
        message: String,
        mount_point: String,
    },
    UnmountDone {
        success: bool,
        message: String,
        target: String,
    },
    MountNeedsPassword {
        device: String,
        label: String,
        error: String,
    },
    MountWrongPassword {
        device: String,
        label: String,
    },
    MountNeedsNtfsFix {
        device: String,
        label: String,
        reason: String,
        has_ntfsfix: bool,
        auto_open: bool,
    },
    DiskRenameDone {
        success: bool,
        message: String,
        device: String,
    },
    DiskRenameNeedsPassword {
        device: String,
        error: String,
    },
    SystemDepsChecked(crate::backend::sys_deps::SysDepsReport),
    TerminalOutput {
        lines: Vec<crate::state::TerminalLine>,
        sync_nav: Option<String>,
    },
    // inotify — dizin değişti, reload tetikle
    DirectoryChanged(String),
    // Checksum sonucu
    ChecksumDone { md5: String, sha256: String, path: String },
    // Du cache — klasör boyutu hesaplandı
    DuSizeDone { path: String, size: u64 },
    // Aşamalı & iptal edilebilir arama sonucu akışı
    SearchUpdate {
        gen: u64,
        update: crate::backend::fs_ops::SearchStreamUpdate,
    },
    // Undo sonucu
    UndoDone { message: String, success: bool, restored_paths: Vec<String> },
    // Archive işlemi
    ArchiveDone { success: bool, message: String },
    // Root / Polkit / Sudo yetkilendirme
    RootAuthDone { success: bool, message: String, reload: bool },
    RootAuthWrongPassword,
    FileMadeReadableAndOpen { path: String, readable_path: String },
    // Async dosya önizleme
    PreviewLoaded {
        path: String,
        result: Result<crate::backend::preview::FilePreview, String>,
    },
    // Git repo durumu
    GitStatusLoaded(crate::backend::git::GitStatus),
    // Single-instance IPC: Dışarıdan gelen yeni pencere / sekme yolu
    IpcOpenPath {
        path: String,
        new_window: bool,
    },
    // Async dosya aktarımı tamamlandı
    TransferDone {
        success: bool,
        message: String,
        target_dir: String,
        selected_paths: Vec<String>,
    },
    // Async dosya aktarım ilerleme durumu (id, mesaj, 0.0..=1.0)
    TransferProgress {
        id: String,
        message: String,
        progress: f32,
    },
    // Depolama analiz / duplicate / temizlik sonucu
    StorageMsg(crate::backend::storage_cleaner::StorageAsyncResult),
    // Harici eklenti çalıştırma sonucu
    PluginDone {
        name: String,
        success: bool,
        output: String,
    },
}

static UI_HEARTBEAT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Nemo tarzı tek süreç altında bağımsız çalışan ek pencere (multi-viewport)
pub struct SubWindow {
    pub id: egui::ViewportId,
    pub state: AppState,
    pub tx: Sender<BackendMsg>,
    pub rx: Receiver<BackendMsg>,
    pub last_paste_time: Option<std::time::Instant>,
    pub last_ctrl_time: Option<std::time::Instant>,
    pub is_closed: bool,
}

pub struct ArchExplorer {
    pub theme: ThemeEngine,
    pub state: AppState,

    tx: Sender<BackendMsg>,
    rx: Receiver<BackendMsg>,
    /// Dedicated single-instance IPC receiver; kept across root-window promotion so
    /// closing Window #1 while subwindows exist never drops subsequent CLI opens.
    ipc_rx: Receiver<BackendMsg>,
    runtime: tokio::runtime::Runtime,
    egui_ctx: egui::Context,

    // inotify watcher — drop edilirse izleme durur
    _watcher: Option<notify::RecommendedWatcher>,
    // Aktif izlenen dizinler
    watched_paths: std::collections::HashSet<String>,
    // Periyodik sidebar (disk & adb) taraması
    last_sidebar_refresh: std::time::Instant,
    // Ctrl+V debounce: tuş basma ve tuş bırakma olaylarının çift yapıştırma tetiklemesini önler
    last_paste_time: Option<std::time::Instant>,
    // Ctrl tuşu zamanı: Hızlı klavye vuruşlarında ve xdotool simülasyonunda Ctrl bırakılsa bile kısayolu yakalar
    last_ctrl_time: Option<std::time::Instant>,

    // Nemo tarzı çoklu pencere desteği (Multi-Viewport)
    pub sub_windows: Vec<SubWindow>,
    pub next_window_counter: u64,
    pub smart_memory_consumed: usize,
}

impl ArchExplorer {
    pub fn new(cc: &eframe::CreationContext, initial_path: Option<String>) -> Self {
        Self::new_with_chooser(cc, initial_path, None)
    }

    pub fn new_with_chooser(
        cc: &eframe::CreationContext,
        initial_path: Option<String>,
        chooser_spec: Option<crate::portal::FileChooserSpec>,
    ) -> Self {
        let is_chooser = chooser_spec.is_some();
        // Tema motoru başlat
        let mut theme = ThemeEngine::init();

        // egui_extras image loaders — SVG, gif, webp vs. için şart
        egui_extras::install_image_loaders(&cc.egui_ctx);

        // Font yükleme
        let font_ok = crate::font_loader::load_fonts(&cc.egui_ctx);
        if !font_ok {
            log::warn!("Nerd Font yüklenemedi — ikonlar eksik görünecek");
            log::warn!("Kur: sudo pacman -S ttf-jetbrains-mono-nerd");
        }

        let mut state = AppState::new();
        let effective_initial = initial_path.or_else(|| {
            chooser_spec
                .as_ref()
                .map(|s| s.current_folder.clone())
                .filter(|p| !p.is_empty())
        });
        if let Some(spec) = chooser_spec {
            let chooser_start = effective_initial.as_deref()
                .filter(|p| !p.trim().is_empty())
                .map(|p| crate::portal::resolve_open_dir_and_select(p).0)
                .filter(|p| std::path::Path::new(p).exists())
                .unwrap_or_else(|| {
                    dirs::home_dir()
                        .map(|h| h.to_string_lossy().to_string())
                        .unwrap_or_else(|| "/".to_string())
                });
            // Ana dosya yöneticisinin sekme/oturum geçmişi asla Dosya Seçiciye taşınmasın
            state.tabs = crate::state::TabState::new(chooser_start.clone());
            state.nav = crate::state::NavigationState::with_path(chooser_start.clone());
            state.dual_pane = false;
            state.right_pane = None;
            state.file_chooser = Some(crate::portal::FileChooserState::from_spec(spec));
            state.panels.close_preview();
            state.apply_dir_view_settings(&chooser_start);
        }
        let init_base_theme = if is_chooser {
            theme.resolve_chooser_theme(&state.perf_settings.chooser_theme_id)
        } else {
            theme.active.clone()
        };
        let scaled_init_theme = state.perf_settings.apply_scales_to_theme(&init_base_theme);
        let zf = state.perf_settings.effective_ui_scale(is_chooser);
        if (zf - 1.0).abs() > 0.005 {
            cc.egui_ctx.set_zoom_factor(zf);
        }
        cc.egui_ctx
            .set_style(crate::theme::egui_bridge::aex_to_egui_style(&scaled_init_theme));

        // Async channel & dedicated IPC channel (preserved if root window promotes a subwindow)
        let (tx, rx) = channel::<BackendMsg>();
        let (ipc_tx, ipc_rx) = channel::<BackendMsg>();

        // Tokio runtime (mounts.rs için)
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("Tokio runtime başlatılamadı");

        let mut app = Self {
            theme,
            state,
            tx, rx, ipc_rx, runtime,
            egui_ctx: cc.egui_ctx.clone(),
            _watcher: None,
            watched_paths: std::collections::HashSet::new(),
            last_sidebar_refresh: std::time::Instant::now(),
            last_paste_time: None,
            last_ctrl_time: None,
            sub_windows: Vec::new(),
            next_window_counter: 0,
            smart_memory_consumed: 1,
        };

        // İlk yükleme
        if !is_chooser && app.state.always_root {
            app.state.pending_root_auth = Some(crate::state::RootAuthRequest {
                title: "Her zaman root olarak aç etkin — lütfen şifrenizi girin".to_string(),
                cmd: "true".to_string(),
                args: vec![],
                reload: true,
                auth_type: Some("become_root".to_string()),
                step: 1,
            });
            app.state.pending_root_wrong = false;
        }

        // Single-instance IPC Listener: Başka süreçlerden gelen açma komutlarını karşıla
        // (Dosya seçici pencereleri ana pencere soketini devralmaz.)
        if !is_chooser {
            let ipc_tx = ipc_tx;
            let egui_ctx = app.egui_ctx.clone();
            std::thread::spawn(move || {
            use std::io::{BufRead, BufReader};
            use std::os::unix::net::UnixListener;

            let runtime_dir = std::env::var("XDG_RUNTIME_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| dirs::runtime_dir().unwrap_or_else(|| std::path::PathBuf::from("/tmp")));
            let sock_path = runtime_dir.join("arch-explorer-ipc.sock");

            let listener = match UnixListener::bind(&sock_path) {
                Ok(l) => Some(l),
                Err(_) => {
                    if std::os::unix::net::UnixStream::connect(&sock_path).is_err() {
                        let _ = std::fs::remove_file(&sock_path);
                        UnixListener::bind(&sock_path).ok()
                    } else {
                        None
                    }
                }
            };

            if let Some(listener) = listener {
                for mut stream in listener.incoming().flatten() {
                    use std::io::Write;
                    let mut line = String::new();
                    let read_ok = {
                        let mut reader = BufReader::new(&stream);
                        reader.read_line(&mut line).is_ok()
                    };
                    if read_ok {
                        let trimmed = line.trim().to_string();
                        if !trimmed.is_empty() {
                            // UI event loop canlı mı kontrol et (arka planda donmuşsa yeni süreç açılmasına izin ver)
                            let seq_before = UI_HEARTBEAT_SEQ.load(std::sync::atomic::Ordering::Relaxed);
                            egui_ctx.request_repaint();
                            let mut alive = false;
                            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(220);
                            while std::time::Instant::now() < deadline {
                                if UI_HEARTBEAT_SEQ.load(std::sync::atomic::Ordering::Relaxed) != seq_before {
                                    alive = true;
                                    break;
                                }
                                std::thread::sleep(std::time::Duration::from_millis(12));
                            }
                            if !alive {
                                let _ = writeln!(stream, "STALLED");
                                continue;
                            }
                            let _ = writeln!(stream, "OK");

                            let (new_window, path) = if trimmed.starts_with("TAB ") {
                                (false, trimmed["TAB ".len()..].trim().to_string())
                            } else if trimmed.starts_with("WINDOW ") {
                                (true, trimmed["WINDOW ".len()..].trim().to_string())
                            } else {
                                (true, trimmed)
                            };
                            let clean_path = if path == "__NO_PATH__" { String::new() } else { path };
                            ipc_tx.send(BackendMsg::IpcOpenPath { path: clean_path, new_window }).ok();
                            egui_ctx.request_repaint();
                        }
                    }
                }
            }
            });
        }

        if let Some(ref p) = effective_initial {
            let (open_dir, select_file) = crate::portal::resolve_open_dir_and_select(p);
            if std::path::Path::new(&open_dir).exists() {
                app.state.navigate(open_dir);
                if let Some(sel_p) = select_file {
                    app.state.active_preview_path = Some(sel_p.clone());
                    app.state.pending_select_paths = Some(vec![sel_p]);
                }
            }
        }

        app.load_current_directory();
        Self::load_inactive_pane_directory(&mut app.state, &app.tx);
        app.sync_watchers();
        app.load_sidebar_data();

        // Haftalık sistem paket kontrolü (Arch Linux / Debian bağımlılıkları — haftada 1 kez)
        if !is_chooser && crate::backend::sys_deps::should_run_weekly_check() {
            let dep_tx = app.tx.clone();
            std::thread::spawn(move || {
                let report = crate::backend::sys_deps::check_system_dependencies(true);
                dep_tx.send(BackendMsg::SystemDepsChecked(report)).ok();
            });
        }

        app
    }

    // ── Backend Tasks ────────────────────────────────────────────────────────

    pub fn load_directory_for(state: &mut AppState, tx: &Sender<BackendMsg>) {
        let path = state.nav.current_path.clone();
        if crate::state::is_virtual_location(&path) {
            state.dir.is_loading = false;
            state.needs_reload = false;
            return;
        }
        let hidden = state.dir.show_hidden;
        let tx = tx.clone();

        state.dir.is_loading = true;
        state.needs_reload = false;

        let git_path = path.clone();
        let git_tx = tx.clone();
        std::thread::spawn(move || {
            let status = crate::backend::git::get_git_status_sync(&git_path);
            git_tx.send(BackendMsg::GitStatusLoaded(status)).ok();
        });

        std::thread::spawn(move || {
            if path.starts_with("adb://") {
                if let Some((serial, device_path)) = crate::backend::adb::parse_adb_path(&path) {
                    match crate::backend::adb::list_adb_directory(&serial, &device_path, hidden) {
                        Ok(listing) => {
                            tx.send(BackendMsg::DirectoryLoaded(listing)).ok();
                        }
                        Err(e) => {
                            tx.send(BackendMsg::DirectoryError(e)).ok();
                        }
                    }
                    return;
                }
            }

            // Önce normal dene
            match list_directory(path.clone(), hidden) {
                Ok(listing) => {
                    tx.send(BackendMsg::DirectoryLoaded(listing)).ok();
                }
                Err(e) => {
                    let lower = e.to_lowercase();
                    let is_perm = lower.contains("permission denied")
                        || lower.contains("erişim engellendi")
                        || lower.contains("yetki")
                        || lower.contains("os { code: 13");

                    if is_perm {
                        // 3 Kademeli Yetkilendirme Zinciri:
                        // 0. Önceden girilmiş ve geçerli root şifresi varsa
                        // 1. Sistem Polkit Agent'ını çağır (pkexec)
                        // 2. Bash shell üzerinden pkexec çağır
                        // 3. İkisi de cevap vermez/başarısız olursa dahili şifre diyaloğunu aç!
                        match crate::backend::fs_ops::list_directory_elevated_3tier(&path, hidden) {
                            Ok(listing) => {
                                tx.send(BackendMsg::DirectoryLoaded(listing)).ok();
                                return;
                            }
                            Err(_) => {
                                tx.send(BackendMsg::DirectoryPermissionDenied(path)).ok();
                            }
                        }
                    } else {
                        tx.send(BackendMsg::DirectoryError(e)).ok();
                    }
                }
            }
        });
    }

    pub fn load_current_directory(&mut self) {
        Self::load_directory_for(&mut self.state, &self.tx);
    }

    /// Dual Pane açıkken odakta olmayan (sağ/pasif) panelin klasör içeriğini arka planda yükler.
    pub fn load_inactive_pane_directory(state: &mut AppState, tx: &Sender<BackendMsg>) {
        let Some(ref mut rp) = state.right_pane else { return; };
        let path = rp.nav.current_path.clone();
        if crate::state::is_virtual_location(&path) {
            rp.dir.is_loading = false;
            rp.needs_reload = false;
            return;
        }
        let hidden = rp.dir.show_hidden;
        rp.dir.is_loading = true;
        rp.needs_reload = false;
        let tx = tx.clone();

        std::thread::spawn(move || {
            let res = if path.starts_with("adb://") {
                if let Some((serial, device_path)) = crate::backend::adb::parse_adb_path(&path) {
                    crate::backend::adb::list_adb_directory(&serial, &device_path, hidden)
                } else {
                    Err("Geçersiz ADB yolu".into())
                }
            } else {
                match list_directory(path.clone(), hidden) {
                    Ok(l) => Ok(l),
                    Err(e) => {
                        let lower = e.to_lowercase();
                        let is_perm = lower.contains("permission denied")
                            || lower.contains("erişim engellendi")
                            || lower.contains("yetki")
                            || lower.contains("os { code: 13");
                        if is_perm {
                            crate::backend::fs_ops::list_directory_elevated_3tier(&path, hidden)
                        } else {
                            Err(e)
                        }
                    }
                }
            };
            match res {
                Ok(listing) => {
                    tx.send(BackendMsg::RightPaneDirectoryLoaded(listing)).ok();
                }
                Err(e) => {
                    tx.send(BackendMsg::RightPaneDirectoryError(e)).ok();
                }
            }
        });
    }

    fn apply_mount_done(state: &mut AppState, success: bool, message: String, mount_point: String) -> bool {
        if success {
            state.ntfs_fix_dialog = None;
            state.mount_flow_reset = true;
            if state.panels.active == crate::state::ActivePanel::Mount {
                state.panels.close_modal_or_canvas();
            }
            if state.pending_auto_open_mount.take().is_some() && !mount_point.is_empty() {
                state.panels.close_modal_or_canvas();
                state.navigate(mount_point.clone());
                state.notify.success(format!("Bağlandı ve açıldı: {}", mount_point));
            } else if message.contains("Zaten mounted") {
                state.notify.info(format!("Already mounted: {}", mount_point));
            } else {
                state.notify.success(format!("Mounted: {}", mount_point));
            }
            return true;
        }
        state.pending_auto_open_mount = None;
        state.mount_flow_reset = true;
        if let Some(ref mut dlg) = state.ntfs_fix_dialog {
            dlg.busy = false;
            dlg.error = Some(message.clone());
        } else if crate::backend::mounts::is_ntfs_dirty_or_hibernated(&message) || message == "NTFS3G_MISSING" {
            state.notify.warning("NTFS disk doğrudan bağlanamadı — onarım veya salt-okunur seçenekleri açılıyor.".into());
        } else {
            state.notify.error(message);
        }
        false
    }

    fn apply_mount_needs_ntfs_fix(
        state: &mut AppState,
        device: String,
        label: String,
        reason: String,
        has_ntfsfix: bool,
        auto_open: bool,
    ) {
        state.mount_flow_reset = true;
        let needs_pw = reason.starts_with("PASSWORD_REQUIRED")
            || crate::backend::fs_ops::get_root_password().is_none();
        let existing_pw = state
            .ntfs_fix_dialog
            .as_ref()
            .map(|d| d.password_buf.clone())
            .unwrap_or_default();
        let err_msg = if reason.starts_with("PASSWORD_REQUIRED") {
            Some("Yetkilendirme için yönetici şifresi gerekiyor.".to_string())
        } else {
            None
        };
        state.ntfs_fix_dialog = Some(crate::state::NtfsFixDialogState {
            device: device.clone(),
            label,
            reason,
            has_ntfsfix,
            password_buf: existing_pw,
            show_password: false,
            needs_password: needs_pw,
            error: err_msg,
            busy: false,
            auto_open,
        });
        if has_ntfsfix {
            state.notify.warning(format!("{} için ntfsfix / Windows Hızlı Başlatma uyarısı", device));
        } else {
            state.notify.error(format!("{}: ntfs-3g paketi bulunamadı (pacman -S ntfs-3g)", device));
        }
    }

    fn apply_search_update(
        state: &mut AppState,
        gen: u64,
        update: crate::backend::fs_ops::SearchStreamUpdate,
    ) {
        if gen != state.search.generation || !state.search.active {
            return;
        }
        state.search.scanned_count = update.scanned;
        state.search.estimated_total = update.estimated_total.max(update.scanned.max(1));
        if !update.results.is_empty() || update.done {
            let new_len = update.results.len();
            if new_len > state.search.matched_count {
                state.search.last_match_at = Some(std::time::Instant::now());
            }
            state.search.matched_count = new_len;
            state.dir.entries = std::sync::Arc::new(update.results);
        }
        if update.done {
            state.dir.is_loading = false;
            state.search.cancel_token = None;
            state.search.finished_at = Some(std::time::Instant::now());
        }
    }

    fn process_search_debounce(state: &mut AppState, tx: &Sender<BackendMsg>, ctx: &egui::Context) {
        if let Some(t) = state.pending_search_changed {
            let backend_needed = state.search.uses_backend_search(&state.nav.current_path)
                || state.search.type_filter != crate::backend::fs_ops::SearchTypeFilter::All;
            let debounce_ms = if backend_needed { 140 } else { 80 };
            if t.elapsed() >= std::time::Duration::from_millis(debounce_ms) {
                state.pending_search_changed = None;
                let q = state.pending_search_query.take().unwrap_or_default();
                let opts = state.search.options();
                state.set_dir_type_filter(opts.type_filter);
                let is_local_only = !state.search.uses_backend_search(&state.nav.current_path)
                    && opts.type_filter == crate::backend::fs_ops::SearchTypeFilter::All;
                if is_local_only {
                    state.search.cancel_bg_search();
                    state.search.query = q;
                    state.dir.is_loading = false;
                    state.search.started_at = None;
                    state.search.finished_at = None;
                    if state.search.matched_count > 0 {
                        // Detaylı aramadan hızlı aramaya dönüldüyse mevcut klasör içeriğini tazele
                        state.search.matched_count = 0;
                        state.needs_reload = true;
                    }
                } else if !q.trim().is_empty() || opts.type_filter != crate::backend::fs_ops::SearchTypeFilter::All {
                    let tx = tx.clone();
                    let dir = state.nav.current_path.clone();
                    let query = q.clone();
                    let (gen, cancel) = state.search.begin_bg_search();
                    let ctx_bg = ctx.clone();
                    state.dir.entries = std::sync::Arc::new(Vec::new());
                    state.dir.last_entries_ptr = 0;
                    state.dir.is_loading = true;
                    std::thread::spawn(move || {
                        crate::backend::fs_ops::search_files_streaming(
                            dir,
                            query,
                            opts,
                            None,
                            &cancel,
                            |update| {
                                tx.send(BackendMsg::SearchUpdate { gen, update }).ok();
                                ctx_bg.request_repaint();
                            },
                        );
                    });
                    state.search.query = q;
                } else {
                    state.search.cancel_bg_search();
                    state.search.query.clear();
                    state.needs_reload = true;
                }
            }
        }
    }

    fn listing_matches_path(requested_path: &str, listing_path: &str) -> bool {
        let cur_norm = requested_path.trim_end_matches('/');
        let list_norm = listing_path.trim_end_matches('/');
        cur_norm == list_norm
            || (requested_path.starts_with("trash:") && (listing_path.contains("/.local/share/Trash") || listing_path.starts_with("trash:")))
            || match (std::fs::canonicalize(requested_path), std::fs::canonicalize(listing_path)) {
                (Ok(c1), Ok(c2)) => c1 == c2,
                _ => false,
            }
    }

    fn apply_right_pane_listing(state: &mut AppState, listing: crate::backend::fs_ops::DirectoryListing) {
        let Some(ref mut rp) = state.right_pane else { return; };
        let matches = Self::listing_matches_path(&rp.nav.current_path, &listing.path);
        if matches {
            let path_clean = listing.path.trim_end_matches('/');
            let key = if path_clean.is_empty() { "/" } else { path_clean };
            if let Some(saved_mode) = state.dir_view_modes.get(key) {
                match saved_mode.as_str() {
                    "list" => rp.view_mode = crate::state::ViewMode::List,
                    "grid" => rp.view_mode = crate::state::ViewMode::Grid,
                    "compact" => rp.view_mode = crate::state::ViewMode::Compact,
                    _ => {}
                }
            } else if listing.entries.len() > 25 {
                rp.view_mode = crate::state::ViewMode::List;
            } else {
                rp.view_mode = crate::state::ViewMode::Grid;
            }
            if let Some(&scale) = state.dir_view_scales.get(key) {
                rp.view_scale = scale;
            }
            rp.dir.load_listing(listing);
            rp.tabs.active_mut().entries = Some(std::sync::Arc::clone(&rp.dir.entries));
        }
        rp.dir.is_loading = false;
        rp.needs_reload = false;
    }

    fn apply_right_pane_error(state: &mut AppState, err: String) {
        let Some(ref mut rp) = state.right_pane else { return; };
        rp.dir.is_loading = false;
        rp.needs_reload = false;
        if err == "NEED_PASSWORD" {
            let rpath = rp.nav.current_path.clone();
            rp.dir.load_error = Some("Yetki gerekiyor (Root / Sudo şifresi)".into());
            if state.pending_root_auth.is_none() {
                state.pending_root_auth = Some(crate::state::RootAuthRequest {
                    title: format!("\"{}\" dizinine erişmek için Root (Sudo) yetkisi gerekiyor", rpath),
                    cmd: "ls".to_string(),
                    args: vec![rpath.clone()],
                    reload: true,
                    auth_type: Some(format!("dir_access:{}", rpath)),
                    step: 1,
                });
                state.pending_root_wrong = false;
                state.root_auth_password.clear();
            }
        } else {
            rp.dir.load_error = Some(err);
        }
    }

    fn handle_root_session_expired(state: &mut AppState, ctx: &egui::Context) {
        crate::backend::thumbnails::clear_elevated_cache_files();
        crate::ui::file_grid::invalidate_elevated_ui_caches(ctx);
        state.is_root_active = false;
        state.preview_cache.clear();
        state.preview_loading = None;
        if state.media_player.is_playing {
            if let Some(ref cp) = state.media_player.current_path {
                if std::fs::File::open(cp).is_err() {
                    state.media_player.stop();
                }
            }
        }
        state.notify.warning("🔐 5 dakikalık Root yetki süresi doldu — izin gerektiren klasörlerde tekrar şifre istenecek".into());
        let cur = state.nav.current_path.clone();
        if !cur.starts_with("adb://") && !cur.starts_with("trash:") && std::fs::read_dir(&cur).is_err() {
            state.refresh();
        }
        if let Some(ref mut rp) = state.right_pane {
            let rcur = rp.nav.current_path.clone();
            if !rcur.starts_with("adb://") && !rcur.starts_with("trash:") && std::fs::read_dir(&rcur).is_err() {
                rp.needs_reload = true;
            }
        }
        ctx.request_repaint();
    }

    // ── inotify watcher ──────────────────────────────────────────────────────
    // Sekmelerdeki veya mevcut dizindeki değişiklikleri izler ve ilgili sekmeleri günceller

    pub fn sync_watchers(&mut self) {
        use notify::{Config, RecommendedWatcher, RecursiveMode, Watcher};

        // İzlenmesi gereken tüm dizinleri topla (aktif sekmeler + mevcut yol)
        let mut target_paths: std::collections::HashSet<String> = std::collections::HashSet::new();
        for tab in &self.state.tabs.tabs {
            if !tab.path.starts_with("adb://") && !tab.path.starts_with("trash:") && std::path::Path::new(&tab.path).exists() {
                target_paths.insert(tab.path.clone());
            }
        }
        let cur = &self.state.nav.current_path;
        if !cur.starts_with("adb://") && !cur.starts_with("trash:") && std::path::Path::new(cur).exists() {
            target_paths.insert(cur.clone());
        }

        for sw in &self.sub_windows {
            for tab in &sw.state.tabs.tabs {
                if !tab.path.starts_with("adb://") && !tab.path.starts_with("trash:") && std::path::Path::new(&tab.path).exists() {
                    target_paths.insert(tab.path.clone());
                }
            }
            let cur = &sw.state.nav.current_path;
            if !cur.starts_with("adb://") && !cur.starts_with("trash:") && std::path::Path::new(cur).exists() {
                target_paths.insert(cur.clone());
            }
        }

        if target_paths == self.watched_paths && self._watcher.is_some() {
            return;
        }

        self.watched_paths = target_paths.clone();

        let tx = self.tx.clone();
        let (wtx, wrx) = std::sync::mpsc::channel::<String>();

        let watcher_res = RecommendedWatcher::new(
            move |res: notify::Result<notify::Event>| {
                if let Ok(event) = res {
                    for p in &event.paths {
                        // If a file or folder inside watched dir changes, send its directory!
                        let dir = if p.is_dir() {
                            p.to_string_lossy().to_string()
                        } else if let Some(parent) = p.parent() {
                            parent.to_string_lossy().to_string()
                        } else {
                            p.to_string_lossy().to_string()
                        };
                        wtx.send(dir).ok();
                        // ALSO: If p itself is a folder or file created inside a directory,
                        // p.parent() is the containing folder that must refresh!
                        if let Some(parent) = p.parent() {
                            wtx.send(parent.to_string_lossy().to_string()).ok();
                        }
                    }
                }
            },
            Config::default().with_poll_interval(std::time::Duration::from_millis(500)),
        );

        if let Ok(mut watcher) = watcher_res {
            for p in &target_paths {
                let _ = watcher.watch(std::path::Path::new(p), RecursiveMode::NonRecursive);
            }
            self._watcher = Some(watcher);

            // Debounce thread: 300ms beklendikten sonra DirectoryChanged(changed_dir) gönder
            let ctx = self.egui_ctx.clone();
            std::thread::spawn(move || {
                let mut last = std::time::Instant::now();
                let mut pending_dirs: std::collections::HashSet<String> = std::collections::HashSet::new();
                loop {
                    match wrx.recv_timeout(std::time::Duration::from_millis(50)) {
                        Ok(dir) => {
                            pending_dirs.insert(dir);
                            last = std::time::Instant::now();
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            if !pending_dirs.is_empty() && last.elapsed() > std::time::Duration::from_millis(300) {
                                for dir in pending_dirs.drain() {
                                    tx.send(BackendMsg::DirectoryChanged(dir)).ok();
                                }
                                ctx.request_repaint();
                            }
                        }
                        Err(_) => break, // channel kapandı
                    }
                }
            });
        }
    }

    // ── Du cache ─────────────────────────────────────────────────────────────

    pub fn request_du_size_for(path: String, tx: &Sender<BackendMsg>) {
        let tx = tx.clone();
        std::thread::spawn(move || {
            // Önce cache'den dene
            if let Some(size) = crate::backend::du_cache::get_cached_size(&path) {
                tx.send(BackendMsg::DuSizeDone { path, size }).ok();
                return;
            }
            // Cache miss — hesapla ve cache'e yaz
            let size = crate::backend::du_cache::compute_and_cache(path.clone());
            tx.send(BackendMsg::DuSizeDone { path, size }).ok();
        });
    }

    pub fn request_du_size(&self, path: String) {
        Self::request_du_size_for(path, &self.tx);
    }

    // ── Checksum ─────────────────────────────────────────────────────────────

    pub fn request_checksum_for(path: String, tx: &Sender<BackendMsg>) {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let (md5, sha256) = crate::backend::checksum::compute_checksums(&path);
            tx.send(BackendMsg::ChecksumDone { md5, sha256, path }).ok();
        });
    }

    pub fn request_checksum(&self, path: String) {
        Self::request_checksum_for(path, &self.tx);
    }

    // ── Archive ops ──────────────────────────────────────────────────────────

    pub fn is_supported_archive(path: &str) -> bool {
        let lower = std::path::Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        const SUFFIXES: &[&str] = &[
            ".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst",
            ".tgz", ".tbz2", ".txz", ".tzst",
            ".zip", ".rar", ".7z", ".tar", ".gz", ".bz2", ".xz", ".zst",
        ];
        SUFFIXES.iter().any(|s| lower.ends_with(s))
    }

    pub fn archive_folder_stem(path: &str) -> String {
        let fname = std::path::Path::new(path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("extracted");
        let lower = fname.to_lowercase();
        for ext in [".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst"] {
            if lower.ends_with(ext) && fname.len() > ext.len() {
                return fname[..fname.len() - ext.len()].to_string();
            }
        }
        std::path::Path::new(path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "extracted".into())
    }

    pub fn extract_archive_for(archive_path: String, dest_dir: String, tx: &Sender<BackendMsg>) {
        Self::extract_archive_with_mode(archive_path, dest_dir, true, tx);
    }

    pub fn extract_archive_with_mode(
        archive_path: String,
        dest_dir: String,
        into_subfolder: bool,
        tx: &Sender<BackendMsg>,
    ) {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let ext = std::path::Path::new(&archive_path)
                .extension()
                .map(|e| e.to_str().unwrap_or("").to_lowercase())
                .unwrap_or_default();
            let lower_name = archive_path.to_lowercase();

            let out_dir = if into_subfolder {
                let name = Self::archive_folder_stem(&archive_path);
                let base = dest_dir.trim_end_matches('/');
                let mut cand = format!("{}/{}", base, name);
                let mut i = 2;
                while std::path::Path::new(&cand).exists() {
                    cand = format!("{}/{} ({})", base, name, i);
                    i += 1;
                }
                cand
            } else {
                dest_dir.clone()
            };

            if let Err(e) = std::fs::create_dir_all(&out_dir) {
                let _ = tx.send(BackendMsg::ArchiveDone {
                    success: false,
                    message: format!("Hedef klasör oluşturulamadı: {}", e),
                });
                return;
            }

            let run_cmd = |bin: &str, args: &[&str]| -> Result<std::process::ExitStatus, std::io::Error> {
                std::process::Command::new(bin).args(args).status()
            };
            let is_tar_bundle = ext == "tar"
                || lower_name.ends_with(".tar.gz")
                || lower_name.ends_with(".tar.bz2")
                || lower_name.ends_with(".tar.xz")
                || lower_name.ends_with(".tar.zst")
                || matches!(ext.as_str(), "tgz" | "tbz2" | "txz" | "tzst");

            let over_flag = format!("-o{}", out_dir);
            let rar_dest = format!("{}/", out_dir.trim_end_matches('/'));
            let result = if ext == "rar" {
                match run_cmd("unrar", &["x", "-o+", "-y", &archive_path, &rar_dest]) {
                    Ok(s) if s.success() => Ok(s),
                    _ => match run_cmd("7z", &["x", &archive_path, &over_flag, "-y"]) {
                        Ok(s) if s.success() => Ok(s),
                        _ => run_cmd("bsdtar", &["-xf", &archive_path, "-C", &out_dir]),
                    },
                }
            } else if ext == "zip" {
                match run_cmd("unzip", &["-q", "-o", &archive_path, "-d", &out_dir]) {
                    Ok(s) if s.success() => Ok(s),
                    _ => match run_cmd("7z", &["x", &archive_path, &over_flag, "-y"]) {
                        Ok(s) if s.success() => Ok(s),
                        _ => run_cmd("bsdtar", &["-xf", &archive_path, "-C", &out_dir]),
                    },
                }
            } else if is_tar_bundle {
                match run_cmd("tar", &["xf", &archive_path, "-C", &out_dir]) {
                    Ok(s) if s.success() => Ok(s),
                    _ => run_cmd("bsdtar", &["-xf", &archive_path, "-C", &out_dir]),
                }
            } else {
                match run_cmd("7z", &["x", &archive_path, &over_flag, "-y"]) {
                    Ok(s) if s.success() => Ok(s),
                    _ => run_cmd("bsdtar", &["-xf", &archive_path, "-C", &out_dir]),
                }
            };

            match result {
                Ok(s) if s.success() => {
                    tx.send(BackendMsg::ArchiveDone {
                        success: true,
                        message: format!("Çıkarıldı: {}", out_dir),
                    })
                    .ok();
                }
                Ok(s) => {
                    tx.send(BackendMsg::ArchiveDone {
                        success: false,
                        message: format!("Çıkarma başarısız (exit {})", s.code().unwrap_or(-1)),
                    })
                    .ok();
                }
                Err(e) => {
                    tx.send(BackendMsg::ArchiveDone {
                        success: false,
                        message: format!("Arşiv aracı bulunamadı ({})", e),
                    })
                    .ok();
                }
            }
        });
    }

    pub fn extract_archive(&self, archive_path: String, dest_dir: String) {
        Self::extract_archive_with_mode(archive_path, dest_dir, true, &self.tx);
    }

    pub fn compress_files(&self, paths: Vec<String>, dest: String, format: &str) {
        let tx = self.tx.clone();
        let format = format.to_string();
        std::thread::spawn(move || {
            let files: Vec<&str> = paths.iter().map(|s| s.as_str()).collect();
            let result = match format.as_str() {
                "zip" => std::process::Command::new("zip")
                    .arg("-r").arg(&dest).args(&files).status(),
                "tar.gz" => std::process::Command::new("tar")
                    .arg("czf").arg(&dest).args(&files).status(),
                "tar.bz2" => std::process::Command::new("tar")
                    .arg("cjf").arg(&dest).args(&files).status(),
                "tar.xz" => std::process::Command::new("tar")
                    .arg("cJf").arg(&dest).args(&files).status(),
                "7z" => std::process::Command::new("7z")
                    .arg("a").arg(&dest).args(&files).status(),
                _ => std::process::Command::new("tar")
                    .arg("czf").arg(&dest).args(&files).status(),
            };
            match result {
                Ok(s) if s.success() =>
                    tx.send(BackendMsg::ArchiveDone { success: true,
                        message: format!("Oluşturuldu: {}", dest) }).ok(),
                Ok(_) =>
                    tx.send(BackendMsg::ArchiveDone { success: false,
                        message: "Sıkıştırma başarısız".into() }).ok(),
                Err(e) =>
                    tx.send(BackendMsg::ArchiveDone { success: false,
                        message: format!("Komut bulunamadı: {}", e) }).ok(),
            };
        });
    }

    pub fn execute_async_transfer_for(req: crate::state::TransferRequest, tx: &Sender<BackendMsg>) {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let total_items = req.sources.len().max(1);
            let dest_is_adb = req.dest_dir.starts_with("adb://");
            let any_src_adb = req.sources.iter().any(|s| s.starts_with("adb://"));

            tx.send(BackendMsg::TransferProgress {
                id: "file_transfer".into(),
                message: format!("Aktarım başlıyor… (0/{})", total_items),
                progress: 0.05,
            }).ok();

            if dest_is_adb || any_src_adb {
                let mut transferred = 0;
                let mut err_msg = String::new();
                let mut created_paths = Vec::new();

                for (idx, src) in req.sources.iter().enumerate() {
                    let src_is_adb = src.starts_with("adb://");

                    let current_idx = idx + 1;
                    let prog = (current_idx as f32 / total_items as f32).clamp(0.05, 0.98);
                    let fname = std::path::Path::new(src)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "öğe".to_string());

                    tx.send(BackendMsg::TransferProgress {
                        id: "file_transfer".into(),
                        message: format!("{}/{} aktarılıyor: {}", current_idx, total_items, fname),
                        progress: prog,
                    }).ok();

                    if !src_is_adb && dest_is_adb {
                        // Local -> ADB (adb push)
                        if let Some((serial, dev_dir)) = crate::backend::adb::parse_adb_path(&req.dest_dir) {
                            match crate::backend::adb::adb_push(&serial, src, &dev_dir) {
                                Ok(_) => {
                                    transferred += 1;
                                    if !req.copy {
                                        let _ = std::fs::remove_file(src).or_else(|_| std::fs::remove_dir_all(src));
                                    }
                                    let full_dev = format!("{}/{}", dev_dir.trim_end_matches('/'), fname);
                                    created_paths.push(crate::backend::adb::make_adb_path(&serial, &full_dev));
                                }
                                Err(e) => {
                                    err_msg = e;
                                }
                            }
                        }
                    } else if src_is_adb && !dest_is_adb {
                        // ADB -> Local (adb pull)
                        if let Some((serial, dev_path)) = crate::backend::adb::parse_adb_path(src) {
                            match crate::backend::adb::adb_pull(&serial, &dev_path, &req.dest_dir) {
                                Ok(_) => {
                                    transferred += 1;
                                    if !req.copy {
                                        let _ = crate::backend::adb::adb_delete(&serial, &dev_path);
                                    }
                                    let local_target = format!("{}/{}", req.dest_dir.trim_end_matches('/'), fname);
                                    created_paths.push(local_target);
                                }
                                Err(e) => {
                                    err_msg = e;
                                }
                            }
                        }
                    } else if src_is_adb && dest_is_adb {
                        // ADB -> ADB (telefon içi kopyalama veya taşıma)
                        if let (Some((src_serial, src_dev_p)), Some((dst_serial, dst_dev_p))) = (
                            crate::backend::adb::parse_adb_path(src),
                            crate::backend::adb::parse_adb_path(&req.dest_dir),
                        ) {
                            if src_serial == dst_serial {
                                let full_dst = format!("{}/{}", dst_dev_p.trim_end_matches('/'), fname);
                                let res = if req.copy {
                                    let esc_src = src_dev_p.replace('\'', "'\\''");
                                    let esc_dst = full_dst.replace('\'', "'\\''");
                                    let cmd_str = format!("cp -r -a '{}' '{}' 2>/dev/null || cp -r '{}' '{}'", esc_src, esc_dst, esc_src, esc_dst);
                                    let out = std::process::Command::new("adb")
                                        .args(["-s", &src_serial, "shell", &cmd_str])
                                        .output();
                                    match out {
                                        Ok(o) if o.status.success() => Ok(()),
                                        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
                                        Err(e) => Err(e.to_string()),
                                    }
                                } else {
                                    crate::backend::adb::adb_rename(&src_serial, &src_dev_p, &full_dst)
                                };
                                match res {
                                    Ok(_) => {
                                        transferred += 1;
                                        created_paths.push(crate::backend::adb::make_adb_path(&src_serial, &full_dst));
                                    }
                                    Err(e) => {
                                        err_msg = e;
                                    }
                                }
                            }
                        }
                    }
                }

                if transferred > 0 {
                    let msg = format!("{} öğe başarıyla {}", transferred, if req.copy { "kopyalandı" } else { "aktarıldı" });
                    tx.send(BackendMsg::TransferDone {
                        success: true,
                        message: msg,
                        target_dir: req.dest_dir,
                        selected_paths: created_paths,
                    }).ok();
                } else {
                    let msg = if err_msg.is_empty() { "Aktarım başarısız".to_string() } else { format!("Aktarım hatası: {}", err_msg) };
                    tx.send(BackendMsg::TransferDone {
                        success: false,
                        message: msg,
                        target_dir: req.dest_dir,
                        selected_paths: vec![],
                    }).ok();
                }
                return;
            }

            // Yerel dosya aktarımı — arka planda yüzdeli bildirim ile
            let mut undos = Vec::new();
            let mut created_paths = Vec::new();
            let mut direct_count = 0;
            let mut err_msg = String::new();

            for (idx, src) in req.sources.iter().enumerate() {
                let current_idx = idx + 1;
                let prog = (current_idx as f32 / total_items as f32).clamp(0.05, 0.98);

                let src_path = std::path::Path::new(src);
                if !src_path.exists() { continue; }
                let fname = match src_path.file_name() {
                    Some(n) => n.to_string_lossy().to_string(),
                    None => continue,
                };

                tx.send(BackendMsg::TransferProgress {
                    id: "file_transfer".into(),
                    message: format!("{}/{} aktarılıyor: {}", current_idx, total_items, fname),
                    progress: prog,
                }).ok();

                let dst = req.target_paths.as_ref()
                    .and_then(|t| t.get(idx).cloned())
                    .unwrap_or_else(|| format!("{}/{}", req.dest_dir.trim_end_matches('/'), fname));

                match crate::state::execute_transfer_item(src, &dst, req.copy, crate::state::ConflictChoice::Replace) {
                    Ok(Some(action)) => {
                        eprintln!("[Transfer] Başarılı: {} -> {}", src, dst);
                        action.collect_targets(&mut created_paths);
                        undos.push(action);
                        direct_count += 1;
                    }
                    Ok(None) => {
                        eprintln!("[Transfer] Atlandı (Skip / aynı dosya): {} -> {}", src, dst);
                    }
                    Err(e) => {
                        eprintln!("[Transfer] HATA: {} -> {}, hata: {}", src, dst, e);
                        err_msg = e;
                    }
                }
            }

            if !undos.is_empty() {
                let _ = crate::backend::clipboard::push_undo_batch(undos);
            }

            if direct_count > 0 {
                let msg = format!("{} öğe {} içine {}", direct_count, req.dest_dir, if req.copy { "kopyalandı" } else { "taşındı" });
                eprintln!("[TransferDone] Aktarım tamamlandı: {}", msg);
                tx.send(BackendMsg::TransferDone {
                    success: true,
                    message: msg,
                    target_dir: req.dest_dir,
                    selected_paths: created_paths,
                }).ok();
            } else {
                let msg = if err_msg.is_empty() { "İşlem tamamlanamadı".to_string() } else { format!("Hata: {}", err_msg) };
                eprintln!("[TransferDone] Aktarım başarısız: {}", msg);
                tx.send(BackendMsg::TransferDone {
                    success: false,
                    message: msg,
                    target_dir: req.dest_dir,
                    selected_paths: vec![],
                }).ok();
            }
        });
    }

    pub fn execute_async_transfer(&self, req: crate::state::TransferRequest) {
        Self::execute_async_transfer_for(req, &self.tx);
    }

    // ── Search debounce ──────────────────────────────────────────────────────

    pub fn load_sidebar_data_for(tx: &Sender<BackendMsg>, _runtime: &tokio::runtime::Runtime) {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let bms = get_bookmarks();
            tx.send(BackendMsg::BookmarksLoaded(bms)).ok();

            let drives = get_drives();
            tx.send(BackendMsg::DrivesLoaded(drives)).ok();

            let devs = list_block_devices();
            tx.send(BackendMsg::BlockDevicesLoaded(devs)).ok();

            let adb_devs = crate::backend::adb::list_adb_devices();
            tx.send(BackendMsg::AdbDevicesLoaded(adb_devs)).ok();
        });
    }

    pub fn load_sidebar_data(&mut self) {
        static IS_SIDEBAR_SCANNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if IS_SIDEBAR_SCANNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return; // Önceki tarama henüz bitmedi, thread yığılmasını önle
        }

        let mut senders = vec![self.tx.clone()];
        for sw in &self.sub_windows {
            senders.push(sw.tx.clone());
        }

        std::thread::spawn(move || {
            // Bookmarks
            let bms = get_bookmarks();
            for tx in &senders {
                tx.send(BackendMsg::BookmarksLoaded(bms.clone())).ok();
            }

            // Drives
            let drives = get_drives();
            for tx in &senders {
                tx.send(BackendMsg::DrivesLoaded(drives.clone())).ok();
            }

            // Block devices
            let devs = list_block_devices();
            for tx in &senders {
                tx.send(BackendMsg::BlockDevicesLoaded(devs.clone())).ok();
            }

            // ADB devices
            let adb_devs = crate::backend::adb::list_adb_devices();
            for tx in &senders {
                tx.send(BackendMsg::AdbDevicesLoaded(adb_devs.clone())).ok();
            }

            IS_SIDEBAR_SCANNING.store(false, std::sync::atomic::Ordering::SeqCst);
        });
    }

    pub fn open_new_window(&mut self, initial_path: Option<String>) {
        // Her yeni OS penceresini kendi bağımsız Wayland sürecinde aç:
        // Aynı süreç içi alt viewport (sub_windows) kullanmak, kök pencere kapatıldığında
        // farklı workspace'teki diğer pencerenin kapanan pencere yerine ışınlanmasına neden oluyordu.
        match std::env::current_exe() {
            Ok(exe) => {
                let mut cmd = std::process::Command::new(exe);
                cmd.arg("--standalone");
                if let Some(raw_path) = initial_path.filter(|p| !p.trim().is_empty()) {
                    cmd.arg(raw_path);
                }
                if let Err(err) = cmd.spawn() {
                    self.state.notify.error(format!("Yeni pencere açılamadı: {}", err));
                }
            }
            Err(err) => {
                self.state.notify.error(format!("Uygulama yolu alınamadı: {}", err));
            }
        }
    }

    // ── Process incoming backend messages ────────────────────────────────────

    fn handle_ipc_open_path(&mut self, path: String, new_window: bool) {
        let opt_path = if path.is_empty() || path == "__NO_PATH__" {
            None
        } else {
            Some(path)
        };
        if new_window {
            self.open_new_window(opt_path);
        } else if let Some(p) = opt_path {
            let (open_dir, select_file) = crate::portal::resolve_open_dir_and_select(&p);
            self.state.open_in_new_tab(open_dir);
            if let Some(sel_p) = select_file {
                self.state.active_preview_path = Some(sel_p.clone());
                self.state.pending_select_paths = Some(vec![sel_p]);
            }
            self.state.notify.info("Mevcut oturumda yeni sekme açıldı".into());
        } else {
            self.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }

    fn drain_ipc_messages(&mut self) {
        let mut pending = Vec::new();
        while let Ok(msg) = self.ipc_rx.try_recv() {
            pending.push(msg);
        }
        for msg in pending {
            if let BackendMsg::IpcOpenPath { path, new_window } = msg {
                self.handle_ipc_open_path(path, new_window);
            }
        }
    }

    fn process_messages(&mut self) {
        self.drain_ipc_messages();
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                BackendMsg::DirectoryLoaded(listing) => {
                    // Sekme sıçramasını (tab jumping) önleme:
                    // Yüklenen dizin sonucu ancak şu anki aktif gezinme yoluna veya aktif sekmenin yoluna aitse uygulanır!
                    if Self::listing_matches_path(&self.state.nav.current_path, &listing.path) {
                        self.state.pending_listing = Some(listing);
                    }
                    self.state.dir.is_loading = false;
                }
                BackendMsg::RightPaneDirectoryLoaded(listing) => {
                    Self::apply_right_pane_listing(&mut self.state, listing);
                }
                BackendMsg::RightPaneDirectoryError(err) => {
                    Self::apply_right_pane_error(&mut self.state, err);
                }
                BackendMsg::DirectoryError(e) => {
                    self.state.dir.is_loading = false;
                    let cur = self.state.nav.current_path.clone();
                    if cur.starts_with("adb://") {
                        if let Some((serial, dev_path)) = crate::backend::adb::parse_adb_path(&cur) {
                            if dev_path != "/sdcard" && dev_path != "/" {
                                self.state.notify.warning("Klasör bulunamadı veya silindi, telefon ana dizinine dönülüyor…".into());
                                let fallback = crate::backend::adb::make_adb_path(&serial, "/sdcard");
                                self.state.navigate(fallback);
                                return;
                            }
                        }
                    } else {
                        let is_really_not_found = match std::fs::symlink_metadata(&cur) {
                            Err(err) => err.kind() == std::io::ErrorKind::NotFound,
                            Ok(_) => false,
                        };
                        if is_really_not_found {
                            if let Some(home) = dirs::home_dir() {
                                self.state.notify.warning("Klasör bulunamadı veya silindi, Ana dizine dönülüyor…".into());
                                self.state.navigate(home.to_string_lossy().to_string());
                                return;
                            }
                        }
                    }
                    self.state.pending_error = Some(e);
                }
                BackendMsg::DirectoryPermissionDenied(path) => {
                    self.state.dir.is_loading = false;
                    // Eğer geçerli (5 dk dolmamış) oturum/alt-ağaç şifresi varsa kullanıcıya tekrar sorma!
                    if let Some(cached_pw) = crate::backend::fs_ops::get_root_password_for_path(&path) {
                        let tx = self.tx.clone();
                        let show_hidden = self.state.dir.show_hidden;
                        let path_c = path.clone();
                        std::thread::spawn(move || {
                            match crate::backend::fs_ops::list_directory_with_sudo(path_c.clone(), show_hidden, &cached_pw) {
                                Ok(listing) => {
                                    tx.send(BackendMsg::DirectoryLoaded(listing)).ok();
                                }
                                Err(err) => {
                                    if err == "WRONG_PASSWORD" {
                                        crate::backend::fs_ops::clear_root_password();
                                        tx.send(BackendMsg::RootAuthWrongPassword).ok();
                                    } else {
                                        tx.send(BackendMsg::DirectoryError(err)).ok();
                                    }
                                }
                            }
                        });
                    } else {
                        self.state.pending_root_auth = Some(crate::state::RootAuthRequest {
                            title: format!("\"{}\" dizinine erişmek için Root (Sudo) yetkisi gerekiyor", path),
                            cmd: "ls".to_string(),
                            args: vec![path.clone()],
                            reload: true,
                            auth_type: Some(format!("dir_access:{}", path)),
                            step: 1,
                        });
                        self.state.pending_root_wrong = false;
                        self.state.root_auth_password.clear();
                    }
                }
                BackendMsg::BookmarksLoaded(bms) => {
                    self.state.sidebar.bookmarks = bms;
                }
                BackendMsg::DrivesLoaded(drives) => {
                    self.state.sidebar.drives = drives;
                }
                BackendMsg::BlockDevicesLoaded(devs) => {
                    self.state.sidebar.block_devices = devs;
                }
                BackendMsg::AdbDevicesLoaded(adb_devs) => {
                    self.state.sidebar.adb_devices = adb_devs;
                }
                BackendMsg::MountDone { success, message, mount_point } => {
                    if Self::apply_mount_done(&mut self.state, success, message, mount_point) {
                        self.load_sidebar_data();
                    }
                }
                BackendMsg::UnmountDone { success, message, target } => {
                    if success {
                        self.state.notify.success(format!("Unmounted: {}", target));
                        self.state.mount_flow_reset = true;
                        self.load_sidebar_data();
                        if self.state.nav.current_path.starts_with(&target) {
                            if let Some(home) = dirs::home_dir() {
                                self.state.navigate(home.to_string_lossy().to_string());
                            }
                        }
                    } else {
                        self.state.notify.error(format!("Unmount failed: {}", message));
                    }
                }
                BackendMsg::TerminalOutput { lines, sync_nav } => {
                    self.state.terminal.is_running = false;
                    for line in lines {
                        self.state.terminal.history.push(line);
                    }
                    self.state.terminal.scroll_to_bottom = true;
                    if let Some(path) = sync_nav {
                        self.state.navigate(path);
                    }
                }
                BackendMsg::MountNeedsPassword {
                    device,
                    label,
                    error,
                } => {
                    self.state.pending_mount_password = Some((device, label, error));
                    if self.state.panels.active != crate::state::ActivePanel::Mount {
                        self.state.panels.open_mount();
                    }
                }
                BackendMsg::MountWrongPassword { device, label } => {
                    self.state.pending_mount_wrong = Some((device, label));
                    if let Some(ref mut dlg) = self.state.ntfs_fix_dialog {
                        dlg.busy = false;
                        dlg.needs_password = true;
                        dlg.error = Some("Hatalı yönetici (sudo) şifresi — tekrar deneyin.".into());
                    }
                }
                BackendMsg::MountNeedsNtfsFix { device, label, reason, has_ntfsfix, auto_open } => {
                    Self::apply_mount_needs_ntfs_fix(&mut self.state, device, label, reason, has_ntfsfix, auto_open);
                }
                BackendMsg::DiskRenameDone { success, message, .. } => {
                    if let Some(ref mut dlg) = self.state.disk_rename_dialog {
                        dlg.busy = false;
                        if success {
                            self.state.disk_rename_dialog = None;
                        } else {
                            dlg.error = Some(message.clone());
                        }
                    }
                    if success {
                        self.state.notify.success(message);
                        self.load_sidebar_data();
                    } else {
                        self.state.notify.error(message);
                    }
                }
                BackendMsg::DiskRenameNeedsPassword { device, error } => {
                    if let Some(ref mut dlg) = self.state.disk_rename_dialog {
                        if dlg.device == device {
                            dlg.busy = false;
                            dlg.needs_password = true;
                            dlg.error = Some(if error.is_empty() {
                                "Disk adını değiştirmek için yönetici (sudo) şifresi gerekiyor".into()
                            } else {
                                error
                            });
                        }
                    }
                }
                BackendMsg::SystemDepsChecked(report) => {
                    let req_miss = report.missing_required_count();
                    let rec_miss = report.missing_recommended_count();
                    if req_miss > 0 {
                        self.state.notify.warning(format!(
                            "Haftalık kontrol: {} zorunlu sistem paketi eksik!",
                            req_miss
                        ));
                        self.state.show_sys_deps_modal = true;
                    } else if rec_miss > 0 {
                        self.state.notify.info(format!(
                            "Haftalık paket kontrolü: {} önerilen sistem paketi eksik (Ayarlar → Hakkında'dan kurulum komutunu görebilirsin)",
                            rec_miss
                        ));
                    }
                    self.state.sys_deps_report = Some(report);
                }
                BackendMsg::DirectoryChanged(changed_dir) => {
                    // inotify — bir klasörde değişiklik oldu, ilgili sekmeleri ve aktif görünümü otomatik yenile
                    let cur_norm = self.state.nav.current_path.trim_end_matches('/');
                    let chg_norm = changed_dir.trim_end_matches('/');

                    let matches_current = cur_norm == chg_norm
                        || std::fs::canonicalize(cur_norm).map(|c| c.to_string_lossy().trim_end_matches('/').to_string()).unwrap_or_default()
                           == std::fs::canonicalize(chg_norm).map(|c| c.to_string_lossy().trim_end_matches('/').to_string()).unwrap_or_default();

                    let backend_search_active = self.state.search.active
                        && (self.state.search.uses_backend_search(&self.state.nav.current_path)
                            || self.state.search.type_filter != crate::backend::fs_ops::SearchTypeFilter::All);
                    if matches_current && !backend_search_active {
                        self.state.needs_reload = true;
                        self.sync_watchers();
                    }

                    // Arka plandaki diğer sekmelerin önbelleğini de geçersiz kıl ki o sekmeye geçildiğinde eski liste kalmasın
                    for tab in &mut self.state.tabs.tabs {
                        let tab_norm = tab.path.trim_end_matches('/');
                        if tab_norm == chg_norm {
                            tab.entries = None;
                        }
                    }

                    // Alt pencereleri de (sub_windows) kontrol et ve gerekirse yenile
                    for sw in &mut self.sub_windows {
                        let sw_norm = sw.state.nav.current_path.trim_end_matches('/');
                        if sw_norm == chg_norm {
                            sw.state.needs_reload = true;
                        }
                        for tab in &mut sw.state.tabs.tabs {
                            if tab.path.trim_end_matches('/') == chg_norm {
                                tab.entries = None;
                            }
                        }
                    }

                    // Du cache ve preview cache'i invalidate et
                    crate::backend::du_cache::invalidate(&changed_dir);
                    self.state.du_sizes.remove(&changed_dir);
                    self.state.preview_cache.remove(&changed_dir);
                    if let Some(parent) = std::path::Path::new(&changed_dir).parent() {
                        let p_str = parent.to_string_lossy().to_string();
                        crate::backend::du_cache::invalidate(&p_str);
                        self.state.du_sizes.remove(&p_str);
                        self.state.preview_cache.remove(&p_str);
                    }
                    for sw in &mut self.sub_windows {
                        sw.state.du_sizes.remove(&changed_dir);
                        sw.state.preview_cache.remove(&changed_dir);
                    }
                }
                BackendMsg::ChecksumDone { md5, sha256, path } => {
                    self.state.pending_checksum = Some((path, md5, sha256));
                }
                BackendMsg::DuSizeDone { path, size } => {
                    self.state.du_sizes.insert(path, size);
                }
                BackendMsg::SearchUpdate { gen, update } => {
                    Self::apply_search_update(&mut self.state, gen, update);
                }
                BackendMsg::UndoDone { message, success, restored_paths } => {
                    if success {
                        self.state.notify.success(message);
                        self.state.needs_reload = true;
                        if !restored_paths.is_empty() {
                            let cur = self.state.nav.current_path.trim_end_matches('/');
                            let matching_in_cur: Vec<String> = restored_paths.iter()
                                .filter(|p| {
                                    std::path::Path::new(p)
                                        .parent()
                                        .map(|parent| parent.to_string_lossy().trim_end_matches('/') == cur)
                                        .unwrap_or(false)
                                })
                                .cloned()
                                .collect();

                            if !matching_in_cur.is_empty() {
                                self.state.select_paths_and_queue(matching_in_cur);
                            } else if let Some(first) = restored_paths.first() {
                                if let Some(parent) = std::path::Path::new(first).parent() {
                                    let parent_str = parent.to_string_lossy().to_string();
                                    self.state.navigate(parent_str);
                                    self.state.select_paths_and_queue(restored_paths);
                                }
                            }
                        }
                    } else {
                        self.state.notify.warning(message);
                    }
                }
                BackendMsg::ArchiveDone { success, message } => {
                    if success {
                        self.state.notify.success(message);
                        self.state.needs_reload = true;
                    } else {
                        self.state.notify.error(message);
                    }
                }
                BackendMsg::RootAuthDone { success, message, reload } => {
                    self.state.root_auth_loading = false;
                    if success {
                        self.state.notify.success(message);
                        self.state.is_root_active = true;
                        if reload {
                            self.state.refresh();
                        }
                    } else {
                        self.state.notify.error(message);
                    }
                    self.state.pending_root_auth = None;
                    self.state.pending_root_wrong = false;
                    self.state.root_auth_password.clear();
                }
                BackendMsg::RootAuthWrongPassword => {
                    self.state.pending_root_wrong = true;
                    self.state.root_auth_loading = false;
                }
                BackendMsg::FileMadeReadableAndOpen { path, readable_path } => {
                    self.state.selection.select_only(path.clone());
                    self.state.active_preview_path = Some(path.clone());
                    let _ = crate::backend::open_with::open_file_smart(&readable_path);
                }
                BackendMsg::PreviewLoaded { path, result } => {
                    if self.state.preview_loading.as_deref() == Some(&path) {
                        self.state.preview_loading = None;
                    }
                    self.state.insert_preview_cache(path, result);
                }
                BackendMsg::GitStatusLoaded(status) => {
                    self.state.git_status = status;
                }
                BackendMsg::IpcOpenPath { path, new_window } => {
                    let opt_path = if path.is_empty() || path == "__NO_PATH__" { None } else { Some(path) };
                    if new_window {
                        self.open_new_window(opt_path);
                    } else if let Some(p) = opt_path {
                        self.state.open_in_new_tab(p);
                        self.state.notify.info("Mevcut oturumda yeni sekme açıldı".into());
                    }
                }
                BackendMsg::TransferProgress { id, message, progress } => {
                    self.state.notify.update_progress(&id, message, progress);
                }
                BackendMsg::TransferDone { success, message, target_dir, selected_paths } => {
                    eprintln!("[TransferDone Msg] success: {}, msg: {}, target: {}, selected: {:?}", success, message, target_dir, selected_paths);
                    self.state.notify.finish_progress("file_transfer", message, success);
                    if success {
                        // Taşınan/kesilen veya kopyalanan dosyaların eski seçim izlerini temizle
                        let cur_existing: std::collections::HashSet<String> = self.state.dir.entries.iter().map(|e| e.path.clone()).collect();
                        self.state.selection.selected.retain(|p| cur_existing.contains(p));

                        // Aktarılan dosyaların önizleme önbelleğini temizle (stale "Bulunamadı" hataları silinir)
                        for p in &selected_paths {
                            self.state.preview_cache.remove(p);
                        }
                        if let Some(ref loading) = self.state.preview_loading {
                            if selected_paths.contains(loading) {
                                self.state.preview_loading = None;
                            }
                        }

                        // Hedef klasörün ve ebeveyninin önbelleklerini temizle (öğe sayısı ve boyutu anında güncellensin!)
                        crate::backend::du_cache::invalidate(&target_dir);
                        self.state.du_sizes.remove(&target_dir);
                        self.state.preview_cache.remove(&target_dir);
                        if let Some(parent) = std::path::Path::new(&target_dir).parent() {
                            let p_str = parent.to_string_lossy().to_string();
                            crate::backend::du_cache::invalidate(&p_str);
                            self.state.du_sizes.remove(&p_str);
                            self.state.preview_cache.remove(&p_str);
                        }

                        // Sekmelerin önbelleklenmiş girdi listesini geçersiz kıl (her sekme taze disk listesini okusun)
                        for tab in &mut self.state.tabs.tabs {
                            tab.entries = None;
                        }
                        if let Some(ref mut right_pane) = self.state.right_pane {
                            for tab in &mut right_pane.tabs.tabs {
                                tab.entries = None;
                            }
                        }

                        let cur = self.state.nav.current_path.trim_end_matches('/');
                        let tgt = target_dir.trim_end_matches('/');
                        if cur == tgt && !selected_paths.is_empty() {
                            self.state.select_paths_and_queue(selected_paths);
                        }
                    }
                    self.state.dir.is_loading = false;
                    self.state.refresh();
                    self.load_current_directory();
                }
                BackendMsg::StorageMsg(res) => {
                    crate::ui::storage_view::apply_async_result(&mut self.state, res);
                }
                BackendMsg::PluginDone { name, success, output } => {
                    apply_plugin_done(&mut self.state, name, success, output);
                }
            }
        }
    }

    fn handle_subwindow_message(sw: &mut SubWindow, msg: BackendMsg) {
        match msg {
            BackendMsg::DirectoryLoaded(listing) => {
                if Self::listing_matches_path(&sw.state.nav.current_path, &listing.path) {
                    sw.state.pending_listing = Some(listing);
                }
                sw.state.dir.is_loading = false;
            }
            BackendMsg::RightPaneDirectoryLoaded(listing) => {
                Self::apply_right_pane_listing(&mut sw.state, listing);
            }
            BackendMsg::RightPaneDirectoryError(err) => {
                Self::apply_right_pane_error(&mut sw.state, err);
            }
            BackendMsg::DirectoryError(e) => {
                sw.state.dir.is_loading = false;
                let cur = sw.state.nav.current_path.clone();
                if cur.starts_with("adb://") {
                    if let Some((serial, dev_path)) = crate::backend::adb::parse_adb_path(&cur) {
                        if dev_path != "/sdcard" && dev_path != "/" {
                            sw.state.notify.warning("Klasör bulunamadı veya silindi, telefon ana dizinine dönülüyor…".into());
                            let fallback = crate::backend::adb::make_adb_path(&serial, "/sdcard");
                            sw.state.navigate(fallback);
                            return;
                        }
                    }
                } else {
                    let is_really_not_found = match std::fs::symlink_metadata(&cur) {
                        Err(err) => err.kind() == std::io::ErrorKind::NotFound,
                        Ok(_) => false,
                    };
                    if is_really_not_found {
                        if let Some(home) = dirs::home_dir() {
                            sw.state.notify.warning("Klasör bulunamadı veya silindi, Ana dizine dönülüyor…".into());
                            sw.state.navigate(home.to_string_lossy().to_string());
                            return;
                        }
                    }
                }
                sw.state.pending_error = Some(e);
            }
            BackendMsg::DirectoryPermissionDenied(path) => {
                sw.state.dir.is_loading = false;
                if let Some(cached_pw) = crate::backend::fs_ops::get_root_password_for_path(&path) {
                    let tx = sw.tx.clone();
                    let show_hidden = sw.state.dir.show_hidden;
                    let path_c = path.clone();
                    std::thread::spawn(move || {
                        match crate::backend::fs_ops::list_directory_with_sudo(path_c.clone(), show_hidden, &cached_pw) {
                            Ok(listing) => {
                                tx.send(BackendMsg::DirectoryLoaded(listing)).ok();
                            }
                            Err(err) => {
                                if err == "WRONG_PASSWORD" {
                                    crate::backend::fs_ops::clear_root_password();
                                    tx.send(BackendMsg::RootAuthWrongPassword).ok();
                                } else {
                                    tx.send(BackendMsg::DirectoryError(err)).ok();
                                }
                            }
                        }
                    });
                } else {
                    sw.state.pending_root_auth = Some(crate::state::RootAuthRequest {
                        title: format!("\"{}\" dizinine erişmek için Root (Sudo) yetkisi gerekiyor", path),
                        cmd: "ls".to_string(),
                        args: vec![path.clone()],
                        reload: true,
                        auth_type: Some(format!("dir_access:{}", path)),
                        step: 1,
                    });
                    sw.state.pending_root_wrong = false;
                    sw.state.root_auth_password.clear();
                }
            }
            BackendMsg::BookmarksLoaded(bms) => {
                sw.state.sidebar.bookmarks = bms;
            }
            BackendMsg::DrivesLoaded(drives) => {
                sw.state.sidebar.drives = drives;
            }
            BackendMsg::BlockDevicesLoaded(devs) => {
                sw.state.sidebar.block_devices = devs;
            }
            BackendMsg::AdbDevicesLoaded(adb_devs) => {
                sw.state.sidebar.adb_devices = adb_devs;
            }
            BackendMsg::MountDone { success, message, mount_point } => {
                Self::apply_mount_done(&mut sw.state, success, message, mount_point);
            }
            BackendMsg::UnmountDone { success, message, target } => {
                if success {
                    sw.state.notify.success(format!("Unmounted: {}", target));
                    sw.state.mount_flow_reset = true;
                    if sw.state.nav.current_path.starts_with(&target) {
                        if let Some(home) = dirs::home_dir() {
                            sw.state.navigate(home.to_string_lossy().to_string());
                        }
                    }
                } else {
                    sw.state.notify.error(format!("Unmount failed: {}", message));
                }
            }
            BackendMsg::TerminalOutput { lines, sync_nav } => {
                sw.state.terminal.is_running = false;
                for line in lines {
                    sw.state.terminal.history.push(line);
                }
                sw.state.terminal.scroll_to_bottom = true;
                if let Some(path) = sync_nav {
                    sw.state.navigate(path);
                }
            }
            BackendMsg::MountNeedsPassword { device, label, error } => {
                sw.state.pending_mount_password = Some((device, label, error));
                if sw.state.panels.active != crate::state::ActivePanel::Mount {
                    sw.state.panels.open_mount();
                }
            }
            BackendMsg::MountWrongPassword { device, label } => {
                sw.state.pending_mount_wrong = Some((device, label));
                if let Some(ref mut dlg) = sw.state.ntfs_fix_dialog {
                    dlg.busy = false;
                    dlg.needs_password = true;
                    dlg.error = Some("Hatalı yönetici (sudo) şifresi — tekrar deneyin.".into());
                }
            }
            BackendMsg::MountNeedsNtfsFix { device, label, reason, has_ntfsfix, auto_open } => {
                Self::apply_mount_needs_ntfs_fix(&mut sw.state, device, label, reason, has_ntfsfix, auto_open);
            }
            BackendMsg::DiskRenameDone { success, message, .. } => {
                if let Some(ref mut dlg) = sw.state.disk_rename_dialog {
                    dlg.busy = false;
                    if success {
                        sw.state.disk_rename_dialog = None;
                    } else {
                        dlg.error = Some(message.clone());
                    }
                }
                if success {
                    sw.state.notify.success(message);
                    if let Ok(rt) = tokio::runtime::Runtime::new() {
                        Self::load_sidebar_data_for(&sw.tx, &rt);
                    }
                } else {
                    sw.state.notify.error(message);
                }
            }
            BackendMsg::DiskRenameNeedsPassword { device, error } => {
                if let Some(ref mut dlg) = sw.state.disk_rename_dialog {
                    if dlg.device == device {
                        dlg.busy = false;
                        dlg.needs_password = true;
                        dlg.error = Some(error);
                    }
                }
            }
            BackendMsg::SystemDepsChecked(report) => {
                sw.state.sys_deps_report = Some(report);
            }
            BackendMsg::DirectoryChanged(changed_dir) => {
                let cur_norm = sw.state.nav.current_path.trim_end_matches('/');
                let chg_norm = changed_dir.trim_end_matches('/');
                let matches_current = cur_norm == chg_norm
                    || std::fs::canonicalize(cur_norm).map(|c| c.to_string_lossy().trim_end_matches('/').to_string()).unwrap_or_default()
                       == std::fs::canonicalize(chg_norm).map(|c| c.to_string_lossy().trim_end_matches('/').to_string()).unwrap_or_default();
                if matches_current {
                    sw.state.needs_reload = true;
                }
                for tab in &mut sw.state.tabs.tabs {
                    let tab_norm = tab.path.trim_end_matches('/');
                    if tab_norm == chg_norm {
                        tab.entries = None;
                    }
                }
                crate::backend::du_cache::invalidate(&changed_dir);
            }
            BackendMsg::ChecksumDone { md5, sha256, path } => {
                sw.state.pending_checksum = Some((path, md5, sha256));
            }
            BackendMsg::DuSizeDone { path, size } => {
                sw.state.du_sizes.insert(path, size);
            }
            BackendMsg::SearchUpdate { gen, update } => {
                Self::apply_search_update(&mut sw.state, gen, update);
            }
            BackendMsg::UndoDone { message, success, restored_paths } => {
                if success {
                    sw.state.notify.success(message);
                    sw.state.needs_reload = true;
                    if !restored_paths.is_empty() {
                        let cur = sw.state.nav.current_path.trim_end_matches('/');
                        let matching_in_cur: Vec<String> = restored_paths.iter()
                            .filter(|p| {
                                std::path::Path::new(p)
                                    .parent()
                                    .map(|parent| parent.to_string_lossy().trim_end_matches('/') == cur)
                                    .unwrap_or(false)
                            })
                            .cloned()
                            .collect();
                        if !matching_in_cur.is_empty() {
                            sw.state.select_paths_and_queue(matching_in_cur);
                        } else if let Some(first) = restored_paths.first() {
                            if let Some(parent) = std::path::Path::new(first).parent() {
                                let parent_str = parent.to_string_lossy().to_string();
                                sw.state.navigate(parent_str);
                                sw.state.select_paths_and_queue(restored_paths);
                            }
                        }
                    }
                } else {
                    sw.state.notify.warning(message);
                }
            }
            BackendMsg::ArchiveDone { success, message } => {
                if success {
                    sw.state.notify.success(message);
                    sw.state.needs_reload = true;
                } else {
                    sw.state.notify.error(message);
                }
            }
            BackendMsg::RootAuthDone { success, message, reload } => {
                sw.state.root_auth_loading = false;
                if success {
                    sw.state.notify.success(message);
                    sw.state.is_root_active = true;
                    if reload {
                        sw.state.refresh();
                    }
                } else {
                    sw.state.notify.error(message);
                }
                sw.state.pending_root_auth = None;
                sw.state.pending_root_wrong = false;
                sw.state.root_auth_password.clear();
            }
            BackendMsg::RootAuthWrongPassword => {
                sw.state.pending_root_wrong = true;
                sw.state.root_auth_loading = false;
            }
            BackendMsg::FileMadeReadableAndOpen { path, readable_path } => {
                sw.state.selection.select_only(path.clone());
                sw.state.active_preview_path = Some(path.clone());
                let _ = crate::backend::open_with::open_file_smart(&readable_path);
            }
            BackendMsg::PreviewLoaded { path, result } => {
                if sw.state.preview_loading.as_deref() == Some(&path) {
                    sw.state.preview_loading = None;
                }
                sw.state.insert_preview_cache(path, result);
            }
            BackendMsg::GitStatusLoaded(status) => {
                sw.state.git_status = status;
            }
            BackendMsg::IpcOpenPath { path, .. } => {
                sw.state.open_in_new_tab(path);
            }
            BackendMsg::TransferProgress { id, message, progress } => {
                sw.state.notify.update_progress(&id, message, progress);
            }
            BackendMsg::TransferDone { success, message, target_dir, selected_paths } => {
                sw.state.notify.finish_progress("file_transfer", message, success);
                if success {
                    let cur_existing: std::collections::HashSet<String> = sw.state.dir.entries.iter().map(|e| e.path.clone()).collect();
                    sw.state.selection.selected.retain(|p| cur_existing.contains(p));
                    for p in &selected_paths {
                        sw.state.preview_cache.remove(p);
                    }
                    if let Some(ref loading) = sw.state.preview_loading {
                        if selected_paths.contains(loading) {
                            sw.state.preview_loading = None;
                        }
                    }
                    crate::backend::du_cache::invalidate(&target_dir);
                    sw.state.du_sizes.remove(&target_dir);
                    sw.state.preview_cache.remove(&target_dir);
                    if let Some(parent) = std::path::Path::new(&target_dir).parent() {
                        let p_str = parent.to_string_lossy().to_string();
                        crate::backend::du_cache::invalidate(&p_str);
                        sw.state.du_sizes.remove(&p_str);
                        sw.state.preview_cache.remove(&p_str);
                    }
                    for tab in &mut sw.state.tabs.tabs {
                        tab.entries = None;
                    }
                    if let Some(ref mut right_pane) = sw.state.right_pane {
                        for tab in &mut right_pane.tabs.tabs {
                            tab.entries = None;
                        }
                    }
                    let cur = sw.state.nav.current_path.trim_end_matches('/');
                    let tgt = target_dir.trim_end_matches('/');
                    if cur == tgt && !selected_paths.is_empty() {
                        sw.state.select_paths_and_queue(selected_paths);
                    }
                }
                sw.state.dir.is_loading = false;
                sw.state.refresh();
                Self::load_directory_for(&mut sw.state, &sw.tx);
            }
            BackendMsg::StorageMsg(res) => {
                crate::ui::storage_view::apply_async_result(&mut sw.state, res);
            }
            BackendMsg::PluginDone { name, success, output } => {
                apply_plugin_done(&mut sw.state, name, success, output);
            }
        }
    }
}

fn apply_plugin_done(state: &mut AppState, name: String, success: bool, output: String) {
    let first_line = output.trim().lines().next().unwrap_or("").trim().to_string();
    if success {
        if first_line.is_empty() {
            state.notify.success(format!("Eklenti tamamlandı: {}", name));
        } else {
            state.notify.success(format!("{}: {}", name, first_line));
        }
        state.needs_reload = true;
    } else {
        let msg = if first_line.is_empty() {
            format!("Eklenti başarısız: {}", name)
        } else {
            format!("{} hata: {}", name, first_line)
        };
        state.notify.error(msg);
    }
    state.plugin_last_output = Some((name, success, output));
}

impl eframe::App for ArchExplorer {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        UI_HEARTBEAT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // 0. Root pencere kapatılmak istendiğinde
        if ctx.input(|i| i.viewport().close_requested()) {
            if let Some(ref mut fc) = self.state.file_chooser {
                if !fc.finished {
                    fc.finished = true;
                    crate::portal::write_chooser_result(
                        &fc.spec,
                        &crate::portal::FileChooserResult {
                            accepted: false,
                            paths: Vec::new(),
                            current_filter: None,
                        },
                    );
                }
            } else {
                crate::state::record_window_closed(&self.state);
                crate::backend::clipboard::handoff_clipboard_before_exit();
            }
        }

        ctx.style_mut(|s| {
            s.interaction.resize_grab_radius_side = 12.0_f32;
        });

        // Scroll hızını 2.5 kat artır — ctrl+scroll zoom'u etkilememek için
        // normal scroll'a özel uygula
        ctx.input_mut(|i| {
            if !i.modifiers.ctrl {
                i.smooth_scroll_delta *= 2.5;
            }
        });

        // 0. 5 dakikalık Root yetki süresini denetle (dolduğunda önbelleği sıfırla ve korumalı alanı tekrar kilitle)
        if crate::backend::fs_ops::take_root_expired_flag() {
            Self::handle_root_session_expired(&mut self.state, ctx);
            for sw in &mut self.sub_windows {
                Self::handle_root_session_expired(&mut sw.state, ctx);
            }
        }

        // 1. Gelen backend mesajlarını işle
        self.process_messages();

        // 2. Pending state'leri uygula
        self.state.apply_pending();

        // State'ten yeni pencere açma isteği geldi mi?
        if let Some(target) = self.state.pending_new_window.take() {
            self.open_new_window(target);
        }

        if self.state.terminal.is_running {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if self.state.preview_loading.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }

        // ── Ctrl+Scroll zoom ─────────────────────────────────────────────
        // ui.input() içinde değil, ctx.input() ile — her frame bir kere çalışır
        let old_scale = self.state.view_scale;
        ctx.input(|i| {
            if i.modifiers.ctrl {
                let delta = i.raw_scroll_delta.y;
                if delta.abs() > 0.1 {
                    let step = (delta / 53.0).clamp(-0.5, 0.5) * 0.15;
                    self.state.view_scale = (self.state.view_scale + step).clamp(crate::state::MIN_VIEW_SCALE, 2.5);
                } else {
                    let zd = i.zoom_delta();
                    if (zd - 1.0).abs() > 0.001 {
                        self.state.view_scale = (self.state.view_scale * zd).clamp(crate::state::MIN_VIEW_SCALE, 2.5);
                    }
                }
            }
        });
        if (self.state.view_scale - old_scale).abs() > 0.001 {
            self.state.set_view_scale_for_current_dir(self.state.view_scale);
        }

        // 3. Yeniden yükleme gerekiyor mu?
        if self.state.needs_reload {
            if !self.state.dir.is_loading {
                self.sync_watchers(); // inotify — açık sekmelerdeki dizinleri ve aktif gezinme yolunu izle
                self.load_current_directory();
            }
        }
        if self.state.right_pane.as_ref().map_or(false, |rp| rp.needs_reload && !rp.dir.is_loading) {
            Self::load_inactive_pane_directory(&mut self.state, &self.tx);
        }

        // Periyodik cihaz/sidebar taraması (15 saniyede bir ADB & diskler, çakışmasız)
        if self.last_sidebar_refresh.elapsed() > std::time::Duration::from_secs(15) {
            self.last_sidebar_refresh = std::time::Instant::now();
            self.load_sidebar_data();
        }

        // 3b. Search debounce — 280ms sonra tetikle
        Self::process_search_debounce(&mut self.state, &self.tx, ctx);

        // 3c. Checksum request
        if let Some(path) = self.state.pending_checksum_request.take() {
            self.request_checksum(path);
        }

        // 3d. Pending extract
        if let Some(req) = self.state.pending_extract.take() {
            if !req.into_subfolder {
                Self::extract_archive_with_mode(req.archive_path, req.dest_dir, false, &self.tx);
            } else {
                let name = Self::archive_folder_stem(&req.archive_path);
                let target_out = format!("{}/{}", req.dest_dir.trim_end_matches('/'), name);

                if std::path::Path::new(&target_out).exists() {
                    let (dst_sz, dst_mod, _) = crate::state::get_file_summary(&target_out);
                    let (src_sz, src_mod, _) = crate::state::get_file_summary(&req.archive_path);
                    self.state.conflict_dialog = Some(crate::state::ConflictDialogState {
                        queue: vec![crate::state::ConflictItem {
                            src_path: req.archive_path.clone(),
                            dest_path: target_out.clone(),
                            is_copy: true,
                            is_dir: true,
                            src_size: src_sz,
                            dest_size: dst_sz,
                            src_modified: src_mod,
                            dest_modified: dst_mod,
                            extract_archive_on_resolve: true,
                        }],
                        current_idx: 0,
                        apply_to_all: false,
                        policy_file: None,
                        policy_dir: None,
                        completed_undo_actions: Vec::new(),
                        dest_dir: req.dest_dir.clone(),
                    });
                } else {
                    Self::extract_archive_with_mode(req.archive_path, req.dest_dir, true, &self.tx);
                }
            }
        }

        // 3e. Du size request
        if let Some(path) = self.state.pending_du_request.take() {
            self.request_du_size(path);
        }

        // 3e2. Async Transfer request
        if let Some(req) = self.state.pending_transfer.take() {
            self.execute_async_transfer(req);
        }

        // 3f. Checksum result → open dialog (unless Properties panel is handling it)
        if !matches!(self.state.panels.active, crate::state::ActivePanel::Properties(_)) {
            if let Some((path, md5, sha256)) = self.state.pending_checksum.take() {
                self.state.panels.open_checksum(path, md5, sha256);
            }
        }

        // 4. Bildirim süreleri tick
        self.state.notify.tick();

        // 5. Harici tema hot-reload (.aex / theme.scss / theme.lua / Theme Studio canlı senkronu)
        let studio_open = crate::ui::theme_studio_window::is_studio_heartbeat_active();
        self.theme.tick_hot_reload(ctx);
        self.theme.tick_studio_preview_hot_reload(ctx, studio_open);
        if self.state.file_chooser.is_some() {
            self.theme
                .tick_chooser_hot_reload(&self.state.perf_settings.chooser_theme_id, ctx);
        }
        let perf_sync_id = egui::Id::new("perf_settings_sync_ts");
        let last_perf_check = ctx.data_mut(|d| d.get_temp::<f64>(perf_sync_id).unwrap_or(-10.0));
        let now_t = ctx.input(|i| i.time);
        let perf_interval = if studio_open { 0.08 } else { 0.45 };
        if now_t - last_perf_check >= perf_interval {
            ctx.data_mut(|d| d.insert_temp(perf_sync_id, now_t));
            let disk_mt = crate::state::perf_settings_path()
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let prev_mt_id = egui::Id::new("perf_settings_disk_ms");
            let prev_mt = ctx.data_mut(|d| d.get_temp::<i64>(prev_mt_id));
            if prev_mt.is_none() {
                ctx.data_mut(|d| d.insert_temp(prev_mt_id, disk_mt));
            } else if prev_mt != Some(disk_mt) {
                ctx.data_mut(|d| d.insert_temp(prev_mt_id, disk_mt));
                self.state.perf_settings = crate::state::load_perf_settings();
                self.theme.invalidate_chooser_theme_cache();
                ctx.request_repaint();
            }

            if studio_open {
                let p_prev_mt = crate::state::studio_preview_perf_path()
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                let prev_sp_id = egui::Id::new("studio_perf_disk_ms");
                let prev_sp = ctx.data_mut(|d| d.get_temp::<i64>(prev_sp_id));
                if prev_sp != Some(p_prev_mt) || (p_prev_mt == 0 && self.state.studio_preview_perf.is_some()) {
                    ctx.data_mut(|d| d.insert_temp(prev_sp_id, p_prev_mt));
                    self.state.studio_preview_perf = if p_prev_mt > 0 {
                        crate::state::load_studio_preview_perf()
                    } else {
                        None
                    };
                    ctx.request_repaint();
                }
            } else if self.state.studio_preview_perf.is_some() {
                self.state.studio_preview_perf = None;
                ctx.data_mut(|d| d.remove_temp::<i64>(egui::Id::new("studio_perf_disk_ms")));
                ctx.request_repaint();
            }
        }

        // 6. Klavye kısayolları
        self.handle_shortcuts(ctx);

        // Drag cleanup: Pencere dışına çıkıldığında (raw.hovered_files boşaldığında) dahili drag durumunu ve
        // geçici alt-klasör hedeflerini temizle ki başka pencereye bırakılan sürükleme burada hayalet bırakma tetiklemesin.
        if self.state.drag.dragging {
            let is_mouse_down = ctx.input(|i| i.pointer.primary_down() || i.pointer.button_down(egui::PointerButton::Primary) || i.pointer.any_down());
            let any_released = ctx.input(|i| i.pointer.any_released());
            let has_native_dnd = ctx.input(|i| !i.raw.hovered_files.is_empty() || !i.raw.dropped_files.is_empty())
                || self.state.drag.last_drag_time.map_or(false, |t| t.elapsed().as_millis() < 140);
            if !is_mouse_down && !any_released && !has_native_dnd {
                self.state.drag.cancel();
                self.state.drag.last_drag_target_dir = None;
                ctx.data_mut(|d| {
                    d.remove_temp::<(String, i64)>(egui::Id::new("hovered_folder_path_for_drop"));
                });
            }
        }

        // Sync global dragging flag & active workspace focus status into ctx data
        // İmleç Theme Studio üzerindeyken (veya stüdyo açıkken) Arch Explorer kaynak tasarrufu yavaşlatmasına girmez.
        crate::backend::workspace_activity::register_repaint_ctx(ctx);
        let (main_vp_focused, main_vp_minimized) = ctx.input(|i| (i.viewport().focused, i.viewport().minimized));
        let main_effective_active = (main_vp_minimized != Some(true) && studio_open)
            || crate::backend::workspace_activity::compute_effective_activity(
                main_vp_focused,
                main_vp_minimized,
                self.state.perf_settings.pause_when_unfocused,
            );
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("is_file_dragging"), self.state.drag.dragging);
            d.insert_temp(egui::Id::new("drag_sources"), self.state.drag.sources.clone());
            d.insert_temp(egui::Id::new("win_effectively_active"), main_effective_active);
        });

        // 7. UI render (Root Window)
        self.render_ui(ctx);

        // ── Sub Windows (Multi-Viewport — Nemo benzeri tek süreç çoklu pencere) ──
        for sw in &mut self.sub_windows {
            // A. Mesajları işle
            while let Ok(msg) = sw.rx.try_recv() {
                Self::handle_subwindow_message(sw, msg);
            }

            // B. Pending state
            sw.state.apply_pending();

            // C. Reload gereksinimi
            if sw.state.needs_reload && !sw.state.dir.is_loading {
                Self::load_directory_for(&mut sw.state, &sw.tx);
            }
            if sw.state.right_pane.as_ref().map_or(false, |rp| rp.needs_reload && !rp.dir.is_loading) {
                Self::load_inactive_pane_directory(&mut sw.state, &sw.tx);
            }

            // D. Search debounce
            Self::process_search_debounce(&mut sw.state, &sw.tx, ctx);

            // E. Checksum request
            if let Some(path) = sw.state.pending_checksum_request.take() {
                Self::request_checksum_for(path, &sw.tx);
            }

            // F. Extract archive
            if let Some(req) = sw.state.pending_extract.take() {
                if !req.into_subfolder {
                    Self::extract_archive_with_mode(req.archive_path, req.dest_dir, false, &sw.tx);
                } else {
                    let name = Self::archive_folder_stem(&req.archive_path);
                    let target_out = format!("{}/{}", req.dest_dir.trim_end_matches('/'), name);

                    if std::path::Path::new(&target_out).exists() {
                        let (dst_sz, dst_mod, _) = crate::state::get_file_summary(&target_out);
                        let (src_sz, src_mod, _) = crate::state::get_file_summary(&req.archive_path);
                        sw.state.conflict_dialog = Some(crate::state::ConflictDialogState {
                            queue: vec![crate::state::ConflictItem {
                                src_path: req.archive_path.clone(),
                                dest_path: target_out.clone(),
                                is_copy: true,
                                is_dir: true,
                                src_size: src_sz,
                                dest_size: dst_sz,
                                src_modified: src_mod,
                                dest_modified: dst_mod,
                                extract_archive_on_resolve: true,
                            }],
                            current_idx: 0,
                            apply_to_all: false,
                            policy_file: None,
                            policy_dir: None,
                            completed_undo_actions: Vec::new(),
                            dest_dir: req.dest_dir.clone(),
                        });
                    } else {
                        Self::extract_archive_with_mode(req.archive_path, req.dest_dir, true, &sw.tx);
                    }
                }
            }

            // G. Du request
            if let Some(path) = sw.state.pending_du_request.take() {
                Self::request_du_size_for(path, &sw.tx);
            }

            // H. Transfer request
            if let Some(req) = sw.state.pending_transfer.take() {
                Self::execute_async_transfer_for(req, &sw.tx);
            }

            // I. Checksum result
            if !matches!(sw.state.panels.active, crate::state::ActivePanel::Properties(_)) {
                if let Some((path, md5, sha256)) = sw.state.pending_checksum.take() {
                    sw.state.panels.open_checksum(path, md5, sha256);
                }
            }

            // J. Notify tick
            sw.state.notify.tick();
            sw.state.studio_preview_perf = self.state.studio_preview_perf.clone();
            sw.state.perf_settings = self.state.perf_settings.clone();

            let win_id = sw.id;
            let title = format!("Arch Explorer - {}", sw.state.nav.current_path);

            let sw_state = &mut sw.state;
            let sw_tx = &sw.tx;
            let sw_paste = &mut sw.last_paste_time;
            let sw_ctrl = &mut sw.last_ctrl_time;
            let sw_is_closed = &mut sw.is_closed;
            let runtime = &self.runtime;
            let theme_engine = &mut self.theme;

            ctx.show_viewport_immediate(
                win_id,
                egui::ViewportBuilder::default()
                    .with_title(title)
                    .with_decorations(false)
                    .with_transparent(true)
                    .with_inner_size([1120.0, 720.0])
                    .with_min_inner_size([640.0, 420.0])
                    .with_app_id("arch-explorer")
                    .with_active(true),
                |sub_ctx, _class| {
                    if sub_ctx.input(|i| i.viewport().close_requested()) {
                        crate::state::record_window_closed(sw_state);
                        *sw_is_closed = true;
                        return;
                    }

                    sub_ctx.style_mut(|s| {
                        s.interaction.resize_grab_radius_side = 12.0_f32;
                    });
                    sub_ctx.input_mut(|i| {
                        if !i.modifiers.ctrl {
                            i.smooth_scroll_delta *= 2.5;
                        }
                    });

                    // Zoom
                    let old_scale = sw_state.view_scale;
                    sub_ctx.input(|i| {
                        if i.modifiers.ctrl {
                            let delta = i.raw_scroll_delta.y;
                            if delta.abs() > 0.1 {
                                let step = (delta / 53.0).clamp(-0.5, 0.5) * 0.15;
                                sw_state.view_scale = (sw_state.view_scale + step).clamp(crate::state::MIN_VIEW_SCALE, 2.5);
                            } else {
                                let zd = i.zoom_delta();
                                if (zd - 1.0).abs() > 0.001 {
                                    sw_state.view_scale = (sw_state.view_scale * zd).clamp(crate::state::MIN_VIEW_SCALE, 2.5);
                                }
                            }
                        }
                    });
                    if (sw_state.view_scale - old_scale).abs() > 0.001 {
                        sw_state.set_view_scale_for_current_dir(sw_state.view_scale);
                    }

                    Self::handle_shortcuts_for_window(sw_state, sw_tx, sw_paste, sw_ctrl, sub_ctx);

                    if sw_state.drag.dragging {
                        let is_mouse_down = sub_ctx.input(|i| i.pointer.primary_down() || i.pointer.button_down(egui::PointerButton::Primary) || i.pointer.any_down());
                        let any_released = sub_ctx.input(|i| i.pointer.any_released());
                        if !is_mouse_down && !any_released {
                            sw_state.drag.cancel();
                        }
                    }

                    let win_tag = format!("win_{:?}", sw.id);
                    let (sub_vp_focused, sub_vp_minimized) = sub_ctx.input(|i| (i.viewport().focused, i.viewport().minimized));
                    let sub_studio_open = crate::ui::theme_studio_window::is_studio_heartbeat_active();
                    let sub_focused = (sub_vp_minimized != Some(true) && sub_studio_open)
                        || crate::backend::workspace_activity::compute_effective_activity(
                            sub_vp_focused,
                            sub_vp_minimized,
                            sw_state.perf_settings.pause_when_unfocused,
                        );
                    sub_ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new("is_file_dragging"), sw_state.drag.dragging);
                        d.insert_temp(egui::Id::new("drag_sources"), sw_state.drag.sources.clone());
                        d.insert_temp(egui::Id::new(format!("is_file_dragging_{}", win_tag)), sw_state.drag.dragging);
                        d.insert_temp(egui::Id::new(format!("drag_sources_{}", win_tag)), sw_state.drag.sources.clone());
                        d.insert_temp(egui::Id::new("win_effectively_active"), sub_focused);
                    });

                    Self::render_single_window_ui(sub_ctx, theme_engine, sw_state, sw_tx, runtime, &win_tag);

                    let sub_bg_io = sw_state.dir.is_loading
                        || sw_state.needs_reload
                        || sw_state.terminal.is_running
                        || sw_state.pending_transfer.is_some()
                        || sw_state.pending_search_changed.is_some();
                    let is_active = sub_bg_io
                        || (sub_focused
                            && (sw_state.preview_loading.is_some()
                                || !sw_state.notify.items.is_empty()
                                || sw_state.drag.dragging
                                || sw_state.media_player.is_playing
                                || sw_state.conflict_dialog.is_some()
                                || sw_state.pending_root_auth.is_some()
                                || sw_state.delete_error_dialog.is_some()));

                    if is_active {
                        let interval_ms = if sub_focused { 33 } else { 180 };
                        sub_ctx.request_repaint_after(std::time::Duration::from_millis(interval_ms));
                    } else if sub_vp_minimized != Some(true) && sub_studio_open {
                        sub_ctx.request_repaint_after(std::time::Duration::from_millis(33));
                    }
                },
            );
        }

        // Sub-window'lardan gelen yeni pencere istekleri
        let spawned_paths: Vec<Option<String>> = self.sub_windows.iter_mut()
            .filter_map(|w| w.state.pending_new_window.take())
            .collect();
        for p in spawned_paths {
            self.open_new_window(p);
        }

        // Kapatılan alt pencereleri temizle
        let had_closed = self.sub_windows.iter().any(|w| w.is_closed);
        if had_closed {
            self.sub_windows.retain(|w| !w.is_closed);
            self.sync_watchers();
        }

        // 8. Akıllı yenileme (Smart repaint) — yalnızca gerçekten başka workspace'teyken (veya ayar açıksa odak dışındayken) yavaşlat
        let win_focused = main_effective_active;
        let bg_io = self.state.dir.is_loading
            || self.state.needs_reload
            || self.state.terminal.is_running
            || self.state.pending_transfer.is_some()
            || self.state.pending_search_changed.is_some();
        let is_active = bg_io
            || (win_focused
                && (self.state.preview_loading.is_some()
                    || !self.state.notify.items.is_empty()
                    || self.state.drag.dragging
                    || self.state.media_player.is_playing
                    || self.state.conflict_dialog.is_some()
                    || self.state.pending_root_auth.is_some()
                    || self.state.delete_error_dialog.is_some()));

        // 9. Otomatik sonraki medya — video/ses bitince dosya sıralamasındaki sıradaki öğeye geç
        if self.state.media_player.is_playing
            && !self.state.media_player.is_paused
            && self.state.media_player.total_duration > 0.0
        {
            let elapsed = self.state.media_player.elapsed_secs();
            let total   = self.state.media_player.total_duration;
            // Sürenin 0.3s içine geldiyse sonraki medyaya otomatik geç
            if elapsed >= total - 0.3 {
                self.state.navigate_media_sibling(true);
            }
        }

        if is_active {
            let interval_ms = if win_focused { 33 } else { 180 };
            ctx.request_repaint_after(std::time::Duration::from_millis(interval_ms));
        } else if main_vp_minimized != Some(true) && studio_open {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        } else if let Some(rem_secs) = crate::backend::fs_ops::root_session_remaining_secs() {
            // 5 dakikalık root süresi dolduğunda pencere boşta beklese bile otomatik kilitle
            ctx.request_repaint_after(std::time::Duration::from_secs(rem_secs.min(5).max(1)));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Transparan — Hyprland blur için
        egui::Rgba::TRANSPARENT.to_array()
    }
}

impl ArchExplorer {
    pub fn handle_shortcuts_for_window(
        state: &mut AppState,
        tx: &Sender<BackendMsg>,
        last_paste_time: &mut Option<std::time::Instant>,
        last_ctrl_time: &mut Option<std::time::Instant>,
        ctx: &egui::Context,
    ) {
        use egui::Key;

        let ctx_wants_kbd = ctx.wants_keyboard_input();
        let mut clear_ctx_menu_data = false;
        let mut clear_bulk_rename_data = false;
        let mut create_new_folder_at_ptr: Option<Option<egui::Pos2>> = None;

        ctx.input(|i| {
            // Escape: Sürüklemeyi iptal et
            let mut esc_consumed = false;
            if i.key_pressed(Key::Escape) && state.drag.dragging {
                state.drag.cancel();
                state.drag.last_drag_sources.clear();
                state.drag.last_drag_time = None;
                esc_consumed = true;
            }

            let term_typing = state.terminal.open && state.terminal.is_focused;
            let search_focused = state.search.active && state.search.is_focused;
            let modal_open = state.panels.active != crate::state::ActivePanel::None
                && state.panels.active != crate::state::ActivePanel::Preview;
            let any_dialog_open = modal_open
                || state.pending_root_auth.is_some()
                || state.conflict_dialog.is_some()
                || state.delete_error_dialog.is_some()
                || state.disk_rename_dialog.is_some()
                || state.ntfs_fix_dialog.is_some()
                || state.storage_view.format_dialog.is_some()
                || state.storage_view.btrfs_dialog.is_some()
                || state.storage_view.partition_op_dialog.is_some()
                || state.storage_view.iso_writer_dialog.is_some();
            let text_input_active = term_typing
                || search_focused
                || state.rename_target.is_some()
                || ctx_wants_kbd;

            let ctrl_held = i.modifiers.ctrl || i.modifiers.command;
            if ctrl_held {
                *last_ctrl_time = Some(std::time::Instant::now());
            }
            let ctrl_active = ctrl_held || last_ctrl_time.map_or(false, |t| t.elapsed().as_millis() < 350);

            // Match key chords using each Key event's own modifiers first so rapid/xdotool
            // key presses aren't dropped when Control/Shift is released later in the same frame.
            let chord = |k: Key, req_ctrl: bool, req_shift: bool, req_alt: bool| -> bool {
                let event_hit = i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { key, physical_key, pressed: true, modifiers, .. }
                            if (*key == k || *physical_key == Some(k))
                                && (modifiers.ctrl || modifiers.command) == req_ctrl
                                && modifiers.shift == req_shift
                                && modifiers.alt == req_alt
                    )
                });
                if event_hit {
                    return true;
                }
                let ctrl_ok = if req_ctrl {
                    ctrl_active
                } else {
                    !(i.modifiers.ctrl || i.modifiers.command)
                };
                i.key_pressed(k)
                    && ctrl_ok
                    && i.modifiers.shift == req_shift
                    && i.modifiers.alt == req_alt
            };

            // Backspace — üst dizine çık (metin girişi / modal yokken)
            if i.key_pressed(Key::Backspace)
                && !text_input_active
                && !any_dialog_open
                && state.panels.context_menu.is_none()
            {
                state.go_up();
            }

            // Alt+Home — Ev dizinine (Home) git
            if chord(Key::Home, false, false, true)
                && !text_input_active
                && !any_dialog_open
            {
                if let Some(home) = dirs::home_dir() {
                    state.navigate(home.to_string_lossy().to_string());
                }
            }

            // Ctrl+Alt+N veya Ctrl+Shift+W — Yeni Pencere
            if chord(Key::N, true, false, true) || chord(Key::W, true, true, false) {
                if !ctrl_held { *last_ctrl_time = None; }
                state.pending_new_window = Some(Some(state.nav.current_path.clone()));
            }

            // Back/Forward
            if chord(Key::ArrowLeft, false, false, true) {
                state.go_back();
            }
            if chord(Key::ArrowRight, false, false, true) {
                state.go_forward();
            }
            if chord(Key::ArrowUp, false, false, true) {
                state.go_up();
            }

            // Ctrl+Shift+P — Komut Paleti (Command Palette)
            if chord(Key::P, true, true, false) && !term_typing {
                if !ctrl_held { *last_ctrl_time = None; }
                if state.panels.active == crate::state::ActivePanel::CommandPalette {
                    state.panels.close();
                } else {
                    state.panels.open_command_palette();
                }
            }

            // Ctrl+P — Dual Pane toggle
            if chord(Key::P, true, false, false) {
                if !ctrl_held { *last_ctrl_time = None; }
                if state.dual_pane {
                    state.close_dual_pane();
                } else {
                    state.open_dual_pane();
                }
            }

            // F5 — Refresh / dual pane'de karşı panele kopyala
            if i.key_pressed(Key::F5) && !any_dialog_open {
                if state.dual_pane {
                    // F5: aktif pane'den karşı pane'e kopyala
                    if let Some(dest) = state.other_pane_path() {
                        for src in state.selected_paths() {
                            let fname = std::path::Path::new(&src)
                                .file_name().map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            crate::backend::fs_ops::copy_item(src, format!("{}/{}", dest, fname)).ok();
                        }
                        state.manual_refresh();
                    }
                } else {
                    state.manual_refresh();
                }
            }

            // Toggle hidden
            if chord(Key::H, true, false, false) && !text_input_active {
                if !ctrl_held { *last_ctrl_time = None; }
                state.toggle_hidden_files();
            }

            // Ctrl+Shift+N — New Folder
            if chord(Key::N, true, true, false) && !text_input_active && !any_dialog_open {
                if !ctrl_held { *last_ctrl_time = None; }
                create_new_folder_at_ptr = Some(i.pointer.latest_pos().or_else(|| i.pointer.hover_pos()));
            }

            // Ctrl+N — New File
            if chord(Key::N, true, false, false) && !text_input_active && !any_dialog_open {
                if !ctrl_held { *last_ctrl_time = None; }
                let path = crate::ui::context_menu::unique_new_file_path(&state.nav.current_path);
                crate::ui::context_menu::try_create_file_or_elevate(state, path);
            }

            // Ctrl+T — yeni sekme
            if chord(Key::T, true, false, false) {
                if !ctrl_held { *last_ctrl_time = None; }
                let path = state.nav.current_path.clone();
                state.tabs.new_tab(path);
                let new_idx = state.tabs.active_idx;
                state.switch_tab(new_idx);
            }
            // Ctrl+W — sekmeyi kapat
            if chord(Key::W, true, false, false) {
                if !ctrl_held { *last_ctrl_time = None; }
                state.close_current_tab();
            }
            // Ctrl+Tab — sonraki
            if chord(Key::Tab, true, false, false) {
                if !ctrl_held { *last_ctrl_time = None; }
                let next = (state.tabs.active_idx + 1) % state.tabs.len();
                state.switch_tab(next);
            }
            // Ctrl+Shift+Tab — önceki
            if chord(Key::Tab, true, true, false) {
                if !ctrl_held { *last_ctrl_time = None; }
                let n = state.tabs.len();
                let prev = if state.tabs.active_idx == 0 { n - 1 } else { state.tabs.active_idx - 1 };
                state.switch_tab(prev);
            }

            // Ctrl+C / Event::Copy — Copy
            let c_pressed = i.key_pressed(Key::C)
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { key, physical_key, pressed: true, .. } if *key == egui::Key::C || *physical_key == Some(egui::Key::C)));
            let is_copy = (ctrl_active && c_pressed) || i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            if is_copy && !text_input_active && !any_dialog_open {
                let paths = state.selected_paths();
                if !paths.is_empty() {
                    let count = paths.len();
                    crate::backend::clipboard::clipboard_copy(paths.clone()).ok();
                    state.set_action_paths("Kopyalandı", &paths);
                    state.notify.info(format!("{} öğe kopyalandı", count));
                }
            }

            // Ctrl+X / Event::Cut — Cut
            let x_pressed = i.key_pressed(Key::X)
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { key, physical_key, pressed: true, .. } if *key == egui::Key::X || *physical_key == Some(egui::Key::X)));
            let is_cut = (ctrl_active && x_pressed) || i.events.iter().any(|e| matches!(e, egui::Event::Cut));
            if is_cut && !text_input_active && !any_dialog_open {
                let paths = state.selected_paths();
                if !paths.is_empty() {
                    let count = paths.len();
                    crate::backend::clipboard::clipboard_cut(paths.clone()).ok();
                    state.set_action_paths("Kesildi", &paths);
                    state.notify.info(format!("{} öğe kesildi", count));
                }
            }

            // Ctrl+V / Event::Paste — Paste
            let paste_event_text = i.events.iter().find_map(|e| {
                if let egui::Event::Paste(text) = e {
                    Some(text.clone())
                } else {
                    None
                }
            });
            let v_pressed = i.key_pressed(Key::V)
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { key, physical_key, pressed: true, .. } if *key == egui::Key::V || *physical_key == Some(egui::Key::V)));
            let v_released = i.events.iter().any(|e| matches!(e, egui::Event::Key { key, physical_key, pressed: false, .. } if *key == egui::Key::V || *physical_key == Some(egui::Key::V)));

            let is_paste = (ctrl_held && v_pressed)
                || (ctrl_active && (v_pressed || v_released))
                || paste_event_text.is_some();

            if is_paste && !text_input_active && !any_dialog_open {
                let now = std::time::Instant::now();
                let recently_pasted = last_paste_time.map_or(false, |t| now.duration_since(t).as_millis() < 300);
                if !recently_pasted {
                    *last_paste_time = Some(now);
                    *last_ctrl_time = None; // Tetiklendikten sonra tüket
                    let target_dir = state.active_context_path();

                    let cb_opt = crate::backend::clipboard::clipboard_get_fresh().or_else(|| {
                        paste_event_text.as_deref().and_then(|text| {
                            let paths = crate::backend::clipboard::parse_uri_list_string(text);
                            if !paths.is_empty() {
                                Some(crate::backend::clipboard::ClipboardState {
                                    op: crate::backend::clipboard::ClipboardOp::Copy,
                                    paths,
                                })
                            } else {
                                None
                            }
                        })
                    });

                    if let Some(cb) = cb_opt {
                        let is_copy = cb.op == crate::backend::clipboard::ClipboardOp::Copy;
                        if !is_copy {
                            let _ = crate::backend::clipboard::clipboard_clear();
                        }
                        state.set_action_paths("Yapıştırıldı", &cb.paths);
                        state.notify.info(format!("{} öğe yapıştırılıyor…", cb.paths.len()));
                        state.start_transfer(cb.paths, target_dir, is_copy);
                    } else {
                        state.notify.warning("Panoda yapıştırılacak dosya yok".into());
                    }
                }
            }

            // Select all (Ctrl+A)
            let a_pressed = i.key_pressed(Key::A)
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { key, physical_key, pressed: true, .. } if *key == egui::Key::A || *physical_key == Some(egui::Key::A)));
            if ((ctrl_held && a_pressed) || (ctrl_active && a_pressed)) && !text_input_active && !any_dialog_open {
                let entries = state.dir.entries.clone();
                state.selection.select_all(&entries);
            }

            // View modes: Ctrl+1 (Grid), Ctrl+2 (List), Ctrl+3 (Compact), Ctrl+4 (Miller Columns)
            if !text_input_active && !any_dialog_open {
                if chord(Key::Num1, true, false, false) {
                    if !ctrl_held { *last_ctrl_time = None; }
                    state.set_view_mode_for_current_dir(crate::state::ViewMode::Grid);
                }
                if chord(Key::Num2, true, false, false) {
                    if !ctrl_held { *last_ctrl_time = None; }
                    state.set_view_mode_for_current_dir(crate::state::ViewMode::List);
                }
                if chord(Key::Num3, true, false, false) {
                    if !ctrl_held { *last_ctrl_time = None; }
                    state.set_view_mode_for_current_dir(crate::state::ViewMode::Compact);
                }
                if chord(Key::Num4, true, false, false) {
                    if !ctrl_held { *last_ctrl_time = None; }
                    state.set_view_mode_for_current_dir(crate::state::ViewMode::Columns);
                }
            }

            // Miller Columns yatay sütun gezinmesi (Sol = üst dizin, Sağ = seçili klasöre gir)
            if state.view_mode == crate::state::ViewMode::Columns
                && !text_input_active
                && !any_dialog_open
                && !state.media_player.is_playing
                && !state.media_player.is_paused
                && !i.modifiers.alt
                && !i.modifiers.ctrl
            {
                if i.key_pressed(Key::ArrowLeft) {
                    state.go_up();
                } else if i.key_pressed(Key::ArrowRight) {
                    let sel = state.selected_paths();
                    if sel.len() == 1 {
                        if let Some(entry) = state.dir.entries.iter().find(|e| e.path == sel[0] && e.is_dir) {
                            state.navigate(entry.path.clone());
                        }
                    }
                }
            }

            // Arrow keys & Home/End for file selection and Shift range selection
            if !text_input_active && !any_dialog_open {
                let entries_len = state.dir.entries.len();
                if entries_len > 0 {
                    let mut move_dir: Option<isize> = None;
                    let mut jump_edge: Option<bool> = None; // Some(true) = Home, Some(false) = End
                    if i.key_pressed(Key::ArrowDown) && !i.modifiers.alt {
                        move_dir = Some(1);
                    } else if i.key_pressed(Key::ArrowUp) && !i.modifiers.alt {
                        move_dir = Some(-1);
                    } else if i.key_pressed(Key::Home) && !i.modifiers.alt && !i.modifiers.ctrl {
                        jump_edge = Some(true);
                    } else if i.key_pressed(Key::End) && !i.modifiers.alt && !i.modifiers.ctrl {
                        jump_edge = Some(false);
                    }

                    if move_dir.is_some() || jump_edge.is_some() {
                        let visible_entries = state.visible_entries();
                        let v_len = visible_entries.len();
                        if v_len > 0 {
                            let cur_path = state.selection.last_clicked.clone()
                                .or_else(|| state.selected_paths().first().cloned());
                            let cur_idx = cur_path.and_then(|p| visible_entries.iter().position(|e| e.path == p));

                            let next_idx = if let Some(to_start) = jump_edge {
                                if to_start { 0 } else { v_len - 1 }
                            } else {
                                let delta = move_dir.unwrap();
                                match cur_idx {
                                    Some(idx) => (idx as isize + delta).clamp(0, v_len as isize - 1) as usize,
                                    None => if delta > 0 { 0 } else { v_len - 1 },
                                }
                            };
                            let target_path = visible_entries[next_idx].path.clone();

                            if i.modifiers.shift {
                                let anchor = state.selection.anchor.clone()
                                    .or_else(|| state.selection.last_clicked.clone())
                                    .unwrap_or_else(|| visible_entries[0].path.clone());
                                state.selection.select_range(&visible_entries, &anchor, &target_path, i.modifiers.ctrl);
                            } else {
                                state.set_action_paths("Seçildi", &[target_path.clone()]);
                                state.selection.select_only(target_path);
                            }
                        }
                    }
                }
            }

            // Delete & Shift+Delete — Dosyaları Sil / Çöp Kutusuna Taşı / Çöp Kutusundaysa Kalıcı Sil
            if i.key_pressed(Key::Delete) && !text_input_active && !any_dialog_open {
                let paths = state.selected_paths();
                if !paths.is_empty() {
                    let is_in_trash = state.nav.current_path.starts_with("trash:")
                        || state.nav.current_path.contains("/.local/share/Trash")
                        || state.nav.current_path.contains("/.Trash-");
                    let permanent = i.modifiers.shift || is_in_trash;
                    crate::ui::context_menu::try_delete_or_elevate(state, paths, permanent);
                }
            }

            // Left / Right Arrow Video Seek & Space Play/Pause (Medya oynatılıyorsa)
            if (state.media_player.is_playing || state.media_player.is_paused) 
                && !text_input_active && !any_dialog_open
            {
                if i.key_pressed(Key::ArrowLeft) && !i.modifiers.alt {
                    state.media_player.seek_relative(-5.0);
                }
                if i.key_pressed(Key::ArrowRight) && !i.modifiers.alt {
                    state.media_player.seek_relative(5.0);
                }
                if i.key_pressed(Key::Space) {
                    state.media_player.toggle_pause();
                }
            } else if i.key_pressed(Key::Space) && !text_input_active {
                if matches!(state.panels.active, crate::state::ActivePanel::QuickLook(_)) {
                    state.media_player.stop();
                    state.panels.close();
                } else if !any_dialog_open && state.panels.context_menu.is_none() {
                    let target = state.selection.last_clicked.clone()
                        .or_else(|| state.selected_paths().into_iter().next());
                    if let Some(p) = target {
                        state.panels.open_quick_look(p);
                    }
                }
            }

            // Klasör içi doğrudan harf/rakam yazarak arama (Type-Ahead Search)
            if !text_input_active
                && !any_dialog_open
                && state.panels.context_menu.is_none()
                && !state.drag.dragging
                && !crate::state::is_virtual_location(&state.nav.current_path)
                && !(i.modifiers.ctrl || i.modifiers.command || i.modifiers.alt)
            {
                let mut typed = String::new();
                for ev in &i.events {
                    if let egui::Event::Text(txt) = ev {
                        for ch in txt.chars() {
                            if !ch.is_control() && !ch.is_whitespace() && ch.is_alphanumeric() {
                                typed.push(ch);
                            }
                        }
                    }
                }
                if !typed.is_empty() {
                    state.apply_folder_typeahead(&typed);
                }
            }

            // Search focus
            if chord(Key::F, true, false, false) && !term_typing {
                if !ctrl_held { *last_ctrl_time = None; }
                state.search.active = true;
                state.search.request_focus = true;
            }

            // Ctrl+Z — Undo
            if chord(Key::Z, true, false, false) && !text_input_active && !any_dialog_open {
                if !ctrl_held { *last_ctrl_time = None; }
                let tx = tx.clone();
                std::thread::spawn(move || {
                    match crate::backend::clipboard::undo_last() {
                        Ok(res) => tx.send(BackendMsg::UndoDone {
                            message: res.message,
                            success: true,
                            restored_paths: res.restored_paths,
                        }).ok(),
                        Err(e)  => tx.send(BackendMsg::UndoDone {
                            message: e,
                            success: false,
                            restored_paths: Vec::new(),
                        }).ok(),
                    };
                });
            }

            // Ctrl+D — Duplicate
            if chord(Key::D, true, false, false) && !text_input_active && !any_dialog_open {
                if !ctrl_held { *last_ctrl_time = None; }
                state.duplicate_selected();
            }

            // F2 — tek öğede inline rename (zaten rename açıksa kullanıcının yazdığını silme), 2+ öğede Bulk Rename
            if i.key_pressed(Key::F2) && !term_typing && !search_focused && !any_dialog_open {
                if state.rename_target.is_none() {
                    let sel = state.selected_paths();
                    if sel.len() == 1 {
                        state.start_rename(&sel[0]);
                    } else if sel.len() >= 2 {
                        state.panels.open_bulk_rename();
                    }
                }
            }

            // Escape — bağlam menüsü / rename / panel / arama / seçim iptal
            if i.key_pressed(Key::Escape) && !esc_consumed {
                if state.panels.context_menu.is_some() {
                    state.panels.close_context_menu();
                    clear_ctx_menu_data = true;
                } else if state.pending_root_auth.is_some()
                    || state.conflict_dialog.is_some()
                    || state.delete_error_dialog.is_some()
                {
                    // Kendi modal Escape işleyicisi yönetir; arka plan seçimini bozma
                } else if state.ntfs_fix_dialog.as_ref().map_or(false, |d| !d.busy) {
                    state.ntfs_fix_dialog = None;
                } else if state.storage_view.format_dialog.as_ref().map_or(false, |d| !d.busy) {
                    state.storage_view.format_dialog = None;
                } else if state.storage_view.btrfs_dialog.as_ref().map_or(false, |d| !d.busy) {
                    state.storage_view.btrfs_dialog = None;
                } else if state.storage_view.partition_op_dialog.as_ref().map_or(false, |d| !d.busy) {
                    state.storage_view.partition_op_dialog = None;
                } else if state.storage_view.iso_writer_dialog.as_ref().map_or(false, |d| !d.busy) {
                    state.storage_view.iso_writer_dialog = None;
                } else if state.rename_target.is_some() {
                    state.cancel_rename();
                } else if state.panels.active != crate::state::ActivePanel::None {
                    if state.panels.active == crate::state::ActivePanel::Preview {
                        if state.file_chooser.is_none()
                            && state.preview_mode == crate::state::PreviewBehaviorMode::AlwaysOpen
                        {
                            if state.search.active {
                                state.dismiss_search(false);
                            } else if state.search.quick_filter_bar
                                || state.search.type_filter != crate::backend::fs_ops::SearchTypeFilter::All
                            {
                                state.search.quick_filter_bar = false;
                                state.set_dir_type_filter(crate::backend::fs_ops::SearchTypeFilter::All);
                            } else {
                                state.selection.clear();
                            }
                        } else {
                            state.media_player.stop();
                            state.panels.close_preview();
                        }
                    } else if state.panels.active.is_canvas_view()
                        && crate::state::is_virtual_location(&state.nav.current_path)
                        && state.can_go_back()
                    {
                        state.go_back();
                    } else {
                        if state.panels.active == crate::state::ActivePanel::BulkRename {
                            clear_bulk_rename_data = true;
                        }
                        state.panels.close();
                    }
                } else if state.search.active {
                    state.dismiss_search(false);
                } else if state.search.quick_filter_bar
                    || state.search.type_filter != crate::backend::fs_ops::SearchTypeFilter::All
                {
                    state.search.quick_filter_bar = false;
                    state.set_dir_type_filter(crate::backend::fs_ops::SearchTypeFilter::All);
                } else if state.file_chooser.is_some() {
                    if ctx.memory(|m| m.any_popup_open()) {
                        ctx.memory_mut(|m| m.close_popup());
                    } else {
                        crate::ui::file_chooser::cancel_chooser(ctx, state);
                    }
                } else {
                    state.selection.clear();
                }
            }

            // Settings
            if chord(Key::Comma, true, false, false) {
                if !ctrl_held { *last_ctrl_time = None; }
                state.panels.open_settings();
            }

            // Preview toggle — F3
            if i.key_pressed(Key::F3) {
                if state.panels.is_preview_open() {
                    state.media_player.stop();
                    state.panels.close_preview();
                } else {
                    state.panels.open_preview();
                }
            }

            // Terminal toggle — Ctrl + ` or F4
            if chord(Key::Backtick, true, false, false) || i.key_pressed(Key::F4) {
                if !ctrl_held { *last_ctrl_time = None; }
                let cur = state.active_context_path();
                state.terminal.toggle(Some(cur));
            }

            // Alt+Enter — Seçili dosya/klasör için Bilgi / Özellikler (Properties) aç
            if i.modifiers.alt && i.key_pressed(Key::Enter) && !term_typing && !any_dialog_open {
                let target = state.selection.last_clicked.clone()
                    .or_else(|| state.selected_paths().into_iter().next());
                if let Some(p) = target {
                    state.panels.open_properties(p);
                }
            }

            // Enter — rename varsa onayla; hızlı aramada seçim yoksa detaylı aramaya geç; yoksa seçili öğeyi aç
            if i.key_pressed(Key::Enter) && !i.modifiers.alt {
                if state.rename_target.is_some() {
                    state.commit_rename();
                } else if !term_typing
                    && !any_dialog_open
                    && !ctx_wants_kbd
                    && state.panels.context_menu.is_none()
                {
                    if state.search.active
                        && !state.search.recursive
                        && state.selection.count() == 0
                        && (!state.search.query.trim().is_empty()
                            || state.search.type_filter != crate::backend::fs_ops::SearchTypeFilter::All)
                    {
                        state.search.recursive = true;
                        state.pending_search_query = Some(state.search.query.clone());
                        state.pending_search_changed = Some(std::time::Instant::now() - std::time::Duration::from_millis(400));
                        ctx.request_repaint();
                    } else {
                        let sel = state.selected_paths();
                        if sel.len() == 1 {
                            let p = &sel[0];
                            if let Some(entry) = state.dir.entries.iter().find(|e| e.path == *p).cloned() {
                                crate::ui::file_grid::open_entry(state, &entry);
                            }
                        }
                    }
                }
            }
        });

        if let Some(ptr_pos) = create_new_folder_at_ptr {
            let insert_idx =
                crate::ui::context_menu::resolve_new_folder_insert_index_with_pos(state, Some(ctx), ptr_pos);
            let path = crate::ui::context_menu::unique_new_folder_path(&state.nav.current_path);
            crate::ui::context_menu::try_create_dir_or_elevate_at(state, path, insert_idx);
        }
        if clear_ctx_menu_data {
            ctx.data_mut(|d| {
                d.insert_temp(egui::Id::new("ctx_other_open"), false);
                d.insert_temp(egui::Id::new("ctx_ow_hover"), false);
            });
        }
        if clear_bulk_rename_data {
            ctx.data_mut(|d| d.remove::<crate::ui::bulk_rename::BulkRenameState>(egui::Id::new("bulk_rename_state")));
        }
    }

    pub fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        Self::handle_shortcuts_for_window(&mut self.state, &self.tx, &mut self.last_paste_time, &mut self.last_ctrl_time, ctx);
    }

    pub fn render_single_window_ui(
        ctx: &egui::Context,
        theme_engine: &mut ThemeEngine,
        state: &mut AppState,
        tx: &Sender<BackendMsg>,
        runtime: &tokio::runtime::Runtime,
        window_tag: &str,
    ) {
        let is_chooser = state.file_chooser.is_some();

        // theme_engine.active (veya Theme Studio canlı önizlemesi / Dosya Seçici için bağımsız chooser_theme_id) + ölçekler uygulanır
        let eff_perf = state
            .studio_preview_perf
            .clone()
            .unwrap_or_else(|| state.perf_settings.clone());
        let desired_zoom = eff_perf.effective_ui_scale(is_chooser);
        if (ctx.zoom_factor() - desired_zoom).abs() > 0.005 {
            ctx.set_zoom_factor(desired_zoom);
        }
        let (effective_theme_key, base_theme) = if is_chooser {
            theme_engine.effective_chooser_theme(&eff_perf.chooser_theme_id)
        } else {
            theme_engine.effective_main_theme()
        };
        let mut perf_no_crisp = eff_perf.clone();
        perf_no_crisp.crisp_fonts = false;
        let theme = perf_no_crisp.apply_scales_to_theme(&base_theme);
        ctx.tessellation_options_mut(|o| {
            o.feathering = true;
            o.round_text_to_pixels = true;
        });

        let scale_sig = (
            (eff_perf.font_scale * 100.0).round() as i32,
            (eff_perf.icon_scale * 100.0).round() as i32,
            false,
            is_chooser,
            effective_theme_key,
        );
        let prev_sig: Option<(i32, i32, bool, bool, String)> = ctx.data_mut(|d| d.get_temp(egui::Id::new("applied_scale_sig")));
        if prev_sig != Some(scale_sig.clone()) {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("applied_scale_sig"), scale_sig));
            ctx.set_style(crate::theme::egui_bridge::aex_to_egui_style(&theme));
        }
        let t = &theme;

        // Deneysel: File Chooser önizleme açıldığında pencereyi dışa doğru genişlet, kapanınca geri al
        if is_chooser {
            let want_expand = state.perf_settings.chooser_expand_window_on_preview
                && t.layout.preview_visible
                && state.panels.is_preview_open();
            let screen_sz = ctx.screen_rect().size();
            if screen_sz.x >= 200.0 && screen_sz.y >= 160.0 {
                let cur_zf = ctx.zoom_factor().max(0.5);
                let cur_os_sz = (screen_sz.x * cur_zf, screen_sz.y * cur_zf);
                let prev_pts = state
                    .preview_width
                    .unwrap_or(crate::portal::CHOOSER_DEFAULT_PREVIEW_PTS)
                    .clamp(220.0, 520.0);
                let prev_os_w = prev_pts * cur_zf;
                if let Some(ref mut fc) = state.file_chooser {
                    if let Some((new_os_w, new_os_h)) = crate::portal::compute_chooser_preview_window_transition(
                        &mut fc.base_window_os_size,
                        &mut fc.expanded_for_preview,
                        cur_os_sz,
                        prev_os_w,
                        want_expand,
                    ) {
                        let hypr_handled = crate::portal::resize_hyprland_chooser_window_anchored(
                            want_expand,
                            new_os_w.round() as i32,
                            new_os_h.round() as i32,
                            &mut fc.hyprland_pre_expand_at,
                            &mut fc.hyprland_last_clamped_at,
                        );
                        if !hypr_handled {
                            let new_pts_w = (new_os_w / cur_zf).round();
                            let new_pts_h = (new_os_h / cur_zf).round();
                            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::Vec2::new(new_pts_w, new_pts_h)));
                        }
                        ctx.request_repaint();
                    }
                }
            }
        }

        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("perf_animate_grid_gifs"), state.perf_settings.animate_grid_gifs);
        });

        // Aktif sürüklemede canlı Ctrl/Kopyala tuşunu takip et ve eski hedef dizin izini her kare sıfırla
        if state.drag.dragging {
            state.drag.target_dir = None;
            state.drag.copy_mode = ctx.input(|i| i.modifiers.ctrl);
        }

        // ── Custom Titlebar ──────────────────────────────────────────────
        if is_chooser {
            crate::ui::file_chooser::render_titlebar(ctx, t, state);
        } else {
            crate::ui::titlebar::render_tagged(ctx, t, state, window_tag);
        }

        // ── Top TabBar (under titlebar, full window width) ───────────────
        // Tek sekme ve tek bölme durumunda kullanıcı isteğiyle gizlenir (özel tasarım tercihi)
        // Ancak bir dosya/klasör sürüklenirken sekmelere veya yeni sekmeye bırakılabilmesi için gösterilir!
        let show_tab_bar = !is_chooser
            && (state.dual_pane
                || state.tabs.tabs.len() > 1
                || state.drag.dragging
                || !ctx.input(|i| i.raw.hovered_files.is_empty()));
        if show_tab_bar {
            crate::ui::tab_bar::render_top_panel_tagged(ctx, t, state, window_tag);
        }

        // ── Ana layout: sidebar | content | preview ──────────────────────
        let sidebar_id = if is_chooser {
            format!("sidebar_chooser_{}", window_tag)
        } else {
            format!("sidebar_{}", window_tag)
        };
        let sidebar_default_w = eff_perf.effective_sidebar_width(is_chooser, t.layout.sidebar_width);
        let sidebar_resp = egui::SidePanel::left(sidebar_id)
            .width_range(120.0..=380.0)
            .default_width(sidebar_default_w)
            .resizable(true)
            .show_separator_line(false)
            .show(ctx, |ui| {
                crate::ui::sidebar::render(ui, t, state, tx, runtime);
            });

        // Sidebar resizer kontrolü (şeffaf çoklu seçimi engellemek için mandallama/latching)
        let sidebar_rect = sidebar_resp.response.rect;
        let is_primary_down = ctx.input(|i| i.pointer.primary_down());
        let press_origin = ctx.input(|i| i.pointer.press_origin());

        let resizing_sb_id = egui::Id::new(format!("sidebar_resizing_in_progress_{}", window_tag));
        let mut sidebar_is_resizing: bool = ctx.data_mut(|d| d.get_temp(resizing_sb_id).unwrap_or(false));

        if is_primary_down {
            if !sidebar_is_resizing {
                if let Some(p) = press_origin {
                    // Tıklama sol panelin sağ kenarı veya sol panelin sınırları içindeyse mandalla
                    if (p.x - sidebar_rect.right()).abs() < 24.0 || sidebar_rect.contains(p) {
                        sidebar_is_resizing = true;
                    }
                }
            }
        } else {
            sidebar_is_resizing = false;
        }

        ctx.data_mut(|d| {
            d.insert_temp(resizing_sb_id, sidebar_is_resizing);
            d.insert_temp(egui::Id::new(format!("is_resizing_sidebar_{}", window_tag)), sidebar_is_resizing);
        });
        state.is_resizing_sidebar = sidebar_is_resizing;

        // ── Preview Auto Open / Close based on preview_mode ──────────────
        // Çoklu seçim veya rubber-band şeffaf seçim önizleme panelini KESİNLİKLE kapatmaz!
        let sel_paths = state.selected_paths();
        let sel_changed = sel_paths != state.selection_prev;

        if sel_changed {
            if state.tab_just_switched {
                // Sekme değişiminde önizleme KESİNLİKLE yeniden yüklenmez veya değiştirilmez!
                // Önizleme sadece kullanıcı dosya ızgarasından farklı bir öğe seçtiğinde veya seçimi kaldırdığında değişir.
            } else if sel_paths.len() == 1 {
                state.active_preview_path = Some(sel_paths[0].clone());
            } else if sel_paths.is_empty() {
                state.active_preview_path = None;
            } else {
                state.active_preview_path = None;
            }
        }
        if sel_changed && is_chooser {
            crate::ui::file_chooser::sync_chooser_filename_from_selection(state, &sel_paths);
        }
        state.tab_just_switched = false;

        if !state.is_rubber_banding && is_chooser && state.perf_settings.chooser_auto_preview {
            if sel_changed {
                let should_open = if sel_paths.len() == 1 {
                    let p = &sel_paths[0];
                    state
                        .dir
                        .entries
                        .iter()
                        .find(|e| e.path == *p)
                        .map(crate::ui::file_chooser::is_previewable_chooser_entry)
                        .unwrap_or(false)
                } else {
                    false
                };
                if should_open {
                    if !state.panels.is_preview_open() {
                        state.panels.open_preview();
                    }
                } else if state.panels.is_preview_open() {
                    state.panels.close_preview();
                }
            }
        } else if !state.is_rubber_banding && !is_chooser {
            match state.preview_mode {
                crate::state::PreviewBehaviorMode::AlwaysOpen => {
                    if !state.panels.is_preview_open() {
                        state.panels.open_preview();
                    }
                }
                crate::state::PreviewBehaviorMode::AutoOnSelect => {
                    if sel_changed {
                        if !sel_paths.is_empty() {
                            if !state.panels.is_preview_open() {
                                state.panels.open_preview();
                            }
                        } else if state.panels.is_preview_open() {
                            state.panels.close_preview();
                        }
                    }
                }
                crate::state::PreviewBehaviorMode::Custom => {
                    if sel_changed {
                        if !sel_paths.is_empty() {
                            let p = &sel_paths[0];
                            let should_open = if let Some(e) = state.dir.entries.iter().find(|e| e.path == *p) {
                                if e.is_dir {
                                    state.preview_custom_dir
                                } else {
                                    let ext = e.extension.to_lowercase();
                                    match ext.as_str() {
                                        "png"|"jpg"|"jpeg"|"webp"|"bmp"|"gif"|"ico"|"svg" => state.preview_custom_image,
                                        "mp4"|"mkv"|"avi"|"mov"|"webm"|"flv" => state.preview_custom_video,
                                        "mp3"|"flac"|"ogg"|"wav"|"aac"|"m4a" => state.preview_custom_audio,
                                        "rs"|"py"|"js"|"ts"|"go"|"c"|"cpp"|"h"|"lua"|"rb"|"sh"|"toml"|"json"|"yaml"|"yml"|"txt"|"log"|"md"|"css"|"html" => state.preview_custom_text,
                                        "pdf"|"doc"|"docx"|"odt"|"epub" => state.preview_custom_doc,
                                        _ => false,
                                    }
                                }
                            } else {
                                false
                            };
                            if should_open {
                                if !state.panels.is_preview_open() {
                                    state.panels.open_preview();
                                }
                            } else if state.panels.is_preview_open() {
                                state.panels.close_preview();
                            }
                        } else if state.panels.is_preview_open() {
                            state.panels.close_preview();
                        }
                    }
                }
            }
        }
        state.selection_prev = sel_paths;

        // Medya oynatıcı kontrolü: Eğer önizleme paneli açık değilse veya seçili dosya çalınan medyadan farklıysa durdur!
        let preview_is_open = t.layout.preview_visible && state.panels.is_preview_open();
        if !preview_is_open {
            if state.media_player.is_playing || state.media_player.is_paused {
                state.media_player.stop();
            }
        } else if let Some(ref current_media) = state.media_player.current_path.clone() {
            let active_target = state.active_preview_path.as_ref();
            if active_target.map(|s| s.as_str()) != Some(current_media.as_str()) {
                state.media_player.stop();
            }
        }

        let mut preview_is_resizing = false;

        if t.layout.preview_visible
            && state.panels.is_preview_open()
        {
            let screen_w = ctx.screen_rect().width();
            let min_pw = 160.0_f32;
            let max_pw = (screen_w - 180.0).max(min_pw);
            let def_pw = if is_chooser {
                crate::portal::CHOOSER_DEFAULT_PREVIEW_PTS
            } else {
                280.0_f32
            }
            .min(max_pw);

            let pw = state.preview_width.unwrap_or(def_pw).clamp(min_pw, max_pw);

            let prev_fill = if t.effects.glass_panels {
                Color32::from_rgba_unmultiplied(
                    t.colors.bg_mantle().r(),
                    t.colors.bg_mantle().g(),
                    t.colors.bg_mantle().b(),
                    (t.effects.panel_opacity * 255.0) as u8,
                )
            } else {
                t.colors.bg_mantle()
            };

            let panel_resp = egui::SidePanel::right(format!("preview_sidepanel_{}", window_tag))
                .width_range(min_pw..=max_pw)
                .default_width(pw)
                .resizable(true)
                .show_separator_line(false)
                .frame(egui::Frame {
                    fill: prev_fill,
                    ..Default::default()
                })
                .show(ctx, |ui| {
                    crate::ui::preview_panel::render(ui, t, state, tx);
                });

            let panel_rect = panel_resp.response.rect;
            let is_primary_down = ctx.input(|i| i.pointer.primary_down());
            let press_origin = ctx.input(|i| i.pointer.press_origin());

            let resizing_id = egui::Id::new(format!("preview_resizing_in_progress_{}", window_tag));
            let mut was_resizing: bool = ctx.data_mut(|d| d.get_temp(resizing_id).unwrap_or(false));

            if is_primary_down {
                if !was_resizing {
                    if let Some(p) = press_origin {
                        if (p.x - panel_rect.left()).abs() < 24.0 || panel_rect.contains(p) {
                            was_resizing = true;
                        }
                    }
                }
            } else {
                was_resizing = false;
            }
            ctx.data_mut(|d| d.insert_temp(resizing_id, was_resizing));
            preview_is_resizing = was_resizing;
            state.is_resizing_preview = was_resizing;

            // Visual resize grip handle on the left divider
            let handle_hovered = ctx.input(|i| {
                i.pointer.hover_pos().map(|p| (p.x - panel_rect.left()).abs() < 14.0 && p.y >= panel_rect.top() && p.y <= panel_rect.bottom()).unwrap_or(false)
            });
            if handle_hovered || was_resizing {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            let handle_color = if was_resizing {
                t.colors.accent()
            } else if handle_hovered {
                Color32::from_rgba_unmultiplied(t.colors.accent().r(), t.colors.accent().g(), t.colors.accent().b(), 200)
            } else {
                Color32::from_rgba_unmultiplied(t.colors.border().r(), t.colors.border().g(), t.colors.border().b(), 160)
            };
            let pill_h = 56.0_f32;
            let pill_w = if handle_hovered || was_resizing { 5.0 } else { 3.5 };
            let pill_rect = egui::Rect::from_center_size(
                egui::Pos2::new(panel_rect.left(), panel_rect.center().y),
                egui::Vec2::new(pill_w, pill_h)
            );
            ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new(format!("preview_grip_layer_{}", window_tag))))
                .rect_filled(pill_rect, egui::Rounding::same(2.0), handle_color);

            // Kullanıcı panel genişliğini değiştirdiğinde state'e yaz
            let actual_w = panel_resp.response.rect.width();
            if actual_w > 0.0 && (was_resizing || ctx.input(|i| i.pointer.is_decidedly_dragging()) || state.preview_width.is_some()) {
                state.preview_width = Some(actual_w.clamp(min_pw, max_pw));
            }
        }

        ctx.data_mut(|d| d.insert_temp(egui::Id::new(format!("is_resizing_preview_{}", window_tag)), preview_is_resizing));
        state.is_resizing_preview = preview_is_resizing;

        // ── Bottom Terminal Panel / File Chooser Bar / Status Bar ───────
        if is_chooser {
            crate::ui::file_chooser::render_bottom_bar(ctx, t, state);
        } else {
            // Bottom Terminal Panel (VS Codium style)
            crate::ui::terminal_panel::render_tagged(ctx, t, state, tx, window_tag);

            // Bottom Status Bar (Always docked and visible at bottom, Nemo style)
            crate::ui::statusbar::render_bottom_panel_tagged(ctx, t, state, window_tag);
        }

        // ── Ana içerik ───────────────────────────────────────────────────
        egui::CentralPanel::default().show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            crate::ui::theme_assets::render_canvas_wallpaper(ui, t, panel_rect, state.perf_settings.animate_grid_gifs);

            ui.push_id(window_tag, |ui| {
                if state.dual_pane {
                    // ── Dual Pane layout ─────────────────────────────────────
                    let avail_w  = ui.available_width();
                    let splitter = 4.0_f32;
                    let (left_pane_w, right_pane_w) = crate::state::compute_dual_pane_widths(avail_w, splitter, state.dual_pane_ratio);

                    // Shared toolbar
                    crate::ui::toolbar::render(ui, t, state);

                    let body_h = ui.available_height().max(40.0);

                    // Check pointer interaction BEFORE rendering either pane so active pane switch & splitter resize guard happen immediately
                    let cursor_pos = ui.cursor().min;
                    let prev_bounds = state.dual_pane_area_bounds;
                    state.dual_pane_area_bounds = Some((cursor_pos.x, avail_w));
                    if prev_bounds != state.dual_pane_area_bounds {
                        ui.ctx().request_repaint();
                    }

                    let sp_drag_id = ui.make_persistent_id(format!("{}_pane_splitter_drag", window_tag));
                    let panes_resizing_id = egui::Id::new(format!("is_resizing_panes_{}", window_tag));
                    let tab_div_resizing: bool = ui.ctx().data_mut(|d| d.get_temp(egui::Id::new("tab_div_resizing")).unwrap_or(false));
                    let (sp_primary_down, sp_press_origin) = ui.ctx().input(|i| (i.pointer.primary_down(), i.pointer.press_origin()));
                    let sp_hit_rect = egui::Rect::from_min_max(
                        egui::pos2(cursor_pos.x + left_pane_w - 5.0, cursor_pos.y),
                        egui::pos2(cursor_pos.x + left_pane_w + splitter + 5.0, cursor_pos.y + body_h),
                    );
                    let mut was_resizing_panes: bool = ui.ctx().data_mut(|d| d.get_temp(panes_resizing_id).unwrap_or(false));
                    if sp_primary_down {
                        if !was_resizing_panes {
                            if tab_div_resizing
                                || ui.ctx().dragged_id() == Some(sp_drag_id)
                                || sp_press_origin.map_or(false, |p| sp_hit_rect.contains(p))
                            {
                                was_resizing_panes = true;
                            }
                        }
                    } else {
                        was_resizing_panes = false;
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(panes_resizing_id, was_resizing_panes));
                    state.is_resizing_panes = was_resizing_panes || tab_div_resizing;
                    if state.is_resizing_panes {
                        state.is_rubber_banding = false;
                    }

                    let left_rect = egui::Rect::from_min_size(cursor_pos, egui::Vec2::new(left_pane_w, body_h));
                    let right_rect = egui::Rect::from_min_size(egui::pos2(cursor_pos.x + left_pane_w + splitter, cursor_pos.y), egui::Vec2::new(right_pane_w, body_h));

                    let modal_blocking = !matches!(
                        state.panels.active,
                        crate::state::ActivePanel::None | crate::state::ActivePanel::Preview
                    ) || state.panels.context_menu.is_some();

                    let ptr_interact = if modal_blocking
                        || state.drag.dragging
                        || state.is_rubber_banding
                        || state.is_resizing_panes
                        || ui.ctx().dragged_id().is_some()
                    {
                        None
                    } else {
                        ui.ctx().input(|i| {
                            if i.pointer.primary_pressed() || i.pointer.secondary_pressed() {
                                i.pointer.interact_pos()
                                    .or(i.pointer.press_origin())
                                    .or(i.pointer.latest_pos())
                            } else {
                                None
                            }
                        })
                    };

                    if let Some(pos) = ptr_interact {
                        if left_rect.contains(pos) && state.active_pane == crate::state::PaneId::Right {
                            state.switch_active_pane();
                        } else if right_rect.contains(pos) && state.active_pane == crate::state::PaneId::Left {
                            state.switch_active_pane();
                        }
                    }

                    let left_active = state.active_pane == crate::state::PaneId::Left;
                    let snap_clone  = state.right_pane.clone();

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;

                        // ── Sol pane body ──────────────────────────────────────
                        let (left_body_rect, left_body_resp) = ui.allocate_exact_size(egui::Vec2::new(left_pane_w, body_h), egui::Sense::hover());

                        let ptr_pos = ui.ctx().pointer_interact_pos()
                            .or_else(|| ui.ctx().pointer_latest_pos())
                            .or_else(|| ui.ctx().pointer_hover_pos())
                            .or_else(|| ui.input(|i| i.pointer.latest_pos()));
                        let left_hovered = left_body_resp.hovered() || ptr_pos.map_or(false, |p| left_body_rect.contains(p));

                        // Drag & Drop onto inactive left pane (evaluated before children run)
                        if !left_active && state.drag.dragging && left_hovered {
                            ui.painter().rect_stroke(left_body_rect, egui::Rounding::same(t.shape.radius_sm), egui::Stroke::new(1.5_f32, t.colors.accent()));
                            if ui.input(|i| i.pointer.any_released()) {
                                if let Some(ref snap) = snap_clone {
                                    let dest = snap.nav.current_path.clone();
                                    state.drop_files_into_dir(dest);
                                }
                            }
                        }

                        let left_tag = format!("{}_left", window_tag);
                        let mut left_body_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_body_rect).layout(egui::Layout::top_down(egui::Align::Min)));
                        if left_active {
                            render_active_pane(&mut left_body_ui, t, state, &left_tag, tx);
                        } else {
                            if let Some(ref snap) = snap_clone {
                                render_inactive_pane(&mut left_body_ui, t, snap, &left_tag, state, tx);
                            }
                        }

                        // Splitter — sade klasik ayırıcı (sürüklenebilir; üst sekme ayracıyla birebir aynı hizada hareket eder)
                        let (sp_rect, _) = ui.allocate_exact_size(egui::Vec2::new(splitter, body_h), egui::Sense::hover());
                        let sp_resp = ui.interact(sp_rect.expand2(egui::Vec2::new(4.0, 0.0)), sp_drag_id, egui::Sense::click_and_drag());
                        if sp_resp.dragged() {
                            state.is_resizing_panes = true;
                            state.is_rubber_banding = false;
                        }
                        if sp_resp.hovered() || sp_resp.dragged() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        }
                        if sp_resp.dragged() && !state.drag.dragging {
                            let pointer_x = ui.ctx().pointer_interact_pos().map(|p| p.x).unwrap_or(sp_rect.center().x);
                            let usable = (avail_w - splitter).max(160.0);
                            state.dual_pane_ratio = ((pointer_x - cursor_pos.x - splitter * 0.5) / usable).clamp(0.20, 0.80);
                            ui.ctx().request_repaint();
                        }
                        if sp_resp.drag_stopped() {
                            crate::theme::save_dual_pane_ratio(state.dual_pane_ratio);
                        }
                        if sp_resp.double_clicked() {
                            state.dual_pane_ratio = 0.5;
                            crate::theme::save_dual_pane_ratio(0.5);
                        }
                        let line_col = if sp_resp.hovered() || sp_resp.dragged() {
                            t.colors.accent()
                        } else {
                            t.colors.border()
                        };
                        ui.painter().vline(
                            sp_rect.center().x,
                            sp_rect.top()..=sp_rect.bottom(),
                            egui::Stroke::new(1.0_f32, line_col),
                        );

                        // ── Sağ pane body ──────────────────────────────────────
                        let (right_body_rect, right_body_resp) = ui.allocate_exact_size(egui::Vec2::new(right_pane_w, body_h), egui::Sense::hover());
                        let right_hovered = right_body_resp.hovered() || ptr_pos.map_or(false, |p| right_body_rect.contains(p));

                        // Drag & Drop onto inactive right pane (evaluated before children run)
                        if left_active && state.drag.dragging && right_hovered {
                            ui.painter().rect_stroke(right_body_rect, egui::Rounding::same(t.shape.radius_sm), egui::Stroke::new(1.5_f32, t.colors.accent()));
                            if ui.input(|i| i.pointer.any_released()) {
                                if let Some(ref snap) = snap_clone {
                                    let dest = snap.nav.current_path.clone();
                                    state.drop_files_into_dir(dest);
                                }
                            }
                        }

                        let right_tag = format!("{}_right", window_tag);
                        let mut right_body_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_body_rect).layout(egui::Layout::top_down(egui::Align::Min)));
                        if !left_active {
                            render_active_pane(&mut right_body_ui, t, state, &right_tag, tx);
                        } else {
                            if let Some(ref snap) = snap_clone {
                                render_inactive_pane(&mut right_body_ui, t, snap, &right_tag, state, tx);
                            }
                        }
                    });

                } else {
                    state.dual_pane_area_bounds = None;
                    state.is_resizing_panes = false;
                    // ── Single Pane (normal) ─────────────────────────────────
                    crate::ui::toolbar::render(ui, t, state);
                    ui.add_space(t.spacing.sm);
                    match state.panels.active {
                        crate::state::ActivePanel::DevicesView => {
                            crate::ui::devices_view::render(ui, t, state, tx);
                        }
                        crate::state::ActivePanel::StorageView => {
                            crate::ui::storage_view::render(ui, t, state, tx);
                        }
                        _ => {
                            let single_tag = format!("{}_single", window_tag);
                            crate::ui::file_grid::render_tagged(ui, t, state, &single_tag);
                        }
                    }
                }
            });

            if !state.panels.active.is_canvas_view() {
                crate::ui::theme_assets::render_corner_mascot(ui, t, panel_rect, state.perf_settings.animate_grid_gifs);
            }
        });

        // ── Modal Paneller (overlay olarak + açılış animasyonu izleyici) ─────────
        {
            let anim_tag = format!("{:?}", state.panels.active);
            let prev_id = egui::Id::new("aex_prev_active_panel_tag");
            let prev_tag: Option<String> = ctx.data_mut(|d| d.get_temp(prev_id));
            if prev_tag.as_deref() != Some(&anim_tag) {
                ctx.data_mut(|d| {
                    d.insert_temp(prev_id, anim_tag);
                    d.insert_temp(egui::Id::new("aex_active_modal_opened_at"), std::time::Instant::now());
                });
            }
        }
        match state.panels.active.clone() {
            crate::state::ActivePanel::Mount => {
                crate::ui::mount_panel::render(ctx, t, state, tx, runtime);
            }
            crate::state::ActivePanel::Settings => {
                crate::ui::settings::render(ctx, t, state, theme_engine);
            }
            crate::state::ActivePanel::OpenWith(path) => {
                let path = path.clone();
                crate::ui::open_with::render(ctx, t, state, &path);
            }
            crate::state::ActivePanel::Properties(path) => {
                let path = path.clone();
                crate::ui::properties::render(ctx, t, state, &path);
            }
            crate::state::ActivePanel::Checksum(path, md5, sha256) => {
                let (path, md5, sha256) = (path.clone(), md5.clone(), sha256.clone());
                render_checksum_dialog(ctx, t, state, &path, &md5, &sha256);
            }
            crate::state::ActivePanel::Compress => {
                let sel = state.selected_paths();
                let cur = state.nav.current_path.clone();
                render_compress_dialog(ctx, t, state, sel, cur, tx);
            }
            crate::state::ActivePanel::BulkRename => {
                crate::ui::bulk_rename::render(ctx, t, state);
            }
            crate::state::ActivePanel::DevicesView => {
                // DevicesView CentralPanel içinde render edilir
            }
            crate::state::ActivePanel::Network => {
                crate::ui::network::render(ctx, t, state);
            }
            crate::state::ActivePanel::Commands => {
                crate::ui::commands_panel::render(ctx, t, state);
            }
            crate::state::ActivePanel::Plugins => {
                crate::ui::plugins_panel::render(ctx, t, state, tx);
            }
            crate::state::ActivePanel::QuickLook(path) => {
                crate::ui::quick_overlays::render_quick_look(ctx, t, state, &path, tx);
            }
            crate::state::ActivePanel::Diff(left, right) => {
                crate::ui::quick_overlays::render_diff_overlay(ctx, t, state, &left, &right);
            }
            crate::state::ActivePanel::CommandPalette => {
                crate::ui::quick_overlays::render_command_palette(ctx, t, state, theme_engine, tx);
            }
            _ => {}
        }

        // ── Context Menu ─────────────────────────────────────────────────
        if state.panels.context_menu.is_some() {
            crate::ui::context_menu::render(ctx, t, state, tx, runtime);
        }

        // ── Bildirimler ──────────────────────────────────────────────────
        crate::ui::notifications::render(ctx, t, state);

        // ── Root Authentication Dialog ───────────────────────────────────
        if state.pending_root_auth.is_some() {
            render_root_auth_dialog(ctx, t, state, tx);
        }

        // ── File Conflict Dialog ─────────────────────────────────────────
        if state.conflict_dialog.is_some() {
            render_conflict_dialog(ctx, t, state);
        }

        // ── Delete Error Dialog ──────────────────────────────────────────
        if state.delete_error_dialog.is_some() {
            render_delete_error_dialog(ctx, t, state);
        }

        // ── Disk Rename & Properties Dialogs ─────────────────────────────
        if state.disk_rename_dialog.is_some() {
            render_disk_rename_dialog(ctx, t, state, tx);
        }
        if state.ntfs_fix_dialog.is_some() {
            crate::ui::mount_panel::render_ntfs_fix_dialog(ctx, t, state, tx);
        }
        if state.disk_properties_dialog.is_some() {
            render_disk_properties_dialog(ctx, t, state);
        }
        if state.show_sys_deps_modal {
            render_sys_deps_modal(ctx, t, state);
        }

        // ── Fullscreen Video Overlay (arch-explorer-sorcerer style) ──────
        if state.is_video_fullscreen {
            render_fullscreen_video(ctx, t, state);
        }

        // ── OS-level Drag & Drop (External files dropped from Nemo, Firefox, Chrome, Desktop) ──
        let hovered_files = ctx.input(|i| i.raw.hovered_files.clone());
        let is_recent_internal_drag = state.drag.dragging
            || state.drag.last_drag_time.map_or(false, |t| t.elapsed() < std::time::Duration::from_millis(2000));

        if !hovered_files.is_empty() && !is_recent_internal_drag {
            let screen_rect = ctx.screen_rect();
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new(format!("dnd_hover_overlay_{}", window_tag))));
            p.rect_stroke(
                screen_rect.shrink(4.0),
                egui::Rounding::same(10.0),
                egui::Stroke::new(3.0_f32, t.colors.accent()),
            );
            p.rect_filled(
                screen_rect.shrink(4.0),
                egui::Rounding::same(10.0),
                egui::Color32::from_rgba_unmultiplied(t.colors.accent().r(), t.colors.accent().g(), t.colors.accent().b(), 25),
            );
        }

        let dropped_files = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped_files.is_empty() {
            let mut paths = Vec::new();
            for f in dropped_files {
                if let Some(ref p) = f.path {
                    paths.push(p.to_string_lossy().to_string());
                }
            }
            if paths.is_empty() {
                // Wayland veya bazı masaüstü istemcilerinde file path yerine raw bytes veya URI listesi gelebilir
                for f in ctx.input(|i| i.raw.dropped_files.clone()) {
                    if let Some(bytes) = f.bytes {
                        if let Ok(text) = std::str::from_utf8(&bytes) {
                            let parsed = crate::backend::clipboard::parse_uri_list_string(text);
                            if !parsed.is_empty() {
                                paths.extend(parsed);
                            }
                        }
                    }
                }
            }

            // Eğer bırakılan dosyalar bu uygulamanın kendi başlattığı dahili sürüklemeden geldiyse,
            // bunu harici (external) bir transfer gibi ele alma!
            let is_from_self = if let Some(last_time) = state.drag.last_drag_time {
                if last_time.elapsed() < std::time::Duration::from_millis(10000) {
                    paths.iter().any(|p| {
                        let p_path = std::path::Path::new(p);
                        state.drag.last_drag_sources.iter().any(|src| {
                            p == src || std::path::Path::new(src) == p_path
                        })
                    })
                } else {
                    false
                }
            } else {
                false
            };

            let is_internal_drag = state.drag.dragging || is_from_self;
            let internal_drop_recent = ctx.data_mut(|d| {
                d.remove_temp::<i64>(egui::Id::new("internal_drop_handled_ms"))
                    .map_or(false, |ts_ms| (0..1500).contains(&(chrono::Utc::now().timestamp_millis() - ts_ms)))
            });
            if is_from_self && internal_drop_recent {
                state.drag.cancel();
                state.drag.last_drag_sources.clear();
                state.drag.last_drag_target_dir = None;
                state.drag.last_drag_time = None;
                ctx.data_mut(|d| {
                    d.remove_temp::<(String, i64)>(egui::Id::new("hovered_folder_path_for_drop"));
                });
                return;
            }

            // Target directory calculation (include last hovered subfolder during Wayland OS DnD)
            let hovered_subfolder_drop = ctx.data_mut(|d| {
                d.remove_temp::<(String, i64)>(egui::Id::new("hovered_folder_path_for_drop"))
                    .and_then(|(p, ts_ms)| {
                        let age_ms = chrono::Utc::now().timestamp_millis() - ts_ms;
                        if (0..1200).contains(&age_ms) { Some(p) } else { None }
                    })
            });
            let explicit_target_dir = state
                .drag
                .target_dir
                .take()
                .or_else(|| state.drag.last_drag_target_dir.take())
                .or(hovered_subfolder_drop);
            let mut dropped_on_other_pane = false;
            let target_dir = if let Some(target) = explicit_target_dir.clone() {
                target
            } else if state.dual_pane {
                let screen_w = ctx.screen_rect().width();
                let ptr_x = ctx.pointer_interact_pos()
                    .or_else(|| ctx.pointer_latest_pos())
                    .or_else(|| ctx.pointer_hover_pos())
                    .or_else(|| ctx.input(|i| i.pointer.latest_pos()))
                    .map(|p| p.x)
                    .unwrap_or(0.0);

                let sidebar_w = if ctx.data_mut(|d| d.get_temp::<bool>(egui::Id::new("sidebar_collapsed")).unwrap_or(false)) {
                    0.0
                } else {
                    t.layout.sidebar_width
                };
                let content_w = (screen_w - sidebar_w).max(100.0);
                let mid_x = sidebar_w + content_w / 2.0;

                let left_active = state.active_pane == crate::state::PaneId::Left;
                if ptr_x > mid_x {
                    if left_active {
                        dropped_on_other_pane = true;
                        state.other_pane_path().unwrap_or_else(|| state.active_context_path())
                    } else {
                        state.active_context_path()
                    }
                } else {
                    if left_active {
                        state.active_context_path()
                    } else {
                        dropped_on_other_pane = true;
                        state.other_pane_path().unwrap_or_else(|| state.active_context_path())
                    }
                }
            } else {
                state.active_context_path()
            };

            let search_blank_drop_blocked = is_internal_drag
                && state.search.active
                && explicit_target_dir.is_none()
                && !dropped_on_other_pane;

            let pointer_pos = ctx.pointer_interact_pos()
                .or_else(|| ctx.pointer_latest_pos())
                .or_else(|| ctx.pointer_hover_pos())
                .or_else(|| ctx.input(|i| i.pointer.latest_pos()));

            let is_over_tab_bar = if let Some(p) = pointer_pos {
                let tab_bar_rect = ctx.data_mut(|d| {
                    d.get_temp::<egui::Rect>(egui::Id::new(format!("tab_bar_rect_{}", window_tag)))
                        .or_else(|| d.get_temp::<egui::Rect>(egui::Id::new("tab_bar_rect")))
                });
                tab_bar_rect.map_or_else(|| p.y < 76.0, |r| r.contains(p) || p.y <= r.bottom())
            } else {
                false
            };

            let copy_mode = state.drag.copy_mode;
            let sources = if !paths.is_empty() {
                paths.clone()
            } else {
                state.drag.sources.clone()
            };

            state.drag.cancel();
            state.drag.last_drag_sources.clear();
            state.drag.last_drag_target_dir = None;
            state.drag.last_drag_time = None;

            if is_chooser {
                if !is_internal_drag && !sources.is_empty() {
                    crate::ui::file_chooser::handle_dropped_paths_in_chooser(state, &sources);
                    ctx.request_repaint();
                }
            } else if is_over_tab_bar {
                // Eğer bu sürükleme kendi uygulamamızdan geldiyse (is_internal_drag veya is_from_self),
                // tab_bar.rs (egui) bu olayı zaten işleyip yeni sekmeyi açtı!
                // Tekrar sekme açarak çift sekme (duplicate tab) oluşmasını engelle!
                if is_internal_drag || is_from_self {
                    log::info!("Files dropped onto TabBar from internal drag, already handled by tab_bar (no duplicate)");
                } else {
                    // Sadece harici uygulamalardan (Nautilus, Dolphin, tarayıcı vb.) sekme çubuğuna bırakıldığında aç:
                    log::info!("External files dropped onto TabBar, opening as new tabs at the end: {:?}", sources);
                    for s in sources {
                        let p = std::path::Path::new(&s);
                        let target = if p.is_dir() {
                            s.clone()
                        } else if let Some(parent) = p.parent() {
                            parent.to_string_lossy().to_string()
                        } else {
                            s.clone()
                        };
                        let name = std::path::Path::new(&target).file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| target.clone());
                        state.open_in_new_tab_at_end(target);
                        state.notify.info(format!("Yeni sekme açıldı: {}", name));
                    }
                }
                ctx.request_repaint();
            } else {
                // Sürüklenen dosya kendi bulunduğu klasöre bırakıldıysa (iptal / no-op): Asla kopya oluşturma!
                let effective_sources: Vec<String> = sources.into_iter().filter(|s| {
                    let s_path = std::path::Path::new(s);
                    if let Some(parent) = s_path.parent() {
                        let is_same_dir = match (parent.canonicalize(), std::path::Path::new(&target_dir).canonicalize()) {
                            (Ok(p1), Ok(p2)) => p1 == p2,
                            _ => parent.to_string_lossy().trim_end_matches('/') == target_dir.trim_end_matches('/'),
                        };
                        !is_same_dir
                    } else {
                        true
                    }
                }).collect();

                if search_blank_drop_blocked {
                    log::info!("Search active: blank-area internal drop ignored (only folder/bookmark/breadcrumb/tab/other-pane drops execute)");
                } else if effective_sources.is_empty() {
                    log::info!("Drag dropped back to source directory, no-op");
                } else {
                    let is_copy = if is_internal_drag { copy_mode } else { true };
                    log::info!("Files dropped into {} (copy={}): {:?}", target_dir, is_copy, effective_sources);
                    state.notify.info(format!("{} öğe aktarılıyor -> {}", effective_sources.len(), target_dir));
                    state.start_transfer_drag(effective_sources, target_dir, is_copy);
                    ctx.request_repaint();
                }
            }
        }

        // ── Floating Drag Ghost / Badge ──────────────────────────────────
        if state.drag.dragging && !state.drag.sources.is_empty() && !ctx.input(|i| i.pointer.any_released()) {
            let pointer_pos = ctx.pointer_interact_pos()
                .or_else(|| ctx.pointer_latest_pos())
                .or_else(|| ctx.pointer_hover_pos())
                .or_else(|| ctx.input(|i| i.pointer.latest_pos()));

            if let Some(pos) = pointer_pos {
                let badge_pos = pos + egui::vec2(14.0, 14.0);
                let first = &state.drag.sources[0];
                let count = state.drag.sources.len();

                let p = std::path::Path::new(first);
                let is_dir = p.is_dir()
                    || (first.starts_with("adb://") && (first.ends_with('/') || !first.split('/').last().unwrap_or("").contains('.')))
                    || state.dir.entries.iter().find(|e| &e.path == first).map_or(false, |e| e.is_dir);

                let name = if let Some(e) = state.dir.entries.iter().find(|e| &e.path == first) {
                    e.name.clone()
                } else {
                    let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    if n.is_empty() { first.clone() } else { n }
                };

                let (icon_str, icon_color) = if is_dir {
                    (crate::ui::icon(t, "folder"), crate::ui::folder_color_for_path(t, first))
                } else {
                    let ext = p.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
                    let entry = crate::backend::fs_ops::FileEntry {
                        name: name.clone(),
                        path: first.clone(),
                        is_dir: false,
                        is_symlink: p.is_symlink(),
                        size: 0,
                        modified: String::new(),
                        created: String::new(),
                        accessed: String::new(),
                        permissions: String::new(),
                        mime_type: String::new(),
                        extension: ext,
                        hidden: false,
                        is_executable: false,
                    };
                    (crate::ui::file_icon(t, &entry), crate::ui::icon_color_for_entry(t, &entry))
                };

                let truncated_name = if name.chars().count() > 24 {
                    format!("{}…", name.chars().take(23).collect::<String>())
                } else {
                    name
                };

                let font_icon = egui::FontId::new(14.0, egui::FontFamily::Monospace);
                let font_text = egui::FontId::new(12.0, egui::FontFamily::Proportional);
                let font_pill = egui::FontId::new(10.0, egui::FontFamily::Proportional);

                let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("drag_ghost_badge")));

                let icon_w = painter.layout_no_wrap(icon_str.to_string(), font_icon.clone(), icon_color).size().x;
                let text_w = painter.layout_no_wrap(truncated_name.clone(), font_text.clone(), t.colors.text_primary()).size().x;

                let pill_w = if count > 1 {
                    let pill_str = format!("+{}", count - 1);
                    painter.layout_no_wrap(pill_str, font_pill.clone(), egui::Color32::WHITE).size().x + 10.0
                } else {
                    0.0
                };

                let (act_text, act_col): (Option<&str>, Color32) = if state.drag.target_dir.as_deref().map_or(false, |d| d.contains("Trash") || d.starts_with("trash:")) {
                    (Some("Çöpe At"), t.colors.danger())
                } else if state.drag.copy_mode {
                    (Some("Kopyala"), t.colors.accent())
                } else if state.drag.target_dir.is_some() {
                    (Some("Taşı"), t.colors.info())
                } else {
                    (None, t.colors.accent())
                };
                let act_w = if let Some(at) = act_text {
                    painter.layout_no_wrap(at.to_string(), font_pill.clone(), Color32::WHITE).size().x + 12.0
                } else {
                    0.0
                };

                let total_w = (icon_w + 8.0 + text_w
                    + if count > 1 { 8.0 + pill_w } else { 0.0 }
                    + if act_w > 0.0 { 8.0 + act_w } else { 0.0 }
                    + 20.0).clamp(72.0, 420.0);
                let total_h = 30.0_f32;

                let screen = ctx.screen_rect();
                let mut badge_rect = egui::Rect::from_min_size(badge_pos, egui::vec2(total_w, total_h));

                if badge_rect.max.x > screen.max.x - 8.0 {
                    badge_rect = badge_rect.translate(egui::vec2(-(total_w + 24.0), 0.0));
                }
                if badge_rect.max.y > screen.max.y - 8.0 {
                    badge_rect = badge_rect.translate(egui::vec2(0.0, -(total_h + 24.0)));
                }

                // Multi-file card stack depth effect
                if count > 1 {
                    let back_rect = badge_rect.translate(egui::vec2(-3.0, -3.0));
                    painter.rect_filled(
                        back_rect,
                        egui::Rounding::same(6.0),
                        Color32::from_rgba_unmultiplied(t.colors.bg_surface1().r(), t.colors.bg_surface1().g(), t.colors.bg_surface1().b(), 200),
                    );
                    painter.rect_stroke(back_rect, egui::Rounding::same(6.0), egui::Stroke::new(1.0, t.colors.border()));
                }

                // Shadow
                painter.rect_filled(
                    badge_rect.translate(egui::vec2(2.0, 3.0)),
                    egui::Rounding::same(7.0),
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, 95),
                );

                // Background: semi-transparent dark crust
                let bg_color = egui::Color32::from_rgba_unmultiplied(
                    t.colors.bg_crust().r(),
                    t.colors.bg_crust().g(),
                    t.colors.bg_crust().b(),
                    238,
                );
                painter.rect_filled(badge_rect, egui::Rounding::same(6.0), bg_color);

                // Border: Theme accent or Copy/Trash indicator color
                painter.rect_stroke(
                    badge_rect,
                    egui::Rounding::same(6.0),
                    egui::Stroke::new(1.4_f32, act_col),
                );

                // Icon
                let icon_pos = egui::pos2(badge_rect.left() + 10.0, badge_rect.center().y);
                painter.text(
                    icon_pos,
                    egui::Align2::LEFT_CENTER,
                    icon_str,
                    font_icon,
                    icon_color,
                );

                // Text
                let mut cur_x = badge_rect.left() + 10.0 + icon_w + 8.0;
                painter.text(
                    egui::pos2(cur_x, badge_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    &truncated_name,
                    font_text,
                    t.colors.text_primary(),
                );
                cur_x += text_w;

                // Multi-item pill (+N)
                if count > 1 {
                    cur_x += 6.0;
                    let pill_str = format!("+{}", count - 1);
                    let pill_rect = egui::Rect::from_min_size(
                        egui::pos2(cur_x, badge_rect.center().y - 8.0),
                        egui::vec2(pill_w, 16.0),
                    );
                    painter.rect_filled(
                        pill_rect,
                        egui::Rounding::same(8.0),
                        t.colors.bg_surface2(),
                    );
                    painter.text(
                        pill_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        pill_str,
                        font_pill.clone(),
                        egui::Color32::WHITE,
                    );
                    cur_x += pill_w;
                }

                // Action pill (Kopyala / Taşı / Çöpe At)
                if let Some(at) = act_text {
                    cur_x += 6.0;
                    let act_rect = egui::Rect::from_min_size(
                        egui::pos2(cur_x, badge_rect.center().y - 8.0),
                        egui::vec2(act_w, 16.0),
                    );
                    painter.rect_filled(act_rect, egui::Rounding::same(8.0), act_col);
                    painter.text(
                        act_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        at,
                        font_pill,
                        Color32::WHITE,
                    );
                }
            }
        }

        // ── End of frame drag cleanup ────────────────────────────────────
        // If mouse button was released anywhere and no drop handled it, cancel drag
        if state.drag.dragging && ctx.input(|i| i.pointer.any_released() || !i.pointer.any_down() || !i.pointer.button_down(egui::PointerButton::Primary)) {
            state.drag.cancel();
            state.drag.last_drag_sources.clear();
            state.drag.last_drag_time = None;
        }
    }

    pub fn render_ui(&mut self, ctx: &egui::Context) {
        Self::render_single_window_ui(ctx, &mut self.theme, &mut self.state, &self.tx, &self.runtime, "win_root");
    }
}

// ── Pane helpers ──────────────────────────────────────────────────────────────

fn pane_indicator(ui: &mut egui::Ui, t: &crate::theme::types::AexTheme, state: &AppState) {
    use egui::RichText;
    let c = &t.colors;
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        for (id, label) in [(crate::state::PaneId::Left, "◀ Left"), (crate::state::PaneId::Right, "Right ▶")] {
            let active = state.active_pane == id;
            ui.label(RichText::new(label)
                .color(if active { c.accent() } else { c.text_disabled() })
                .size(t.typography.size_xs));
            if id == crate::state::PaneId::Left {
                ui.add_space(8.0);
            }
        }
    });
    ui.add_space(2.0);
}

pub(crate) fn render_active_pane(
    ui: &mut egui::Ui,
    t: &crate::theme::types::AexTheme,
    state: &mut AppState,
    pane_tag: &str,
    tx: &std::sync::mpsc::Sender<BackendMsg>,
) {
    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
    match state.panels.active {
        crate::state::ActivePanel::DevicesView => {
            crate::ui::devices_view::render(ui, t, state, tx);
        }
        crate::state::ActivePanel::StorageView => {
            crate::ui::storage_view::render(ui, t, state, tx);
        }
        _ => {
            crate::ui::file_grid::render_tagged(ui, t, state, pane_tag);
        }
    }
}

pub(crate) fn render_inactive_pane(
    ui: &mut egui::Ui,
    t: &crate::theme::types::AexTheme,
    snap: &crate::state::PaneSnapshot,
    pane_tag: &str,
    state: &mut AppState,
    tx: &std::sync::mpsc::Sender<BackendMsg>,
) {
    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
    if snap.is_devices_view {
        crate::ui::devices_view::render(ui, t, state, tx);
    } else if snap.is_storage_view {
        crate::ui::storage_view::render(ui, t, state, tx);
    } else {
        crate::ui::file_grid::render_snapshot_styled(
            ui,
            t,
            snap,
            pane_tag,
            state.active_list_columns(),
            state.perf_settings.animate_grid_gifs,
            state.active_sticky_list_headers(),
        );
    }
}

// ── Checksum Dialog ───────────────────────────────────────────────────────────

fn render_checksum_dialog(
    ctx: &egui::Context,
    t: &crate::theme::types::AexTheme,
    state: &mut AppState,
    path: &str,
    md5: &str,
    sha256: &str,
) {
    use egui::*;
    let c  = &t.colors;
    let s  = &t.shape;
    let sp = &t.spacing;

    let screen = ctx.screen_rect();
    egui::Area::new(Id::new("checksum_backdrop"))
        .fixed_pos(screen.min).order(Order::Background)
        .show(ctx, |ui| {
            ui.painter().rect_filled(screen, Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0,0,0,140));
            if ui.allocate_rect(screen, Sense::click()).clicked() { state.panels.close(); }
        });

    let pw = 480.0_f32; let ph = 220.0_f32;
    egui::Area::new(Id::new("checksum_dialog"))
        .fixed_pos(Pos2::new(screen.center().x - pw/2.0, screen.center().y - ph/2.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame {
                fill: c.bg_mantle(),
                rounding: Rounding::same(s.radius_lg),
                stroke: Stroke::new(1.0_f32, c.border()),
                inner_margin: Margin::same(sp.lg),
                shadow: epaint::Shadow { offset: Vec2::new(0.0,8.0), blur: 20.0,
                    spread: 0.0, color: Color32::from_rgba_unmultiplied(0,0,0,100) },
                ..Default::default()
            }.show(ui, |ui| {
                ui.set_width(pw - sp.lg * 2.0);
                // Header
                ui.horizontal(|ui| {
                    ui.label(RichText::new("# Checksum").color(c.accent())
                        .size(t.typography.size_lg).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("✕").clicked() { state.panels.close(); }
                    });
                });
                ui.label(RichText::new(
                    std::path::Path::new(path).file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                ).color(c.text_hint()).size(t.typography.size_xs));

                ui.add_space(sp.md);

                // MD5 row
                hash_row(ui, t, "MD5   ", md5);
                ui.add_space(sp.xs);
                hash_row(ui, t, "SHA256", sha256);

                ui.add_space(sp.md);
                ui.label(RichText::new("Click a hash to copy")
                    .color(c.text_disabled()).size(t.typography.size_xs).italics());
            });
        });

    if ctx.input(|i| i.key_pressed(Key::Escape)) { state.panels.close(); }
}

fn hash_row(ui: &mut egui::Ui, t: &crate::theme::types::AexTheme, label: &str, hash: &str) {
    use egui::*;
    let c = &t.colors; let s = &t.shape;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(c.text_hint())
            .size(t.typography.size_xs).monospace());
        ui.add_space(4.0);
        let resp = ui.add(
            egui::Button::new(RichText::new(hash).color(c.text_secondary())
                .size(t.typography.size_xs).monospace())
                .fill(t.colors.bg_crust())
                .rounding(Rounding::same(s.radius_sm))
                .stroke(Stroke::NONE)
        );
        if resp.clicked() {
            crate::backend::clipboard::copy_to_system_clipboard_async(hash.to_string());
        }
        if resp.hovered() {
            egui::show_tooltip_text(ui.ctx(), ui.layer_id(), Id::new("hash_tt"), "Click to copy");
        }
    });
}

// ── Compress Dialog ───────────────────────────────────────────────────────────

fn render_compress_dialog(
    ctx: &egui::Context,
    t: &crate::theme::types::AexTheme,
    state: &mut AppState,
    selected: Vec<String>,
    current_dir: String,
    tx: &std::sync::mpsc::Sender<BackendMsg>,
) {
    use egui::*;
    let c  = &t.colors;
    let s  = &t.shape;
    let sp = &t.spacing;

    let screen = ctx.screen_rect();
    egui::Area::new(Id::new("compress_backdrop"))
        .fixed_pos(screen.min).order(Order::Background)
        .show(ctx, |ui| {
            ui.painter().rect_filled(screen, Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0,0,0,140));
            if ui.allocate_rect(screen, Sense::click()).clicked() { state.panels.close(); }
        });

    let name_id  = Id::new("compress_name");
    let fmt_id   = Id::new("compress_fmt");
    let mut name: String = ctx.data_mut(|d|
        d.get_temp(name_id).unwrap_or_else(|| {
            selected.first().and_then(|p|
                std::path::Path::new(p).file_stem()
                    .map(|s| s.to_string_lossy().to_string())
            ).unwrap_or_else(|| "archive".to_string())
        })
    );
    let mut fmt: String = ctx.data_mut(|d|
        d.get_temp(fmt_id).unwrap_or_else(|| "zip".to_string())
    );

    let pw = 400.0_f32; let ph = 260.0_f32;
    egui::Area::new(Id::new("compress_dialog"))
        .fixed_pos(Pos2::new(screen.center().x - pw/2.0, screen.center().y - ph/2.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame {
                fill: c.bg_mantle(),
                rounding: Rounding::same(s.radius_lg),
                stroke: Stroke::new(1.0_f32, c.border()),
                inner_margin: Margin::same(sp.lg),
                shadow: epaint::Shadow { offset: Vec2::new(0.0,8.0), blur: 20.0,
                    spread: 0.0, color: Color32::from_rgba_unmultiplied(0,0,0,100) },
                ..Default::default()
            }.show(ui, |ui| {
                ui.set_width(pw - sp.lg * 2.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Compress Files").color(c.accent())
                        .size(t.typography.size_lg).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("✕").clicked() { state.panels.close(); }
                    });
                });
                ui.label(RichText::new(format!("{} files selected", selected.len()))
                    .color(c.text_hint()).size(t.typography.size_xs));
                ui.add_space(sp.md);

                // Name
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Name:").color(c.text_secondary())
                        .size(t.typography.size_sm));
                    ui.add_space(sp.xs);
                    ui.add(egui::TextEdit::singleline(&mut name)
                        .desired_width(200.0)
                        .font(FontId::new(t.typography.size_sm, FontFamily::Proportional)));
                });
                ui.add_space(sp.sm);

                // Format
                ui.label(RichText::new("Format:").color(c.text_secondary())
                    .size(t.typography.size_sm));
                ui.add_space(sp.xs);
                ui.horizontal(|ui| {
                    for f in &["zip", "tar.gz", "tar.bz2", "tar.xz", "7z"] {
                        let active = fmt == *f;
                        let btn = ui.add(
                            egui::Button::new(RichText::new(*f)
                                .color(if active { Color32::WHITE } else { c.text_secondary() })
                                .size(t.typography.size_xs).monospace())
                                .fill(if active { c.accent() } else { c.bg_surface0() })
                                .rounding(Rounding::same(s.radius_sm))
                                .stroke(Stroke::new(1.0_f32,
                                    if active { c.accent() } else { c.border() }))
                        );
                        if btn.clicked() { fmt = f.to_string(); }
                    }
                });
                ui.add_space(sp.lg);

                // Buttons
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(
                        RichText::new("Cancel").color(c.text_secondary())
                            .size(t.typography.size_sm))
                        .fill(Color32::TRANSPARENT).stroke(Stroke::NONE)).clicked() {
                        state.panels.close();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let dest = format!("{}/{}.{}", current_dir, name, fmt);
                        if ui.add(egui::Button::new(
                            RichText::new("Compress").color(Color32::WHITE)
                                .size(t.typography.size_sm))
                            .fill(c.accent())
                            .rounding(Rounding::same(s.radius_sm))
                            .stroke(Stroke::NONE)).clicked() {
                            let tx2 = tx.clone();
                            let sel = selected.clone();
                            let d = dest.clone(); let f = fmt.clone();
                            std::thread::spawn(move || {
                                // compress_files direkt
                                let files: Vec<&str> = sel.iter().map(|s| s.as_str()).collect();
                                let result = match f.as_str() {
                                    "zip" => std::process::Command::new("zip")
                                        .arg("-r").arg(&d).args(&files).status(),
                                    "7z" => std::process::Command::new("7z")
                                        .arg("a").arg(&d).args(&files).status(),
                                    _ => std::process::Command::new("tar")
                                        .arg(match f.as_str() {
                                            "tar.gz"  => "czf",
                                            "tar.bz2" => "cjf",
                                            "tar.xz"  => "cJf",
                                            _         => "czf",
                                        }).arg(&d).args(&files).status(),
                                };
                                match result {
                                    Ok(s) if s.success() =>
                                        tx2.send(BackendMsg::ArchiveDone { success: true,
                                            message: format!("Oluşturuldu: {}", d) }).ok(),
                                    _ => tx2.send(BackendMsg::ArchiveDone { success: false,
                                            message: "Sıkıştırma başarısız".into() }).ok(),
                                };
                            });
                            state.panels.close();
                        }
                    });
                });
            });
        });

    ctx.data_mut(|d| { d.insert_temp(name_id, name); d.insert_temp(fmt_id, fmt); });
    if ctx.input(|i| i.key_pressed(Key::Escape)) { state.panels.close(); }
}

// ── Root Authentication Dialog ────────────────────────────────────────────────

fn render_root_auth_dialog(
    ctx: &egui::Context,
    t: &crate::theme::types::AexTheme,
    state: &mut AppState,
    tx: &std::sync::mpsc::Sender<BackendMsg>,
) {
    use egui::*;
    let Some(req) = state.pending_root_auth.clone() else { return; };
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    let screen = ctx.screen_rect();
    let pw = 480.0_f32;
    let ph = 260.0_f32;
    let d_rect = Rect::from_center_size(screen.center(), Vec2::new(pw, ph));

    let show_id = Id::new("root_auth_show");
    let foc_id = Id::new("root_pw_foc_direct");

    egui::Area::new(Id::new("root_auth_backdrop"))
        .fixed_pos(screen.min).order(Order::Background)
        .show(ctx, |ui| {
            ui.painter().rect_filled(screen, Rounding::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, 150));
            let r = ui.allocate_rect(screen, Sense::click());
            let click_pos = ctx.input(|i| i.pointer.interact_pos());
            if r.clicked() && click_pos.map(|p| !d_rect.contains(p) && p.y > 36.0).unwrap_or(false) {
                state.pending_root_auth = None;
                state.pending_root_wrong = false;
                state.root_auth_password.clear();
                state.root_auth_loading = false;
                ctx.data_mut(|d| {
                    d.remove::<bool>(foc_id);
                });
            }
        });

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.pending_root_auth = None;
        state.pending_root_wrong = false;
        state.root_auth_password.clear();
        state.root_auth_loading = false;
        ctx.data_mut(|d| {
            d.remove::<bool>(foc_id);
        });
        return;
    }

    let wrong = state.pending_root_wrong;
    let is_loading = state.root_auth_loading;
    let mut show_pw: bool = ctx.data_mut(|d| d.get_temp(show_id).unwrap_or(false));
    let mut cancel = false;
    let mut submit = false;

    egui::Area::new(Id::new("root_auth_dialog"))
        .fixed_pos(d_rect.min)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame {
                fill: c.bg_mantle(),
                rounding: Rounding::same(s.radius_lg),
                stroke: Stroke::new(1.0_f32, c.border()),
                inner_margin: Margin::same(sp.lg),
                shadow: epaint::Shadow { offset: Vec2::new(0.0, 8.0), blur: 24.0, spread: 0.0, color: Color32::from_rgba_unmultiplied(0, 0, 0, 120) },
                ..Default::default()
            }.show(ui, |ui| {
                ui.set_width(pw - sp.lg * 2.0);

                // ── Titlebar ───────────────────────────────────────────────
                ui.horizontal(|ui| {
                    ui.label(RichText::new("🔐 Root / Yönetici Doğrulaması").color(c.accent()).size(t.typography.size_base).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            cancel = true;
                        }
                    });
                });

                ui.add_space(sp.xs);

                // ── Target Summary ─────────────────────────────────────────
                let summary = if let Some(ref atype) = req.auth_type {
                    if let Some(td) = atype.strip_prefix("dir_access:") {
                        format!("📁 Korumalı Dizin: {}", td)
                    } else if atype == "become_root" {
                        "⚡ Oturum Düzeyinde Root Yetkilendirmesi".to_string()
                    } else {
                        req.title.clone()
                    }
                } else {
                    req.title.clone()
                };
                ui.label(RichText::new(summary).color(c.text_secondary()).size(t.typography.size_xs));

                if wrong {
                    ui.add_space(sp.xs);
                    egui::Frame {
                        fill: c.danger().linear_multiply(0.15_f32),
                        rounding: Rounding::same(s.radius_sm),
                        stroke: Stroke::new(1.0_f32, c.danger()),
                        inner_margin: Margin::symmetric(sp.md, sp.xs),
                        ..Default::default()
                    }.show(ui, |ui| {
                        ui.label(RichText::new("🚫 Hatalı parola — lütfen tekrar deneyiniz!").color(c.danger()).size(t.typography.size_xs).strong());
                    });
                }

                ui.add_space(sp.md);

                // ── Password Input Row ─────────────────────────────────────
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Sudo Parolası:").color(c.text_primary()).size(t.typography.size_sm));
                    ui.add_space(sp.xs);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut state.root_auth_password)
                            .password(!show_pw)
                            .desired_width(260.0)
                            .hint_text("Yönetici parolanızı yazın…")
                    );
                    let foc: bool = ui.ctx().data_mut(|d| d.get_temp(foc_id).unwrap_or(false));
                    if !foc {
                        resp.request_focus();
                        ui.ctx().data_mut(|d| d.insert_temp(foc_id, true));
                    }
                    if (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        || (resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    {
                        submit = true;
                    }
                });

                ui.add_space(sp.xs);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut show_pw, RichText::new("Şifreyi göster").color(c.text_hint()).size(t.typography.size_xs));
                    ui.add_space(sp.md);
                    ui.checkbox(&mut state.root_auth_remember_session, RichText::new("Bu oturum boyunca yetkiyi hatırla (5 dk)").color(c.text_secondary()).size(t.typography.size_xs));
                });

                ui.add_space(sp.lg);

                // ── Action Buttons ─────────────────────────────────────────
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let submit_btn_label = if is_loading {
                            "⏳ Doğrulanıyor…"
                        } else {
                            "Yetkilendir"
                        };
                        let can_submit = !is_loading && !state.root_auth_password.is_empty();
                        let submit_btn = ui.add_enabled(
                            can_submit,
                            egui::Button::new(RichText::new(submit_btn_label).color(Color32::WHITE).size(t.typography.size_sm).strong())
                                .fill(if can_submit { c.accent() } else { c.bg_surface0() })
                                .rounding(Rounding::same(s.radius_sm))
                        );
                        if submit_btn.clicked() {
                            submit = true;
                        }

                        ui.add_space(sp.sm);
                        if ui.add_enabled(!is_loading, egui::Button::new(RichText::new("İptal").color(c.text_secondary()).size(t.typography.size_sm))
                            .fill(c.bg_surface0())
                            .rounding(Rounding::same(s.radius_sm))).clicked()
                        {
                            cancel = true;
                        }
                    });
                });
            });
        });

    ctx.data_mut(|d| {
        d.insert_temp(show_id, show_pw);
    });

    if cancel {
        state.pending_root_auth = None;
        state.pending_root_wrong = false;
        state.root_auth_password.clear();
        state.root_auth_loading = false;
        ctx.data_mut(|d| {
            d.remove::<bool>(foc_id);
        });
        return;
    }

    if submit && !state.root_auth_password.is_empty() && !state.root_auth_loading {
        state.root_auth_loading = true;
        let pw_clone = state.root_auth_password.clone();
        let tx_clone = tx.clone();
        let req_clone = req.clone();
        let show_hidden = state.dir.show_hidden;
        let remember = state.root_auth_remember_session;

        std::thread::spawn(move || {
            use std::io::Write;
            use std::process::{Command, Stdio};

            // Özel durum: Dizin erişimi için root yetkisi
            if let Some(ref atype) = req_clone.auth_type {
                if atype == "become_root" {
                    let mut test_child = match Command::new("sudo")
                        .args(["-S", "true"])
                        .stdin(Stdio::piped())
                        .stdout(Stdio::null())
                        .stderr(Stdio::piped())
                        .spawn()
                    {
                        Ok(c) => c,
                        Err(e) => {
                            tx_clone.send(BackendMsg::RootAuthDone { success: false, message: format!("Spawn failed: {}", e), reload: false }).ok();
                            return;
                        }
                    };
                    if let Some(mut stdin) = test_child.stdin.take() {
                        let _ = stdin.write_all(format!("{}\n", pw_clone).as_bytes());
                    }
                    if let Ok(out) = test_child.wait_with_output() {
                        if out.status.success() {
                            crate::backend::fs_ops::set_root_password(pw_clone.clone());
                            tx_clone.send(BackendMsg::RootAuthDone {
                                success: true,
                                message: "Root yetkileri 5 dakika süreyle aktif edildi".to_string(),
                                reload: req_clone.reload,
                            }).ok();
                        } else {
                            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                            if stderr.to_lowercase().contains("incorrect password")
                                || stderr.to_lowercase().contains("try again")
                                || stderr.to_lowercase().contains("yanlış")
                            {
                                tx_clone.send(BackendMsg::RootAuthWrongPassword).ok();
                            } else {
                                tx_clone.send(BackendMsg::RootAuthDone {
                                    success: false,
                                    message: format!("Yetkilendirme başarısız: {}", stderr.trim()),
                                    reload: false,
                                }).ok();
                            }
                        }
                    }
                    return;
                } else if let Some(target_dir) = atype.strip_prefix("dir_access:") {
                    match crate::backend::fs_ops::list_directory_with_sudo(target_dir.to_string(), show_hidden, &pw_clone) {
                        Ok(listing) => {
                            if remember {
                                crate::backend::fs_ops::set_root_password(pw_clone.clone());
                            } else {
                                crate::backend::fs_ops::set_root_subtree_password(target_dir, pw_clone.clone());
                            }
                            tx_clone.send(BackendMsg::DirectoryLoaded(listing)).ok();
                            tx_clone.send(BackendMsg::RootAuthDone {
                                success: true,
                                message: if remember {
                                    format!("Yetki sağlandı (5 dk): {}", target_dir)
                                } else {
                                    format!("Klasör ve alt klasörler açıldı (5 dk): {}", target_dir)
                                },
                                reload: false,
                            }).ok();
                            return;
                        }
                        Err(err) if err == "WRONG_PASSWORD" => {
                            tx_clone.send(BackendMsg::RootAuthWrongPassword).ok();
                            return;
                        }
                        Err(e) => {
                            tx_clone.send(BackendMsg::RootAuthDone {
                                success: false,
                                message: format!("Dizin okunamadı: {}", e),
                                reload: false,
                            }).ok();
                            return;
                        }
                    }
                } else if let Some(target_file) = atype.strip_prefix("file_open:") {
                    match crate::backend::fs_ops::make_file_readable_for_user(target_file, Some(&pw_clone)) {
                        Ok(dst_str) => {
                            if remember {
                                crate::backend::fs_ops::set_root_password(pw_clone.clone());
                            } else if let Some(parent) = std::path::Path::new(target_file).parent() {
                                crate::backend::fs_ops::set_root_subtree_password(&parent.to_string_lossy(), pw_clone.clone());
                            }
                            tx_clone.send(BackendMsg::FileMadeReadableAndOpen {
                                path: target_file.to_string(),
                                readable_path: dst_str,
                            }).ok();
                            tx_clone.send(BackendMsg::RootAuthDone {
                                success: true,
                                message: "Dosya erişimi sağlandı".to_string(),
                                reload: false,
                            }).ok();
                            return;
                        }
                        Err(err) if err == "WRONG_PASSWORD" => {
                            tx_clone.send(BackendMsg::RootAuthWrongPassword).ok();
                            return;
                        }
                        Err(e) => {
                            tx_clone.send(BackendMsg::RootAuthDone {
                                success: false,
                                message: format!("Dosya açılamadı: {}", e),
                                reload: false,
                            }).ok();
                            return;
                        }
                    }
                }
            }

            // Genel sudo komutu çalıştırma
            let is_large_rm = req_clone.cmd == "rm" && req_clone.args.len() > 500;
            let run_result = if is_large_rm {
                let flag = if req_clone.args.first().map_or(false, |a| a.starts_with('-')) {
                    Some(req_clone.args[0].clone())
                } else {
                    None
                };
                let files = if flag.is_some() { &req_clone.args[1..] } else { &req_clone.args[..] };
                let mut all_err = String::new();
                let mut success = true;

                for chunk in files.chunks(500) {
                    let mut sub_args = vec!["-S".to_string(), req_clone.cmd.clone()];
                    if let Some(ref f) = flag {
                        sub_args.push(f.clone());
                    }
                    sub_args.extend_from_slice(chunk);

                    let mut child = match Command::new("sudo")
                        .args(&sub_args)
                        .stdin(Stdio::piped())
                        .stdout(Stdio::null())
                        .stderr(Stdio::piped())
                        .spawn()
                    {
                        Ok(c) => c,
                        Err(e) => {
                            all_err = format!("Spawn failed: {}", e);
                            success = false;
                            break;
                        }
                    };
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(format!("{}\n", pw_clone).as_bytes());
                    }
                    match child.wait_with_output() {
                        Ok(out) => {
                            if !out.status.success() {
                                all_err = String::from_utf8_lossy(&out.stderr).to_string();
                                success = false;
                                break;
                            }
                        }
                        Err(e) => {
                            all_err = e.to_string();
                            success = false;
                            break;
                        }
                    }
                }
                if success { Ok(()) } else { Err(all_err) }
            } else {
                let mut child = match Command::new("sudo")
                    .args(["-S", &req_clone.cmd])
                    .args(&req_clone.args)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                {
                    Ok(c) => c,
                    Err(e) => {
                        tx_clone.send(BackendMsg::RootAuthDone { success: false, message: format!("Spawn failed: {}", e), reload: false }).ok();
                        return;
                    }
                };
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(format!("{}\n", pw_clone).as_bytes());
                }
                match child.wait_with_output() {
                    Ok(out) => {
                        if out.status.success() {
                            Ok(())
                        } else {
                            Err(String::from_utf8_lossy(&out.stderr).to_string())
                        }
                    }
                    Err(e) => Err(e.to_string()),
                }
            };

            match run_result {
                Ok(()) => {
                    if remember {
                        crate::backend::fs_ops::set_root_password(pw_clone.clone());
                    }
                    tx_clone.send(BackendMsg::RootAuthDone {
                        success: true,
                        message: format!("İşlem başarıyla tamamlandı: {}", req_clone.title),
                        reload: req_clone.reload,
                    }).ok();
                }
                Err(stderr) => {
                    if stderr.to_lowercase().contains("incorrect password")
                        || stderr.to_lowercase().contains("try again")
                        || stderr.to_lowercase().contains("yanlış")
                    {
                        tx_clone.send(BackendMsg::RootAuthWrongPassword).ok();
                    } else {
                        tx_clone.send(BackendMsg::RootAuthDone {
                            success: false,
                            message: format!("Hata: {}", stderr.trim()),
                            reload: false,
                        }).ok();
                    }
                }
            }
        });
    }
}

// ── Fullscreen Video Overlay (arch-explorer-sorcerer style) ───────────────────

fn render_fullscreen_video(
    ctx: &egui::Context,
    _t: &crate::theme::types::AexTheme,
    state: &mut crate::state::AppState,
) {
    use egui::*;
    let screen = ctx.screen_rect();

    egui::Area::new(Id::new("fullscreen_video_overlay"))
        .fixed_pos(screen.min)
        .order(Order::Tooltip)
        .show(ctx, |ui| {
            // Pure black backdrop
            ui.painter().rect_filled(screen, Rounding::ZERO, Color32::BLACK);

            // Render live video frame centered, preserving aspect ratio (contain) without extra Vec clone
            let color_img_opt = state.media_player.latest_frame.lock().ok().and_then(|lock| {
                lock.as_ref()
                    .map(|f| egui::ColorImage::from_rgba_unmultiplied([f.width, f.height], &f.data))
            });

            if let Some(color_img) = color_img_opt {
                let [fw, fh] = color_img.size;
                let tex_id = egui::Id::new("fs_video_tex_cache");
                let mut tex: Option<egui::TextureHandle> = ui.ctx().data_mut(|d| d.get_temp(tex_id));
                let tex_handle = match tex.as_mut() {
                    Some(existing) => {
                        existing.set(color_img, egui::TextureOptions::LINEAR);
                        existing.clone()
                    }
                    None => {
                        let created = ui.ctx().load_texture("fs_video_preview", color_img, egui::TextureOptions::LINEAR);
                        ui.ctx().data_mut(|d| d.insert_temp(tex_id, created.clone()));
                        created
                    }
                };

                let scale = (screen.width() / fw as f32).min(screen.height() / fh as f32);
                let dw = fw as f32 * scale;
                let dh = fh as f32 * scale;
                let video_rect = Rect::from_center_size(screen.center(), Vec2::new(dw, dh));

                ui.painter().image(
                    tex_handle.id(),
                    video_rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
            } else {
                ui.painter().text(
                    screen.center(),
                    Align2::CENTER_CENTER,
                    "🎬 Video Oynatılıyor...",
                    FontId::proportional(22.0),
                    Color32::WHITE,
                );
            }

            // Top bar with exit button
            let top_rect = Rect::from_min_size(
                screen.min + vec2(16.0, 16.0),
                vec2(screen.width() - 32.0, 40.0),
            );
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(top_rect), |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let exit_btn = egui::Button::new(
                        RichText::new("✕ Çık (Esc)")
                            .color(Color32::WHITE)
                            .size(12.0)
                            .strong()
                    )
                    .fill(Color32::from_rgba_unmultiplied(30, 30, 40, 220))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 60)))
                    .rounding(Rounding::same(6.0));

                    if ui.add(exit_btn).clicked() {
                        state.is_video_fullscreen = false;
                    }
                });
            });

            // Escape key exits fullscreen
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                state.is_video_fullscreen = false;
            }
        });
}

// ── File Conflict Dialog ──────────────────────────────────────────────────────

fn aspect_fit_rect(target: egui::Rect, img_size: [usize; 2]) -> egui::Rect {
    let [w, h] = img_size;
    if w == 0 || h == 0 {
        return target;
    }
    let aspect = w as f32 / h as f32;
    let target_aspect = target.width() / target.height().max(1.0);
    let (fit_w, fit_h) = if aspect > target_aspect {
        let fw = target.width();
        let fh = (fw / aspect).round();
        (fw, fh)
    } else {
        let fh = target.height();
        let fw = (fh * aspect).round();
        (fw, fh)
    };
    egui::Rect::from_center_size(target.center(), egui::Vec2::new(fit_w.max(1.0), fit_h.max(1.0)))
}

fn render_item_visual_badge(
    ui: &mut egui::Ui,
    t: &crate::theme::types::AexTheme,
    path_str: &str,
    is_dir: bool,
    size_px: f32,
) {
    use egui::*;
    let c = &t.colors;
    let s = &t.shape;
    let path = std::path::Path::new(path_str);
    let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    let is_media = matches!(ext.as_str(),
        "png"|"jpg"|"jpeg"|"webp"|"bmp"|"gif"|"ico"|"svg"
        |"mp4"|"mkv"|"avi"|"mov"|"webm"
    );

    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size_px), Sense::hover());
    ui.painter().rect_filled(
        rect,
        Rounding::same(s.radius_sm),
        c.bg_surface1(),
    );
    ui.painter().rect_stroke(
        rect,
        Rounding::same(s.radius_sm),
        Stroke::new(1.0_f32, c.border()),
    );

    if !is_dir && is_media && path.exists() {
        let cache_key = format!("conflict_thumb_{}", path_str);
        let thumb_id = Id::new(&cache_key);
        let paint_thumb = |h: &TextureHandle| {
            let tr = rect.shrink(3.0);
            let img_rect = aspect_fit_rect(tr, h.size());
            ui.painter().rect_filled(tr, Rounding::same(s.radius_sm), Color32::from_black_alpha(25));
            ui.painter().image(
                h.id(),
                img_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            ui.painter().rect_stroke(img_rect, Rounding::same(2.0), Stroke::new(1.0_f32, Color32::from_white_alpha(30)));
        };

        if let Some(h) = ui.ctx().data_mut(|d| d.get_temp::<TextureHandle>(thumb_id)) {
            paint_thumb(&h);
            return;
        }

        // Asynchronously load thumbnail (bounded worker pool + LRU)
        let req_id = Id::new(format!("treq_{}", cache_key));
        let loading: bool = ui.ctx().data_mut(|d| d.get_temp(req_id).unwrap_or(false));
        if !loading {
            let path_c = path_str.to_string();
            let ctx_c = ui.ctx().clone();
            let k = cache_key.clone();
            let spawned = crate::backend::thumbnails::try_spawn_worker(move || {
                if let Some(jpeg) = crate::backend::thumbnails::get_thumbnail(
                    &path_c,
                    crate::backend::thumbnails::ThumbQuality::Low,
                ) {
                    if let Some(ci) = crate::backend::thumbnails::jpeg_to_color_image(&jpeg) {
                        ctx_c.data_mut(|d| {
                            d.insert_temp(Id::new(format!("traw_{}", k)), ci);
                        });
                        ctx_c.request_repaint();
                    }
                }
            });
            if spawned {
                ui.ctx().data_mut(|d| d.insert_temp(req_id, true));
            }
        }

        let raw: Option<ColorImage> = ui.ctx().data_mut(|d| d.get_temp(Id::new(format!("traw_{}", cache_key))));
        if let Some(ci) = raw {
            let h = ui.ctx().load_texture(
                format!("c_thumb_{}", path_str),
                ci,
                TextureOptions::LINEAR,
            );
            paint_thumb(&h);
            ui.ctx().data_mut(|d| {
                d.insert_temp(thumb_id, h);
                d.remove::<ColorImage>(Id::new(format!("traw_{}", cache_key)));
                let lru_id = Id::new("conflict_thumb_lru_keys");
                let mut lru: std::collections::VecDeque<String> = d.get_temp(lru_id).unwrap_or_default();
                lru.push_back(cache_key.clone());
                while lru.len() > 32 {
                    if let Some(old_key) = lru.pop_front() {
                        d.remove::<TextureHandle>(Id::new(&old_key));
                    }
                }
                d.insert_temp(lru_id, lru);
            });
            ui.ctx().request_repaint();
            return;
        }
    }

    // Fallback: icon badge
    let dummy_entry = crate::backend::fs_ops::FileEntry {
        name: path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path_str.to_string()),
        path: path_str.to_string(),
        is_dir,
        is_symlink: false,
        size: 0,
        modified: String::new(),
        created: String::new(),
        accessed: String::new(),
        permissions: String::new(),
        mime_type: String::new(),
        extension: ext,
        hidden: false,
        is_executable: false,
    };
    let icon_str = crate::ui::file_icon(t, &dummy_entry);
    let icon_col = crate::ui::icon_color_for_entry(t, &dummy_entry);

    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon_str,
        FontId::new(size_px * 0.44, FontFamily::Monospace),
        icon_col,
    );
}

fn render_conflict_dialog(
    ctx: &egui::Context,
    t: &crate::theme::types::AexTheme,
    state: &mut AppState,
) {
    use egui::*;
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    let Some(diag) = state.conflict_dialog.as_ref() else { return; };
    let Some(item) = diag.queue.get(diag.current_idx).cloned() else { return; };

    let total = diag.queue.len();
    let current_num = diag.current_idx + 1;
    let file_name = std::path::Path::new(&item.dest_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| item.dest_path.clone());

    let screen = ctx.screen_rect();
    let pw = 580.0_f32.min((screen.width() - 24.0).max(320.0));
    let ph = 420.0_f32.min((screen.height() - 24.0).max(260.0));
    let d_rect = Rect::from_center_size(screen.center(), Vec2::new(pw, ph));

    let mut action_choice: Option<crate::state::ConflictChoice> = None;
    let mut cancel_clicked = false;
    let mut toggle_apply_all: Option<bool> = None;

    // 1. Arka Planı Karart (Backdrop) — Order::Background katmanında çizilir, buton tıklamalarını asla engellemez!
    egui::Area::new(Id::new("conflict_dialog_backdrop"))
        .fixed_pos(screen.min)
        .order(Order::Background)
        .show(ctx, |ui| {
            ui.painter().rect_filled(
                screen,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, 150),
            );
        });

    // 2. Modal Pencere — Order::Foreground katmanında, kararmanın KESİNLİKLE ÜSTÜNDEDİR!
    let modal_resp = egui::Area::new(Id::new("conflict_dialog_modal"))
        .fixed_pos(d_rect.min)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame {
                fill: c.bg_surface0(), // Belirgin, açık ve kararmadan ayrışan parlak yüzey!
                rounding: Rounding::same(s.radius_lg),
                stroke: Stroke::new(2.0_f32, c.accent()),
                inner_margin: Margin::same(sp.lg),
                shadow: epaint::Shadow {
                    offset: Vec2::new(0.0, 16.0),
                    blur: 32.0,
                    spread: 2.0,
                    color: Color32::from_black_alpha(200),
                },
                ..Default::default()
            }.show(ui, |ui| {
                ui.set_width(pw - sp.lg * 2.0);

                // Header
                ui.horizontal(|ui| {
                    let title = if item.is_dir { "📁 Klasör Zaten Mevcut" } else { "⚠️ Dosya Zaten Mevcut" };
                    ui.label(RichText::new(title).color(c.warning()).size(t.typography.size_base + 1.0).strong());

                    if total > 1 {
                        ui.label(RichText::new(format!("({}/{})", current_num, total)).color(c.text_secondary()).size(t.typography.size_xs));
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(
                            egui::Button::new(RichText::new("✕").color(c.text_secondary()).size(t.typography.size_sm).strong())
                                .fill(c.bg_surface1())
                                .rounding(Rounding::same(s.radius_sm))
                        ).clicked() {
                            cancel_clicked = true;
                        }
                    });
                });

                ui.add_space(sp.xs);
                ui.label(
                    RichText::new(format!("Hedef konumda \"{}\" adlı bir {} zaten var.", file_name, if item.is_dir { "klasör" } else { "dosya" }))
                        .color(c.text_primary())
                        .size(t.typography.size_sm)
                );

                ui.add_space(sp.md);

                // Comparison Box
                egui::Frame {
                    fill: c.bg_surface1(),
                    rounding: Rounding::same(s.radius_md),
                    stroke: Stroke::new(1.0_f32, c.border()),
                    inner_margin: Margin::same(sp.md),
                    ..Default::default()
                }.show(ui, |ui| {
                    ui.columns(2, |cols| {
                        // Source
                        cols[0].vertical(|ui| {
                            ui.label(RichText::new("Kaynak (Aktarılan):").strong().color(c.accent()).size(t.typography.size_xs));
                            ui.add_space(sp.xs);
                            ui.horizontal(|ui| {
                                render_item_visual_badge(ui, t, &item.src_path, item.is_dir, 64.0);
                                ui.vertical(|ui| {
                                    if !item.is_dir {
                                        ui.label(RichText::new(format!("Boyut: {}", crate::ui::human_size(item.src_size))).color(c.text_secondary()).size(t.typography.size_xs));
                                    } else {
                                        ui.label(RichText::new("Klasör").color(c.text_secondary()).size(t.typography.size_xs));
                                    }
                                    ui.label(RichText::new(format!("Değiştirilme:\n{}", item.src_modified)).color(c.text_secondary()).size(t.typography.size_xs));
                                });
                            });
                        });

                        // Destination
                        cols[1].vertical(|ui| {
                            ui.label(RichText::new("Hedef (Mevcut Olan):").strong().color(c.text_primary()).size(t.typography.size_xs));
                            ui.add_space(sp.xs);
                            ui.horizontal(|ui| {
                                render_item_visual_badge(ui, t, &item.dest_path, item.is_dir, 64.0);
                                ui.vertical(|ui| {
                                    if !item.is_dir {
                                        ui.label(RichText::new(format!("Boyut: {}", crate::ui::human_size(item.dest_size))).color(c.text_secondary()).size(t.typography.size_xs));
                                    } else {
                                        ui.label(RichText::new("Klasör").color(c.text_secondary()).size(t.typography.size_xs));
                                    }
                                    ui.label(RichText::new(format!("Değiştirilme:\n{}", item.dest_modified)).color(c.text_secondary()).size(t.typography.size_xs));
                                });
                            });
                        });
                    });
                });

                ui.add_space(sp.md);

                // Checkbox: Apply to all
                let mut apply_val = diag.apply_to_all;
                if ui.checkbox(&mut apply_val, RichText::new("Bundan sonraki tüm çakışmalarda bu ayarı uygula").color(c.text_primary()).size(t.typography.size_sm)).changed() {
                    toggle_apply_all = Some(apply_val);
                }

                ui.add_space(sp.lg);

                // Action buttons
                ui.horizontal(|ui| {
                    let btn_replace = egui::Button::new(
                        RichText::new("Üzerine Yaz")
                            .color(Color32::WHITE)
                            .size(t.typography.size_sm)
                            .strong()
                    )
                    .fill(c.accent())
                    .rounding(Rounding::same(s.radius_sm));

                    if ui.add(btn_replace).on_hover_text("Mevcut dosyanın/klasörün üzerine yazar").clicked() {
                        eprintln!("[ConflictDialog] Üzerine Yaz seçildi!");
                        action_choice = Some(crate::state::ConflictChoice::Replace);
                    }

                    ui.add_space(sp.xs);

                    let btn_keep_both = egui::Button::new(
                        RichText::new("Her İkisini Koru")
                            .color(c.text_primary())
                            .size(t.typography.size_sm)
                            .strong()
                    )
                    .fill(c.bg_surface1())
                    .stroke(Stroke::new(1.0, c.border()))
                    .rounding(Rounding::same(s.radius_sm));

                    if ui.add(btn_keep_both).on_hover_text("Yeni dosyayı (1), (2) şeklinde kopyalar").clicked() {
                        eprintln!("[ConflictDialog] Her İkisini Koru seçildi!");
                        action_choice = Some(crate::state::ConflictChoice::KeepBoth);
                    }

                    ui.add_space(sp.xs);

                    let btn_skip = egui::Button::new(
                        RichText::new("Atla")
                            .color(c.text_secondary())
                            .size(t.typography.size_sm)
                    )
                    .fill(c.bg_surface1())
                    .rounding(Rounding::same(s.radius_sm));

                    if ui.add(btn_skip).on_hover_text("Bu öğeyi aktarmadan bir sonrakine geçer").clicked() {
                        eprintln!("[ConflictDialog] Atla seçildi!");
                        action_choice = Some(crate::state::ConflictChoice::Skip);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let btn_cancel = egui::Button::new(
                            RichText::new("İptal")
                                .color(c.danger())
                                .size(t.typography.size_sm)
                        )
                        .fill(c.bg_surface1())
                        .rounding(Rounding::same(s.radius_sm));

                        if ui.add(btn_cancel).clicked() {
                            eprintln!("[ConflictDialog] İptal seçildi!");
                            cancel_clicked = true;
                        }
                    });
                });
            });
        });

    if let Some(val) = toggle_apply_all {
        if let Some(d) = state.conflict_dialog.as_mut() {
            d.apply_to_all = val;
        }
    }

    // Gerçek çizilen modal dikdörtgeni dışına tıklanırsa iptal et (asla butonları erken kesmez!)
    let actual_modal_rect = modal_resp.response.rect;
    if action_choice.is_none() && !cancel_clicked && ctx.input(|i| i.pointer.any_click()) {
        if let Some(click_pos) = ctx.input(|i| i.pointer.interact_pos()) {
            if !actual_modal_rect.contains(click_pos) && click_pos.y > 36.0 {
                cancel_clicked = true;
            }
        }
    }

    if let Some(choice) = action_choice {
        state.resolve_current_conflict(choice);
    } else if cancel_clicked || ctx.input(|i| i.key_pressed(Key::Escape)) {
        eprintln!("[ConflictDialog] Diyalog kapatıldı / iptal edildi.");
        state.cancel_conflict_dialog();
    }
}

// ── Delete Error Dialog ───────────────────────────────────────────────────────

fn render_delete_error_dialog(
    ctx: &egui::Context,
    t: &crate::theme::types::AexTheme,
    state: &mut AppState,
) {
    use egui::*;
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    let Some(err_diag) = state.delete_error_dialog.as_ref().cloned() else { return; };

    let screen = ctx.screen_rect();
    let pw = 480.0_f32;
    let ph = 260.0_f32;
    let d_rect = Rect::from_center_size(screen.center(), Vec2::new(pw, ph));

    // Backdrop
    egui::Area::new(Id::new("delete_error_backdrop"))
        .fixed_pos(screen.min)
        .order(Order::Background)
        .show(ctx, |ui| {
            ui.painter().rect_filled(screen, Rounding::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, 140));
        });

    let mut action_retry_root = false;
    let mut action_skip = false;
    let mut action_cancel = false;

    egui::Area::new(Id::new("delete_error_modal"))
        .fixed_pos(d_rect.min)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame {
                fill: c.bg_mantle(),
                rounding: Rounding::same(s.radius_lg),
                stroke: Stroke::new(1.0_f32, c.danger()),
                inner_margin: Margin::same(sp.lg),
                shadow: epaint::Shadow {
                    offset: Vec2::new(0.0, 10.0),
                    blur: 28.0,
                    spread: 0.0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                },
                ..Default::default()
            }.show(ui, |ui| {
                ui.set_width(pw - sp.lg * 2.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("🚫 Silme Hatası").color(c.danger()).size(t.typography.size_base).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            action_cancel = true;
                        }
                    });
                });

                ui.add_space(sp.xs);
                ui.label(
                    RichText::new(format!("\"{}\" silinirken bir hata oluştu:", err_diag.failed_path))
                        .color(c.text_primary())
                        .size(t.typography.size_sm)
                );

                ui.add_space(sp.xs);
                egui::Frame {
                    fill: c.bg_surface0(),
                    rounding: Rounding::same(s.radius_sm),
                    inner_margin: Margin::same(sp.xs),
                    ..Default::default()
                }.show(ui, |ui| {
                    ui.label(RichText::new(&err_diag.error_msg).color(c.danger()).size(t.typography.size_xs));
                });

                ui.add_space(sp.lg);

                ui.horizontal(|ui| {
                    if ui.add(
                        egui::Button::new(RichText::new("🔐 Root Yetkisiyle Dene").color(Color32::WHITE).size(t.typography.size_sm).strong())
                            .fill(c.accent())
                            .rounding(Rounding::same(s.radius_sm))
                    ).clicked() {
                        action_retry_root = true;
                    }

                    ui.add_space(sp.xs);

                    if !err_diag.remaining_paths.is_empty() {
                        if ui.add(
                            egui::Button::new(RichText::new("Bu Dosyayı Atla").color(c.text_secondary()).size(t.typography.size_sm))
                                .fill(c.bg_surface0())
                                .rounding(Rounding::same(s.radius_sm))
                        ).clicked() {
                            action_skip = true;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(
                            egui::Button::new(RichText::new("İptal").color(c.text_secondary()).size(t.typography.size_sm))
                                .fill(c.bg_surface0())
                                .rounding(Rounding::same(s.radius_sm))
                        ).clicked() {
                            action_cancel = true;
                        }
                    });
                });
            });
        });

    if action_retry_root {
        let mut paths_to_elevate = vec![err_diag.failed_path.clone()];
        paths_to_elevate.extend(err_diag.remaining_paths.clone());
        state.delete_error_dialog = None;

        let mut args = vec!["-rf".to_string()];
        args.extend(paths_to_elevate);
        let title = if err_diag.permanent { "Kalıcı Olarak Sil (Root)" } else { "Dosyaları Sil (Root)" };

        // 3 Kademeli Yetkilendirme (Polkit -> bash pkexec -> Dahili diyalog)
        let str_args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        if crate::backend::fs_ops::run_elevated_3tier("rm", &str_args).is_ok() {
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
        state.root_auth_password.clear();
    } else if action_skip {
        let remaining = err_diag.remaining_paths.clone();
        let perm = err_diag.permanent;
        state.delete_error_dialog = None;
        crate::ui::context_menu::try_delete_or_elevate(state, remaining, perm);
    } else if action_cancel || ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.delete_error_dialog = None;
        state.notify.info("Silme işlemi durduruldu".into());
    }
}

fn render_disk_rename_dialog(
    ctx: &egui::Context,
    t: &crate::theme::types::AexTheme,
    state: &mut AppState,
    tx: &Sender<BackendMsg>,
) {
    use egui::*;
    let Some(mut dlg) = state.disk_rename_dialog.clone() else { return; };
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    let mut close_now = false;
    let mut submit_now = false;
    let mut request_unmount = false;

    egui::Window::new("Disk Adını Değiştir")
        .id(Id::new("disk_rename_modal_win"))
        .order(Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(380.0)
        .frame(egui::Frame {
            fill: c.bg_mantle(),
            rounding: Rounding::same(s.radius_lg),
            stroke: Stroke::new(1.0_f32, c.border()),
            inner_margin: Margin::same(sp.lg),
            ..Default::default()
        })
        .show(ctx, |ui| {
            ui.label(RichText::new(&dlg.current_name).color(c.text_primary()).size(t.typography.size_lg).strong());
            ui.label(
                RichText::new(format!("{} · {}", dlg.device, dlg.fs_type))
                    .color(c.text_hint())
                    .font(FontId::new(t.typography.size_xs, FontFamily::Monospace)),
            );
            ui.add_space(sp.sm);

            if dlg.is_mounted && dlg.fs_type.to_lowercase().contains("ntfs") {
                ui.colored_label(c.warning(), "NTFS disk etiketini değiştirmek için disk çıkarılmış (Unmounted) olmalıdır.");
                ui.add_space(sp.xs);
                if ui.button("⏏ Şimdi Çıkar (Unmount)").clicked() {
                    request_unmount = true;
                }
                ui.add_space(sp.xs);
            }

            ui.label(RichText::new("Yeni Disk Etiketi:").color(c.text_secondary()).size(t.typography.size_sm));
            let resp = ui.add(
                egui::TextEdit::singleline(&mut dlg.input_label)
                    .hint_text("Örn: Depolama Birimi")
                    .desired_width(f32::INFINITY),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                submit_now = true;
            }

            if dlg.needs_password {
                ui.add_space(sp.sm);
                ui.label(RichText::new("Yönetici (sudo) Şifresi:").color(c.text_secondary()).size(t.typography.size_sm));
                let pw_resp = ui.add(
                    egui::TextEdit::singleline(&mut dlg.password_buf)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                if pw_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit_now = true;
                }
            }

            if let Some(ref err) = dlg.error {
                ui.add_space(sp.xs);
                ui.colored_label(c.danger(), err);
            }

            ui.add_space(sp.md);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled(
                        !dlg.busy,
                        egui::Button::new(RichText::new(if dlg.busy { "Değiştiriliyor..." } else { "Kaydet" }).color(Color32::WHITE))
                            .fill(c.accent())
                            .rounding(Rounding::same(s.radius_sm)),
                    ).clicked() {
                        submit_now = true;
                    }
                    if ui.add(
                        egui::Button::new(RichText::new("İptal").color(c.text_secondary()))
                            .fill(c.bg_surface0())
                            .rounding(Rounding::same(s.radius_sm)),
                    ).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        close_now = true;
                    }
                });
            });
        });

    if close_now {
        state.disk_rename_dialog = None;
        return;
    }
    if request_unmount {
        dlg.is_mounted = false;
        dlg.error = None;
        crate::ui::sidebar::spawn_unmount_device(dlg.device.clone(), tx);
    }
    if submit_now && !dlg.busy {
        dlg.busy = true;
        dlg.error = None;
        let dev = dlg.device.clone();
        let fs = dlg.fs_type.clone();
        let lbl = dlg.input_label.clone();
        let pw = if !dlg.password_buf.is_empty() {
            Some(dlg.password_buf.clone())
        } else {
            crate::backend::fs_ops::get_root_password()
        };
        let tx2 = tx.clone();
        std::thread::spawn(move || {
            let r = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(crate::backend::mounts::rename_device_label(dev.clone(), fs, lbl, pw));
            match r {
                Ok(msg) => {
                    tx2.send(BackendMsg::DiskRenameDone { success: true, message: msg, device: dev }).ok();
                }
                Err(err) if err.starts_with("NEEDS_PASSWORD:") => {
                    tx2.send(BackendMsg::DiskRenameNeedsPassword {
                        device: dev,
                        error: err.trim_start_matches("NEEDS_PASSWORD:").to_string(),
                    }).ok();
                }
                Err(err) => {
                    tx2.send(BackendMsg::DiskRenameDone { success: false, message: err, device: dev }).ok();
                }
            }
        });
    }
    state.disk_rename_dialog = Some(dlg);
}

fn render_disk_properties_dialog(
    ctx: &egui::Context,
    t: &crate::theme::types::AexTheme,
    state: &mut AppState,
) {
    use egui::*;
    let Some(dev) = state.disk_properties_dialog.clone() else { return; };
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;
    let mut close_now = false;

    let drive_info = state.sidebar.drives.iter().find(|d| {
        d.device == dev.device || dev.mount_point.as_deref() == Some(d.mount_point.as_str())
    });

    egui::Window::new("Disk Özellikleri")
        .id(Id::new("disk_props_modal_win"))
        .order(Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(400.0)
        .frame(egui::Frame {
            fill: c.bg_mantle(),
            rounding: Rounding::same(s.radius_lg),
            stroke: Stroke::new(1.0_f32, c.border()),
            inner_margin: Margin::same(sp.lg),
            ..Default::default()
        })
        .show(ctx, |ui| {
            ui.label(RichText::new(dev.friendly_name()).color(c.text_primary()).size(t.typography.size_lg).strong());
            ui.add_space(sp.xs);
            ui.separator();
            ui.add_space(sp.xs);

            let rows = [
                ("Aygıt Yolu", dev.device.clone()),
                ("Dosya Sistemi", if dev.fs_type.is_empty() { "—".into() } else { dev.fs_type.clone() }),
                ("Ham Etiket", if dev.label.is_empty() { "(yok)".into() } else { dev.label.clone() }),
                ("GPT PartLabel", if dev.part_label.is_empty() { "—".into() } else { dev.part_label.clone() }),
                ("UUID", if dev.uuid.is_empty() { "—".into() } else { dev.uuid.clone() }),
                ("Model", if dev.model.is_empty() { "—".into() } else { dev.short_model() }),
                ("Kapasite", dev.pretty_size()),
                ("Bağlantı Noktası", dev.mount_point.clone().unwrap_or_else(|| "Bağlı değil (Unmounted)".into())),
                ("Tür", if dev.is_removable { "Çıkarılabilir / USB".into() } else if dev.is_system { "Sistem Bölümü".into() } else { "Dahili Disk Bölümü".into() }),
            ];

            egui::Grid::new("disk_props_grid").num_columns(2).spacing([14.0, 5.0]).show(ui, |ui| {
                for (k, v) in rows {
                    ui.label(RichText::new(k).color(c.text_hint()).size(t.typography.size_sm));
                    ui.label(RichText::new(v).color(c.text_secondary()).size(t.typography.size_sm).monospace());
                    ui.end_row();
                }
            });

            if let Some(d) = drive_info {
                ui.add_space(sp.sm);
                let frac = if d.total > 0 { (d.used as f32 / d.total as f32).clamp(0.0, 1.0) } else { 0.0 };
                let bar = ui.add(egui::ProgressBar::new(frac).text(format!(
                    "{} kullanılıyor · {} boş / {}",
                    crate::ui::human_size(d.used),
                    crate::ui::human_size(d.available),
                    crate::ui::human_size(d.total),
                )));
                let _ = bar;
            }

            ui.add_space(sp.md);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(
                    egui::Button::new(RichText::new("Kapat").color(Color32::WHITE))
                        .fill(c.accent())
                        .rounding(Rounding::same(s.radius_sm)),
                ).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    close_now = true;
                }
            });
        });

    if close_now {
        state.disk_properties_dialog = None;
    }
}

fn render_sys_deps_modal(
    ctx: &egui::Context,
    t: &crate::theme::types::AexTheme,
    state: &mut AppState,
) {
    use egui::*;
    use crate::backend::sys_deps::DepTier;
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    if state.sys_deps_report.is_none() {
        state.sys_deps_report = Some(crate::backend::sys_deps::check_system_dependencies(true));
    }
    let Some(report) = state.sys_deps_report.clone() else { return; };

    let mut close_now = false;
    let mut recheck_now = false;

    egui::Window::new("Haftalık Sistem Paket Kontrolü (Arch / Debian)")
        .id(Id::new("sys_deps_modal_win"))
        .order(Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(560.0)
        .frame(egui::Frame {
            fill: c.bg_mantle(),
            rounding: Rounding::same(s.radius_lg),
            stroke: Stroke::new(1.0_f32, c.border()),
            inner_margin: Margin::same(sp.lg),
            ..Default::default()
        })
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&report.distro_pretty).color(c.text_primary()).size(t.typography.size_lg).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(report.distro.display_name()).color(c.accent()).size(t.typography.size_xs));
                });
            });
            ui.add_space(sp.xs);
            ui.separator();
            ui.add_space(sp.xs);

            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                egui::Grid::new("sys_deps_table").num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
                    for item in &report.items {
                        let (st_txt, st_col) = if item.installed {
                            ("✓ Kurulu", c.success())
                        } else if item.tier == DepTier::Required {
                            ("✗ Eksik (Zorunlu)", c.danger())
                        } else if item.tier == DepTier::Recommended {
                            ("! Eksik (Önerilen)", c.warning())
                        } else {
                            ("○ Opsiyonel", c.text_hint())
                        };
                        ui.label(RichText::new(st_txt).color(st_col).size(t.typography.size_xs).strong());
                        ui.label(RichText::new(&item.package_name).color(c.text_primary()).size(t.typography.size_xs).monospace());
                        ui.label(RichText::new(item.binaries.join(" / ")).color(c.text_hint()).size(t.typography.size_xs).monospace());
                        ui.label(RichText::new(&item.purpose).color(c.text_secondary()).size(t.typography.size_xs));
                        ui.end_row();
                    }
                });
            });

            if let Some(ref cmd) = report.install_command {
                ui.add_space(sp.sm);
                ui.label(RichText::new("Eksik paketleri kurmak için terminal komutu:").color(c.text_hint()).size(t.typography.size_xs));
                ui.horizontal(|ui| {
                    let mut cmd_show = cmd.clone();
                    ui.add(egui::TextEdit::singleline(&mut cmd_show).desired_width(420.0));
                    if ui.button("Kopyala").clicked() {
                        ui.ctx().copy_text(cmd.clone());
                        state.notify.success("Kurulum komutu panoya kopyalandı".into());
                    }
                });
            } else {
                ui.add_space(sp.sm);
                ui.colored_label(c.success(), "Tüm zorunlu ve önerilen sistem paketleri kurulu görünüyor!");
            }

            ui.add_space(sp.md);
            ui.horizontal(|ui| {
                if ui.add(
                    egui::Button::new(RichText::new("Şimdi Tekrar Kontrol Et").color(c.text_secondary()))
                        .fill(c.bg_surface0())
                        .rounding(Rounding::same(s.radius_sm)),
                ).clicked() {
                    recheck_now = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(
                        egui::Button::new(RichText::new("Kapat").color(Color32::WHITE))
                            .fill(c.accent())
                            .rounding(Rounding::same(s.radius_sm)),
                    ).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        close_now = true;
                    }
                });
            });
        });

    if recheck_now {
        state.sys_deps_report = Some(crate::backend::sys_deps::check_system_dependencies(true));
    }
    if close_now {
        state.show_sys_deps_modal = false;
    }
}
