use crate::core::actions::{ActionGroup, BatchAction, BatchPreviewChange, CoverBatchAction};
use crate::core::library_db::BatchDialogPrefs;
use crate::ui::dialogs::PreviewCache;

use super::group_draft::GroupDraftState;
use super::registry::{QuickActionChoice, default_action_for_choice};

type BatchSinglePreviewVal = (bool, Result<Vec<BatchPreviewChange>, String>);

pub struct BatchDialogState {
    pub(in crate::ui) active_choice: QuickActionChoice,
    pub custom_target: String,
    actions: [BatchAction; 19],
    last_cleanup_choice: QuickActionChoice,
    last_cover_choice: QuickActionChoice,
    last_export_is_playlist: bool,
    pub error: Option<String>,
    pub preview_expanded: bool,
    pub selected_group_idx: usize,
    pub draft: GroupDraftState,
    pub single_preview: PreviewCache<(u64, BatchAction), BatchSinglePreviewVal>,
    pub group_preview: PreviewCache<(u64, ActionGroup), Result<Vec<BatchPreviewChange>, String>>,
}

impl Default for BatchDialogState {
    fn default() -> Self {
        Self {
            active_choice: QuickActionChoice::CaseConversion,
            custom_target: String::new(),
            actions: QuickActionChoice::ALL.map(default_action_for_choice),
            last_cleanup_choice: QuickActionChoice::SplitFieldBySeparator,
            last_cover_choice: QuickActionChoice::ImportCoverFromFile,
            last_export_is_playlist: true,
            error: None,
            preview_expanded: false,
            selected_group_idx: 0,
            draft: GroupDraftState::default(),
            single_preview: PreviewCache::default(),
            group_preview: PreviewCache::default(),
        }
    }
}

impl BatchDialogState {
    pub(in crate::ui) fn select_choice(&mut self, choice: QuickActionChoice) {
        self.active_choice = choice;
        if choice.is_cleanup() {
            self.last_cleanup_choice = choice;
        } else if choice.is_cover() {
            self.last_cover_choice = choice;
        } else if choice == QuickActionChoice::GeneratePlaylists {
            self.last_export_is_playlist = true;
        } else if choice == QuickActionChoice::Export {
            self.last_export_is_playlist = false;
        }
    }

    pub fn select_cover_adjust(&mut self) {
        self.select_choice(QuickActionChoice::AdjustCover);
    }

    pub fn active_action(&self) -> &BatchAction {
        &self.actions[self.active_choice.index()]
    }

    pub fn active_action_mut(&mut self) -> &mut BatchAction {
        &mut self.actions[self.active_choice.index()]
    }

    pub fn set_active_action(&mut self, action: BatchAction) {
        self.actions[self.active_choice.index()] = action;
    }

    pub fn current_batch_action(&self) -> Result<BatchAction, String> {
        match self.active_action() {
            BatchAction::Cover(_) => {
                tracing::error!(choice = ?self.active_choice, "current_batch_action called on cover action");
                Err("Current choice is a cover batch action.".to_string())
            }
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
        }
    }

    pub fn current_cover_action(&self) -> Option<CoverBatchAction> {
        match self.active_action() {
            BatchAction::Cover(c) => Some(c.clone()),
            _ => None,
        }
    }

    pub fn apply_prefs(&mut self, p: BatchDialogPrefs) {
        self.custom_target = p.custom_target;
        self.actions[QuickActionChoice::CaseConversion.index()] = p.case;
        self.actions[QuickActionChoice::TrimWhitespace.index()] = p.trim;
        self.actions[QuickActionChoice::Replace.index()] = p.replace;
        self.actions[QuickActionChoice::ReplaceWithRegex.index()] = p.regex;
        self.actions[QuickActionChoice::FormatValue.index()] = p.format;
        self.actions[QuickActionChoice::GuessValues.index()] = p.guess;
        self.actions[QuickActionChoice::ConvertCodepage.index()] = p.codepage;
        self.actions[QuickActionChoice::ImportTextFile.index()] = p.import_text;
        self.actions[QuickActionChoice::GeneratePlaylists.index()] = p.playlist_step;
        self.actions[QuickActionChoice::Export.index()] = p.export_step;

        let cleanup_choice = QuickActionChoice::from_cleanup_action(&p.cleanup);
        self.actions[cleanup_choice.index()] = p.cleanup;
        self.last_cleanup_choice = cleanup_choice;

        let cover_choice = QuickActionChoice::from_cover_action(&p.cover);
        self.actions[cover_choice.index()] = BatchAction::Cover(p.cover);
        self.last_cover_choice = cover_choice;

        self.last_export_is_playlist = p.export_is_playlist;
        self.selected_group_idx = p.selected_group_idx;

        self.active_choice = match p.tab_index {
            0 | 11 => QuickActionChoice::CaseConversion,
            1 => QuickActionChoice::TrimWhitespace,
            2 => QuickActionChoice::Replace,
            3 => QuickActionChoice::ReplaceWithRegex,
            4 => QuickActionChoice::FormatValue,
            5 => QuickActionChoice::GuessValues,
            6 => QuickActionChoice::ConvertCodepage,
            7 => QuickActionChoice::ImportTextFile,
            8 => cleanup_choice,
            9 => cover_choice,
            10 => {
                if p.export_is_playlist {
                    QuickActionChoice::GeneratePlaylists
                } else {
                    QuickActionChoice::Export
                }
            }
            _ => QuickActionChoice::CaseConversion,
        };
    }

