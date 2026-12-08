use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, RichText, ScrollArea, Sense,
    Stroke, TextEdit, Ui, Vec2,
};

use crate::theme;
use crate::ui::{LauncherApp, LogPane};

pub fn show(app: &mut LauncherApp, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 14.0;

    // 1. Silent One-Click Diagnostic Tool Cards
    show_tools_card(app, ui);

    // 2. Live Log Viewer Card (play.log / play.log.err / Tool Output)
    show_log_viewer_card(app, ui);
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

fn show_tools_card(app: &mut LauncherApp, ui: &mut Ui) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 11.0;

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                theme::section_heading(
                    ui,
                    "Silent Diagnostic Utilities",
                    "Runs larp.exe helper commands silently with zero console popup.",
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(running_tool) = &app.tool_busy {
                    theme::status_pill(
                        ui,
                        &format!("Running {running_tool}..."),
                        theme::ACCENT_CYAN,
                    );
                }
            });
        });

        paint_divider(ui, true);

        let busy = app.tool_busy.is_some();
        let btn_fg = Color32::from_rgb(0xFF, 0xFC, 0xF7);

        ui.columns(2, |cols| {
            // Left: Check NVIDIA Shader Heap (nv-profile)
            Frame::new()
                .fill(theme::BG_CARD_INNER)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(14, 12))
                .show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(114.0);
                    ui.spacing_mut().item_spacing.y = 8.0;

                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
                    ui.painter()
                        .rect_filled(bar_rect, CornerRadius::ZERO, theme::ACCENT_CYAN);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Check NVIDIA Shader Heap")
                                .size(14.5)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        theme::badge_pill(ui, "nv-profile", theme::ACCENT_CYAN);
                    });

                    ui.label(
                        RichText::new(
                            "Inspects the NVIDIA driver shader heap (0x001ABC0F) profile for larp.exe. Read-only check; no Admin rights required.",
                        )
                        .size(12.0)
                        .color(theme::TEXT_MUTED),
                    );

                    ui.add_space(2.0);
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(
                                RichText::new("Run NVIDIA Heap Check").strong().color(btn_fg),
                            )
                            .fill(theme::lerp_color(theme::BG_CARD_INNER, theme::ACCENT_CYAN, 0.80))
                            .stroke(Stroke::new(1.0_f32, theme::ACCENT_CYAN))
                            .corner_radius(CornerRadius::same(3)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        app.start_tool("NVIDIA Shader Heap Check", vec!["nv-profile".to_string()]);
                    }
                });

            // Right: Bundle Support Logs (zip-logs)
            Frame::new()
                .fill(theme::BG_CARD_INNER)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(14, 12))
                .show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(114.0);
                    ui.spacing_mut().item_spacing.y = 8.0;

                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
                    ui.painter()
                        .rect_filled(bar_rect, CornerRadius::ZERO, theme::ACCENT_PINK);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Bundle Support Logs")
                                .size(14.5)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        theme::badge_pill(ui, "zip-logs", theme::ACCENT_PINK);
                    });

                    ui.label(
                        RichText::new(
                            "Packages play.log, play.log.err, options.ini, controls.ini, crashes.log, and settings.ini into larp-logs-<timestamp>.zip.",
                        )
                        .size(12.0)
                        .color(theme::TEXT_MUTED),
                    );

                    ui.add_space(2.0);
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(
                                RichText::new("Bundle Support Logs").strong().color(btn_fg),
                            )
                            .fill(theme::lerp_color(theme::BG_CARD_INNER, theme::ACCENT_PINK, 0.82))
                            .stroke(Stroke::new(1.0_f32, theme::ACCENT_PINK))
                            .corner_radius(CornerRadius::same(3)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        app.start_tool("Bundle Logs", vec!["zip-logs".to_string()]);
                    }
                });
        });
    });
}

