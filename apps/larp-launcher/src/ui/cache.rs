use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    Ui, Vec2,
};
use larp_launcher::cache_ops;

use crate::theme;
use crate::ui::LauncherApp;

pub fn show(app: &mut LauncherApp, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 14.0;

    // 1. Live Cache Disk Summary + Storage Breakdown + Refresh
    show_cache_overview(app, ui);

    // 2. Maintenance Actions (Clear Pipeline History Only + Rebuild All Shaders)
    show_cache_actions(app, ui);

    // 3. Quick File Explorer Shortcuts (cache/, logs/, data/)
    show_explorer_shortcuts(app, ui);
}

fn paint_divider(ui: &mut Ui, deco: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        if deco {
            theme::paint_deco_rule(ui.painter(), rect);
        } else {
            let y = rect.center().y;
            ui.painter().line_segment(
                [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
            );
        }
    }
}

fn show_cache_overview(app: &mut LauncherApp, ui: &mut Ui) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 12.0;

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                theme::section_heading(
                    ui,
                    "Shader & Pipeline Cache Overview",
                    "Live disk usage and file counts scanned asynchronously in the background.",
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let btn_text = if app.cache_scanning {
                    "Scanning..."
                } else {
                    "Refresh Stats"
                };
                if ui
                    .add_enabled(
                        !app.cache_scanning,
                        egui::Button::new(RichText::new(btn_text).color(theme::TEXT_PRIMARY))
                            .fill(theme::BG_CARD_INNER)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .corner_radius(CornerRadius::same(3)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    app.start_cache_scan();
                }

                if app.cache_scanning {
                    theme::status_pill(ui, "Scanning disk", theme::ACCENT_CYAN);
                }
            });
        });

        paint_divider(ui, true);

        let (
            total_bytes,
            shaders_bytes,
            pipelines_bytes,
            other_bytes,
            total_sz,
            total_files,
            shaders_sz,
            shaders_files,
            pipe_sz,
            pipe_files,
            drawn_count,
            drawn_exists,
            other_files,
            custom_dir,
        ) = if let Some(s) = &app.cache_stats {
            (
                s.total_bytes,
                s.shaders_bytes,
                s.pipelines_bytes,
                s.other_bytes,
                cache_ops::format_bytes(s.total_bytes),
                format!("{} files", s.total_files),
                cache_ops::format_bytes(s.shaders_bytes),
                format!("{} translated blobs", s.shaders_files),
                cache_ops::format_bytes(s.pipelines_bytes),
                format!("{} pipeline files", s.pipelines_files),
                format!("{} entries", s.drawn_pipelines_count),
                s.drawn_pipelines_exists,
                s.other_files,
                s.custom_pipeline_dir.clone(),
            )
        } else {
            (
                0,
                0,
                0,
                0,
                "Scanning...".to_string(),
                "Please wait".to_string(),
                "--".to_string(),
                "--".to_string(),
                "--".to_string(),
                "--".to_string(),
                "--".to_string(),
                false,
                0,
                None,
            )
        };

        ui.columns(4, |cols| {
            cache_metric_card(
                &mut cols[0],
                "TOTAL CACHE",
                &total_sz,
                &total_files,
                theme::ACCENT_AMBER,
            );
            cache_metric_card(
                &mut cols[1],
                "TRANSLATED SHADERS",
                &shaders_sz,
                &shaders_files,
                theme::ACCENT_CYAN,
            );
            cache_metric_card(
                &mut cols[2],
                "PIPELINE BLOBS",
                &pipe_sz,
                &pipe_files,
                theme::ACCENT_PINK,
            );
            cache_metric_card(
                &mut cols[3],
                "DRAWN PIPELINE HISTORY",
                &drawn_count,
                if drawn_exists {
                    "drawn-pipelines.txt active"
                } else {
                    "No history file yet"
                },
                theme::ACCENT_MAGENTA,
            );
        });

        // Visual storage composition bar when cache has data
        if total_bytes > 0 {
            paint_storage_breakdown_bar(ui, total_bytes, shaders_bytes, pipelines_bytes, other_bytes);
        }

        if other_files > 0 || custom_dir.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if other_files > 0 {
                    ui.label(
                        RichText::new(format!(
                            "Other cache files: {} ({} files)",
                            cache_ops::format_bytes(other_bytes),
                            other_files
                        ))
                        .size(11.8)
                        .color(theme::TEXT_MUTED),
                    );
                }
                if other_files > 0 && custom_dir.is_some() {
                    ui.label(RichText::new("|").size(11.5).color(theme::BORDER));
                }
                if let Some(dir) = custom_dir {
                    ui.label(
                        RichText::new(format!("Custom pipeline_cache_dir: {}", dir.display()))
                            .size(11.8)
                            .monospace()
                            .color(theme::ACCENT_CYAN),
                    );
                }
            });
        }

        if let Some(report) = &app.last_cache_report {
            theme::callout_frame(theme::STATUS_OK).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    theme::badge_pill(ui, "LAST ACTION", theme::STATUS_OK);
                    ui.label(
                        RichText::new(format!(
                            "{} ({} files removed, {} freed)",
                            report.summary,
                            report.files_removed,
                            cache_ops::format_bytes(report.bytes_freed)
                        ))
                        .size(12.5)
                        .color(theme::TEXT_PRIMARY),
                    );
                });
            });
        }
    });
}

