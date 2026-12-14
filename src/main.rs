// src/main.rs
// Arch Explorer v2 — egui native, webkit'siz, AEX theming

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod theme;
mod state;
mod ui;
mod backend;
pub mod portal;
pub mod font_loader;

#[cfg(test)]
mod test_alani_tests;

fn get_ipc_socket_path() -> std::path::PathBuf {
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| dirs::runtime_dir().unwrap_or_else(|| std::path::PathBuf::from("/tmp")));
    runtime_dir.join("arch-explorer-ipc.sock")
}

fn try_forward_to_existing_instance(target_path: &str, new_window: bool) -> bool {
    use std::io::Write;
    use std::os::unix::net::UnixStream;

    let sock_path = get_ipc_socket_path();
    if !sock_path.exists() {
        return false;
    }

    if let Ok(mut stream) = UnixStream::connect(&sock_path) {
        let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(350)));
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(450)));
        let prefix = if new_window { "WINDOW" } else { "TAB" };
        if writeln!(stream, "{} {}", prefix, target_path).is_ok() {
            let mut ack = [0u8; 16];
            if let Ok(n) = std::io::Read::read(&mut stream, &mut ack) {
                let resp = String::from_utf8_lossy(&ack[..n]);
                if resp.trim() == "STALLED" {
                    log::warn!("Mevcut Arch Explorer yanıt vermiyor (STALLED) — bağımsız pencere açılıyor");
                    return false;
                }
            }
            log::info!("Mevcut Arch Explorer sürecine yol iletildi (new_window={}): {}", new_window, target_path);
            return true;
        }
    } else {
        // Stale socket file
        let _ = std::fs::remove_file(&sock_path);
    }
    false
}

