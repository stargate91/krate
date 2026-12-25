use crate::core::config_backup::{export_full_config_zip, import_full_config_zip};
use crate::core::export::load_export_templates;
use crate::core::settings::AppSettings;
use crate::core::src_script::load_src_scripts;
use crate::core::websources::{default_websources_dir, load_web_sources};
use crate::ui::KrateApp;

impl KrateApp {
    pub fn reload_web_sources_and_scripts(&mut self) {
        self.dialogs.web_sources = load_web_sources(None);
        self.dialogs.src_scripts = load_src_scripts(&default_websources_dir());
    }

    pub fn reload_external_definitions(&mut self) {
        self.dialogs.export_templates = load_export_templates(None);
        self.reload_web_sources_and_scripts();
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
            Ok(json) => {
                let _ = std::fs::write(path, json);
                self.status_message = "Settings exported.".to_string();
            }
            Err(e) => self.status_message = e,
        }
    }

    pub fn import_settings_json_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        match AppSettings::import_settings_json(&text) {
            Ok(mut imported) => {
                imported.load_user_mta_actions();
                self.settings = imported;
                self.editor_sync_needed = true;
                self.ws.view_dirty = true;
                self.status_message = "Settings imported.".to_string();
            }
            Err(e) => self.status_message = e,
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
            Err(e) => self.status_message = e,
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
                self.editor_sync_needed = true;
                self.ws.view_dirty = true;
                self.status_message = format!("Restored full config backup ({cnt} files).");
            }
            Err(e) => self.status_message = e,
        }
    }
}

