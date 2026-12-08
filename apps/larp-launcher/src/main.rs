#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod catalog;
mod config;
mod hardware;
mod launch;
mod theme;

use crate::config::{IniDoc, LauncherPrefs};
use crate::launch::LaunchPlan;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--direct" || a == "--skip-launcher") {
        let prefs = LauncherPrefs::load_or_detect();
        let options_doc = IniDoc::load(&prefs.options_ini_path());
        if let Ok(plan) = LaunchPlan::build(&prefs, &options_doc) {
            if let Ok(mut child) = plan.spawn() {
                let _ = child.wait();
            }
        }
        return;
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("larp Launcher")
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([840.0, 560.0]),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "larp Launcher",
        options,
        Box::new(|cc| Ok(Box::new(app::LauncherApp::new(cc)))),
    );
}
