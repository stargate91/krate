use std::path::PathBuf;

use crate::core::library_db::{
    BatchDialogPrefs, ExportDialogPrefs, LibraryDb, OnlineDialogPrefs, UI_PREF_BATCH_DIALOG,
    UI_PREF_EXPORT_DIALOG, UI_PREF_LAST_EDIT_FIELD, UI_PREF_ONLINE_DIALOG,
};
use crate::core::settings::AppSettings;
use crate::ui::{DialogState, KrateApp};

pub struct AppPersistenceState {
    pub db: Option<LibraryDb>,
}

impl AppPersistenceState {
    pub fn new(db: Option<LibraryDb>) -> Self {
        Self { db }
    }
}

pub(super) struct BootstrappedState {
    pub db: Option<LibraryDb>,
    pub settings: AppSettings,
}

pub(super) fn bootstrap_app_state(
    dialogs: &mut DialogState,
    last_clicked_edit_field: &mut String,
) -> BootstrappedState {
    let mut state_db = match LibraryDb::open(&crate::core::platform::default_library_db_path()) {
        Ok(db) => Some(db),
        Err(e) => {
            tracing::warn!(error = %e, "Failed opening state SQLite DB; running without DB state persistence");
            None
        }
    };

    let mut settings = if let Some(ref db) = state_db {
        match db.load_app_settings() {
            Ok(Some(loaded)) => loaded,
            Ok(None) => AppSettings::default(),
            Err(e) => {
                tracing::warn!(error = %e, "Failed loading AppSettings from SQLite; falling back to defaults");
                AppSettings::default()
            }
        }
    } else {
        AppSettings::default()
    };
    settings.normalize();

    if let Some(ref mut db) = state_db
        && matches!(db.load_app_settings(), Ok(None))
        && let Err(e) = db.save_app_settings(&settings)
    {
        tracing::warn!(error = %e, "Failed seeding initial AppSettings into SQLite");
    }

    dialogs.numbering.options = settings.patterns.numbering_options.clone();
    dialogs.export.playlist_opts = crate::core::export::PlaylistOptions {
        format: settings.playlist.format,
        relative_paths: settings.playlist.relative_paths,
        write_extended_info: settings.playlist.write_extended_info,
        title_template: settings.playlist.title_template.clone(),
    };
    crate::core::online_http::configure_http_client(&settings.network);
    if let Some(ref db) = state_db {
        apply_loaded_ui_prefs(db, dialogs, last_clicked_edit_field);
    }

    BootstrappedState {
        db: state_db,
        settings,
    }
}

pub(super) fn apply_loaded_ui_prefs(
    db: &LibraryDb,
    dialogs: &mut DialogState,
    last_clicked_edit_field: &mut String,
) {
    if let Some(p) = db.get_ui_pref::<OnlineDialogPrefs>(UI_PREF_ONLINE_DIALOG) {
        dialogs.online.apply_prefs(p);
    }
    if let Some(p) = db.get_ui_pref::<ExportDialogPrefs>(UI_PREF_EXPORT_DIALOG) {
        dialogs.export.apply_prefs(p);
    }
    if let Some(p) = db.get_ui_pref::<BatchDialogPrefs>(UI_PREF_BATCH_DIALOG) {
        dialogs.batch.apply_prefs(p);
    }
    if let Some(f) = db.get_ui_pref::<String>(UI_PREF_LAST_EDIT_FIELD)
        && !f.trim().is_empty()
    {
        *last_clicked_edit_field = f;
    }
}

impl KrateApp {
    pub fn restore_last_folder(&mut self) {
        if let Some(last) = self.settings.history.last_folder.clone() {
            let p = PathBuf::from(last);
            if p.exists() {
                self.scan_paths(vec![p], false);
            } else {
                tracing::warn!(path = %p.display(), "Configured last_folder does not exist on startup");
            }
        }
    }

    pub(super) fn persist_all_state(&mut self) {
        let online_prefs = self.dialogs.online.to_prefs();
        let export_prefs = self.dialogs.export.to_prefs();
        let batch_prefs = self.dialogs.batch.to_prefs();
        let last_edit = self.table.last_clicked_edit_field.clone();

        let Some(ref mut db) = self.persistence.db else {
            return;
        };
        if let Err(e) = db.save_app_settings(&self.settings) {
            tracing::warn!(error = %e, "Failed saving AppSettings to SQLite");
        }
        if let Err(e) = db.set_ui_pref(UI_PREF_ONLINE_DIALOG, &online_prefs) {
            tracing::warn!(error = %e, "Failed saving online dialog prefs");
        }
        if let Err(e) = db.set_ui_pref(UI_PREF_EXPORT_DIALOG, &export_prefs) {
            tracing::warn!(error = %e, "Failed saving export dialog prefs");
        }
        if let Err(e) = db.set_ui_pref(UI_PREF_BATCH_DIALOG, &batch_prefs) {
            tracing::warn!(error = %e, "Failed saving batch dialog prefs");
        }
        if let Err(e) = db.set_ui_pref(UI_PREF_LAST_EDIT_FIELD, &last_edit) {
            tracing::warn!(error = %e, "Failed saving last_clicked_edit_field");
        }
    }
}
