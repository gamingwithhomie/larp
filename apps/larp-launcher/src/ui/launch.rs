use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea,
    Sense, Stroke, Ui, Vec2,
};
use larp_launcher::cache_ops;
use larp_launcher::launcher::{ConsoleProfile, LaunchPhase};
use larp_launcher::paths::GameDirStatus;

use crate::theme;
use crate::ui::{FolderPickTarget, LauncherApp, NavTab};

pub fn show(app: &mut LauncherApp, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 14.0;

    // 1. Vice City Postcard Hero Banner
    show_hero_card(app, ui);

    // 2. Console Target Profile Cards (Xbox Series S / Series X)
    show_profile_cards(app, ui);

    // 3. Quick Summary Strip (click to jump to settings/cache)
    show_quick_stats(app, ui);

    // 4. Game Directory Verification Card
    show_game_dir_card(app, ui);

    // 5. Classic GTA / Vice City Launch & Loading Monitor
    show_live_status_card(app, ui);
}

const STARTUP_TIPS: &[&str] = &[
    "Press F10 in-game at any time to tune upscaling, shadow cascades, and volumetric lighting live.",
    "First launch compiles DXIL shaders for your GPU — subsequent launches reuse the warm pipeline cache.",
    "Xbox Series S targets 8-12 GB VRAM GPUs with a leaner streaming footprint at 1080p.",
    "Xbox Series X unlocks full 4K console fidelity and wider texture streaming headroom.",
    "If you encounter a DXGI device removal, enable DRED diagnostics in Logs before zipping crash logs.",
    "Click any summary block above to jump straight to Frame Rate, Graphics, or Shader Cache.",
];

fn show_hero_card(app: &mut LauncherApp, ui: &mut Ui) {
    let time_secs = ui.ctx().input(|i| i.time);
    let outer_rect = ui.available_rect_before_wrap();
    let hero_id = ui.id().with("hero_vice_postcard");
    let prev_height = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(hero_id).unwrap_or(148.0));

    // Paint iconic 1980s Vice City sunset postcard backdrop (sun disc, palms, calm ocean)
    let bg_rect = Rect::from_min_size(outer_rect.min, Vec2::new(ui.available_width(), prev_height));
    if ui.is_rect_visible(bg_rect) {
        theme::paint_leonida_loading_backdrop(ui.painter(), bg_rect, 4.0, time_secs);
    }

    let can_play = matches!(app.game_dir_status, GameDirStatus::Valid { .. })
        && !app.launch_snapshot.running;
    let (dir_label, dir_color) = game_dir_hero_status(&app.game_dir_status);
    let (phase_label, phase_color) = phase_badge(&app.launch_snapshot.phase);

    let hero_resp = Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Crisp 3-band Vice City sunset graphic stripe along the top edge
            let (top_bar, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 3.0), Sense::hover());
            theme::paint_sunset_ribbon(ui.painter(), top_bar);

            Frame::new()
                .inner_margin(Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;

                        // Editorial kicker line
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            ui.label(
                                RichText::new("VICE COAST")
                                    .size(10.5)
                                    .strong()
                                    .color(theme::ACCENT_AMBER),
                            );
                            ui.label(RichText::new("•").size(10.5).color(theme::TEXT_DIM));
                            ui.label(
                                RichText::new(app.profile.label().to_ascii_uppercase())
                                    .size(10.5)
                                    .strong()
                                    .color(theme::TEXT_MUTED),
                            );
                        });

                        // Bold Vice City title
                        ui.label(
                            RichText::new("Welcome to LarpCity")
                                .size(24.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );

                        // Clear game-folder & launch status line (flat editorial tags)
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            theme::status_pill(ui, dir_label, dir_color);
                            if !matches!(app.launch_snapshot.phase, LaunchPhase::Idle) {
                                theme::status_pill(ui, &phase_label, phase_color);
                            }
                        });

                        ui.add_space(4.0);

                        // Grounded PLAY / LAUNCH action row (keeps right side open for the sunset disc & palms)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let play_label = if app.launch_snapshot.running {
                                "RUNNING"
                            } else {
                                "PLAY"
                            };
                            let play_sub = if app.launch_snapshot.running {
                                Some("Game session active")
                            } else if can_play {
                                Some(app.profile.label())
                            } else {
                                Some("Select game folder")
                            };

                            let play_resp = theme::paint_play_button(
                                ui,
                                play_label,
                                play_sub,
                                app.launch_snapshot.running,
                                can_play,
                                time_secs,
                            );
                            if play_resp.clicked() && can_play {
                                app.trigger_launch();
                            }

                            if !matches!(app.game_dir_status, GameDirStatus::Valid { .. })
                                && ui
                                    .add_enabled(
                                        !app.folder_pick_busy,
                                        egui::Button::new(
                                            RichText::new(if app.folder_pick_busy {
                                                "Opening..."
                                            } else {
                                                "Select Game Folder..."
                                            })
                                            .size(13.0)
                                            .color(theme::TEXT_PRIMARY),
                                        )
                                        .fill(theme::BG_CARD)
                                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                        .corner_radius(CornerRadius::same(3)),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                            {
                                app.start_folder_pick(
                                    FolderPickTarget::GameDir,
                                    app.game_dir.clone(),
                                );
                            }
                        });
                    });
                });
        })
        .response;

    ui.ctx()
        .data_mut(|d| d.insert_temp(hero_id, hero_resp.rect.height()));
}

