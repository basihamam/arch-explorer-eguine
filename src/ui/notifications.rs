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
    let toast_w = 320.0_f32;
    let gap     = 8.0_f32;
    let margin  = 16.0_f32;
    // Durum çubuğunun (statusbar) üstünde kalacak şekilde hizala
    let statusbar_h = t.layout.statusbar_height.max(28.0);
    let mut current_bottom = screen.bottom() - statusbar_h - margin;

    let mut dismiss_idx: Option<usize> = None;

    for (i, notif) in state.notify.items.iter().enumerate() {
        let has_prog = notif.progress.is_some();
        let msg_w = (toast_w - sp.md * 2.0 - 52.0).max(120.0);
        let mut measure_job = egui::text::LayoutJob::simple(
            notif.message.clone(),
            FontId::new(t.typography.size_sm, FontFamily::Proportional),
            c.text_primary(),
            msg_w,
        );
        measure_job.wrap.break_anywhere = false;
        let measured_h = ctx.fonts(|f| f.layout_job(measure_job)).size().y.max(18.0);
        let base_h = if has_prog { 44.0_f32 } else { 28.0_f32 };
        let cur_toast_h = (base_h + measured_h).max(if has_prog { 62.0 } else { 46.0 });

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

        let toast_x = screen.right() - toast_w - margin;

        egui::Area::new(Id::new(format!("toast_{}", i)))
            .fixed_pos(Pos2::new(toast_x, y))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                let frame_resp = egui::Frame {
                    fill: Color32::from_rgba_unmultiplied(
                        c.bg_mantle().r(), c.bg_mantle().g(), c.bg_mantle().b(),
                        (240.0 * alpha) as u8
                    ),
                    rounding: Rounding::same(s.radius_md),
                    stroke: Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(
                        c.border().r(), c.border().g(), c.border().b(), (140.0 * alpha) as u8
                    )),
                    shadow: epaint::Shadow {
                        offset: Vec2::new(0.0, 3.0),
                        blur: 10.0,
                        spread: 0.0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, (65.0 * alpha) as u8),
                    },
                    inner_margin: Margin::symmetric(sp.md, sp.sm),
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(toast_w - sp.md * 2.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            // Sol tarafta dikey şerit için boşluk bırak
                            ui.add_space(sp.xs);

                            // Durum ikonu
                            ui.label(
                                RichText::new(icon_str)
                                    .color(Color32::from_rgba_unmultiplied(
                                        accent.r(), accent.g(), accent.b(), (255.0 * alpha) as u8
                                    ))
                                    .size(t.icons.size_md)
                            );

                            ui.add_space(sp.xs);

                            // Mesaj metni: sola yaslı akış kullan (ui.add_sized horizontal_justify açıp harf/kelime arasını bozar)
                            ui.allocate_ui_with_layout(
                                Vec2::new(msg_w, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_max_width(msg_w);
                                    let mut job = egui::text::LayoutJob::simple(
                                        notif.message.clone(),
                                        FontId::new(t.typography.size_sm, FontFamily::Proportional),
                                        Color32::from_rgba_unmultiplied(
                                            c.text_primary().r(),
                                            c.text_primary().g(),
                                            c.text_primary().b(),
                                            (255.0 * alpha) as u8,
                                        ),
                                        msg_w,
                                    );
                                    job.wrap.break_anywhere = false;
                                    ui.add(egui::Label::new(job));
                                },
                            );
                        });

                        // İlerleme çubuğu ve yüzde
                        if let Some(prog) = notif.progress {
                            ui.add_space(4.0);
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
                                        .font(FontId::new(11.0, FontFamily::Proportional))
                                        .strong()
                                );
                            });
                        }
                    });
                });

                let frame_rect = frame_resp.response.rect;

                // Sol tarafta kartın boyuna tam oturan zarif dikey renkli şerit
                let strip_h = (frame_rect.height() - 8.0).max(12.0);
                let strip_rect = Rect::from_min_size(
                    Pos2::new(frame_rect.left() + 2.0, frame_rect.top() + 4.0),
                    Vec2::new(3.5, strip_h),
                );
                ui.painter().rect_filled(
                    strip_rect,
                    Rounding::same(1.75),
                    Color32::from_rgba_unmultiplied(
                        accent.r(), accent.g(), accent.b(), (230.0 * alpha) as u8
                    ),
                );

                // Sağ üst köşeye sabitlenmiş minimal kapatma (×) butonu
                let close_rect = Rect::from_center_size(
                    Pos2::new(frame_rect.right() - 14.0, frame_rect.top() + 14.0),
                    Vec2::splat(18.0),
                );
                let close_resp = ui.interact(close_rect, Id::new(format!("toast_close_{}", i)), Sense::click());
                if close_resp.hovered() {
                    ui.painter().circle_filled(
                        close_rect.center(),
                        8.0,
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

                if close_resp.clicked() || frame_resp.response.clicked() {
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
