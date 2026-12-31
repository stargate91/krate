use crate::ui::KrateApp;

impl KrateApp {
    pub fn reload_web_sources_and_scripts(&mut self) {
        self.definitions.reload_web_sources();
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

