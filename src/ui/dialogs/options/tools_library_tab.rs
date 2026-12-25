use eframe::egui;

use crate::core::config_backup::{export_full_config_zip, import_full_config_zip};
use crate::core::i18n::Locale;
use crate::core::platform::{
    default_library_db_path, detect_portable_dir, register_windows_explorer_menu,
};
use crate::core::settings::{AppSettings, ExternalToolDef};
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::worker::WorkerCommand;

pub(super) fn show_tools_backup_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.strong("External Tools (Ctrl+1 .. Ctrl+0):");
    let mut del_tool: Option<usize> = None;
    egui::ScrollArea::vertical()
        .id_salt("ext_tools_scroll")
        .max_height(150.0)
        .show(ui, |ui| {
            for (idx, tool) in app.settings.external_tools.iter().enumerate() {
                let shortcut = if idx < 9 {
                    format!("Ctrl+{}", idx + 1)
                } else if idx == 9 {
                    "Ctrl+0".to_string()
                } else {
                    "-".to_string()
                };
                ui.horizontal(|ui| {
                    ui.label(format!("[{shortcut}] {}", tool.name));
                    ui.label(
                        egui::RichText::new(format!("{} {}", tool.executable, tool.args_template))
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    );
                    if small_icon_button(ui, IconKind::Clear, true).clicked() {
                        del_tool = Some(idx);
                    }
                });
            }
        });
    if let Some(idx) = del_tool {
        app.settings.external_tools.remove(idx);
    }

    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.options.tool_new_name)
                .desired_width(110.0)
                .hint_text("Name (e.g. Audacity)"),
        );
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.options.tool_new_exe)
                .desired_width(160.0)
                .hint_text("Executable path"),
        );
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.options.tool_new_args)
                .desired_width(130.0)
                .hint_text("Args (\"%_path%\")"),
        );
        ui.checkbox(&mut app.dialogs.options.tool_new_all, "All selected");
        let can_add = !app.dialogs.options.tool_new_name.trim().is_empty()
            && !app.dialogs.options.tool_new_exe.trim().is_empty();
        if ui.add_enabled(can_add, egui::Button::new("Add")).clicked() {
            app.settings.external_tools.push(ExternalToolDef {
                name: app.dialogs.options.tool_new_name.trim().to_string(),
                executable: app.dialogs.options.tool_new_exe.trim().to_string(),
                args_template: app.dialogs.options.tool_new_args.trim().to_string(),
                for_all_selected: app.dialogs.options.tool_new_all,
            });
            app.dialogs.options.tool_new_name.clear();
            app.dialogs.options.tool_new_exe.clear();
        }
    });

    ui.add_space(8.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong("Interface Language:");
        egui::ComboBox::from_id_salt("locale_combo")
            .selected_text(app.settings.locale.label())
            .show_ui(ui, |ui| {
                for loc in Locale::ALL {
                    ui.selectable_value(&mut app.settings.locale, loc, loc.label());
                }
            });
    });
    ui.horizontal(|ui| {
        let portable_status = if let Some(p) = detect_portable_dir() {
            format!("Portable Mode ACTIVE ({})", p.display())
        } else {
            "Standard Mode (create 'krate.portable' next to exe or pass --portable)".to_string()
        };
        ui.label(
            egui::RichText::new(portable_status)
                .small()
                .color(ui.visuals().weak_text_color()),
        );
    });
    #[cfg(windows)]
    ui.horizontal(|ui| {
        ui.strong("Windows Explorer:");
        if ui.button("Register Context Menu").clicked() {
            match register_windows_explorer_menu(true) {
                Ok(()) => app.status_message = "Explorer context menu registered.".to_string(),
                Err(e) => app.status_message = e,
            }
        }
        if ui.button("Unregister").clicked() {
            match register_windows_explorer_menu(false) {
                Ok(()) => app.status_message = "Explorer context menu removed.".to_string(),
                Err(e) => app.status_message = e,
            }
        }
    });
    ui.add_space(6.0);
    ui.strong("Configuration Backup & Portable Profile:");
    ui.horizontal_wrapped(|ui| {
        if ui.button("Export Settings (.json)...").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_file_name("krate_settings.json")
                .add_filter("JSON", &["json"])
                .save_file()
        {
            match app.settings.export_settings_json() {
                Ok(json) => {
                    let _ = std::fs::write(path, json);
                    app.status_message = "Settings exported.".to_string();
                }
                Err(e) => app.status_message = e,
            }
        }
        if ui.button("Import Settings (.json)...").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("JSON", &["json"])
                .pick_file()
            && let Ok(text) = std::fs::read_to_string(path)
        {
            match AppSettings::import_settings_json(&text) {
                Ok(imported) => {
                    app.settings = imported;
                    app.editor_sync_needed = true;
                    app.view_dirty = true;
                    app.status_message = "Settings imported.".to_string();
                }
                Err(e) => app.status_message = e,
            }
        }
        if ui.button("Export Full Config (.zip)...").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .set_file_name("krate_config_backup.zip")
                .add_filter("ZIP Archive", &["zip"])
                .save_file()
        {
            match export_full_config_zip(&app.settings, &path) {
                Ok(cnt) => {
                    app.status_message = format!("Exported full config backup ({cnt} files).");
                }
                Err(e) => app.status_message = e,
            }
        }
        if ui.button("Import Full Config (.zip)...").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("ZIP Archive", &["zip"])
                .pick_file()
        {
            match import_full_config_zip(&path) {
                Ok((imported, cnt)) => {
                    app.settings = imported;
                    app.dialogs.export_templates =
                        crate::core::export::load_export_templates(None);
                    app.dialogs.web_sources = crate::core::websources::load_web_sources(None);
                    app.dialogs.src_scripts = crate::core::src_script::load_src_scripts(
                        &crate::core::websources::default_websources_dir(),
                    );
                    app.editor_sync_needed = true;
                    app.view_dirty = true;
                    app.status_message = format!("Restored full config backup ({cnt} files).");
                }
                Err(e) => app.status_message = e,
            }
        }
    });
}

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
    let mut rm_dir: Option<usize> = None;
    egui::ScrollArea::vertical()
        .id_salt("lib_include_dirs_scroll")
        .max_height(140.0)
        .show(ui, |ui| {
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
}

