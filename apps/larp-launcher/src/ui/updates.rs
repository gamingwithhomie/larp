use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    Ui, Vec2,
};
use larp_launcher::cache_ops;
use larp_launcher::updater::{self, PlatformTarget, ReleaseAsset, UpdateStage};

use crate::theme;
use crate::ui::LauncherApp;

pub fn show(app: &mut LauncherApp, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 14.0;

    // 1. Header status card: installed version, platform target, Refresh button
    show_status_card(app, ui);

    // 2. Active install progress / last install result / error
    if app.updates_installing
        || app.updates_last_summary.is_some()
        || app.updates_install_error.is_some()
    {
        show_install_status_card(app, ui);
    }

    // 3. GitHub Releases list
    show_releases_section(app, ui);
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

fn show_status_card(app: &mut LauncherApp, ui: &mut Ui) {
    theme::card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                theme::section_heading(
                    ui,
                    "Larp Runtime & GitHub Releases",
                    "Checks larpcity/larp releases and installs *-UPDATE.zip packages in-place.",
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let busy = app.updates_fetching || app.updates_version_checking;
                let refresh_label = if app.updates_fetching {
                    "Refreshing..."
                } else {
                    "Refresh"
                };
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(
                            RichText::new(refresh_label).color(theme::TEXT_PRIMARY),
                        )
                        .fill(theme::BG_CARD_INNER)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(CornerRadius::same(3)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    app.refresh_installed_version();
                    app.start_fetch_releases();
                }
            });
        });

        paint_divider(ui, true);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;

            let (ver_text, ver_color) = if app.updates_version_checking {
                ("Installed: Checking...".to_string(), theme::ACCENT_CYAN)
            } else if let Some(ver) = &app.installed_version {
                (format!("Installed: {ver}"), theme::STATUS_OK)
            } else {
                ("Installed: Unknown".to_string(), theme::STATUS_WARN)
            };
            theme::status_pill(ui, &ver_text, ver_color);

            if let Some(latest) = app.updates_releases.first() {
                ui.label(
                    RichText::new(format!("Latest: {}", latest.tag_name))
                        .size(12.2)
                        .strong()
                        .color(theme::ACCENT_AMBER),
                );
                ui.label(RichText::new("|").size(11.5).color(theme::BORDER));
            }

            let target_color = if app.platform_target == PlatformTarget::Unknown {
                theme::STATUS_WARN
            } else {
                theme::TEXT_MUTED
            };
            ui.label(
                RichText::new(format!("Target: {}", app.platform_target.label()))
                    .size(12.2)
                    .color(target_color),
            );
            ui.label(RichText::new("|").size(11.5).color(theme::BORDER));
            ui.label(
                RichText::new("Preserves data/, cache/, *.ini")
                    .size(12.0)
                    .color(theme::TEXT_DIM),
            );
        });

        if app.launch_snapshot.running {
            theme::callout_frame(theme::STATUS_WARN).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    theme::badge_pill(ui, "GAME RUNNING", theme::STATUS_WARN);
                    ui.label(
                        RichText::new(
                            "Stop the running game before installing an update so runtime files can be safely replaced.",
                        )
                        .size(12.5)
                        .color(theme::TEXT_PRIMARY),
                    );
                });
            });
        }
    });
}

