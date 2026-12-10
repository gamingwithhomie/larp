//! The launcher's window: a sidebar with Play, Settings and Tools.

use std::path::PathBuf;
use std::time::SystemTime;

use eframe::egui::{
    self, Align, Color32, ComboBox, CornerRadius, FontId, Frame, Key, Layout, Margin, Mesh,
    PointerButton, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2,
};
use larp_core::i18n;
use larp_game::settings::{SETTINGS, Setting, Target, When};

use crate::bindings::{BINDINGS, CLASSIC_PRESET, EXTRA_BINDING_KEYS};
use crate::ini::{ControlsFile, MenuFile, SettingsFile};
use crate::launch::{self, Event, Running};
use crate::model::{self, Item, STARTS, Store, TabKind};
use crate::paths::{self, Paths};

// ------------------------------------------------------------------ palette

const BG: Color32 = Color32::from_rgb(0x0E, 0x10, 0x15);
const SIDEBAR: Color32 = Color32::from_rgb(0x13, 0x16, 0x1D);
const CARD: Color32 = Color32::from_rgb(0x18, 0x1C, 0x25);
const CARD_ALT: Color32 = Color32::from_rgb(0x1C, 0x21, 0x2B);
const LINE: Color32 = Color32::from_rgb(0x2A, 0x30, 0x3C);
const TEXT: Color32 = Color32::from_rgb(0xE8, 0xEA, 0xF0);
const DIM: Color32 = Color32::from_rgb(0x8C, 0x93, 0xA3);
const ACCENT: Color32 = Color32::from_rgb(0xF2, 0x50, 0x6E);
const ACCENT_2: Color32 = Color32::from_rgb(0xFF, 0x9A, 0x5A);
const GOOD: Color32 = Color32::from_rgb(0x3D, 0xD6, 0x8C);
const WARN: Color32 = Color32::from_rgb(0xF5, 0xB7, 0x3B);
const BAD: Color32 = Color32::from_rgb(0xF0, 0x5A, 0x5A);

pub fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(0x0A, 0x0C, 0x10);
    v.faint_bg_color = CARD_ALT;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT.linear_multiply(0.85);
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = ACCENT_2;
    let r = CornerRadius::same(7);
    for (w, fill) in [
        (&mut v.widgets.inactive, CARD_ALT),
        (&mut v.widgets.hovered, Color32::from_rgb(0x27, 0x2D, 0x3A)),
        (&mut v.widgets.active, Color32::from_rgb(0x30, 0x37, 0x46)),
        (&mut v.widgets.open, Color32::from_rgb(0x27, 0x2D, 0x3A)),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.corner_radius = r;
        w.bg_stroke = Stroke::new(1.0, LINE);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.noninteractive.corner_radius = r;
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        use egui::TextStyle::*;
        s.text_styles.insert(Body, FontId::proportional(14.5));
        s.text_styles.insert(Button, FontId::proportional(14.5));
        s.text_styles.insert(Small, FontId::proportional(12.5));
        s.text_styles.insert(Heading, FontId::proportional(24.0));
    });
}

// -------------------------------------------------------------------- text

/// The launcher's own words (the F10 menu's come from `larp_core::i18n`).
fn own(key: &str) -> Option<&'static str> {
    Some(match key {
        "launcher.tab.bindings" => "Key bindings",
        "launcher.section.profile" => "Layout",
        "launcher.section.keys" => "Keys",
        _ => return None,
    })
}

fn t(key: &str) -> String {
    i18n::lookup(key)
        .or_else(|| own(key))
        .unwrap_or(key)
        .to_owned()
}

fn setting_label(s: &Setting) -> String {
    i18n::lookup(&format!("setting.{}.label", s.key))
        .unwrap_or(s.label)
        .to_owned()
}

fn setting_about(s: &Setting) -> String {
    i18n::lookup(&format!("setting.{}.about", s.key))
        .unwrap_or(s.about)
        .to_owned()
}

/// A choice's name as the F10 menu shows it (`settings::display_choice`).
fn choice_name(s: &Setting, text: &str) -> String {
    if s.target == Target::Language {
        return i18n::language_name(text).unwrap_or(text).to_owned();
    }
    let key = format!("menu.choice.{}", text.replace(' ', "_"));
    i18n::lookup(&key).unwrap_or(text).to_owned()
}

fn default_name(s: &Setting) -> String {
    let what = match s.target.layer_default() {
        Some(d) => d.to_owned(),
        None => t("menu.value.title"),
    };
    format!("{} ({what})", t("menu.value.default"))
}

fn when_badge(w: When) -> (String, Color32) {
    match w {
        When::Now => (t("menu.when.now"), GOOD),
        When::Reset => (t("menu.when.reset"), ACCENT_2),
        When::Start(_) => (t("menu.when.start"), WARN),
    }
}

fn when_long(w: When) -> String {
    match w {
        When::Now => t("menu.effect.now"),
        When::Reset => t("menu.effect.reset"),
        When::Start(why) => i18n::format("menu.effect.start", &[&why]),
    }
}

// ---------------------------------------------------------------- the app

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Play,
    Settings,
    Tools,
}

struct Capture {
    binding: usize,
    /// Add the key to those bound, instead of replacing them.
    append: bool,
    /// The input time it started at: events of that frame (all of its
    /// passes) are the click that started it, not the key.
    since: f64,
    mods: egui::Modifiers,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Profile {
    Classic,
    Modern,
    Custom,
}

pub struct App {
    paths: Option<Paths>,
    settings: Option<SettingsFile>,
    menu: Option<MenuFile>,
    controls: Option<ControlsFile>,
    stamps: [Option<SystemTime>; 3],
    last_check: f64,
    user_env: Vec<(String, String)>,
    game_dir: Option<PathBuf>,
    page: Page,
    tabs: Vec<model::Tab>,
    tab: usize,
    search: String,
    opts: launch::Options,
    running: Option<Running>,
    tool: Option<Running>,
    log: Vec<String>,
    show_log: bool,
    last_exit: Option<(&'static str, Option<i32>)>,
    note: Option<(String, Color32, f64)>,
    capture: Option<Capture>,
    edit: Option<(usize, String)>,
    heap: Option<String>,
    confirm: Option<&'static str>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        style(&cc.egui_ctx);
        crate::fonts::install(&cc.egui_ctx);
        let stored = |k: &str| cc.storage.and_then(|s| s.get_string(k));
        let root = stored("root")
            .map(PathBuf::from)
            .filter(|p| paths::is_root(p))
            .or_else(paths::find_root);
        let mut app = App {
            paths: root.map(|root| Paths { root }),
            settings: None,
            menu: None,
            controls: None,
            stamps: [None; 3],
            last_check: 0.0,
            user_env: Vec::new(),
            game_dir: None,
            page: Page::Play,
            tabs: model::tabs(),
            tab: 0,
            search: String::new(),
            opts: launch::Options {
                skip_intro: stored("skip_intro").as_deref() == Some("1"),
                hdr: stored("hdr").as_deref() == Some("1"),
            },
            running: None,
            tool: None,
            log: Vec::new(),
            show_log: false,
            last_exit: None,
            note: None,
            capture: None,
            edit: None,
            heap: None,
            confirm: None,
        };
        app.reload();
        app.query_heap(&cc.egui_ctx);
        app
    }

    // ------------------------------------------------------------- files

    fn stamp(p: &std::path::Path) -> Option<SystemTime> {
        std::fs::metadata(p).and_then(|m| m.modified()).ok()
    }

    fn stamp_all(&mut self) {
        if let Some(p) = &self.paths {
            self.stamps = [
                Self::stamp(&p.settings_ini()),
                Self::stamp(&p.menu_ini()),
                Self::stamp(&p.controls_ini()),
            ];
        }
    }

    fn reload(&mut self) {
        let Some(p) = self.paths.clone() else { return };
        let mut errors = Vec::new();
        self.settings = SettingsFile::load(p.settings_ini())
            .map_err(|e| errors.push(format!("settings.ini: {e}")))
            .ok();
        self.menu = MenuFile::load(p.menu_ini())
            .map_err(|e| errors.push(format!("menu_style.ini: {e}")))
            .ok();
        self.controls = ControlsFile::load(p.controls_ini())
            .map_err(|e| errors.push(format!("controls.ini: {e}")))
            .ok();
        self.user_env = p.user_env_vars();
        self.game_dir = p.game_dir();
        if let Some(s) = &self.settings {
            let lang = SETTINGS.iter().find(|s| s.target == Target::Language);
            let tag = lang.and_then(|l| s.choice(l).ok().flatten().map(|i| l.choices[i].text));
            i18n::set_language(tag);
        }
        self.stamp_all();
        if !errors.is_empty() {
            self.note(errors.join("; "), BAD);
        }
    }

