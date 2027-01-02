use std::path::PathBuf;

use serde::{Deserialize, Serialize};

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagConfig {
    pub read: TagFamilyFlags,
    pub write: TagFamilyFlags,
    pub remove: TagFamilyFlags,
    pub id3v2_encoding: Id3v2Encoding,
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
            tracing::warn!(raw = %self.default_id3v2_lang, "Invalid default_id3v2_lang; falling back to 'eng'");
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
            default_id3v2_lang: "eng".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TagFamily {
    Id3v2,
    Vorbis,
    Mp4,
    Ape,
    Riff,
}

impl TagFamily {
    pub const ALL: [TagFamily; 5] = [
        TagFamily::Id3v2,
        TagFamily::Vorbis,
        TagFamily::Mp4,
        TagFamily::Ape,
        TagFamily::Riff,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TagFamily::Id3v2 => "ID3v2",
            TagFamily::Vorbis => "Vorbis / FLAC",
            TagFamily::Mp4 => "MP4 / M4A",
            TagFamily::Ape => "APEv2",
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

/// Default Vorbis/FLAC field mappings matching Mp3tag's standard mapping table.
pub fn default_field_mappings() -> Vec<FieldMappingRule> {
    vec![
        FieldMappingRule {
            tag_family: TagFamily::Vorbis,
            source_field: "DATE".to_string(),
            target_field: "YEAR".to_string(),
        },
        FieldMappingRule {
            tag_family: TagFamily::Vorbis,
            source_field: "ORGANIZATION".to_string(),
            target_field: "PUBLISHER".to_string(),
        },
        FieldMappingRule {
            tag_family: TagFamily::Vorbis,
            source_field: "TRACKNUMBER".to_string(),
            target_field: "TRACK".to_string(),
        },
    ]
}

pub fn default_filename_char_replacements() -> Vec<(String, String)> {
    ["<", ">", ":", "\"", "/", "\\", "|", "?", "*"]
        .into_iter()
        .map(|c| (c.to_string(), "_".to_string()))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StartupDirectoryMode {
    #[default]
    Empty,
    Previous,
    Favorite,
}

impl StartupDirectoryMode {
    pub fn label(self) -> &'static str {
        match self {
            StartupDirectoryMode::Empty => "Empty",
            StartupDirectoryMode::Previous => "Previous",
            StartupDirectoryMode::Favorite => "Favorite",
        }
    }
}

fn default_true_io() -> bool {
    true
}

fn default_cover_filename() -> String {
    "folder".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TagIoSettings {
    pub tag_config: TagConfig,
    pub ape_tag_config: TagConfig,
    pub preserve_mtime: bool,
    pub field_mappings: Vec<FieldMappingRule>,
    pub filename_char_replacements: Vec<(String, String)>,
    pub scan_subdirectories: bool,
    pub list_chapters_as_files: bool,
    pub prune_empty_dirs_on_move: bool,
    pub move_companion_files_on_rename: bool,
    pub auto_save_on_batch: bool,
    pub auto_save_on_selection_change: bool,
    pub reload_last_folder_on_startup: bool,
    pub startup_directory: StartupDirectoryMode,
    pub cover_art_directory: String,
    #[serde(default = "default_cover_filename")]
    pub default_cover_filename: String,
    #[serde(default = "default_true_io")]
    pub display_cover_art_in_tag_panel: bool,
    pub library_enabled: bool,
    pub include_only_filtered_library_dirs: bool,
    pub library_include_dirs: Vec<PathBuf>,
}

impl Default for TagIoSettings {
    fn default() -> Self {
        Self {
            tag_config: TagConfig::default(),
            ape_tag_config: TagConfig {
                read: TagFamilyFlags {
                    id3v1: true,
                    id3v2: false,
                    ape: true,
                },
                write: TagFamilyFlags {
                    id3v1: false,
                    id3v2: false,
                    ape: true,
                },
                remove: TagFamilyFlags {
                    id3v1: true,
                    id3v2: true,
                    ape: true,
                },
                ..TagConfig::default()
            },
            preserve_mtime: false,
            field_mappings: default_field_mappings(),
            filename_char_replacements: default_filename_char_replacements(),
            scan_subdirectories: true,
            list_chapters_as_files: false,
            prune_empty_dirs_on_move: false,
            move_companion_files_on_rename: false,
            auto_save_on_batch: false,
            auto_save_on_selection_change: false,
            reload_last_folder_on_startup: false,
            startup_directory: StartupDirectoryMode::Empty,
            cover_art_directory: String::new(),
            default_cover_filename: default_cover_filename(),
            display_cover_art_in_tag_panel: true,
            library_enabled: true,
            include_only_filtered_library_dirs: false,
            library_include_dirs: Vec::new(),
        }
    }
}

