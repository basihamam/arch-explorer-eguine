#!/usr/bin/env bash
# Arch Explorer — USB / Disk Otomatik Yetki (Polkit + Storage Grubu) & Dosya Yöneticisi Grubu Kurulumu
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

if [ -n "${1:-}" ]; then
    TARGET_USER="$1"
elif [ -n "${SUDO_USER:-}" ] && [ "$SUDO_USER" != "root" ]; then
    TARGET_USER="$SUDO_USER"
elif [ -n "${PKEXEC_UID:-}" ]; then
    TARGET_USER="$(getent passwd "$PKEXEC_UID" | cut -d: -f1)"
else
    TARGET_USER="${USER:-$(id -un)}"
fi

if [ -z "$TARGET_USER" ] || [ "$TARGET_USER" = "root" ]; then
    echo "UYARI: Masaüstü kullanıcısı algılanamadı; SUDO_USER veya USER ile çalıştırın." >&2
    exit 1
fi

TARGET_HOME="$(getent passwd "$TARGET_USER" | cut -d: -f6 2>/dev/null || echo "/home/$TARGET_USER")"

if [ "$(id -u)" -ne 0 ]; then
    echo "Yönetici yetkisi gerekiyor — polkit / sudo ile yeniden başlatılıyor ($TARGET_USER)..."
    if command -v pkexec >/dev/null 2>&1 && [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
        exec pkexec bash "$0" "$TARGET_USER"
    elif command -v sudo >/dev/null 2>&1; then
        exec sudo bash "$0" "$TARGET_USER"
    else
        echo "HATA: pkexec veya sudo bulunamadı." >&2
        exit 1
    fi
fi

echo "=== Arch Explorer USB Yetki & Dosya Yöneticisi Kurulumu ==="
echo "Hedef kullanıcı: $TARGET_USER ($TARGET_HOME)"

# 1. İkili konumunu belirle
BIN_PATH=""
for cand in "$TARGET_HOME/.local/bin/arch-explorer" "/home/cikti/arch-explorer" "$REPO_DIR/target/release/arch-explorer" "/usr/local/bin/arch-explorer"; do
    if [ -x "$cand" ]; then
        BIN_PATH="$cand"
        break
    fi
done

if [ -z "$BIN_PATH" ]; then
    echo "HATA: arch-explorer ikilisi bulunamadı." >&2
    exit 1
fi

install -d -m 755 "$TARGET_HOME/.local/bin"
if [ "$BIN_PATH" != "$TARGET_HOME/.local/bin/arch-explorer" ]; then
    cp -f "$BIN_PATH" "$TARGET_HOME/.local/bin/arch-explorer"
    chmod 755 "$TARGET_HOME/.local/bin/arch-explorer"
    chown "$TARGET_USER:$TARGET_USER" "$TARGET_HOME/.local/bin/arch-explorer"
    BIN_PATH="$TARGET_HOME/.local/bin/arch-explorer"
fi
echo "İkili: $BIN_PATH"

# 2. Kullanıcıyı çıkarılabilir depolama gruplarına ekle (storage / optical / plugdev)
for grp in storage optical plugdev; do
    if getent group "$grp" >/dev/null 2>&1; then
        usermod -aG "$grp" "$TARGET_USER" || true
        echo "Grup eklendi: $TARGET_USER -> $grp"
    fi
done

# 3. Polkit UDisks2 şifresiz USB / disk bağlama ve ayırma kuralı
install -d -m 755 /etc/polkit-1/rules.d
cat << 'EOF' > /etc/polkit-1/rules.d/49-arch-explorer-udisks2.rules
// Arch Explorer — yerel aktif masaüstü kullanıcısı için USB / çıkarılabilir disk mount & unmount yetkisi
polkit.addRule(function(action, subject) {
    if ((action.id == "org.freedesktop.udisks2.filesystem-mount" ||
         action.id == "org.freedesktop.udisks2.filesystem-mount-system" ||
         action.id == "org.freedesktop.udisks2.filesystem-mount-other-seat" ||
         action.id == "org.freedesktop.udisks2.filesystem-unmount-others" ||
         action.id == "org.freedesktop.udisks2.eject-media" ||
         action.id == "org.freedesktop.udisks2.power-off-drive" ||
         action.id == "org.freedesktop.udisks2.encrypted-unlock" ||
         action.id == "org.freedesktop.udisks2.encrypted-lock") &&
        subject.local &&
        (subject.isInGroup("wheel") || subject.isInGroup("storage") || subject.isInGroup("plugdev"))) {
        return polkit.Result.YES;
    }
});
EOF
chmod 644 /etc/polkit-1/rules.d/49-arch-explorer-udisks2.rules
echo "Polkit kuralı yazıldı: /etc/polkit-1/rules.d/49-arch-explorer-udisks2.rules"

# Polkit ve UDisks2 servislerini yumuşakça yenile
if command -v systemctl >/dev/null 2>&1; then
    systemctl reload polkit 2>/dev/null || systemctl restart polkit 2>/dev/null || true
    systemctl try-restart udisks2 2>/dev/null || true
fi

# Eski udisks2 30 günlük atlama önbelleğini temizle
rm -f "$TARGET_HOME/.local/share/arch-explorer/fallback_state.json"

# 4. Arch Explorer ve Theme Studio .desktop dosyalarını Dosya Yöneticisi kategorisine kaydet
APP_USER_DIR="$TARGET_HOME/.local/share/applications"
install -d -m 755 "$APP_USER_DIR" /usr/local/share/applications

DESKTOP_BODY="[Desktop Entry]
Type=Application
Name=Arch Explorer
GenericName=File Manager
Comment=Hızlı, Native Wayland ve Özelleştirilebilir Dosya Yöneticisi
Exec=$BIN_PATH %U
Icon=system-file-manager
Terminal=false
Categories=System;FileTools;FileManager;Utility;
MimeType=inode/directory;application/x-directory;
StartupNotify=true
StartupWMClass=arch-explorer"

STUDIO_BODY="[Desktop Entry]
Type=Application
Name=Arch Explorer Theme Studio
GenericName=Theme & CSS Editor
Comment=Arch Explorer için canlı Bootstrap / CSS ve tema düzenleyici
Exec=$BIN_PATH --theme-studio
Icon=preferences-desktop-theme
Terminal=false
Categories=Settings;DesktopSettings;Utility;
StartupNotify=true
StartupWMClass=arch-explorer-studio"

printf '%s\n' "$DESKTOP_BODY" > "$APP_USER_DIR/arch-explorer.desktop"
printf '%s\n' "$STUDIO_BODY" > "$APP_USER_DIR/arch-explorer-studio.desktop"
printf '%s\n' "$DESKTOP_BODY" > "/usr/local/share/applications/arch-explorer.desktop"
printf '%s\n' "$STUDIO_BODY" > "/usr/local/share/applications/arch-explorer-studio.desktop"
chmod 644 "$APP_USER_DIR/arch-explorer.desktop" "$APP_USER_DIR/arch-explorer-studio.desktop" \
          "/usr/local/share/applications/arch-explorer.desktop" "/usr/local/share/applications/arch-explorer-studio.desktop"
chown -R "$TARGET_USER:$TARGET_USER" "$APP_USER_DIR"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_USER_DIR" 2>/dev/null || true
    update-desktop-database /usr/local/share/applications 2>/dev/null || true
fi

# Varsayılan dosya yöneticisi MIME ilişkisini ayarla
if command -v runuser >/dev/null 2>&1 && command -v xdg-mime >/dev/null 2>&1; then
    runuser -u "$TARGET_USER" -- xdg-mime default arch-explorer.desktop inode/directory application/x-directory 2>/dev/null || true
fi

echo ""
echo "Kurulum tamamlandı!"
echo "- USB / disk mount & unmount artık şifresiz UDisks2 polkit kuralını kullanır."
echo "- Arch Explorer 'System;FileTools;FileManager' grubuna ve varsayılan klasör açıcıya eklendi."
echo "- Yeni grup üyeliklerinin (storage) tüm işlemlere geçmesi için oturumunuzu bir kez yeniden açmanız önerilir."
