mod drafts;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::core::library_db::{
    BatchDialogPrefs, ExportDialogPrefs, LibraryDb, OnlineDialogPrefs, PlayerPrefs, TagDraftRecord,
    UI_PREF_BATCH_DIALOG, UI_PREF_EXPORT_DIALOG, UI_PREF_LAST_EDIT_FIELD, UI_PREF_ONLINE_DIALOG,
    UI_PREF_PLAYER, WorkspaceSessionRecord, normalize_path_key,
};
use crate::core::settings::AppSettings;
use crate::core::sort::SortColumnSpec;
use crate::ui::{DialogState, KrateApp};

pub struct AppPersistenceState {
    pub db: Option<LibraryDb>,
    pub db_path: Option<PathBuf>,
    pub active_drafts_cache: HashMap<String, TagDraftRecord>,
    pub persisted_draft_keys: HashSet<String>,
    pub restored_drafts_count: usize,
    pub pending_restore_selected_paths: Vec<PathBuf>,
    pub discarded_drafts_on_close: bool,
    pub last_persisted_drafts_rev: u64,
    pub last_persist_at: Instant,
}

impl AppPersistenceState {
    pub fn new(db: Option<LibraryDb>) -> Self {
        let persisted_draft_keys = db
            .as_ref()
            .and_then(|d| match d.load_tag_draft_keys() {
                Ok(keys) => Some(keys),
                Err(e) => {
                    tracing::warn!(error = %e, "Failed loading initial tag draft keys");
                    None
                }
            })
            .unwrap_or_default();
        Self {
            db_path: db.as_ref().map(|_| crate::core::platform::default_library_db_path()),
            db,
            active_drafts_cache: HashMap::new(),
            persisted_draft_keys,
            restored_drafts_count: 0,
            pending_restore_selected_paths: Vec::new(),
            discarded_drafts_on_close: false,
            last_persisted_drafts_rev: 1,
            last_persist_at: Instant::now(),
        }
    }
}

pub(super) struct BootstrappedState {
    pub db: Option<LibraryDb>,
    pub settings: AppSettings,
    pub settings_corrupt: bool,
    pub initial_sort_stack: Option<Vec<SortColumnSpec>>,
}

fn load_legacy_ron_settings(storage: Option<&dyn eframe::Storage>) -> (AppSettings, bool) {
    let Some(raw) = storage.and_then(|s| s.get_string(eframe::APP_KEY)) else {
        return (AppSettings::default(), false);
    };
    if raw.trim_start().starts_with('{') {
        match AppSettings::import_settings_json(&raw) {
            Ok(parsed) => return (parsed, false),
            Err(e) => {
                tracing::error!(error = %e, "Failed to deserialize JSON AppSettings from eframe storage; falling back to defaults");
                return (AppSettings::default(), true);
            }
        }
    }
    match eframe::get_value::<AppSettings>(storage.expect("checked above"), eframe::APP_KEY) {
        Some(parsed) => (parsed, false),
        None => {
            tracing::error!("Failed to deserialize persisted AppSettings; falling back to defaults");
            (AppSettings::default(), true)
        }
    }
}

pub(super) fn bootstrap_app_state(
    storage: Option<&dyn eframe::Storage>,
    dialogs: &mut DialogState,
    player: &mut crate::core::player::AudioPreviewPlayer,
    last_clicked_edit_field: &mut String,
) -> BootstrappedState {
    let mut state_db = match LibraryDb::open(&crate::core::platform::default_library_db_path()) {
        Ok(db) => Some(db),
        Err(e) => {
            tracing::warn!(error = %e, "Failed opening state SQLite DB; running without DB state persistence");
            None
        }
    };

    let mut settings_corrupt = false;
    let mut settings = if let Some(ref db) = state_db {
        match db.load_app_settings() {
            Ok(Some(loaded)) => loaded,
            Ok(None) => {
                let (imported, corrupt) = load_legacy_ron_settings(storage);
                settings_corrupt = corrupt;
                imported
            }
            Err(e) => {
                tracing::warn!(error = %e, "Failed loading AppSettings from SQLite; falling back to defaults");
                AppSettings::default()
            }
        }
    } else {
        let (imported, corrupt) = load_legacy_ron_settings(storage);
        settings_corrupt = corrupt;
        imported
    };
    settings.normalize();

    if let Some(ref mut db) = state_db
        && matches!(db.load_app_settings(), Ok(None))
        && let Err(e) = db.save_app_settings(&settings)
    {
        tracing::warn!(error = %e, "Failed seeding initial AppSettings into SQLite");
    }

    dialogs.numbering.options = settings.patterns.numbering_options.clone();
    let mut initial_sort_stack = None;
    if let Some(ref db) = state_db {
        apply_loaded_ui_prefs(db, dialogs, player, last_clicked_edit_field);
        if let Ok(Some(sess)) = db.load_workspace_session()
            && !sess.sort_stack.is_empty()
        {
            initial_sort_stack = Some(sess.sort_stack);
        }
    }

    BootstrappedState {
        db: state_db,
        settings,
        settings_corrupt,
        initial_sort_stack,
    }
}

