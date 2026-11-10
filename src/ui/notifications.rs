// ─────────────────────────────────────────────────────────────────────────────

use egui::*;
use crate::theme::types::AexTheme;
use crate::state::{AppState, NotifyKind};

pub fn render(ctx: &Context, t: &AexTheme, state: &mut AppState) {
    let c  = &t.colors;
    let sp = &t.spacing;

    state.notify.tick();

    if state.notify.items.is_empty() { return; }

    let screen = ctx.screen_rect();
    let toast_w = 320.0_f32;
    let gap     = 10.0_f32;
    let margin  = 20.0_f32;
    // Durum çubuğunun (statusbar) üstünde zarifçe süzülecek şekilde mesafe
    let statusbar_h = t.layout.statusbar_height.max(30.0);
    let mut current_bottom = screen.bottom() - statusbar_h - margin;

    let mut dismiss_idx: Option<usize> = None;

    for (i, notif) in state.notify.items.iter().enumerate() {
        let has_prog = notif.progress.is_some();
        let est_h = if has_prog { 80.0_f32 } else { 62.0_f32 };
        let y = current_bottom - est_h;
        current_bottom = y - gap;

        let (title, icon_str, accent) = match notif.kind {
            NotifyKind::Success => ("Başarılı", super::icon(t, "success"), c.success()),
            NotifyKind::Error   => ("Hata", super::icon(t, "error"),   c.danger()),
            NotifyKind::Warning => ("Uyarı", super::icon(t, "warning"), c.warning()),
            NotifyKind::Info    => ("Bilgi", super::icon(t, "info"),    c.info()),
        };

        // Fade out animasyonu
        let elapsed = notif.created.elapsed().as_millis() as f32;
        let fade_start = notif.duration_ms as f32 - 400.0;
        let alpha = if elapsed > fade_start {
            ((notif.duration_ms as f32 - elapsed) / 400.0).clamp(0.0, 1.0)
        } else {
            1.0
        };

        // Slide in animasyonu (sağdan 20px süzülerek gelme)
        let slide_offset = if elapsed < 180.0 {
            (1.0 - (elapsed / 180.0)) * 20.0
        } else {
            0.0
        };

        let toast_x = screen.right() - toast_w - margin + slide_offset;

        egui::Area::new(Id::new(format!("toast_card_{}", i)))
            .fixed_pos(Pos2::new(toast_x, y))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                let frame = egui::Frame {
                    fill: Color32::from_rgba_unmultiplied(
                        c.bg_mantle().r(), c.bg_mantle().g(), c.bg_mantle().b(),
                        (246.0 * alpha) as u8
                    ),
                    rounding: Rounding::same(12.0),
                    stroke: Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(
                        accent.r(), accent.g(), accent.b(), (95.0 * alpha) as u8
                    )),
                    shadow: epaint::Shadow {
                        offset: Vec2::new(0.0, 5.0),
                        blur: 16.0,
                        spread: 0.0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, (75.0 * alpha) as u8),
                    },
                    inner_margin: Margin::symmetric(14.0, 10.0),
                    ..Default::default()
                };

                let frame_resp = frame.show(ui, |ui| {
                    ui.set_width(toast_w - 28.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            // 1. Şık Dairesel / Yuvarlatılmış İkon Rozeti (Icon Badge)
                            let badge_size = 28.0;
                            let (badge_rect, _) = ui.allocate_exact_size(Vec2::splat(badge_size), Sense::hover());
                            // İkon rozetinin yumuşak renkli arka planı (tinted background)
                            ui.painter().rect_filled(
                                badge_rect,
                                Rounding::same(8.5),
                                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (45.0 * alpha) as u8)
                            );
                            // İnce kenarlık
                            ui.painter().rect_stroke(
                                badge_rect,
                                Rounding::same(8.5),
                                Stroke::new(1.0, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (90.0 * alpha) as u8))
                            );
                            // Rozet içindeki parlak ikon
                            ui.painter().text(
                                badge_rect.center(),
                                Align2::CENTER_CENTER,
                                icon_str,
                                FontId::new(t.icons.size_md.max(14.0), FontFamily::Monospace),
                                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (255.0 * alpha) as u8)
                            );

                            ui.add_space(8.0);

                            // 2. Metin Alanı (Başlık + Mesaj)
                            let content_w = toast_w - 28.0 - badge_size - 8.0 - 24.0;
                            ui.allocate_ui(Vec2::new(content_w, 0.0), |ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(title)
                                            .color(Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (255.0 * alpha) as u8))
                                            .size(11.0)
                                            .strong()
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&notif.message)
                                                .color(Color32::from_rgba_unmultiplied(c.text_primary().r(), c.text_primary().g(), c.text_primary().b(), (235.0 * alpha) as u8))
                                                .size(12.0)
                                        ).wrap()
                                    );
                                });
                            });

                            // 3. Sağ Üst Minimal Kapatma Butonu (Hover Efektli)
                            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                                let (close_rect, close_resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                                if close_resp.hovered() {
                                    ui.painter().circle_filled(
                                        close_rect.center(),
                                        9.0,
                                        Color32::from_rgba_unmultiplied(c.bg_surface1().r(), c.bg_surface1().g(), c.bg_surface1().b(), (200.0 * alpha) as u8)
                                    );
                                }
                                let close_color = if close_resp.hovered() {
                                    c.text_primary()
                                } else {
                                    c.text_secondary()
                                };
                                ui.painter().text(
                                    close_rect.center(),
                                    Align2::CENTER_CENTER,
                                    "×",
                                    FontId::new(13.0, FontFamily::Proportional),
                                    Color32::from_rgba_unmultiplied(close_color.r(), close_color.g(), close_color.b(), (200.0 * alpha) as u8)
                                );
                                if close_resp.clicked() {
                                    dismiss_idx = Some(i);
                                }
                            });
                        });

                        // 4. İlerleme Çubuğu (Varsa)
                        if let Some(prog) = notif.progress {
                            ui.add_space(6.0);
                            let percent = (prog * 100.0).clamp(0.0, 100.0) as u32;
                            let bar_w = toast_w - 28.0;
                            let bar_h = 4.5_f32;

                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w - 44.0, bar_h), Sense::hover());
                                // Arka plan oluğu
                                ui.painter().rect_filled(
                                    rect,
                                    Rounding::same(2.5),
                                    Color32::from_rgba_unmultiplied(c.bg_surface0().r(), c.bg_surface0().g(), c.bg_surface0().b(), (200.0 * alpha) as u8),
                                );
                                // İlerleme dolgusu
                                let fill_w = rect.width() * prog;
                                if fill_w > 0.0 {
                                    let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, bar_h));
                                    ui.painter().rect_filled(
                                        fill_rect,
                                        Rounding::same(2.5),
                                        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (255.0 * alpha) as u8),
                                    );
                                }

                                ui.label(
                                    RichText::new(format!("%{}", percent))
                                        .color(Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (255.0 * alpha) as u8))
                                        .size(11.0)
                                        .monospace()
                                        .strong()
                                );
                            });
                        }
                    });
                });

                if frame_resp.response.clicked() {
                    dismiss_idx = Some(i);
                }
            });

        // Animasyon için repaint
        if alpha < 1.0 || elapsed < 180.0 {
            ctx.request_repaint();
        }
    }

    if let Some(idx) = dismiss_idx {
        if idx < state.notify.items.len() {
            state.notify.items.remove(idx);
        }
    }
}
