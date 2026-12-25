#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ipc;

use std::path::PathBuf;

use eframe::egui;
use krate::core::platform::{detect_portable_dir, instance_lock_path, parse_cli_args};
use krate::ui::KrateApp;
use krate::ui::icons::build_app_icon;

fn main() -> eframe::Result<()> {
    let cli = parse_cli_args(std::env::args_os().skip(1));
    let lock_path = instance_lock_path();

    if ipc::try_forward_to_running_instance(&lock_path, &cli.paths, cli.append) {
        return Ok(());
    }

    let ipc_bundle = ipc::start_ipc_server(&lock_path);
    let persistence_path = detect_portable_dir().map(|d| d.join("krate_data"));

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Krate — Audio Tag Editor")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([860.0, 560.0])
            .with_icon(build_app_icon())
            .with_drag_and_drop(true),
        persistence_path,
        ..Default::default()
    };

    let initial_paths = cli.paths;
    let initial_append = cli.append;
    let res = eframe::run_native(
        "krate",
        native_options,
        Box::new(move |cc| {
            let mut app = KrateApp::new(cc);
            if let Some((rx, ctx_slot)) = ipc_bundle {
                if let Ok(mut guard) = ctx_slot.lock() {
                    *guard = Some(cc.egui_ctx.clone());
                }
                app.ipc_rx = Some(rx);
            }
            if !initial_paths.is_empty() {
                app.scan_paths(initial_paths, initial_append);
            } else if app.settings.reload_last_folder_on_startup
                && let Some(last) = app.settings.last_folder.clone()
            {
                let p = PathBuf::from(last);
                if p.exists() {
                    app.scan_paths(vec![p], false);
                }
            }
            Ok(Box::new(app))
        }),
    );

    let _ = std::fs::remove_file(&lock_path);
    res
}
