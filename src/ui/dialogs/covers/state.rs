use std::collections::{HashMap, HashSet};

use eframe::egui;

use crate::core::model::{CoverArt, CoverKind};

#[derive(Debug, Clone)]
pub struct ManagedCoverSlot {
    pub art: CoverArt,
    pub track_ids: HashSet<u64>,
}

#[derive(Default)]
pub struct ManageCoversDialogState {
    pub slots: Vec<ManagedCoverSlot>,
    pub total_selected: usize,
    pub selected_idx: Option<usize>,
    pub ordered_track_ids: Vec<u64>,
    pub initial_per_track: HashMap<u64, Vec<CoverArt>>,
    pub textures: HashMap<String, egui::TextureHandle>,
    pub description_modal_open: bool,
    pub description_draft: String,
}

impl ManageCoversDialogState {
    /// Aggregates per-track cover lists into deduplicated shared slots.
    pub fn load_from_tracks(
        &mut self,
        ordered_ids: Vec<u64>,
        per_track: Vec<(u64, Vec<CoverArt>)>,
    ) {
        let mut slots: Vec<ManagedCoverSlot> = Vec::new();
        let mut initial_per_track: HashMap<u64, Vec<CoverArt>> =
            HashMap::with_capacity(per_track.len());

        for (id, list) in per_track {
            for art in &list {
                if let Some(existing) = slots.iter_mut().find(|s| {
                    s.art.data == art.data
                        && s.art.pic_type == art.pic_type
                        && s.art.description == art.description
                }) {
                    existing.track_ids.insert(id);
                } else {
                    slots.push(ManagedCoverSlot {
                        art: art.clone(),
                        track_ids: HashSet::from([id]),
                    });
                }
            }
            initial_per_track.insert(id, list);
        }

        self.selected_idx = (!slots.is_empty()).then_some(0);
        self.slots = slots;
        self.total_selected = ordered_ids.len();
        self.ordered_track_ids = ordered_ids;
        self.initial_per_track = initial_per_track;
        self.textures.clear();
        self.description_modal_open = false;
    }

    /// Computes `(track_id, new_covers)` for tracks whose cover list differs from the initial state,
    /// clearing dialog buffers afterwards.
    pub fn take_pending_updates(&mut self) -> Vec<(u64, Vec<CoverArt>)> {
        let slots = std::mem::take(&mut self.slots);
        let initial = std::mem::take(&mut self.initial_per_track);
        let ordered_ids = std::mem::take(&mut self.ordered_track_ids);
        self.textures.clear();
        self.description_modal_open = false;

        let mut updates = Vec::new();
        for id in ordered_ids {
            let new_list: Vec<CoverArt> = slots
                .iter()
                .filter(|s| s.track_ids.contains(&id))
                .map(|s| s.art.clone())
                .collect();
            let unchanged = initial.get(&id).is_some_and(|old| *old == new_list);
            if !unchanged {
                updates.push((id, new_list));
            }
        }
        updates
    }

    pub fn add_slot_for_all(&mut self, art: CoverArt) {
        let all_ids: HashSet<u64> = self.ordered_track_ids.iter().copied().collect();
        self.slots.push(ManagedCoverSlot {
            art,
            track_ids: all_ids,
        });
        self.selected_idx = Some(self.slots.len() - 1);
        self.textures.clear();
    }

    pub fn remove_slot(&mut self, idx: usize) {
        if idx >= self.slots.len() {
            return;
        }
        self.slots.remove(idx);
        self.selected_idx = if self.slots.is_empty() {
            None
        } else {
            Some(idx.min(self.slots.len() - 1))
        };
        self.textures.clear();
    }

    pub fn replace_slot_art(&mut self, idx: usize, mut art: CoverArt) {
        if let Some(slot) = self.slots.get_mut(idx) {
            art.description = slot.art.description.clone();
            slot.art = art;
            self.textures.clear();
        }
    }

    pub fn move_slot(&mut self, idx: usize, delta: isize) {
        if idx >= self.slots.len() {
            return;
        }
        let target = idx as isize + delta;
        if target >= 0 && (target as usize) < self.slots.len() {
            let target = target as usize;
            self.slots.swap(idx, target);
            self.selected_idx = Some(target);
            self.textures.clear();
        }
    }

    pub fn apply_to_all_selected(&mut self, idx: usize) {
        let all_ids: HashSet<u64> = self.ordered_track_ids.iter().copied().collect();
        if let Some(slot) = self.slots.get_mut(idx) {
            slot.track_ids = all_ids;
        }
    }

    pub fn set_kind(&mut self, idx: usize, kind: CoverKind) {
        if let Some(slot) = self.slots.get_mut(idx) {
            slot.art.pic_type = kind;
        }
    }

    pub fn open_description_modal(&mut self, idx: usize) {
        if let Some(slot) = self.slots.get(idx) {
            self.description_draft = slot.art.description.clone();
            self.description_modal_open = true;
        }
    }

    pub fn commit_description_modal(&mut self) {
        if let Some(idx) = self.selected_idx
            && let Some(slot) = self.slots.get_mut(idx)
        {
            slot.art.description = self.description_draft.trim().to_string();
        }
        self.description_modal_open = false;
    }

    pub fn reset(&mut self) {
        self.slots.clear();
        self.initial_per_track.clear();
        self.ordered_track_ids.clear();
        self.textures.clear();
        self.description_modal_open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_aggregates_shared_covers_and_take_updates_diffs_changes() {
        let art1 = CoverArt::from_bytes_typed(CoverKind::Front, "image/png", vec![1, 2, 3]);
        let art2 = CoverArt::from_bytes_typed(CoverKind::Back, "image/png", vec![4, 5, 6]);

        let mut st = ManageCoversDialogState::default();
        st.load_from_tracks(
            vec![1, 2],
            vec![(1, vec![art1.clone()]), (2, vec![art1.clone(), art2.clone()])],
        );

        assert_eq!(st.slots.len(), 2);
        assert_eq!(st.slots[0].track_ids, HashSet::from([1, 2]));
        assert_eq!(st.slots[1].track_ids, HashSet::from([2]));

        st.apply_to_all_selected(1);
        st.move_slot(1, -1);
        assert_eq!(st.selected_idx, Some(0));

        let updates = st.take_pending_updates();
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0], (1, vec![art2.clone(), art1.clone()]));
        assert_eq!(updates[1], (2, vec![art2, art1]));
        assert!(st.slots.is_empty());
    }
}

