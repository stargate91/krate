use crate::core::actions::ActionGroup;
use crate::ui::KrateApp;

impl KrateApp {
    pub fn save_action_group_draft(&mut self) {
        let Some(grp) = self.dialogs.batch.draft.take_draft_group() else {
            self.dialogs.batch.error = Some("Action group name and steps cannot be empty.".to_string());
            return;
        };
        if let Some(edit_idx) = self.dialogs.batch.draft.editing_group_idx.take() {
            if edit_idx < self.settings.presets.action_groups.len() {
                self.settings.presets.action_groups[edit_idx] = grp;
                self.dialogs.batch.selected_group_idx = edit_idx;
            } else {
                tracing::warn!(edit_idx, len = self.settings.presets.action_groups.len(), "Action group edit index out of bounds");
                self.dialogs.batch.error = Some("Action group index no longer valid.".to_string());
                return;
            }
        } else {
            self.settings.presets.action_groups.push(grp);
            self.dialogs.batch.selected_group_idx = self.settings.presets.action_groups.len() - 1;
        }
        self.dialogs.batch.error = None;
        self.ui_rev = self.ui_rev.wrapping_add(1);
    }

    pub fn duplicate_action_group(&mut self, idx: usize) {
        let Some(mut copy) = self.settings.presets.action_groups.get(idx).cloned() else {
            tracing::warn!(idx, len = self.settings.presets.action_groups.len(), "Cannot duplicate out-of-bounds action group");
            return;
        };
        copy.name = format!("{} (Copy)", copy.name);
        self.settings.presets.action_groups.push(copy);
        self.dialogs.batch.selected_group_idx = self.settings.presets.action_groups.len() - 1;
        self.ui_rev = self.ui_rev.wrapping_add(1);
    }

    pub fn delete_action_group(&mut self, idx: usize) {
        if self.settings.presets.action_groups.is_empty() {
            return;
        }
        if idx >= self.settings.presets.action_groups.len() {
            tracing::warn!(idx, len = self.settings.presets.action_groups.len(), "Cannot delete out-of-bounds action group");
            return;
        }
        self.settings.presets.action_groups.remove(idx);
        if self.dialogs.batch.draft.editing_group_idx == Some(idx) {
            self.dialogs.batch.draft.editing_group_idx = None;
            self.dialogs.batch.draft.editing_step_idx = None;
            self.dialogs.batch.draft.editing_step_draft = None;
        }
        if self.dialogs.batch.selected_group_idx >= self.settings.presets.action_groups.len() {
            self.dialogs.batch.selected_group_idx =
                self.settings.presets.action_groups.len().saturating_sub(1);
        }
        self.ui_rev = self.ui_rev.wrapping_add(1);
    }

    pub fn export_action_group_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("krate_actions.json")
            .add_filter("Krate Actions JSON", &["json"])
            .save_file()
        else {
            return;
        };
        match serde_json::to_string_pretty(&self.settings.presets.action_groups) {
            Ok(json) => match std::fs::write(&path, json) {
                Ok(()) => {
                    self.dialogs.batch.error = None;
                    self.status_message = format!("Exported action groups to {}.", path.display());
                }
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "Failed exporting actions JSON");
                    self.dialogs.batch.error = Some(format!("Failed writing JSON file: {e}"));
                }
            },
            Err(e) => {
                tracing::warn!(error = %e, "Failed serializing action groups JSON");
                self.dialogs.batch.error = Some(format!("Failed serializing actions: {e}"));
            }
        }
    }

    pub fn import_action_group_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Krate Actions JSON", &["json"])
            .pick_file()
        else {
            return;
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed reading action group file");
                self.dialogs.batch.error = Some(format!("Failed reading action file: {e}"));
                return;
            }
        };
        match serde_json::from_str::<Vec<ActionGroup>>(&text) {
            Ok(imported) => {
                let count = imported.len();
                self.settings.presets.action_groups.extend(imported);
                self.dialogs.batch.error = None;
                self.ui_rev = self.ui_rev.wrapping_add(1);
                self.status_message = format!("Imported {count} action group(s).");
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed parsing action groups JSON");
                self.dialogs.batch.error = Some(format!("Invalid action groups JSON: {e}"));
            }
        }
    }
}

