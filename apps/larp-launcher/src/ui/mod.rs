pub mod cache;
pub mod engine;
pub mod graphics;
pub mod launch;
pub mod logs;
pub mod updates;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2,
};
use larp_launcher::cache_ops::{self, CacheStats, ClearReport};
use larp_launcher::launcher::{
    self, ConsoleProfile, LaunchController, LaunchPhase, LaunchSnapshot,
};
use larp_launcher::options_ini::OptionsIni;
use larp_launcher::paths::{self, GameDirStatus, LarpPaths, TitleSettingsFile};
use larp_launcher::settings_ini::{SettingSection, SettingsIniDoc};
use larp_launcher::updater::{
    self, InstallSummary, PlatformTarget, ReleaseAsset, ReleaseInfo, UpdateProgress,
};

use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavTab {
    Launch,
    Graphics,
    Engine,
    Cache,
    Logs,
    Updates,
}

impl NavTab {
    pub const ALL: [NavTab; 6] = [
        NavTab::Launch,
        NavTab::Graphics,
        NavTab::Engine,
        NavTab::Cache,
        NavTab::Logs,
        NavTab::Updates,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NavTab::Launch => "Launch",
            NavTab::Graphics => "Graphics & Upscaling",
            NavTab::Engine => "Engine & Streaming",
            NavTab::Cache => "Shader Cache",
            NavTab::Logs => "Logs & Tools",
            NavTab::Updates => "Updates",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            NavTab::Launch => "Console profile, game verification, and live launch monitor",
            NavTab::Graphics => "Pre-launch F10 settings editor (data/*/settings.ini)",
            NavTab::Engine => "Frame rate cap, streaming memory budget, and startup layer options",
            NavTab::Cache => "Translated shaders, compiled pipelines, and cache maintenance",
            NavTab::Logs => "Live play logs, error diagnostics, and silent larp utilities",
            NavTab::Updates => "GitHub releases, changelogs, and safe in-place runtime updates",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogPane {
    PlayLog,
    ErrorLog,
    ToolOutput,
}

#[derive(Clone, Debug)]
pub enum FolderPickTarget {
    GameDir,
    SettingKey(String),
}

pub struct Toast {
    pub message: String,
    pub is_error: bool,
    pub created: Instant,
}

pub struct LauncherApp {
    pub paths: LarpPaths,
    pub game_dir: Option<PathBuf>,
    pub game_dir_status: GameDirStatus,
    pub profile: ConsoleProfile,
    pub skip_intro: bool,

    pub options_ini: OptionsIni,
    pub options_dirty: bool,
    pub stream_budget_draft: u32,

    pub settings_files: Vec<TitleSettingsFile>,
    pub selected_settings_idx: usize,
    pub settings_doc: SettingsIniDoc,
    saved_settings_values: HashMap<String, String>,
    pub settings_dirty: bool,

    pub active_tab: NavTab,
    pub graphics_search: String,
    pub graphics_modified_only: bool,

    pub cache_stats: Option<CacheStats>,
    pub cache_scanning: bool,
    cache_rx: Option<Receiver<CacheStats>>,

    pub cache_op_busy: bool,
    cache_op_rx: Option<Receiver<anyhow::Result<ClearReport>>>,
    pub last_cache_report: Option<ClearReport>,

    folder_pick_rx: Option<Receiver<(FolderPickTarget, anyhow::Result<Option<PathBuf>>)>>,
    pub folder_pick_busy: bool,

    pub tool_busy: Option<String>,
    tool_rx: Option<Receiver<(String, anyhow::Result<String>)>>,
    pub tool_output_title: String,
    pub tool_output_text: String,

    pub play_log_text: String,
    pub err_log_text: String,
    pub active_log_pane: LogPane,
    last_log_refresh: Instant,

    pub launch_controller: LaunchController,
    pub launch_snapshot: LaunchSnapshot,
    pub show_error_modal: bool,
    shown_error_key: Option<(i32, usize)>,
    pub show_rebuild_modal: bool,
    pub show_restart_save_modal: bool,
    pending_relaunch: bool,

    pub installed_version: Option<String>,
    pub updates_version_checking: bool,
    updates_version_rx: Option<Receiver<Option<String>>>,
    pub platform_target: PlatformTarget,
    pub updates_releases: Vec<ReleaseInfo>,
    pub updates_fetching: bool,
    pub updates_fetch_error: Option<String>,
    updates_fetch_rx: Option<Receiver<anyhow::Result<Vec<ReleaseInfo>>>>,
    pub updates_selected_assets: HashMap<String, usize>,
    pub updates_installing: bool,
    pub updates_installing_asset: Option<String>,
    pub updates_progress: Option<UpdateProgress>,
    pub updates_last_summary: Option<InstallSummary>,
    pub updates_install_error: Option<String>,
    updates_progress_rx: Option<Receiver<UpdateProgress>>,
    updates_install_rx: Option<Receiver<anyhow::Result<InstallSummary>>>,

    pub toast: Option<Toast>,
}

impl LauncherApp {
    pub fn new() -> Self {
        let paths = LarpPaths::detect();
        let game_dir = paths.read_game_dir();
        let game_dir_status = paths::validate_game_dir(game_dir.as_deref());
        let options_ini = OptionsIni::load_or_default(&paths.options_ini);
        let stream_budget_draft = options_ini.stream_budget.unwrap_or(4096).clamp(1000, 8192);

        let mut settings_files = paths.discover_settings_files();
        if settings_files.is_empty() {
            let default_path = paths.default_settings_path();
            let exists = default_path.is_file();
            settings_files.push(TitleSettingsFile {
                title_id: "default".to_string(),
                path: default_path,
                exists,
            });
        }
        let settings_doc = SettingsIniDoc::load_or_default(&settings_files[0].path);
        let saved_settings_values = snapshot_settings_values(&settings_doc);

        let launch_controller = LaunchController::new();
        let launch_snapshot = launch_controller.snapshot();
        let profile = load_profile_pref(&paths.root);

        let mut app = Self {
            paths,
            game_dir,
            game_dir_status,
            profile,
            skip_intro: false,
            options_ini,
            options_dirty: false,
            stream_budget_draft,
            settings_files,
            selected_settings_idx: 0,
            settings_doc,
            saved_settings_values,
            settings_dirty: false,
            active_tab: NavTab::Launch,
            graphics_search: String::new(),
            graphics_modified_only: false,
            cache_stats: None,
            cache_scanning: false,
            cache_rx: None,
            cache_op_busy: false,
            cache_op_rx: None,
            last_cache_report: None,
            folder_pick_rx: None,
            folder_pick_busy: false,
            tool_busy: None,
            tool_rx: None,
            tool_output_title: String::new(),
            tool_output_text: String::new(),
            play_log_text: String::new(),
            err_log_text: String::new(),
            active_log_pane: LogPane::PlayLog,
            last_log_refresh: Instant::now() - Duration::from_secs(10),
            launch_controller,
            launch_snapshot,
            show_error_modal: false,
            shown_error_key: None,
            show_rebuild_modal: false,
            show_restart_save_modal: false,
            pending_relaunch: false,
            installed_version: None,
            updates_version_checking: false,
            updates_version_rx: None,
            platform_target: updater::detect_platform_target(),
            updates_releases: Vec::new(),
            updates_fetching: false,
            updates_fetch_error: None,
            updates_fetch_rx: None,
            updates_selected_assets: HashMap::new(),
            updates_installing: false,
            updates_installing_asset: None,
            updates_progress: None,
            updates_last_summary: None,
            updates_install_error: None,
            updates_progress_rx: None,
            updates_install_rx: None,
            toast: None,
        };

        app.start_cache_scan();
        app.refresh_logs();
        app.refresh_installed_version();
        app.start_fetch_releases();
        app
    }

    pub fn active_settings_path(&self) -> PathBuf {
        self.settings_files
            .get(self.selected_settings_idx)
            .map(|f| f.path.clone())
            .unwrap_or_else(|| self.paths.default_settings_path())
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.options_dirty || self.settings_dirty
    }

    pub fn has_restart_required_changes(&self) -> bool {
        if self.options_dirty {
            return true;
        }
        if !self.settings_dirty {
            return false;
        }
        for setting in &self.settings_doc.settings {
            let prev = self
                .saved_settings_values
                .get(&setting.key)
                .map(String::as_str)
                .unwrap_or("");
            if prev != setting.current_value {
                let note_requires_restart = setting.when_note.as_deref().is_some_and(|n| {
                    let lc = n.to_ascii_lowercase();
                    lc.contains("restart") || lc.contains("next launch") || lc.contains("startup")
                });
                if note_requires_restart || setting.section == SettingSection::Layer {
                    return true;
                }
            }
        }
        false
    }

    pub fn show_toast(&mut self, message: impl Into<String>, is_error: bool) {
        self.toast = Some(Toast {
            message: message.into(),
            is_error,
            created: Instant::now(),
        });
    }

    pub fn select_settings_file(&mut self, idx: usize) {
        if idx >= self.settings_files.len() || idx == self.selected_settings_idx {
            return;
        }
        self.selected_settings_idx = idx;
        let path = self.active_settings_path();
        self.settings_doc = SettingsIniDoc::load_or_default(&path);
        self.saved_settings_values = snapshot_settings_values(&self.settings_doc);
        self.settings_dirty = false;
        self.start_cache_scan();
    }

    pub fn save_all_changes(&mut self) -> bool {
        let mut saved_parts: Vec<&'static str> = Vec::new();
        if self.options_dirty {
            match self.options_ini.save(&self.paths.options_ini) {
                Ok(()) => {
                    self.options_dirty = false;
                    self.options_ini.source_exists = true;
                    saved_parts.push("options.ini");
                }
                Err(err) => {
                    self.show_toast(format!("Failed to save options.ini: {err}"), true);
                    return false;
                }
            }
        }

        if self.settings_dirty {
            let path = self.active_settings_path();
            match self.settings_doc.save(&path) {
                Ok(()) => {
                    self.settings_dirty = false;
                    self.settings_doc.source_exists = true;
                    self.saved_settings_values = snapshot_settings_values(&self.settings_doc);
                    if let Some(entry) = self.settings_files.get_mut(self.selected_settings_idx) {
                        entry.exists = true;
                    }
                    saved_parts.push("settings.ini");
                    self.start_cache_scan();
                }
                Err(err) => {
                    self.show_toast(format!("Failed to save settings.ini: {err}"), true);
                    return false;
                }
            }
        }

        if !saved_parts.is_empty() {
            self.show_toast(format!("Saved {}", saved_parts.join(" & ")), false);
        }
        true
    }

    pub fn discard_all_changes(&mut self) {
        if self.options_dirty {
            self.options_ini = OptionsIni::load_or_default(&self.paths.options_ini);
            self.stream_budget_draft = self
                .options_ini
                .stream_budget
                .unwrap_or(4096)
                .clamp(1000, 8192);
            self.options_dirty = false;
        }
        if self.settings_dirty {
            let path = self.active_settings_path();
            self.settings_doc = SettingsIniDoc::load_or_default(&path);
            self.saved_settings_values = snapshot_settings_values(&self.settings_doc);
            self.settings_dirty = false;
        }
        self.show_toast("Discarded unsaved changes", false);
    }

    pub fn start_cache_scan(&mut self) {
        let cache_dir = self.paths.cache_dir.clone();
        let custom_dir = self.settings_doc.pipeline_cache_dir();
        let (tx, rx) = mpsc::channel();
        self.cache_scanning = true;
        self.cache_rx = Some(rx);
        std::thread::spawn(move || {
            let stats = cache_ops::scan_cache_stats(&cache_dir, custom_dir.as_deref());
            let _ = tx.send(stats);
        });
    }

    pub fn start_clear_pipeline_history(&mut self) {
        if self.cache_op_busy {
            return;
        }
        let root = self.paths.root.clone();
        let cache_dir = self.paths.cache_dir.clone();
        let data_dir = self.paths.data_dir.clone();
        let custom_dir = self.settings_doc.pipeline_cache_dir();
        let (tx, rx) = mpsc::channel();
        self.cache_op_busy = true;
        self.cache_op_rx = Some(rx);
        std::thread::spawn(move || {
            let res = cache_ops::clear_pipeline_history_only(
                &root,
                &cache_dir,
                &data_dir,
                custom_dir.as_deref(),
            );
            let _ = tx.send(res);
        });
    }

    pub fn start_rebuild_all_shaders(&mut self) {
        if self.cache_op_busy {
            return;
        }
        let root = self.paths.root.clone();
        let cache_dir = self.paths.cache_dir.clone();
        let data_dir = self.paths.data_dir.clone();
        let custom_dir = self.settings_doc.pipeline_cache_dir();
        let (tx, rx) = mpsc::channel();
        self.cache_op_busy = true;
        self.cache_op_rx = Some(rx);
        std::thread::spawn(move || {
            let res = cache_ops::rebuild_all_shaders(
                &root,
                &cache_dir,
                &data_dir,
                custom_dir.as_deref(),
            );
            let _ = tx.send(res);
        });
    }

    pub fn start_folder_pick(&mut self, target: FolderPickTarget, initial: Option<PathBuf>) {
        if self.folder_pick_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.folder_pick_busy = true;
        self.folder_pick_rx = Some(rx);
        std::thread::spawn(move || {
            let res = launcher::pick_game_folder(initial.as_deref());
            let _ = tx.send((target, res));
        });
    }

    pub fn start_tool(&mut self, label: impl Into<String>, args: Vec<String>) {
        if self.tool_busy.is_some() {
            return;
        }
        let title = label.into();
        let larp_exe = self.paths.larp_exe.clone();
        let root = self.paths.root.clone();
        let (tx, rx) = mpsc::channel();
        self.tool_busy = Some(title.clone());
        self.tool_rx = Some(rx);
        std::thread::spawn(move || {
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let res = launcher::run_larp_tool_silent(&larp_exe, &root, &arg_refs);
            let _ = tx.send((title, res));
        });
    }

    pub fn refresh_logs(&mut self) {
        let play_log = self.paths.logs_dir.join("play.log");
        let err_log = self.paths.logs_dir.join("play.log.err");
        self.play_log_text = launcher::read_log_tail(&play_log, 300);
        self.err_log_text = launcher::read_log_tail(&err_log, 300);
        self.last_log_refresh = Instant::now();
    }

    pub fn open_folder(&mut self, dir: &Path) {
        if let Err(err) = launcher::open_in_explorer(dir) {
            self.show_toast(format!("Could not open folder: {err}"), true);
        }
    }

    pub fn set_profile(&mut self, profile: ConsoleProfile) {
        self.profile = profile;
        save_profile_pref(&self.paths.root, profile);
    }

    pub fn refresh_installed_version(&mut self) {
        if self.updates_version_checking {
            return;
        }
        let paths = self.paths.clone();
        let (tx, rx) = mpsc::channel();
        self.updates_version_checking = true;
        self.updates_version_rx = Some(rx);
        std::thread::spawn(move || {
            let ver = updater::detect_installed_version(&paths);
            let _ = tx.send(ver);
        });
    }

    pub fn start_fetch_releases(&mut self) {
        if self.updates_fetching {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.updates_fetching = true;
        self.updates_fetch_error = None;
        self.updates_fetch_rx = Some(rx);
        std::thread::spawn(move || {
            let res = updater::fetch_releases();
            let _ = tx.send(res);
        });
    }

    pub fn start_install_update(&mut self, release_tag: String, asset: ReleaseAsset) {
        if self.launch_snapshot.running {
            let msg = "Cannot install update while LarpCity (larp.exe) is running or locked. Close the game first.".to_string();
            self.updates_install_error = Some(msg.clone());
            self.show_toast(msg, true);
            return;
        }
        if self.updates_installing {
            return;
        }
        let paths = self.paths.clone();
        let asset_name = asset.name.clone();
        let (prog_tx, prog_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();

        self.updates_installing = true;
        self.updates_installing_asset = Some(asset_name);
        self.updates_progress = None;
        self.updates_last_summary = None;
        self.updates_install_error = None;
        self.updates_progress_rx = Some(prog_rx);
        self.updates_install_rx = Some(done_rx);

        std::thread::spawn(move || {
            let res = updater::install_release(&paths, &release_tag, &asset, false, |progress| {
                let _ = prog_tx.send(progress);
            });
            let _ = done_tx.send(res);
        });
    }

    pub fn trigger_launch(&mut self) {
        if self.launch_snapshot.running {
            return;
        }
        if !matches!(self.game_dir_status, GameDirStatus::Valid { .. }) {
            self.show_toast("Select a valid Game Directory containing game_scarlett_master.exe", true);
            return;
        }
        if self.has_unsaved_changes() && !self.save_all_changes() {
            return;
        }

        self.launch_controller.clear_error();
        self.shown_error_key = None;
        self.show_error_modal = false;

        match self.launch_controller.start(
            &self.paths,
            self.profile,
            self.skip_intro,
            self.options_ini.frame_rate,
            self.options_ini.stream_budget,
        ) {
            Ok(()) => {
                self.launch_snapshot = self.launch_controller.snapshot();
                self.show_toast(format!("Launching {}...", self.profile.label()), false);
            }
            Err(err) => {
                self.show_toast(format!("Launch failed to start: {err}"), true);
            }
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        // Expire transient toast after 4.5s
        if let Some(toast) = &self.toast
            && toast.created.elapsed() > Duration::from_secs_f32(4.5)
        {
            self.toast = None;
        }

        // Cache scanner
        if let Some(rx) = &self.cache_rx
            && let Ok(stats) = rx.try_recv()
        {
            self.cache_stats = Some(stats);
            self.cache_scanning = false;
            self.cache_rx = None;
        }

        // Cache clear operation
        if let Some(rx) = &self.cache_op_rx
            && let Ok(res) = rx.try_recv()
        {
            self.cache_op_busy = false;
            self.cache_op_rx = None;
            match res {
                Ok(report) => {
                    let msg = report.summary.clone();
                    self.last_cache_report = Some(report);
                    self.show_toast(msg, false);
                    self.start_cache_scan();
                }
                Err(err) => {
                    self.show_toast(format!("Cache action failed: {err}"), true);
                }
            }
        }

        // Folder picker
        if let Some(rx) = &self.folder_pick_rx
            && let Ok((target, res)) = rx.try_recv()
        {
            self.folder_pick_busy = false;
            self.folder_pick_rx = None;
            match res {
                Ok(Some(picked)) => match target {
                    FolderPickTarget::GameDir => match self.paths.write_game_dir(&picked) {
                        Ok(()) => {
                            self.game_dir = Some(picked);
                            self.game_dir_status =
                                paths::validate_game_dir(self.game_dir.as_deref());
                            if matches!(self.game_dir_status, GameDirStatus::Valid { .. }) {
                                self.show_toast("Game directory verified & saved", false);
                            } else {
                                self.show_toast(
                                    "Saved folder, but game_scarlett_master.exe was not found there",
                                    true,
                                );
                            }
                        }
                        Err(err) => {
                            self.show_toast(format!("Failed to save game_dir.txt: {err}"), true);
                        }
                    },
                    FolderPickTarget::SettingKey(key) => {
                        let value = picked.to_string_lossy().into_owned();
                        if self.settings_doc.set_value(&key, &value) {
                            self.settings_dirty = true;
                            self.show_toast(format!("Updated {key}"), false);
                        }
                    }
                },
                Ok(None) => {}
                Err(err) => {
                    self.show_toast(format!("Folder picker failed: {err}"), true);
                }
            }
        }

        // Silent larp tool execution
        if let Some(rx) = &self.tool_rx
            && let Ok((title, res)) = rx.try_recv()
        {
            self.tool_busy = None;
            self.tool_rx = None;
            match res {
                Ok(output) => {
                    self.tool_output_title = title.clone();
                    self.tool_output_text = if output.trim().is_empty() {
                        "(command completed with no output)".to_string()
                    } else {
                        output
                    };
                    self.active_log_pane = LogPane::ToolOutput;
                    self.show_toast(format!("{title} completed"), false);
                }
                Err(err) => {
                    self.tool_output_title = format!("{title} (Error)");
                    self.tool_output_text = format!("{err:#}");
                    self.active_log_pane = LogPane::ToolOutput;
                    self.show_toast(format!("{title} failed: {err}"), true);
                }
            }
        }

        // Launch controller snapshot
        let prev_running = self.launch_snapshot.running;
        self.launch_snapshot = self.launch_controller.snapshot();

        if let Some(err) = &self.launch_snapshot.last_error {
            let sig = (err.exit_code, err.error_lines.len());
            if self.shown_error_key != Some(sig) {
                self.shown_error_key = Some(sig);
                self.show_error_modal = true;
                self.refresh_logs();
            }
        }

        if prev_running && !self.launch_snapshot.running {
            self.refresh_logs();
            self.start_cache_scan();
        }

        if self.pending_relaunch && !self.launch_snapshot.running {
            self.pending_relaunch = false;
            self.trigger_launch();
        }

        if self.active_tab == NavTab::Logs
            && self.launch_snapshot.running
            && self.last_log_refresh.elapsed() > Duration::from_secs(2)
        {
            self.refresh_logs();
        }

        // Updater: installed version check
        if let Some(rx) = &self.updates_version_rx
            && let Ok(ver) = rx.try_recv()
        {
            self.installed_version = ver;
            self.updates_version_checking = false;
            self.updates_version_rx = None;
        }

        // Updater: GitHub releases fetch
        if let Some(rx) = &self.updates_fetch_rx
            && let Ok(res) = rx.try_recv()
        {
            self.updates_fetching = false;
            self.updates_fetch_rx = None;
            match res {
                Ok(releases) => {
                    for rel in &releases {
                        if let Some(rec_idx) =
                            updater::recommend_asset(&rel.assets, self.platform_target)
                        {
                            self.updates_selected_assets
                                .entry(rel.tag_name.clone())
                                .or_insert(rec_idx);
                        }
                    }
                    self.updates_releases = releases;
                    self.updates_fetch_error = None;
                }
                Err(err) => {
                    let msg = format!("{err:#}");
                    self.updates_fetch_error = Some(msg.clone());
                    if self.active_tab == NavTab::Updates {
                        self.show_toast(format!("Failed to fetch releases: {err}"), true);
                    }
                }
            }
        }

        // Updater: download / extract progress
        if let Some(rx) = &self.updates_progress_rx {
            while let Ok(progress) = rx.try_recv() {
                self.updates_progress = Some(progress);
            }
        }

        // Updater: install completion
        if let Some(rx) = &self.updates_install_rx
            && let Ok(res) = rx.try_recv()
        {
            self.updates_installing = false;
            self.updates_installing_asset = None;
            self.updates_progress_rx = None;
            self.updates_install_rx = None;
            match res {
                Ok(summary) => {
                    let msg = format!(
                        "Update installed ({} files updated, {} protected)",
                        summary.files_written, summary.files_skipped_protected
                    );
                    self.updates_last_summary = Some(summary);
                    self.updates_install_error = None;
                    self.show_toast(msg, false);
                    self.refresh_installed_version();
                }
                Err(err) => {
                    let msg = format!("{err:#}");
                    self.updates_install_error = Some(msg.clone());
                    self.show_toast(format!("Update failed: {msg}"), true);
                }
            }
        }

        if self.launch_snapshot.running
            || self.pending_relaunch
            || self.cache_scanning
            || self.cache_op_busy
            || self.folder_pick_busy
            || self.tool_busy.is_some()
            || self.updates_fetching
            || self.updates_installing
            || self.updates_version_checking
        {
            ctx.request_repaint_after(Duration::from_millis(90));
        } else if self.toast.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn show_top_header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_header")
            .frame(Frame::new().fill(theme::BG_SIDEBAR))
            .show(ctx, |ui| {
                // Crisp 3-band Vice City sunset stripe across the top edge
                let (ribbon_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 3.0),
                    Sense::hover(),
                );
                theme::paint_sunset_ribbon(ui.painter(), ribbon_rect);

                // Clean matte editorial header
                let header_resp = Frame::new()
                    .fill(theme::BG_SIDEBAR)
                    .inner_margin(Margin::symmetric(20, 12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(
                                    RichText::new(self.active_tab.label())
                                        .size(19.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.label(
                                    RichText::new(self.active_tab.subtitle())
                                        .size(12.0)
                                        .color(theme::TEXT_MUTED),
                                );
                            });

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if self.has_unsaved_changes() {
                                    if theme::accent_button(ui, "Save Changes", theme::ACCENT_PINK)
                                        .clicked()
                                    {
                                        if self.launch_snapshot.running
                                            && self.has_restart_required_changes()
                                        {
                                            self.show_restart_save_modal = true;
                                        } else {
                                            self.save_all_changes();
                                        }
                                    }
                                    if theme::secondary_button(ui, "Discard").clicked() {
                                        self.discard_all_changes();
                                    }
                                    theme::status_pill(ui, "Unsaved changes", theme::STATUS_WARN);
                                } else if let Some(toast) = &self.toast {
                                    let col = if toast.is_error {
                                        theme::STATUS_ERR
                                    } else {
                                        theme::STATUS_OK
                                    };
                                    theme::status_pill(ui, &toast.message, col);
                                }
                            });
                        });
                    });

                // Grounded classic loading bar strip while launching / compiling / running
                if self.launch_snapshot.running {
                    let time = ctx.input(|i| i.time);
                    self.show_loading_progress_strip(ui, time);
                } else {
                    // Clean 1px warm Art Deco bottom rule
                    let y = header_resp.response.rect.bottom();
                    let rule_rect = Rect::from_min_max(
                        Pos2::new(header_resp.response.rect.left(), y - 1.0),
                        Pos2::new(header_resp.response.rect.right(), y),
                    );
                    theme::paint_deco_rule(ui.painter(), rule_rect);
                }
            });
    }