    pub fn to_prefs(&self) -> BatchDialogPrefs {
        let tab_index = match self.active_choice {
            QuickActionChoice::CaseConversion => 0,
            QuickActionChoice::TrimWhitespace => 1,
            QuickActionChoice::Replace => 2,
            QuickActionChoice::ReplaceWithRegex => 3,
            QuickActionChoice::FormatValue => 4,
            QuickActionChoice::GuessValues => 5,
            QuickActionChoice::ConvertCodepage => 6,
            QuickActionChoice::ImportTextFile => 7,
            c if c.is_cleanup() => 8,
            c if c.is_cover() => 9,
            QuickActionChoice::GeneratePlaylists | QuickActionChoice::Export => 10,
            _ => 0,
        };
        let export_is_playlist = match self.active_choice {
            QuickActionChoice::GeneratePlaylists => true,
            QuickActionChoice::Export => false,
            _ => self.last_export_is_playlist,
        };
        let cleanup_choice = if self.active_choice.is_cleanup() {
            self.active_choice
        } else {
            self.last_cleanup_choice
        };
        let cover_choice = if self.active_choice.is_cover() {
            self.active_choice
        } else {
            self.last_cover_choice
        };
        let cover = match &self.actions[cover_choice.index()] {
            BatchAction::Cover(c) => c.clone(),
            _ => match default_action_for_choice(QuickActionChoice::ImportCoverFromFile) {
                BatchAction::Cover(c) => c,
                _ => unreachable!(),
            },
        };

        BatchDialogPrefs {
            tab_index,
            custom_target: self.custom_target.clone(),
            case: self.actions[QuickActionChoice::CaseConversion.index()].clone(),
            trim: self.actions[QuickActionChoice::TrimWhitespace.index()].clone(),
            replace: self.actions[QuickActionChoice::Replace.index()].clone(),
            regex: self.actions[QuickActionChoice::ReplaceWithRegex.index()].clone(),
            format: self.actions[QuickActionChoice::FormatValue.index()].clone(),
            guess: self.actions[QuickActionChoice::GuessValues.index()].clone(),
            codepage: self.actions[QuickActionChoice::ConvertCodepage.index()].clone(),
            import_text: self.actions[QuickActionChoice::ImportTextFile.index()].clone(),
            cleanup: self.actions[cleanup_choice.index()].clone(),
            export_is_playlist,
            playlist_step: self.actions[QuickActionChoice::GeneratePlaylists.index()].clone(),
            export_step: self.actions[QuickActionChoice::Export.index()].clone(),
            cover,
            selected_group_idx: self.selected_group_idx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cover_ops::CoverTargetFormat;
    use crate::core::model::CoverKind;

    #[test]
    fn prefs_roundtrip_preserves_cleanup_cover_and_export_choices() {
        let mut st = BatchDialogState::default();
        st.select_choice(QuickActionChoice::RemoveFields);
        st.set_active_action(BatchAction::RemoveFields {
            fields: vec!["ENCODER".to_string()],
        });
        st.select_choice(QuickActionChoice::AdjustCover);
        st.set_active_action(BatchAction::Cover(CoverBatchAction::AdjustCover {
            max_dim: Some(800),
            target_format: CoverTargetFormat::Png,
            quality: 85,
            max_size_kb: Some(250),
            filter_kind: Some(CoverKind::Front),
        }));

        let prefs = st.to_prefs();
        assert_eq!(prefs.tab_index, 9);

        let mut restored = BatchDialogState::default();
        restored.apply_prefs(prefs);
        assert_eq!(restored.active_choice, QuickActionChoice::AdjustCover);
        assert!(matches!(
            restored.current_cover_action(),
            Some(CoverBatchAction::AdjustCover {
                max_dim: Some(800),
                target_format: CoverTargetFormat::Png,
                ..
            })
        ));

        restored.select_choice(QuickActionChoice::RemoveFields);
        assert_eq!(
            restored.active_action(),
            &BatchAction::RemoveFields {
                fields: vec!["ENCODER".to_string()],
            }
        );

        let mut legacy_groups_prefs = restored.to_prefs();
        legacy_groups_prefs.tab_index = 11;
        legacy_groups_prefs.export_is_playlist = false;
        restored.apply_prefs(legacy_groups_prefs);
        assert_eq!(restored.active_choice, QuickActionChoice::CaseConversion);
    }
}