fn cache_metric_card(ui: &mut Ui, title: &str, big: &str, detail: &str, accent: Color32) {
    Frame::new()
        .fill(theme::BG_CARD_INNER)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(80.0);

            // Crisp Art Deco top accent rule
            let (bar_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::ZERO, accent);

            ui.add_space(6.0);
            ui.label(
                RichText::new(title)
                    .size(10.5)
                    .strong()
                    .color(theme::TEXT_DIM),
            );
            ui.add_space(3.0);
            ui.label(
                RichText::new(big)
                    .size(19.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(2.0);
            ui.label(RichText::new(detail).size(11.5).color(theme::TEXT_MUTED));
        });
}

fn paint_storage_breakdown_bar(
    ui: &mut Ui,
    total: u64,
    shaders: u64,
    pipelines: u64,
    other: u64,
) {
    let total_f = total.max(1) as f32;
    let shaders_frac = (shaders as f32 / total_f).clamp(0.0, 1.0);
    let pipelines_frac = (pipelines as f32 / total_f).clamp(0.0, 1.0 - shaders_frac);
    let other_frac = (other as f32 / total_f).clamp(0.0, (1.0 - shaders_frac - pipelines_frac).max(0.0));

    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(2), theme::BG_TERMINAL);
        painter.rect_stroke(
            rect,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, theme::BORDER),
            egui::StrokeKind::Inside,
        );

        let inner = rect.shrink(1.0);
        let mut x = inner.left();
        let w = inner.width();

        if shaders_frac > 0.002 {
            let seg_w = w * shaders_frac;
            let seg = Rect::from_min_max(Pos2::new(x, inner.top()), Pos2::new(x + seg_w, inner.bottom()));
            painter.rect_filled(seg, CornerRadius::ZERO, theme::ACCENT_CYAN);
            x += seg_w;
        }
        if pipelines_frac > 0.002 {
            let seg_w = w * pipelines_frac;
            let seg = Rect::from_min_max(Pos2::new(x, inner.top()), Pos2::new(x + seg_w, inner.bottom()));
            painter.rect_filled(seg, CornerRadius::ZERO, theme::ACCENT_PINK);
            x += seg_w;
        }
        if other_frac > 0.002 {
            let seg_w = (w * other_frac).min(inner.right() - x);
            if seg_w > 0.5 {
                let seg = Rect::from_min_max(
                    Pos2::new(x, inner.top()),
                    Pos2::new(x + seg_w, inner.bottom()),
                );
                painter.rect_filled(seg, CornerRadius::ZERO, theme::TEXT_DIM);
            }
        }
    }
}

