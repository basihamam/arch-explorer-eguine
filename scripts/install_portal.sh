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
ENV_D_DIR="$TARGET_HOME/.config/environment.d"
APP_USER_DIR="$TARGET_HOME/.local/share/applications"
install -d -m 755 "$SYSTEMD_USER_DIR" "$DBUS_USER_DIR" "$PORTAL_CFG_DIR" "$ENV_D_DIR" "$APP_USER_DIR"

cat << EOF > "$SYSTEMD_USER_DIR/arch-explorer-portal.service"
[Unit]
Description=Arch Explorer XDG Desktop FileChooser & FileManager1 Service
PartOf=graphical-session.target
After=graphical-session.target

[Service]
Type=dbus
BusName=org.freedesktop.impl.portal.desktop.arch-explorer
ExecStart="$BIN_PATH" --xdg-portal
Restart=on-failure

[Install]
WantedBy=graphical-session.target
Alias=dbus-org.freedesktop.FileManager1.service
EOF

cat << EOF > "$DBUS_USER_DIR/org.freedesktop.impl.portal.desktop.arch-explorer.service"
[D-BUS Service]
Name=org.freedesktop.impl.portal.desktop.arch-explorer
Exec=$BIN_PATH --xdg-portal
SystemdService=arch-explorer-portal.service
EOF

# org.freedesktop.FileManager1 D-Bus servisi + sistem Nemo/FileManager1 servis adlarını maskele (dbus-broker nemo'yu başlatamasın!)
for fm_svc in org.freedesktop.FileManager1.service nemo.FileManager1.service org.kde.dolphin.FileManager1.service org.xfce.Thunar.FileManager1.service; do
cat << EOF > "$DBUS_USER_DIR/$fm_svc"
[D-BUS Service]
Name=org.freedesktop.FileManager1
Exec=$BIN_PATH --xdg-portal
SystemdService=arch-explorer-portal.service
EOF
done

cat << EOF > "$DBUS_USER_DIR/nemo.service"
[D-BUS Service]
Name=org.Nemo
Exec=$BIN_PATH --xdg-portal
SystemdService=arch-explorer-portal.service
EOF

cat << EOF > "$DBUS_USER_DIR/org.nemo.Preview.service"
[D-BUS Service]
Name=org.nemo.Preview
Exec=$BIN_PATH --xdg-portal
SystemdService=arch-explorer-portal.service
EOF

# GTK3 / GTK4 / Electron / Chrome / Qt5 / Qt6 uygulamalarının dahili diyalog yerine XDG Portal'ı seçmesi için:
cat << EOF > "$ENV_D_DIR/90-arch-explorer-portal.conf"
GTK_USE_PORTAL=1
GDK_DEBUG=portals
QT_QPA_PLATFORMTHEME=xdgdesktopportal
EOF

# Qt5ct / Qt6ct konfigürasyonu varsa veya eklenecekse standart diyalogları xdgdesktopportal yap
for qt_ver in qt5ct qt6ct; do
    QT_DIR="$TARGET_HOME/.config/$qt_ver"
    QT_CONF="$QT_DIR/$qt_ver.conf"
    if [ -d "$QT_DIR" ] || grep -q "$qt_ver" "$TARGET_HOME/.config/hypr/conf/environment.conf" 2>/dev/null; then
        install -d -m 755 "$QT_DIR"
        if [ -f "$QT_CONF" ]; then
            if grep -q "^standard_dialogs=" "$QT_CONF" 2>/dev/null; then
                sed -i 's/^standard_dialogs=.*/standard_dialogs=xdgdesktopportal/' "$QT_CONF"
            elif grep -q "^\[Appearance\]" "$QT_CONF" 2>/dev/null; then
                sed -i '/^\[Appearance\]/a standard_dialogs=xdgdesktopportal' "$QT_CONF"
            else
                printf '\n[Appearance]\nstandard_dialogs=xdgdesktopportal\n' >> "$QT_CONF"
            fi
        else
            printf '[Appearance]\nstandard_dialogs=xdgdesktopportal\n' > "$QT_CONF"
        fi
    fi
