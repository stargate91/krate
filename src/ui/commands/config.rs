use crate::core::config_backup::{export_full_config_zip, import_full_config_zip};
use crate::core::platform::{default_logs_dir, register_windows_explorer_menu};
use crate::core::settings::AppSettings;
use crate::ui::KrateApp;

impl KrateApp {
    pub fn reload_web_sources_and_scripts(&mut self) {
        self.definitions.reload_web_sources();
    }

    pub fn reload_external_definitions(&mut self) {
        self.definitions.reload_all();
    }

    pub fn export_settings_json_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("krate_settings.json")
            .add_filter("JSON", &["json"])
            .save_file()
        else {
            return;
        };
        match self.settings.export_settings_json() {
            Ok(json) => match std::fs::write(&path, json) {
                Ok(()) => {
                    self.status_message = format!("Settings exported to {}.", path.display());
                }
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "Failed writing exported settings JSON");
                    self.status_message = format!("Failed exporting settings: {e}");
                }
            },
            Err(e) => {
                tracing::warn!(error = %e, "Failed serializing settings JSON");
                self.status_message = e;
            }
        }
    }

    pub fn import_settings_json_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        else {
            return;
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed reading settings JSON file");
                self.status_message = format!("Failed reading settings file: {e}");
                return;
            }
        };
        match AppSettings::import_settings_json(&text) {
            Ok(imported) => {
                self.settings = imported;
                self.editor.sync_needed = true;
                self.ws.view_dirty = true;
                self.status_message = "Settings imported.".to_string();
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed importing settings JSON");
                self.status_message = e;
            }
        }
    }

    pub fn open_config_folder(&mut self) {
        let dir = crate::core::platform::app_config_dir("");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            tracing::warn!(dir = %dir.display(), error = %e, "Failed creating config directory");
            self.status_message = format!("Failed to open configuration folder: {e}");
            return;
        }
        if let Err(e) = open::that(&dir) {
            tracing::warn!(dir = %dir.display(), error = %e, "Failed opening configuration folder");
            self.status_message = format!("Failed to open configuration folder: {e}");
        }
    }

    pub fn export_full_config_zip_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("krate_config_backup.zip")
            .add_filter("ZIP Archive", &["zip"])
            .save_file()
        else {
            return;
        };
        match export_full_config_zip(&self.settings, &path) {
            Ok(cnt) => {
                self.status_message = format!("Exported full config backup ({cnt} files).");
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed exporting config backup ZIP");
                self.status_message = e;
            }
        }
    }

    pub fn import_full_config_zip_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("ZIP Archive", &["zip"])
            .pick_file()
        else {
            return;
        };
        match import_full_config_zip(&path) {
            Ok((imported, cnt)) => {
                self.settings = imported;
                self.reload_external_definitions();
                self.editor.sync_needed = true;
                self.ws.view_dirty = true;
                self.status_message = format!("Restored full config backup ({cnt} files).");
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed importing config backup ZIP");
                self.status_message = e;
            }
        }
    }

    pub fn open_logs_folder(&mut self) {
        let log_dir = default_logs_dir();
        if let Err(e) = std::fs::create_dir_all(&log_dir) {
            tracing::warn!(path = %log_dir.display(), error = %e, "Failed to create log dir");
            self.status_message = format!("Failed to open logs folder: {e}");
        } else if let Err(e) = open::that(&log_dir) {
            tracing::warn!(path = %log_dir.display(), error = %e, "Failed to open log dir");
            self.status_message = format!("Failed to open logs folder: {e}");
        }
    }

    pub fn toggle_windows_explorer_menu(&mut self, enable: bool) {
        match register_windows_explorer_menu(enable) {
            Ok(()) => {
                self.status_message = if enable {
                    "Explorer context menu registered.".to_string()
                } else {
                    "Explorer context menu removed.".to_string()
                };
            }
            Err(e) => {
                tracing::warn!(enable, error = %e, "Failed updating Explorer context menu");
                self.status_message = e;
            }
        }
    }

    pub fn pick_favorite_directory_dialog(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.settings.presets.favorite_directory = Some(dir.display().to_string());
        }
    }

    pub fn add_library_include_dir_dialog(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder()
            && !self.settings.io.library_include_dirs.contains(&dir)
        {
            self.settings.io.library_include_dirs.push(dir);
        }
    }
}

