use serde::{Deserialize, Serialize};

use crate::core::actions::{ActionGroup, NumberingOptions, default_action_groups};
use crate::core::i18n::Locale;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Id3v2Encoding {
    #[default]
    V24Utf8,
    V23Utf16,
    V23Iso8859_1,
}

impl Id3v2Encoding {
    pub fn label(self) -> &'static str {
        match self {
            Id3v2Encoding::V24Utf8 => "ID3v2.4 UTF-8",
            Id3v2Encoding::V23Utf16 => "ID3v2.3 UTF-16",
            Id3v2Encoding::V23Iso8859_1 => "ID3v2.3 ISO-8859-1",
        }
    }

    pub fn is_v23(self) -> bool {
        matches!(self, Id3v2Encoding::V23Utf16 | Id3v2Encoding::V23Iso8859_1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TagFamilyFlags {
    pub id3v1: bool,
    pub id3v2: bool,
    pub ape: bool,
}

impl Default for TagFamilyFlags {
    fn default() -> Self {
        Self {
            id3v1: true,
            id3v2: true,
            ape: true,
        }
    }
}

impl TagFamilyFlags {
    pub const fn none() -> Self {
        Self {
            id3v1: false,
            id3v2: false,
            ape: false,
        }
    }
}

fn default_id3v2_lang() -> String {
    "eng".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TagConfig {
    pub read: TagFamilyFlags,
    pub write: TagFamilyFlags,
    pub remove: TagFamilyFlags,
    pub id3v2_encoding: Id3v2Encoding,
    #[serde(default = "default_id3v2_lang")]
    pub default_id3v2_lang: String,
}

impl TagConfig {
    pub fn effective_id3v2_lang(&self) -> [u8; 3] {
        let bytes: Vec<u8> = self
            .default_id3v2_lang
            .trim()
            .to_ascii_lowercase()
            .bytes()
            .filter(|b| b.is_ascii_alphabetic())
            .take(3)
            .collect();
        if bytes.len() == 3 {
            [bytes[0], bytes[1], bytes[2]]
        } else {
            *b"eng"
        }
    }
}

impl Default for TagConfig {
    fn default() -> Self {
        Self {
            read: TagFamilyFlags {
                id3v1: true,
                id3v2: true,
                ape: true,
            },
            write: TagFamilyFlags {
                id3v1: false,
                id3v2: true,
                ape: false,
            },
            remove: TagFamilyFlags {
                id3v1: false,
                id3v2: false,
                ape: false,
            },
            id3v2_encoding: Id3v2Encoding::V24Utf8,
            default_id3v2_lang: default_id3v2_lang(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TagFamily {
    Id3v2,
    Vorbis,
    Mp4,
    Ape,
    Asf,
    Matroska,
    Riff,
}

impl TagFamily {
    pub const ALL: [TagFamily; 7] = [
        TagFamily::Id3v2,
        TagFamily::Vorbis,
        TagFamily::Mp4,
        TagFamily::Ape,
        TagFamily::Asf,
        TagFamily::Matroska,
        TagFamily::Riff,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TagFamily::Id3v2 => "ID3v2",
            TagFamily::Vorbis => "Vorbis / FLAC",
            TagFamily::Mp4 => "MP4 / M4A",
            TagFamily::Ape => "APEv2",
            TagFamily::Asf => "ASF / WMA",
            TagFamily::Matroska => "Matroska / WebM",
            TagFamily::Riff => "RIFF INFO",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldMappingRule {
    pub tag_family: TagFamily,
    pub source_field: String,
    pub target_field: String,
}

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
    TagTypes,
}

impl ColumnId {
    pub const DEFAULT_ORDER: [ColumnId; 14] = [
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
        ColumnId::TagTypes,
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
            ColumnId::TagTypes => "Tag",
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
            ColumnId::TagTypes => 110.0,
        }
    }

    pub fn default_visible(self) -> bool {
        !matches!(
            self,
            ColumnId::AlbumArtist | ColumnId::Composer | ColumnId::Format | ColumnId::TagTypes
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnConfig {
    pub id: ColumnId,
    pub visible: bool,
    pub width: f32,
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
        let (value_pattern, edit_field, numeric_sort) = match id {
            ColumnId::Dirty => ("", None, false),
            ColumnId::FileName => ("%_filename_ext%", Some("_FILENAME"), false),
            ColumnId::Title => ("%title%", Some("TITLE"), false),
            ColumnId::Artist => ("%artist%", Some("ARTIST"), false),
            ColumnId::Album => ("%album%", Some("ALBUM"), false),
            ColumnId::AlbumArtist => ("%albumartist%", Some("ALBUMARTIST"), false),
            ColumnId::Composer => ("%composer%", Some("COMPOSER"), false),
            ColumnId::Year => ("%year%", Some("YEAR"), false),
            ColumnId::Track => ("%track%", Some("TRACK"), true),
            ColumnId::Genre => ("%genre%", Some("GENRE"), false),
            ColumnId::Duration => ("%_length%", None, true),
            ColumnId::Bitrate => ("%_bitrate%", None, true),
            ColumnId::Format => ("%_codec%", None, false),
            ColumnId::TagTypes => ("%_tag%", None, false),
        };
        Self {
            id: format!("builtin:{id:?}"),
            name: id.label().to_string(),
            value_pattern: value_pattern.to_string(),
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
}

fn default_multiline_rows() -> u8 {
    2
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagPanelFieldDef {
    pub label: String,
    pub field_name: String,
    pub kind: TagInputKind,
    pub size: FieldSize,
    pub visible: bool,
    #[serde(default = "default_multiline_rows")]
    pub desired_rows: u8,
    #[serde(default)]
    pub default_value: String,
}

pub fn default_tag_panel_fields() -> Vec<TagPanelFieldDef> {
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

/// Checks whether portable mode is active (`--portable` CLI arg or `krate.portable` beside exe).
pub fn detect_portable_dir() -> Option<std::path::PathBuf> {
    let has_flag = std::env::args_os().any(|a| a == "--portable");
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?.to_path_buf();
    if has_flag || exe_dir.join("krate.portable").exists() || exe_dir.join("krate_data").is_dir() {
        Some(exe_dir)
    } else {
        None
    }
}

pub fn default_library_db_path() -> std::path::PathBuf {
    if let Some(portable) = detect_portable_dir() {
        return portable.join("krate_data").join("library.db");
    }
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return std::path::PathBuf::from(appdata).join("krate").join("library.db");
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return std::path::PathBuf::from(xdg).join("krate").join("library.db");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return std::path::PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("krate")
                .join("library.db");
        }
    }
    std::path::PathBuf::from("krate_library.db")
}

#[cfg(windows)]
pub fn register_windows_explorer_menu(enable: bool) -> Result<(), String> {
    use std::process::Command;
    let exe = std::env::current_exe().map_err(|e| format!("Failed to locate exe: {e}"))?;
    let cmd_val = format!("\"{}\" \"%1\"", exe.display());
    let mut keys = vec![r"HKCU\Software\Classes\Directory\shell\Krate".to_string()];
    for ext in [
        "mp3", "flac", "ogg", "opus", "m4a", "m4b", "mp4", "aac", "wav", "aiff", "wv", "ape", "mpc",
    ] {
        keys.push(format!(
            r"HKCU\Software\Classes\SystemFileAssociations\.{ext}\shell\Krate"
        ));
    }
    for key in keys {
        if enable {
            let st1 = Command::new("reg")
                .args(["add", &key, "/ve", "/t", "REG_SZ", "/d", "Open in Krate", "/f"])
                .status()
                .map_err(|e| format!("reg.exe failed: {e}"))?;
            if !st1.success() {
                return Err("Registry write failed.".to_string());
            }
            let cmd_key = format!(r"{key}\command");
            let _ = Command::new("reg")
                .args(["add", &cmd_key, "/ve", "/t", "REG_SZ", "/d", &cmd_val, "/f"])
                .status();
        } else {
            let _ = Command::new("reg")
                .args(["delete", &key, "/f"])
                .status();
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn register_windows_explorer_menu(_enable: bool) -> Result<(), String> {
    Err("Explorer context menu integration is Windows-only.".to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalToolDef {
    pub name: String,
    pub executable: String,
    pub args_template: String,
    pub for_all_selected: bool,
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

pub fn default_filename_char_replacements() -> Vec<(String, String)> {
    ["<", ">", ":", "\"", "/", "\\", "|", "?", "*"]
        .into_iter()
        .map(|c| (c.to_string(), "_".to_string()))
        .collect()
}

fn default_true_setting() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub columns: Vec<ColumnConfig>,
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
    #[serde(default)]
    pub move_companion_files_on_rename: bool,
    #[serde(default = "default_filename_char_replacements")]
    pub filename_char_replacements: Vec<(String, String)>,
    pub last_folder: Option<String>,
    pub reload_last_folder_on_startup: bool,
    pub scan_subdirectories: bool,
    pub auto_save_on_batch: bool,
    #[serde(default)]
    pub auto_save_on_selection_change: bool,
    #[serde(default = "default_true_setting")]
    pub show_tag_panel: bool,
    #[serde(default)]
    pub natural_sorting: bool,
    #[serde(default = "default_true_setting")]
    pub show_grid_lines: bool,
    #[serde(default)]
    pub recent_folders: Vec<String>,
    pub list_chapters_as_files: bool,
    pub library_enabled: bool,
    pub library_include_dirs: Vec<std::path::PathBuf>,
    pub editor_panel_width: f32,
    pub show_only_dirty: bool,
    pub use_id3v23: bool,
    pub remove_legacy_tags: bool,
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
    #[serde(default)]
    pub numbering_options: NumberingOptions,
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
            list_chapters_as_files: false,
            library_enabled: true,
            library_include_dirs: Vec::new(),
            editor_panel_width: 310.0,
            show_only_dirty: false,
            use_id3v23: false,
            remove_legacy_tags: false,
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
        let mta_dir = crate::core::actions::default_actions_dir();
        for mta_grp in crate::core::actions::load_mta_action_groups_from_dir(&mta_dir) {
            if !self
                .action_groups
                .iter()
                .any(|g| g.name.eq_ignore_ascii_case(&mta_grp.name))
            {
                self.action_groups.push(mta_grp);
            }
        }
        if self.column_defs.is_empty() {
            self.column_defs = self
                .columns
                .iter()
                .map(|c| ColumnDef::from_builtin(c.id, c.visible, c.width))
                .collect();
        }
        for col in &mut self.column_defs {
            if col.builtin_id == Some(ColumnId::FileName) && col.edit_field.is_none() {
                col.edit_field = Some("_FILENAME".to_string());
            }
        }
        if self.tag_panel_fields.is_empty() {
            self.tag_panel_fields = default_tag_panel_fields();
        }
        if self.filename_char_replacements.is_empty() {
            self.filename_char_replacements = default_filename_char_replacements();
        }
        if self.use_id3v23 && !self.tag_config.id3v2_encoding.is_v23() {
            self.tag_config.id3v2_encoding = Id3v2Encoding::V23Utf16;
        }
    }

    pub fn sync_legacy_tag_flags_from_config(&mut self) {
        self.use_id3v23 = self.tag_config.id3v2_encoding.is_v23();
        self.remove_legacy_tags = self.tag_config.remove.id3v1 || self.tag_config.remove.ape;
    }

    pub fn sync_tag_config_from_legacy_flags(&mut self) {
        if self.use_id3v23 && !self.tag_config.id3v2_encoding.is_v23() {
            self.tag_config.id3v2_encoding = Id3v2Encoding::V23Utf16;
        } else if !self.use_id3v23 && self.tag_config.id3v2_encoding.is_v23() {
            self.tag_config.id3v2_encoding = Id3v2Encoding::V24Utf8;
        }
        self.tag_config.remove.id3v1 = self.remove_legacy_tags;
        self.tag_config.remove.ape = self.remove_legacy_tags;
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

    pub fn record_recent_folder(&mut self, folder: &std::path::Path) {
        let s = folder.display().to_string();
        if s.trim().is_empty() {
            return;
        }
        self.recent_folders.retain(|f| !f.eq_ignore_ascii_case(&s));
        self.recent_folders.insert(0, s);
        self.recent_folders.truncate(10);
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

    pub fn export_full_config_zip(&self, dest_zip: &std::path::Path) -> Result<usize, String> {
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        let json = self.export_settings_json()?;
        entries.push(("krate_settings.json".to_string(), json.into_bytes()));

        let collect_dir = |dir: std::path::PathBuf, prefix: &str, exts: &[&str], out: &mut Vec<(String, Vec<u8>)>| {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|ext| exts.iter().any(|x| ext.eq_ignore_ascii_case(x)))
                        && let Some(fname) = p.file_name().and_then(|s| s.to_str())
                        && let Ok(bytes) = std::fs::read(&p)
                    {
                        out.push((format!("{prefix}/{fname}"), bytes));
                    }
                }
            }
        };

        collect_dir(
            crate::core::export::default_export_configs_dir(),
            "export",
            &["mte", "txt"],
            &mut entries,
        );
        collect_dir(
            crate::core::websources::default_websources_dir(),
            "websources",
            &["json", "src"],
            &mut entries,
        );
        collect_dir(
            crate::core::actions::default_actions_dir(),
            "actions",
            &["mta"],
            &mut entries,
        );

        let count = entries.len();
        let zip_bytes = crate::core::zip_io::write_zip_stored(&entries);
        std::fs::write(dest_zip, zip_bytes)
            .map_err(|e| format!("Failed to write ZIP '{}': {e}", dest_zip.display()))?;
        Ok(count)
    }

    pub fn import_full_config_zip(src_zip: &std::path::Path) -> Result<(Self, usize), String> {
        let bytes = std::fs::read(src_zip)
            .map_err(|e| format!("Failed to read ZIP '{}': {e}", src_zip.display()))?;
        let entries = crate::core::zip_io::read_zip_entries(&bytes)?;
        let mut settings: Option<Self> = None;
        let mut restored = 0usize;

        for (name, data) in entries {
            let Some(rel) = crate::core::zip_io::sanitize_zip_rel_path(&name) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str == "krate_settings.json" {
                let text = String::from_utf8(data)
                    .map_err(|e| format!("Invalid UTF-8 in krate_settings.json: {e}"))?;
                settings = Some(Self::import_settings_json(&text)?);
                restored += 1;
                continue;
            }
            let target_dir = if let Some(rest) = rel_str.strip_prefix("export/") {
                Some((crate::core::export::default_export_configs_dir(), rest))
            } else if let Some(rest) = rel_str.strip_prefix("websources/") {
                Some((crate::core::websources::default_websources_dir(), rest))
            } else {
                rel_str
                    .strip_prefix("actions/")
                    .map(|rest| (crate::core::actions::default_actions_dir(), rest))
            };
            if let Some((dir, fname)) = target_dir
                && let Some(safe_name) = std::path::Path::new(fname).file_name()
            {
                let _ = std::fs::create_dir_all(&dir);
                let out_path = dir.join(safe_name);
                if std::fs::write(&out_path, &data).is_ok() {
                    restored += 1;
                }
            }
        }

        let mut parsed = settings.unwrap_or_default();
        parsed.normalize();
        Ok((parsed, restored))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliArgs {
    pub paths: Vec<std::path::PathBuf>,
    pub append: bool,
    pub portable: bool,
}

pub fn parse_cli_args<I, S>(args: I) -> CliArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let mut out = CliArgs::default();
    let list: Vec<std::ffi::OsString> = args
        .into_iter()
        .map(|s| s.as_ref().to_os_string())
        .collect();
    let mut i = 0usize;
    while i < list.len() {
        let s = list[i].to_string_lossy();
        if s == "--portable" {
            out.portable = true;
        } else if s.eq_ignore_ascii_case("/add") || s == "--append" {
            out.append = true;
        } else if let Some(rest) = s
            .strip_prefix("/fp:")
            .or_else(|| s.strip_prefix("/FP:"))
            .or_else(|| s.strip_prefix("/fn:"))
            .or_else(|| s.strip_prefix("/FN:"))
        {
            let p = std::path::PathBuf::from(rest.trim_matches('"'));
            if p.exists() {
                out.paths.push(p);
            }
        } else if (s.eq_ignore_ascii_case("/fp")
            || s.eq_ignore_ascii_case("/fn")
            || s == "--folder"
            || s == "--file")
            && i + 1 < list.len()
        {
            i += 1;
            let p = std::path::PathBuf::from(&list[i]);
            if p.exists() {
                out.paths.push(p);
            }
        } else {
            let p = std::path::PathBuf::from(&list[i]);
            if p.exists() {
                out.paths.push(p);
            }
        }
        i += 1;
    }
    out
}