fn show_cache_actions(app: &mut LauncherApp, ui: &mut Ui) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 11.0;

        theme::section_heading(
            ui,
            "Cache Maintenance",
            "Recover from GPU driver updates, stale warm lists, or shader glitches without risking saves.",
        );

        paint_divider(ui, true);

        let busy = app.cache_op_busy || app.launch_snapshot.running;
        let btn_fg = Color32::from_rgb(0xFF, 0xFC, 0xF7);

        ui.columns(2, |cols| {
            // Left: Clear Pipeline History Only
            Frame::new()
                .fill(theme::BG_CARD_INNER)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(14, 12))
                .show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(158.0);
                    ui.spacing_mut().item_spacing.y = 8.0;

                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
                    ui.painter()
                        .rect_filled(bar_rect, CornerRadius::ZERO, theme::ACCENT_CYAN);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Clear Pipeline History Only")
                                .size(15.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        theme::badge_pill(ui, "FAST", theme::ACCENT_CYAN);
                    });

                    ui.label(
                        RichText::new(
                            "Removes only drawn-pipelines.txt, quad-pipelines.txt, created-pipelines.bin, created-shaders.bin, and warm-bad.txt.",
                        )
                        .size(12.2)
                        .color(theme::TEXT_MUTED),
                    );

                    ui.label(
                        RichText::new("Preserves translated shaders & PSO blobs.")
                            .size(11.8)
                            .color(theme::STATUS_OK),
                    );

                    ui.add_space(4.0);
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(
                                RichText::new(if app.cache_op_busy {
                                    "Working..."
                                } else {
                                    "Clear Pipeline History Only"
                                })
                                .strong()
                                .color(btn_fg),
                            )
                            .fill(theme::lerp_color(theme::BG_CARD_INNER, theme::ACCENT_CYAN, 0.80))
                            .stroke(Stroke::new(1.0_f32, theme::ACCENT_CYAN))
                            .corner_radius(CornerRadius::same(3)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        app.start_clear_pipeline_history();
                    }
                });

            // Right: Rebuild All Shaders (opens confirmation modal)
            Frame::new()
                .fill(theme::BG_CARD_INNER)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(14, 12))
                .show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(158.0);
                    ui.spacing_mut().item_spacing.y = 8.0;

                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
                    ui.painter()
                        .rect_filled(bar_rect, CornerRadius::ZERO, theme::STATUS_ERR);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Rebuild All Shaders")
                                .size(15.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        theme::badge_pill(ui, "FULL WIPE", theme::STATUS_ERR);
                    });

                    ui.label(
                        RichText::new(
                            "Deletes cache/ (and safe custom pipeline_cache_dir if configured) so every shader and GPU pipeline is rebuilt from scratch on next launch.",
                        )
                        .size(12.2)
                        .color(theme::TEXT_MUTED),
                    );

                    ui.label(
                        RichText::new("data/ saves & settings.ini strictly protected.")
                            .size(11.8)
                            .color(theme::STATUS_OK),
                    );

                    ui.add_space(4.0);
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(
                                RichText::new("Rebuild All Shaders...")
                                    .strong()
                                    .color(btn_fg),
                            )
                            .fill(theme::lerp_color(theme::BG_CARD_INNER, theme::STATUS_ERR, 0.80))
                            .stroke(Stroke::new(1.0_f32, theme::STATUS_ERR))
                            .corner_radius(CornerRadius::same(3)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        app.show_rebuild_modal = true;
                    }
                });
        });

        if app.launch_snapshot.running {
            theme::callout_frame(theme::STATUS_WARN).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Cache maintenance actions are disabled while the game is running.")
                        .size(12.2)
                        .color(theme::STATUS_WARN),
                );
            });
        }
    });
}

fn show_explorer_shortcuts(app: &mut LauncherApp, ui: &mut Ui) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;

        theme::section_heading(
            ui,
            "Quick File Explorer Folders",
            "Open key Larp directories directly in Windows File Explorer.",
        );

        paint_divider(ui, true);

        let cache_dir = app.paths.cache_dir.clone();
        let logs_dir = app.paths.logs_dir.clone();
        let data_dir = app.paths.data_dir.clone();

        ui.columns(3, |cols| {
            folder_shortcut_card(
                &mut cols[0],
                "Open Cache",
                "Translated shaders & compiled pipelines",
                &cache_dir.to_string_lossy(),
                theme::ACCENT_AMBER,
                || app.open_folder(&cache_dir),
            );
            folder_shortcut_card(
                &mut cols[1],
                "Open Logs",
                "play.log, play.log.err & bundled log zips",
                &logs_dir.to_string_lossy(),
                theme::ACCENT_CYAN,
                || app.open_folder(&logs_dir),
            );
            folder_shortcut_card(
                &mut cols[2],
                "Open Data",
                "Protected saves & F10 settings.ini",
                &data_dir.to_string_lossy(),
                theme::STATUS_OK,
                || app.open_folder(&data_dir),
            );
        });
    });
}

fn folder_shortcut_card(
    ui: &mut Ui,
    button_label: &str,
    desc: &str,
    path_str: &str,
    accent: Color32,
    on_click: impl FnOnce(),
) {
    Frame::new()
        .fill(theme::BG_CARD_INNER)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            if theme::accent_button(ui, button_label, accent).clicked() {
                on_click();
            }
            ui.label(RichText::new(desc).size(12.0).color(theme::TEXT_MUTED));
            ui.label(
                RichText::new(crate::ui::truncate_middle(path_str, 34))
                    .size(11.0)
                    .monospace()
                    .color(theme::TEXT_DIM),
            )
            .on_hover_text(path_str);
        });
}
