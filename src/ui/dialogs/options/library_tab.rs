use eframe::egui;

use crate::core::platform::default_library_db_path;
use crate::ui::KrateApp;
use crate::ui::dialogs::dialog_bottom_panel;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::worker::WorkerCommand;

pub(super) fn show_library_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    let db_path = default_library_db_path();
    ui.checkbox(
        &mut app.settings.library_enabled,
        "Enable SQLite Library Database Cache (faster loading & lower RAM on large collections)",
    );
    ui.label(
        egui::RichText::new(format!("Database file: {}", db_path.display()))
            .small()
            .color(ui.visuals().weak_text_color()),
    );
    if let Some(st) = &app.dialogs.options.library_stats {
        let size_kb = st.db_size_bytes as f64 / 1024.0;
        ui.label(format!(
            "Cached files: {}   |   Deduplicated covers: {}   |   Size: {:.1} KB",
            st.file_count, st.cover_count, size_kb
        ));
    }
    ui.add_space(6.0);
    ui.strong("Include Directories (leave empty to cache all scanned folders):");

    dialog_bottom_panel(ui, "opt_library_actions_panel", |ui| {
        ui.horizontal(|ui| {
            if ui.button("+ Add Folder...").clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
                && !app.settings.library_include_dirs.contains(&dir)
            {
                app.settings.library_include_dirs.push(dir);
            }
            if ui.button("Cleanup (Remove Missing)").clicked() {
                app.worker.send(WorkerCommand::LibraryCleanup {
                    db_path: db_path.clone(),
                });
            }
            if ui.button("Clear Cache").clicked() {
                app.worker.send(WorkerCommand::LibraryClear {
                    db_path: db_path.clone(),
                });
            }
            if ui.button("Refresh Stats").clicked() {
                app.worker.send(WorkerCommand::LibraryRefreshStats { db_path });
            }
        });
    });

    let mut rm_dir: Option<usize> = None;
    let dirs_h = (ui.available_height() - 2.0).max(100.0);
    krate_scroll_vertical_fill(ui, "lib_include_dirs_scroll", dirs_h, |ui| {
        for (idx, d) in app.settings.library_include_dirs.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(d.display().to_string());
                if small_icon_button(ui, IconKind::Clear, true)
                    .on_hover_text("Remove folder")
                    .clicked()
                {
                    rm_dir = Some(idx);
                }
            });
        }
    });
    if let Some(idx) = rm_dir {
        app.settings.library_include_dirs.remove(idx);
    }
}