fn game_dir_hero_status(status: &GameDirStatus) -> (&'static str, Color32) {
    match status {
        GameDirStatus::Valid {
            has_ttdb_graphics: true,
        } => ("Game Folder Verified", theme::STATUS_OK),
        GameDirStatus::Valid {
            has_ttdb_graphics: false,
        } => ("Game Folder Ready (ttdb_graphics.ttpf missing)", theme::STATUS_WARN),
        GameDirStatus::MissingGameExe => ("Missing game_scarlett_master.exe", theme::STATUS_WARN),
        GameDirStatus::NotFound => ("Game Folder Not Found", theme::STATUS_ERR),
        GameDirStatus::Unset => ("Game Folder Not Configured", theme::STATUS_WARN),
    }
}

fn show_profile_cards(app: &mut LauncherApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("CONSOLE PROFILE")
                .size(11.0)
                .strong()
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new("Selection is saved automatically")
                    .size(11.5)
                    .color(theme::TEXT_DIM),
            );
        });
    });

    let (rule_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
    theme::paint_deco_rule(ui.painter(), rule_rect);

    let mut selected_profile = app.profile;
    ui.columns(2, |cols| {
        profile_card(
            &mut cols[0],
            ConsoleProfile::SeriesS,
            "Xbox Series S",
            "1080p  •  8-12 GB VRAM",
            "Lighter memory and streaming profile suited for 8-12 GB GPUs and fast 1080p play.",
            theme::ACCENT_PINK,
            selected_profile == ConsoleProfile::SeriesS,
            &mut selected_profile,
        );

        profile_card(
            &mut cols[1],
            ConsoleProfile::SeriesX,
            "Xbox Series X",
            "4K  •  16 GB+ VRAM",
            "Full console fidelity with higher resolution output and wider texture streaming headroom.",
            theme::ACCENT_AMBER,
            selected_profile == ConsoleProfile::SeriesX,
            &mut selected_profile,
        );
    });
    if selected_profile != app.profile {
        app.set_profile(selected_profile);
    }
}

#[allow(clippy::too_many_arguments)]
fn profile_card(
    ui: &mut Ui,
    profile: ConsoleProfile,
    title: &str,
    spec: &str,
    desc: &str,
    accent: Color32,
    selected: bool,
    active_profile: &mut ConsoleProfile,
) {
    let card_id = ui.id().with(("profile_card", profile.as_arg()));
    let prev_hovered = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(card_id).unwrap_or(false));

    let fill = if selected {
        theme::lerp_color(theme::BG_CARD, accent, 0.11)
    } else if prev_hovered {
        theme::BG_HOVER
    } else {
        theme::BG_CARD
    };
    let border_color = if selected {
        accent
    } else if prev_hovered {
        theme::with_alpha(accent, 140)
    } else {
        theme::BORDER
    };
    let border_width = if selected { 1.5 } else { 1.0_f32 };

    let resp = Frame::new()
        .fill(fill)
        .stroke(Stroke::new(border_width, border_color))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin {
            left: 16,
            right: 16,
            top: 15,
            bottom: 14,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(98.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(16.5)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if selected {
                        theme::badge_pill(ui, "SELECTED", accent);
                    } else {
                        ui.label(
                            RichText::new("Select")
                                .size(11.5)
                                .color(if prev_hovered {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::TEXT_DIM
                                }),
                        );
                    }
                });
            });

            ui.add_space(4.0);
            ui.label(
                RichText::new(spec)
                    .size(12.0)
                    .strong()
                    .color(if selected { accent } else { theme::TEXT_MUTED }),
            );

            ui.add_space(5.0);
            ui.label(RichText::new(desc).size(12.5).color(theme::TEXT_MUTED));
        })
        .response;

    // Clean solid Art Deco top accent bar when selected (zero neon outer glow)
    if selected && ui.is_rect_visible(resp.rect) {
        let top_bar = Rect::from_min_max(
            Pos2::new(resp.rect.left() + 1.0, resp.rect.top() + 1.0),
            Pos2::new(resp.rect.right() - 1.0, resp.rect.top() + 4.0),
        );
        ui.painter()
            .rect_filled(top_bar, CornerRadius::ZERO, accent);
    }

    let interact = ui.interact(resp.rect, card_id.with("click"), Sense::click());
    let hovered = interact.hovered();
    ui.ctx().data_mut(|d| d.insert_temp(card_id, hovered));

    if interact
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        *active_profile = profile;
    }
}

