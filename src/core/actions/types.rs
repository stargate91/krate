use serde::{Deserialize, Serialize};

use crate::core::cover_ops::CoverTargetFormat;
use crate::core::export::PlaylistFormat;
use crate::core::model::{CoverKind, FieldKey, Track};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaseMode {
    TitleCase,
    Upper,
    Lower,
    SentenceCase,
}

impl CaseMode {
    pub fn label(self) -> &'static str {
        match self {
            CaseMode::TitleCase => "Title Case (Every Word Capitalized)",
            CaseMode::Upper => "UPPERCASE",
            CaseMode::Lower => "lowercase",
            CaseMode::SentenceCase => "Sentence case",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldTarget {
    AllTextFields,
    AllWithFilename,
    Filename,
    Single(FieldKey),
    Custom(String),
}

impl FieldTarget {
    pub fn fields(&self) -> Vec<FieldKey> {
        match self {
            FieldTarget::AllTextFields | FieldTarget::AllWithFilename => vec![
                FieldKey::Title,
                FieldKey::Artist,
                FieldKey::Album,
                FieldKey::AlbumArtist,
                FieldKey::Composer,
                FieldKey::Genre,
                FieldKey::Comment,
            ],
            FieldTarget::Single(k) => vec![*k],
            FieldTarget::Filename | FieldTarget::Custom(_) => Vec::new(),
        }
    }

    pub fn field_names_for_track(&self, track: &Track) -> Vec<String> {
        match self {
            FieldTarget::AllTextFields | FieldTarget::AllWithFilename => {
                let mut names: Vec<String> = self
                    .fields()
                    .into_iter()
                    .map(|k| k.canonical_name().to_string())
                    .collect();
                for k in track.current_tags.extra.keys() {
                    if !names.iter().any(|existing| existing == k) {
                        names.push(k.clone());
                    }
                }
                names
            }
            FieldTarget::Single(k) => vec![k.canonical_name().to_string()],
            FieldTarget::Custom(name) => vec![name.trim().to_ascii_uppercase()],
            FieldTarget::Filename => Vec::new(),
        }
    }

    pub fn includes_filename(&self) -> bool {
        matches!(self, FieldTarget::Filename | FieldTarget::AllWithFilename)
    }

    pub fn label(&self) -> &str {
        match self {
            FieldTarget::AllTextFields => "_TAG (All Tag Fields)",
            FieldTarget::AllWithFilename => "_ALL (Tags + Filename)",
            FieldTarget::Filename => "_FILENAME",
            FieldTarget::Single(k) => k.label(),
            FieldTarget::Custom(name) => name.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchAction {
    ChangeCase {
        target: FieldTarget,
        mode: CaseMode,
    },
    ChangeCaseCustom {
        target: FieldTarget,
        mode: CaseMode,
        word_delimiters: String,
        #[serde(default)]
        preserve_uppercase: bool,
        #[serde(default)]
        sentence_first_only: bool,
    },
    TrimWhitespace {
        target: FieldTarget,
        collapse_inner: bool,
    },
    RegexReplace {
        target: FieldTarget,
        pattern: String,
        replacement: String,
        case_insensitive: bool,
        #[serde(default)]
        whole_words: bool,
    },
    SimpleReplace {
        target: FieldTarget,
        find: String,
        replace: String,
        case_sensitive: bool,
        whole_words: bool,
    },
    FormatField {
        target: FieldKey,
        template: String,
        pad_track: bool,
    },
    FormatAnyField {
        field_name: String,
        template: String,
        pad_track: bool,
    },
    GuessValues {
        source_template: String,
        target_pattern: String,
    },
    ConvertCodepage {
        target: FieldTarget,
        codepage: String,
    },
    ImportTextFile {
        target_field: String,
        file_pattern: String,
    },
    SplitFieldBySeparator {
        field_name: String,
        separator: String,
    },
    MergeDuplicateFields {
        field_name: String,
        separator: String,
        #[serde(default)]
        remove_duplicates: bool,
    },
    RemoveDuplicateFields {
        field_name: Option<String>,
    },
    RemoveFields {
        fields: Vec<String>,
    },
    RemoveFieldsExcept {
        keep_fields: Vec<String>,
    },
    GeneratePlaylistStep {
        template_path: String,
        #[serde(default)]
        format: PlaylistFormat,
        #[serde(default = "default_true")]
        relative_paths: bool,
        #[serde(default = "default_playlist_title_tpl")]
        title_template: String,
        #[serde(default)]
        sort_pattern: String,
        #[serde(default)]
        no_create_dirs: bool,
    },
    ExportStep {
        script: String,
        output_path_pattern: String,
        #[serde(default)]
        append: bool,
        #[serde(default)]
        one_file_per_dir: bool,
    },
    Cover(CoverBatchAction),
}

fn default_playlist_title_tpl() -> String {
    "%artist% - %title%".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoverExportOverwrite {
    #[default]
    Rename,
    Overwrite,
    Skip,
}

impl CoverExportOverwrite {
    pub fn label(self) -> &'static str {
        match self {
            CoverExportOverwrite::Rename => "Rename numbered (_2, _3)",
            CoverExportOverwrite::Overwrite => "Overwrite existing",
            CoverExportOverwrite::Skip => "Skip existing",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoverBatchAction {
    ImportFromFile {
        pattern: String,
        pic_type: CoverKind,
        #[serde(default)]
        delete_existing: bool,
    },
    ExportToFile {
        pattern: String,
        filter_kind: Option<CoverKind>,
        export_all: bool,
        #[serde(default)]
        overwrite_mode: CoverExportOverwrite,
        #[serde(default)]
        skip_duplicates: bool,
    },
    AdjustCover {
        max_dim: Option<u32>,
        target_format: CoverTargetFormat,
        quality: u8,
        #[serde(default)]
        max_size_kb: Option<u32>,
        #[serde(default)]
        filter_kind: Option<CoverKind>,
    },
    SetCoverProperties {
        pic_type: CoverKind,
        #[serde(default)]
        description: Option<String>,
        #[serde(default = "default_true")]
        update_type: bool,
        #[serde(default)]
        filter_kind: Option<CoverKind>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchPreviewChange {
    pub track_id: u64,
    pub file_name: String,
    pub field_name: String,
    pub old_value: String,
    pub new_value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionGroup {
    pub name: String,
    pub actions: Vec<BatchAction>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub disabled_steps: Vec<usize>,
}

impl BatchAction {
    pub fn describe(&self) -> String {
        match self {
            BatchAction::ChangeCase { target, mode } => {
                format!("Case ({}): {}", target.label(), mode.label())
            }
            BatchAction::ChangeCaseCustom {
                target,
                mode,
                word_delimiters,
                preserve_uppercase,
                ..
            } => {
                let suffix = if *preserve_uppercase { " [keep UPPER]" } else { "" };
                if word_delimiters.is_empty() {
                    format!("Case ({}): {}{suffix}", target.label(), mode.label())
                } else {
                    format!(
                        "Case ({}): {} [delims: {word_delimiters}]{suffix}",
                        target.label(),
                        mode.label()
                    )
                }
            }
            BatchAction::TrimWhitespace {
                target,
                collapse_inner,
            } => {
                if *collapse_inner {
                    format!("Trim & collapse spaces ({})", target.label())
                } else {
                    format!("Trim spaces ({})", target.label())
                }
            }
            BatchAction::RegexReplace {
                target,
                pattern,
                replacement,
                ..
            } => format!("Regex ({}): /{pattern}/ -> \"{replacement}\"", target.label()),
            BatchAction::SimpleReplace {
                target,
                find,
                replace,
                ..
            } => format!("Replace ({}): \"{find}\" -> \"{replace}\"", target.label()),
            BatchAction::FormatField {
                target, template, ..
            } => format!("Format ({}): {template}", target.label()),
            BatchAction::FormatAnyField {
                field_name,
                template,
                ..
            } => format!("Format ({field_name}): {template}"),
            BatchAction::GuessValues {
                source_template,
                target_pattern,
            } => format!("Guess: {source_template} -> {target_pattern}"),
            BatchAction::ConvertCodepage { target, codepage } => {
                format!("Convert Codepage ({}): {codepage}", target.label())
            }
            BatchAction::ImportTextFile {
                target_field,
                file_pattern,
            } => format!("Import Text File ({target_field}): {file_pattern}"),
            BatchAction::SplitFieldBySeparator {
                field_name,
                separator,
            } => format!("Split ({field_name}) by \"{separator}\""),
            BatchAction::MergeDuplicateFields {
                field_name,
                separator,
                ..
            } => format!("Merge ({field_name}) with \"{separator}\""),
            BatchAction::RemoveDuplicateFields { field_name } => match field_name {
                Some(f) => format!("Remove duplicates ({f})"),
                None => "Remove duplicates (All fields)".to_string(),
            },
            BatchAction::RemoveFields { fields } => {
                format!("Remove fields: {}", fields.join(", "))
            }
            BatchAction::RemoveFieldsExcept { keep_fields } => {
                format!("Remove all except: {}", keep_fields.join(", "))
            }
            BatchAction::GeneratePlaylistStep { template_path, .. } => {
                format!("Generate Playlist: {template_path}")
            }
            BatchAction::ExportStep {
                output_path_pattern, ..
            } => {
                format!("Export: {output_path_pattern}")
            }
            BatchAction::Cover(c) => match c {
                CoverBatchAction::ImportFromFile {
                    pattern, pic_type, ..
                } => {
                    format!("Import Cover ({}): {pattern}", pic_type.label())
                }
                CoverBatchAction::ExportToFile { pattern, .. } => {
                    format!("Export Cover: {pattern}")
                }
                CoverBatchAction::AdjustCover {
                    max_dim,
                    target_format,
                    max_size_kb,
                    ..
                } => {
                    format!(
                        "Adjust Cover ({}, max={:?}, kb={:?})",
                        target_format.label(),
                        max_dim,
                        max_size_kb
                    )
                }
                CoverBatchAction::SetCoverProperties {
                    pic_type,
                    description,
                    update_type,
                    ..
                } => {
                    format!(
                        "Set Cover Props (type={}, desc={:?})",
                        if *update_type { pic_type.label() } else { "keep" },
                        description
                    )
                }
            },
        }
    }
}

pub fn default_action_groups() -> Vec<ActionGroup> {
    vec![
        ActionGroup {
            name: "Standard Cleanup (Trim + Title Case + Album Artist)".to_string(),
            enabled: true,
            disabled_steps: Vec::new(),
            actions: vec![
                BatchAction::TrimWhitespace {
                    target: FieldTarget::AllTextFields,
                    collapse_inner: true,
                },
                BatchAction::ChangeCase {
                    target: FieldTarget::Single(FieldKey::Title),
                    mode: CaseMode::TitleCase,
                },
                BatchAction::FormatField {
                    target: FieldKey::AlbumArtist,
                    template: "%artist%".to_string(),
                    pad_track: true,
                },
            ],
        },
        ActionGroup {
            name: "Strip Featuring from Title".to_string(),
            enabled: true,
            disabled_steps: Vec::new(),
            actions: vec![
                BatchAction::RegexReplace {
                    target: FieldTarget::Single(FieldKey::Title),
                    pattern: r"\s*[\(\[]?(feat\.|ft\.)[^\)\]]*[\)\]]?".to_string(),
                    replacement: String::new(),
                    case_insensitive: true,
                    whole_words: false,
                },
                BatchAction::TrimWhitespace {
                    target: FieldTarget::Single(FieldKey::Title),
                    collapse_inner: true,
                },
            ],
        },
    ]
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupedActionGroups {
    pub folders: std::collections::BTreeMap<String, Vec<(String, ActionGroup)>>,
    pub root_groups: Vec<ActionGroup>,
}

/// Splits action groups into `#`-delimited folders and top-level root groups for menu rendering.
pub fn group_action_groups_by_folder(groups: &[ActionGroup]) -> GroupedActionGroups {
    let mut grouped = GroupedActionGroups::default();
    for grp in groups {
        if let Some((folder, sub)) = grp.name.split_once('#') {
            grouped
                .folders
                .entry(folder.trim().to_string())
                .or_default()
                .push((sub.trim().to_string(), grp.clone()));
        } else {
            grouped.root_groups.push(grp.clone());
        }
    }
    grouped
}