    fn show_loading_progress_strip(&self, ui: &mut Ui, time_secs: f64) {
        let strip_h = 32.0;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), strip_h), Sense::hover());

        if !ui.is_rect_visible(rect) {
            return;
        }

        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::ZERO, theme::BG_CARD);
        painter.line_segment(
            [Pos2::new(rect.left(), rect.top()), Pos2::new(rect.right(), rect.top())],
            Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
        );

        // Grounded rectangular loading bar along the lower edge of the strip
        let track_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 20.0, rect.bottom() - 8.0),
            Pos2::new(rect.right() - 20.0, rect.bottom() - 3.0),
        );
        let progress = match &self.launch_snapshot.phase {
            LaunchPhase::Launching => None,
            LaunchPhase::LoadingImage => Some(0.35),
            LaunchPhase::CompilingShaders(p) => parse_shader_progress(p),
            LaunchPhase::Running => Some(1.0),
            _ => None,
        };
        theme::paint_loading_progress_bar(painter, track_rect, progress, time_secs);

        // Flat square phase marker + clean uppercase status text (no pulsing radar dot)
        let phase_color = match &self.launch_snapshot.phase {
            LaunchPhase::Running => theme::STATUS_OK,
            LaunchPhase::CompilingShaders(_) => theme::ACCENT_PINK,
            _ => theme::ACCENT_AMBER,
        };
        let text_y = rect.top() + 12.0;
        let marker_rect = Rect::from_center_size(Pos2::new(rect.left() + 23.0, text_y), Vec2::splat(5.0));
        painter.rect_filled(marker_rect, CornerRadius::ZERO, phase_color);

        let phase_label = match &self.launch_snapshot.phase {
            LaunchPhase::Launching => "LAUNCHING TITLE".to_string(),
            LaunchPhase::LoadingImage => "LOADING CONSOLE IMAGE".to_string(),
            LaunchPhase::CompilingShaders(p) if !p.is_empty() => {
                format!("COMPILING SHADERS · {p}")
            }
            LaunchPhase::CompilingShaders(_) => "COMPILING SHADERS".to_string(),
            LaunchPhase::Running => "IN GAME · RUNNING".to_string(),
            _ => "ACTIVE".to_string(),
        };

        painter.text(
            Pos2::new(rect.left() + 34.0, text_y),
            Align2::LEFT_CENTER,
            phase_label,
            egui::FontId::new(11.0, egui::FontFamily::Proportional),
            phase_color,
        );

        let status_summary = truncate_middle(&self.launch_snapshot.status_line, 68);
        painter.text(
            Pos2::new(rect.center().x, text_y),
            Align2::CENTER_CENTER,
            status_summary,
            egui::FontId::new(11.2, egui::FontFamily::Monospace),
            theme::TEXT_MUTED,
        );

        painter.text(
            Pos2::new(rect.right() - 20.0, text_y),
            Align2::RIGHT_CENTER,
            format!("{:.1}s", self.launch_snapshot.elapsed_secs),
            egui::FontId::new(11.2, egui::FontFamily::Monospace),
            theme::ACCENT_AMBER,
        );

        painter.line_segment(
            [Pos2::new(rect.left(), rect.bottom()), Pos2::new(rect.right(), rect.bottom())],
            Stroke::new(1.0_f32, theme::BORDER),
        );
    }

    fn show_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav_sidebar")
            .exact_width(220.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(theme::BG_SIDEBAR)
                    .inner_margin(Margin::symmetric(14, 16)),
            )
            .show(ctx, |ui| {
                // Classic 80s Vice City title card wordmark
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(
                            RichText::new("LARP")
                                .size(23.0)
                                .strong()
                                .italics()
                                .color(theme::ACCENT_PINK),
                        );
                        ui.label(
                            RichText::new("CITY")
                                .size(23.0)
                                .strong()
                                .italics()
                                .color(theme::ACCENT_AMBER),
                        );
                    });
                    ui.label(
                        RichText::new(format!("LAUNCHER  v{}", env!("CARGO_PKG_VERSION")))
                            .size(10.0)
                            .strong()
                            .color(theme::TEXT_DIM),
                    );
                });

                ui.add_space(8.0);
                // Clean retro sunset stripe directly below title card
                let (bar_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 3.0), Sense::hover());
                theme::paint_sunset_ribbon(ui.painter(), bar_rect);

                ui.add_space(8.0);
                // Understated installed & latest GitHub release version lines (no bulky glowing pills)
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let latest_tag = self.updates_releases.first().map(|r| r.tag_name.as_str());
                    let (ver_text, ver_color) = if self.updates_version_checking {
                        ("Checking...".to_string(), theme::TEXT_MUTED)
                    } else if let Some(ver) = &self.installed_version {
                        (truncate_middle(ver, 18), theme::TEXT_PRIMARY)
                    } else {
                        ("Unknown".to_string(), theme::TEXT_DIM)
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.label(
                            RichText::new("Release:")
                                .size(11.5)
                                .color(theme::TEXT_DIM),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(ver_text)
                                    .size(11.5)
                                    .strong()
                                    .color(ver_color),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });

                    if let Some(latest) = latest_tag {
                        let up_to_date = self
                            .installed_version
                            .as_deref()
                            .is_some_and(|v| v == latest || v.contains(latest));
                        if !up_to_date {
                            ui.label(
                                RichText::new(format!("Latest: {}", truncate_middle(latest, 20)))
                                    .size(11.0)
                                    .color(theme::ACCENT_AMBER),
                            );
                        }
                    }
                });

                ui.add_space(10.0);
                let (rule_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(rule_rect, CornerRadius::ZERO, theme::BORDER_SUBTLE);
                ui.add_space(10.0);

                // Navigation items
                let f10_modified = self.settings_doc.modified_count();
                let engine_modified = usize::from(self.options_ini.frame_rate.is_some())
                    + usize::from(self.options_ini.stream_budget.is_some());
                let cache_badge = self
                    .cache_stats
                    .as_ref()
                    .map(|s| cache_ops::format_bytes(s.total_bytes));
                let has_err_log = !self.err_log_text.trim().is_empty();

                for tab in NavTab::ALL {
                    let active = self.active_tab == tab;
                    let badge = match tab {
                        NavTab::Graphics if f10_modified > 0 => {
                            Some((f10_modified.to_string(), theme::ACCENT_PINK))
                        }
                        NavTab::Engine if engine_modified > 0 => {
                            Some((engine_modified.to_string(), theme::ACCENT_AMBER))
                        }
                        NavTab::Cache => cache_badge
                            .as_ref()
                            .map(|txt| (txt.clone(), theme::TEXT_DIM)),
                        NavTab::Logs if has_err_log => {
                            Some(("ERR".to_string(), theme::STATUS_ERR))
                        }
                        NavTab::Updates if self.updates_installing => {
                            Some(("...".to_string(), theme::ACCENT_CYAN))
                        }
                        _ => None,
                    };

                    if self.nav_item(ui, tab, active, badge.as_ref()) {
                        self.active_tab = tab;
                        if tab == NavTab::Logs {
                            self.refresh_logs();
                        }
                    }
                    ui.add_space(2.0);
                }

                // Bottom summary card anchored at bottom of sidebar
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    theme::inner_card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("CACHE")
                                    .size(10.5)
                                    .strong()
                                    .color(theme::TEXT_DIM),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let txt = if self.cache_scanning {
                                    "Scanning...".to_string()
                                } else if let Some(stats) = &self.cache_stats {
                                    cache_ops::format_bytes(stats.total_bytes)
                                } else {
                                    "--".to_string()
                                };
                                ui.label(
                                    RichText::new(txt)
                                        .size(11.5)
                                        .strong()
                                        .color(theme::ACCENT_AMBER),
                                );
                            });
                        });

                        let files_txt = self
                            .cache_stats
                            .as_ref()
                            .map(|s| format!("{} files", s.total_files))
                            .unwrap_or_else(|| "Calculating...".to_string());
                        ui.label(RichText::new(files_txt).size(11.0).color(theme::TEXT_MUTED));

                        let root_display = truncate_middle(&self.paths.root.to_string_lossy(), 24);
                        ui.label(
                            RichText::new(root_display)
                                .size(10.5)
                                .monospace()
                                .color(theme::TEXT_DIM),
                        )
                        .on_hover_text(self.paths.root.to_string_lossy().to_string());
                    });
                });

                // Crisp right edge divider
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.right() + 14.0, rect.top() - 16.0),
                        Pos2::new(rect.right() + 14.0, rect.bottom() + 16.0),
                    ],
                    Stroke::new(1.0_f32, theme::BORDER),
                );
            });
    }

    fn nav_item(
        &self,
        ui: &mut Ui,
        tab: NavTab,
        active: bool,
        badge: Option<&(String, Color32)>,
    ) -> bool {
        let size = Vec2::new(ui.available_width(), 36.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let hovered = response.hovered();

        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            if active {
                painter.rect_filled(rect, CornerRadius::same(2), theme::BG_CARD);
                // Crisp 3px vertical Flamingo-Pink left accent bar
                let indicator = Rect::from_min_max(
                    Pos2::new(rect.left(), rect.top() + 3.0),
                    Pos2::new(rect.left() + 3.0, rect.bottom() - 3.0),
                );
                painter.rect_filled(indicator, CornerRadius::ZERO, theme::ACCENT_PINK);
            } else if hovered {
                painter.rect_filled(rect, CornerRadius::same(2), theme::BG_HOVER);
            }

            let label_color = if active || hovered {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_MUTED
            };
            let label_size = if active { 13.5 } else { 13.0 };
            painter.text(
                Pos2::new(rect.left() + 13.0, rect.center().y),
                Align2::LEFT_CENTER,
                tab.label(),
                egui::FontId::new(label_size, egui::FontFamily::Proportional),
                label_color,
            );

            // Subtle understated inline count/text tag on the right (no glowing bubbles)
            if let Some((badge_text, badge_color)) = badge {
                painter.text(
                    Pos2::new(rect.right() - 8.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    badge_text,
                    egui::FontId::new(11.0, egui::FontFamily::Monospace),
                    *badge_color,
                );
            }
        }

        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }

    fn show_bottom_play_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("bottom_play_bar")
            .exact_height(74.0)
            .frame(
                Frame::new()
                    .fill(theme::BG_SIDEBAR)
                    .inner_margin(Margin::symmetric(18, 12)),
            )
            .show(ctx, |ui| {
                // Top border line
                let top_y = ui.min_rect().top() - 12.0;
                ui.painter().line_segment(
                    [
                        Pos2::new(ui.min_rect().left() - 18.0, top_y),
                        Pos2::new(ui.max_rect().right() + 18.0, top_y),
                    ],
                    Stroke::new(1.0_f32, theme::BORDER),
                );

                ui.horizontal_centered(|ui| {
                    // Left: Game Directory pill + truncated path + Browse
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            let (pill_text, pill_col) = match self.game_dir_status {
                                GameDirStatus::Valid { has_ttdb_graphics: true } => {
                                    ("Game Verified", theme::STATUS_OK)
                                }
                                GameDirStatus::Valid { has_ttdb_graphics: false } => {
                                    ("Game Found (Partial)", theme::STATUS_WARN)
                                }
                                GameDirStatus::MissingGameExe => {
                                    ("Missing Game EXE", theme::STATUS_WARN)
                                }
                                GameDirStatus::NotFound => ("Folder Not Found", theme::STATUS_ERR),
                                GameDirStatus::Unset => ("Game Dir Unset", theme::STATUS_WARN),
                            };
                            theme::status_pill(ui, pill_text, pill_col);

                            let browse_label = if self.folder_pick_busy {
                                "Browsing..."
                            } else {
                                "Browse"
                            };
                            if ui
                                .add_enabled(
                                    !self.folder_pick_busy,
                                    egui::Button::new(
                                        RichText::new(browse_label)
                                            .size(11.5)
                                            .color(theme::TEXT_PRIMARY),
                                    )
                                    .fill(theme::BG_CARD_INNER)
                                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                    .corner_radius(CornerRadius::same(3)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.start_folder_pick(
                                    FolderPickTarget::GameDir,
                                    self.game_dir.clone(),
                                );
                            }
                        });

                        let full_path = self
                            .game_dir
                            .as_ref()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "No game folder configured".to_string());
                        let short_path = truncate_middle(&full_path, 36);
                        ui.label(
                            RichText::new(short_path)
                                .size(11.5)
                                .monospace()
                                .color(theme::TEXT_MUTED),
                        )
                        .on_hover_text(full_path);
                    });

                    // Right side: Profile toggle + Skip Intro + Glowing PLAY button
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let valid_dir = matches!(self.game_dir_status, GameDirStatus::Valid { .. });
                        let running = self.launch_snapshot.running;
                        let (play_label, play_sub) = if running {
                            let label = match &self.launch_snapshot.phase {
                                LaunchPhase::Launching => "LAUNCHING",
                                LaunchPhase::LoadingImage => "LOADING",
                                LaunchPhase::CompilingShaders(_) => "COMPILING",
                                LaunchPhase::Running => "RUNNING",
                                _ => "ACTIVE",
                            };
                            let sub = format!("{:.0}s elapsed", self.launch_snapshot.elapsed_secs);
                            (label, Some(sub))
                        } else {
                            ("PLAY", Some(self.profile.label().to_string()))
                        };

                        let time = ctx.input(|i| i.time);
                        let play_resp = theme::paint_play_button(
                            ui,
                            play_label,
                            play_sub.as_deref(),
                            running,
                            valid_dir && !running,
                            time,
                        );
                        if play_resp.clicked() {
                            self.trigger_launch();
                        }

                        if running {
                            ui.add_space(8.0);
                            if theme::danger_button(ui, "Stop").clicked() {
                                self.launch_controller.stop();
                            }
                        }
                        if !valid_dir {
                            play_resp.on_hover_text(
                                "Select your game folder containing game_scarlett_master.exe first.",
                            );
                        }

                        ui.add_space(10.0);

                        // Skip Intro toggle pill
                        if theme::segmented_pill(
                            ui,
                            if self.skip_intro {
                                "Skip Intro: ON"
                            } else {
                                "Skip Intro: OFF"
                            },
                            self.skip_intro,
                            theme::ACCENT_AMBER,
                        )
                        .on_hover_text("Sets LARP_SKIP_INTRO=1 / -SkipIntro to skip the opening movie")
                        .clicked()
                        {
                            self.skip_intro = !self.skip_intro;
                        }

                        ui.add_space(8.0);

                        // Segmented Series S / Series X toggle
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
                                        "Series X",
                                        self.profile == ConsoleProfile::SeriesX,
                                        theme::ACCENT_CYAN,
                                    )
                                    .clicked()
                                    {
                                        self.set_profile(ConsoleProfile::SeriesX);
                                    }
                                    if theme::segmented_pill(
                                        ui,
                                        "Series S",
                                        self.profile == ConsoleProfile::SeriesS,
                                        theme::ACCENT_PINK,
                                    )
                                    .clicked()
                                    {
                                        self.set_profile(ConsoleProfile::SeriesS);
                                    }
                                });
                            });
                    });
                });
            });
    }

    fn show_modals(&mut self, ctx: &egui::Context) {
        if self.show_error_modal {
            self.show_error_diagnostics_modal(ctx);
        }
        if self.show_rebuild_modal {
            self.show_rebuild_confirmation_modal(ctx);
        }
        if self.show_restart_save_modal {
            self.show_restart_save_confirmation_modal(ctx);
        }
    }

    fn show_error_diagnostics_modal(&mut self, ctx: &egui::Context) {
        let Some(err) = self.launch_snapshot.last_error.clone() else {
            self.show_error_modal = false;
            return;
        };

        paint_modal_backdrop(ctx, "error_modal_backdrop");

        egui::Area::new(Id::new("error_diagnostics_modal"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(theme::BG_CARD)
                    .stroke(Stroke::new(1.5_f32, theme::STATUS_ERR))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(20))
                    .show(ui, |ui| {
                        ui.set_width(640.0);
                        ui.spacing_mut().item_spacing.y = 12.0;

                        // Header
                        ui.horizontal(|ui| {
                            theme::status_pill(ui, "LAUNCH FAILED", theme::STATUS_ERR);
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Game Exited Unexpectedly")
                                    .size(18.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                        });

                        // Exit code badges
                        ui.horizontal(|ui| {
                            theme::badge_pill(
                                ui,
                                &format!("Exit Code: {}", err.exit_code),
                                theme::STATUS_ERR,
                            );
                            theme::badge_pill(
                                ui,
                                &format!("Hex: {}", err.hex_code),
                                theme::ACCENT_AMBER,
                            );
                            ui.label(
                                RichText::new(err.err_log_path.to_string_lossy().to_string())
                                    .size(11.5)
                                    .monospace()
                                    .color(theme::TEXT_DIM),
                            );
                        });

                        // Diagnostic hint callout
                        if let Some(hint) = &err.hint {
                            theme::callout_frame(theme::ACCENT_AMBER).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("Diagnostic Hint")
                                        .size(12.5)
                                        .strong()
                                        .color(theme::ACCENT_AMBER),
                                );
                                ui.label(RichText::new(hint).size(13.0).color(theme::TEXT_PRIMARY));
                            });
                        }

                        // Exact error lines from logs/play.log.err
                        ui.label(
                            RichText::new("Error Output (logs/play.log.err)")
                                .size(12.5)
                                .strong()
                                .color(theme::TEXT_MUTED),
                        );

                        let mut error_body = if err.error_lines.is_empty() {
                            "(No lines captured in logs/play.log.err)".to_string()
                        } else {
                            err.error_lines.join("\n")
                        };

                        Frame::new()
                            .fill(theme::BG_TERMINAL)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ScrollArea::vertical()
                                    .id_salt("error_modal_scroll")
                                    .max_height(210.0)
                                    .show(ui, |ui| {
                                        ui.add(
                                            TextEdit::multiline(&mut error_body)
                                                .font(egui::TextStyle::Monospace)
                                                .desired_width(f32::INFINITY)
                                                .interactive(true),
                                        );
                                    });
                            });

                        // Action buttons
                        ui.horizontal(|ui| {
                            if theme::accent_button(ui, "Copy Error", theme::ACCENT_PINK).clicked()
                            {
                                let copy_payload = format!(
                                    "Exit Code: {} ({})\nHint: {}\n\n{}",
                                    err.exit_code,
                                    err.hex_code,
                                    err.hint.as_deref().unwrap_or("None"),
                                    err.error_lines.join("\n")
                                );
                                ctx.copy_text(copy_payload);
                                self.show_toast("Error diagnostics copied to clipboard", false);
                            }

                            if theme::secondary_button(ui, "Open Logs").clicked() {
                                let logs_dir = self.paths.logs_dir.clone();
                                self.open_folder(&logs_dir);
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::secondary_button(ui, "Dismiss").clicked() {
                                    self.show_error_modal = false;
                                }
                            });
                        });
                    });
            });
    }

    fn show_rebuild_confirmation_modal(&mut self, ctx: &egui::Context) {
        paint_modal_backdrop(ctx, "rebuild_modal_backdrop");

        egui::Area::new(Id::new("rebuild_shaders_modal"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(theme::BG_CARD)
                    .stroke(Stroke::new(1.5_f32, theme::ACCENT_AMBER))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_width(500.0);
                        ui.spacing_mut().item_spacing.y = 12.0;

                        ui.horizontal(|ui| {
                            theme::status_pill(ui, "CONFIRM REBUILD", theme::ACCENT_AMBER);
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Rebuild All Shaders & Pipelines?")
                                    .size(18.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                        });

                        let (size_str, files_str) = self
                            .cache_stats
                            .as_ref()
                            .map(|s| {
                                (
                                    cache_ops::format_bytes(s.total_bytes),
                                    format!("{} cached files", s.total_files),
                                )
                            })
                            .unwrap_or_else(|| ("unknown size".to_string(), "all cache files".to_string()));

                        let custom_dir = self.settings_doc.pipeline_cache_dir();
                        let (resolved_targets, custom_warning) = cache_ops::preview_rebuild_targets(
                            &self.paths.root,
                            &self.paths.cache_dir,
                            &self.paths.data_dir,
                            custom_dir.as_deref(),
                        );

                        ui.label(
                            RichText::new(format!(
                                "This will delete {size_str} ({files_str}) from the resolved target directory below. The next launch will re-translate shaders and recompile GPU pipelines."
                            ))
                            .size(13.5)
                            .color(theme::TEXT_MUTED),
                        );

                        theme::callout_frame(theme::ACCENT_AMBER).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("Resolved target path(s) to clear:")
                                    .size(12.0)
                                    .strong()
                                    .color(theme::ACCENT_AMBER),
                            );
                            for target in &resolved_targets {
                                ui.label(
                                    RichText::new(target.display().to_string())
                                        .size(12.0)
                                        .monospace()
                                        .color(theme::TEXT_PRIMARY),
                                );
                            }
                            if let Some(warn) = &custom_warning {
                                ui.label(RichText::new(warn).size(11.8).color(theme::STATUS_ERR));
                            }
                        });

                        // Explicit data/ protection guarantee
                        theme::callout_frame(theme::STATUS_OK).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                theme::badge_pill(ui, "PROTECTED", theme::STATUS_OK);
                                ui.label(
                                    RichText::new("data/ saves & settings.ini will NOT be touched")
                                        .size(13.0)
                                        .strong()
                                        .color(theme::STATUS_OK),
                                );
                            });
                            ui.label(
                                RichText::new(
                                    "Your game saves, F10 settings.ini, options.ini, and controls.ini are strictly protected and never modified by cache clearing.",
                                )
                                .size(12.0)
                                .color(theme::TEXT_MUTED),
                            );
                        });

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::danger_button(ui, "Wipe & Rebuild").clicked() {
                                    self.show_rebuild_modal = false;
                                    self.start_rebuild_all_shaders();
                                }
                                if theme::secondary_button(ui, "Cancel").clicked() {
                                    self.show_rebuild_modal = false;
                                }
                            });
                        });
                    });
            });
    }

    fn show_restart_save_confirmation_modal(&mut self, ctx: &egui::Context) {
        paint_modal_backdrop(ctx, "restart_save_modal_backdrop");

        egui::Area::new(Id::new("restart_save_modal"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(theme::BG_CARD)
                    .stroke(Stroke::new(1.5_f32, theme::ACCENT_AMBER))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_width(480.0);
                        ui.spacing_mut().item_spacing.y = 12.0;

                        ui.horizontal(|ui| {
                            theme::status_pill(ui, "RESTART REQUIRED", theme::ACCENT_AMBER);
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Restart Game to Apply Changes?")
                                    .size(18.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                        });

                        ui.label(
                            RichText::new(
                                "One or more modified settings require a restart. Clicking Save & Restart Game will save your changes and automatically restart the game.",
                            )
                            .size(13.5)
                            .color(theme::TEXT_MUTED),
                        );

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::accent_button(
                                    ui,
                                    "Save & Restart Game",
                                    theme::ACCENT_PINK,
                                )
                                .clicked()
                                {
                                    self.show_restart_save_modal = false;
                                    if self.save_all_changes() {
                                        self.pending_relaunch = true;
                                        self.launch_controller.stop();
                                        self.show_toast(
                                            "Restarting game to apply changes...",
                                            false,
                                        );
                                    }
                                }
                                if theme::secondary_button(ui, "Cancel").clicked() {
                                    self.show_restart_save_modal = false;
                                }
                            });
                        });
                    });
            });
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background(ctx);

        self.show_top_header(ctx);
        self.show_bottom_play_bar(ctx);
        self.show_sidebar(ctx);

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::BG_CANVAS)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt(("main_scroll", self.active_tab as u8))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.active_tab {
                            NavTab::Launch => launch::show(self, ui),
                            NavTab::Graphics => graphics::show(self, ui),
                            NavTab::Engine => engine::show(self, ui),
                            NavTab::Cache => cache::show(self, ui),
                            NavTab::Logs => logs::show(self, ui),
                            NavTab::Updates => updates::show(self, ui),
                        }
                        ui.add_space(12.0);
                    });
            });

        self.show_modals(ctx);
    }
}

