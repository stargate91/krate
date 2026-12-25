use crate::core::actions::{
    BatchAction, CaseMode, CoverBatchAction, CoverExportOverwrite, FieldTarget,
};
use crate::core::cover_ops::CoverTargetFormat;
use crate::core::export::PlaylistFormat;
use crate::core::model::CoverKind;

use super::{BatchTab, CleanupOp, CoverBatchOp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QuickActionChoice {
    AdjustCover,
    CaseConversion,
    ConvertCodepage,
    Export,
    ExportCoverToFile,
    FormatValue,
    GeneratePlaylists,
    GuessValues,
    ImportCoverFromFile,
    ImportTextFile,
    MergeDuplicateFields,
    RemoveDuplicateFields,
    RemoveFields,
    RemoveFieldsExcept,
    Replace,
    ReplaceWithRegex,
    SetCoverProperties,
    SplitFieldBySeparator,
    TrimWhitespace,
}

impl QuickActionChoice {
    pub(super) const ALL: [Self; 19] = [
        Self::AdjustCover,
        Self::CaseConversion,
        Self::ConvertCodepage,
        Self::Export,
        Self::ExportCoverToFile,
        Self::FormatValue,
        Self::GeneratePlaylists,
        Self::GuessValues,
        Self::ImportCoverFromFile,
        Self::ImportTextFile,
        Self::MergeDuplicateFields,
        Self::RemoveDuplicateFields,
        Self::RemoveFields,
        Self::RemoveFieldsExcept,
        Self::Replace,
        Self::ReplaceWithRegex,
        Self::SetCoverProperties,
        Self::SplitFieldBySeparator,
        Self::TrimWhitespace,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::AdjustCover => "Adjust cover",
            Self::CaseConversion => "Case conversion",
            Self::ConvertCodepage => "Convert codepage",
            Self::Export => "Export",
            Self::ExportCoverToFile => "Export cover to file",
            Self::FormatValue => "Format value",
            Self::GeneratePlaylists => "Generate playlists",
            Self::GuessValues => "Guess values",
            Self::ImportCoverFromFile => "Import cover from file",
            Self::ImportTextFile => "Import text file",
            Self::MergeDuplicateFields => "Merge duplicate fields",
            Self::RemoveDuplicateFields => "Remove duplicate fields",
            Self::RemoveFields => "Remove fields",
            Self::RemoveFieldsExcept => "Remove fields except",
            Self::Replace => "Replace",
            Self::ReplaceWithRegex => "Replace with regular expression",
            Self::SetCoverProperties => "Set cover properties",
            Self::SplitFieldBySeparator => "Split field by separator",
            Self::TrimWhitespace => "Trim whitespace",
        }
    }

    pub(super) fn from_state(b: &super::BatchDialogState) -> Self {
        match b.tab {
            BatchTab::Case | BatchTab::Groups => Self::CaseConversion,
            BatchTab::Trim => Self::TrimWhitespace,
            BatchTab::SimpleReplace => Self::Replace,
            BatchTab::Regex => Self::ReplaceWithRegex,
            BatchTab::Format => Self::FormatValue,
            BatchTab::Guess => Self::GuessValues,
            BatchTab::Codepage => Self::ConvertCodepage,
            BatchTab::ImportText => Self::ImportTextFile,
            BatchTab::Cleanup => match b.cleanup_op() {
                CleanupOp::SplitField => Self::SplitFieldBySeparator,
                CleanupOp::MergeDuplicate => Self::MergeDuplicateFields,
                CleanupOp::RemoveDuplicate => Self::RemoveDuplicateFields,
                CleanupOp::RemoveFields => Self::RemoveFields,
                CleanupOp::RemoveFieldsExcept => Self::RemoveFieldsExcept,
            },
            BatchTab::CoverActions => match b.cover_op() {
                CoverBatchOp::ImportFromFile => Self::ImportCoverFromFile,
                CoverBatchOp::ExportToFile => Self::ExportCoverToFile,
                CoverBatchOp::AdjustCover => Self::AdjustCover,
                CoverBatchOp::SetProperties => Self::SetCoverProperties,
            },
            BatchTab::ExportPlaylist => {
                if b.export_is_playlist {
                    Self::GeneratePlaylists
                } else {
                    Self::Export
                }
            }
        }
    }

    pub(super) fn apply_to_state(self, b: &mut super::BatchDialogState) {
        match self {
            Self::AdjustCover => {
                b.tab = BatchTab::CoverActions;
                b.set_cover_op(CoverBatchOp::AdjustCover);
            }
            Self::CaseConversion => b.tab = BatchTab::Case,
            Self::ConvertCodepage => b.tab = BatchTab::Codepage,
            Self::Export => {
                b.tab = BatchTab::ExportPlaylist;
                b.export_is_playlist = false;
            }
            Self::ExportCoverToFile => {
                b.tab = BatchTab::CoverActions;
                b.set_cover_op(CoverBatchOp::ExportToFile);
            }
            Self::FormatValue => b.tab = BatchTab::Format,
            Self::GeneratePlaylists => {
                b.tab = BatchTab::ExportPlaylist;
                b.export_is_playlist = true;
            }
            Self::GuessValues => b.tab = BatchTab::Guess,
            Self::ImportCoverFromFile => {
                b.tab = BatchTab::CoverActions;
                b.set_cover_op(CoverBatchOp::ImportFromFile);
            }
            Self::ImportTextFile => b.tab = BatchTab::ImportText,
            Self::MergeDuplicateFields => {
                b.tab = BatchTab::Cleanup;
                b.set_cleanup_op(CleanupOp::MergeDuplicate);
            }
            Self::RemoveDuplicateFields => {
                b.tab = BatchTab::Cleanup;
                b.set_cleanup_op(CleanupOp::RemoveDuplicate);
            }
            Self::RemoveFields => {
                b.tab = BatchTab::Cleanup;
                b.set_cleanup_op(CleanupOp::RemoveFields);
            }
            Self::RemoveFieldsExcept => {
                b.tab = BatchTab::Cleanup;
                b.set_cleanup_op(CleanupOp::RemoveFieldsExcept);
            }
            Self::Replace => b.tab = BatchTab::SimpleReplace,
            Self::ReplaceWithRegex => b.tab = BatchTab::Regex,
            Self::SetCoverProperties => {
                b.tab = BatchTab::CoverActions;
                b.set_cover_op(CoverBatchOp::SetProperties);
            }
            Self::SplitFieldBySeparator => {
                b.tab = BatchTab::Cleanup;
                b.set_cleanup_op(CleanupOp::SplitField);
            }
            Self::TrimWhitespace => b.tab = BatchTab::Trim,
        }
    }
}

