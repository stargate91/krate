use serde::{Deserialize, Serialize};

use crate::core::actions::{
    ActionGroup, BatchAction, BatchPreviewChange, CaseMode, CoverBatchAction,
    CoverExportOverwrite, FieldTarget,
};
use crate::core::cover_ops::CoverTargetFormat;
use crate::core::export::PlaylistFormat;
use crate::core::library_db::BatchDialogPrefs;
use crate::core::model::CoverKind;
use crate::ui::dialogs::PreviewCache;

use super::group_draft::GroupDraftState;

type BatchSinglePreviewVal = (bool, Result<Vec<BatchPreviewChange>, String>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
    pub single_preview: PreviewCache<(u64, BatchAction), BatchSinglePreviewVal>,
    pub group_preview: PreviewCache<(u64, ActionGroup), Result<Vec<BatchPreviewChange>, String>>,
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
            single_preview: PreviewCache::default(),
            group_preview: PreviewCache::default(),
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
            other => {
                tracing::error!(action = ?other, "Unexpected BatchAction stored in BatchDialogState::cleanup");
                CleanupOp::SplitField
            }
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

    pub fn current_batch_action(&self) -> Result<BatchAction, String> {
        match self.tab {
            BatchTab::Case => Ok(self.case.clone()),
            BatchTab::Trim => Ok(self.trim.clone()),
            BatchTab::SimpleReplace => Ok(self.replace.clone()),
            BatchTab::Regex => Ok(self.regex.clone()),
            BatchTab::Guess => Ok(self.guess.clone()),
            BatchTab::Codepage => Ok(self.codepage.clone()),
            BatchTab::ImportText => Ok(self.import_text.clone()),
            BatchTab::Cleanup => Ok(self.cleanup.clone()),
            BatchTab::ExportPlaylist => {
                if self.export_is_playlist {
                    Ok(self.playlist_step.clone())
                } else {
                    Ok(self.export_step.clone())
                }
            }
            BatchTab::Format => match &self.format {
                BatchAction::FormatAnyField {
                    field_name,
                    template,
                    pad_track,
                } => Ok(BatchAction::FormatAnyField {
                    field_name: field_name.trim().to_ascii_uppercase(),
                    template: template.clone(),
                    pad_track: *pad_track,
                }),
                other => Ok(other.clone()),
            },
            BatchTab::CoverActions | BatchTab::Groups => {
                tracing::error!(tab = ?self.tab, "current_batch_action called on non-single-action tab");
                Err("Current tab does not represent a single batch action.".to_string())
            }
        }
    }

    pub fn current_cover_action(&self) -> CoverBatchAction {
        self.cover.clone()
    }

    pub fn apply_prefs(&mut self, p: BatchDialogPrefs) {
        self.tab = BATCH_TABS_ORDER
            .get(p.tab_index)
            .copied()
            .unwrap_or(BatchTab::Case);
        self.custom_target = p.custom_target;
        self.case = p.case;
        self.trim = p.trim;
        self.replace = p.replace;
        self.regex = p.regex;
        self.format = p.format;
        self.guess = p.guess;
        self.codepage = p.codepage;
        self.import_text = p.import_text;
        self.cleanup = p.cleanup;
        self.export_is_playlist = p.export_is_playlist;
        self.playlist_step = p.playlist_step;
        self.export_step = p.export_step;
        self.cover = p.cover;
        self.selected_group_idx = p.selected_group_idx;
    }

    pub fn to_prefs(&self) -> BatchDialogPrefs {
        let tab_index = BATCH_TABS_ORDER
            .iter()
            .position(|t| *t == self.tab)
            .unwrap_or(0);
        BatchDialogPrefs {
            tab_index,
            custom_target: self.custom_target.clone(),
            case: self.case.clone(),
            trim: self.trim.clone(),
            replace: self.replace.clone(),
            regex: self.regex.clone(),
            format: self.format.clone(),
            guess: self.guess.clone(),
            codepage: self.codepage.clone(),
            import_text: self.import_text.clone(),
            cleanup: self.cleanup.clone(),
            export_is_playlist: self.export_is_playlist,
            playlist_step: self.playlist_step.clone(),
            export_step: self.export_step.clone(),
            cover: self.cover.clone(),
            selected_group_idx: self.selected_group_idx,
        }
    }
}

const BATCH_TABS_ORDER: [BatchTab; 12] = [
    BatchTab::Case,
    BatchTab::Trim,
    BatchTab::SimpleReplace,
    BatchTab::Regex,
    BatchTab::Format,
    BatchTab::Guess,
    BatchTab::Codepage,
    BatchTab::ImportText,
    BatchTab::Cleanup,
    BatchTab::CoverActions,
    BatchTab::ExportPlaylist,
    BatchTab::Groups,
];