    /// Reads the files again when something else (F10 in the game, an editor) changed them.
    fn watch(&mut self, now: f64) {
        if now - self.last_check < 1.0 {
            return;
        }
        self.last_check = now;
        if let Some(p) = &self.paths {
            let new = [
                Self::stamp(&p.settings_ini()),
                Self::stamp(&p.menu_ini()),
                Self::stamp(&p.controls_ini()),
            ];
            if new != self.stamps {
                self.reload();
            }
        }
    }

    fn note(&mut self, text: impl Into<String>, color: Color32) {
        self.note = Some((text.into(), color, f64::NAN));
    }

    fn saved(&mut self, r: std::io::Result<()>, what: &str) {
        match r {
            Ok(()) => {
                let msg = if self.running.is_some() {
                    format!(
                        "Saved {what}. The game is running: it takes this at its next start (F10 changes it live)."
                    )
                } else {
                    format!("Saved {what}.")
                };
                self.note(msg, GOOD);
            }
            Err(e) => self.note(format!("Could not save {what}: {e}"), BAD),
        }
        self.stamp_all();
    }

    fn user_env_sets(&self, var: &str) -> bool {
        self.user_env
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case(var) && !v.trim().is_empty())
    }

    fn set_setting(&mut self, o: usize, to: Option<usize>) {
        let s = &SETTINGS[o];
        let Some(f) = &mut self.settings else { return };
        f.set_choice(s, to);
        let r = f.save();
        if s.target == Target::Language {
            i18n::set_language(to.map(|i| s.choices[i].text));
        }
        self.saved(r, "settings.ini");
    }

    fn start_value(&self, st: &model::Start) -> Option<String> {
        match st.store {
            Store::Menu => self.menu.as_ref()?.get(st.key).map(str::to_owned),
            Store::Controls => self.controls.as_ref()?.get(st.key),
        }
    }

    fn start_index(&self, st: &model::Start) -> usize {
        let kept = self.start_value(st);
        kept.and_then(|k| {
            st.values
                .iter()
                .position(|(v, _)| v.eq_ignore_ascii_case(&k))
        })
        .unwrap_or_else(|| st.default())
    }

    fn set_start(&mut self, i: usize, to: usize) {
        let st = &STARTS[i];
        let value = st.values[to].0;
        match st.store {
            Store::Menu => {
                let Some(m) = &mut self.menu else { return };
                let r = m.set(st.key, Some(value));
                self.saved(r, "menu_style.ini");
            }
            Store::Controls => {
                let Some(c) = &mut self.controls else { return };
                c.upsert(st.key, &[], value);
                let r = c.save();
                self.saved(r, "controls.ini");
            }
        }
    }

    fn set_menu(&mut self, key: &str, to: Option<&str>) {
        let Some(m) = &mut self.menu else { return };
        let r = m.set(key, to);
        self.saved(r, "menu_style.ini");
    }

    // -------------------------------------------------------- bindings

    fn profile(&self) -> Profile {
        let Some(c) = &self.controls else {
            return Profile::Classic;
        };
        match c.get("profile").map(|p| p.to_ascii_lowercase()).as_deref() {
            Some("classic") => Profile::Classic,
            Some("modern" | "default") => Profile::Modern,
            Some("custom") => Profile::Custom,
            _ => {
                let entries = c.entries();
                let any = BINDINGS.iter().any(|b| {
                    entries.contains_key(b.key)
                        || b.aliases.iter().any(|a| entries.contains_key(*a))
                });
                if any {
                    Profile::Custom
                } else {
                    Profile::Classic
                }
            }
        }
    }

    /// The keys bound to `BINDINGS[i]` as the game takes them.
    fn binding(&self, i: usize) -> String {
        let b = &BINDINGS[i];
        if let Some(c) = &self.controls {
            let e = c.entries();
            if let Some(v) = std::iter::once(b.key)
                .chain(b.aliases.iter().copied())
                .find_map(|k| e.get(k))
            {
                return v.clone();
            }
        }
        if self.profile() == Profile::Classic
            && let Some((_, v)) = CLASSIC_PRESET.iter().find(|(k, _)| *k == b.key)
        {
            return (*v).to_owned();
        }
        b.default.to_owned()
    }

    fn all_binding_keys() -> Vec<&'static str> {
        let mut keys: Vec<&str> = BINDINGS
            .iter()
            .flat_map(|b| std::iter::once(b.key).chain(b.aliases.iter().copied()))
            .collect();
        keys.extend(EXTRA_BINDING_KEYS);
        keys
    }

    fn set_profile(&mut self, p: Profile) {
        let Some(c) = &mut self.controls else { return };
        match p {
            Profile::Classic | Profile::Modern => {
                c.remove(&Self::all_binding_keys());
                if p == Profile::Classic {
                    for (k, v) in CLASSIC_PRESET {
                        c.upsert(k, &[], v);
                    }
                }
                c.upsert(
                    "profile",
                    &[],
                    if p == Profile::Classic {
                        "classic"
                    } else {
                        "modern"
                    },
                );
            }
            Profile::Custom => c.upsert("profile", &[], "custom"),
        }
        let r = c.save();
        self.saved(r, "controls.ini");
    }

    fn set_binding(&mut self, i: usize, value: &str) {
        // A preset's keys go into the file first, so that only this one changes (as F10's rebind).
        if self.profile() == Profile::Classic
            && let Some(c) = &mut self.controls
        {
            let e = c.entries();
            for (k, v) in CLASSIC_PRESET {
                if !e.contains_key(*k) {
                    c.upsert(k, &[], v);
                }
            }
        }
        let b = &BINDINGS[i];
        let Some(c) = &mut self.controls else { return };
        c.upsert(b.key, b.aliases, value);
        c.upsert("profile", &[], "custom");
        let r = c.save();
        self.saved(r, "controls.ini");
    }

    // -------------------------------------------------------- running

    fn repaint_handle(ctx: &egui::Context) -> impl Fn() + Send + Sync + 'static {
        let ctx = ctx.clone();
        move || ctx.request_repaint()
    }

    fn play(&mut self, ctx: &egui::Context) {
        let (Some(p), Some(dir)) = (self.paths.clone(), self.game_dir.clone()) else {
            return;
        };
        self.log.clear();
        self.last_exit = None;
        match launch::game(&p, &dir, self.opts, Self::repaint_handle(ctx)) {
            Ok(r) => {
                self.running = Some(r);
                self.show_log = true;
                self.note("Starting… the first start compiles shaders: input waits until the counter at the top reaches 100%.", GOOD);
            }
            Err(e) => self.note(format!("Could not start larp.exe: {e}"), BAD),
        }
    }

    fn run_tool(&mut self, ctx: &egui::Context, what: &'static str, args: &[&str]) {
        let Some(p) = self.paths.clone() else { return };
        if self.tool.is_some() {
            return;
        }
        self.log.push(format!("> larp.exe {}", args.join(" ")));
        match launch::tool(&p, what, args, Self::repaint_handle(ctx)) {
            Ok(r) => {
                self.tool = Some(r);
                self.show_log = true;
            }
            Err(e) => self.note(format!("Could not start larp.exe: {e}"), BAD),
        }
    }

    fn query_heap(&mut self, ctx: &egui::Context) {
        if cfg!(windows) && self.paths.is_some() {
            self.run_tool(ctx, "nv-profile", &["nv-profile"]);
            self.show_log = false;
        }
    }

    fn pump(&mut self) {
        for slot in [&mut self.running, &mut self.tool] {
            let Some(r) = slot else { continue };
            let what = r.what;
            let mut ended = None;
            while let Ok(ev) = r.events.try_recv() {
                match ev {
                    Event::Line(l) => {
                        if what == "nv-profile"
                            && (l.contains("MiB") || l.to_ascii_lowercase().contains("heap"))
                        {
                            self.heap = Some(l.trim().to_owned());
                        }
                        self.log.push(l);
                    }
                    Event::Exited(code) => ended = Some(code),
                }
            }
            if let Some(code) = ended {
                *slot = None;
                if what == "game" {
                    self.last_exit = Some((what, code));
                    // F10 may have changed the files while it ran.
                    self.stamps = [None; 3];
                }
                self.log.push(format!(
                    "[{what} ended with code {}]",
                    code.map_or("?".into(), |c| c.to_string())
                ));
            }
        }
        if self.log.len() > 6000 {
            self.log.drain(..1000);
        }
    }
}

impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if let Some(p) = &self.paths {
            storage.set_string("root", p.root.display().to_string());
        }
        storage.set_string(
            "skip_intro",
            if self.opts.skip_intro { "1" } else { "0" }.into(),
        );
        storage.set_string("hdr", if self.opts.hdr { "1" } else { "0" }.into());
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.pump();
        self.watch(now);
        if let Some((_, _, at)) = &mut self.note
            && at.is_nan()
        {
            *at = now;
        }
        if self.note.as_ref().is_some_and(|(_, _, at)| now - at > 6.0) {
            self.note = None;
        }
        if self.note.is_some() || self.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }

        egui::Panel::left("nav")
            .exact_size(230.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(16, 18)),
            )
            .show(ui, |ui| self.sidebar(ui));

        egui::CentralPanel::no_frame()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(0)))
            .show(ui, |ui| {
                if self.paths.is_none() {
                    self.welcome(ui);
                    return;
                }
                match self.page {
                    Page::Play => self.play_page(ui, &ctx),
                    Page::Settings => self.settings_page(ui),
                    Page::Tools => self.tools_page(ui, &ctx),
                }
            });

        if let Some((text, color, _)) = self.note.clone() {
            egui::Area::new(egui::Id::unique("note"))
                .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(115.0, -18.0))
                .show(&ctx, |ui| {
                    Frame::new()
                        .fill(Color32::from_rgb(0x20, 0x25, 0x30))
                        .stroke(Stroke::new(1.0, color))
                        .corner_radius(8)
                        .inner_margin(Margin::symmetric(14, 9))
                        .show(ui, |ui| {
                            ui.set_max_width(640.0);
                            ui.label(RichText::new(text).color(TEXT));
                        });
                });
        }
    }
}

// ------------------------------------------------------------- the pages

fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(12)
        .inner_margin(Margin::same(16))
        .show(ui, add)
        .inner
}

fn card_title(ui: &mut Ui, title: &str) {
    ui.label(
        RichText::new(title.to_uppercase())
            .size(12.0)
            .color(DIM)
            .strong(),
    );
    ui.add_space(4.0);
}

fn chip(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(color.linear_multiply(0.16))
        .stroke(Stroke::new(1.0, color.linear_multiply(0.6)))
        .corner_radius(20)
        .inner_margin(Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.5).color(color));
        });
}

/// A row of buttons, one selected: returns the one clicked.
fn segmented(ui: &mut Ui, current: Option<usize>, names: &[String]) -> Option<usize> {
    let mut out = None;
    Frame::new()
        .fill(Color32::from_rgb(0x0F, 0x12, 0x18))
        .corner_radius(8)
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                // In a right-aligned row `horizontal` adds right to left: add them the other way round.
                let order: Vec<usize> = if ui.layout().prefer_right_to_left() {
                    (0..names.len()).rev().collect()
                } else {
                    (0..names.len()).collect()
                };
                for i in order {
                    let n = &names[i];
                    let on = current == Some(i);
                    let text = RichText::new(n).color(if on { Color32::WHITE } else { DIM });
                    let b = egui::Button::new(text)
                        .fill(if on { ACCENT } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(6);
                    if ui.add(b).clicked() && !on {
                        out = Some(i);
                    }
                }
            });
        });
    out
}

/// `segmented` for a few short choices, else a drop-down.
fn picker(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    current: Option<usize>,
    names: &[String],
    shown: Option<String>,
) -> Option<usize> {
    let short = names.len() <= 4 && names.iter().map(|n| n.chars().count()).sum::<usize>() <= 34;
    if short && shown.is_none() {
        return segmented(ui, current, names);
    }
    let mut out = None;
    let text = shown.unwrap_or_else(|| {
        current
            .and_then(|i| names.get(i).cloned())
            .unwrap_or_default()
    });
    ComboBox::from_id_salt(id)
        .selected_text(text)
        .width(250.0)
        .height(420.0)
        .show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                if ui.selectable_label(current == Some(i), n).clicked() && current != Some(i) {
                    out = Some(i);
                }
            }
        });
    out
}

/// One option's row: its name and what it does on the left, its control on the right.
fn row(
    ui: &mut Ui,
    label: &str,
    about: &str,
    tags: &[(String, Color32, String)],
    control: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(CARD)
        .corner_radius(10)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let right = 300.0;
                let left = (ui.available_width() - right - 12.0).max(200.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(left, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(left);
                        ui.spacing_mut().interact_size.y = 18.0;
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(label).strong().size(15.0));
                            for (tag, color, tip) in tags {
                                let r = ui.label(RichText::new(tag).size(11.5).color(*color));
                                if !tip.is_empty() {
                                    r.on_hover_text(tip);
                                }
                            }
                        });
                        if !about.is_empty() {
                            ui.label(RichText::new(about).size(12.5).color(DIM));
                        }
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), control);
            });
        });
}

