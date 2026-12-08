use std::path::Path;
use std::process::Child;
use std::time::{Duration, Instant};

use egui::{
    Align, Color32, ColorImage, CornerRadius, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke,
    TextureHandle, TextureOptions, Vec2, pos2, vec2,
};

use crate::catalog::{CatalogItem, Category, ValueSpec, build_catalog};
use crate::config::{EnvOverride, IniDoc, LauncherPrefs};
use crate::hardware::GpuInfo;
use crate::launch::{LaunchPlan, read_log_tail};
use crate::theme::{Palette, ThemeMode};

const EMBEDDED_BG: &[u8] = include_bytes!("../assets/background.jpg");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Home,
    Settings,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsCat {
    Display,
    Upscaling,
    GraphicsWater,
    RayTracing,
    MemoryProfile,
    Paths,
}

impl SettingsCat {
    const ALL: [SettingsCat; 6] = [
        SettingsCat::Display,
        SettingsCat::Upscaling,
        SettingsCat::GraphicsWater,
        SettingsCat::RayTracing,
        SettingsCat::MemoryProfile,
        SettingsCat::Paths,
    ];

    fn label(self) -> &'static str {
        match self {
            SettingsCat::Display => "DISPLAY",
            SettingsCat::Upscaling => "UPSCALING",
            SettingsCat::GraphicsWater => "GRAPHICS & WATER",
            SettingsCat::RayTracing => "RAY TRACING",
            SettingsCat::MemoryProfile => "MEMORY & PROFILE",
            SettingsCat::Paths => "PATHS",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdvFilter {
    All,
    OptionsIni,
    SettingsIni,
    CliFlags,
    EnvVars,
    ModifiedOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preset {
    Balanced12Gb,
    SeriesX,
    Custom,
}

#[derive(Clone, Copy)]
struct SettingDesc {
    id: &'static str,
    title: &'static str,
    desc: &'static str,
    default: &'static str,
    vram_note: &'static str,
}

const RES_CHOICES: &[&str] = &["default", "1280x720", "1664x936", "1920x1080", "2560x1440", "3840x2160"];
const SCALE_PAIRS: &[(&str, f32)] = &[
    ("1/2", 50.0),
    ("2/3", 66.7),
    ("3/4", 75.0),
    ("4/5", 80.0),
    ("5/6", 83.3),
    ("7/8", 87.5),
    ("9/10", 90.0),
    ("11/12", 91.7),
    ("14/15", 93.3),
    ("29/30", 96.7),
    ("1/1", 100.0),
];
const QUALITY_CHOICES: &[&str] = &["default", "low", "medium", "high", "ultra"];
const SWITCH_CHOICES: &[&str] = &["default", "off", "on"];
const UPSCALER_CHOICES: &[&str] = &["default", "off", "dlss", "fsr"];
const UPSCALER_MODES: &[&str] = &["default", "quality", "balanced", "performance", "ultra performance"];
const FG_CHOICES: &[&str] = &["default", "off", "2x", "3x", "4x"];
const FG_BACKEND_CHOICES: &[&str] = &["default", "dlss", "fsr"];
const REFLEX_CHOICES: &[&str] = &["default", "off", "on", "boost"];
const TEX_DETAIL_CHOICES: &[&str] = &["default", "full", "1 level down", "2 levels down"];

pub struct LauncherApp {
    prefs: LauncherPrefs,
    options_doc: IniDoc,
    settings_doc: IniDoc,
    catalog: Vec<CatalogItem>,
    gpu: Option<GpuInfo>,

    tab: NavTab,
    settings_cat: SettingsCat,
    selected_setting: usize,
    hovered_setting: Option<usize>,
    drawer_open: bool,
    preset: Preset,

    bg_texture: Option<TextureHandle>,
    bg_loaded_from: String,

    adv_search: String,
    adv_filter: AdvFilter,

    child: Option<Child>,
    status_msg: String,
    saved_until: Option<Instant>,
    dirty_since: Option<Instant>,
    log_open: bool,
    log_text: String,
    last_log_poll: Instant,
    copied_cmd_until: Option<Instant>,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = Vec2::ZERO;
        cc.egui_ctx.set_style(style);

        let prefs = LauncherPrefs::load_or_detect();
        let options_doc = IniDoc::load(&prefs.options_ini_path());
        let settings_doc = IniDoc::load(&prefs.settings_ini_path());
        let gpu = GpuInfo::detect();
        let preset = if prefs.console_profile == "series-s" {
            Preset::Balanced12Gb
        } else if prefs.console_profile == "series-x" {
            Preset::SeriesX
        } else {
            Preset::Custom
        };
        let mut app = Self {
            prefs,
            options_doc,
            settings_doc,
            catalog: build_catalog(),
            gpu,
            tab: NavTab::Home,
            settings_cat: SettingsCat::Display,
            selected_setting: 0,
            hovered_setting: None,
            drawer_open: true,
            preset,
            bg_texture: None,
            bg_loaded_from: String::new(),
            adv_search: String::new(),
            adv_filter: AdvFilter::All,
            child: None,
            status_msg: String::new(),
            saved_until: None,
            dirty_since: None,
            log_open: false,
            log_text: String::new(),
            last_log_poll: Instant::now(),
            copied_cmd_until: None,
        };
        app.reload_background(&cc.egui_ctx);
        app
    }

    fn reload_background(&mut self, ctx: &egui::Context) {
        let desired = self.prefs.background_path.trim().to_owned();
        if self.bg_texture.is_some() && self.bg_loaded_from == desired {
            return;
        }
        if let Some(color_img) = load_background_image(&desired, self.prefs.root_path().as_deref()) {
            let tex = ctx.load_texture("launcher_bg", color_img, TextureOptions::LINEAR);
            self.bg_texture = Some(tex);
            self.bg_loaded_from = desired;
        }
    }

    fn save_now(&mut self) {
        self.dirty_since = None;
        if let Err(e) = self.save_all() {
            self.status_msg = format!("Save error: {e}");
        } else {
            self.saved_until = Some(Instant::now() + Duration::from_millis(1500));
        }
    }

    fn mark_dirty_debounced(&mut self, released: bool) {
        if released {
            self.save_now();
        } else if self.dirty_since.is_none() {
            self.dirty_since = Some(Instant::now());
        }
    }

    fn flush_debounced(&mut self) {
        if let Some(t) = self.dirty_since
            && t.elapsed() >= Duration::from_millis(200)
        {
            self.save_now();
        }
    }

    fn save_all(&self) -> Result<(), String> {
        self.prefs.save()?;
        self.options_doc.save_atomic(&self.prefs.options_ini_path())?;
        self.settings_doc.save_atomic(&self.prefs.settings_ini_path())?;
        Ok(())
    }

    fn launch_game(&mut self, ctx: &egui::Context) {
        if self.child.is_some() {
            return;
        }
        self.save_now();
        let plan = match LaunchPlan::build(&self.prefs, &self.options_doc) {
            Ok(p) => p,
            Err(e) => {
                self.status_msg = e;
                return;
            }
        };
        match plan.spawn() {
            Ok(child) => {
                self.child = Some(child);
                self.status_msg = "Running".to_owned();
                if self.prefs.close_on_launch {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Err(e) => self.status_msg = e,
        }
    }

    fn stop_game(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
            self.status_msg = "Stopped".to_owned();
        }
    }

    fn poll_child_and_log(&mut self) {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => {
                    self.status_msg = format!("Exited ({})", status.code().unwrap_or(-1));
                    self.child = None;
                }
                Ok(None) => {}
                Err(e) => {
                    self.status_msg = format!("Error: {e}");
                    self.child = None;
                }
            }
        }
        if self.log_open && self.last_log_poll.elapsed() >= Duration::from_millis(500) {
            self.last_log_poll = Instant::now();
            self.log_text = read_log_tail(&self.prefs.play_log_path(), 32 * 1024);
        }
    }

    fn apply_preset(&mut self, preset: Preset) {
        self.preset = preset;
        match preset {
            Preset::Balanced12Gb => {
                self.prefs.console_profile = "series-s".into();
                self.options_doc.set(None, "frame_rate", "60");
                self.options_doc.set(None, "stream_budget", "default");
                self.settings_doc.set(Some("picture"), "upscaler", "dlss");
                self.settings_doc.set(Some("picture"), "upscaler_mode", "performance");
                self.settings_doc.set(Some("untested"), "water_reflection_res_x", "1024");
                self.settings_doc.set(Some("untested"), "water_reflection_res_y", "512");
                self.settings_doc.set(Some("untested"), "water_simulation_quality", "high");
                self.prefs.env_overrides.remove("LARP_NO_RT");
                self.prefs.env_overrides.insert(
                    "LARP_ALIAS_SHARE".into(),
                    EnvOverride { enabled: true, value: "1".into() },
                );
            }
            Preset::SeriesX => {
                self.prefs.console_profile = "series-x".into();
                self.options_doc.set(None, "frame_rate", "60");
                self.options_doc.set(None, "stream_budget", "default");
                self.settings_doc.set(Some("picture"), "upscaler", "dlss");
                self.settings_doc.set(Some("picture"), "upscaler_mode", "quality");
                self.prefs.env_overrides.remove("LARP_NO_RT");
            }
            Preset::Custom => {}
        }
        self.save_now();
    }
}

impl eframe::App for LauncherApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.dirty_since.is_some() {
            let _ = self.save_all();
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_child_and_log();
        self.flush_debounced();
        if self.child.is_some() || self.log_open || self.dirty_since.is_some() || self.saved_until.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        let pal = self.prefs.theme.palette();
        pal.apply(ctx);