fn paint_modal_backdrop(ctx: &egui::Context, id_name: &str) {
    let screen = ctx.screen_rect();
    egui::Area::new(Id::new(id_name))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(12, 8, 16, 205),
            );
        });
}

fn parse_shader_progress(progress: &str) -> Option<f32> {
    let trimmed = progress.trim();
    if let Some(pct_str) = trimmed.strip_suffix('%')
        && let Ok(pct) = pct_str.trim().parse::<f32>()
    {
        return Some((pct / 100.0).clamp(0.05, 0.99));
    }
    if let Some((num_s, den_s)) = trimmed.split_once('/') {
        let num: f32 = num_s.trim().parse().ok()?;
        let den: f32 = den_s.trim().parse().ok()?;
        if den > 0.0 {
            return Some((num / den).clamp(0.05, 0.99));
        }
    }
    None
}

pub fn truncate_middle(input: &str, max_chars: usize) -> String {
    let count = input.chars().count();
    if count <= max_chars || max_chars < 8 {
        return input.to_string();
    }
    let keep_head = (max_chars - 3) / 2;
    let keep_tail = max_chars - 3 - keep_head;
    let head: String = input.chars().take(keep_head).collect();
    let tail: String = input.chars().skip(count - keep_tail).collect();
    format!("{head}...{tail}")
}

fn snapshot_settings_values(doc: &SettingsIniDoc) -> HashMap<String, String> {
    doc.settings
        .iter()
        .map(|s| (s.key.clone(), s.current_value.clone()))
        .collect()
}

fn load_profile_pref(root: &Path) -> ConsoleProfile {
    let path = root.join("launcher_prefs.ini");
    let Ok(content) = std::fs::read_to_string(path) else {
        return ConsoleProfile::SeriesX;
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case("profile")
        {
            return match v.trim().to_ascii_lowercase().as_str() {
                "series-s" => ConsoleProfile::SeriesS,
                "series-x" => ConsoleProfile::SeriesX,
                _ => ConsoleProfile::SeriesX,
            };
        }
    }
    ConsoleProfile::SeriesX
}

fn save_profile_pref(root: &Path, profile: ConsoleProfile) {
    let value = match profile {
        ConsoleProfile::SeriesS => "series-s",
        ConsoleProfile::SeriesX => "series-x",
    };
    let path = root.join("launcher_prefs.ini");
    let _ = std::fs::write(path, format!("profile={value}\n"));
}