impl App {
    fn sidebar(&mut self, ui: &mut Ui) {
        // Wordmark.
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
            gradient(ui, rect, [ACCENT, ACCENT_2], 9);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "L",
                FontId::proportional(22.0),
                Color32::WHITE,
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new("LARPCITY")
                        .strong()
                        .size(18.0)
                        .extra_letter_spacing(2.0),
                );
                ui.label(
                    RichText::new("LAUNCHER")
                        .size(11.0)
                        .color(DIM)
                        .extra_letter_spacing(3.0),
                );
            });
        });
        ui.add_space(26.0);
        for (page, icon, name) in [
            (Page::Play, "▶", "Play"),
            (Page::Settings, "⚙", "Settings"),
            (Page::Tools, "🔧", "Tools"),
        ] {
            let on = self.page == page;
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click());
            let fill = if on {
                ACCENT.linear_multiply(0.18)
            } else if resp.hovered() {
                Color32::from_rgb(0x1C, 0x20, 0x29)
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect, 9, fill);
            if on {
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.min + Vec2::new(0.0, 9.0), Vec2::new(3.0, 24.0)),
                    2,
                    ACCENT,
                );
            }
            let c = if on { Color32::WHITE } else { DIM };
            ui.painter().text(
                rect.left_center() + Vec2::new(18.0, 0.0),
                egui::Align2::LEFT_CENTER,
                icon,
                FontId::proportional(16.0),
                c,
            );
            ui.painter().text(
                rect.left_center() + Vec2::new(46.0, 0.0),
                egui::Align2::LEFT_CENTER,
                name,
                FontId::proportional(15.5),
                c,
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.page = page;
            }
            ui.add_space(4.0);
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.label(
                RichText::new(format!("launcher {}", env!("CARGO_PKG_VERSION")))
                    .size(11.5)
                    .color(DIM),
            );
            if let Some(p) = &self.paths {
                ui.label(
                    RichText::new(p.root.display().to_string())
                        .size(11.5)
                        .color(DIM),
                );
                ui.label(RichText::new("Larp folder").size(11.5).color(TEXT));
            }
            if self.running.is_some() {
                ui.add_space(6.0);
                chip(ui, "● Game running", GOOD);
            }
        });
    }

    fn welcome(&mut self, ui: &mut Ui) {
        ui.add_space(90.0);
        ui.vertical_centered(|ui| {
            ui.set_max_width(560.0);
            ui.label(RichText::new("Find your Larp folder").size(30.0).strong());
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    "The launcher works with the LarpCity release package: the folder that has bin\\larp.exe in it \
                     (with configure.cmd, series-s.cmd and series-x.cmd). Put the launcher in that folder, or choose it here.",
                )
                .color(DIM),
            );
            ui.add_space(20.0);
            if ui.add(egui::Button::new(RichText::new("Choose Larp folder…").size(16.0).color(Color32::WHITE)).fill(ACCENT)).clicked()
                && let Some(dir) = rfd::FileDialog::new().set_title("Choose the Larp folder (with bin\\larp.exe)").pick_folder()
            {
                if paths::is_root(&dir) {
                    self.paths = Some(Paths { root: dir });
                    self.reload();
                } else {
                    self.note("That folder has no bin\\larp.exe. Choose the extracted Larp folder of the FULL release zip.", BAD);
                }
            }
        });
    }

    // ------------------------------------------------------------- Play

    fn play_page(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            // Hero.
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 270.0), Sense::hover());
            hero(ui, rect);
            let painter = ui.painter_at(rect);
            let left = rect.left_top() + Vec2::new(36.0, 46.0);
            painter.text(left, egui::Align2::LEFT_TOP, "LarpCity", FontId::proportional(52.0), Color32::WHITE);
            painter.text(
                left + Vec2::new(2.0, 66.0),
                egui::Align2::LEFT_TOP,
                "Runs your own copy of the game natively on Windows",
                FontId::proportional(16.0),
                Color32::from_white_alpha(210),
            );

            Frame::new().inner_margin(Margin::symmetric(28, 18)).show(ui, |ui| {
                // Play bar.
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            card_title(ui, &t("look.console.label"));
                            let s = self.menu.as_ref().and_then(|m| m.get("console")) == Some("series-s");
                            let names = ["Series S".to_owned(), "Series X".to_owned()];
                            if let Some(i) = segmented(ui, Some(usize::from(!s)), &names) {
                                self.set_menu("console", Some(if i == 0 { "series-s" } else { "series-x" }));
                            }
                            ui.label(RichText::new("S: 8–12 GB of video memory · X: 16 GB and up").size(12.0).color(DIM));
                        });
                        ui.add_space(18.0);
                        if let Some(i) = model::start("display_mode") {
                            ui.vertical(|ui| {
                                card_title(ui, &t("look.start.display_mode.label"));
                                let st = &STARTS[i];
                                let names: Vec<String> = st.values.iter().map(|(_, n)| t(n)).collect();
                                if let Some(to) = segmented(ui, Some(self.start_index(st)), &names) {
                                    self.set_start(i, to);
                                }
                            });
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let ready = self.game_dir.as_deref().is_some_and(paths::is_game_dir)
                                && self.paths.as_ref().is_some_and(|p| p.larp_exe().is_file());
                            if self.running.is_some() {
                                let b = egui::Button::new(RichText::new("■  STOP").size(18.0).strong().color(Color32::WHITE))
                                    .fill(Color32::from_rgb(0x3A, 0x40, 0x4E))
                                    .min_size(Vec2::new(190.0, 58.0))
                                    .corner_radius(12);
                                if ui.add(b).on_hover_text("Ends the game without saving.").clicked()
                                    && let Some(r) = &self.running
                                {
                                    r.kill();
                                }
                            } else {
                                let b = egui::Button::new(RichText::new("▶  PLAY").size(20.0).strong().color(Color32::WHITE))
                                    .fill(if ready { ACCENT } else { Color32::from_rgb(0x3A, 0x40, 0x4E) })
                                    .min_size(Vec2::new(190.0, 58.0))
                                    .corner_radius(12);
                                let r = ui.add_enabled(ready, b);
                                if r.clicked() {
                                    self.play(ctx);
                                }
                                if !ready {
                                    r.on_disabled_hover_text("Choose your game folder first.");
                                }
                            }
                        });
                    });
                });
                ui.add_space(14.0);

                if let Some((_, Some(code))) = self.last_exit
                    && code != 0
                {
                    Frame::new().fill(BAD.linear_multiply(0.12)).stroke(Stroke::new(1.0, BAD)).corner_radius(10).inner_margin(12).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("larp ended with code {code}.")).color(BAD).strong());
                            ui.label(RichText::new("Bundle the logs for a bug report, or check docs/troubleshooting-and-crashes.md.").color(DIM));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Bundle logs (zip-logs)").clicked() {
                                    self.run_tool(ctx, "zip-logs", &["zip-logs"]);
                                }
                            });
                        });
                    });
                    ui.add_space(14.0);
                }

                ui.columns(2, |cols| {
                    // Game folder and status.
                    card(&mut cols[0], |ui| {
                        card_title(ui, "Game");
                        let ok = self.game_dir.as_deref().is_some_and(paths::is_game_dir);
                        match &self.game_dir {
                            Some(d) => {
                                ui.label(RichText::new(d.display().to_string()).monospace().size(12.5));
                            }
                            None => {
                                ui.label(RichText::new("No game folder chosen yet.").color(DIM));
                            }
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if ok {
                                chip(ui, "✔ game_scarlett_master.exe", GOOD);
                            } else if self.game_dir.is_some() {
                                chip(ui, "✖ game_scarlett_master.exe not found", BAD);
                            }
                            let larp = self.paths.as_ref().is_some_and(|p| p.larp_exe().is_file());
                            chip(ui, if larp { "✔ bin\\larp.exe" } else { "✖ bin\\larp.exe missing" }, if larp { GOOD } else { BAD });
                            if let Some(h) = &self.heap {
                                let good = h.contains("1024") || h.contains("2048");
                                chip(ui, &format!("Shader heap: {}", if good { "set" } else { "512 MiB default" }), if good { GOOD } else { WARN });
                            }
                        });
                        ui.add_space(8.0);
                        if ui.button("Choose game folder…").clicked()
                            && let Some(dir) = rfd::FileDialog::new().set_title("Choose the folder with game_scarlett_master.exe").pick_folder()
                        {
                            if paths::is_game_dir(&dir) {
                                if let Some(p) = &self.paths {
                                    let r = p.set_game_dir(&dir);
                                    self.saved(r, "game-dir.txt");
                                }
                                self.game_dir = Some(dir);
                            } else {
                                self.note(format!("{} is not in that folder.", paths::GAME_EXE), BAD);
                            }
                        }
                        ui.label(RichText::new("Same as configure.cmd: written to game-dir.txt.").size(12.0).color(DIM));
                    });
                    // Quick settings.
                    card(&mut cols[1], |ui| {
                        card_title(ui, "Quick settings");
                        for key in ["resolution", "frame_rate", "upscaler", "upscaler_mode", "frame_generation"] {
                            let Some(o) = SETTINGS.iter().position(|s| s.key == key) else { continue };
                            let s = &SETTINGS[o];
                            ui.horizontal(|ui| {
                                ui.label(setting_label(s));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    self.setting_control(ui, o, true);
                                });
                            });
                        }
                        ui.add_space(4.0);
                        if ui.link("All settings…").clicked() {
                            self.page = Page::Settings;
                        }
                    });
                });
                ui.add_space(14.0);
                card(ui, |ui| {
                    card_title(ui, "Launch options");
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.opts.skip_intro, "Skip the intro movie").on_hover_text("LARP_SKIP_INTRO=1");
                        ui.add_space(12.0);
                        ui.checkbox(&mut self.opts.hdr, "HDR10 (when Windows HDR is on)").on_hover_text("LARP_HDR=1");
                    });
                    ui.label(
                        RichText::new(
                            "Started as series-s.cmd / series-x.cmd do, with the package's folders. Inherited LARP_* variables are cleared; \
                             put your own in user.env (one NAME=value a line) and they are applied last.",
                        )
                        .size(12.0)
                        .color(DIM),
                    );
                });
                ui.add_space(14.0);
                self.log_view(ui);
            });
        });
    }

    fn log_view(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                let arrow = if self.show_log { "Hide" } else { "Show" };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("OUTPUT  ·  {arrow}"))
                                .size(12.0)
                                .color(DIM)
                                .strong(),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    self.show_log = !self.show_log;
                }
                ui.label(
                    RichText::new(format!("{} lines", self.log.len()))
                        .size(11.5)
                        .color(DIM),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Clear").clicked() {
                        self.log.clear();
                    }
                    if ui.small_button("Copy").clicked() {
                        ui.ctx().copy_text(self.log.join("\n"));
                    }
                });
            });
            if self.show_log {
                Frame::new()
                    .fill(Color32::from_rgb(0x09, 0x0B, 0x0F))
                    .corner_radius(8)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ScrollArea::vertical()
                            .max_height(260.0)
                            .auto_shrink([false, true])
                            .stick_to_bottom(true)
                            .show_rows(ui, 15.0, self.log.len(), |ui, range| {
                                for l in &self.log[range] {
                                    let c = if l.contains("error")
                                        || l.contains("Error")
                                        || l.contains("panicked")
                                    {
                                        BAD
                                    } else if l.contains("warn") {
                                        WARN
                                    } else {
                                        Color32::from_rgb(0xB8, 0xBE, 0xCC)
                                    };
                                    ui.label(RichText::new(l).monospace().size(12.0).color(c));
                                }
                            });
                    });
            }
        });
    }

    // --------------------------------------------------------- Settings

    fn settings_page(&mut self, ui: &mut Ui) {
        Frame::new().inner_margin(Margin { left: 28, right: 28, top: 22, bottom: 0 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.heading(RichText::new("Settings").strong());
                    ui.label(
                        RichText::new("Every option of the in-game F10 menu. Changes are saved at once to the same files F10 writes.")
                            .color(DIM),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(TextEdit::singleline(&mut self.search).hint_text("🔍  Search settings…").desired_width(260.0));
                });
            });
            if self.running.is_some() {
                ui.add_space(6.0);
                chip(ui, "The game is running: changes here take effect at its next start. Press F10 in game to change them live.", WARN);
            }
            let fixed = SETTINGS.iter().filter_map(|s| s.env).chain(STARTS.iter().filter_map(|s| s.env)).any(|v| self.user_env_sets(v));
            if fixed {
                ui.add_space(4.0);
                chip(ui, "user.env sets some LARP_* variables: the options they fix are marked.", WARN);
            }
        });
        ui.add_space(10.0);

        if !self.search.trim().is_empty() {
            ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(28, 4))
                        .show(ui, |ui| self.search_results(ui));
                });
            return;
        }

        let tab_names: Vec<(String, bool)> = self
            .tabs
            .iter()
            .map(|t_| (t(t_.name), t_.untested))
            .collect();
        egui::Panel::left("tabs")
            .exact_size(210.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(Margin {
                left: 20,
                right: 6,
                top: 0,
                bottom: 10,
            }))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        let mut untested_shown = false;
                        for (i, (name, untested)) in tab_names.iter().enumerate() {
                            if *untested && !untested_shown {
                                untested_shown = true;
                                ui.add_space(10.0);
                                ui.label(RichText::new("UNTESTED").size(11.0).color(DIM).strong())
                                    .on_hover_text(t("look.section.untested"));
                                ui.add_space(2.0);
                            }
                            let on = self.tab == i;
                            let b = egui::Button::new(RichText::new(name).color(if on {
                                Color32::WHITE
                            } else {
                                DIM
                            }))
                            .fill(if on {
                                ACCENT.linear_multiply(0.22)
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::new(ui.available_width(), 34.0))
                            .corner_radius(8);
                            if ui.add(b).clicked() {
                                self.tab = i;
                                self.confirm = None;
                            }
                        }
                    });
            });
        egui::CentralPanel::no_frame().show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt(("tab", self.tab))
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin {
                            left: 10,
                            right: 28,
                            top: 0,
                            bottom: 24,
                        })
                        .show(ui, |ui| {
                            if self.tabs[self.tab].kind == TabKind::Bindings {
                                self.bindings_tab(ui);
                            } else {
                                self.options_tab(ui);
                            }
                        });
                });
        });
    }

    fn options_tab(&mut self, ui: &mut Ui) {
        let sections: Vec<(&'static str, Vec<Item>)> = self.tabs[self.tab]
            .sections
            .iter()
            .map(|s| (s.title, s.items.clone()))
            .collect();
        // Sections of the same name next to each other merge, as F10 shows them.
        let mut last = "";
        for (title, items) in sections {
            if items.is_empty() {
                continue;
            }
            if title != last {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(t(title).to_uppercase())
                        .size(12.0)
                        .color(ACCENT_2)
                        .strong()
                        .extra_letter_spacing(1.0),
                );
                ui.add_space(4.0);
                last = title;
            }
            for item in items {
                self.item_row(ui, item);
                ui.add_space(5.0);
            }
        }
        // Reset the tab.
        let opts: Vec<usize> = self.tabs[self.tab]
            .sections
            .iter()
            .flat_map(|s| s.items.iter())
            .filter_map(|i| if let Item::Opt(o) = i { Some(*o) } else { None })
            .collect();
        if !opts.is_empty() {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if self.confirm == Some("tab") {
                    ui.label(
                        RichText::new("Set every option of this tab back to default?").color(WARN),
                    );
                    if ui.button("Yes, reset").clicked() {
                        if let Some(f) = &mut self.settings {
                            for &o in &opts {
                                f.set_choice(&SETTINGS[o], None);
                            }
                            let r = f.save();
                            self.saved(r, "settings.ini");
                        }
                        self.confirm = None;
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm = None;
                    }
                } else if ui.button("↺  Reset this tab to defaults").clicked() {
                    self.confirm = Some("tab");
                }
            });
        }
    }

    fn search_results(&mut self, ui: &mut Ui) {
        let q = self.search.trim().to_lowercase();
        let mut hits: Vec<(String, Item)> = Vec::new();
        for tab in &self.tabs {
            for s in &tab.sections {
                for &item in &s.items {
                    let (l, a) = self.item_text(item);
                    let key = match item {
                        Item::Opt(o) => SETTINGS[o].key,
                        Item::Start(i) => STARTS[i].key,
                        _ => "",
                    };
                    if [l, a, key.to_owned()]
                        .iter()
                        .any(|x| x.to_lowercase().contains(&q))
                        && !hits.iter().any(|(_, i)| *i == item)
                    {
                        hits.push((t(tab.name), item));
                    }
                }
            }
        }
        if hits.is_empty() {
            ui.label(RichText::new("No setting matches.").color(DIM));
        }
        for (tab, item) in hits {
            ui.label(RichText::new(tab.to_uppercase()).size(11.0).color(DIM));
            self.item_row(ui, item);
            ui.add_space(6.0);
        }
        let bind_hits: Vec<usize> = (0..BINDINGS.len())
            .filter(|&i| {
                BINDINGS[i].label.to_lowercase().contains(&q) || BINDINGS[i].key.contains(&q)
            })
            .collect();
        if !bind_hits.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("KEY BINDINGS").size(11.0).color(DIM));
            for i in bind_hits {
                self.binding_row(ui, i);
                ui.add_space(4.0);
            }
        }
    }

    fn item_text(&self, item: Item) -> (String, String) {
        match item {
            Item::Opt(o) => (setting_label(&SETTINGS[o]), setting_about(&SETTINGS[o])),
            Item::Start(i) => {
                let k = STARTS[i].key;
                (
                    t(&format!("look.start.{k}.label")),
                    t(&format!("look.start.{k}.about")),
                )
            }
            Item::Console => (t("look.console.label"), t("look.console.about")),
            Item::Style => (t("look.menu_style.label"), t("look.menu_style.about")),
            Item::See => (t("look.see.label"), t("look.see.about")),
            Item::Text => (t("look.text.label"), t("look.text.about")),
            Item::KeyboardDriving => (
                t("controls.keyboard_driving.label"),
                t("controls.about.keyboard_driving"),
            ),
            Item::Heap => (t("look.heap.label"), t("look.heap.about")),
            Item::PerfPreset => (
                t("look.start.graphics_preset.label"),
                t("look.start.graphics_preset.about"),
            ),
        }
    }

    /// The control of `SETTINGS[o]`; `compact` for the Play page.
    fn setting_control(&mut self, ui: &mut Ui, o: usize, compact: bool) {
        let s = &SETTINGS[o];
        let Some(f) = &self.settings else { return };
        let cur = f.choice(s);
        let mut names = vec![default_name(s)];
        names.extend(s.choices.iter().map(|c| choice_name(s, c.text)));
        let (current, shown) = match &cur {
            Ok(None) => (Some(0), None),
            Ok(Some(i)) => (Some(i + 1), None),
            Err(raw) => (None, Some(format!("{raw} (custom)"))),
        };
        let shown = if compact {
            Some(shown.unwrap_or_else(|| current.map(|i| names[i].clone()).unwrap_or_default()))
        } else {
            shown
        };
        if let Some(to) = picker(ui, ("opt", s.key, compact), current, &names, shown) {
            self.set_setting(o, to.checked_sub(1));
        }
    }

    fn item_row(&mut self, ui: &mut Ui, item: Item) {
        let (label, about) = self.item_text(item);
        let mut tags = Vec::new();
        match item {
            Item::Opt(o) => {
                let s = &SETTINGS[o];
                let (b, c) = when_badge(s.when);
                tags.push((b, c, when_long(s.when)));
                if let Some(var) = s.env
                    && self.user_env_sets(var)
                {
                    tags.push((
                        format!("fixed by {var} in user.env"),
                        BAD,
                        i18n::format("menu.effect.env", &[&var, &"…"]),
                    ));
                }
                row(ui, &label, &about, &tags, |ui| {
                    self.setting_control(ui, o, false)
                });
            }
            Item::Start(i) => {
                let st = &STARTS[i];
                tags.push((t("menu.when.start"), WARN, String::new()));
                if let Some(var) = st.env.filter(|v| v.starts_with("LARP_"))
                    && self.user_env_sets(var)
                {
                    tags.push((format!("fixed by {var} in user.env"), BAD, String::new()));
                }
                let names: Vec<String> = st.values.iter().map(|(_, n)| t(n)).collect();
                let cur = self.start_index(st);
                row(ui, &label, &about, &tags, |ui| {
                    if let Some(to) = picker(ui, ("start", st.key), Some(cur), &names, None) {
                        self.set_start(i, to);
                    }
                });
            }
            Item::Console => {
                let s = self.menu.as_ref().and_then(|m| m.get("console")) == Some("series-s");
                tags.push((t("menu.when.start"), WARN, String::new()));
                row(ui, &label, &about, &tags, |ui| {
                    if let Some(i) = segmented(
                        ui,
                        Some(usize::from(!s)),
                        &["Series S".into(), "Series X".into()],
                    ) {
                        self.set_menu(
                            "console",
                            Some(if i == 0 { "series-s" } else { "series-x" }),
                        );
                    }
                });
            }
            Item::Style => {
                let new = self.menu.as_ref().and_then(|m| m.get("style")) == Some("new");
                row(ui, &label, &about, &tags, |ui| {
                    let names = [t("look.menu_style.new"), t("look.menu_style.classic")];
                    if let Some(i) = segmented(ui, Some(usize::from(!new)), &names) {
                        self.set_menu("style", Some(if i == 0 { "new" } else { "classic" }));
                    }
                });
            }
            Item::See => {
                let cur = self
                    .menu
                    .as_ref()
                    .and_then(|m| m.get("see"))
                    .and_then(|v| v.parse::<u8>().ok())
                    .filter(|v| model::SEES.contains(v));
                let cur = cur.unwrap_or(model::SEE_DEFAULT);
                let names: Vec<String> = model::SEES.iter().map(|v| format!("{v}%")).collect();
                row(ui, &label, &about, &tags, |ui| {
                    if let Some(i) = picker(
                        ui,
                        "see",
                        model::SEES.iter().position(|v| *v == cur),
                        &names,
                        None,
                    ) {
                        self.set_menu("see", Some(&model::SEES[i].to_string()));
                    }
                });
            }
            Item::Text => {
                let kept = self
                    .menu
                    .as_ref()
                    .and_then(|m| m.get("text").map(str::to_owned));
                let cur = model::TEXTS
                    .iter()
                    .position(|(v, _)| Some(*v) == kept.as_deref())
                    .unwrap_or(0);
                let names: Vec<String> = model::TEXTS.iter().map(|(_, k)| t(k)).collect();
                row(ui, &label, &about, &tags, |ui| {
                    if let Some(i) = picker(ui, "text", Some(cur), &names, None) {
                        self.set_menu("text", (i != 0).then_some(model::TEXTS[i].0));
                    }
                });
            }
            Item::KeyboardDriving => {
                let kept = self
                    .controls
                    .as_ref()
                    .and_then(|c| c.get("keyboard_driving"));
                let on = match kept.as_deref() {
                    Some("1" | "on" | "true") => true,
                    Some(_) => false,
                    None => self.profile() == Profile::Classic,
                };
                tags.push((t("menu.when.start"), WARN, String::new()));
                row(ui, &label, &about, &tags, |ui| {
                    if let Some(i) = segmented(
                        ui,
                        Some(usize::from(on)),
                        &[t("menu.choice.off"), t("menu.choice.on")],
                    ) && let Some(c) = &mut self.controls
                    {
                        c.upsert("keyboard_driving", &[], if i == 1 { "1" } else { "0" });
                        let r = c.save();
                        self.saved(r, "controls.ini");
                    }
                });
            }
            Item::Heap => {
                let status = self.heap.clone().unwrap_or_else(|| {
                    if cfg!(windows) {
                        "Not read yet".into()
                    } else {
                        "Windows only".into()
                    }
                });
                row(
                    ui,
                    &label,
                    &format!("{about}\nNow: {status}"),
                    &tags,
                    |ui| {
                        ui.add_enabled_ui(cfg!(windows) && self.tool.is_none(), |ui| {
                        for (mb, text) in [("2048", "2048 MiB"), ("1024", "1024 MiB")] {
                            if ui.button(text).on_hover_text("Runs larp nv-profile as Administrator: Windows asks first.").clicked() {
                                self.set_heap(ui.ctx(), &format!("nv-profile --mb {mb}"));
                            }
                        }
                    });
                    },
                );
            }
            Item::PerfPreset => {
                let backed = self
                    .menu
                    .as_ref()
                    .and_then(|m| m.get(model::PERFORMANCE_BACKUP_MARKER))
                    == Some("1");
                row(ui, &label, &about, &tags, |ui| {
                    let text = if backed {
                        t("look.preset.performance.restore")
                    } else {
                        t("menu.choice.performance")
                    };
                    if ui.button(text).clicked() {
                        self.toggle_performance_preset();
                    }
                });
            }
        }
    }

    fn set_heap(&mut self, ctx: &egui::Context, args: &str) {
        let Some(p) = self.paths.clone() else { return };
        match launch::nv_profile_elevated(&p, args) {
            Ok(true) => self.note(
                "Shader heap set. It applies to the next start of the game.",
                GOOD,
            ),
            Ok(false) => self.note(
                "nv-profile did not finish (cancelled, or no NVIDIA driver).",
                WARN,
            ),
            Err(e) => self.note(format!("Could not run nv-profile: {e}"), BAD),
        }
        self.query_heap(ctx);
    }

    /// The reversible preset, as F10's (`settings::extra::toggle_performance_preset`).
    fn toggle_performance_preset(&mut self) {
        let (Some(f), Some(m)) = (&mut self.settings, &mut self.menu) else {
            return;
        };
        let backed = m.get(model::PERFORMANCE_BACKUP_MARKER) == Some("1");
        let mut r = Ok(());
        let mut note = String::new();
        for &(key, value) in model::PERFORMANCE_SETTINGS {
            let Some(s) = SETTINGS.iter().find(|s| s.key == key) else {
                continue;
            };
            let backup = format!("{}_{key}", model::PERFORMANCE_BACKUP_MARKER);
            if backed {
                let prev = m
                    .get(&backup)
                    .map(str::to_owned)
                    .unwrap_or_else(|| "default".into());
                f.set(key, &prev, s.page);
                r = r.and(m.set(&backup, None));
            } else {
                let prev = f
                    .choice(s)
                    .ok()
                    .flatten()
                    .map_or("default", |i| s.choices[i].text);
                r = r.and(m.set(&backup, Some(prev)));
                f.set(key, value, s.page);
            }
        }
        if backed {
            r = r.and(m.set(model::PERFORMANCE_BACKUP_MARKER, None));
            note.push_str(&t("look.preset.performance.restored"));
        } else {
            r = r.and(m.set(model::PERFORMANCE_BACKUP_MARKER, Some("1")));
            note.push_str(&t("look.preset.performance.applied"));
        }
        let r = r.and(f.save());
        self.saved(r, "settings");
        if self.note.as_ref().is_some_and(|n| n.1 == GOOD) {
            self.note(note, GOOD);
        }
    }

    // ---------------------------------------------------------- bindings

    fn bindings_tab(&mut self, ui: &mut Ui) {
        self.capture_input(ui);
        ui.add_space(10.0);
        ui.label(
            RichText::new(t("launcher.section.profile").to_uppercase())
                .size(12.0)
                .color(ACCENT_2)
                .strong(),
        );
        ui.add_space(4.0);
        let p = self.profile();
        row(
            ui,
            "Key layout",
            "Classic PC (the default) and Modern PC are presets; any single change below makes the layout Custom. Sensitivity and the other mouse options stay.",
            &[],
            |ui| {
                let cur = match p {
                    Profile::Classic => 0,
                    Profile::Modern => 1,
                    Profile::Custom => 2,
                };
                if let Some(i) = segmented(
                    ui,
                    Some(cur),
                    &["Classic PC".into(), "Modern PC".into(), "Custom".into()],
                ) {
                    self.set_profile([Profile::Classic, Profile::Modern, Profile::Custom][i]);
                }
            },
        );
        ui.add_space(5.0);
        let enabled = self
            .controls
            .as_ref()
            .and_then(|c| c.get("enabled"))
            .is_none_or(|v| !matches!(v.as_str(), "0" | "off" | "false"));
        row(
            ui,
            "Mouse & keyboard",
            "Keyboard and mouse play (controls.ini `enabled`). Off leaves only a controller.",
            &[],
            |ui| {
                if let Some(i) = segmented(
                    ui,
                    Some(usize::from(enabled)),
                    &[t("menu.choice.off"), t("menu.choice.on")],
                ) && let Some(c) = &mut self.controls
                {
                    c.upsert("enabled", &[], if i == 1 { "1" } else { "0" });
                    let r = c.save();
                    self.saved(r, "controls.ini");
                }
            },
        );
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("launcher.section.keys").to_uppercase()).size(12.0).color(ACCENT_2).strong());
            ui.label(
                RichText::new("Click a key to rebind it (Esc cancels), + adds another key, Edit types them (e.g. \"W, UP\" or \"Mouse4\").")
                    .size(12.0)
                    .color(DIM),
            );
        });
        ui.add_space(4.0);
        for i in 0..BINDINGS.len() {
            self.binding_row(ui, i);
            ui.add_space(4.0);
        }
    }

    fn binding_row(&mut self, ui: &mut Ui, i: usize) {
        let b = &BINDINGS[i];
        let keys = self.binding(i);
        Frame::new()
            .fill(CARD)
            .corner_radius(10)
            .inner_margin(Margin::symmetric(14, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(b.label).strong())
                        .on_hover_text(b.about);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some((at, text)) = &mut self.edit
                            && *at == i
                        {
                            let done = ui.button("✔").clicked();
                            let r = ui.add(TextEdit::singleline(text).desired_width(200.0));
                            if done || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                                let v = if text.trim().is_empty() {
                                    "none".to_owned()
                                } else {
                                    text.trim().to_owned()
                                };
                                self.edit = None;
                                self.set_binding(i, &v);
                            }
                            return;
                        }
                        if ui
                            .small_button("Edit")
                            .on_hover_text("Type the keys")
                            .clicked()
                        {
                            self.edit = Some((i, keys.clone()));
                        }
                        if ui.small_button("✖").on_hover_text("Unbind").clicked() {
                            self.set_binding(i, "none");
                        }
                        if ui
                            .small_button("+")
                            .on_hover_text("Add another key")
                            .clicked()
                        {
                            self.capture = Some(Capture {
                                binding: i,
                                append: true,
                                since: ui.input(|i| i.time),
                                mods: ui.input(|i| i.modifiers),
                            });
                        }
                        let capturing = self.capture.as_ref().is_some_and(|c| c.binding == i);
                        let text = if capturing {
                            "Press a key…".to_owned()
                        } else {
                            keys.clone()
                        };
                        let btn = egui::Button::new(
                            RichText::new(text).monospace().color(if capturing {
                                Color32::WHITE
                            } else {
                                TEXT
                            }),
                        )
                        .fill(if capturing { ACCENT } else { CARD_ALT })
                        .min_size(Vec2::new(170.0, 28.0));
                        if ui.add(btn).clicked() && !capturing {
                            self.capture = Some(Capture {
                                binding: i,
                                append: false,
                                since: ui.input(|i| i.time),
                                mods: ui.input(|i| i.modifiers),
                            });
                        }
                    });
                });
            });
    }

    /// The key or mouse button pressed while a binding waits for one.
    fn capture_input(&mut self, ui: &mut Ui) {
        let Some(c) = &self.capture else { return };
        if ui.input(|i| i.time) <= c.since {
            return;
        }
        let (events, mods) = ui.input(|i| (i.events.clone(), i.modifiers));
        let mut got: Option<String> = None;
        let mut cancel = false;
        for e in &events {
            match e {
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    ..
                } => {
                    // The key's place on the keyboard, as the game reads keys (virtual-key codes).
                    let key = physical_key.unwrap_or(*key);
                    if key == Key::Escape {
                        cancel = true;
                    } else if let Some(n) = key_name(key) {
                        got = Some(n.to_owned());
                    }
                }
                egui::Event::PointerButton {
                    button,
                    pressed: true,
                    ..
                } => {
                    got = Some(
                        match button {
                            PointerButton::Primary => "Mouse1",
                            PointerButton::Secondary => "Mouse2",
                            PointerButton::Middle => "Mouse3",
                            PointerButton::Extra1 => "Mouse4",
                            PointerButton::Extra2 => "Mouse5",
                        }
                        .to_owned(),
                    );
                }
                _ => {}
            }
        }
        // Modifier keys alone (where the platform gives no key event for them).
        if got.is_none() {
            if mods.shift && !c.mods.shift {
                got = Some("Shift".into());
            } else if mods.ctrl && !c.mods.ctrl {
                got = Some("Ctrl".into());
            } else if mods.alt && !c.mods.alt {
                got = Some("Alt".into());
            }
        }
        if cancel {
            self.capture = None;
            return;
        }
        let Some(name) = got else {
            ui.ctx().request_repaint();
            return;
        };
        let (i, append) = (c.binding, c.append);
        self.capture = None;
        let value = if append {
            let cur = self.binding(i);
            if cur.eq_ignore_ascii_case("none") || cur.is_empty() {
                name
            } else {
                format!("{cur}, {name}")
            }
        } else {
            name
        };
        self.set_binding(i, &value);
    }

    // -------------------------------------------------------------- Tools

    fn tools_page(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(p) = self.paths.clone() else { return };
        ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(28, 22)).show(ui, |ui| {
                ui.heading(RichText::new("Tools").strong());
                ui.label(RichText::new("The package's helper commands, without a console window.").color(DIM));
                ui.add_space(14.0);
                ui.columns(2, |cols| {
                    card(&mut cols[0], |ui| {
                        card_title(ui, &t("look.heap.label"));
                        ui.label(RichText::new(t("look.heap.about")).size(12.5).color(DIM));
                        ui.add_space(6.0);
                        ui.label(format!("Now: {}", self.heap.as_deref().unwrap_or(if cfg!(windows) { "not read yet" } else { "Windows only" })));
                        ui.add_space(6.0);
                        ui.add_enabled_ui(cfg!(windows) && self.tool.is_none(), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("2048 MiB (12 GB+ cards)").clicked() {
                                    self.set_heap(ctx, "nv-profile --mb 2048");
                                }
                                if ui.button("1024 MiB (8–10 GB)").clicked() {
                                    self.set_heap(ctx, "nv-profile --mb 1024");
                                }
                                if ui.button("Remove").clicked() {
                                    self.set_heap(ctx, "nv-profile --remove");
                                }
                                if ui.button("Check").clicked() {
                                    self.query_heap(ctx);
                                    self.show_log = true;
                                }
                            });
                        });
                        ui.label(RichText::new("Setting it asks for Administrator rights (UAC).").size(12.0).color(DIM));
                    });
                    card(&mut cols[1], |ui| {
                        card_title(ui, "Logs & reports");
                        ui.label(RichText::new("Bundle the logs and settings for a bug report, or print the start-up timeline.").size(12.5).color(DIM));
                        ui.add_space(6.0);
                        ui.add_enabled_ui(self.tool.is_none(), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Bundle logs (zip-logs)").clicked() {
                                    self.run_tool(ctx, "zip-logs", &["zip-logs"]);
                                }
                                if ui.button("Start-up report").clicked() {
                                    self.run_tool(ctx, "startup-report", &["startup-report"]);
                                }
                                if ui.button("Paths (config)").clicked() {
                                    self.run_tool(ctx, "config", &["config"]);
                                }
                            });
                        });
                        if ui.button("Open logs folder").clicked() {
                            let _ = std::fs::create_dir_all(p.logs_dir());
                            paths::reveal(&p.logs_dir());
                        }
                    });
                });
                ui.add_space(14.0);
                ui.columns(2, |cols| {
                    card(&mut cols[0], |ui| {
                        card_title(ui, "Folders");
                        for (name, dir) in [
                            ("Larp folder", p.root.clone()),
                            ("Saves and settings", p.title_dir()),
                            ("Mods (.dll / .asi)", p.root.join("mods")),
                            ("Shader cache", p.cache_dir()),
                        ] {
                            if ui.button(name).clicked() {
                                let _ = std::fs::create_dir_all(&dir);
                                paths::reveal(&dir);
                            }
                        }
                        if let Some(g) = self.game_dir.clone()
                            && ui.button("Game folder").clicked()
                        {
                            paths::reveal(&g);
                        }
                    });
                    card(&mut cols[1], |ui| {
                        card_title(ui, "Reset");
                        ui.label(
                            RichText::new("Clearing the shader cache makes the next start compile every pipeline again (minutes). Saves are kept.")
                                .size(12.5)
                                .color(DIM),
                        );
                        ui.add_space(6.0);
                        ui.add_enabled_ui(self.running.is_none(), |ui| {
                            if self.confirm == Some("cache") {
                                ui.horizontal(|ui| {
                                    if ui.button(RichText::new("Yes, delete the cache").color(BAD)).clicked() {
                                        let r = std::fs::remove_dir_all(p.cache_dir()).or_else(|e| {
                                            if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }
                                        });
                                        match r {
                                            Ok(()) => self.note("Shader cache cleared.", GOOD),
                                            Err(e) => self.note(format!("Could not clear the cache: {e}"), BAD),
                                        }
                                        self.confirm = None;
                                    }
                                    if ui.button("Cancel").clicked() {
                                        self.confirm = None;
                                    }
                                });
                            } else if ui.button("Clear shader cache…").clicked() {
                                self.confirm = Some("cache");
                            }
                            if self.confirm == Some("settings") {
                                ui.horizontal(|ui| {
                                    if ui.button(RichText::new("Yes, reset every F10 setting").color(BAD)).clicked() {
                                        let r = std::fs::write(p.settings_ini(), crate::ini::default_text());
                                        self.saved(r, "settings.ini");
                                        self.reload();
                                        self.confirm = None;
                                    }
                                    if ui.button("Cancel").clicked() {
                                        self.confirm = None;
                                    }
                                });
                            } else if ui.button("Reset all graphics settings…").clicked() {
                                self.confirm = Some("settings");
                            }
                        });
                        if ui.button("Open settings.ini").clicked() {
                            if !p.settings_ini().is_file()
                                && let Some(f) = &mut self.settings
                            {
                                let _ = f.save();
                            }
                            paths::reveal(&p.settings_ini());
                        }
                    });
                });
                ui.add_space(14.0);
                self.log_view(ui);
            });
        });
    }
}

