pub mod tag_config;
mod ui_prefs;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::actions::{ActionGroup, default_action_groups};
use crate::core::i18n::Locale;
use crate::core::numbering::NumberingOptions;

pub use tag_config::{FieldMappingRule, Id3v2Encoding, TagConfig, TagFamily, TagFamilyFlags};
pub use ui_prefs::{
    ColumnDef, ColumnId, FieldSize, GENRE_PRESETS, TagInputKind, TagPanelFieldDef, ThemeMode,
    ViewRefreshOpts, default_column_defs, default_tag_panel_fields, legacy_default_tag_panel_fields,
};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FilterHistoryEntry {
    pub name: String,
    pub filter: String,
    pub description: String,
}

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
    #[serde(default)]
    pub filter_entries: Vec<FilterHistoryEntry>,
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
    #[serde(default = "default_true")]
    pub cover_keep_aspect_ratio: bool,
    pub tag_config: TagConfig,
    pub preserve_mtime: bool,
    pub field_mappings: Vec<FieldMappingRule>,
    pub pattern_history: Vec<String>,
    pub favorite_patterns: Vec<String>,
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
            filter_entries: Vec::new(),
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
            cover_keep_aspect_ratio: true,
            tag_config: TagConfig::default(),
            preserve_mtime: false,
            field_mappings: Vec::new(),
            pattern_history: Vec::new(),
            favorite_patterns: vec![
                "%track% - %artist% - %title%".to_string(),
                "%artist%/[%year% - ]%album%/$num(%track%,2) - %title%".to_string(),
            ],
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
        if self.tag_panel_fields.is_empty()
            || self.tag_panel_fields == legacy_default_tag_panel_fields()
        {
            self.tag_panel_fields = default_tag_panel_fields();
        }
        if self.filter_entries.is_empty() && !self.filter_history.is_empty() {
            self.filter_entries = self
                .filter_history
                .iter()
                .map(|q| FilterHistoryEntry {
                    name: String::new(),
                    filter: q.clone(),
                    description: String::new(),
                })
                .collect();
        }
    }

    pub fn sync_filter_history_strings(&mut self) {
        self.filter_history = self
            .filter_entries
            .iter()
            .map(|e| e.filter.trim())
            .filter(|f| !f.is_empty())
            .map(str::to_string)
            .take(50)
            .collect();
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
        if let Some(pos) = self.filter_entries.iter().position(|e| e.filter == trimmed) {
            // Preserve user-curated named/described presets in their manual order;
            // move unnamed ad-hoc history queries to the top.
            let is_unnamed = self.filter_entries[pos].name.trim().is_empty()
                && self.filter_entries[pos].description.trim().is_empty();
            if is_unnamed && pos > 0 {
                let entry = self.filter_entries.remove(pos);
                self.filter_entries.insert(0, entry);
            }
        } else {
            self.filter_entries.insert(
                0,
                FilterHistoryEntry {
                    name: String::new(),
                    filter: trimmed.to_string(),
                    description: String::new(),
                },
            );
            // Cap unnamed history entries at 25 while never pruning named/described presets.
            let mut unnamed_seen = 0usize;
            self.filter_entries.retain(|e| {
                let is_unnamed = e.name.trim().is_empty() && e.description.trim().is_empty();
                if !is_unnamed {
                    return true;
                }
                unnamed_seen += 1;
                unnamed_seen <= 25
            });
        }
        self.sync_filter_history_strings();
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