        // Zero-gap Top Bar (100% Opaque)
        egui::TopBottomPanel::top("top_bar")
            .frame(Frame::NONE.fill(pal.surface).inner_margin(Margin::ZERO).outer_margin(Margin::ZERO))
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.set_height(44.0);
                Frame::NONE
                    .fill(pal.surface)
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            let toggle_lbl = if self.drawer_open { "‹  Menu" } else { "☰" };
                            if nav_pill_btn(ui, toggle_lbl, false, &pal).clicked() {
                                self.drawer_open = !self.drawer_open;
                            }
                            ui.add_space(12.0);
                            ui.label(RichText::new("LARP").size(14.5).strong().color(pal.text));

                            if let Some(until) = self.saved_until {
                                if Instant::now() < until {
                                    ui.add_space(12.0);
                                    ui.label(RichText::new("Saved").size(11.5).color(pal.muted));
                                } else {
                                    self.saved_until = None;
                                }
                            }
                            if !self.status_msg.is_empty() {
                                ui.add_space(12.0);
                                ui.label(RichText::new(&self.status_msg).size(11.5).color(pal.muted));
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                Frame::NONE
                                    .fill(pal.elevated)
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::same(2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 2.0;
                                            for mode in ThemeMode::ALL {
                                                let active = self.prefs.theme == mode;
                                                if nav_pill_btn(ui, mode.label(), active, &pal).clicked() {
                                                    self.prefs.theme = mode;
                                                    self.save_now();
                                                }
                                            }
                                        });
                                    });
                            });
                        });
                    });
                paint_hline(ui, pal.border);
            });

        // Zero-gap Opaque Left Sidebar
        let t = ctx.animate_bool_with_time(egui::Id::new("left_drawer_anim"), self.drawer_open, 0.18);
        let drawer_w = 56.0 + (200.0 - 56.0) * t;
        let expanded = t > 0.55;

        egui::SidePanel::left("nav_drawer")
            .exact_width(drawer_w)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.fill(pal.surface).inner_margin(Margin::ZERO).outer_margin(Margin::ZERO))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.horizontal(|ui| {
                    ui.set_min_height(rect.height());
                    ui.vertical(|ui| {
                        ui.set_width((drawer_w - 1.0).max(1.0));
                        ui.set_min_height(rect.height());
                        Frame::NONE.fill(pal.surface).inner_margin(Margin::symmetric(8, 10)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            self.nav_item(ui, "⌂", "Home", NavTab::Home, expanded, &pal);
                            self.nav_item(ui, "⚙", "Settings", NavTab::Settings, expanded, &pal);
                            self.nav_item(ui, "≡", "Advanced", NavTab::Advanced, expanded, &pal);

                            // Only show compact Play/Stop in sidebar when off Home so Home isn't duplicated.
                            if self.tab != NavTab::Home {
                                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                                    let running = self.child.is_some();
                                    let lbl = if expanded {
                                        if running { "■  Stop" } else { "▶  Play" }
                                    } else if running {
                                        "■"
                                    } else {
                                        "▶"
                                    };
                                    let btn = egui::Button::new(RichText::new(lbl).size(13.0).strong().color(pal.accent_text))
                                        .fill(pal.accent)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(ui.available_width(), 36.0));
                                    if ui.add(btn).clicked() {
                                        if running { self.stop_game(); } else { self.launch_game(ctx); }
                                    }
                                });
                            }
                        });
                    });
                    // 1px solid right hairline
                    let (line_rect, _) = ui.allocate_exact_size(vec2(1.0, rect.height()), Sense::hover());
                    ui.painter().rect_filled(line_rect, 0.0, pal.border);
                });
            });

        // Zero-gap CentralPanel
        let central_fill = if self.tab == NavTab::Home { Color32::TRANSPARENT } else { pal.surface };
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(central_fill).inner_margin(Margin::ZERO).outer_margin(Margin::ZERO))
            .show(ctx, |ui| match self.tab {
                NavTab::Home => self.ui_home(ui, ctx, &pal),
                NavTab::Settings => self.ui_settings(ui, ctx, &pal),
                NavTab::Advanced => self.ui_advanced(ui, &pal),
            });
    }
}

