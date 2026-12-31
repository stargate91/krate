use serde::{Deserialize, Serialize};

use crate::core::i18n::Locale;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColumnId {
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
    Modified,
    Format,
    TagTypes,
}

impl ColumnId {
    pub const DEFAULT_ORDER: [ColumnId; 14] = [
        ColumnId::FileName,
        ColumnId::Title,
        ColumnId::Artist,
        ColumnId::Album,
        ColumnId::Year,
        ColumnId::Track,
        ColumnId::Genre,
        ColumnId::Duration,
        ColumnId::Bitrate,
        ColumnId::Modified,
        ColumnId::AlbumArtist,
        ColumnId::Composer,
        ColumnId::Format,
        ColumnId::TagTypes,
    ];

    pub fn label(self) -> &'static str {
        match self {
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
            ColumnId::Modified => "Modified",
            ColumnId::Format => "Format",
            ColumnId::TagTypes => "Tag",
        }
    }

    pub fn default_width(self) -> f32 {
        match self {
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
            ColumnId::Modified => 145.0,
            ColumnId::Format => 76.0,
            ColumnId::TagTypes => 110.0,
        }
    }

    pub fn default_value_pattern(self) -> &'static str {
        match self {
            ColumnId::FileName => "%_filename_ext%",
            ColumnId::Title => "%title%",
            ColumnId::Artist => "%artist%",
            ColumnId::Album => "%album%",
            ColumnId::AlbumArtist => "%albumartist%",
            ColumnId::Composer => "%composer%",
            ColumnId::Year => "%year%",
            ColumnId::Track => "%track%",
            ColumnId::Genre => "%genre%",
            ColumnId::Duration => "%_length%",
            ColumnId::Bitrate => "%_bitrate%",
            ColumnId::Modified => "%_file_mod_datetime%",
            ColumnId::Format => "%_codec%",
            ColumnId::TagTypes => "%_tag%",
        }
    }

    pub fn default_visible(self) -> bool {
        !matches!(
            self,
            ColumnId::AlbumArtist | ColumnId::Composer | ColumnId::Format | ColumnId::TagTypes
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColumnDef {
    pub id: String,
    pub name: String,
    pub value_pattern: String,
    pub edit_field: Option<String>,
    pub sort_pattern: Option<String>,
    pub numeric_sort: bool,
    pub visible: bool,
    pub width: f32,
    pub builtin_id: Option<ColumnId>,
}

impl ColumnDef {
    pub fn from_builtin(id: ColumnId, visible: bool, width: f32) -> Self {
        let (edit_field, numeric_sort) = match id {
            ColumnId::FileName => (Some("_FILENAME"), false),
            ColumnId::Title => (Some("TITLE"), false),
            ColumnId::Artist => (Some("ARTIST"), false),
            ColumnId::Album => (Some("ALBUM"), false),
            ColumnId::AlbumArtist => (Some("ALBUMARTIST"), false),
            ColumnId::Composer => (Some("COMPOSER"), false),
            ColumnId::Year => (Some("YEAR"), false),
            ColumnId::Track => (Some("TRACK"), true),
            ColumnId::Genre => (Some("GENRE"), false),
            ColumnId::Duration => (None, true),
            ColumnId::Bitrate => (None, true),
            ColumnId::Modified => (None, false),
            ColumnId::Format => (None, false),
            ColumnId::TagTypes => (None, false),
        };
        Self {
            id: format!("builtin:{id:?}"),
            name: id.label().to_string(),
            value_pattern: id.default_value_pattern().to_string(),
            edit_field: edit_field.map(str::to_string),
            sort_pattern: None,
            numeric_sort,
            visible,
            width,
            builtin_id: Some(id),
        }
    }
}

pub fn default_column_defs() -> Vec<ColumnDef> {
    ColumnId::DEFAULT_ORDER
        .iter()
        .map(|&id| ColumnDef::from_builtin(id, id.default_visible(), id.default_width()))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TagInputKind {
    Text,
    Multiline,
    Checkbox,
    GenreCombo,
    Heading,
    ReadOnlyInfo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldSize {
    Full,
    Half,
    #[serde(alias = "Third")]
    Small,
}

impl FieldSize {
    pub fn row_weight(self) -> f32 {
        match self {
            FieldSize::Full => 1.0,
            FieldSize::Half => 0.48,
            FieldSize::Small => 0.26,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagPanelFieldDef {
    pub label: String,
    pub field_name: String,
    pub kind: TagInputKind,
    pub size: FieldSize,
    pub visible: bool,
    pub desired_rows: u8,
    pub default_value: String,
}

pub fn default_tag_panel_fields() -> Vec<TagPanelFieldDef> {
    let mk = |label: &str, field: &str, kind: TagInputKind, size: FieldSize| TagPanelFieldDef {
        label: label.to_string(),
        field_name: field.to_string(),
        kind,
        size,
        visible: true,
        desired_rows: 1,
        default_value: String::new(),
    };
    vec![
        mk("Title", "TITLE", TagInputKind::Text, FieldSize::Full),
        mk("Artist", "ARTIST", TagInputKind::Text, FieldSize::Full),
        mk("Album", "ALBUM", TagInputKind::Text, FieldSize::Full),
        mk("Year", "YEAR", TagInputKind::Text, FieldSize::Small),
        mk("Track", "TRACK", TagInputKind::Text, FieldSize::Small),
        mk("Genre", "GENRE", TagInputKind::GenreCombo, FieldSize::Half),
        mk("Comment", "COMMENT", TagInputKind::Text, FieldSize::Full),
        mk("Album Artist", "ALBUMARTIST", TagInputKind::Text, FieldSize::Full),
        mk("Composer", "COMPOSER", TagInputKind::Text, FieldSize::Full),
        mk("Discnumber", "DISC", TagInputKind::Text, FieldSize::Small),
    ]
}

/// Previous 12-field default list, used to transparently upgrade unmodified configs.
pub fn legacy_default_tag_panel_fields() -> Vec<TagPanelFieldDef> {
    let mk = |label: &str, field: &str, kind: TagInputKind, size: FieldSize| TagPanelFieldDef {
        label: label.to_string(),
        field_name: field.to_string(),
        kind,
        size,
        visible: true,
        desired_rows: 2,
        default_value: String::new(),
    };
    vec![
        mk("Title", "TITLE", TagInputKind::Text, FieldSize::Full),
        mk("Artist", "ARTIST", TagInputKind::Text, FieldSize::Full),
        mk("Album", "ALBUM", TagInputKind::Text, FieldSize::Full),
        mk("Album Artist", "ALBUMARTIST", TagInputKind::Text, FieldSize::Full),
        mk("Composer", "COMPOSER", TagInputKind::Text, FieldSize::Full),
        mk("Year / Date", "YEAR", TagInputKind::Text, FieldSize::Full),
        mk("Genre", "GENRE", TagInputKind::GenreCombo, FieldSize::Full),
        mk("Track", "TRACK", TagInputKind::Text, FieldSize::Half),
        mk("Track Total", "TRACKTOTAL", TagInputKind::Text, FieldSize::Half),
        mk("Disc", "DISC", TagInputKind::Text, FieldSize::Half),
        mk("Disc Total", "DISCTOTAL", TagInputKind::Text, FieldSize::Half),
        mk("Comment", "COMMENT", TagInputKind::Multiline, FieldSize::Full),
    ]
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

/// Built-in genre presets shown in the tag editor genre combo unless `use_only_custom_genres` is set.
pub const GENRE_PRESETS: &[&str] = &[
    "Alternative",
    "Ambient",
    "Blues",
    "Classical",
    "Country",
    "Dance",
    "Electronic",
    "Folk",
    "Funk",
    "Hip-Hop",
    "House",
    "Indie",
    "Jazz",
    "Metal",
    "Pop",
    "Punk",
    "R&B",
    "Reggae",
    "Rock",
    "Soul",
    "Soundtrack",
    "Synthwave",
    "Techno",
];

/// Borrowed view/filter/sort settings needed by `WorkspaceState::refresh_visible_view`,
/// decoupling workspace view updates from unrelated `AppSettings` fields.
pub struct ViewRefreshOpts<'a> {
    pub show_filter_bar: bool,
    pub show_only_dirty: bool,
    pub column_defs: &'a [ColumnDef],
    pub natural_sorting: bool,
}

fn default_true() -> bool {
    true
}

fn default_editor_panel_width() -> f32 {
    310.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub theme: ThemeMode,
    pub locale: Locale,
    pub column_defs: Vec<ColumnDef>,
    pub tag_panel_fields: Vec<TagPanelFieldDef>,
    pub show_filter_bar: bool,
    pub filter_auto_apply: bool,
    pub show_tag_panel: bool,
    pub natural_sorting: bool,
    pub show_grid_lines: bool,
    #[serde(default = "default_editor_panel_width")]
    pub editor_panel_width: f32,
    pub show_only_dirty: bool,
    #[serde(default = "default_true")]
    pub cover_keep_aspect_ratio: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            locale: Locale::En,
            column_defs: default_column_defs(),
            tag_panel_fields: default_tag_panel_fields(),
            show_filter_bar: true,
            filter_auto_apply: true,
            show_tag_panel: true,
            natural_sorting: false,
            show_grid_lines: true,
            editor_panel_width: 310.0,
            show_only_dirty: false,
            cover_keep_aspect_ratio: true,
        }
    }
}

impl UiSettings {
    pub fn normalize(&mut self) {
        if self.editor_panel_width < 220.0 {
            tracing::warn!(
                width = self.editor_panel_width,
                "Invalid editor_panel_width; resetting to 310.0"
            );
            self.editor_panel_width = 310.0;
        }
        if self.column_defs.is_empty() {
            tracing::warn!("Settings column_defs was empty; restoring defaults");
            self.column_defs = default_column_defs();
        } else {
            self.column_defs.retain(|c| c.id != "builtin:Dirty");
            if !self
                .column_defs
                .iter()
                .any(|c| c.builtin_id == Some(ColumnId::Modified))
            {
                self.column_defs.push(ColumnDef::from_builtin(
                    ColumnId::Modified,
                    ColumnId::Modified.default_visible(),
                    ColumnId::Modified.default_width(),
                ));
            }
        }
        if self.tag_panel_fields.is_empty()
            || self.tag_panel_fields == legacy_default_tag_panel_fields()
        {
            self.tag_panel_fields = default_tag_panel_fields();
        }
    }

    pub fn reset_columns(&mut self) {
        self.column_defs = default_column_defs();
    }
}

impl<'a> From<&'a UiSettings> for ViewRefreshOpts<'a> {
    fn from(ui: &'a UiSettings) -> Self {
        Self {
            show_filter_bar: ui.show_filter_bar,
            show_only_dirty: ui.show_only_dirty,
            column_defs: &ui.column_defs,
            natural_sorting: ui.natural_sorting,
        }
    }
}

