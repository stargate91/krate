pub mod tag_config;
mod ui_prefs;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::actions::{ActionGroup, default_action_groups};
use crate::core::export::PlaylistFormat;
use crate::core::numbering::NumberingOptions;

pub use tag_config::{
    FieldMappingRule, Id3v2Encoding, StartupDirectoryMode, TagConfig, TagFamily, TagFamilyFlags,
    TagIoSettings, default_field_mappings, default_filename_char_replacements,
};
pub use ui_prefs::{
    ColumnDef, ColumnId, FieldSize, GENRE_PRESETS, TagInputKind, TagPanelFieldDef, ThemeMode,
    UiSettings, ViewRefreshOpts, default_column_defs, default_tag_panel_fields,
    legacy_default_tag_panel_fields,
};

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PatternToolSettings {
    pub tag_to_filename_pattern: String,
    pub filename_to_tag_pattern: String,
    pub f2f_from_pattern: String,
    pub f2f_to_pattern: String,
    pub t2t_target_field: String,
    pub t2t_pattern: String,
    pub text_to_tag_pattern: String,
    pub pad_track_in_pattern: bool,
    pub playlist_batch_pattern: String,
    pub numbering_options: NumberingOptions,
}

impl Default for PatternToolSettings {
    fn default() -> Self {
        Self {
            tag_to_filename_pattern: "%track% - %artist% - %title%".to_string(),
            filename_to_tag_pattern: "%track% - %artist% - %title%".to_string(),
            f2f_from_pattern: "%track% - %artist% - %title%".to_string(),
            f2f_to_pattern: "%artist% - %track% - %title%".to_string(),
            t2t_target_field: "ALBUMARTIST".to_string(),
            t2t_pattern: "%artist%".to_string(),
            text_to_tag_pattern: "%artist%;%album%;%track%;%title%".to_string(),
            pad_track_in_pattern: true,
            playlist_batch_pattern: "%album%.m3u8".to_string(),
            numbering_options: NumberingOptions::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UserPresetSettings {
    pub custom_genres: Vec<String>,
    pub use_only_custom_genres: bool,
    pub action_groups: Vec<ActionGroup>,
    pub external_tools: Vec<ExternalToolDef>,
    pub favorite_directory: Option<String>,
    pub favorite_patterns: Vec<String>,
}

impl Default for UserPresetSettings {
    fn default() -> Self {
        Self {
            custom_genres: Vec::new(),
            use_only_custom_genres: false,
            action_groups: default_action_groups(),
            external_tools: Vec::new(),
            favorite_directory: None,
            favorite_patterns: vec![
                "%track% - %artist% - %title%".to_string(),
                "%artist%/[%year% - ]%album%/$num(%track%,2) - %title%".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MruHistorySettings {
    pub last_folder: Option<String>,
    pub recent_folders: Vec<String>,
    pub filter_history: Vec<String>,
    pub filter_entries: Vec<FilterHistoryEntry>,
    pub pattern_history: Vec<String>,
}

impl MruHistorySettings {
    pub fn normalize(&mut self) {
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
}

fn default_true_settings() -> bool {
    true
}

fn default_timeout_secs() -> u64 {
    15
}

fn default_playlist_filename() -> String {
    "%album%.m3u8".to_string()
}

fn default_playlist_title() -> String {
    "%artist% - %title%".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    #[serde(default = "default_true_settings")]
    pub show_dir_in_window_title: bool,
    #[serde(default = "default_true_settings")]
    pub auto_select_next_on_inline_edit: bool,
    pub window_title_pattern: String,
    #[serde(default = "default_true_settings")]
    pub autocomplete_in_tag_panel: bool,
    pub auto_select_files: bool,
    #[serde(default = "default_true_settings")]
    pub keep_moved_files_in_list: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            show_dir_in_window_title: true,
            auto_select_next_on_inline_edit: true,
            window_title_pattern: String::new(),
            autocomplete_in_tag_panel: true,
            auto_select_files: false,
            keep_moved_files_in_list: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MessageSettings {
    #[serde(default = "default_true_settings")]
    pub confirm_delete_files: bool,
    #[serde(default = "default_true_settings")]
    pub confirm_remove_tags: bool,
    #[serde(default = "default_true_settings")]
    pub confirm_unsaved_changes: bool,
    pub notify_after_saving_tags: bool,
    pub notify_after_removing_tags: bool,
    pub notify_after_actions: bool,
}

impl Default for MessageSettings {
    fn default() -> Self {
        Self {
            confirm_delete_files: true,
            confirm_remove_tags: true,
            confirm_unsaved_changes: true,
            notify_after_saving_tags: false,
            notify_after_removing_tags: false,
            notify_after_actions: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkSettings {
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
    pub proxy_enabled: bool,
    pub proxy_url: String,
    pub user_agent: String,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            timeout_secs: 15,
            proxy_enabled: false,
            proxy_url: String::new(),
            user_agent: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaylistSettings {
    #[serde(default = "default_playlist_filename")]
    pub default_filename_pattern: String,
    pub format: PlaylistFormat,
    #[serde(default = "default_true_settings")]
    pub relative_paths: bool,
    #[serde(default = "default_true_settings")]
    pub write_extended_info: bool,
    #[serde(default = "default_playlist_title")]
    pub title_template: String,
}

impl Default for PlaylistSettings {
    fn default() -> Self {
        Self {
            default_filename_pattern: default_playlist_filename(),
            format: PlaylistFormat::M3u8,
            relative_paths: true,
            write_extended_info: true,
            title_template: default_playlist_title(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    #[serde(flatten)]
    pub ui: UiSettings,
    #[serde(flatten)]
    pub io: TagIoSettings,
    #[serde(flatten)]
    pub patterns: PatternToolSettings,
    #[serde(flatten)]
    pub presets: UserPresetSettings,
    #[serde(flatten)]
    pub history: MruHistorySettings,
    #[serde(flatten)]
    pub general: GeneralSettings,
    #[serde(flatten)]
    pub messages: MessageSettings,
    #[serde(flatten)]
    pub network: NetworkSettings,
    #[serde(flatten)]
    pub playlist: PlaylistSettings,
}

impl AppSettings {
    /// Pure in-memory normalization (performs no filesystem I/O).
    pub fn normalize(&mut self) {
        self.ui.normalize();
        self.history.normalize();
    }

    pub fn sync_filter_history_strings(&mut self) {
        self.history.sync_filter_history_strings();
    }

    pub fn record_pattern_history(&mut self, pattern: &str) {
        self.history.record_pattern_history(pattern);
    }

    pub fn record_filter_history(&mut self, query: &str) {
        self.history.record_filter_history(query);
    }

    pub fn record_recent_folder(&mut self, folder: &Path) {
        self.history.record_recent_folder(folder);
    }

    pub fn reset_columns(&mut self) {
        self.ui.reset_columns();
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
        ViewRefreshOpts::from(&s.ui)
    }
}