pub(super) fn apply_loaded_ui_prefs(
    db: &LibraryDb,
    dialogs: &mut DialogState,
    player: &mut crate::core::player::AudioPreviewPlayer,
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
    if let Some(p) = db.get_ui_pref::<PlayerPrefs>(UI_PREF_PLAYER) {
        player.set_volume(p.volume);
    }
    if let Some(f) = db.get_ui_pref::<String>(UI_PREF_LAST_EDIT_FIELD)
        && !f.trim().is_empty()
    {
        *last_clicked_edit_field = f;
    }
}

impl KrateApp {
    pub fn restore_last_workspace_session(&mut self) {
        let session = self
            .persistence
            .db
            .as_ref()
            .and_then(|db| match db.load_workspace_session() {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!(error = %e, "Failed loading workspace session");
                    None
                }
            });

        if let Some(sess) = session {
            let valid_paths: Vec<PathBuf> =
                sess.paths.into_iter().filter(|p| p.exists()).collect();
            if !valid_paths.is_empty() {
                self.ws.filter_query = sess.filter_query;
                if !sess.sort_stack.is_empty() {
                    self.ws.sort_stack = sess.sort_stack;
                }
                self.persistence.pending_restore_selected_paths = sess.selected_paths;
                self.scan_paths_with_order(valid_paths, false, sess.manual_order_mode);
                return;
            }
        }

        if let Some(last) = self.settings.history.last_folder.clone() {
            let p = PathBuf::from(last);
            if p.exists() {
                self.scan_paths(vec![p], false);
            } else {
                tracing::warn!(path = %p.display(), "Configured last_folder does not exist on startup");
            }
        }
    }

    pub(super) fn apply_pending_session_selection(&mut self) {
        if self.persistence.pending_restore_selected_paths.is_empty() {
            return;
        }
        let wanted: HashSet<String> = self
            .persistence
            .pending_restore_selected_paths
            .drain(..)
            .map(|p| normalize_path_key(&p))
            .collect();
        let mut restored_ids = HashSet::new();
        for tr in &self.ws.tracks {
            if wanted.contains(&normalize_path_key(&tr.path)) {
                restored_ids.insert(tr.id);
            }
        }
        if !restored_ids.is_empty() {
            self.ws.selected_ids = restored_ids;
            self.invalidate_selection_caches();
        }
    }

    pub(super) fn persist_all_state(&mut self) {
        self.sync_tag_drafts_to_db();

        let selected_paths: Vec<PathBuf> = self
            .ws
            .selected_tracks_in_display_order()
            .into_iter()
            .map(|t| t.path.clone())
            .collect();
        let session = WorkspaceSessionRecord {
            paths: self.last_scan_paths.clone(),
            filter_query: self.ws.filter_query.clone(),
            sort_stack: self.ws.sort_stack.clone(),
            manual_order_mode: self.ws.manual_order_mode,
            selected_paths,
        };

        let online_prefs = self.dialogs.online.to_prefs();
        let export_prefs = self.dialogs.export.to_prefs();
        let batch_prefs = self.dialogs.batch.to_prefs();
        let player_prefs = PlayerPrefs {
            volume: self.player.volume(),
        };
        let last_edit = self.table.last_clicked_edit_field.clone();

        let Some(ref mut db) = self.persistence.db else {
            return;
        };
        if let Err(e) = db.save_app_settings(&self.settings) {
            tracing::warn!(error = %e, "Failed saving AppSettings to SQLite");
        }
        if let Err(e) = db.save_workspace_session(&session) {
            tracing::warn!(error = %e, "Failed saving workspace session to SQLite");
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
        if let Err(e) = db.set_ui_pref(UI_PREF_PLAYER, &player_prefs) {
            tracing::warn!(error = %e, "Failed saving player prefs");
        }
        if let Err(e) = db.set_ui_pref(UI_PREF_LAST_EDIT_FIELD, &last_edit) {
            tracing::warn!(error = %e, "Failed saving last_clicked_edit_field");
        }
    }

    pub(super) fn maybe_persist_debounced(&mut self) {
        if self.persistence.last_persisted_drafts_rev == self.ws.drafts_rev {
            return;
        }
        if self.persistence.last_persist_at.elapsed() >= Duration::from_secs(3) {
            self.sync_tag_drafts_async();
            self.persistence.last_persisted_drafts_rev = self.ws.drafts_rev;
            self.persistence.last_persist_at = Instant::now();
        }
    }
}