impl LauncherApp {
    fn nav_item(&mut self, ui: &mut egui::Ui, icon: &str, name: &str, tab: NavTab, expanded: bool, pal: &Palette) {
        let active = self.tab == tab;
        let text = if expanded { format!("{icon}   {name}") } else { icon.to_owned() };
        let fill = if active { pal.accent } else { Color32::TRANSPARENT };
        let fg = if active { pal.accent_text } else { pal.text };
        let btn = egui::Button::new(RichText::new(text).size(13.0).color(fg))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(4))
            .min_size(vec2(ui.available_width(), 36.0));
        if ui.add(btn).clicked() {
            self.tab = tab;
        }
    }

    fn ui_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pal: &Palette) {
        let avail = ui.max_rect();
        let dock_h = 88.0;
        let log_h = if self.log_open { 200.0 } else { 0.0 };
        let art_rect = Rect::from_min_max(avail.min, pos2(avail.max.x, (avail.max.y - dock_h - log_h).max(avail.min.y)));

        // Paint untouched 100% original brightness artwork ONLY inside the Home artwork viewport
        if let Some(tex) = &self.bg_texture {
            let tex_size = tex.size_vec2();
            if tex_size.x > 0.0 && tex_size.y > 0.0 && art_rect.height() > 0.0 {
                let scale = (art_rect.width() / tex_size.x).max(art_rect.height() / tex_size.y);
                let draw_w = tex_size.x * scale;
                let draw_h = tex_size.y * scale;
                let u_crop = (draw_w - art_rect.width()) / (2.0 * draw_w);
                let v_crop = (draw_h - art_rect.height()) / (2.0 * draw_h);
                let uv = Rect::from_min_max(pos2(u_crop, v_crop), pos2(1.0 - u_crop, 1.0 - v_crop));
                ui.painter().image(tex.id(), art_rect, uv, Color32::WHITE);
            }
        } else {
            ui.painter().rect_filled(art_rect, 0.0, pal.surface);
        }

        ui.vertical(|ui| {
            let (art_alloc, _) = ui.allocate_exact_size(vec2(avail.width(), art_rect.height()), Sense::hover());

            // Floating translucent frosted Play + Live Log pill slightly above the bottom dock
            let float_margin_right = 20.0;
            let float_gap_above_dock = 14.0;
            let float_w = 248.0;
            let float_h = 48.0;
            let float_rect = Rect::from_min_size(
                pos2(
                    (art_alloc.max.x - float_w - float_margin_right).max(art_alloc.min.x + 12.0),
                    (art_alloc.max.y - float_h - float_gap_above_dock).max(art_alloc.min.y + 12.0),
                ),
                vec2(float_w, float_h),
            );
            let (frost_bg, frost_border, frost_fg, frost_btn_bg, frost_btn_fg) = if pal.dark {
                (
                    Color32::from_rgba_unmultiplied(0x18, 0x1A, 0x20, 188),
                    Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 52),
                    Color32::from_rgb(0xF3, 0xF4, 0xF6),
                    Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 224),
                    Color32::from_rgb(0x12, 0x13, 0x17),
                )
            } else if self.prefs.theme == ThemeMode::Cream {
                (
                    Color32::from_rgba_unmultiplied(0xF6, 0xF1, 0xE7, 198),
                    Color32::from_rgba_unmultiplied(0x1F, 0x1D, 0x19, 46),
                    Color32::from_rgb(0x1F, 0x1D, 0x19),
                    Color32::from_rgba_unmultiplied(0x1F, 0x1D, 0x19, 224),
                    Color32::from_rgb(0xF6, 0xF1, 0xE7),
                )
            } else {
                (
                    Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 198),
                    Color32::from_rgba_unmultiplied(0x11, 0x13, 0x18, 42),
                    Color32::from_rgb(0x11, 0x13, 0x18),
                    Color32::from_rgba_unmultiplied(0x11, 0x13, 0x18, 224),
                    Color32::from_rgb(0xFF, 0xFF, 0xFF),
                )
            };

            ui.scope_builder(egui::UiBuilder::new().max_rect(float_rect), |ui| {
                Frame::NONE
                    .fill(frost_bg)
                    .stroke(Stroke::new(1.0_f32, frost_border))
                    .corner_radius(CornerRadius::same(22))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let running = self.child.is_some();
                            let play_lbl = if running { "■  Stop" } else { "▶  Play" };
                            let play_btn = egui::Button::new(RichText::new(play_lbl).size(13.5).strong().color(frost_btn_fg))
                                .fill(frost_btn_bg)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(16))
                                .min_size(vec2(132.0, 34.0));
                            if ui.add(play_btn).clicked() {
                                if running { self.stop_game(); } else { self.launch_game(ctx); }
                            }

                            let log_btn = egui::Button::new(
                                RichText::new(if self.log_open { "Hide Log" } else { "Live Log" })
                                    .size(12.0)
                                    .color(frost_fg),
                            )
                            .fill(Color32::from_rgba_unmultiplied(frost_border.r(), frost_border.g(), frost_border.b(), 28))
                            .stroke(Stroke::new(1.0_f32, frost_border))
                            .corner_radius(CornerRadius::same(16))
                            .min_size(vec2(86.0, 34.0));
                            if ui.add(log_btn).clicked() {
                                self.log_open = !self.log_open;
                                if self.log_open {
                                    self.log_text = read_log_tail(&self.prefs.play_log_path(), 32 * 1024);
                                }
                            }
                        });
                    });
            });

            if self.log_open {
                paint_hline(ui, pal.border);
                Frame::NONE
                    .fill(pal.elevated)
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        ui.set_width(avail.width() - 32.0);
                        ui.set_height(log_h - 17.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("play.log").size(11.5).strong().color(pal.text));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if nav_pill_btn(ui, "Refresh", false, pal).clicked() {
                                    self.log_text = read_log_tail(&self.prefs.play_log_path(), 32 * 1024);
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                            ui.label(RichText::new(&self.log_text).monospace().size(11.0).color(pal.muted));
                        });
                    });
            }

            // 100% Opaque Bottom Quick-Dock (unobstructed quick settings)
            paint_hline(ui, pal.border);
            Frame::NONE
                .fill(pal.surface)
                .inner_margin(Margin::symmetric(18, 12))
                .show(ui, |ui| {
                    ui.set_width(avail.width() - 36.0);
                    ui.set_height(dock_h - 25.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;

                            // Resolution quick selector
                            let mut res_val = if self.prefs.custom_res_enabled {
                                "Custom".to_owned()
                            } else {
                                self.settings_doc.get("resolution").unwrap_or_else(|| "default".into())
                            };
                            let before_res = res_val.clone();
                            ui.label(RichText::new("RES").size(11.0).color(pal.muted));
                            ui.add_space(4.0);
                            egui::ComboBox::from_id_salt("home_res")
                                .width(105.0)
                                .selected_text(&res_val)
                                .show_ui(ui, |ui| {
                                    for &r in RES_CHOICES {
                                        ui.selectable_value(&mut res_val, r.to_owned(), r);
                                    }
                                    ui.selectable_value(&mut res_val, "Custom".to_owned(), "Custom");
                                });
                            if res_val != before_res {
                                if res_val == "Custom" {
                                    self.prefs.custom_res_enabled = true;
                                } else {
                                    self.prefs.custom_res_enabled = false;
                                    self.settings_doc.set(Some("picture"), "resolution", &res_val);
                                }
                                self.save_now();
                            }

                            // Ray Tracing toggle
                            let mut rt_on = !self.env_bool("LARP_NO_RT");
                            ui.label(RichText::new("RT (DXR)").size(11.0).color(pal.muted));
                            ui.add_space(4.0);
                            if nav_pill_btn(ui, if rt_on { "On" } else { "Off" }, rt_on, pal).clicked() {
                                rt_on = !rt_on;
                                self.set_env_bool("LARP_NO_RT", !rt_on);
                                self.save_now();
                            }

                            // Upscaler + Mode
                            let cur_up = self.settings_doc.get("upscaler").unwrap_or_else(|| "dlss".into());
                            let mut next_up = cur_up.clone();
                            ui.label(RichText::new("UPSCALER").size(11.0).color(pal.muted));
                            ui.add_space(4.0);
                            egui::ComboBox::from_id_salt("home_up")
                                .width(70.0)
                                .selected_text(&next_up)
                                .show_ui(ui, |ui| {
                                    for &u in UPSCALER_CHOICES {
                                        ui.selectable_value(&mut next_up, u.to_owned(), u);
                                    }
                                });
                            if next_up != cur_up {
                                self.settings_doc.set(Some("picture"), "upscaler", &next_up);
                                self.save_now();
                            }

                            let cur_mode = self.settings_doc.get("upscaler_mode").unwrap_or_else(|| "performance".into());
                            let mut next_mode = cur_mode.clone();
                            egui::ComboBox::from_id_salt("home_up_mode")
                                .width(105.0)
                                .selected_text(&next_mode)
                                .show_ui(ui, |ui| {
                                    for &m in UPSCALER_MODES {
                                        ui.selectable_value(&mut next_mode, m.to_owned(), m);
                                    }
                                });
                            if next_mode != cur_mode {
                                self.settings_doc.set(Some("picture"), "upscaler_mode", &next_mode);
                                self.save_now();
                            }

                            // Profile / Preset
                            ui.label(RichText::new("PRESET").size(11.0).color(pal.muted));
                            ui.add_space(4.0);
                            for (p, lbl) in [
                                (Preset::Balanced12Gb, "Series S (12 GB)"),
                                (Preset::SeriesX, "Series X"),
                                (Preset::Custom, "Custom"),
                            ] {
                                if nav_pill_btn(ui, lbl, self.preset == p, pal).clicked() {
                                    self.apply_preset(p);
                                }
                            }
                        });

                        // Subtle single-line hardware pill
                        ui.horizontal(|ui| {
                            let hw = self
                                .gpu
                                .as_ref()
                                .map_or_else(|| "GPU Auto-Detect".to_owned(), GpuInfo::summary_pill);
                            ui.label(RichText::new(hw).size(11.0).color(pal.muted));
                        });
                    });
                });
        });
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pal: &Palette) {
        // Top Category Tab Bar
        Frame::NONE
            .fill(pal.surface)
            .inner_margin(Margin::symmetric(24, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for cat in SettingsCat::ALL {
                        let active = self.settings_cat == cat;
                        let btn = egui::Button::new(
                            RichText::new(cat.label())
                                .size(12.0)
                                .strong()
                                .color(if active { pal.accent_text } else { pal.muted }),
                        )
                        .fill(if active { pal.accent } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(3))
                        .min_size(vec2(0.0, 28.0));
                        if ui.add(btn).clicked() {
                            self.settings_cat = cat;
                            self.selected_setting = 0;
                            self.hovered_setting = None;
                        }
                    }
                });
            });
        paint_hline(ui, pal.border);

        let descs = settings_for_cat(self.settings_cat);
        let total = descs.len();
        if self.selected_setting >= total && total > 0 {
            self.selected_setting = 0;
        }

        let avail = ui.available_size();
        let left_w = (avail.x * 0.58).floor();
        let right_w = (avail.x - left_w - 1.0).max(200.0);

        ui.horizontal(|ui| {
            // Left Column (~58%): Flat Row List
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.set_height(avail.y);

                let list_h = (avail.y - 36.0).max(120.0);
                ui.allocate_ui_with_layout(vec2(left_w, list_h), Layout::top_down(Align::LEFT), |ui| {
                    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        self.hovered_setting = None;
                        for (idx, item) in descs.iter().enumerate() {
                            self.render_setting_row(ui, ctx, idx, item, left_w, pal);
                        }
                    });
                });

                // Bottom-left item counter
                paint_hline(ui, pal.border);
                Frame::NONE.inner_margin(Margin::symmetric(24, 8)).show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{} / {}", if total == 0 { 0 } else { self.selected_setting + 1 }, total))
                            .size(12.0)
                            .color(pal.muted),
                    );
                });
            });

            // 1px vertical hairline
            let (vline, _) = ui.allocate_exact_size(vec2(1.0, avail.y), Sense::hover());
            ui.painter().rect_filled(vline, 0.0, pal.border);

            // Right Column (~42%): Live Description Inspector
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.set_height(avail.y);
                Frame::NONE.inner_margin(Margin::same(28)).show(ui, |ui| {
                    let active_idx = self.hovered_setting.unwrap_or(self.selected_setting).min(total.saturating_sub(1));
                    if let Some(item) = descs.get(active_idx) {
                        ui.label(RichText::new(item.title).size(16.0).strong().color(pal.text));
                        ui.add_space(10.0);
                        paint_hline(ui, pal.border);
                        ui.add_space(14.0);
                        ui.label(RichText::new(item.desc).size(13.5).color(pal.text));
                        ui.add_space(16.0);
                        ui.label(RichText::new(format!("Default: {}", item.default)).size(12.5).color(pal.muted));
                        if !item.vram_note.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(format!("RTX 3060 / VRAM: {}", item.vram_note)).size(12.5).color(pal.muted));
                        }
                    }

                    ui.with_layout(Layout::bottom_up(Align::RIGHT), |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if nav_pill_btn(ui, "Restore All", false, pal).clicked() {
                                self.restore_all_settings();
                            }
                            if let Some(item) = descs.get(active_idx)
                                && nav_pill_btn(ui, "Restore Default", false, pal).clicked()
                            {
                                self.restore_single_setting(item.id);
                            }
                        });
                    });
                });
            });
        });
    }

    fn render_setting_row(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        idx: usize,
        item: &SettingDesc,
        width: f32,
        pal: &Palette,
    ) {
        let row_h = 40.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(width, row_h), Sense::click());
        let hovered = ui.rect_contains_pointer(rect);
        if hovered {
            self.hovered_setting = Some(idx);
        }
        if resp.clicked() {
            self.selected_setting = idx;
        }
        let highlighted = hovered || self.selected_setting == idx;
        let bg = if highlighted { pal.accent } else { pal.surface };
        let fg = if highlighted { pal.accent_text } else { pal.text };
        let muted = if highlighted { pal.accent_text } else { pal.muted };

        ui.painter().rect_filled(rect, 0.0, bg);
        ui.painter().line_segment([pos2(rect.min.x, rect.max.y), pos2(rect.max.x, rect.max.y)], Stroke::new(1.0_f32, pal.border));

        let inner = rect.shrink2(vec2(24.0, 6.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(item.title).size(13.0).color(fg));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.render_setting_control(ui, ctx, item.id, fg, muted);
                });
            });
        });
    }

    fn render_setting_control(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, id: &str, fg: Color32, muted: Color32) {
        match id {
            "resolution" => {
                let cur = self.settings_doc.get("resolution").unwrap_or_else(|| "default".into());
                if let Some(next) = stepper(ui, &cur, RES_CHOICES, fg, muted) {
                    self.settings_doc.set(Some("picture"), "resolution", &next);
                    self.prefs.custom_res_enabled = false;
                    self.preset = Preset::Custom;
                    self.save_now();
                }
            }
            "custom_res" => {
                let mut on = self.prefs.custom_res_enabled;
                if toggle_pill(ui, on, fg, muted).clicked() {
                    on = !on;
                    self.prefs.custom_res_enabled = on;
                    self.save_now();
                }
                if on {
                    ui.add_space(8.0);
                    let r1 = ui.add(egui::DragValue::new(&mut self.prefs.custom_height).range(360..=4320));
                    ui.label(RichText::new("×").color(muted));
                    let r2 = ui.add(egui::DragValue::new(&mut self.prefs.custom_width).range(640..=7680));
                    if r1.changed() || r2.changed() {
                        self.mark_dirty_debounced(r1.drag_stopped() || r2.drag_stopped());
                    }
                }
            }
            "scaling_mode" => {
                let cur = self.settings_doc.get("scaling_mode").unwrap_or_else(|| "1/1".into());
                let cur_pct = SCALE_PAIRS.iter().find(|(s, _)| *s == cur).map_or(100.0, |p| p.1);
                let mut pct = cur_pct;
                ui.label(RichText::new(format!("{pct:.0}% ({cur})")).size(12.0).color(fg));
                ui.add_space(8.0);
                let resp = ui.add(egui::Slider::new(&mut pct, 50.0..=100.0).show_value(false));
                if resp.changed() {
                    let nearest = SCALE_PAIRS
                        .iter()
                        .min_by(|a, b| (a.1 - pct).abs().total_cmp(&(b.1 - pct).abs()))
                        .map_or("1/1", |p| p.0);
                    self.settings_doc.set(Some("picture"), "scaling_mode", nearest);
                    self.mark_dirty_debounced(resp.drag_stopped());
                }
            }
            "fullscreen" => {
                let mut on = self.prefs.env_overrides.get("LARP_DISPLAY_MODE").is_some_and(|ov| {
                    ov.enabled && matches!(ov.value.trim().to_ascii_lowercase().as_str(), "borderless" | "fullscreen")
                });
                if toggle_pill(ui, on, fg, muted).clicked() {
                    on = !on;
                    if on {
                        self.prefs.env_overrides.insert(
                            "LARP_DISPLAY_MODE".into(),
                            EnvOverride { enabled: true, value: "borderless".into() },
                        );
                    } else {
                        self.prefs.env_overrides.remove("LARP_DISPLAY_MODE");
                    }
                    self.prefs.env_overrides.remove("LARP_FULLSCREEN");
                    self.save_now();
                }
            }
            "frame_rate" => {
                let cur = self.options_doc.get("frame_rate").unwrap_or_else(|| "60".into());
                let mut fps: u32 = cur.parse().unwrap_or(60);
                let lbl = if fps == 0 { "Unlimited".to_owned() } else { format!("{fps} fps") };
                ui.label(RichText::new(lbl).size(12.0).color(fg));
                ui.add_space(8.0);
                let resp = ui.add(egui::Slider::new(&mut fps, 30..=60).step_by(10.0).show_value(false));
                if resp.changed() {
                    let snapped = if fps <= 35 { "30" } else if fps <= 50 { "40" } else { "60" };
                    self.options_doc.set(None, "frame_rate", snapped);
                    self.settings_doc.set(Some("picture"), "frame_rate", snapped);
                    self.mark_dirty_debounced(resp.drag_stopped());
                }
            }
            "upscaler" => self.ini_stepper(ui, Some("picture"), "upscaler", UPSCALER_CHOICES, fg, muted),
            "upscaler_mode" => self.ini_stepper(ui, Some("picture"), "upscaler_mode", UPSCALER_MODES, fg, muted),
            "upscaler_sharpening" => {
                let cur = self.settings_doc.get("upscaler_sharpening").unwrap_or_else(|| "0".into());
                let mut val: f32 = if cur == "off" || cur == "default" { 0.0 } else { cur.parse().unwrap_or(0.0) };
                ui.label(RichText::new(if val <= 0.01 { "off".into() } else { format!("{val:.1}") }).size(12.0).color(fg));
                ui.add_space(8.0);
                let resp = ui.add(egui::Slider::new(&mut val, 0.0..=1.0).step_by(0.1).show_value(false));
                if resp.changed() {
                    let s = if val <= 0.05 { "off".into() } else { format!("{val:.1}") };
                    self.settings_doc.set(Some("picture"), "upscaler_sharpening", &s);
                    self.mark_dirty_debounced(resp.drag_stopped());
                }
            }
            "frame_generation" => self.ini_stepper(ui, Some("picture"), "frame_generation", FG_CHOICES, fg, muted),
            "frame_generator" => self.ini_stepper(ui, Some("picture"), "frame_generator", FG_BACKEND_CHOICES, fg, muted),
            "reflex" => self.ini_stepper(ui, Some("picture"), "reflex", REFLEX_CHOICES, fg, muted),
            "water_simulation_quality" | "water_tessellation_quality" | "water_lighting_quality" | "directional_shadow_quality" | "global_illumination_quality" | "lighting_quality" | "volumetrics_quality" => {
                self.ini_stepper(ui, Some("untested"), id, QUALITY_CHOICES, fg, muted);
            }
            "water_reflection_ssr" => self.ini_stepper(ui, Some("untested"), "water_reflection_ssr", SWITCH_CHOICES, fg, muted),
            "water_reflection_res_x" => {
                let mut w: u32 = self.settings_doc.get("water_reflection_res_x").and_then(|s| s.parse().ok()).unwrap_or(1024);
                ui.label(RichText::new(format!("{w} px")).size(12.0).color(fg));
                ui.add_space(8.0);
                let resp = ui.add(egui::Slider::new(&mut w, 512..=2048).step_by(512.0).show_value(false));
                if resp.changed() {
                    self.settings_doc.set(Some("untested"), "water_reflection_res_x", &w.to_string());
                    self.mark_dirty_debounced(resp.drag_stopped());
                }
            }
            "water_reflection_res_y" => {
                let mut h: u32 = self.settings_doc.get("water_reflection_res_y").and_then(|s| s.parse().ok()).unwrap_or(512);
                ui.label(RichText::new(format!("{h} px")).size(12.0).color(fg));
                ui.add_space(8.0);
                let resp = ui.add(egui::Slider::new(&mut h, 256..=1024).step_by(256.0).show_value(false));
                if resp.changed() {
                    self.settings_doc.set(Some("untested"), "water_reflection_res_y", &h.to_string());
                    self.mark_dirty_debounced(resp.drag_stopped());
                }
            }
            "larp_rt" => {
                let mut on = !self.env_bool("LARP_NO_RT");
                if toggle_pill(ui, on, fg, muted).clicked() {
                    on = !on;
                    self.set_env_bool("LARP_NO_RT", !on);
                    self.save_now();
                }
            }
            "rt_positions_mb" => {
                let mut mb: u32 = self.prefs.env_overrides.get("LARP_RT_POSITIONS_MB").and_then(|e| e.value.parse().ok()).unwrap_or(512);
                ui.label(RichText::new(format!("{mb} MB")).size(12.0).color(fg));
                ui.add_space(8.0);
                let resp = ui.add(egui::Slider::new(&mut mb, 128..=2048).step_by(128.0).show_value(false));
                if resp.changed() {
                    self.prefs.env_overrides.insert("LARP_RT_POSITIONS_MB".into(), EnvOverride { enabled: mb != 512, value: mb.to_string() });
                    self.mark_dirty_debounced(resp.drag_stopped());
                }
            }
            "rt_directional_shadows" | "rt_local_shadows" => {
                self.ini_stepper(ui, Some("untested"), id, QUALITY_CHOICES, fg, muted);
            }
            "rt_lod_light_shadows" | "rt_dynamic_shadows" => {
                self.ini_stepper(ui, Some("untested"), id, SWITCH_CHOICES, fg, muted);
            }
            "console_profile" => {
                let cur = self.prefs.console_profile.clone();
                if let Some(next) = stepper(ui, &cur, &["series-s", "series-x"], fg, muted) {
                    self.prefs.console_profile = next;
                    self.preset = Preset::Custom;
                    self.save_now();
                }
            }
            "stream_budget" => {
                let cur = self.options_doc.get("stream_budget").unwrap_or_else(|| "default".into());
                let mut mb: u32 = if cur == "default" { 0 } else { cur.parse().unwrap_or(0) };
                let lbl = if mb == 0 { "default".into() } else { format!("{mb} MB") };
                ui.label(RichText::new(lbl).size(12.0).color(fg));
                ui.add_space(8.0);
                let resp = ui.add(egui::Slider::new(&mut mb, 0..=8192).step_by(256.0).show_value(false));
                if resp.changed() {
                    let val = if mb == 0 { "default".into() } else { mb.to_string() };
                    self.options_doc.set(None, "stream_budget", &val);
                    self.mark_dirty_debounced(resp.drag_stopped());
                }
            }
            "card_budget" => {
                let mut mb: u32 = self.prefs.cli_card_budget_mb.trim().parse().unwrap_or(0);
                let lbl = if mb == 0 { "auto".into() } else { format!("{mb} MB") };
                ui.label(RichText::new(lbl).size(12.0).color(fg));
                ui.add_space(8.0);
                let resp = ui.add(egui::Slider::new(&mut mb, 0..=12288).step_by(512.0).show_value(false));
                if resp.changed() {
                    self.prefs.cli_card_budget_mb = if mb == 0 { String::new() } else { mb.to_string() };
                    self.mark_dirty_debounced(resp.drag_stopped());
                }
            }
            "texture_detail" => self.ini_stepper(ui, Some("picture"), "texture_detail", TEX_DETAIL_CHOICES, fg, muted),
            "perf_overlay" => {
                let mut on = self.env_bool("LARP_PERF_OVERLAY");
                if toggle_pill(ui, on, fg, muted).clicked() {
                    on = !on;
                    self.set_env_bool("LARP_PERF_OVERLAY", on);
                    self.save_now();
                }
            }
            "skip_intro" => {
                if toggle_pill(ui, self.prefs.skip_intro, fg, muted).clicked() {
                    self.prefs.skip_intro = !self.prefs.skip_intro;
                    self.save_now();
                }
            }
            "close_on_launch" => {
                if toggle_pill(ui, self.prefs.close_on_launch, fg, muted).clicked() {
                    self.prefs.close_on_launch = !self.prefs.close_on_launch;
                    self.save_now();
                }
            }
            "path_root" => {
                if inline_path_edit(ui, &mut self.prefs.install_root, true, fg) {
                    self.save_now();
                }
            }
            "path_larp" => {
                if inline_path_edit(ui, &mut self.prefs.larp_exe, false, fg) {
                    self.save_now();
                }
            }
            "path_game" => {
                if inline_path_edit(ui, &mut self.prefs.game_exe, false, fg) {
                    self.save_now();
                }
            }
            "path_bg" => {
                if inline_path_edit(ui, &mut self.prefs.background_path, false, fg) {
                    self.reload_background(ctx);
                    self.save_now();
                }
            }
            _ => {}
        }
    }

    fn ini_stepper(&mut self, ui: &mut egui::Ui, section: Option<&str>, key: &str, choices: &[&str], fg: Color32, muted: Color32) {
        let cur = self.settings_doc.get(key).unwrap_or_else(|| "default".into());
        if let Some(next) = stepper(ui, &cur, choices, fg, muted) {
            self.settings_doc.set(section, key, &next);
            self.preset = Preset::Custom;
            self.save_now();
        }
    }

    fn restore_single_setting(&mut self, id: &str) {
        match id {
            "custom_res" => self.prefs.custom_res_enabled = false,
            "fullscreen" => {
                self.prefs.env_overrides.remove("LARP_DISPLAY_MODE");
                self.prefs.env_overrides.remove("LARP_FULLSCREEN");
            }
            "frame_rate" => {
                self.options_doc.set(None, "frame_rate", "60");
                self.settings_doc.set(Some("picture"), "frame_rate", "default");
            }
            "larp_rt" => { self.prefs.env_overrides.remove("LARP_NO_RT"); }
            "rt_positions_mb" => { self.prefs.env_overrides.remove("LARP_RT_POSITIONS_MB"); }
            "console_profile" => self.prefs.console_profile = "series-s".into(),
            "stream_budget" => self.options_doc.set(None, "stream_budget", "default"),
            "card_budget" => self.prefs.cli_card_budget_mb.clear(),
            "perf_overlay" => { self.prefs.env_overrides.remove("LARP_PERF_OVERLAY"); }
            "skip_intro" => self.prefs.skip_intro = true,
            "close_on_launch" => self.prefs.close_on_launch = false,
            "path_bg" => self.prefs.background_path.clear(),
            _ => {
                let sec = if matches!(id, "resolution" | "scaling_mode" | "upscaler" | "upscaler_mode" | "upscaler_sharpening" | "frame_generation" | "frame_generator" | "reflex" | "texture_detail") {
                    Some("picture")
                } else {
                    Some("untested")
                };
                self.settings_doc.set(sec, id, "default");
            }
        }
        self.save_now();
    }

    fn restore_all_settings(&mut self) {
        self.prefs.env_overrides.clear();
        self.prefs.custom_res_enabled = false;
        self.prefs.cli_card_budget_mb.clear();
        self.prefs.console_profile = "series-s".into();
        self.options_doc.set(None, "frame_rate", "60");
        self.options_doc.set(None, "stream_budget", "default");
        self.save_now();
    }

    fn ui_advanced(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let avail = ui.available_size();
        Frame::NONE.inner_margin(Margin::symmetric(24, 14)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("ADVANCED SETTINGS").size(16.0).strong().color(pal.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if nav_pill_btn(ui, "Copy Launch Command", false, pal).clicked()
                        && let Ok(plan) = LaunchPlan::build(&self.prefs, &self.options_doc)
                    {
                        ui.ctx().copy_text(plan.format_command_line());
                        self.copied_cmd_until = Some(Instant::now() + Duration::from_secs(2));
                    }
                    if self.copied_cmd_until.is_some_and(|t| Instant::now() < t) {
                        ui.label(RichText::new("Copied").size(11.5).color(pal.muted));
                    }
                    if nav_pill_btn(ui, "Open Config Folder", false, pal).clicked()
                        && let Some(root) = self.prefs.root_path()
                    {
                        let _ = std::process::Command::new("explorer").arg(root).spawn();
                    }
                    if nav_pill_btn(ui, "Reset All", false, pal).clicked() {
                        self.restore_all_settings();
                    }
                });
            });
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add(egui::TextEdit::singleline(&mut self.adv_search).hint_text("Search keys, flags, env vars...").desired_width(240.0));
                for (f, lbl) in [
                    (AdvFilter::All, "All"),
                    (AdvFilter::OptionsIni, "options.ini"),
                    (AdvFilter::SettingsIni, "settings.ini"),
                    (AdvFilter::CliFlags, "CLI Flags"),
                    (AdvFilter::EnvVars, "Env Vars"),
                    (AdvFilter::ModifiedOnly, "Modified Only"),
                ] {
                    if nav_pill_btn(ui, lbl, self.adv_filter == f, pal).clicked() {
                        self.adv_filter = f;
                    }
                }
            });
        });
        paint_hline(ui, pal.border);

        let q = self.adv_search.trim().to_ascii_lowercase();
        let catalog = self.catalog.clone();
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(avail.x);
            for item in &catalog {
                if !self.matches_filter(item, &q) {
                    continue;
                }
                Frame::NONE.inner_margin(Margin::symmetric(24, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        match item.category {
                            Category::EnvVars => {
                                let entry = self.prefs.env_overrides.entry(item.id.clone()).or_insert_with(|| EnvOverride {
                                    enabled: false,
                                    value: item.default_val.clone(),
                                });
                                let mut save_now = false;
                                let mut debounced = None;
                                if ui.checkbox(&mut entry.enabled, "").changed() {
                                    save_now = true;
                                }
                                ui.add_space(8.0);
                                ui.label(RichText::new(&item.id).monospace().size(12.5).strong().color(pal.text));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if nav_pill_btn(ui, "Reset", false, pal).clicked() {
                                        entry.enabled = false;
                                        entry.value = item.default_val.clone();
                                        save_now = true;
                                    }
                                    let (ch, rel) = render_value_editor(ui, &item.id, &item.spec, &mut entry.value, entry.enabled);
                                    if ch {
                                        debounced = Some(rel);
                                    }
                                });
                                if save_now {
                                    self.save_now();
                                } else if let Some(rel) = debounced {
                                    self.mark_dirty_debounced(rel);
                                }
                            }
                            Category::OptionsIni => {
                                let mut val = self.options_doc.get(&item.id).unwrap_or_else(|| item.default_val.clone());
                                ui.label(RichText::new(&item.id).monospace().size(12.5).strong().color(pal.text));
                                let before = val.clone();
                                let mut rel = false;
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if nav_pill_btn(ui, "Reset", false, pal).clicked() {
                                        val = item.default_val.clone();
                                        rel = true;
                                    }
                                    let (_, r) = render_value_editor(ui, &item.id, &item.spec, &mut val, true);
                                    rel |= r;
                                });
                                if val != before {
                                    self.options_doc.set(None, &item.id, &val);
                                    self.mark_dirty_debounced(rel);
                                }
                            }
                            Category::SettingsIni => {
                                let mut val = self.settings_doc.get(&item.id).unwrap_or_else(|| item.default_val.clone());
                                ui.label(RichText::new(&item.id).monospace().size(12.5).strong().color(pal.text));
                                let before = val.clone();
                                let mut rel = false;
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if nav_pill_btn(ui, "Reset", false, pal).clicked() {
                                        val = item.default_val.clone();
                                        rel = true;
                                    }
                                    let (_, r) = render_value_editor(ui, &item.id, &item.spec, &mut val, true);
                                    rel |= r;
                                });
                                if val != before {
                                    self.settings_doc.set(item.section, &item.id, &val);
                                    self.mark_dirty_debounced(rel);
                                }
                            }
                            Category::CliFlags => {
                                ui.label(RichText::new(&item.id).monospace().size(12.5).strong().color(pal.text));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    match item.id.as_str() {
                                        "--console" => {
                                            let cur = self.prefs.console_profile.clone();
                                            if let Some(next) = stepper(ui, &cur, &["series-s", "series-x"], pal.text, pal.muted) {
                                                self.prefs.console_profile = next;
                                                self.save_now();
                                            }
                                        }
                                        "--card-budget" => {
                                            let r = ui.add(egui::TextEdit::singleline(&mut self.prefs.cli_card_budget_mb).desired_width(140.0));
                                            if r.changed() {
                                                self.mark_dirty_debounced(r.lost_focus());
                                            }
                                        }
                                        "--strict" => {
                                            if ui.checkbox(&mut self.prefs.cli_strict, "Enable").changed() {
                                                self.save_now();
                                            }
                                        }
                                        "--unimplemented" => {
                                            let cur = self.prefs.cli_unimplemented.clone();
                                            if let Some(next) = stepper(ui, &cur, &["trap", "zero"], pal.text, pal.muted) {
                                                self.prefs.cli_unimplemented = next;
                                                self.save_now();
                                            }
                                        }
                                        "-skipToIIS" => {
                                            if ui.checkbox(&mut self.prefs.skip_intro, "Enable").changed() {
                                                self.save_now();
                                            }
                                        }
                                        _ => {
                                            ui.label(RichText::new("Linked to options.ini").size(11.5).color(pal.muted));
                                        }
                                    }
                                });
                            }
                        }
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!("{} · default: {}", item.description, item.default_val))
                            .size(11.5)
                            .color(pal.muted),
                    );
                });
                paint_hline(ui, pal.border);
            }
        });
    }

    fn matches_filter(&self, item: &CatalogItem, q: &str) -> bool {
        let cat_ok = match self.adv_filter {
            AdvFilter::All => true,
            AdvFilter::OptionsIni => item.category == Category::OptionsIni,
            AdvFilter::SettingsIni => item.category == Category::SettingsIni,
            AdvFilter::CliFlags => item.category == Category::CliFlags,
            AdvFilter::EnvVars => item.category == Category::EnvVars,
            AdvFilter::ModifiedOnly => match item.category {
                Category::EnvVars => self.prefs.env_overrides.get(&item.id).is_some_and(|e| e.enabled),
                Category::OptionsIni => self.options_doc.get(&item.id).is_some_and(|v| v != item.default_val),
                Category::SettingsIni => self.settings_doc.get(&item.id).is_some_and(|v| v != item.default_val),
                Category::CliFlags => false,
            },
        };
        if !cat_ok {
            return false;
        }
        if q.is_empty() {
            return true;
        }
        item.id.to_ascii_lowercase().contains(q) || item.description.to_ascii_lowercase().contains(q)
    }

    fn env_bool(&self, key: &str) -> bool {
        self.prefs
            .env_overrides
            .get(key)
            .is_some_and(|e| e.enabled && !e.value.trim().is_empty() && e.value.trim() != "0")
    }

    fn set_env_bool(&mut self, key: &str, on: bool) {
        self.prefs.env_overrides.insert(
            key.to_owned(),
            EnvOverride { enabled: on, value: if on { "1".into() } else { "0".into() } },
        );
    }
}

