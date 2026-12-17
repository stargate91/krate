#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use eframe::egui;
use krate::ui::KrateApp;

fn build_app_icon() -> egui::IconData {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let in_border = x < 2 || x >= size - 2 || y < 2 || y >= size - 2;
            let is_k = ((7..=10).contains(&x) && (7..=24).contains(&y))
                || ((11..=23).contains(&x)
                    && ((x as isize - 11 - (15 - y as isize)).abs() <= 1 && y <= 16))
                || ((11..=23).contains(&x)
                    && ((x as isize - 11 - (y as isize - 15)).abs() <= 1 && y >= 15));
            if in_border {
                rgba[idx] = 68;
                rgba[idx + 1] = 132;
                rgba[idx + 2] = 208;
                rgba[idx + 3] = 255;
            } else if is_k {
                rgba[idx] = 240;
                rgba[idx + 1] = 244;
                rgba[idx + 2] = 250;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = 26;
                rgba[idx + 1] = 34;
                rgba[idx + 2] = 48;
                rgba[idx + 3] = 255;
            }
        }
    }
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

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
            .with_icon(build_app_icon())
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