/// A key's name as `controls.ini` takes it (`mouse::parse_vk`).
fn key_name(k: Key) -> Option<&'static str> {
    use Key::*;
    Some(match k {
        A => "A",
        B => "B",
        C => "C",
        D => "D",
        E => "E",
        F => "F",
        G => "G",
        H => "H",
        I => "I",
        J => "J",
        K => "K",
        L => "L",
        M => "M",
        N => "N",
        O => "O",
        P => "P",
        Q => "Q",
        R => "R",
        S => "S",
        T => "T",
        U => "U",
        V => "V",
        W => "W",
        X => "X",
        Y => "Y",
        Z => "Z",
        Num0 => "0",
        Num1 => "1",
        Num2 => "2",
        Num3 => "3",
        Num4 => "4",
        Num5 => "5",
        Num6 => "6",
        Num7 => "7",
        Num8 => "8",
        Num9 => "9",
        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        F11 => "F11",
        F12 => "F12",
        ArrowUp => "Up",
        ArrowDown => "Down",
        ArrowLeft => "Left",
        ArrowRight => "Right",
        Space => "Space",
        Tab => "Tab",
        Enter => "Enter",
        Backspace => "Backspace",
        Insert => "Insert",
        Delete => "Delete",
        Home => "Home",
        End => "End",
        PageUp => "PageUp",
        PageDown => "PageDown",
        Minus => "Minus",
        Equals => "Equals",
        // A key of its own only on the number pad.
        Plus => "NumAdd",
        Comma => "Comma",
        Period => "Period",
        Slash => "Slash",
        Semicolon => "Semicolon",
        OpenBracket => "LBracket",
        CloseBracket => "RBracket",
        Backslash => "Backslash",
        Backtick => "Grave",
        Quote => "Quote",
        ShiftLeft => "LShift",
        ShiftRight => "RShift",
        ControlLeft => "LCtrl",
        ControlRight => "RCtrl",
        AltLeft => "LAlt",
        AltRight => "RAlt",
        CapsLock => "CapsLock",
        _ => return None,
    })
}