fn show_log_viewer_card(app: &mut LauncherApp, ui: &mut Ui) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;

        let err_has_content = !app.err_log_text.trim().is_empty();

        // Pane switcher + Refresh / Copy / Open logs/
        ui.horizontal(|ui| {
            Frame::new()
                .fill(theme::BG_CARD_INNER)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::same(3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        if theme::segmented_pill(
                            ui,
                            "play.log",
                            app.active_log_pane == LogPane::PlayLog,
                            theme::ACCENT_CYAN,
                        )
                        .clicked()
                        {
                            app.active_log_pane = LogPane::PlayLog;
                        }

                        let err_label = if err_has_content {
                            "play.log.err (!)"
                        } else {
                            "play.log.err"
                        };
                        if theme::segmented_pill(
                            ui,
                            err_label,
                            app.active_log_pane == LogPane::ErrorLog,
                            theme::STATUS_ERR,
                        )
                        .clicked()
                        {
                            app.active_log_pane = LogPane::ErrorLog;
                        }

                        if theme::segmented_pill(
                            ui,
                            "Tool Output",
                            app.active_log_pane == LogPane::ToolOutput,
                            theme::ACCENT_AMBER,
                        )
                        .clicked()
                        {
                            app.active_log_pane = LogPane::ToolOutput;
                        }
                    });
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::secondary_button(ui, "Open Logs").clicked() {
                    let logs_dir = app.paths.logs_dir.clone();
                    app.open_folder(&logs_dir);
                }

                if theme::secondary_button(ui, "Copy").clicked() {
                    let text = active_log_content(app);
                    ui.ctx().copy_text(text);
                    app.show_toast("Copied active log text to clipboard", false);
                }

                if theme::secondary_button(ui, "Refresh").clicked() {
                    app.refresh_logs();
                    app.show_toast("Refreshed log files", false);
                }
            });
        });

        paint_divider(ui, false);

        let raw_content = active_log_content(app);
        let line_count = if raw_content.trim().is_empty() {
            0
        } else {
            raw_content.lines().count()
        };

        // Current source caption + matte frame border color
        let (caption, frame_border) = match app.active_log_pane {
            LogPane::PlayLog => (
                app.paths.logs_dir.join("play.log").to_string_lossy().into_owned(),
                theme::BORDER,
            ),
            LogPane::ErrorLog => (
                app.paths
                    .logs_dir
                    .join("play.log.err")
                    .to_string_lossy()
                    .into_owned(),
                if err_has_content {
                    theme::STATUS_ERR
                } else {
                    theme::BORDER
                },
            ),
            LogPane::ToolOutput => (
                if app.tool_output_title.is_empty() {
                    "Run a diagnostic utility above to inspect its output here.".to_string()
                } else {
                    format!("Output: {}", app.tool_output_title)
                },
                theme::BORDER,
            ),
        };

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(caption)
                    .size(11.5)
                    .monospace()
                    .color(theme::TEXT_DIM),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if line_count > 0 {
                    ui.label(
                        RichText::new(format!("{line_count} lines"))
                            .size(11.5)
                            .monospace()
                            .color(theme::TEXT_MUTED),
                    );
                }
            });
        });

        let mut display_text = if raw_content.trim().is_empty() {
            match app.active_log_pane {
                LogPane::PlayLog => "(logs/play.log is empty or does not exist yet)".to_string(),
                LogPane::ErrorLog => "(logs/play.log.err is empty — no recent errors)".to_string(),
                LogPane::ToolOutput => {
                    "(No tool output yet — click Run NVIDIA Heap Check or Bundle Support Logs above)"
                        .to_string()
                }
            }
        } else {
            raw_content
        };

        // Classic console / tool panel monospace viewer
        Frame::new()
            .fill(theme::BG_TERMINAL)
            .stroke(Stroke::new(1.0_f32, frame_border))
            .corner_radius(CornerRadius::same(3))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ScrollArea::vertical()
                    .id_salt(("logs_viewer_scroll", app.active_log_pane as u8))
                    .min_scrolled_height(350.0)
                    .max_height(430.0)
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::multiline(&mut display_text)
                                .frame(false)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(22)
                                .interactive(true),
                        );
                    });
            });
    });
}

fn active_log_content(app: &LauncherApp) -> String {
    match app.active_log_pane {
        LogPane::PlayLog => app.play_log_text.clone(),
        LogPane::ErrorLog => app.err_log_text.clone(),
        LogPane::ToolOutput => app.tool_output_text.clone(),
    }
}