fn stepper(ui: &mut egui::Ui, current: &str, choices: &[&str], fg: Color32, muted: Color32) -> Option<String> {
    let idx = choices.iter().position(|c| c.eq_ignore_ascii_case(current)).unwrap_or(0);
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if ui.add(egui::Button::new(RichText::new("›").size(14.0).color(muted)).frame(false)).clicked() {
            out = Some(choices[(idx + 1) % choices.len()].to_owned());
        }
        ui.label(RichText::new(current).size(12.5).strong().color(fg));
        if ui.add(egui::Button::new(RichText::new("‹").size(14.0).color(muted)).frame(false)).clicked() {
            let prev = if idx == 0 { choices.len() - 1 } else { idx - 1 };
            out = Some(choices[prev].to_owned());
        }
    });
    out
}

fn toggle_pill(ui: &mut egui::Ui, on: bool, fg: Color32, muted: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(if on { "On" } else { "Off" }).size(12.5).strong().color(if on { fg } else { muted }))
            .frame(false),
    )
}

fn inline_path_edit(ui: &mut egui::Ui, val: &mut String, folder: bool, fg: Color32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if ui.add(egui::Button::new(RichText::new("Browse").size(11.5).color(fg)).frame(false)).clicked() {
            let picked = if folder { rfd::FileDialog::new().pick_folder() } else { rfd::FileDialog::new().pick_file() };
            if let Some(p) = picked {
                *val = p.display().to_string();
                changed = true;
            }
        }
        let r = ui.add(egui::TextEdit::singleline(val).desired_width(210.0));
        if r.lost_focus() {
            changed = true;
        }
    });
    changed
}

