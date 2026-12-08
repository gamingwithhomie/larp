use std::path::PathBuf;

use eframe::egui::{
    Align, CornerRadius, DragValue, Frame, Layout, Margin, Pos2, Rect, RichText, Slider, Stroke, Ui,
};
use larp_launcher::settings_ini::{SettingCategory, SettingSection};

use crate::theme;
use crate::ui::graphics::{
    paint_row_divider, paint_section_rule, render_resource_impact_row, render_setting_row,
    ImpactLevel, ResourceImpact,
};
use crate::ui::{FolderPickTarget, LauncherApp};

const VRAM_PRESETS_MB: [u32; 5] = [2048, 3072, 4096, 6144, 8192];

pub fn show(app: &mut LauncherApp, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 14.0;

    // 1. options.ini Editor Card (Frame Rate + Stream Budget)
    show_options_ini_card(app, ui);

    // 2. [layer] Startup Settings Card (from data/*/settings.ini)
    show_layer_settings_card(app, ui);
}

fn show_options_ini_card(app: &mut LauncherApp, ui: &mut Ui) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 12.0;

        let options_modified =
            app.options_ini.frame_rate.is_some() || app.options_ini.stream_budget.is_some();

        ui.horizontal(|ui| {
            theme::section_heading(
                ui,
                "Engine & Streaming",
                "Controls launch-time frame rate cap and texture/geometry streaming memory budget.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let reset_resp = ui
                    .add_enabled_ui(options_modified, |ui| {
                        theme::secondary_button(ui, "Reset to Safe Defaults")
                    })
                    .inner
                    .on_hover_text(if options_modified {
                        "Reset frame_rate and stream_budget to profile defaults"
                    } else {
                        "options.ini is already at safe defaults"
                    });
                if reset_resp.clicked() {
                    app.options_ini.reset_to_safe_defaults();
                    app.stream_budget_draft = 4096;
                    app.options_dirty = true;
                    app.show_toast(
                        "options.ini reset to safe defaults (click Save to apply)",
                        false,
                    );
                }
            });
        });

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(app.paths.options_ini.to_string_lossy().to_string())
                    .size(11.5)
                    .monospace()
                    .color(theme::TEXT_DIM),
            );
            if !app.options_ini.source_exists {
                theme::badge_pill(ui, "WILL CREATE ON SAVE", theme::ACCENT_CYAN);
            }
        });

        paint_section_rule(ui);

        // Frame Rate Cap flat option row
        let fps_is_custom = app.options_ini.frame_rate.is_some();
        let fps_fill = if fps_is_custom {
            theme::lerp_color(theme::BG_CARD, theme::ACCENT_AMBER, 0.06)
        } else {
            eframe::egui::Color32::TRANSPARENT
        };
        let fps_frame = Frame::new()
            .fill(fps_fill)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin {
                left: 10,
                right: 4,
                top: 8,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let text_max_w = (ui.available_width() - 295.0).max(180.0);
                    ui.vertical(|ui| {
                        ui.set_max_width(text_max_w);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Frame Rate Cap")
                                    .size(14.5)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            if let Some(fps) = app.options_ini.frame_rate {
                                theme::badge_pill(ui, &format!("{fps} FPS"), theme::ACCENT_AMBER);
                            } else {
                                theme::badge_pill(ui, "PROFILE DEFAULT", theme::ACCENT_CYAN);
                            }
                        });
                        ui.label(
                            RichText::new(
                                "Target frame rate cap. Leave on Default to use your console profile's default frame rate.",
                            )
                            .size(12.2)
                            .color(theme::TEXT_MUTED),
                        );
                        render_resource_impact_row(
                            ui,
                            ResourceImpact {
                                cpu: ImpactLevel::High,
                                gpu: ImpactLevel::High,
                                ram: ImpactLevel::Low,
                                vram: ImpactLevel::Low,
                            },
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let current_fps = app.options_ini.frame_rate;
                        let mut next_fps = current_fps;
                        Frame::new()
                            .fill(theme::BG_TERMINAL)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(Margin::same(2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if theme::segmented_pill(
                                        ui,
                                        "Default",
                                        current_fps.is_none(),
                                        theme::ACCENT_CYAN,
                                    )
                                    .clicked()
                                    {
                                        next_fps = None;
                                    }
                                    if theme::segmented_pill(
                                        ui,
                                        "30 FPS",
                                        current_fps == Some(30),
                                        theme::ACCENT_AMBER,
                                    )
                                    .clicked()
                                    {
                                        next_fps = Some(30);
                                    }
                                    if theme::segmented_pill(
                                        ui,
                                        "40 FPS",
                                        current_fps == Some(40),
                                        theme::ACCENT_CORAL,
                                    )
                                    .clicked()
                                    {
                                        next_fps = Some(40);
                                    }
                                    if theme::segmented_pill(
                                        ui,
                                        "60 FPS",
                                        current_fps == Some(60),
                                        theme::ACCENT_PINK,
                                    )
                                    .clicked()
                                    {
                                        next_fps = Some(60);
                                    }
                                });
                            });

                        if next_fps != current_fps {
                            app.options_ini
                                .apply_changes(next_fps, app.options_ini.stream_budget);
                            app.options_dirty = true;
                        }
                    });
                });
            });
        if fps_is_custom {
            paint_left_accent(ui, fps_frame.response.rect, theme::ACCENT_AMBER);
        }

        paint_row_divider(ui);

        // Stream Budget flat option row
        let budget_is_custom = app.options_ini.stream_budget.is_some();
        let budget_fill = if budget_is_custom {
            theme::lerp_color(theme::BG_CARD, theme::ACCENT_PINK, 0.06)
        } else {
            eframe::egui::Color32::TRANSPARENT
        };
        let budget_frame = Frame::new()
            .fill(budget_fill)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin {
                left: 10,
                right: 4,
                top: 8,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 10.0;

                ui.horizontal(|ui| {
                    let budget_text_w = (ui.available_width() - 205.0).max(180.0);
                    ui.vertical(|ui| {
                        ui.set_max_width(budget_text_w);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("Streaming Memory Budget")
                                    .size(14.5)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            if let Some(mb) = app.options_ini.stream_budget {
                                theme::badge_pill(ui, &format!("{mb} MB"), theme::ACCENT_PINK);
                            } else {
                                theme::badge_pill(ui, "PROFILE DEFAULT", theme::ACCENT_CYAN);
                            }
                        });
                        ui.label(
                            RichText::new(
                                "Caps VRAM/RAM reserved for streamed textures and world geometry (Series S defaults lower for 8-12 GB cards; Series X defaults higher for 16 GB+ cards).",
                            )
                            .size(12.2)
                            .color(theme::TEXT_MUTED),
                        );
                        render_resource_impact_row(
                            ui,
                            ResourceImpact {
                                cpu: ImpactLevel::Med,
                                gpu: ImpactLevel::Low,
                                ram: ImpactLevel::High,
                                vram: ImpactLevel::High,
                            },
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let is_default = app.options_ini.stream_budget.is_none();
                        Frame::new()
                            .fill(theme::BG_TERMINAL)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(Margin::same(2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if theme::segmented_pill(
                                        ui,
                                        "Default",
                                        is_default,
                                        theme::ACCENT_CYAN,
                                    )
                                    .clicked()
                                        && !is_default
                                    {
                                        app.options_ini
                                            .apply_changes(app.options_ini.frame_rate, None);
                                        app.options_dirty = true;
                                    }
                                    if theme::segmented_pill(
                                        ui,
                                        "Custom MB",
                                        !is_default,
                                        theme::ACCENT_PINK,
                                    )
                                    .clicked()
                                        && is_default
                                    {
                                        let val = app.stream_budget_draft.clamp(1000, 8192);
                                        app.options_ini
                                            .apply_changes(app.options_ini.frame_rate, Some(val));
                                        app.options_dirty = true;
                                    }
                                });
                            });
                    });
                });

                if let Some(current_mb) = app.options_ini.stream_budget {
                    let mut val = current_mb.clamp(1000, 8192);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Budget:").size(12.5).color(theme::TEXT_MUTED));
                        ui.add(Slider::new(&mut val, 1000..=8192).suffix(" MB").show_value(false));
                        ui.add(
                            DragValue::new(&mut val)
                                .range(1000..=8192)
                                .speed(64)
                                .suffix(" MB"),
                        );
                        let gb = val as f32 / 1024.0;
                        ui.label(
                            RichText::new(format!("({gb:.1} GiB)"))
                                .size(11.5)
                                .monospace()
                                .color(theme::TEXT_DIM),
                        );
                    });

                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("VRAM Presets:")
                                .size(12.0)
                                .color(theme::TEXT_DIM),
                        );
                        for preset in VRAM_PRESETS_MB {
                            let hint = match preset {
                                2048 => "2048 MB (8 GB GPU)",
                                3072 => "3072 MB (Series S)",
                                4096 => "4096 MB (12 GB GPU)",
                                6144 => "6144 MB (Series X / 16 GB)",
                                8192 => "8192 MB (24 GB+)",
                                _ => "Custom",
                            };
                            if theme::segmented_pill(ui, hint, val == preset, theme::ACCENT_AMBER)
                                .clicked()
                            {
                                val = preset;
                            }
                        }
                    });

                    if val != current_mb {
                        app.stream_budget_draft = val;
                        app.options_ini
                            .apply_changes(app.options_ini.frame_rate, Some(val));
                        app.options_dirty = true;
                    }
                } else {
                    theme::callout_frame(theme::ACCENT_CYAN).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(
                                "Using Profile Default: automatically sizes the streaming pool for your chosen Series S / Series X console profile.",
                            )
                            .size(12.2)
                            .color(theme::TEXT_MUTED),
                        );
                    });
                }
            });
        if budget_is_custom {
            paint_left_accent(ui, budget_frame.response.rect, theme::ACCENT_PINK);
        }
    });
}

