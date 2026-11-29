# Arch Explorer Harici Tema Sistemi (eww SCSS + Hyprland Lua Tarzı)

Kendi temanızı derlemeden tamamen harici olarak `~/.config/arch-explorer/themes/<tema_adi>/` klasörüne koyarak oluşturabilirsiniz.

## Desteklenen Dosyalar (Katmanlı Yükleme Sırası)
1. `theme.aex` veya `<tema_adi>.aex` — Temel TOML renk, opaklık ve layout değerleri.
2. `theme.scss` / `style.scss` / `style.css` — `eww` benzeri `$degisken: deger;` tanımları ve `window`, `colors`, `sidebar`, `card`, `wallpaper`, `mascot` blokları.
3. `theme.lua` — `hyprland.lua` benzeri `local var = ...` ve `aex.theme({ colors = {...}, assets = {...} })` yapılandırması.

## Canlı Önizleme (Hot-Reload)
Aktif temanın `theme.scss`, `theme.lua` veya `.aex` dosyasını kaydettiğinizde Arch Explorer değişikliği ~1.5 saniye içinde otomatik uygular.

## Görsel ve GIF Varlıkları (`assets/`)
- `wallpaper`: Dosya alanı arka plan resmi veya animasyonlu `.gif` (ör. `"assets/tachyon_lab_anim.gif"`).
- `sidebar_image`: Sol kenar çubuğu arka plan sanatı.
- `mascot_gif`: Köşede oynatılan animasyonlu `.gif` rozeti (fare üzerine gelince saydamlaşarak alttaki dosyaları engellemez).
