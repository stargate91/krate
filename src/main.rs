#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use eframe::egui;
use krate::ui::KrateApp;

fn main() -> eframe::Result<()> {
    let initial_paths: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Krate — Audio Tag Editor")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([860.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "krate",
        native_options,
        Box::new(move |cc| {
            let mut app = KrateApp::new(cc);
            if !initial_paths.is_empty() {
                app.scan_paths(initial_paths, false);
            }
            Ok(Box::new(app))
        }),
    )
}
