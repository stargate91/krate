use crate::core::actions::{ActionGroup, BatchAction};

#[derive(Default)]
pub struct GroupDraftState {
    pub group_editor_open: bool,
    pub select_type_open: bool,
    pub selected_step_idx: usize,
    pub new_step_choice_idx: usize,
    pub editing_group_idx: Option<usize>,
    pub editing_step_idx: Option<usize>,
    pub editing_step_draft: Option<BatchAction>,
    pub editing_step_custom_target: String,
    pub group_preview_open: bool,
    pub draft_group_name: String,
    pub draft_group_actions: Vec<BatchAction>,
    pub draft_disabled_steps: Vec<usize>,
}

impl GroupDraftState {
    pub fn start_new_group_draft(&mut self) {
        self.group_editor_open = true;
        self.select_type_open = false;
        self.selected_step_idx = 0;
        self.editing_group_idx = None;
        self.editing_step_idx = None;
        self.editing_step_draft = None;
        self.draft_group_name = "New Action Group".to_string();
        self.draft_group_actions.clear();
        self.draft_disabled_steps.clear();
    }

    pub fn start_edit_group_draft(&mut self, idx: usize, group: &ActionGroup) {
        self.group_editor_open = true;
        self.select_type_open = false;
        self.selected_step_idx = 0;
        self.draft_group_name = group.name.clone();
        self.draft_group_actions = group.actions.clone();
        self.draft_disabled_steps = group.disabled_steps.clone();
        self.editing_group_idx = Some(idx);
        self.editing_step_idx = None;
        self.editing_step_draft = None;
    }

    pub fn cancel_group_draft(&mut self) {
        self.group_editor_open = false;
        self.select_type_open = false;
        self.selected_step_idx = 0;
        self.editing_group_idx = None;
        self.editing_step_idx = None;
        self.editing_step_draft = None;
        self.draft_group_name.clear();
        self.draft_group_actions.clear();
        self.draft_disabled_steps.clear();
    }

    pub fn add_draft_step(&mut self, action: BatchAction) {
        self.draft_group_actions.push(action.clone());
        let new_idx = self.draft_group_actions.len() - 1;
        self.selected_step_idx = new_idx;
        self.editing_step_idx = Some(new_idx);
        self.editing_step_draft = Some(action);
    }

    pub fn begin_edit_draft_step(&mut self, idx: usize) {
        if let Some(act) = self.draft_group_actions.get(idx).cloned() {
            self.selected_step_idx = idx;
            self.editing_step_idx = Some(idx);
            self.editing_step_draft = Some(act);
        }
    }

    pub fn commit_edit_draft_step(&mut self) {
        if let (Some(step_idx), Some(updated)) =
            (self.editing_step_idx.take(), self.editing_step_draft.take())
            && step_idx < self.draft_group_actions.len()
        {
            self.draft_group_actions[step_idx] = updated;
            self.selected_step_idx = step_idx;
        }
    }

    pub fn cancel_edit_draft_step(&mut self) {
        self.editing_step_idx = None;
        self.editing_step_draft = None;
    }

    pub fn duplicate_draft_step(&mut self, idx: usize) {
        if let Some(act) = self.draft_group_actions.get(idx).cloned() {
            self.draft_group_actions.insert(idx + 1, act);
            self.selected_step_idx = idx + 1;
        }
    }

    pub fn swap_draft_steps(&mut self, a: usize, b: usize) {
        if a < self.draft_group_actions.len() && b < self.draft_group_actions.len() {
            self.draft_group_actions.swap(a, b);
            self.selected_step_idx = b;
            self.editing_step_idx = None;
            self.editing_step_draft = None;
        }
    }

    pub fn remove_draft_step(&mut self, idx: usize) {
        if idx >= self.draft_group_actions.len() {
            return;
        }
        self.draft_group_actions.remove(idx);
        self.draft_disabled_steps.retain(|&x| x != idx);
        for d in &mut self.draft_disabled_steps {
            if *d > idx {
                *d -= 1;
            }
        }
        if self.editing_step_idx == Some(idx) {
            self.editing_step_idx = None;
            self.editing_step_draft = None;
        } else if let Some(ed) = self.editing_step_idx
            && ed > idx
        {
            self.editing_step_idx = Some(ed - 1);
        }
        if self.selected_step_idx >= self.draft_group_actions.len() {
            self.selected_step_idx = self.draft_group_actions.len().saturating_sub(1);
        }
    }

    pub fn toggle_draft_step_enabled(&mut self, idx: usize, enabled: bool) {
        if enabled {
            self.draft_disabled_steps.retain(|&x| x != idx);
        } else if !self.draft_disabled_steps.contains(&idx) {
            self.draft_disabled_steps.push(idx);
        }
    }

    pub fn take_draft_group(&mut self) -> Option<ActionGroup> {
        let name = self.draft_group_name.trim().to_string();
        if name.is_empty() || self.draft_group_actions.is_empty() {
            return None;
        }
        let grp = ActionGroup {
            name,
            actions: std::mem::take(&mut self.draft_group_actions),
            enabled: true,
            disabled_steps: std::mem::take(&mut self.draft_disabled_steps),
        };
        self.group_editor_open = false;
        self.select_type_open = false;
        self.selected_step_idx = 0;
        self.draft_group_name.clear();
        self.editing_step_idx = None;
        self.editing_step_draft = None;
        Some(grp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_step_removal_shifts_disabled_and_editing_indices() {
        let mut st = GroupDraftState::default();
        st.start_new_group_draft();
        let mk = |name: &str| BatchAction::FormatAnyField {
            field_name: name.to_string(),
            template: "%title%".to_string(),
            pad_track: true,
        };
        st.add_draft_step(mk("A"));
        st.add_draft_step(mk("B"));
        st.add_draft_step(mk("C"));
        st.toggle_draft_step_enabled(2, false);
        st.begin_edit_draft_step(2);

        st.remove_draft_step(0);
        assert_eq!(st.draft_group_actions.len(), 2);
        assert_eq!(st.draft_disabled_steps, vec![1]);
        assert_eq!(st.editing_step_idx, Some(1));

        st.remove_draft_step(1);
        assert_eq!(st.draft_group_actions.len(), 1);
        assert!(st.draft_disabled_steps.is_empty());
        assert_eq!(st.editing_step_idx, None);

        let grp = st.take_draft_group().expect("valid group");
        assert_eq!(grp.name, "New Action Group");
        assert_eq!(grp.actions.len(), 1);
    }
}