done

# Hyprland oturum ortamı ve autostart D-Bus export'unda GTK_USE_PORTAL, GDK_DEBUG ve QT_QPA_PLATFORMTHEME güvenceye al
HYPR_ENV="$TARGET_HOME/.config/hypr/conf/environment.conf"
if [ -f "$HYPR_ENV" ]; then
    grep -q "GTK_USE_PORTAL" "$HYPR_ENV" 2>/dev/null || printf '\n# Arch Explorer portal dosya secici zorlamasi\nenv = GTK_USE_PORTAL,1\n' >> "$HYPR_ENV"
    grep -q "GDK_DEBUG" "$HYPR_ENV" 2>/dev/null || printf 'env = GDK_DEBUG,portals\n' >> "$HYPR_ENV"
    if grep -q "QT_QPA_PLATFORMTHEME" "$HYPR_ENV" 2>/dev/null; then
        sed -i 's/^env = QT_QPA_PLATFORMTHEME,.*/env = QT_QPA_PLATFORMTHEME,xdgdesktopportal/' "$HYPR_ENV"
    else
        printf 'env = QT_QPA_PLATFORMTHEME,xdgdesktopportal\n' >> "$HYPR_ENV"
    fi
fi

HYPR_AUTO="$TARGET_HOME/.config/hypr/conf/autostart.conf"
if [ -f "$HYPR_AUTO" ] && grep -q "dbus-update-activation-environment" "$HYPR_AUTO" 2>/dev/null; then
    if ! grep -q "GTK_USE_PORTAL" "$HYPR_AUTO" 2>/dev/null; then
        printf '\nexec-once = dbus-update-activation-environment --systemd GTK_USE_PORTAL=1 GDK_DEBUG=portals QT_QPA_PLATFORMTHEME=xdgdesktopportal\n' >> "$HYPR_AUTO"
    fi
fi

# Firefox / Zen Browser tüm olası profil yollarında (.mozilla, .config/.mozilla, .zen, .config/zen) portal dosya seçiciyi aç
shopt -s nullglob
for prof_dir in \
    "$TARGET_HOME"/.mozilla/firefox/*/ \
    "$TARGET_HOME"/.config/.mozilla/firefox/*/ \
    "$TARGET_HOME"/.zen/*/ \
    "$TARGET_HOME"/.config/zen/*/; do
    if [ -d "$prof_dir" ] && [ -f "${prof_dir}prefs.js" ]; then
        UJS="${prof_dir}user.js"
        touch "$UJS"
        sed -i '/widget\.use-xdg-desktop-portal\.file-picker/d;/widget\.use-xdg-desktop-portal\.mime-handler/d' "$UJS" 2>/dev/null || true
        echo 'user_pref("widget.use-xdg-desktop-portal.file-picker", 1);' >> "$UJS"
        echo 'user_pref("widget.use-xdg-desktop-portal.mime-handler", 1);' >> "$UJS"
    fi
done
shopt -u nullglob

# Chromium / Google Chrome / Electron bayrak dosyaları — GTK native seçici yerine XDG Portal
for flags_file in "$TARGET_HOME/.config/chrome-flags.conf" "$TARGET_HOME/.config/chromium-flags.conf" "$TARGET_HOME/.config/electron-flags.conf"; do
    touch "$flags_file"
    if ! grep -q "xdg-desktop-portal" "$flags_file" 2>/dev/null; then
        echo "--xdg-desktop-portal" >> "$flags_file"
    fi
done

# Nemo masaüstü girdilerini yerel kullanıcı seviyesinde gizle ve mimeapps listesindeki nemo referanslarını temizle
cat << EOF > "$APP_USER_DIR/nemo.desktop"
[Desktop Entry]
Type=Application
Name=Nemo
Exec=arch-explorer %U
NoDisplay=true
Hidden=true
EOF

cat << EOF > "$APP_USER_DIR/nemo-autorun-software.desktop"
[Desktop Entry]
Type=Application
Name=Nemo Autorun
NoDisplay=true
Hidden=true
EOF

