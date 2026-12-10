//! What the launcher's Settings page shows: the F10 menu's tabs, sections
//! and rows, in the order of its new look (`larp-hle` `settings::look`
//! `LAYOUT`), and the start options kept outside `settings.ini`
//! (`settings::extra` `STARTS`). The tests in `main.rs` read those files and
//! fail when this one leaves something out.

use larp_game::settings::{Page, SETTINGS};

/// Where a start option is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Store {
    /// `menu_style.ini`.
    Menu,
    /// `controls.ini`.
    Controls,
}

/// An option `larp run` (or the input layer) takes at the start from a file
/// other than `settings.ini`.
pub struct Start {
    pub key: &'static str,
    pub store: Store,
    /// Values as kept, and each one's message key (or its name); the first
    /// is the default unless [`Start::default`] says otherwise.
    pub values: &'static [(&'static str, &'static str)],
    /// The variable (or command-line option) that wins over the file.
    pub env: Option<&'static str>,
}

impl Start {
    pub fn default(&self) -> usize {
        if self.key == "panel_scale" {
            self.values
                .iter()
                .position(|(v, _)| *v == "100")
                .unwrap_or(0)
        } else {
            0
        }
    }
}

const OFF_ON: &[(&str, &str)] = &[("0", "menu.choice.off"), ("1", "menu.choice.on")];
const ON_OFF: &[(&str, &str)] = &[("1", "menu.choice.on"), ("0", "menu.choice.off")];