fn show_quick_stats(app: &mut LauncherApp, ui: &mut Ui) {
    let fps_val = app
        .options_ini
        .frame_rate
        .map(|f| format!("{f} FPS"))
        .unwrap_or_else(|| "Title Default".to_string());
    let budget_val = app
        .options_ini
        .stream_budget
        .map(|mb| format!("{mb} MB"))
        .unwrap_or_else(|| "Profile Default".to_string());
    let f10_mod = app.settings_doc.modified_count();
    let f10_val = if f10_mod == 0 {
        "All Default".to_string()
    } else {
        format!("{f10_mod} Modified")
    };
    let cache_val = if app.cache_scanning {
        "Scanning...".to_string()
    } else if let Some(stats) = &app.cache_stats {
        format!(
            "{} ({} files)",
            cache_ops::format_bytes(stats.total_bytes),
            stats.total_files
        )
    } else {
        "Unavailable".to_string()
    };

    let mut jump_to: Option<NavTab> = None;

    ui.columns(4, |cols| {
        if stat_mini_card(
            &mut cols[0],
            "FRAME RATE",
            &fps_val,
            theme::ACCENT_CYAN,
            "Open Engine & Streaming",
        ) {
            jump_to = Some(NavTab::Engine);
        }
        if stat_mini_card(
            &mut cols[1],
            "STREAM BUDGET",
            &budget_val,
            theme::ACCENT_AMBER,
            "Open Engine & Streaming",
        ) {
            jump_to = Some(NavTab::Engine);
        }
        if stat_mini_card(
            &mut cols[2],
            "GRAPHICS",
            &f10_val,
            theme::ACCENT_PINK,
            "Open Graphics & Upscaling",
        ) {
            jump_to = Some(NavTab::Graphics);
        }
        if stat_mini_card(
            &mut cols[3],
            "SHADER CACHE",
            &cache_val,
            theme::ACCENT_CORAL,
            "Open Shader Cache",
        ) {
            jump_to = Some(NavTab::Cache);
        }
    });

    if let Some(tab) = jump_to {
        app.active_tab = tab;
    }
}

fn stat_mini_card(
    ui: &mut Ui,
    label: &str,
    value: &str,
    accent: Color32,
    hover_hint: &str,
) -> bool {
    let card_id = ui.id().with(("stat_mini", label));
    let prev_hovered = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(card_id).unwrap_or(false));

    let resp = Frame::new()
        .fill(if prev_hovered {
            theme::BG_HOVER
        } else {
            theme::BG_CARD
        })
        .stroke(Stroke::new(
            1.0_f32,
            if prev_hovered {
                theme::with_alpha(accent, 150)
            } else {
                theme::BORDER
            },
        ))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin {
            left: 14,
            right: 12,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(label)
                    .size(10.5)
                    .strong()
                    .color(theme::TEXT_DIM),
            );
            ui.add_space(3.0);
            ui.label(
                RichText::new(value)
                    .size(14.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
        })
        .response;

    // Crisp solid Art Deco left accent stripe
    if ui.is_rect_visible(resp.rect) {
        let stripe = Rect::from_min_max(
            Pos2::new(resp.rect.left() + 1.0, resp.rect.top() + 1.0),
            Pos2::new(resp.rect.left() + 4.0, resp.rect.bottom() - 1.0),
        );
        ui.painter()
            .rect_filled(stripe, CornerRadius::ZERO, accent);
    }

    let interact = ui
        .interact(resp.rect, card_id.with("click"), Sense::click())
        .on_hover_text(hover_hint)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx()
        .data_mut(|d| d.insert_temp(card_id, interact.hovered()));
    interact.clicked()
}

