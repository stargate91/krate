#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ipc;

use eframe::egui;
use krate::core::logging::init_logging;
use krate::core::platform::{detect_portable_dir, instance_lock_path, parse_cli_args};
use krate::ui::KrateApp;
use krate::ui::icons::build_app_icon;

fn main() -> eframe::Result<()> {
    let _log_guard = init_logging();
    let cli = parse_cli_args(std::env::args_os().skip(1));
    let lock_path = instance_lock_path();

    if ipc::try_forward_to_running_instance(&lock_path, &cli.paths, cli.append) {
        tracing::info!(
            paths = cli.paths.len(),
            append = cli.append,
            "Forwarded CLI arguments to running instance"
        );
        return Ok(());
    }

    let ipc_bundle = ipc::start_ipc_server(&lock_path);
    let persistence_path = detect_portable_dir().map(|d| d.join("krate_data"));

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Krate")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([860.0, 560.0])
            .with_decorations(false)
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
                match ctx_slot.lock() {
                    Ok(mut guard) => *guard = Some(cc.egui_ctx.clone()),
                    Err(e) => {
                        tracing::error!(error = %e, "Failed to lock IPC egui_ctx slot");
                    }
                }
                app.ipc_rx = Some(rx);
            }
            if !initial_paths.is_empty() {
                app.scan_paths(initial_paths, initial_append);
            } else {
                use krate::core::settings::StartupDirectoryMode;
                let mode = if app.settings.io.startup_directory == StartupDirectoryMode::Empty
                    && app.settings.io.reload_last_folder_on_startup
                {
                    StartupDirectoryMode::Previous
                } else {
                    app.settings.io.startup_directory
                };
                match mode {
                    StartupDirectoryMode::Previous => app.restore_last_workspace_session(),
                    StartupDirectoryMode::Favorite => {
                        if let Some(fav) = app.settings.presets.favorite_directory.clone() {
                            let p = std::path::PathBuf::from(fav);
                            if p.exists() {
                                app.scan_paths(vec![p], false);
                            }
                        }
                    }
                    StartupDirectoryMode::Empty => {}
                }
            }
            Ok(Box::new(app))
        }),
    );

    if let Err(e) = &res {
        tracing::error!(error = %e, "eframe::run_native exited with error");
    }
    if let Err(e) = std::fs::remove_file(&lock_path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(path = %lock_path.display(), error = %e, "Failed to remove instance lock file");
    }
    res
}
