use egui::{Color32, CornerRadius, Stroke, Visuals};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    White,
    Cream,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::Cream, ThemeMode::White, ThemeMode::Dark];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Cream => "Cream",
            ThemeMode::White => "White",
            ThemeMode::Dark => "Dark",
        }
    }

    pub fn palette(self) -> Palette {
        match self {
            ThemeMode::Dark => Palette {
                surface: Color32::from_rgb(0x12, 0x13, 0x17),
                elevated: Color32::from_rgb(0x1A, 0x1C, 0x22),
                border: Color32::from_rgb(0x2A, 0x2D, 0x36),
                text: Color32::from_rgb(0xF3, 0xF4, 0xF6),
                muted: Color32::from_rgb(0x9C, 0xA3, 0xAF),
                accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                accent_text: Color32::from_rgb(0x12, 0x13, 0x17),
                dark: true,
            },
            ThemeMode::White => Palette {
                surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                elevated: Color32::from_rgb(0xF4, 0xF5, 0xF7),
                border: Color32::from_rgb(0xE2, 0xE5, 0xEB),
                text: Color32::from_rgb(0x11, 0x13, 0x18),
                muted: Color32::from_rgb(0x60, 0x67, 0x74),
                accent: Color32::from_rgb(0x11, 0x13, 0x18),
                accent_text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                dark: false,
            },
            ThemeMode::Cream => Palette {
                surface: Color32::from_rgb(0xF6, 0xF1, 0xE7),
                elevated: Color32::from_rgb(0xEC, 0xE5, 0xD8),
                border: Color32::from_rgb(0xD8, 0xCE, 0xBD),
                text: Color32::from_rgb(0x1F, 0x1D, 0x19),
                muted: Color32::from_rgb(0x6B, 0x64, 0x59),
                accent: Color32::from_rgb(0x1F, 0x1D, 0x19),
                accent_text: Color32::from_rgb(0xF6, 0xF1, 0xE7),
                dark: false,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub surface: Color32,
    pub elevated: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub dark: bool,
}

impl Palette {
    pub fn apply(&self, ctx: &egui::Context) {
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        v.panel_fill = self.surface;
        v.window_fill = self.surface;
        v.extreme_bg_color = self.elevated;
        v.faint_bg_color = self.elevated;
        v.window_stroke = Stroke::new(1.0_f32, self.border);
        v.window_corner_radius = CornerRadius::ZERO;

        v.widgets.noninteractive.bg_fill = self.elevated;
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        v.widgets.noninteractive.corner_radius = CornerRadius::same(4);

        v.widgets.inactive.bg_fill = self.elevated;
        v.widgets.inactive.weak_bg_fill = self.elevated;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.border);
        v.widgets.inactive.corner_radius = CornerRadius::same(4);

        v.widgets.hovered.bg_fill = self.surface;
        v.widgets.hovered.weak_bg_fill = self.surface;
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.accent);
        v.widgets.hovered.corner_radius = CornerRadius::same(4);

        v.widgets.active.bg_fill = self.accent;
        v.widgets.active.weak_bg_fill = self.accent;
        v.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.accent_text);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.accent);
        v.widgets.active.corner_radius = CornerRadius::same(4);

        v.selection.bg_fill = self.accent;
        v.selection.stroke = Stroke::new(1.0_f32, self.accent_text);
        ctx.set_visuals(v);
    }
}