fn show_game_dir_card(app: &mut LauncherApp, ui: &mut Ui) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::section_heading(
                    ui,
                    "Game Directory",
                    "Verifies game_scarlett_master.exe and ttdb_graphics.ttpf in your title folder.",
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let browse_label = if app.folder_pick_busy {
                    "Opening Dialog..."
                } else {
                    "Browse Folder..."
                };
                if ui
                    .add_enabled(
                        !app.folder_pick_busy,
                        egui::Button::new(
                            RichText::new(browse_label)
                                .strong()
                                .color(Color32::from_rgb(0xFF, 0xFC, 0xF7)),
                        )
                        .fill(theme::lerp_color(
                            theme::BG_CARD_INNER,
                            theme::ACCENT_PINK,
                            0.82,
                        ))
                        .stroke(Stroke::new(1.0_f32, theme::ACCENT_PINK))
                        .corner_radius(CornerRadius::same(3)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    app.start_folder_pick(FolderPickTarget::GameDir, app.game_dir.clone());
                }

                if let Some(dir) = app.game_dir.clone()
                    && dir.exists()
                    && theme::secondary_button(ui, "Open Folder").clicked()
                {
                    app.open_folder(&dir);
                }
            });
        });

        ui.add_space(10.0);

        let status_accent = match app.game_dir_status {
            GameDirStatus::Valid {
                has_ttdb_graphics: true,
            } => theme::STATUS_OK,
            GameDirStatus::Valid {
                has_ttdb_graphics: false,
            }
            | GameDirStatus::MissingGameExe
            | GameDirStatus::Unset => theme::STATUS_WARN,
            GameDirStatus::NotFound => theme::STATUS_ERR,
        };

        let inner_resp = Frame::new()
            .fill(theme::BG_CARD_INNER)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(3))
            .inner_margin(Margin {
                left: 16,
                right: 12,
                top: 10,
                bottom: 10,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let path_display = app
                    .game_dir
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| {
                        "Not configured yet — click Browse Folder to select your game dump."
                            .to_string()
                    });
                ui.label(
                    RichText::new(path_display)
                        .size(12.5)
                        .monospace()
                        .color(theme::TEXT_PRIMARY),
                );

                ui.add_space(7.0);
                ui.horizontal_wrapped(|ui| match app.game_dir_status {
                    GameDirStatus::Valid { has_ttdb_graphics } => {
                        theme::status_pill(
                            ui,
                            "game_scarlett_master.exe found",
                            theme::STATUS_OK,
                        );
                        if has_ttdb_graphics {
                            theme::status_pill(
                                ui,
                                "ttdb_graphics.ttpf found",
                                theme::STATUS_OK,
                            );
                        } else {
                            theme::status_pill(
                                ui,
                                "ttdb_graphics.ttpf missing (check dump)",
                                theme::STATUS_WARN,
                            );
                        }
                    }
                    GameDirStatus::MissingGameExe => {
                        theme::status_pill(
                            ui,
                            "Folder exists, but game_scarlett_master.exe is missing",
                            theme::STATUS_WARN,
                        );
                    }
                    GameDirStatus::NotFound => {
                        theme::status_pill(
                            ui,
                            "Configured directory does not exist on disk",
                            theme::STATUS_ERR,
                        );
                    }
                    GameDirStatus::Unset => {
                        theme::status_pill(
                            ui,
                            "Select a game folder to enable PLAY",
                            theme::STATUS_WARN,
                        );
                    }
                });
            })
            .response;

        if ui.is_rect_visible(inner_resp.rect) {
            let bar = Rect::from_min_max(
                Pos2::new(inner_resp.rect.left() + 1.0, inner_resp.rect.top() + 1.0),
                Pos2::new(inner_resp.rect.left() + 4.0, inner_resp.rect.bottom() - 1.0),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::ZERO, status_accent);
        }
    });
}

