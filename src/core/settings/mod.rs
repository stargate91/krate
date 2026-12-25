pub mod tag_config;
mod ui_prefs;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::actions::{ActionGroup, default_action_groups};
use crate::core::i18n::Locale;
use crate::core::numbering::NumberingOptions;

pub use tag_config::{FieldMappingRule, Id3v2Encoding, TagConfig, TagFamily, TagFamilyFlags};
pub use ui_prefs::{
    ColumnDef, ColumnId, FieldSize, TagInputKind, TagPanelFieldDef, ThemeMode, ViewRefreshOpts,
    default_column_defs, default_tag_panel_fields,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalToolDef {
    pub name: String,
    pub executable: String,
    pub args_template: String,
    pub for_all_selected: bool,
}

pub fn default_filename_char_replacements() -> Vec<(String, String)> {
    ["<", ">", ":", "\"", "/", "\\", "|", "?", "*"]
        .into_iter()
        .map(|c| (c.to_string(), "_".to_string()))
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub column_defs: Vec<ColumnDef>,
    pub tag_panel_fields: Vec<TagPanelFieldDef>,
    pub custom_genres: Vec<String>,
    pub use_only_custom_genres: bool,
    pub show_filter_bar: bool,
    pub filter_auto_apply: bool,
    pub filter_history: Vec<String>,
    pub tag_to_filename_pattern: String,
    pub filename_to_tag_pattern: String,
    pub f2f_from_pattern: String,
    pub f2f_to_pattern: String,
    pub t2t_target_field: String,
    pub t2t_pattern: String,
    pub text_to_tag_pattern: String,
    pub pad_track_in_pattern: bool,
    pub prune_empty_dirs_on_move: bool,
    pub move_companion_files_on_rename: bool,
    pub filename_char_replacements: Vec<(String, String)>,
    pub last_folder: Option<String>,
    pub reload_last_folder_on_startup: bool,
    pub scan_subdirectories: bool,
    pub auto_save_on_batch: bool,
    pub auto_save_on_selection_change: bool,
    pub show_tag_panel: bool,
    pub natural_sorting: bool,
    pub show_grid_lines: bool,
    pub recent_folders: Vec<String>,
    pub favorite_directory: Option<String>,
    pub list_chapters_as_files: bool,
    pub library_enabled: bool,
    pub library_include_dirs: Vec<std::path::PathBuf>,
    pub editor_panel_width: f32,
    pub show_only_dirty: bool,
    pub tag_config: TagConfig,
    pub preserve_mtime: bool,
    pub field_mappings: Vec<FieldMappingRule>,
    pub pattern_history: Vec<String>,
    pub favorite_patterns: Vec<String>,
    pub discogs_token: String,
    pub acoustid_api_key: String,
    pub discogs_fetch_all_covers: bool,
    pub external_tools: Vec<ExternalToolDef>,
    pub playlist_batch_pattern: String,
    pub locale: Locale,
    pub action_groups: Vec<ActionGroup>,
    pub numbering_options: NumberingOptions,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            column_defs: default_column_defs(),
            tag_panel_fields: default_tag_panel_fields(),
            custom_genres: Vec::new(),
            use_only_custom_genres: false,
            show_filter_bar: true,
            filter_auto_apply: true,
            filter_history: Vec::new(),
            tag_to_filename_pattern: "%track% - %artist% - %title%".to_string(),
            filename_to_tag_pattern: "%track% - %artist% - %title%".to_string(),
            f2f_from_pattern: "%track% - %artist% - %title%".to_string(),
            f2f_to_pattern: "%artist% - %track% - %title%".to_string(),
            t2t_target_field: "ALBUMARTIST".to_string(),
            t2t_pattern: "%artist%".to_string(),
            text_to_tag_pattern: "%artist%;%album%;%track%;%title%".to_string(),
            pad_track_in_pattern: true,
            prune_empty_dirs_on_move: false,
            move_companion_files_on_rename: false,
            filename_char_replacements: default_filename_char_replacements(),
            last_folder: None,
            reload_last_folder_on_startup: false,
            scan_subdirectories: true,
            auto_save_on_batch: false,
            auto_save_on_selection_change: false,
            show_tag_panel: true,
            natural_sorting: false,
            show_grid_lines: true,
            recent_folders: Vec::new(),
            favorite_directory: None,
            list_chapters_as_files: false,
            library_enabled: true,
            library_include_dirs: Vec::new(),
            editor_panel_width: 310.0,
            show_only_dirty: false,
            tag_config: TagConfig::default(),
            preserve_mtime: false,
            field_mappings: Vec::new(),
            pattern_history: Vec::new(),
            favorite_patterns: vec![
                "%track% - %artist% - %title%".to_string(),
                "%artist%/[%year% - ]%album%/$num(%track%,2) - %title%".to_string(),
            ],
            discogs_token: String::new(),
            acoustid_api_key: String::new(),
            discogs_fetch_all_covers: true,
            external_tools: Vec::new(),
            playlist_batch_pattern: "%album%.m3u8".to_string(),
            locale: Locale::En,
            action_groups: default_action_groups(),
            numbering_options: NumberingOptions::default(),
        }
    }
}

impl AppSettings {
    /// Pure in-memory normalization (performs no filesystem I/O).
    pub fn normalize(&mut self) {
        if self.editor_panel_width < 220.0 {
            tracing::warn!(width = self.editor_panel_width, "Invalid editor_panel_width; resetting to 310.0");
            self.editor_panel_width = 310.0;
        }
        if self.column_defs.is_empty() {
            tracing::warn!("Settings column_defs was empty; restoring defaults");
            self.column_defs = default_column_defs();
        }
        if self.tag_panel_fields.is_empty() {
            tracing::warn!("Settings tag_panel_fields was empty; restoring defaults");
            self.tag_panel_fields = default_tag_panel_fields();
        }
    }

    pub fn record_pattern_history(&mut self, pattern: &str) {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            return;
        }
        self.pattern_history.retain(|p| p != trimmed);
        self.pattern_history.insert(0, trimmed.to_string());
        self.pattern_history.truncate(12);
    }

    pub fn record_filter_history(&mut self, query: &str) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return;
        }
        self.filter_history.retain(|q| q != trimmed);
        self.filter_history.insert(0, trimmed.to_string());
        self.filter_history.truncate(15);
    }

    pub fn record_recent_folder(&mut self, folder: &Path) {
        let s = folder.display().to_string();
        if s.trim().is_empty() {
            return;
        }
        self.recent_folders.retain(|f| !f.eq_ignore_ascii_case(&s));
        self.recent_folders.insert(0, s);
        self.recent_folders.truncate(10);
    }

    pub fn reset_columns(&mut self) {
        self.column_defs = default_column_defs();
    }

    pub fn export_settings_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Settings serialize error: {e}"))
    }

    pub fn import_settings_json(json: &str) -> Result<Self, String> {
        let mut parsed: Self =
            serde_json::from_str(json).map_err(|e| format!("Settings JSON error: {e}"))?;
        parsed.normalize();
        Ok(parsed)
    }
}

impl<'a> From<&'a AppSettings> for ViewRefreshOpts<'a> {
    fn from(s: &'a AppSettings) -> Self {
        Self {
            show_filter_bar: s.show_filter_bar,
            show_only_dirty: s.show_only_dirty,
            column_defs: &s.column_defs,
            natural_sorting: s.natural_sorting,
        }
    }
}

