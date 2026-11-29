-- ============================================================================
-- Arch Explorer — Hyprland Lua Tarzı Harici Tema Yapılandırması
-- Dosya: ~/.config/arch-explorer/themes/agnes-tachyon/theme.lua
-- `theme.scss` üzerine katmanlanır; istediğiniz rengi, GIF'i veya opaklığı buradan
-- tıpkı Hyprland `hyprland.lua` dosyanızdaki gibi değiştirebilirsiniz.
-- ============================================================================

local cyan    = "#2de2cf"
local amber   = "#f4b860"
local crimson = "#ff4d6d"
local darkbg  = "#0f0d16"

aex.theme({
    meta = {
        name = "Agnes Tachyon",
        author = "Tachyon Lab (SCSS + Lua Pack)",
        description = "Crimson test-tube, amber sweater & cyan lab vials external theme with dancing 3D Chibi GIF",
    },

    colors = {
        bg_base      = darkbg,
        bg_mantle    = "#0a0910",
        bg_crust     = "#06050a",
        accent       = cyan,
        accent_dim   = amber,
        danger       = crimson,
        border_focus = cyan,
        info         = "#c77dff",
    },

    effects = {
        glass_panels    = true,
        window_opacity  = 0.88,
        sidebar_opacity = 0.84,
        card_opacity    = 0.85,
        toolbar_opacity = 0.84,
        panel_opacity   = 0.90,
        blur_radius     = 18,
    },

    assets = {
        wallpaper              = "assets/wallpaper.jpg",
        wallpaper_opacity      = 0.30,
        wallpaper_tint         = "#0b0912",
        wallpaper_tint_opacity = 0.52,
        wallpaper_fit          = "cover",

        sidebar_image          = "assets/sidebar_potion.jpg",
        sidebar_image_opacity  = 0.22,

        preview_image          = "assets/sidebar_potion.jpg",
        preview_image_opacity  = 0.12,

        mascot_gif             = "assets/tachyon_pulse.gif",
        mascot_position        = "bottom-right", -- "bottom-right", "bottom-left", "top-right"
        mascot_size            = 136,
        mascot_opacity         = 0.94,
        mascot_frame           = false,

        banner_image           = "banner.jpg",
    },
})