fn show_live_status_card(app: &mut LauncherApp, ui: &mut Ui) {
    let time_secs = ui.ctx().input(|i| i.time);

    if app.launch_snapshot.running {
        ui.ctx().request_repaint();
    }

    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());

        // Header bar (clean editorial title, zero pulsing cyber dots)
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Launch & Loading Monitor")
                    .size(15.5)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::secondary_button(ui, "Full Logs").clicked() {
                    app.active_tab = NavTab::Logs;
                    app.refresh_logs();
                }
                if app.launch_snapshot.last_error.is_some()
                    && theme::danger_button(ui, "View Error Diagnostics").clicked()
                {
                    app.show_error_modal = true;
                }
            });
        });

        ui.add_space(10.0);

        // Classic GTA / Vice City loading screen layout over the retro sunset backdrop
        show_vice_loading_screen(app, ui, time_secs);

        ui.add_space(10.0);

        // Console / shader output stream
        Frame::new()
            .fill(theme::BG_TERMINAL)
            .stroke(Stroke::new(
                1.0_f32,
                if app.launch_snapshot.running {
                    theme::with_alpha(theme::ACCENT_AMBER, 120)
                } else {
                    theme::BORDER_SUBTLE
                },
            ))
            .corner_radius(CornerRadius::same(3))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ScrollArea::vertical()
                    .id_salt("launch_live_log_scroll")
                    .max_height(148.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if app.launch_snapshot.recent_lines.is_empty() {
                            ui.label(
                                RichText::new(
                                    "Idle — click PLAY to start the game silently without a console window.",
                                )
                                .monospace()
                                .size(12.0)
                                .color(theme::TEXT_DIM),
                            );
                        } else {
                            for line in &app.launch_snapshot.recent_lines {
                                let lower = line.to_ascii_lowercase();
                                let col = if lower.contains("error") || lower.contains("panic") {
                                    theme::STATUS_ERR
                                } else if lower.contains("warn") {
                                    theme::STATUS_WARN
                                } else if lower.contains("shader") || lower.contains("pipeline") {
                                    theme::ACCENT_AMBER
                                } else {
                                    theme::TEXT_MUTED
                                };
                                ui.label(RichText::new(line).monospace().size(11.8).color(col));
                            }
                        }
                    });
            });
    });
}

fn show_vice_loading_screen(app: &LauncherApp, ui: &mut Ui, time_secs: f64) {
    let hud_id = ui.id().with("vice_loading_screen");
    let prev_height = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(hud_id).unwrap_or(122.0));
    let outer_rect = ui.available_rect_before_wrap();
    let bg_rect = Rect::from_min_size(outer_rect.min, Vec2::new(ui.available_width(), prev_height));

    if ui.is_rect_visible(bg_rect) {
        theme::paint_leonida_loading_backdrop(ui.painter(), bg_rect, 3.0, time_secs);
    }

    let (phase_title, phase_accent) = vice_phase_heading(&app.launch_snapshot.phase);
    let determinate = match &app.launch_snapshot.phase {
        LaunchPhase::CompilingShaders(progress) => parse_progress_fraction(progress),
        LaunchPhase::Running | LaunchPhase::FinishedOk => Some(1.0),
        LaunchPhase::Idle | LaunchPhase::Failed => Some(0.0),
        LaunchPhase::Launching | LaunchPhase::LoadingImage => None,
    };
    let progress_label = match (&app.launch_snapshot.phase, determinate) {
        (LaunchPhase::CompilingShaders(p), Some(frac)) if !p.is_empty() => {
            format!("{:.0}%  •  {p}", frac * 100.0)
        }
        (_, Some(frac)) if app.launch_snapshot.running => format!("{:.0}%", frac * 100.0),
        _ => String::new(),
    };

    let elapsed_str = format_elapsed(app.launch_snapshot.elapsed_secs);
    let tip_idx = ((time_secs / 8.0) as usize) % STARTUP_TIPS.len();
    let tip_text = STARTUP_TIPS[tip_idx];

    let resp = Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(
            1.0_f32,
            if app.launch_snapshot.running {
                theme::with_alpha(phase_accent, 155)
            } else {
                theme::BORDER
            },
        ))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;

            // Top row: bold uppercase GTA loading phase title on left, clean elapsed time on right
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(phase_title)
                        .size(16.5)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if app.launch_snapshot.running || app.launch_snapshot.elapsed_secs > 0.0 {
                        Frame::new()
                            .fill(theme::with_alpha(theme::BG_TERMINAL, 210))
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(elapsed_str)
                                        .size(11.5)
                                        .monospace()
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                            });
                    }
                    if !progress_label.is_empty() {
                        ui.label(
                            RichText::new(progress_label)
                                .size(11.5)
                                .strong()
                                .color(phase_accent),
                        );
                    }
                });
            });

            // Concise status line
            ui.label(
                RichText::new(&app.launch_snapshot.status_line)
                    .size(12.2)
                    .color(theme::TEXT_PRIMARY),
            );

            // Classic framed horizontal loading bar
            let (track_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
            if ui.is_rect_visible(track_rect) {
                let bar_prog = if app.launch_snapshot.running {
                    determinate
                } else {
                    Some(match app.launch_snapshot.phase {
                        LaunchPhase::FinishedOk => 1.0,
                        _ => 0.0,
                    })
                };
                theme::paint_loading_progress_bar(ui.painter(), track_rect, bar_prog, time_secs);
            }

            // Single understated rotating Vice City / LarpCity tip along the bottom
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new("TIP")
                        .size(10.5)
                        .strong()
                        .color(theme::ACCENT_AMBER),
                );
                ui.label(RichText::new("•").size(10.5).color(theme::TEXT_DIM));
                ui.label(
                    RichText::new(tip_text)
                        .size(11.8)
                        .color(theme::TEXT_MUTED),
                );
            });
        })
        .response;

    ui.ctx()
        .data_mut(|d| d.insert_temp(hud_id, resp.rect.height()));
}

