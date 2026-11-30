// src/backend/workspace_activity.rs
// Pencerenin aktif çalışma alanında (workspace) olup olmadığını UI thread'i bloklamadan izler.
// Hyprland IPC soketini ve X11 fallback'ini arka planda dinler; "Bakılmıyorken Durdur"
// ayarı kapalıyken imleç pencereden çıksa dahi aynı çalışma alanında akıcılığı korur.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

static ON_ACTIVE_WORKSPACE: AtomicBool = AtomicBool::new(true);
#[allow(dead_code)]
static POLLER_STARTED: OnceLock<()> = OnceLock::new();
static REPAINT_CTX: OnceLock<Mutex<Option<egui::Context>>> = OnceLock::new();

fn repaint_slot() -> &'static Mutex<Option<egui::Context>> {
    REPAINT_CTX.get_or_init(|| Mutex::new(None))
}

/// Arka plan çalışma alanı izleyici uyandırması için ana `egui::Context`'i kaydeder.
pub fn register_repaint_ctx(ctx: &egui::Context) {
    if let Ok(mut guard) = repaint_slot().lock() {
        if guard.is_none() {
            *guard = Some(ctx.clone());
        }
    }
    ensure_poller_started();
}

/// Hyprland IPC üzerinden verilen `monitors` ve `clients` JSON çıktılarına göre
/// belirli PID'ye ait pencerelerden herhangi birinin aktif bir workspace'te
/// (çoklu monitör dahil) olup olmadığını çözümler. Belirlenemezse `None` döner.
pub fn parse_hypr_workspace_active(
    monitors_json: &str,
    clients_json: &str,
    pid: u32,
) -> Option<bool> {
    let monitors: serde_json::Value = serde_json::from_str(monitors_json).ok()?;
    let clients: serde_json::Value = serde_json::from_str(clients_json).ok()?;

    let mut active_ws_ids: HashSet<i64> = HashSet::new();
    for m in monitors.as_array()? {
        if let Some(ws_id) = m.get("activeWorkspace").and_then(|w| w.get("id")).and_then(|v| v.as_i64()) {
            active_ws_ids.insert(ws_id);
        }
        if let Some(sp_id) = m.get("specialWorkspace").and_then(|w| w.get("id")).and_then(|v| v.as_i64()) {
            if sp_id != 0 {
                active_ws_ids.insert(sp_id);
            }
        }
    }
    if active_ws_ids.is_empty() {
        return None;
    }

    let target_pid = pid as i64;
    let mut found_pid_client = false;
    for c in clients.as_array()? {
        let c_pid = c.get("pid").and_then(|v| v.as_i64()).unwrap_or(-1);
        if c_pid != target_pid {
            continue;
        }
        let mapped = c.get("mapped").and_then(|v| v.as_bool()).unwrap_or(true);
        let hidden = c.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false);
        if !mapped {
            continue;
        }
        found_pid_client = true;
        if hidden {
            continue;
        }
        if let Some(ws_id) = c.get("workspace").and_then(|w| w.get("id")).and_then(|v| v.as_i64()) {
            if active_ws_ids.contains(&ws_id) {
                return Some(true);
            }
        }
    }

    if found_pid_client {
        Some(false)
    } else {
        None
    }
}

/// X11 `_NET_CURRENT_DESKTOP` ve pencere `_NET_WM_DESKTOP` değerlerini ayrıştırır.
#[allow(dead_code)]
pub fn parse_x11_desktop_number(raw: &str) -> Option<i64> {
    let (_, rhs) = raw.split_once('=')?;
    rhs.trim().parse::<i64>().ok()
}

#[allow(dead_code)]
fn hypr_socket_path() -> Option<std::path::PathBuf> {
    let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    if sig.trim().is_empty() {
        return None;
    }
    if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
        let p = std::path::PathBuf::from(xdg).join("hypr").join(&sig).join(".socket.sock");
        if p.exists() {
            return Some(p);
        }
    }
    let fallback = std::path::PathBuf::from("/tmp/hypr").join(&sig).join(".socket.sock");
    if fallback.exists() {
        Some(fallback)
    } else {
        None
    }
}

#[allow(dead_code)]
fn hypr_ipc_query(sock_path: &std::path::Path, cmd: &str) -> Option<String> {
    let mut stream = UnixStream::connect(sock_path).ok()?;
    stream.set_read_timeout(Some(Duration::from_millis(80))).ok();
    stream.set_write_timeout(Some(Duration::from_millis(80))).ok();
    stream.write_all(cmd.as_bytes()).ok()?;
    let mut out = String::new();
    stream.read_to_string(&mut out).ok()?;
    if out.is_empty() { None } else { Some(out) }
}

