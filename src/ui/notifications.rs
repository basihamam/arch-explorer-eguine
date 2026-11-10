// ─────────────────────────────────────────────────────────────────────────────

use egui::*;
use crate::theme::types::AexTheme;
use crate::state::{AppState, NotifyKind};

pub fn render(ctx: &Context, t: &AexTheme, state: &mut AppState) {
    let c  = &t.colors;
    let s  = &t.shape;
    let sp = &t.spacing;

    state.notify.tick();

    if state.notify.items.is_empty() { return; }

    let screen = ctx.screen_rect();
    let toast_w = 300.0;
    let toast_h = 48.0;
    let gap     = 8.0;
    let margin  = 16.0;
    // Durum çubuğunun (statusbar) üstünde kalacak şekilde hizala
    let statusbar_h = t.layout.statusbar_height.max(28.0);
    let mut current_bottom = screen.bottom() - statusbar_h - margin;

    let mut dismiss_idx: Option<usize> = None;

    for (i, notif) in state.notify.items.iter().enumerate() {
        let has_prog = notif.progress.is_some();
        let cur_toast_h = if has_prog { 64.0_f32 } else { toast_h };
        let y = current_bottom - cur_toast_h;
        current_bottom = y - gap;

        let (icon_str, accent) = match notif.kind {
            NotifyKind::Success => (super::icon(t, "success"), c.success()),
            NotifyKind::Error   => (super::icon(t, "error"),   c.danger()),
            NotifyKind::Warning => (super::icon(t, "warning"), c.warning()),
            NotifyKind::Info    => (super::icon(t, "info"),    c.info()),
        };

        // Fade out animasyonu
        let elapsed = notif.created.elapsed().as_millis() as f32;
        let fade_start = notif.duration_ms as f32 - 400.0;
        let alpha = if elapsed > fade_start {
            ((notif.duration_ms as f32 - elapsed) / 400.0).clamp(0.0, 1.0)
        } else {
            1.0
        };

        egui::Area::new(Id::new(format!("toast_{}", i)))
            .fixed_pos(Pos2::new(screen.right() - toast_w - margin, y))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                let frame_resp = egui::Frame {
                    fill: Color32::from_rgba_unmultiplied(
                        c.bg_mantle().r(), c.bg_mantle().g(), c.bg_mantle().b(),
                        (238.0 * alpha) as u8
                    ),
                    rounding: Rounding::same(s.radius_md),
                    stroke: Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(
                        accent.r(), accent.g(), accent.b(), (130.0 * alpha) as u8
                    )),
                    shadow: epaint::Shadow {
                        offset: Vec2::new(0.0, 3.0),
                        blur: 10.0,
                        spread: 0.0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, (60.0 * alpha) as u8),
                    },
                    inner_margin: Margin::symmetric(sp.md, sp.sm),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(toast_w);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            // Sol tarafta renkli vurgu şeridi
                            let strip_rect = Rect::from_min_size(
                                ui.min_rect().min,
                                Vec2::new(3.5, cur_toast_h - sp.sm * 2.0),
                            );
                            ui.painter().rect_filled(
                                strip_rect,
                                Rounding::same(1.75),
                                Color32::from_rgba_unmultiplied(
                                    accent.r(), accent.g(), accent.b(), (210.0 * alpha) as u8
                                ),
                            );

                            ui.add_space(sp.sm);

                            // Durum ikonu
                            ui.label(
                                RichText::new(icon_str)
                                    .color(Color32::from_rgba_unmultiplied(
                                        accent.r(), accent.g(), accent.b(), (255.0 * alpha) as u8
                                    ))
                                    .size(t.icons.size_md)
                            );

                            // Mesaj metni (kapatma butonu için sağdan yer bırakarak)
                            let msg_w = toast_w - sp.md * 2.0 - 52.0;
                            ui.add_sized(
                                [msg_w, 0.0],
                                egui::Label::new(
                                    RichText::new(&notif.message)
                                        .color(Color32::from_rgba_unmultiplied(
                                            c.text_primary().r(), c.text_primary().g(), c.text_primary().b(),
                                            (255.0 * alpha) as u8
                                        ))
                                        .size(t.typography.size_sm)
                                ).wrap()
                            );

                            // Sağ üst kapatma (×) butonu
                            let close_resp = ui.add(
                                egui::Button::new(
                                    RichText::new("×")
                                        .color(Color32::from_rgba_unmultiplied(
                                            c.text_secondary().r(), c.text_secondary().g(), c.text_secondary().b(),
                                            (190.0 * alpha) as u8
                                        ))
                                        .size(13.0)
                                        .strong()
                                )
                                .frame(false)
                            );
                            if close_resp.clicked() {
                                dismiss_idx = Some(i);
                            }
                        });

                        // İlerleme çubuğu ve yüzde
                        if let Some(prog) = notif.progress {
                            ui.add_space(3.0);
                            let percent = (prog * 100.0).clamp(0.0, 100.0) as u32;
                            let bar_w = toast_w - sp.md * 2.0;
                            let bar_h = 4.0_f32;

                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w - 42.0, bar_h), Sense::hover());
                                // Arka plan bar
                                ui.painter().rect_filled(
                                    rect,
                                    Rounding::same(2.0),
                                    Color32::from_rgba_unmultiplied(c.bg_surface1().r(), c.bg_surface1().g(), c.bg_surface1().b(), (180.0 * alpha) as u8),
                                );
                                // Doluluk barı
                                let fill_w = rect.width() * prog;
                                if fill_w > 0.0 {
                                    let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, bar_h));
                                    ui.painter().rect_filled(
                                        fill_rect,
                                        Rounding::same(2.0),
                                        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (240.0 * alpha) as u8),
                                    );
                                }

                                ui.label(
                                    RichText::new(format!("%{}", percent))
                                        .color(Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (255.0 * alpha) as u8))
                                        .size(11.0)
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
        if alpha < 1.0 {
            ctx.request_repaint();
        }
    }

    if let Some(idx) = dismiss_idx {
        if idx < state.notify.items.len() {
            state.notify.items.remove(idx);
        }
    }
}
