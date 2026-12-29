use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::core::actions::{BatchAction, CoverBatchAction};
use crate::core::bandcamp::BandcampSearchOptions;
use crate::core::discogs::DiscogsSearchMode;
use crate::core::export::{ExportFormat, PlaylistOptions};
use crate::core::itunes::ItunesSearchOptions;
use crate::core::online_types::{CoverResolution, OnlineImportFields, OnlineProvider};

use super::{LibraryDb, unix_now_secs};

pub const UI_PREF_ONLINE_DIALOG: &str = "online_dialog";
pub const UI_PREF_EXPORT_DIALOG: &str = "export_dialog";
pub const UI_PREF_BATCH_DIALOG: &str = "batch_dialog";
pub const UI_PREF_PLAYER: &str = "player";
pub const UI_PREF_LAST_EDIT_FIELD: &str = "last_clicked_edit_field";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineDialogPrefs {
    pub provider: OnlineProvider,
    pub cover_resolution: CoverResolution,
    pub fetch_all_covers: bool,
    pub fetch_cover: bool,
    pub apply_cover: bool,
    pub discogs_mode: DiscogsSearchMode,
    pub itunes_opts: ItunesSearchOptions,
    pub bandcamp_opts: BandcampSearchOptions,
    pub import_fields: OnlineImportFields,
    #[serde(default)]
    pub cover_max_v1: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportDialogPrefs {
    pub tab: usize,
    pub playlist_opts: PlaylistOptions,
    pub format: ExportFormat,
    pub custom_header: String,
    pub custom_row: String,
    pub custom_footer: String,
    pub per_file: bool,
    pub per_file_expr: String,
    pub append: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchDialogPrefs {
    pub tab_index: usize,
    pub custom_target: String,
    pub case: BatchAction,
    pub trim: BatchAction,
    pub replace: BatchAction,
    pub regex: BatchAction,
    pub format: BatchAction,
    pub guess: BatchAction,
    pub codepage: BatchAction,
    pub import_text: BatchAction,
    pub cleanup: BatchAction,
    pub export_is_playlist: bool,
    pub playlist_step: BatchAction,
    pub export_step: BatchAction,
    pub cover: CoverBatchAction,
    pub selected_group_idx: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PlayerPrefs {
    pub volume: f32,
}

impl LibraryDb {
    pub fn set_ui_pref<T: Serialize>(&self, key: &str, val: &T) -> Result<(), String> {
        let json = serde_json::to_string(val)
            .map_err(|e| format!("Serialize ui_pref '{key}' failed: {e}"))?;
        let now = unix_now_secs();
        self.conn
            .execute(
                "INSERT INTO ui_prefs (key, value_json, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET
                     value_json = excluded.value_json,
                     updated_at = excluded.updated_at",
                params![key, json, now],
            )
            .map_err(|e| format!("Failed saving ui_pref '{key}': {e}"))?;
        Ok(())
    }

    pub fn get_ui_pref<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let raw: Option<String> = self
            .conn
            .prepare_cached("SELECT value_json FROM ui_prefs WHERE key = ?1")
            .ok()?
            .query_row(params![key], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        let json = raw?;
        match serde_json::from_str(&json) {
            Ok(v) => Some(v),
            Err(e) => {
                tracing::warn!(key, error = %e, "Failed deserializing ui_pref; ignoring");
                None
            }
        }
    }
}