fn vice_phase_heading(phase: &LaunchPhase) -> (&'static str, Color32) {
    match phase {
        LaunchPhase::Idle => ("READY TO LAUNCH", theme::ACCENT_CYAN),
        LaunchPhase::Launching => ("INITIALIZING RUNTIME", theme::ACCENT_AMBER),
        LaunchPhase::LoadingImage => ("LOADING CONSOLE IMAGE", theme::ACCENT_AMBER),
        LaunchPhase::CompilingShaders(_) => ("COMPILING SHADERS", theme::ACCENT_PINK),
        LaunchPhase::Running => ("IN GAME", theme::STATUS_OK),
        LaunchPhase::FinishedOk => ("SESSION COMPLETE", theme::STATUS_OK),
        LaunchPhase::Failed => ("LAUNCH FAILED", theme::STATUS_ERR),
    }
}

fn format_elapsed(secs: f32) -> String {
    let total = secs.max(0.0) as u64;
    let mins = total / 60;
    let rem = total % 60;
    format!("{mins:02}:{rem:02}")
}

fn parse_progress_fraction(text: &str) -> Option<f32> {
    if let Some(pct_idx) = text.find('%') {
        let prefix = text[..pct_idx].trim();
        let num_str = prefix
            .rsplit(|c: char| !c.is_ascii_digit() && c != '.')
            .next()?;
        if let Ok(pct) = num_str.parse::<f32>() {
            return Some((pct / 100.0).clamp(0.0, 1.0));
        }
    }
    if let Some((a, b)) = text.split_once('/') {
        let cur: f32 = a.trim().rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
        let tot: f32 = b.trim().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
        if tot > 0.0 {
            return Some((cur / tot).clamp(0.0, 1.0));
        }
    }
    None
}

fn phase_badge(phase: &LaunchPhase) -> (String, Color32) {
    match phase {
        LaunchPhase::Idle => ("Ready".to_string(), theme::ACCENT_CYAN),
        LaunchPhase::Launching => ("Launching...".to_string(), theme::ACCENT_AMBER),
        LaunchPhase::LoadingImage => ("Loading Title Image...".to_string(), theme::ACCENT_AMBER),
        LaunchPhase::CompilingShaders(progress) => (
            if progress.is_empty() {
                "Compiling Shaders...".to_string()
            } else {
                format!("Compiling Shaders ({progress})")
            },
            theme::ACCENT_PINK,
        ),
        LaunchPhase::Running => ("In Game".to_string(), theme::STATUS_OK),
        LaunchPhase::FinishedOk => ("Last Run Exited Cleanly".to_string(), theme::STATUS_OK),
        LaunchPhase::Failed => ("Last Run Failed".to_string(), theme::STATUS_ERR),
    }
}
