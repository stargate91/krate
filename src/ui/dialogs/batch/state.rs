use crate::core::actions::{
    BatchAction, CaseMode, CoverBatchAction, CoverExportOverwrite, FieldTarget,
};
use crate::core::cover_ops::CoverTargetFormat;
use crate::core::export::PlaylistFormat;
use crate::core::model::{CoverKind, FieldKey};

use super::group_draft::GroupDraftState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchTab {
    Case,
    Trim,
    SimpleReplace,
    Regex,
    Format,
    Guess,
    Codepage,
    ImportText,
    Cleanup,
    CoverActions,
    ExportPlaylist,
    Groups,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupOp {
    SplitField,
    MergeDuplicate,
    RemoveDuplicate,
    RemoveFields,
    RemoveFieldsExcept,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverBatchOp {
    ImportFromFile,
    ExportToFile,
    AdjustCover,
    SetProperties,
}

pub struct BatchDialogState {
    pub tab: BatchTab,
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
    pub error: Option<String>,
    pub selected_group_idx: usize,
    pub draft: GroupDraftState,
}

impl Default for BatchDialogState {
    fn default() -> Self {
        Self {
            tab: BatchTab::Case,
            custom_target: String::new(),
            case: BatchAction::ChangeCaseCustom {
                target: FieldTarget::AllTextFields,
                mode: CaseMode::TitleCase,
                word_delimiters: String::new(),
                preserve_uppercase: false,
                sentence_first_only: false,
            },
            trim: BatchAction::TrimWhitespace {
                target: FieldTarget::AllTextFields,
                collapse_inner: true,
            },
            replace: BatchAction::SimpleReplace {
                target: FieldTarget::AllTextFields,
                find: String::new(),
                replace: String::new(),
                case_sensitive: false,
                whole_words: false,
            },
            regex: BatchAction::RegexReplace {
                target: FieldTarget::AllTextFields,
                pattern: String::new(),
                replacement: String::new(),
                case_insensitive: true,
                whole_words: false,
            },
            format: BatchAction::FormatAnyField {
                field_name: "ALBUMARTIST".to_string(),
                template: "%artist%".to_string(),
                pad_track: true,
            },
            guess: BatchAction::GuessValues {
                source_template: "%title%".to_string(),
                target_pattern: "%artist% - %title%".to_string(),
            },
            codepage: BatchAction::ConvertCodepage {
                target: FieldTarget::AllTextFields,
                codepage: "windows-1250".to_string(),
            },
            import_text: BatchAction::ImportTextFile {
                target_field: "UNSYNCEDLYRICS".to_string(),
                file_pattern: "%artist% - %title%.txt".to_string(),
            },
            cleanup: BatchAction::SplitFieldBySeparator {
                field_name: "GENRE".to_string(),
                separator: "; ".to_string(),
            },
            export_is_playlist: true,
            playlist_step: BatchAction::GeneratePlaylistStep {
                template_path: "%album%.m3u8".to_string(),
                format: PlaylistFormat::M3u8,
                relative_paths: true,
                title_template: "%artist% - %title%".to_string(),
                sort_pattern: String::new(),
                no_create_dirs: false,
            },
            export_step: BatchAction::ExportStep {
                script: "%track%\t%artist%\t%title%\n".to_string(),
                output_path_pattern: "%_folderpath%export.txt".to_string(),
                append: false,
                one_file_per_dir: false,
            },
            cover: CoverBatchAction::ImportFromFile {
                pattern: "folder.jpg".to_string(),
                pic_type: CoverKind::Front,
                delete_existing: false,
            },
            error: None,
            selected_group_idx: 0,
            draft: GroupDraftState::default(),
        }
    }
}

impl BatchDialogState {
    pub fn cleanup_op(&self) -> CleanupOp {
        match &self.cleanup {
            BatchAction::SplitFieldBySeparator { .. } => CleanupOp::SplitField,
            BatchAction::MergeDuplicateFields { .. } => CleanupOp::MergeDuplicate,
            BatchAction::RemoveDuplicateFields { .. } => CleanupOp::RemoveDuplicate,
            BatchAction::RemoveFields { .. } => CleanupOp::RemoveFields,
            BatchAction::RemoveFieldsExcept { .. } => CleanupOp::RemoveFieldsExcept,
            _ => CleanupOp::SplitField,
        }
    }

    pub fn set_cleanup_op(&mut self, op: CleanupOp) {
        if self.cleanup_op() == op {
            return;
        }
        let field = match &self.cleanup {
            BatchAction::SplitFieldBySeparator { field_name, .. }
            | BatchAction::MergeDuplicateFields { field_name, .. } => field_name.clone(),
            BatchAction::RemoveDuplicateFields { field_name } => {
                field_name.clone().unwrap_or_else(|| "GENRE".to_string())
            }
            _ => "GENRE".to_string(),
        };
        self.cleanup = match op {
            CleanupOp::SplitField => BatchAction::SplitFieldBySeparator {
                field_name: field,
                separator: "; ".to_string(),
            },
            CleanupOp::MergeDuplicate => BatchAction::MergeDuplicateFields {
                field_name: field,
                separator: "; ".to_string(),
                remove_duplicates: false,
            },
            CleanupOp::RemoveDuplicate => BatchAction::RemoveDuplicateFields {
                field_name: (!field.trim().is_empty()).then_some(field),
            },
            CleanupOp::RemoveFields => BatchAction::RemoveFields {
                fields: vec!["COMMENT".to_string(), "ENCODER".to_string()],
            },
            CleanupOp::RemoveFieldsExcept => BatchAction::RemoveFieldsExcept {
                keep_fields: vec!["TITLE".to_string(), "ARTIST".to_string(), "ALBUM".to_string()],
            },
        };
    }

    pub fn cover_op(&self) -> CoverBatchOp {
        match &self.cover {
            CoverBatchAction::ImportFromFile { .. } => CoverBatchOp::ImportFromFile,
            CoverBatchAction::ExportToFile { .. } => CoverBatchOp::ExportToFile,
            CoverBatchAction::AdjustCover { .. } => CoverBatchOp::AdjustCover,
            CoverBatchAction::SetCoverProperties { .. } => CoverBatchOp::SetProperties,
        }
    }

    pub fn set_cover_op(&mut self, op: CoverBatchOp) {
        if self.cover_op() == op {
            return;
        }
        self.cover = match op {
            CoverBatchOp::ImportFromFile => CoverBatchAction::ImportFromFile {
                pattern: "folder.jpg".to_string(),
                pic_type: CoverKind::Front,
                delete_existing: false,
            },
            CoverBatchOp::ExportToFile => CoverBatchAction::ExportToFile {
                pattern: "folder.jpg".to_string(),
                filter_kind: None,
                export_all: false,
                overwrite_mode: CoverExportOverwrite::Rename,
                skip_duplicates: false,
            },
            CoverBatchOp::AdjustCover => CoverBatchAction::AdjustCover {
                max_dim: Some(1000),
                target_format: CoverTargetFormat::Jpeg,
                quality: 90,
                max_size_kb: None,
                filter_kind: None,
            },
            CoverBatchOp::SetProperties => CoverBatchAction::SetCoverProperties {
                pic_type: CoverKind::Front,
                description: None,
                update_type: true,
                filter_kind: None,
            },
        };
    }

    pub fn current_batch_action(&self) -> BatchAction {
        match self.tab {
            BatchTab::Case => match &self.case {
                BatchAction::ChangeCaseCustom {
                    target,
                    mode,
                    word_delimiters,
                    preserve_uppercase,
                    sentence_first_only,
                } if word_delimiters.trim().is_empty()
                    && !*preserve_uppercase
                    && !*sentence_first_only =>
                {
                    BatchAction::ChangeCase {
                        target: target.clone(),
                        mode: *mode,
                    }
                }
                other => other.clone(),
            },
            BatchTab::Trim => self.trim.clone(),
            BatchTab::SimpleReplace => self.replace.clone(),
            BatchTab::Regex => self.regex.clone(),
            BatchTab::Guess => self.guess.clone(),
            BatchTab::Codepage => self.codepage.clone(),
            BatchTab::ImportText => self.import_text.clone(),
            BatchTab::Cleanup => self.cleanup.clone(),
            BatchTab::ExportPlaylist => {
                if self.export_is_playlist {
                    self.playlist_step.clone()
                } else {
                    self.export_step.clone()
                }
            }
            BatchTab::Format | BatchTab::CoverActions | BatchTab::Groups => match &self.format {
                BatchAction::FormatAnyField {
                    field_name,
                    template,
                    pad_track,
                } => {
                    let fnm = field_name.trim().to_ascii_uppercase();
                    if let Some(fk) = FieldKey::from_name(&fnm) {
                        BatchAction::FormatField {
                            target: fk,
                            template: template.clone(),
                            pad_track: *pad_track,
                        }
                    } else {
                        BatchAction::FormatAnyField {
                            field_name: fnm,
                            template: template.clone(),
                            pad_track: *pad_track,
                        }
                    }
                }
                other => other.clone(),
            },
        }
    }

    pub fn current_cover_action(&self) -> CoverBatchAction {
        self.cover.clone()
    }
}