pub const STARTS: &[Start] = &[
    Start {
        key: "vehicle_auto_center",
        store: Store::Controls,
        values: &[
            ("1", "menu.choice.on"),
            ("auto", "menu.choice.auto"),
            ("0", "menu.choice.off"),
        ],
        env: Some("LARP_VEHICLE_AUTO_CENTER"),
    },
    Start {
        key: "sensitivity",
        store: Store::Controls,
        values: &[
            ("1", "1"),
            ("0.25", "0.25"),
            ("0.5", "0.5"),
            ("0.75", "0.75"),
            ("1.25", "1.25"),
            ("1.5", "1.5"),
            ("2", "2"),
            ("3", "3"),
        ],
        env: Some("LARP_MOUSE_SENS"),
    },
    Start {
        key: "invert_y",
        store: Store::Controls,
        values: OFF_ON,
        env: Some("LARP_MOUSE_INVERT_Y"),
    },
    Start {
        key: "wheel_invert",
        store: Store::Controls,
        values: OFF_ON,
        env: Some("LARP_WHEEL_SCROLL_INVERT"),
    },
    Start {
        key: "controls",
        store: Store::Menu,
        values: &[
            ("auto", "menu.choice.auto"),
            ("mnk", "look.controls.mnk"),
            ("pad", "look.controls.pad"),
        ],
        env: Some("LARP_CONTROLS"),
    },
    Start {
        key: "prompts",
        store: Store::Menu,
        values: &[
            ("auto", "menu.choice.auto"),
            ("xbox", "Xbox"),
            ("playstation", "PlayStation"),
            ("keys", "look.prompts.keys"),
        ],
        env: Some("LARP_PROMPTS"),
    },
    Start {
        key: "ds_triggers",
        store: Store::Menu,
        values: &[
            ("auto", "menu.choice.auto"),
            ("1", "menu.choice.on"),
            ("0", "menu.choice.off"),
        ],
        env: Some("LARP_DS_TRIGGERS"),
    },
    Start {
        key: "ds_trigger_strength",
        store: Store::Menu,
        values: &[
            ("strong", "look.intensity.strong"),
            ("medium", "look.intensity.medium"),
            ("weak", "look.intensity.weak"),
            ("off", "menu.choice.off"),
        ],
        env: Some("LARP_DS_TRIGGER_STRENGTH"),
    },
    Start {
        key: "ds_lightbar",
        store: Store::Menu,
        values: &[
            ("dynamic", "look.lightbar.dynamic"),
            ("off", "menu.choice.off"),
            ("blue", "look.lightbar.blue"),
            ("red", "look.lightbar.red"),
            ("amber", "look.lightbar.amber"),
            ("magenta", "look.lightbar.magenta"),
            ("white", "look.lightbar.white"),
        ],
        env: Some("LARP_DS_LIGHTBAR"),
    },
    Start {
        key: "ds_haptics",
        store: Store::Menu,
        values: &[
            ("auto", "menu.choice.auto"),
            ("1", "menu.choice.on"),
            ("0", "menu.choice.off"),
        ],
        env: Some("LARP_DS_HAPTICS"),
    },
    Start {
        key: "haptics_gain",
        store: Store::Menu,
        values: &[
            ("8", "+8 dB"),
            ("0", "0 dB"),
            ("4", "+4 dB"),
            ("6", "+6 dB"),
            ("10", "+10 dB"),
            ("12", "+12 dB"),
            ("14", "+14 dB"),
        ],
        env: Some("LARP_HAPTICS_GAIN_DB"),
    },
    Start {
        key: "mfg_unlocker",
        store: Store::Menu,
        values: OFF_ON,
        env: Some("LARP_MFG_UNLOCKER"),
    },
    Start {
        key: "fg_backend",
        store: Store::Menu,
        values: &[
            ("ngx", "look.fg_backend.larp"),
            ("streamline", "Streamline"),
        ],
        env: Some("LARP_FG_BACKEND"),
    },
    Start {
        key: "perf_overlay",
        store: Store::Menu,
        values: &[
            ("0", "menu.choice.off"),
            ("mini", "look.perf.small"),
            ("1", "look.perf.medium"),
        ],
        env: Some("LARP_PERF_OVERLAY"),
    },
    Start {
        key: "advisor",
        store: Store::Menu,
        values: ON_OFF,
        env: Some("LARP_NO_ADVISOR"),
    },
    Start {
        key: "panel_scale",
        store: Store::Menu,
        values: &[
            ("50", "50%"),
            ("60", "60%"),
            ("70", "70%"),
            ("80", "80%"),
            ("90", "90%"),
            ("100", "100%"),
            ("110", "110%"),
            ("120", "120%"),
            ("130", "130%"),
            ("140", "140%"),
            ("150", "150%"),
        ],
        env: Some("LARP_PANEL_SCALE"),
    },
    Start {
        key: "panel_corner",
        store: Store::Menu,
        values: &[
            ("top-left", "look.corner.top_left"),
            ("top-right", "look.corner.top_right"),
            ("bottom-left", "look.corner.bottom_left"),
            ("bottom-right", "look.corner.bottom_right"),
        ],
        env: Some("LARP_PANEL_CORNER"),
    },
    Start {
        key: "panel_opacity",
        store: Store::Menu,
        values: &[
            ("50", "50%"),
            ("0", "0%"),
            ("25", "25%"),
            ("75", "75%"),
            ("100", "100%"),
        ],
        env: Some("LARP_PANEL_OPACITY"),
    },
    Start {
        key: "panel_color",
        store: Store::Menu,
        values: &[
            ("black", "look.color.black"),
            ("plum", "look.color.plum"),
            ("graphite", "look.color.graphite"),
            ("navy", "look.color.navy"),
            ("petrol", "look.color.petrol"),
            ("forest", "look.color.forest"),
            ("wine", "look.color.wine"),
            ("violet", "look.color.violet"),
            ("brown", "look.color.brown"),
            ("midnight", "look.color.midnight"),
        ],
        env: Some("LARP_PANEL_COLOR"),
    },
    Start {
        key: "panel_small_detail",
        store: Store::Menu,
        values: ON_OFF,
        env: Some("LARP_PANEL_SMALL_DETAIL"),
    },
    Start {
        key: "display_mode",
        store: Store::Menu,
        values: &[
            ("windowed", "look.display.windowed"),
            ("borderless", "look.display.borderless"),
        ],
        env: Some("LARP_DISPLAY_MODE"),
    },
    Start {
        key: "stretch",
        store: Store::Menu,
        values: OFF_ON,
        env: Some("LARP_STRETCH"),
    },
    Start {
        key: "stream_budget",
        store: Store::Menu,
        values: &[
            ("", "menu.value.default"),
            ("2000", "2000 MB"),
            ("3000", "3000 MB"),
            ("4000", "4000 MB"),
            ("5000", "5000 MB"),
            ("6000", "6000 MB"),
        ],
        env: Some("--stream-budget"),
    },
    Start {
        key: "card_budget",
        store: Store::Menu,
        values: &[
            ("", "menu.value.default"),
            ("4096", "4096 MB"),
            ("6144", "6144 MB"),
            ("8192", "8192 MB"),
            ("10240", "10240 MB"),
            ("12288", "12288 MB"),
        ],
        env: Some("--card-budget"),
    },
];