fn show_layer_settings_card(app: &mut LauncherApp, ui: &mut Ui) {
    let layer_indices: Vec<usize> = app
        .settings_doc
        .settings
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            s.section == SettingSection::Layer || s.category == SettingCategory::LayerStartup
        })
        .map(|(i, _)| i)
        .collect();

    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;

        theme::section_heading(
            ui,
            "Startup Layer Settings",
            "Persistent layer options applied on startup.",
        );
        paint_section_rule(ui);

        // 64 GB RAM advisory callout for keep_graphics_pipelines
        theme::callout_frame(theme::STATUS_WARN).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                theme::badge_pill(ui, "64 GB RAM NOTE", theme::STATUS_WARN);
                ui.label(
                    RichText::new("Keep Graphics Pipelines requires 64 GB+ system RAM")
                        .size(13.0)
                        .strong()
                        .color(theme::STATUS_WARN),
                );
            });
            ui.label(
                RichText::new(
                    "Keeping all warmed graphics pipelines resident in system RAM eliminates first-use hitches, but should only be enabled with 64 GB or more of installed RAM and sufficient Windows commit headroom. Leave at default/off on 16-32 GB systems.",
                )
                .size(12.0)
                .color(theme::TEXT_MUTED),
            );
        });

        let mut pending_changes: Vec<(String, String)> = Vec::new();
        let mut pending_browse: Option<(String, Option<PathBuf>)> = None;

        if layer_indices.is_empty() {
            ui.label(
                RichText::new("No startup layer settings found in the loaded configuration.")
                    .size(12.5)
                    .color(theme::TEXT_DIM),
            );
        } else {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (pos, idx) in layer_indices.into_iter().enumerate() {
                if pos > 0 {
                    paint_row_divider(ui);
                }
                render_setting_row(
                    ui,
                    &app.settings_doc.settings[idx],
                    &mut pending_changes,
                    &mut pending_browse,
                );
            }
        }

        for (key, value) in pending_changes {
            if app.settings_doc.set_value(&key, &value) {
                app.settings_dirty = true;
                if key.eq_ignore_ascii_case("pipeline_cache_dir") {
                    app.start_cache_scan();
                }
            }
        }
        if let Some((key, initial)) = pending_browse {
            app.start_folder_pick(FolderPickTarget::SettingKey(key), initial);
        }
    });
}

fn paint_left_accent(ui: &Ui, rect: Rect, color: eframe::egui::Color32) {
    let bar = Rect::from_min_max(
        Pos2::new(rect.left(), rect.top() + 5.0),
        Pos2::new(rect.left() + 3.0, rect.bottom() - 5.0),
    );
    ui.painter().rect_filled(bar, CornerRadius::ZERO, color);
}
