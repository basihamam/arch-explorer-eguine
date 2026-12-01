// src/ui/plugins_panel.rs
// Harici Eklenti Yöneticisi (~/.config/arch-explorer/plugins/<ad>/plugin.toml | plugin.json)

use egui::*;
use std::sync::mpsc::Sender;

use crate::app::BackendMsg;
use crate::backend::plugins::{
    discover_plugins, plugins_root_dir, run_plugin, scaffold_sample_plugin, set_plugin_enabled,
    LoadedPlugin,
};
use crate::state::AppState;
use crate::theme::types::AexTheme;
use super::icon;

#[derive(Clone)]
struct PluginsUiState {
    plugins: Vec<LoadedPlugin>,
    filter: String,
    dirty_refresh: bool,
}

impl PluginsUiState {
    fn load() -> Self {
        Self {
            plugins: discover_plugins(),
            filter: String::new(),
            dirty_refresh: false,
        }
    }
}

pub fn render(ctx: &Context, t: &AexTheme, state: &mut AppState, tx: &Sender<BackendMsg>) {
    let c = &t.colors;
    let s = &t.shape;
    let sp = &t.spacing;

    let screen = ctx.screen_rect();
    let pw = 640.0_f32.min((screen.width() - 40.0).max(360.0));
    let ph = 540.0_f32.min((screen.height() - 60.0).max(360.0));
    let d_rect = Rect::from_center_size(screen.center(), Vec2::new(pw, ph));

    let anim_t = super::anim_modal_progress(ctx);
    egui::Area::new(Id::new("plugins_backdrop"))
        .fixed_pos(screen.min)
        .order(Order::Background)
        .show(ctx, |ui| {
            ui.painter()
                .rect_filled(screen, Rounding::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, (135.0 * anim_t).round() as u8));
            let r = ui.allocate_rect(screen, Sense::click());
            let click_pos = ctx.input(|i| i.pointer.interact_pos());
            if r.clicked() && click_pos.map(|p| !d_rect.contains(p) && p.y > 36.0).unwrap_or(false) {
                state.panels.close();
            }
        });

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.panels.close();
        return;
    }

    let state_id = Id::new("plugins_panel_ui_state");
    let mut ps: PluginsUiState = ctx.data_mut(|d| d.get_temp(state_id).unwrap_or_else(PluginsUiState::load));
    if ps.dirty_refresh {
        ps.plugins = discover_plugins();
        ps.dirty_refresh = false;
    }

    let plugins_dir = plugins_root_dir();

    egui::Area::new(Id::new("plugins_panel_modal"))
        .fixed_pos(d_rect.min + Vec2::new(0.0, (1.0 - anim_t) * 14.0))
        .order(Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame {
                fill: c.bg_mantle(),
                rounding: Rounding::same(s.radius_lg),
                stroke: Stroke::new(1.0_f32, c.border()),
                inner_margin: Margin::ZERO,
                shadow: epaint::Shadow {
                    offset: Vec2::new(0.0, 8.0),
                    blur: 24.0,
                    spread: 0.0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                },
                ..Default::default()
            }
            .show(ui, |ui| {
                ui.set_width(pw);
                ui.set_height(ph);

                // Başlık
                egui::Frame {
                    inner_margin: Margin::symmetric(sp.xl, sp.md),
                    fill: Color32::TRANSPARENT,
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}  Harici Eklentiler (Plugins)", icon(t, "plugin")))
                                .color(c.accent())
                                .size(t.typography.size_lg)
                                .strong(),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("✕").clicked() {
                                state.panels.close();
                            }
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(format!("{} Yenile", icon(t, "refresh")))
                                            .color(c.text_secondary())
                                            .size(t.typography.size_xs),
                                    )
                                    .fill(c.bg_surface0())
                                    .rounding(Rounding::same(s.radius_sm)),
                                )
                                .clicked()
                            {
                                ps.plugins = discover_plugins();
                            }
                        });
                    });
                });

                let r = ui.min_rect();
                ui.painter().hline(r.left()..=r.right(), r.bottom(), Stroke::new(1.0_f32, c.border()));

                egui::Frame {
                    inner_margin: Margin::symmetric(sp.xl, sp.md),
                    fill: Color32::TRANSPARENT,
                    ..Default::default()
                }
                .show(ui, |ui| {
                    ui.set_width(pw - sp.xl * 2.0);

                    ui.label(
                        RichText::new(format!("Klasör: {}", plugins_dir.to_string_lossy()))
                            .color(c.text_secondary())
                            .size(t.typography.size_xs)
                            .family(FontFamily::Monospace),
                    );
                    ui.label(
                        RichText::new("Tema oluşturucu dahil isteğe bağlı harici paketleri (plugin.toml / plugin.json) çekirdeği şişirmeden burada çalıştırabilirsiniz.")
                            .color(c.text_hint())
                            .size(t.typography.size_xs),
                    );
                    ui.add_space(sp.sm);

                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{} Eklenti Klasörünü Aç", icon(t, "folder")))
                                        .color(c.text_primary())
                                        .size(t.typography.size_xs),
                                )
                                .fill(c.bg_surface0())
                                .stroke(Stroke::new(1.0_f32, c.border()))
                                .rounding(Rounding::same(s.radius_sm)),
                            )
                            .clicked()
                        {
                            let _ = std::fs::create_dir_all(&plugins_dir);
                            state.panels.close();
                            state.navigate(plugins_dir.to_string_lossy().to_string());
                        }

                        if ui
                            .add(
                                Button::new(
                                    RichText::new(format!("{} Örnek Şablon Oluştur", icon(t, "new_file")))
                                        .color(c.accent())
                                        .size(t.typography.size_xs),
                                )
                                .fill(c.bg_surface0())
                                .stroke(Stroke::new(1.0_f32, c.accent()))
                                .rounding(Rounding::same(s.radius_sm)),
                            )
                            .clicked()
                        {
                            match scaffold_sample_plugin() {
                                Ok(dir) => {
                                    state.notify.success(format!(
                                        "Örnek eklenti şablonu oluşturuldu: {}",
                                        dir.to_string_lossy()
                                    ));
                                    ps.plugins = discover_plugins();
                                }
                                Err(e) => {
                                    state.notify.error(format!("Şablon oluşturulamadı: {}", e));
                                }
                            }
                        }

                        ui.add_sized(
                            [180.0, 24.0],
                            TextEdit::singleline(&mut ps.filter).hint_text("Eklenti ara..."),
                        );
                    });

                    ui.add_space(sp.sm);

                    if let Some((ref name, ok, ref out)) = state.plugin_last_output {
                        Frame::none()
                            .fill(c.bg_surface0())
                            .stroke(Stroke::new(1.0_f32, if ok { c.success() } else { c.danger() }))
                            .rounding(Rounding::same(s.radius_sm))
                            .inner_margin(Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                let summary = if out.trim().is_empty() {
                                    "(çıktı yok)".to_string()
                                } else {
                                    out.trim().lines().take(2).collect::<Vec<_>>().join(" | ")
                                };
                                ui.label(
                                    RichText::new(format!("Son çıktı [{}]: {}", name, summary))
                                        .color(if ok { c.success() } else { c.danger() })
                                        .size(t.typography.size_xs),
                                );
                            });
                        ui.add_space(sp.sm);
                    }

                    let q = ps.filter.trim().to_lowercase();
                    let list_h = (ph - 220.0).max(160.0);
                    ScrollArea::vertical()
                        .id_salt("plugins_list_scroll")
                        .max_height(list_h)
                        .show(ui, |ui| {
                            if ps.plugins.is_empty() {
                                Frame::none()
                                    .fill(c.bg_surface0())
                                    .rounding(Rounding::same(s.radius_md))
                                    .inner_margin(Margin::symmetric(16.0, 18.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("Henüz harici eklenti yok.")
                                                .color(c.text_primary())
                                                .size(t.typography.size_sm)
                                                .strong(),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("Başlamak için yukarıdan \"Örnek Şablon Oluştur\" butonuna tıklayabilir veya plugin.toml / plugin.json içeren paketleri eklenti klasörüne bırakabilirsiniz.")
                                                .color(c.text_hint())
                                                .size(t.typography.size_xs),
                                        );
                                    });
                                return;
                            }

                            for plugin in &ps.plugins {
                                if !q.is_empty()
                                    && !plugin.manifest.name.to_lowercase().contains(&q)
                                    && !plugin.manifest.description.to_lowercase().contains(&q)
                                    && !plugin.manifest.kind.to_lowercase().contains(&q)
                                {
                                    continue;
                                }

                                Frame::none()
                                    .fill(c.bg_surface0())
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if plugin.enabled { c.border() } else { c.bg_surface1() },
                                    ))
                                    .rounding(Rounding::same(s.radius_md))
                                    .inner_margin(Margin::symmetric(12.0, 10.0))
                                    .show(ui, |ui| {
                                        ui.set_width((pw - sp.xl * 2.0 - 16.0).max(240.0));
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}  {}",
                                                    icon(t, &plugin.manifest.icon),
                                                    plugin.manifest.name
                                                ))
                                                .color(if plugin.enabled {
                                                    c.text_primary()
                                                } else {
                                                    c.text_hint()
                                                })
                                                .size(t.typography.size_sm)
                                                .strong(),
                                            );
                                            ui.label(
                                                RichText::new(format!("v{}", plugin.manifest.version))
                                                    .color(c.text_hint())
                                                    .size(10.0),
                                            );
                                            let kind_col = if plugin.manifest.kind == "theme-creator" {
                                                c.accent()
                                            } else {
                                                c.info()
                                            };
                                            ui.label(
                                                RichText::new(format!("[{}]", plugin.manifest.kind))
                                                    .color(kind_col)
                                                    .size(10.0)
                                                    .strong(),
                                            );

                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ui
                                                    .add_enabled(
                                                        plugin.enabled,
                                                        Button::new(
                                                            RichText::new("Çalıştır")
                                                                .color(Color32::WHITE)
                                                                .size(t.typography.size_xs)
                                                                .strong(),
                                                        )
                                                        .fill(if plugin.enabled {
                                                            c.accent()
                                                        } else {
                                                            c.bg_surface1()
                                                        })
                                                        .rounding(Rounding::same(s.radius_sm)),
                                                    )
                                                    .clicked()
                                                {
                                                    launch_plugin_async(
                                                        plugin.clone(),
                                                        state.selected_paths(),
                                                        state.active_context_path(),
                                                        tx.clone(),
                                                        ctx.clone(),
                                                    );
                                                }

                                                let toggle_lbl = if plugin.enabled { "Devre Dışı Bırak" } else { "Etkinleştir" };
                                                if ui
                                                    .add(
                                                        Button::new(
                                                            RichText::new(toggle_lbl)
                                                                .color(c.text_secondary())
                                                                .size(t.typography.size_xs),
                                                        )
                                                        .fill(c.bg_mantle())
                                                        .stroke(Stroke::new(1.0_f32, c.border()))
                                                        .rounding(Rounding::same(s.radius_sm)),
                                                    )
                                                    .clicked()
                                                {
                                                    let _ = set_plugin_enabled(&plugin.manifest.id, !plugin.enabled);
                                                    ps.dirty_refresh = true;
                                                }
                                            });
                                        });

                                        if !plugin.manifest.description.is_empty() {
                                            ui.add_space(3.0);
                                            ui.label(
                                                RichText::new(&plugin.manifest.description)
                                                    .color(c.text_secondary())
                                                    .size(t.typography.size_xs),
                                            );
                                        }

                                        ui.add_space(2.0);
                                        let ext_note = if plugin.manifest.extensions.is_empty() {
                                            "Tüm uzantılar".to_string()
                                        } else {
                                            plugin.manifest.extensions.join(", ")
                                        };
                                        let author_part = if plugin.manifest.author.is_empty() {
                                            String::new()
                                        } else {
                                            format!("Yazar: {} · ", plugin.manifest.author)
                                        };
                                        ui.label(
                                            RichText::new(format!("{}{}", author_part, ext_note))
                                                .color(c.text_hint())
                                                .size(10.0),
                                        );
                                    });
                                ui.add_space(sp.xs);
                            }
                        });
                });
            });
        });

    ctx.data_mut(|d| d.insert_temp(state_id, ps));
}

pub fn launch_plugin_async(
    plugin: LoadedPlugin,
    selected_paths: Vec<String>,
    current_dir: String,
    tx: Sender<BackendMsg>,
    ctx: Context,
) {
    let name = plugin.manifest.name.clone();
    std::thread::spawn(move || {
        match run_plugin(&plugin, &selected_paths, &current_dir) {
            Ok(res) => {
                let text = if res.stdout.trim().is_empty() {
                    res.stderr
                } else {
                    res.stdout
                };
                let _ = tx.send(BackendMsg::PluginDone {
                    name,
                    success: res.success,
                    output: text,
                });
            }
            Err(e) => {
                let _ = tx.send(BackendMsg::PluginDone {
                    name,
                    success: false,
                    output: e,
                });
            }
        }
        ctx.request_repaint();
    });
}
