use crate::core::actions::{
    ActionGroup, default_actions_dir, delete_action_group_mta, format_mta_ini, parse_mta_ini,
    sync_action_group_mta,
};
use crate::ui::KrateApp;

impl KrateApp {
    pub fn save_action_group_draft(&mut self) {
        let Some(grp) = self.dialogs.batch.draft.take_draft_group() else {
            return;
        };
        sync_action_group_mta(&default_actions_dir(), &grp);
        if let Some(edit_idx) = self.dialogs.batch.draft.editing_group_idx.take()
            && edit_idx < self.settings.action_groups.len()
        {
            let old_name = self.settings.action_groups[edit_idx].name.clone();
            if !old_name.eq_ignore_ascii_case(&grp.name) {
                delete_action_group_mta(&default_actions_dir(), &old_name);
            }
            self.settings.action_groups[edit_idx] = grp;
            self.dialogs.batch.selected_group_idx = edit_idx;
        } else {
            self.settings.action_groups.push(grp);
            self.dialogs.batch.selected_group_idx = self.settings.action_groups.len() - 1;
        }
    }

    pub fn duplicate_action_group(&mut self, idx: usize) {
        let Some(mut copy) = self.settings.action_groups.get(idx).cloned() else {
            return;
        };
        copy.name = format!("{} (Copy)", copy.name);
        sync_action_group_mta(&default_actions_dir(), &copy);
        self.settings.action_groups.push(copy);
        self.dialogs.batch.selected_group_idx = self.settings.action_groups.len() - 1;
    }

    pub fn delete_action_group(&mut self, idx: usize) {
        if self.settings.action_groups.len() <= 1 || idx >= self.settings.action_groups.len() {
            return;
        }
        let removed = self.settings.action_groups.remove(idx);
        delete_action_group_mta(&default_actions_dir(), &removed.name);
        if self.dialogs.batch.draft.editing_group_idx == Some(idx) {
            self.dialogs.batch.draft.editing_group_idx = None;
            self.dialogs.batch.draft.editing_step_idx = None;
            self.dialogs.batch.draft.editing_step_draft = None;
        }
        if self.dialogs.batch.selected_group_idx >= self.settings.action_groups.len() {
            self.dialogs.batch.selected_group_idx =
                self.settings.action_groups.len().saturating_sub(1);
        }
    }

    pub fn export_action_group_dialog(&self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("krate_actions.mta")
            .add_filter("Mp3tag Action Group (.mta)", &["mta"])
            .add_filter("Krate Actions JSON", &["json"])
            .save_file()
        else {
            return;
        };
        let is_mta = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("mta"));
        if is_mta {
            if let Some(grp) = self
                .settings
                .action_groups
                .get(self.dialogs.batch.selected_group_idx)
            {
                let _ = std::fs::write(path, format_mta_ini(grp));
            }
        } else if let Ok(json) = serde_json::to_string_pretty(&self.settings.action_groups) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn import_action_group_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Actions (.mta / .json)", &["mta", "json"])
            .pick_file()
        else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        if let Ok(imported) = serde_json::from_str::<Vec<ActionGroup>>(&text) {
            self.settings.action_groups.extend(imported);
            self.dialogs.batch.error = None;
        } else {
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported MTA");
            match parse_mta_ini(name, &text) {
                Ok(grp) => {
                    self.settings.action_groups.push(grp);
                    self.dialogs.batch.error = None;
                }
                Err(e) => {
                    self.dialogs.batch.error = Some(e);
                }
            }
        }
    }
}

