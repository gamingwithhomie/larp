//! LarpCity's desktop launcher: chooses the game folder, starts `larp.exe`
//! the way the package's `.bat` launchers do, and edits every setting of
//! the in-game F10 menu before the game starts, in the same files.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod bindings;
mod fonts;
mod ini;
mod launch;
mod model;
mod paths;

use eframe::egui;

fn icon() -> egui::IconData {
    // A rounded square in the launcher's two accent colours.
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let r = 14.0;
            let cx = fx.clamp(r, n as f32 - r);
            let cy = fy.clamp(r, n as f32 - r);
            let inside = (fx - cx).hypot(fy - cy) <= r;
            let t = (fx + fy) / (2.0 * n as f32);
            let px = &mut rgba[(y * n + x) * 4..][..4];
            if inside {
                px.copy_from_slice(&[
                    (0xF2 as f32 + (0xFF - 0xF2) as f32 * t) as u8,
                    (0x50 as f32 + (0x9A - 0x50) as f32 * t) as u8,
                    (0x6E as f32 + (0x5A as f32 - 0x6E as f32) * t) as u8,
                    255,
                ]);
                // An "L".
                if (18..=27).contains(&x) && (14..=50).contains(&y)
                    || (18..=46).contains(&x) && (41..=50).contains(&y)
                {
                    px.copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
    }
    egui::IconData {
        rgba,
        width: n as u32,
        height: n as u32,
    }
}

fn main() -> eframe::Result {
    larp_core::i18n::initialize(None);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LarpCity Launcher")
            .with_app_id("larpcity-launcher")
            .with_inner_size([1240.0, 800.0])
            .with_min_inner_size([980.0, 640.0])
            .with_icon(icon()),
        ..Default::default()
    };
    eframe::run_native(
        "LarpCity Launcher",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

/// The launcher copies a few tables of `larp-hle` (Windows-only, so not a
/// dependency): these read its source and fail when the copies fall behind.
#[cfg(test)]
mod sync_tests {
    use std::collections::BTreeSet;

    use larp_game::settings::SETTINGS;

    fn source(rel: &str) -> String {
        std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../crates/larp-hle/src")
                .join(rel),
        )
        .unwrap()
    }

    fn block<'a>(text: &'a str, start: &str) -> &'a str {
        let at = text
            .find(start)
            .unwrap_or_else(|| panic!("{start} not found"));
        let end = text[at..].find("\n];").unwrap() + at;
        &text[at..end]
    }

    fn quoted(text: &str, prefix: &str) -> Vec<String> {
        text.match_indices(prefix)
            .map(|(i, _)| {
                text[i + prefix.len()..]
                    .split('"')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn start_options_match_the_menu() {
        let src = source("settings/extra.rs");
        let theirs: BTreeSet<String> = quoted(block(&src, "pub(super) const STARTS"), "key: \"")
            .into_iter()
            .collect();
        let mut ours: BTreeSet<String> = super::model::STARTS
            .iter()
            .map(|s| s.key.to_owned())
            .collect();
        // Live-only (F9) and an action (the launcher's own button).
        ours.extend(["panel_shown".to_owned(), "graphics_preset".to_owned()]);
        assert_eq!(theirs, ours);
    }

    #[test]
    fn layout_matches_the_new_look() {
        let src = source("settings/look.rs");
        let layout = block(&src, "const LAYOUT");
        let tabs = super::model::tabs();
        let ours: BTreeSet<String> = tabs
            .iter()
            .flat_map(|t| t.sections.iter().flat_map(|s| s.items.iter()))
            .map(|i| match i {
                super::model::Item::Opt(o) => SETTINGS[*o].key.to_owned(),
                super::model::Item::Start(s) => format!("+{}", super::model::STARTS[*s].key),
                other => format!("{other:?}"),
            })
            .collect();
        for key in quoted(layout, "\"")
            .into_iter()
            .filter(|k| !k.starts_with("look.") && !k.is_empty() && !k.contains(' '))
        {
            let handled = match key.as_str() {
                "*restart" | "*export" | "*import" | "+panel_shown" => true,
                "+graphics_preset" => ours.contains("PerfPreset"),
                "*console" => ours.contains("Console"),
                "*style" => ours.contains("Style"),
                "*see" => ours.contains("See"),
                "*text" => ours.contains("Text"),
                "*heap" => ours.contains("Heap"),
                "*keyboard_driving" => ours.contains("KeyboardDriving"),
                k => ours.contains(k),
            };
            assert!(handled, "F10's {key} is not in the launcher");
        }
    }

    #[test]
    fn every_option_is_on_exactly_one_tab() {
        let tabs = super::model::tabs();
        for (o, s) in SETTINGS.iter().enumerate() {
            let n = tabs
                .iter()
                .flat_map(|t| t.sections.iter().flat_map(|s| s.items.iter()))
                .filter(|i| **i == super::model::Item::Opt(o))
                .count();
            assert_eq!(n, 1, "{}", s.key);
        }
    }

    #[test]
    fn bindings_match_the_input_layer() {
        let src = source("modules/gameinput/mouse.rs");
        let theirs = quoted(block(&src, "pub(crate) const CONTROLS"), "key: \"");
        let ours: Vec<String> = super::bindings::BINDINGS
            .iter()
            .map(|b| b.key.to_owned())
            .collect();
        assert_eq!(theirs, ours);
        let preset = block(&src, "const CLASSIC_PRESET");
        let theirs: Vec<String> = quoted(preset, "(\"");
        let ours: Vec<String> = super::bindings::CLASSIC_PRESET
            .iter()
            .map(|(k, _)| (*k).to_owned())
            .collect();
        assert_eq!(theirs, ours);
        for (k, v) in super::bindings::CLASSIC_PRESET {
            assert!(preset.contains(&format!("(\"{k}\", \"{v}\")")), "{k}");
        }
    }
}