fn show_install_status_card(app: &mut LauncherApp, ui: &mut Ui) {
    if app.updates_installing {
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;

            let asset_name = app
                .updates_installing_asset
                .as_deref()
                .unwrap_or("update package");

            let (stage_label, stage_color, detail, progress) =
                if let Some(prog) = &app.updates_progress {
                    match prog.stage {
                        UpdateStage::Downloading => {
                            let pct = prog.total_bytes.filter(|&t| t > 0).map(|t| {
                                (prog.downloaded_bytes as f32 / t as f32).clamp(0.0, 1.0)
                            });
                            let detail = match prog.total_bytes {
                                Some(total) if total > 0 => format!(
                                    "Downloaded {} / {}",
                                    cache_ops::format_bytes(prog.downloaded_bytes),
                                    cache_ops::format_bytes(total),
                                ),
                                _ => format!(
                                    "Downloaded {}",
                                    cache_ops::format_bytes(prog.downloaded_bytes),
                                ),
                            };
                            ("DOWNLOADING", theme::ACCENT_CYAN, detail, pct)
                        }
                        UpdateStage::Extracting => {
                            let pct = if prog.total_files > 0 {
                                Some(
                                    (prog.files_extracted as f32 / prog.total_files as f32)
                                        .clamp(0.0, 1.0),
                                )
                            } else {
                                None
                            };
                            let detail = if prog.current_file.is_empty() {
                                format!(
                                    "Extracting files ({}/{})",
                                    prog.files_extracted, prog.total_files
                                )
                            } else {
                                format!(
                                    "Extracting ({}/{}): {}",
                                    prog.files_extracted, prog.total_files, prog.current_file
                                )
                            };
                            ("EXTRACTING", theme::ACCENT_PINK, detail, pct)
                        }
                        _ => (
                            "INSTALLING",
                            theme::ACCENT_CYAN,
                            "Preparing update...".to_string(),
                            None,
                        ),
                    }
                } else {
                    (
                        "STARTING",
                        theme::ACCENT_CYAN,
                        "Connecting to GitHub release asset...".to_string(),
                        None,
                    )
                };

            ui.horizontal(|ui| {
                theme::status_pill(ui, stage_label, stage_color);
                ui.label(
                    RichText::new(format!("Installing {asset_name}"))
                        .size(14.0)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
            });

            let (bar_rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 10.0),
                Sense::hover(),
            );
            let time = ui.ctx().input(|i| i.time);
            theme::paint_loading_progress_bar(ui.painter(), bar_rect, progress, time);

            ui.label(
                RichText::new(detail)
                    .size(12.0)
                    .monospace()
                    .color(theme::TEXT_MUTED),
            );
        });
        return;
    }

    if let Some(err) = &app.updates_install_error {
        let is_larp_locked =
            err.contains("larp.exe") && (err.contains("running") || err.contains("locked"));
        let badge_label = if is_larp_locked {
            "LARP.EXE RUNNING"
        } else {
            "INSTALL FAILED"
        };
        theme::callout_frame(theme::STATUS_ERR).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                theme::badge_pill(ui, badge_label, theme::STATUS_ERR);
                ui.add(
                    egui::Label::new(
                        RichText::new(err)
                            .size(12.5)
                            .color(theme::TEXT_PRIMARY),
                    )
                    .wrap(),
                );
            });
        });
    }

    if let Some(summary) = &app.updates_last_summary {
        theme::callout_frame(theme::STATUS_OK).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                theme::badge_pill(ui, "UPDATE INSTALLED", theme::STATUS_OK);
                ui.label(
                    RichText::new(format!(
                        "Updated {} files ({} protected user files preserved).",
                        summary.files_written, summary.files_skipped_protected
                    ))
                    .size(13.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
                );
            });
            if summary.self_updated {
                ui.label(
                    RichText::new(
                        "LarpLauncher.exe was also updated — restart the launcher to run the new version.",
                    )
                    .size(12.0)
                    .color(theme::ACCENT_AMBER),
                );
            }
        });
    }
}