fn main() -> eframe::Result<()> {
    // ── Tek İkili (Single Binary) Dahili Drag & Drop İşçisi ─────────
    // Ayrı bir 'arch-explorer-drag' ikilisine gerek kalmadan, kendi kendini bu bayrakla çalıştırır.
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "--internal-dnd-worker" {
        let file_args: Vec<String> = args.iter().skip(2).cloned().collect();
        crate::ui::file_grid::run_internal_dnd_worker(&file_args);
        return Ok(());
    }

    // ── Tek İkili (Single Binary) Dahili Root Listeleme İşçisi ───────
    // pkexec/sudo ile çağrıldığında python3 yerine doğrudan kendini çalıştırır.
    if args.len() > 1 && args[1] == "--internal-elevated-list" {
        let target_dir = args.get(2).cloned().unwrap_or_else(|| "/".into());
        let show_hidden = args.get(3).map(|s| s == "1" || s == "true").unwrap_or(false);
        crate::backend::fs_ops::run_internal_elevated_list(&target_dir, show_hidden);
        return Ok(());
    }

    // ── Portal Hazır Kontrolü (--check-portal) ───────────────────────
    if args.iter().any(|a| a == "--check-portal") {
        println!("arch-explorer-portal-ready v{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    // ── XDG Desktop Portal Dosya Seçici D-Bus Servisi (--xdg-portal) ──
    if args.iter().any(|a| a == "--xdg-portal") {
        env_logger::Builder::from_default_env()
            .filter_level(log::LevelFilter::Info)
            .init();
        if let Err(e) = crate::portal::run_xdg_portal_daemon() {
            log::error!("Portal daemon error: {}", e);
            std::process::exit(1);
        }
        return Ok(());
    }

    // ── Ayrı Pencere Theme Studio (--theme-studio) ──────────────────
    if args.iter().any(|a| a == "--theme-studio") {
        env_logger::Builder::from_default_env()
            .filter_level(log::LevelFilter::Info)
            .filter_module("wgpu_core", log::LevelFilter::Warn)
            .filter_module("wgpu_hal", log::LevelFilter::Error)
            .filter_module("egui_wgpu", log::LevelFilter::Error)
            .filter_module("naga", log::LevelFilter::Warn)
            .init();
        let open_chooser = args.iter().any(|a| a == "--chooser-theme");
        let studio_opts = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("Arch Explorer — Theme Studio")
                .with_inner_size([1340.0, 840.0])
                .with_min_inner_size([880.0, 580.0])
                .with_transparent(false)
                .with_decorations(true)
                .with_app_id("arch-explorer-studio"),
            renderer: eframe::Renderer::Wgpu,
            wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
                present_mode: if std::env::var("ARCH_EXPLORER_VSYNC").as_deref() == Ok("1") {
                    eframe::wgpu::PresentMode::AutoVsync
                } else {
                    eframe::wgpu::PresentMode::AutoNoVsync
                },
                desired_maximum_frame_latency: Some(1),
                ..Default::default()
            },
            persist_window: true,
            ..Default::default()
        };
        return eframe::run_native(
            "Arch Explorer — Theme Studio",
            studio_opts,
            Box::new(move |cc| {
                let mut studio = ui::theme_studio_window::ThemeStudioApp::new(cc);
                if open_chooser {
                    studio.set_target_mode(ui::theme_studio_window::StudioTarget::Chooser, &cc.egui_ctx);
                }
                Ok(Box::new(studio))
            }),
        );
    }

    // ── Native Wayland / Patched Winit DnD Desteği ───────────────────
    // winit 0.30'a smithay-client-toolkit (SCTK) wl_data_device entegrasyonu yamalandı.
    // Artık XWayland zorlamasına gerek kalmadan hem yerel Wayland compositöründe (Hyprland vb.)
    // hem de X11 altında DroppedFile kusursuz çalışır!


    env_logger::Builder::from_default_env()
        .filter_level(log::LevelFilter::Info)
        .filter_module("wgpu_core", log::LevelFilter::Warn)
        .filter_module("wgpu_hal", log::LevelFilter::Error)   // Mesa 26.2 Wayland present mode 1000361000 uyarısını sustur
        .filter_module("egui_wgpu", log::LevelFilter::Error)  // Hyprland boştayken düşen kare uyarılarını sustur
        .filter_module("naga", log::LevelFilter::Warn)
        .init();

    let chooser_spec = crate::portal::parse_file_chooser_cli(&args);

    // Her pencere kendi bağımsız Wayland sürecinde açılır:
    // Böylece bir workspace'teki Arch Explorer kapatıldığında diğer workspace'teki pencere
    // kesinlikle kapanan pencerenin konumuna/workspace'ine ışınlanmaz.
    // Mevcut pencerede yeni sekme açmak için '--new-tab' bayrağı IPC ile yönlendirilir.
    let force_new_tab = args.iter().any(|a| a == "--new-tab");
    let standalone = chooser_spec.is_some()
        || !force_new_tab
        || args.iter().any(|a| a == "--standalone" || a == "--new-instance");
    let has_explicit_path = args.iter().skip(1).any(|a| !a.starts_with("--"));
    let target_path = args.iter().skip(1).find(|a| !a.starts_with("--")).cloned().map(|raw| {
        crate::portal::file_uri_to_local_path(&raw).unwrap_or(raw)
    }).unwrap_or_else(|| {
        std::env::current_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| "/".into())
    });

    let forward_target = if has_explicit_path { target_path.as_str() } else { "__NO_PATH__" };
    if !standalone && force_new_tab && try_forward_to_existing_instance(forward_target, false) {
        return Ok(());
    }

    let (win_title, win_size, win_app_id, persist_win) = if chooser_spec.is_some() {
        let pref = crate::state::load_perf_settings();
        let (iw, ih) = pref.chooser_initial_os_size();
        crate::portal::spawn_hyprland_float_watcher_with_size(iw.round() as i32, ih.round() as i32);
        (
            "Arch Explorer — Dosya Seçici".to_string(),
            [iw, ih],
            "arch-explorer-chooser",
            false,
        )
    } else {
        (
            "Arch Explorer".to_string(),
            [1200.0_f32, 750.0_f32],
            "arch-explorer",
            true,
        )
    };

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(&win_title)
            .with_inner_size(win_size)
            .with_min_inner_size([600.0, 400.0])
            .with_transparent(true)          // Hyprland blur için şeffaflık
            .with_decorations(false)         // custom titlebar
            .with_drag_and_drop(true)        // OS seviyesinde dosya sürükle-bırak (DroppedFile/XDND) desteğini aç
            .with_app_id(win_app_id),        // Hyprland windowrulev2 için

        renderer: eframe::Renderer::Wgpu,

        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            // AutoNoVsync (Mailbox / Immediate fallback) prevents Wayland/Hyprland unmapped-workspace swapchain stalls
            present_mode: if std::env::var("ARCH_EXPLORER_VSYNC").as_deref() == Ok("1") {
                eframe::wgpu::PresentMode::AutoVsync
            } else {
                eframe::wgpu::PresentMode::AutoNoVsync
            },
            desired_maximum_frame_latency: Some(1),
            ..Default::default()
        },

        // Persistent egui state (panel boyutları, scroll pozisyonları vs)
        persist_window: persist_win,

        ..Default::default()
    };

    let init_path = if let Some(ref spec) = chooser_spec {
        Some(spec.current_folder.clone())
    } else if has_explicit_path {
        Some(target_path)
    } else {
        None
    };

    eframe::run_native(
        &win_title,
        native_options,
        Box::new(move |cc| Ok(Box::new(app::ArchExplorer::new_with_chooser(cc, init_path, chooser_spec)))),
    )
}

// ─────────────────────────────────────────────────────────────────────────────