pub fn start(key: &str) -> Option<usize> {
    STARTS.iter().position(|s| s.key == key)
}

/// One row of a section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// An option of `settings.ini`, by its index in `SETTINGS`.
    Opt(usize),
    /// A start option, by its index in [`STARTS`].
    Start(usize),
    /// Series S or Series X at the next start (`menu_style.ini` `console`).
    Console,
    /// The F10 menu's look: new or classic (`style`).
    Style,
    /// How much of the game shows through the new look (`see`).
    See,
    /// The new look's text size (`text`).
    Text,
    /// `keyboard_driving` in `controls.ini`.
    KeyboardDriving,
    /// NVIDIA's shader heap (`larp nv-profile`, as Administrator).
    Heap,
    /// The reversible performance preset.
    PerfPreset,
}

pub struct Section {
    /// Its message key.
    pub title: &'static str,
    pub items: Vec<Item>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabKind {
    Options,
    /// The key and mouse bindings (the classic look's Controls tab).
    Bindings,
}

pub struct Tab {
    /// Its message key.
    pub name: &'static str,
    pub kind: TabKind,
    pub sections: Vec<Section>,
    /// Whether its options are the untested ones.
    pub untested: bool,
}

/// The F10 new look's layout (`settings::look::LAYOUT`). `*restart`,
/// `*export` and `*import` are in-game actions and left out here (the
/// launcher's Tools page has its own).
const LAYOUT: &[(&str, &[(&str, &[&str])])] = &[
    (
        "look.tab.display",
        &[
            (
                "look.section.output",
                &[
                    "*console",
                    "+display_mode",
                    "resolution",
                    "frame_rate",
                    "sync_interval",
                ],
            ),
            ("look.section.image", &["gamma", "exposure"]),
            ("look.section.language", &["language"]),
            ("look.section.output", &["+stretch"]),
            ("look.section.menu", &["*style", "*see", "*text"]),
        ],
    ),
    (
        "look.tab.controls",
        &[
            (
                "look.section.mouse",
                &["+sensitivity", "+invert_y", "+wheel_invert"],
            ),
            (
                "look.section.camera",
                &["first_person", "+vehicle_auto_center"],
            ),
            ("look.section.vehicle", &["*keyboard_driving"]),
            (
                "look.section.pad",
                &[
                    "+controls",
                    "+prompts",
                    "+ds_triggers",
                    "+ds_trigger_strength",
                    "+ds_lightbar",
                    "+ds_haptics",
                    "+haptics_gain",
                ],
            ),
        ],
    ),
    (
        "look.tab.hud",
        &[
            ("look.section.indicators", &["+advisor"]),
            (
                "look.section.panels",
                &[
                    "+perf_overlay",
                    "+panel_corner",
                    "+panel_scale",
                    "+panel_opacity",
                    "+panel_color",
                ],
            ),
            ("look.section.panel_small", &["+panel_small_detail"]),
        ],
    ),
    (
        "look.tab.memory",
        &[(
            "look.section.memory",
            &["+stream_budget", "+card_budget", "*heap", "nvapi_cvv"],
        )],
    ),
    (
        "look.tab.upscaling",
        &[
            (
                "look.section.upscaler",
                &[
                    "upscaler",
                    "scaling_mode",
                    "upscaler_mode",
                    "upscaler_sharpening",
                ],
            ),
            (
                "look.section.detail",
                &["taa", "texture_detail", "*graphics_preset"],
            ),
        ],
    ),
    (
        "look.tab.frames",
        &[
            (
                "look.section.generation",
                &["frame_generation", "frame_generator", "+fg_backend"],
            ),
            ("look.section.compat", &["+mfg_unlocker"]),
            ("look.section.latency", &["reflex"]),
            (
                "look.section.blur",
                &["motion_blur", "motion_blur_limit", "motion_blur_scale"],
            ),
        ],
    ),
];

const UNTESTED_TABS: [&str; 4] = [
    "look.tab.quality",
    "look.tab.shadows",
    "look.tab.textures",
    "look.tab.water",
];

/// The untested tab an option goes in (`settings::look::untested_tab`).
fn untested_tab(key: &str) -> usize {
    if key.contains("shadow") || key.starts_with("rt_") {
        1
    } else if key.starts_with("water") || key.starts_with("volumetrics") {
        3
    } else if key.starts_with("tex_")
        || key.contains("lod")
        || key.contains("texture")
        || key.contains("mip")
        || key.contains("cull")
        || key.contains("decoration")
        || key == "object_detail_distance"
    {
        2
    } else {
        0
    }
}

fn item(key: &str) -> Option<Item> {
    Some(match key {
        "*console" => Item::Console,
        "*style" => Item::Style,
        "*see" => Item::See,
        "*text" => Item::Text,
        "*keyboard_driving" => Item::KeyboardDriving,
        "*heap" => Item::Heap,
        "*graphics_preset" => Item::PerfPreset,
        _ => match key.strip_prefix('+') {
            Some(k) => Item::Start(start(k)?),
            None => Item::Opt(
                SETTINGS
                    .iter()
                    .position(|s| s.key == key && s.page == Page::Picture)?,
            ),
        },
    })
}

/// Every tab, every option of `SETTINGS` in one of them.
pub fn tabs() -> Vec<Tab> {
    let mut placed = vec![false; SETTINGS.len()];
    let mut tabs: Vec<Tab> = LAYOUT
        .iter()
        .map(|(name, sections)| Tab {
            name,
            kind: TabKind::Options,
            untested: false,
            sections: sections
                .iter()
                .map(|(title, keys)| Section {
                    title,
                    items: keys
                        .iter()
                        .filter_map(|k| item(k))
                        .inspect(|i| {
                            if let Item::Opt(o) = i {
                                placed[*o] = true;
                            }
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    // Tested options the layout does not name: under "Other" in the first tab, as in F10.
    let other: Vec<Item> = (0..SETTINGS.len())
        .filter(|&o| !placed[o] && SETTINGS[o].page == Page::Picture)
        .map(Item::Opt)
        .collect();
    if !other.is_empty() {
        tabs[0].sections.push(Section {
            title: "look.section.other",
            items: other,
        });
    }
    // The key bindings, after Controls.
    tabs.insert(
        2,
        Tab {
            name: "launcher.tab.bindings",
            kind: TabKind::Bindings,
            untested: false,
            sections: Vec::new(),
        },
    );
    let mut untested: Vec<Vec<Item>> = vec![Vec::new(); UNTESTED_TABS.len()];
    for (o, s) in SETTINGS.iter().enumerate() {
        if s.page == Page::Untested {
            untested[untested_tab(s.key)].push(Item::Opt(o));
        }
    }
    for (name, items) in UNTESTED_TABS.into_iter().zip(untested) {
        tabs.push(Tab {
            name,
            kind: TabKind::Options,
            untested: true,
            sections: vec![Section {
                title: "look.section.untested",
                items,
            }],
        });
    }
    tabs
}

/// The menu's background see-through choices, in percent (`settings::menu::SEES`); 20 by default.
pub const SEES: [u8; 9] = [0, 10, 20, 30, 40, 50, 60, 70, 80];
pub const SEE_DEFAULT: u8 = 20;
/// The new look's text sizes (`settings::look::TEXTS`), the default first.
pub const TEXTS: [(&str, &str); 4] = [
    ("small", "look.text.small"),
    ("medium", "look.text.medium"),
    ("large", "look.text.large"),
    ("xlarge", "look.text.xlarge"),
];

/// The settings the performance preset changes (`settings::extra::PERFORMANCE_SETTINGS`).
pub const PERFORMANCE_SETTINGS: &[(&str, &str)] = &[
    ("upscaler_mode", "ultra performance"),
    ("texture_detail", "2 levels down"),
];
pub const PERFORMANCE_BACKUP_MARKER: &str = "performance_preset_backup";