fn render_value_editor(ui: &mut egui::Ui, id: &str, spec: &ValueSpec, val: &mut String, enabled: bool) -> (bool, bool) {
    let mut changed = false;
    let mut immediate = false;
    ui.add_enabled_ui(enabled, |ui| match spec {
        ValueSpec::Bool => {
            let mut b = val.trim() == "1" || val.eq_ignore_ascii_case("true") || val.eq_ignore_ascii_case("on");
            let text = if b { "On" } else { "Off" };
            if ui.checkbox(&mut b, text).changed() {
                *val = if b { "1".into() } else { "0".into() };
                changed = true;
                immediate = true;
            }
        }
        ValueSpec::Choice(choices) => {
            let before = val.clone();
            egui::ComboBox::from_id_salt(format!("adv_{id}"))
                .selected_text(val.as_str())
                .show_ui(ui, |ui| {
                    for &c in *choices {
                        ui.selectable_value(val, c.to_owned(), c);
                    }
                });
            if *val != before {
                changed = true;
                immediate = true;
            }
        }
        ValueSpec::Text => {
            let r = ui.add(egui::TextEdit::singleline(val).desired_width(180.0));
            if r.changed() {
                changed = true;
            }
            if r.lost_focus() {
                immediate = true;
            }
        }
    });
    (changed, immediate)
}

