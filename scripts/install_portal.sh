#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
TARGET_USER="${SUDO_USER:-$USER}"
TARGET_HOME="$(getent passwd "$TARGET_USER" | cut -d: -f6 2>/dev/null || echo "$HOME")"
BIN_PATH="$(command -v arch-explorer || echo "$TARGET_HOME/.local/bin/arch-explorer")"
if [ ! -x "$BIN_PATH" ] && [ -x "$REPO_DIR/target/release/arch-explorer" ]; then
    BIN_PATH="$REPO_DIR/target/release/arch-explorer"
fi

echo "=== Arch Explorer XDG Desktop Portal Kurulumu ==="
echo "Hedef kullanıcı: $TARGET_USER ($TARGET_HOME)"
echo "İkili dosya: $BIN_PATH"

if [ ! -x "$BIN_PATH" ]; then
    echo "Hata: Çalıştırılabilir arch-explorer ikilisi bulunamadı!"
    exit 1
fi

TMP_SVC="/tmp/org.freedesktop.impl.portal.desktop.arch-explorer.service.$$"
cat << EOF > "$TMP_SVC"
[D-BUS Service]
Name=org.freedesktop.impl.portal.desktop.arch-explorer
Exec=$BIN_PATH --xdg-portal
EOF

# Kullanıcı seviyesi D-Bus servisi & Hyprland portal yapılandırması
install -d -m 755 "$TARGET_HOME/.local/share/dbus-1/services" "$TARGET_HOME/.config/xdg-desktop-portal"
cp -f "$TMP_SVC" "$TARGET_HOME/.local/share/dbus-1/services/org.freedesktop.impl.portal.desktop.arch-explorer.service"
rm -f "$TMP_SVC"
cp -f "$REPO_DIR/portal/hyprland-portals.conf" "$TARGET_HOME/.config/xdg-desktop-portal/hyprland-portals.conf"
if [ "$(id -u)" -eq 0 ] && [ "$TARGET_USER" != "root" ]; then
    chown -R "$TARGET_USER:$TARGET_USER" "$TARGET_HOME/.local/share/dbus-1" "$TARGET_HOME/.config/xdg-desktop-portal"
fi

# xdg-desktop-portal .portal tanımını sistem klasörüne kur (sudo gerekir)
sudo mkdir -p /usr/share/xdg-desktop-portal/portals /usr/share/dbus-1/services
sudo cp -f "$REPO_DIR/portal/arch-explorer.portal" /usr/share/xdg-desktop-portal/portals/arch-explorer.portal
sudo cp -f "$TARGET_HOME/.local/share/dbus-1/services/org.freedesktop.impl.portal.desktop.arch-explorer.service" \
    /usr/share/dbus-1/services/org.freedesktop.impl.portal.desktop.arch-explorer.service

echo "Portal servisleri yenileniyor..."
if [ "$(id -u)" -eq 0 ] && [ "$TARGET_USER" != "root" ]; then
    TARGET_UID="$(id -u "$TARGET_USER")"
    sudo -u "$TARGET_USER" XDG_RUNTIME_DIR="/run/user/$TARGET_UID" DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$TARGET_UID/bus" \
        systemctl --user restart xdg-desktop-portal 2>/dev/null || true
else
    systemctl --user restart xdg-desktop-portal 2>/dev/null || true
fi

echo "Kurulum tamamlandı! Tarayıcılar (Firefox / Chromium) artık Dosya Seç / Farklı Kaydet pencerelerini floating Arch Explorer ile açacaktır."