MIME_LIST="$TARGET_HOME/.config/mimeapps.list"
if [ -f "$MIME_LIST" ]; then
    sed -i 's/nemo\.desktop/arch-explorer.desktop/g;s/nemo-autorun-software\.desktop;//g;s/;;/;/g;s/=;/=/g;s/;$//' "$MIME_LIST" 2>/dev/null || true
fi

# Varsayılan dosya yöneticisi (.desktop & inode/directory MIME) -> tam ikili yoluyla güvenceye al
cat << EOF > "$APP_USER_DIR/arch-explorer.desktop"
[Desktop Entry]
Name=Arch Explorer
Comment=Modern tabbed file manager for Arch Linux with ADB & dual-pane support
Exec=$BIN_PATH %U
Icon=arch-explorer
Terminal=false
Type=Application
Categories=System;FileManager;Utility;
MimeType=inode/directory;application/x-directory;x-directory/normal;
Keywords=files;filemanager;explorer;arch;adb;
EOF

if [ -f "$PORTAL_CFG_DIR/hyprland-portals.conf" ] && [ ! -f "$PORTAL_CFG_DIR/hyprland-portals.conf.bak" ]; then
    cp -f "$PORTAL_CFG_DIR/hyprland-portals.conf" "$PORTAL_CFG_DIR/hyprland-portals.conf.bak"
fi
cp -f "$REPO_DIR/portal/hyprland-portals.conf" "$PORTAL_CFG_DIR/hyprland-portals.conf"
cp -f "$REPO_DIR/portal/hyprland-portals.conf" "$PORTAL_CFG_DIR/portals.conf"

if [ "$(id -u)" -eq 0 ] && [ "$TARGET_USER" != "root" ]; then
    chown -R "$TARGET_USER:$TARGET_USER" "$SYSTEMD_USER_DIR" "$DBUS_USER_DIR" "$PORTAL_CFG_DIR" "$ENV_D_DIR" "$APP_USER_DIR"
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

echo "Systemd, D-Bus ve MIME varsayılanları yenileniyor..."
run_user_cmd xdg-mime default arch-explorer.desktop inode/directory application/x-directory x-directory/normal 2>/dev/null || true
run_user_cmd update-desktop-database "$APP_USER_DIR" 2>/dev/null || true
run_user_cmd dbus-update-activation-environment --systemd GTK_USE_PORTAL=1 GDK_DEBUG=portals QT_QPA_PLATFORMTHEME=xdgdesktopportal WAYLAND_DISPLAY HYPRLAND_INSTANCE_SIGNATURE XDG_CURRENT_DESKTOP DISPLAY 2>/dev/null || true
run_user_cmd systemctl --user daemon-reload || true
run_user_cmd systemctl --user enable arch-explorer-portal.service 2>/dev/null || true
run_user_cmd busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig 2>/dev/null || true
run_user_cmd systemctl --user restart arch-explorer-portal.service || true
run_user_cmd systemctl --user restart xdg-desktop-portal-gtk.service 2>/dev/null || true
run_user_cmd systemctl --user restart xdg-desktop-portal.service || true
sleep 1

echo "Canlı D-Bus doğrulaması:"
run_user_cmd gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
    --method org.freedesktop.DBus.NameHasOwner org.freedesktop.impl.portal.desktop.arch-explorer || true
run_user_cmd gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
    --method org.freedesktop.DBus.NameHasOwner org.freedesktop.FileManager1 || true
run_user_cmd gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
    --method org.freedesktop.DBus.GetNameOwner org.freedesktop.FileManager1 || true
run_user_cmd gdbus call --session --dest org.freedesktop.portal.Desktop --object-path /org/freedesktop/portal/desktop \
    --method org.freedesktop.portal.Settings.Read org.freedesktop.appearance color-scheme || true

echo "Kurulum tamamlandı! Not: Halihazırda açık olan Firefox/Electron/GTK uygulamalarının yeni GTK_USE_PORTAL=1 ortamını alması için bir kez yeniden başlatın (veya Firefox about:config içinde widget.use-xdg-desktop-portal.file-picker=1 ayarlayın)."