pub(super) fn default_action_for_choice(choice: QuickActionChoice) -> BatchAction {
    match choice {
        QuickActionChoice::AdjustCover => BatchAction::Cover(CoverBatchAction::AdjustCover {
            max_dim: Some(1000),
            target_format: CoverTargetFormat::Jpeg,
            quality: 90,
            max_size_kb: None,
            filter_kind: None,
        }),
        QuickActionChoice::CaseConversion => BatchAction::ChangeCaseCustom {
            target: FieldTarget::AllTextFields,
            mode: CaseMode::TitleCase,
            word_delimiters: String::new(),
            preserve_uppercase: false,
            sentence_first_only: false,
        },
        QuickActionChoice::ConvertCodepage => BatchAction::ConvertCodepage {
            target: FieldTarget::AllTextFields,
            codepage: "windows-1250".to_string(),
        },
        QuickActionChoice::Export => BatchAction::ExportStep {
            script: "%track%\t%artist%\t%title%\n".to_string(),
            output_path_pattern: "export.txt".to_string(),
            append: false,
            one_file_per_dir: false,
        },
        QuickActionChoice::ExportCoverToFile => BatchAction::Cover(CoverBatchAction::ExportToFile {
            pattern: "folder".to_string(),
            filter_kind: None,
            export_all: false,
            overwrite_mode: CoverExportOverwrite::Rename,
            skip_duplicates: false,
        }),
        QuickActionChoice::FormatValue => BatchAction::FormatAnyField {
            field_name: "ALBUMARTIST".to_string(),
            template: "%artist%".to_string(),
            pad_track: true,
        },
        QuickActionChoice::GeneratePlaylists => BatchAction::GeneratePlaylistStep {
            template_path: "%album%.m3u8".to_string(),
            format: PlaylistFormat::M3u8,
            relative_paths: true,
            title_template: "%artist% - %title%".to_string(),
            sort_pattern: String::new(),
            no_create_dirs: false,
        },
        QuickActionChoice::GuessValues => BatchAction::GuessValues {
            source_template: "%title%".to_string(),
            target_pattern: "%artist% - %title%".to_string(),
        },
        QuickActionChoice::ImportCoverFromFile => {
            BatchAction::Cover(CoverBatchAction::ImportFromFile {
                pattern: "folder.jpg".to_string(),
                pic_type: CoverKind::Front,
                delete_existing: false,
            })
        }
        QuickActionChoice::ImportTextFile => BatchAction::ImportTextFile {
            target_field: "UNSYNCEDLYRICS".to_string(),
            file_pattern: "%artist% - %title%.txt".to_string(),
        },
        QuickActionChoice::MergeDuplicateFields => BatchAction::MergeDuplicateFields {
            field_name: "GENRE".to_string(),
            separator: "; ".to_string(),
            remove_duplicates: true,
        },
        QuickActionChoice::RemoveDuplicateFields => {
            BatchAction::RemoveDuplicateFields { field_name: None }
        }
        QuickActionChoice::RemoveFields => BatchAction::RemoveFields {
            fields: vec!["COMMENT".to_string()],
        },
        QuickActionChoice::RemoveFieldsExcept => BatchAction::RemoveFieldsExcept {
            keep_fields: vec![
                "TITLE".to_string(),
                "ARTIST".to_string(),
                "ALBUM".to_string(),
                "PICTURE".to_string(),
            ],
        },
        QuickActionChoice::Replace => BatchAction::SimpleReplace {
            target: FieldTarget::AllTextFields,
            find: String::new(),
            replace: String::new(),
            case_sensitive: false,
            whole_words: false,
        },
        QuickActionChoice::ReplaceWithRegex => BatchAction::RegexReplace {
            target: FieldTarget::AllTextFields,
            pattern: String::new(),
            replacement: String::new(),
            case_insensitive: true,
            whole_words: false,
        },
        QuickActionChoice::SetCoverProperties => {
            BatchAction::Cover(CoverBatchAction::SetCoverProperties {
                pic_type: CoverKind::Front,
                description: None,
                update_type: true,
                filter_kind: None,
            })
        }
        QuickActionChoice::SplitFieldBySeparator => BatchAction::SplitFieldBySeparator {
            field_name: "GENRE".to_string(),
            separator: ";".to_string(),
        },
        QuickActionChoice::TrimWhitespace => BatchAction::TrimWhitespace {
            target: FieldTarget::AllTextFields,
            collapse_inner: true,
        },
    }
}