#[allow(dead_code)]
fn query_x11_active_desktop(pid: u32) -> Option<bool> {
    if std::env::var_os("DISPLAY").is_none() {
        return None;
    }
    let root_out = std::process::Command::new("xprop")
        .args(["-root", "_NET_CURRENT_DESKTOP"])
        .output()
        .ok()?;
    let cur_desk = parse_x11_desktop_number(&String::from_utf8_lossy(&root_out.stdout))?;

    let list_out = std::process::Command::new("xprop")
        .args(["-root", "_NET_CLIENT_LIST"])
        .output()
        .ok()?;
    let list_str = String::from_utf8_lossy(&list_out.stdout);
    let ids_part = list_str.split_once('#').map(|(_, r)| r).unwrap_or("");
    let pid_str = pid.to_string();
    let mut saw_own_win = false;

    for raw_id in ids_part.split(',').map(str::trim).filter(|s| s.starts_with("0x")) {
        let props = std::process::Command::new("xprop")
            .args(["-id", raw_id, "_NET_WM_PID", "_NET_WM_DESKTOP"])
            .output()
            .ok();
        let Some(p_out) = props else { continue };
        let txt = String::from_utf8_lossy(&p_out.stdout);
        let mut is_ours = false;
        let mut win_desk: Option<i64> = None;
        for line in txt.lines() {
            if line.starts_with("_NET_WM_PID") {
                if let Some((_, val)) = line.split_once('=') {
                    if val.trim() == pid_str {
                        is_ours = true;
                    }
                }
            } else if line.starts_with("_NET_WM_DESKTOP") {
                win_desk = parse_x11_desktop_number(line);
            }
        }
        if is_ours {
            saw_own_win = true;
            if let Some(d) = win_desk {
                // -1 (0xFFFFFFFF signed) veya eşleşen masaüstü aktif sayılır
                if d == cur_desk || d < 0 {
                    return Some(true);
                }
            }
        }
    }

    if saw_own_win { Some(false) } else { None }
}

#[allow(dead_code)]
fn poll_active_workspace_once() -> bool {
    let pid = std::process::id();
    if let Some(sock) = hypr_socket_path() {
        if let (Some(monitors), Some(clients)) = (
            hypr_ipc_query(&sock, "j/monitors"),
            hypr_ipc_query(&sock, "j/clients"),
        ) {
            if let Some(active) = parse_hypr_workspace_active(&monitors, &clients, pid) {
                return active;
            }
        }
    } else if let Some(active) = query_x11_active_desktop(pid) {
        return active;
    }
    true
}

fn ensure_poller_started() {
    #[cfg(test)]
    {
        return;
    }
    #[cfg(not(test))]
    POLLER_STARTED.get_or_init(|| {
        std::thread::Builder::new()
            .name("workspace-activity-poller".to_string())
            .spawn(|| {
                loop {
                    let active = poll_active_workspace_once();
                    let prev = ON_ACTIVE_WORKSPACE.swap(active, Ordering::Relaxed);
                    // Başka çalışma alanından aktif çalışma alanına dönüldüğünde UI'ı hemen uyandır
                    if !prev && active {
                        if let Ok(guard) = repaint_slot().lock() {
                            if let Some(ref ctx) = *guard {
                                ctx.request_repaint();
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(350));
                }
            })
            .ok();
    });
}

/// Uygulamanın şu anda görüntülenen aktif çalışma alanlarından birinde olup olmadığını döner.
pub fn is_on_active_workspace() -> bool {
    ensure_poller_started();
    ON_ACTIVE_WORKSPACE.load(Ordering::Relaxed)
}

/// Kullanıcının "Bakılmıyorken Durdur" ayarına ve pencere/çalışma alanı durumuna göre
/// animasyonların ve hızlı yenilemenin çalışıp çalışmayacağını belirler.
pub fn compute_effective_activity(
    egui_focused: Option<bool>,
    egui_minimized: Option<bool>,
    pause_when_unfocused: bool,
) -> bool {
    if egui_minimized == Some(true) {
        return false;
    }
    if pause_when_unfocused {
        egui_focused != Some(false)
    } else if egui_focused != Some(false) {
        true
    } else {
        is_on_active_workspace()
    }
}

/// Herhangi bir `egui::Context` içinden (izgara GIF, önizleme GIF, tema arka planı vb.)
/// animasyonların duraklatılıp duraklatılmayacağını tek yerden okur.
pub fn ctx_is_effectively_active(ctx: &egui::Context) -> bool {
    let cached: Option<bool> = ctx.data_mut(|d| d.get_temp(egui::Id::new("win_effectively_active")));
    if let Some(v) = cached {
        return v;
    }
    ctx.input(|i| i.viewport().focused != Some(false) && i.viewport().minimized != Some(true))
}