fn show_releases_section(app: &mut LauncherApp, ui: &mut Ui) {
    if app.updates_fetching && app.updates_releases.is_empty() {
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add_space(14.0);
                ui.label(
                    RichText::new("Fetching GitHub releases from larpcity/larp...")
                        .size(14.0)
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(14.0);
            });
        });
        return;
    }

    if let Some(err) = app.updates_fetch_error.clone() {
        theme::callout_frame(theme::STATUS_ERR).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                theme::badge_pill(ui, "FETCH ERROR", theme::STATUS_ERR);
                ui.label(
                    RichText::new(&err)
                        .size(12.5)
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::secondary_button(ui, "Retry").clicked() {
                        app.start_fetch_releases();
                    }
                });
            });
        });
    }

    if app.updates_releases.is_empty() {
        if app.updates_fetch_error.is_none() {
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("No releases found. Click Refresh to check GitHub again.")
                        .size(13.0)
                        .color(theme::TEXT_MUTED),
                );
            });
        }
        return;
    }

    let mut pending_install: Option<(String, ReleaseAsset)> = None;
    let game_running = app.launch_snapshot.running;
    let installing = app.updates_installing;
    let platform_target = app.platform_target;
    let installed_version = app.installed_version.clone();

    for release in &app.updates_releases {
        let recommended_idx = updater::recommend_asset(&release.assets, platform_target);
        let selected_idx: Option<usize> = app
            .updates_selected_assets
            .get(&release.tag_name)
            .copied()
            .filter(|&idx| idx < release.assets.len());

        let is_installed = installed_version
            .as_deref()
            .is_some_and(|v| v.contains(&release.tag_name));

        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;

            // Release header row
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&release.tag_name)
                        .size(16.5)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );

                if !release.name.is_empty() && release.name != release.tag_name {
                    ui.label(
                        RichText::new(&release.name)
                            .size(13.5)
                            .color(theme::TEXT_MUTED),
                    );
                }

                if release.prerelease {
                    theme::badge_pill(ui, "Pre-release", theme::ACCENT_AMBER);
                } else {
                    theme::badge_pill(ui, "Stable", theme::STATUS_OK);
                }

                if is_installed {
                    theme::badge_pill(ui, "Installed", theme::ACCENT_CYAN);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let date = format_publish_date(&release.published_at);
                    if !date.is_empty() {
                        ui.label(
                            RichText::new(date)
                                .size(12.0)
                                .monospace()
                                .color(theme::TEXT_DIM),
                        );
                    }
                });
            });

            paint_divider(ui, true);

            // Changelog summary
            let summary = format_changelog_summary(&release.body);
            if !summary.is_empty() {
                theme::inner_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(summary)
                            .size(12.2)
                            .color(theme::TEXT_MUTED),
                    );
                });
            }

            // Downloadable -UPDATE.zip assets
            if release.assets.is_empty() {
                ui.label(
                    RichText::new("No downloadable *-UPDATE.zip assets attached to this release.")
                        .size(12.0)
                        .color(theme::TEXT_DIM),
                );
            } else {
                ui.spacing_mut().item_spacing.y = 5.0;
                for (idx, asset) in release.assets.iter().enumerate() {
                    let is_recommended = recommended_idx == Some(idx);
                    let is_selected = selected_idx == Some(idx);

                    let border_col = if is_selected {
                        theme::ACCENT_PINK
                    } else {
                        theme::BORDER_SUBTLE
                    };
                    let fill_col = if is_selected {
                        theme::lerp_color(theme::BG_CARD_INNER, theme::ACCENT_PINK, 0.12)
                    } else {
                        theme::BG_CARD_INNER
                    };

                    let row_resp = Frame::new()
                        .fill(fill_col)
                        .stroke(Stroke::new(if is_selected { 1.3 } else { 1.0_f32 }, border_col))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (sq_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                let box_rect =
                                    Rect::from_center_size(sq_rect.center(), Vec2::splat(7.0));
                                if is_selected {
                                    ui.painter().rect_filled(
                                        box_rect,
                                        CornerRadius::same(1),
                                        theme::ACCENT_PINK,
                                    );
                                } else {
                                    ui.painter().rect_stroke(
                                        box_rect,
                                        CornerRadius::same(1),
                                        Stroke::new(1.0_f32, theme::TEXT_DIM),
                                        egui::StrokeKind::Inside,
                                    );
                                }

                                ui.label(
                                    RichText::new(&asset.name)
                                        .size(13.0)
                                        .monospace()
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );

                                if is_recommended {
                                    theme::badge_pill(ui, "Recommended", theme::ACCENT_CYAN);
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if asset.size > 0 {
                                        ui.label(
                                            RichText::new(cache_ops::format_bytes(asset.size))
                                                .size(12.0)
                                                .monospace()
                                                .color(theme::TEXT_MUTED),
                                        );
                                    }
                                });
                            });
                        })
                        .response
                        .interact(Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);

                    if row_resp.clicked() {
                        app.updates_selected_assets
                            .insert(release.tag_name.clone(), idx);
                    }
                }

                paint_divider(ui, false);

                // Install button row
                ui.horizontal(|ui| {
                    let chosen = selected_idx.and_then(|idx| release.assets.get(idx));
                    let can_install = !game_running && !installing && chosen.is_some();

                    let btn_label = if installing {
                        "Installing..."
                    } else if game_running {
                        "Stop Game to Install"
                    } else if chosen.is_none() {
                        "Select a Package"
                    } else {
                        "Download & Install"
                    };

                    let btn_fill = if can_install {
                        theme::lerp_color(theme::BG_CARD_INNER, theme::ACCENT_PINK, 0.84)
                    } else {
                        theme::BG_HOVER
                    };
                    let btn_stroke = if can_install {
                        theme::ACCENT_PINK
                    } else {
                        theme::BORDER
                    };
                    let btn_fg = if can_install {
                        Color32::from_rgb(0xFF, 0xFC, 0xF7)
                    } else {
                        theme::TEXT_DIM
                    };

                    let mut resp = ui.add_enabled(
                        can_install,
                        egui::Button::new(RichText::new(btn_label).strong().color(btn_fg))
                            .fill(btn_fill)
                            .stroke(Stroke::new(1.0_f32, btn_stroke))
                            .corner_radius(CornerRadius::same(3)),
                    );
                    if can_install {
                        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                    } else if game_running {
                        resp = resp.on_hover_text(
                            "Cannot install an update while the game is running.",
                        );
                    } else if !installing && chosen.is_none() {
                        resp = resp.on_hover_text(
                            "Select the *-UPDATE.zip package matching your GPU/platform first.",
                        );
                    }

                    if resp.clicked()
                        && let Some(asset) = chosen
                    {
                        pending_install = Some((release.tag_name.clone(), asset.clone()));
                    }

                    if let Some(asset) = chosen {
                        ui.label(
                            RichText::new(format!("Selected: {}", asset.name))
                                .size(11.8)
                                .monospace()
                                .color(theme::TEXT_DIM),
                        );
                    } else {
                        ui.label(
                            RichText::new("Select the matching *-UPDATE.zip package above")
                                .size(11.8)
                                .color(theme::STATUS_WARN),
                        );
                    }
                });
            }
        });
    }

    if let Some((release_tag, asset)) = pending_install {
        app.start_install_update(release_tag, asset);
    }
}

fn format_publish_date(published_at: &str) -> String {
    if let Some((date, _)) = published_at.split_once('T') {
        date.to_string()
    } else {
        published_at.trim().to_string()
    }
}

fn format_changelog_summary(body: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        lines.push(trimmed);
        if lines.len() >= 6 {
            break;
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    let total_non_empty = body.lines().filter(|l| !l.trim().is_empty()).count();
    let mut out = lines.join("\n");
    if total_non_empty > lines.len() {
        out.push_str("\n...");
    }
    out
}
