#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
TARGET_USER="${SUDO_USER:-$USER}"
TARGET_HOME="$(getent passwd "$TARGET_USER" | cut -d: -f6 2>/dev/null || echo "$HOME")"
USER_BIN="$TARGET_HOME/.local/bin/arch-explorer"
FRESH_BIN=""

for cand in "/home/cikti/arch-explorer" "$REPO_DIR/target/release/arch-explorer" "/home/aiuser/.local/bin/arch-explorer"; do
    if [ -x "$cand" ] && "$cand" --check-portal >/dev/null 2>&1; then
        FRESH_BIN="$cand"
        break
    fi
done

echo "=== Arch Explorer XDG Desktop Portal Kurulumu ==="
echo "Hedef kullanıcı: $TARGET_USER ($TARGET_HOME)"

# Hedef kullanıcının ~/.local/bin/arch-explorer ikilisini güncel portal destekli sürümle senkronize et
if [ -n "$FRESH_BIN" ]; then
    install -d -m 755 "$TARGET_HOME/.local/bin"
    if [ ! -x "$USER_BIN" ] || ! "$USER_BIN" --check-portal >/dev/null 2>&1 || [ "$FRESH_BIN" -nt "$USER_BIN" ]; then
        echo "Güncel arch-explorer ikilisi kuruluyor -> $USER_BIN (kaynak: $FRESH_BIN)"
        cp -f "$FRESH_BIN" "$USER_BIN"
        chmod 755 "$USER_BIN"
        if [ "$(id -u)" -eq 0 ] && [ "$TARGET_USER" != "root" ]; then
            chown "$TARGET_USER:$TARGET_USER" "$USER_BIN"
        fi
    fi
fi

BIN_PATH=""
if [ -x "$USER_BIN" ] && "$USER_BIN" --check-portal >/dev/null 2>&1; then
    BIN_PATH="$USER_BIN"
else
    CMD_BIN="$(command -v arch-explorer || true)"
    if [ -n "$CMD_BIN" ] && "$CMD_BIN" --check-portal >/dev/null 2>&1; then
        BIN_PATH="$CMD_BIN"
    elif [ -n "$FRESH_BIN" ]; then
        BIN_PATH="$FRESH_BIN"
    fi
fi

echo "Seçilen ikili: ${BIN_PATH:-<yok>}"
if [ -z "$BIN_PATH" ] || ! "$BIN_PATH" --check-portal >/dev/null 2>&1; then
    echo "HATA: '--xdg-portal' destekli güncel arch-explorer ikilisi bulunamadı!"
    echo "Önce derleyin veya /home/cikti/arch-explorer dosyasını $USER_BIN konumuna kopyalayın."
    exit 1
fi

# Systemd kullanıcı servisi oluştur (dbus-broker altında Hyprland ortam değişkenlerini miras alması için şarttır)
SYSTEMD_USER_DIR="$TARGET_HOME/.config/systemd/user"
DBUS_USER_DIR="$TARGET_HOME/.local/share/dbus-1/services"
PORTAL_CFG_DIR="$TARGET_HOME/.config/xdg-desktop-portal"
install -d -m 755 "$SYSTEMD_USER_DIR" "$DBUS_USER_DIR" "$PORTAL_CFG_DIR"

cat << EOF > "$SYSTEMD_USER_DIR/arch-explorer-portal.service"
[Unit]
Description=Arch Explorer XDG Desktop FileChooser Portal Backend
PartOf=graphical-session.target
After=graphical-session.target

[Service]
Type=dbus
BusName=org.freedesktop.impl.portal.desktop.arch-explorer
ExecStart="$BIN_PATH" --xdg-portal
Restart=on-failure

[Install]
WantedBy=graphical-session.target
EOF

TMP_SVC="/tmp/org.freedesktop.impl.portal.desktop.arch-explorer.service.$$"
cat << EOF > "$TMP_SVC"
[D-BUS Service]
Name=org.freedesktop.impl.portal.desktop.arch-explorer
Exec=$BIN_PATH --xdg-portal
SystemdService=arch-explorer-portal.service
EOF

cp -f "$TMP_SVC" "$DBUS_USER_DIR/org.freedesktop.impl.portal.desktop.arch-explorer.service"
rm -f "$TMP_SVC"

if [ -f "$PORTAL_CFG_DIR/hyprland-portals.conf" ] && [ ! -f "$PORTAL_CFG_DIR/hyprland-portals.conf.bak" ]; then
    cp -f "$PORTAL_CFG_DIR/hyprland-portals.conf" "$PORTAL_CFG_DIR/hyprland-portals.conf.bak"
fi
cp -f "$REPO_DIR/portal/hyprland-portals.conf" "$PORTAL_CFG_DIR/hyprland-portals.conf"

if [ "$(id -u)" -eq 0 ] && [ "$TARGET_USER" != "root" ]; then
    chown -R "$TARGET_USER:$TARGET_USER" "$SYSTEMD_USER_DIR" "$DBUS_USER_DIR" "$PORTAL_CFG_DIR"
fi

# xdg-desktop-portal .portal tanımını ve D-Bus servisini sistem klasörüne kur (sudo gerekir)
sudo mkdir -p /usr/share/xdg-desktop-portal/portals /usr/share/dbus-1/services
sudo cp -f "$REPO_DIR/portal/arch-explorer.portal" /usr/share/xdg-desktop-portal/portals/arch-explorer.portal
sudo cp -f "$DBUS_USER_DIR/org.freedesktop.impl.portal.desktop.arch-explorer.service" \
    /usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.arch-explorer.service

run_user_cmd() {
    if [ "$(id -u)" -eq 0 ] && [ "$TARGET_USER" != "root" ]; then
        local tuid
        tuid="$(id -u "$TARGET_USER")"
        sudo -u "$TARGET_USER" \
            XDG_RUNTIME_DIR="/run/user/$tuid" \
            DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$tuid/bus" \
            "$@"
    else
        "$@"
    fi
}

echo "Systemd ve D-Bus portal servisleri yenileniyor..."
run_user_cmd systemctl --user import-environment WAYLAND_DISPLAY HYPRLAND_INSTANCE_SIGNATURE XDG_CURRENT_DESKTOP DISPLAY 2>/dev/null || true
run_user_cmd systemctl --user daemon-reload || true
run_user_cmd busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig 2>/dev/null || true
run_user_cmd systemctl --user restart arch-explorer-portal.service || true
run_user_cmd systemctl --user restart xdg-desktop-portal-gtk.service 2>/dev/null || true
run_user_cmd systemctl --user restart xdg-desktop-portal.service || true
sleep 1

echo "Canlı D-Bus doğrulaması:"
run_user_cmd gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
    --method org.freedesktop.DBus.NameHasOwner org.freedesktop.impl.portal.desktop.arch-explorer || true
run_user_cmd gdbus call --session --dest org.freedesktop.portal.Desktop --object-path /org/freedesktop/portal/desktop \
    --method org.freedesktop.portal.Settings.Read org.freedesktop.appearance color-scheme || true

echo "Kurulum tamamlandı! Tarayıcılar (Firefox'ta widget.use-xdg-desktop-portal.file-picker=1 ile) artık Arch Explorer kullanacaktır."
