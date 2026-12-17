use serde::{Deserialize, Serialize};

use crate::core::actions::{ActionGroup, default_action_groups};
use crate::core::i18n::Locale;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColumnId {
    Dirty,
    FileName,
    Title,
    Artist,
    Album,
    AlbumArtist,
    Composer,
    Year,
    Track,
    Genre,
    Duration,
    Bitrate,
    Format,
}

impl ColumnId {
    pub const DEFAULT_ORDER: [ColumnId; 13] = [
        ColumnId::Dirty,
        ColumnId::FileName,
        ColumnId::Title,
        ColumnId::Artist,
        ColumnId::Album,
        ColumnId::Year,
        ColumnId::Track,
        ColumnId::Genre,
        ColumnId::Duration,
        ColumnId::Bitrate,
        ColumnId::AlbumArtist,
        ColumnId::Composer,
        ColumnId::Format,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ColumnId::Dirty => "Mod.",
            ColumnId::FileName => "Filename",
            ColumnId::Title => "Title",
            ColumnId::Artist => "Artist",
            ColumnId::Album => "Album",
            ColumnId::AlbumArtist => "Album Artist",
            ColumnId::Composer => "Composer",
            ColumnId::Year => "Year",
            ColumnId::Track => "Track",
            ColumnId::Genre => "Genre",
            ColumnId::Duration => "Length",
            ColumnId::Bitrate => "Bitrate",
            ColumnId::Format => "Format",
        }
    }

    pub fn default_width(self) -> f32 {
        match self {
            ColumnId::Dirty => 42.0,
            ColumnId::FileName => 220.0,
            ColumnId::Title => 190.0,
            ColumnId::Artist => 165.0,
            ColumnId::Album => 165.0,
            ColumnId::AlbumArtist => 150.0,
            ColumnId::Composer => 140.0,
            ColumnId::Year => 64.0,
            ColumnId::Track => 60.0,
            ColumnId::Genre => 110.0,
            ColumnId::Duration => 62.0,
            ColumnId::Bitrate => 82.0,
            ColumnId::Format => 76.0,
        }
    }

    pub fn default_visible(self) -> bool {
        !matches!(
            self,
            ColumnId::AlbumArtist | ColumnId::Composer | ColumnId::Format
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnConfig {
    pub id: ColumnId,
    pub visible: bool,
    pub width: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Dark => "Dark",
            ThemeMode::Light => "Light",
            ThemeMode::System => "System",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub columns: Vec<ColumnConfig>,
    pub tag_to_filename_pattern: String,
    pub filename_to_tag_pattern: String,
    pub pad_track_in_pattern: bool,
    pub last_folder: Option<String>,
    pub editor_panel_width: f32,
    pub show_only_dirty: bool,
    pub use_id3v23: bool,
    pub remove_legacy_tags: bool,
    pub locale: Locale,
    pub action_groups: Vec<ActionGroup>,
}

impl Default for AppSettings {
    fn default() -> Self {
        let columns = ColumnId::DEFAULT_ORDER
            .iter()
            .map(|&id| ColumnConfig {
                id,
                visible: id.default_visible(),
                width: id.default_width(),
            })
            .collect();

        Self {
            theme: ThemeMode::Dark,
            columns,
            tag_to_filename_pattern: "%track% - %artist% - %title%".to_string(),
            filename_to_tag_pattern: "%track% - %artist% - %title%".to_string(),
            pad_track_in_pattern: true,
            last_folder: None,
            editor_panel_width: 310.0,
            show_only_dirty: false,
            use_id3v23: false,
            remove_legacy_tags: false,
            locale: Locale::En,
            action_groups: default_action_groups(),
        }
    }
}

impl AppSettings {
    /// Ensures any newly added ColumnId variants exist in persisted settings.
    pub fn normalize(&mut self) {
        for &id in &ColumnId::DEFAULT_ORDER {
            if !self.columns.iter().any(|c| c.id == id) {
                self.columns.push(ColumnConfig {
                    id,
                    visible: id.default_visible(),
                    width: id.default_width(),
                });
            }
        }
        if self.editor_panel_width < 220.0 {
            self.editor_panel_width = 310.0;
        }
        if self.action_groups.is_empty() {
            self.action_groups = default_action_groups();
        }
    }

    pub fn reset_columns(&mut self) {
        self.columns = ColumnId::DEFAULT_ORDER
            .iter()
            .map(|&id| ColumnConfig {
                id,
                visible: id.default_visible(),
                width: id.default_width(),
            })
            .collect();
    }
}