// ------------------------------------------------------------- painting

/// A left-to-right gradient through `colors`, rounded only as a plain fill (the mesh is square).
fn gradient(ui: &Ui, rect: Rect, colors: [Color32; 2], radius: u8) {
    ui.painter().rect_filled(rect, radius, colors[0]);
    let mut m = Mesh::default();
    let inner = rect.shrink(radius as f32 * 0.3);
    m.colored_vertex(inner.left_top(), colors[0]);
    m.colored_vertex(inner.right_top(), colors[1]);
    m.colored_vertex(inner.right_bottom(), colors[1]);
    m.colored_vertex(inner.left_bottom(), colors[0]);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    ui.painter().add(m);
}

/// The Play page's banner: a dusk sky over a city skyline.
fn hero(ui: &Ui, rect: Rect) {
    let p = ui.painter_at(rect);
    let stops = [
        (0.0, Color32::from_rgb(0x1B, 0x10, 0x3A)),
        (0.55, Color32::from_rgb(0x8E, 0x2A, 0x6B)),
        (0.85, Color32::from_rgb(0xF2, 0x50, 0x6E)),
        (1.0, Color32::from_rgb(0xFF, 0x9A, 0x5A)),
    ];
    let mut m = Mesh::default();
    for (i, (at, c)) in stops.iter().enumerate() {
        let y = rect.top() + rect.height() * at;
        m.colored_vertex(Pos2::new(rect.left(), y), *c);
        m.colored_vertex(Pos2::new(rect.right(), y), *c);
        if i > 0 {
            let b = (i as u32) * 2;
            m.add_triangle(b - 2, b - 1, b + 1);
            m.add_triangle(b - 2, b + 1, b);
        }
    }
    p.add(m);
    // The sun.
    let sun = Pos2::new(rect.right() - 230.0, rect.bottom() - 40.0);
    p.circle_filled(
        sun,
        92.0,
        Color32::from_rgba_unmultiplied(0xFF, 0xC0, 0x7A, 60),
    );
    p.circle_filled(sun, 70.0, Color32::from_rgb(0xFF, 0xB8, 0x6C));
    // Skyline: two layers of buildings, the same each frame.
    let mut seed: u32 = 0x9E37_79B9;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed % 1000) as f32 / 1000.0
    };
    for (layer, color) in [
        (0, Color32::from_rgb(0x3A, 0x16, 0x45)),
        (1, Color32::from_rgb(0x14, 0x0C, 0x22)),
    ] {
        let mut x = rect.left() - 10.0;
        while x < rect.right() {
            let w = 26.0 + rnd() * 46.0;
            let h = if layer == 0 {
                50.0 + rnd() * 110.0
            } else {
                24.0 + rnd() * 80.0
            };
            let b = Rect::from_min_max(
                Pos2::new(x, rect.bottom() - h),
                Pos2::new(x + w, rect.bottom()),
            );
            p.rect_filled(b, 0, color);
            if layer == 1 {
                // Lit windows.
                let mut wy = b.top() + 8.0;
                while wy < b.bottom() - 8.0 {
                    let mut wx = b.left() + 6.0;
                    while wx < b.right() - 8.0 {
                        if rnd() > 0.72 {
                            p.rect_filled(
                                Rect::from_min_size(Pos2::new(wx, wy), Vec2::new(4.0, 5.0)),
                                0,
                                Color32::from_rgb(0xFF, 0xC8, 0x7A),
                            );
                        }
                        wx += 9.0;
                    }
                    wy += 11.0;
                }
            }
            x += w + if layer == 0 { 4.0 } else { 2.0 };
        }
    }
    // Fade into the page.
    let mut fade = Mesh::default();
    let top = rect.bottom() - 60.0;
    fade.colored_vertex(Pos2::new(rect.left(), top), Color32::TRANSPARENT);
    fade.colored_vertex(Pos2::new(rect.right(), top), Color32::TRANSPARENT);
    fade.colored_vertex(Pos2::new(rect.right(), rect.bottom()), BG);
    fade.colored_vertex(Pos2::new(rect.left(), rect.bottom()), BG);
    fade.add_triangle(0, 1, 2);
    fade.add_triangle(0, 2, 3);
    p.add(fade);
}
