use eframe::egui;

use crate::core::i18n::Locale;
use crate::core::platform::{
    default_logs_dir, detect_portable_dir, register_windows_explorer_menu,
};
use crate::core::settings::ExternalToolDef;
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::{krate_scroll_vertical, krate_scroll_vertical_fill};

pub(super) fn show_tools_backup_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    let tab_h = ui.available_height().max(200.0);
    krate_scroll_vertical_fill(ui, "tools_backup_tab_scroll", tab_h, |ui| {
    ui.strong("External Tools (Ctrl+1 .. Ctrl+0):");
    let mut del_tool: Option<usize> = None;
    krate_scroll_vertical(ui, "ext_tools_scroll", Some(110.0), |ui| {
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
                Err(e) => {
                    tracing::warn!(error = %e, "Failed registering Explorer context menu");
                    app.status_message = e;
                }
            }
        }
        if ui.button("Unregister").clicked() {
            match register_windows_explorer_menu(false) {
                Ok(()) => app.status_message = "Explorer context menu removed.".to_string(),
                Err(e) => {
                    tracing::warn!(error = %e, "Failed unregistering Explorer context menu");
                    app.status_message = e;
                }
            }
        }
    });
    ui.add_space(6.0);
    ui.strong("Favorite Directory (Ctrl+M):");
    ui.horizontal(|ui| {
        let fav_label = app
            .settings
            .favorite_directory
            .as_deref()
            .unwrap_or("(Not set)");
        ui.label(
            egui::RichText::new(fav_label)
                .small()
                .color(ui.visuals().weak_text_color()),
        );
        if ui.small_button("Browse...").clicked()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            app.settings.favorite_directory = Some(dir.display().to_string());
        }
        if app.settings.favorite_directory.is_some() && ui.small_button("Clear").clicked() {
            app.settings.favorite_directory = None;
        }
    });
    ui.add_space(6.0);
    ui.strong("Configuration Backup & Portable Profile:");
    ui.horizontal_wrapped(|ui| {
        if ui.button("Export Settings (.json)...").clicked() {
            app.export_settings_json_dialog();
        }
        if ui.button("Import Settings (.json)...").clicked() {
            app.import_settings_json_dialog();
        }
        if ui.button("Export Full Config (.zip)...").clicked() {
            app.export_full_config_zip_dialog();
        }
        if ui.button("Import Full Config (.zip)...").clicked() {
            app.import_full_config_zip_dialog();
        }
        if ui.button("Open Config Folder").clicked() {
            app.open_config_folder();
        }
        if ui.button("Open Logs Folder").clicked() {
            let log_dir = default_logs_dir();
            if let Err(e) = std::fs::create_dir_all(&log_dir) {
                tracing::warn!(path = %log_dir.display(), error = %e, "Failed to create log dir");
                app.status_message = format!("Failed to open logs folder: {e}");
            } else if let Err(e) = open::that(&log_dir) {
                tracing::warn!(path = %log_dir.display(), error = %e, "Failed to open log dir");
                app.status_message = format!("Failed to open logs folder: {e}");
            }
        }
    });
    });
}