fn nav_pill_btn(ui: &mut egui::Ui, label: &str, active: bool, pal: &Palette) -> egui::Response {
    let fill = if active { pal.accent } else { pal.elevated };
    let fg = if active { pal.accent_text } else { pal.text };
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).color(fg))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, if active { pal.accent } else { pal.border }))
            .corner_radius(CornerRadius::same(4))
            .min_size(vec2(0.0, 26.0)),
    )
}

fn paint_hline(ui: &mut egui::Ui, color: Color32) {
    let w = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, color);
}

fn settings_for_cat(cat: SettingsCat) -> &'static [SettingDesc] {
    match cat {
        SettingsCat::Display => &[
            SettingDesc { id: "resolution", title: "OUTPUT RESOLUTION", desc: "Output size the title renders at: window, back buffers, and render targets.", default: "default (title saved)", vram_note: "1920x1080 recommended on 12 GB" },
            SettingDesc { id: "custom_res", title: "CUSTOM W × H OVERRIDE", desc: "Passes LARP_RESOLUTION=WxH at launch to override the output size.", default: "Off", vram_note: "Keep <= 2560x1440 for 12 GB headroom" },
            SettingDesc { id: "scaling_mode", title: "RESOLUTION SCALE", desc: "Title internal render scale relative to output when DLSS/FSR is off.", default: "1/1 (100%)", vram_note: "Lower scale reduces RT + raster VRAM" },
            SettingDesc { id: "fullscreen", title: "BORDERLESS FULLSCREEN", desc: "Start directly in borderless fullscreen (F11 / Alt+Enter toggles anytime).", default: "Off", vram_note: "Zero extra VRAM cost" },
            SettingDesc { id: "frame_rate", title: "FRAME-RATE CAP", desc: "Target frame rate cap and simulation step limit (30 / 40 / 60 fps).", default: "60 fps", vram_note: "No VRAM impact" },
        ],
        SettingsCat::Upscaling => &[
            SettingDesc { id: "upscaler", title: "UPSCALER", desc: "Hardware upscaler backend: NVIDIA DLSS, AMD FSR, or title native.", default: "dlss", vram_note: "DLSS saves ~15–25% render target VRAM" },
            SettingDesc { id: "upscaler_mode", title: "UPSCALER MODE", desc: "Internal render scale preset for DLSS / FSR.", default: "performance", vram_note: "Performance (50%) ideal for RTX 3060" },
            SettingDesc { id: "upscaler_sharpening", title: "SHARPENING", desc: "Post-upscale sharpening strength (NIS under DLSS, RCAS under FSR).", default: "0.6", vram_note: "No VRAM impact" },
            SettingDesc { id: "frame_generation", title: "FRAME GENERATION", desc: "Generates intermediate frames (2x–4x) when DLSS or FSR is active.", default: "off", vram_note: "Adds ~150–300 MB swapchain/motion buffers" },
            SettingDesc { id: "frame_generator", title: "FRAME GENERATOR BACKEND", desc: "Selects DLSS Frame Gen or FSR 3.1 Frame Gen.", default: "fsr", vram_note: "FSR 3.1 FG works on RTX 3060" },
            SettingDesc { id: "reflex", title: "NVIDIA REFLEX", desc: "Reduces input-to-photon latency by pacing game ticks just-in-time.", default: "on", vram_note: "No VRAM impact" },
        ],
        SettingsCat::GraphicsWater => &[
            SettingDesc { id: "water_simulation_quality", title: "WATER SIMULATION QUALITY", desc: "Controls shallow-water and ocean wave simulation fidelity.", default: "default", vram_note: "High recommended; Ultra adds CPU/VRAM load" },
            SettingDesc { id: "water_tessellation_quality", title: "WATER TESSELLATION", desc: "Mesh subdivision density on ocean and water surfaces.", default: "default", vram_note: "Medium/High saves vertex/GPU cost" },
            SettingDesc { id: "water_lighting_quality", title: "WATER LIGHTING QUALITY", desc: "Subsurface and specular lighting quality on water.", default: "default", vram_note: "Minimal VRAM delta" },
            SettingDesc { id: "water_reflection_ssr", title: "WATER REFLECTIONS (SSR)", desc: "Enables screen-space reflections across water surfaces.", default: "on", vram_note: "Moderate GPU cost" },
            SettingDesc { id: "water_reflection_res_x", title: "WATER REFLECTION WIDTH", desc: "Horizontal resolution of the planar/water reflection target.", default: "1024 px", vram_note: "1024x512 saves ~48 MB vs 2048x1024" },
            SettingDesc { id: "water_reflection_res_y", title: "WATER REFLECTION HEIGHT", desc: "Vertical resolution of the planar/water reflection target.", default: "512 px", vram_note: "512 px recommended on 12 GB" },
            SettingDesc { id: "directional_shadow_quality", title: "SUN SHADOW QUALITY", desc: "Cascade resolution and filtering for directional sun shadows.", default: "default", vram_note: "High saves shadow-atlas VRAM" },
            SettingDesc { id: "global_illumination_quality", title: "GLOBAL ILLUMINATION", desc: "Screen-probe and bounce lighting fidelity.", default: "default", vram_note: "High recommended on 12 GB" },
            SettingDesc { id: "volumetrics_quality", title: "VOLUMETRICS QUALITY", desc: "Fog, clouds, and atmospheric scattering resolution.", default: "default", vram_note: "Medium/High reduces raymarch cost" },
        ],
        SettingsCat::RayTracing => &[
            SettingDesc { id: "larp_rt", title: "HARDWARE RAY TRACING (DXR 1.1)", desc: "Enables native DXR 1.1 BLAS/TLAS acceleration structure hooks (LARP_NO_RT=0).", default: "On", vram_note: "Uses ~600–1200 MB for BVH + positions pool" },
            SettingDesc { id: "rt_positions_mb", title: "RT POSITIONS POOL (MB)", desc: "Reserved pool size for hit-triangle vertex positions (LARP_RT_POSITIONS_MB).", default: "512 MB", vram_note: "512 MB fits safely inside 12 GB" },
            SettingDesc { id: "rt_directional_shadows", title: "RT DIRECTIONAL SHADOWS", desc: "Ray-traced sun shadow quality.", default: "default", vram_note: "Medium/High balanced for SM 8.6" },
            SettingDesc { id: "rt_local_shadows", title: "RT LOCAL SHADOWS", desc: "Ray-traced point and spot light shadows.", default: "default", vram_note: "Moderate RT core load" },
            SettingDesc { id: "rt_lod_light_shadows", title: "RT LOD LIGHT SHADOWS", desc: "Enables ray-traced shadows on distant LOD lights.", default: "default", vram_note: "Off saves BVH traversal" },
            SettingDesc { id: "rt_dynamic_shadows", title: "RT DYNAMIC SHADOWS", desc: "Enables ray-traced shadows from dynamic world objects.", default: "default", vram_note: "Increases TLAS rebuild cost" },
        ],
        SettingsCat::MemoryProfile => &[
            SettingDesc { id: "console_profile", title: "CONSOLE PROFILE", desc: "Hardware profile reported to the title (Series S uses tighter memory pools).", default: "series-s", vram_note: "Series S strongly recommended on 12 GB" },
            SettingDesc { id: "stream_budget", title: "STREAM BUDGET (MB)", desc: "Budget for streamed textures & geometry (--stream-budget / options.ini).", default: "default", vram_note: "2500–3500 MB prevents 12 GB paging" },
            SettingDesc { id: "card_budget", title: "CARD VRAM BUDGET (MB)", desc: "Explicit host VRAM ceiling passed via --card-budget.", default: "auto", vram_note: "Leave auto or set 10500–11000 MB" },
            SettingDesc { id: "texture_detail", title: "TEXTURE DETAIL (MIP DROP)", desc: "Drops top 1 or 2 mip levels globally to cut texture VRAM.", default: "full", vram_note: "1 level down cuts ~75% top-mip VRAM" },
            SettingDesc { id: "perf_overlay", title: "PERFORMANCE OVERLAY (F9)", desc: "Shows the built-in F9 VRAM/frame-time HUD at startup.", default: "Off", vram_note: "Zero VRAM impact" },
            SettingDesc { id: "skip_intro", title: "SKIP INTRO VIDEO", desc: "Passes -skipToIIS to boot straight to the main screen.", default: "On", vram_note: "Faster startup" },
            SettingDesc { id: "close_on_launch", title: "CLOSE ON LAUNCH", desc: "Automatically closes the launcher once larp.exe starts.", default: "Off", vram_note: "Frees ~40 MB launcher RAM/VRAM" },
        ],
        SettingsCat::Paths => &[
            SettingDesc { id: "path_root", title: "LARP INSTALL ROOT", desc: "Folder containing bin/, data/, cache/, and options.ini.", default: "Auto-detected", vram_note: "" },
            SettingDesc { id: "path_larp", title: "LARP EXECUTABLE", desc: "Path to larp.exe used to hook and launch the title.", default: "Auto-detected", vram_note: "" },
            SettingDesc { id: "path_game", title: "GAME EXECUTABLE", desc: "Path to game_scarlett_master.exe.", default: "Auto-detected", vram_note: "" },
            SettingDesc { id: "path_bg", title: "CUSTOM BACKGROUND IMAGE", desc: "Optional .png/.jpg/.webp background artwork for the Home screen.", default: "assets/background.jpg", vram_note: "" },
        ],
    }
}

fn load_background_image(custom: &str, root: Option<&Path>) -> Option<ColorImage> {
    let mut candidates = Vec::new();
    if !custom.is_empty() {
        candidates.push(Path::new(custom).to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for ext in ["png", "jpg", "jpeg", "webp"] {
            candidates.push(dir.join("assets").join(format!("background.{ext}")));
        }
    }
    if let Some(r) = root {
        for ext in ["png", "jpg", "jpeg", "webp"] {
            candidates.push(r.join("assets").join(format!("background.{ext}")));
        }
    }
    for path in candidates {
        if path.is_file()
            && let Ok(bytes) = std::fs::read(&path)
            && let Ok(img) = image::load_from_memory(&bytes)
        {
            let rgba = img.to_rgba8();
            return Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba));
        }
    }
    let img = image::load_from_memory(EMBEDDED_BG).ok()?;
    let rgba = img.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba))
}
