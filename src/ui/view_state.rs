use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::core::filter::CompiledFilter;
use crate::core::model::{FieldKey, HistoryEntry, HistoryPayload, Track, TrackSnapshot};
use crate::core::settings::ColumnDef;
use crate::core::sort::{SortColumnSpec, compare_tracks_multi_with_options};
use crate::ui::{InlineCellEdit, KrateApp};
use crate::worker::WorkerCommand;

impl KrateApp {
    pub fn capture_snapshots(&self, ids: &[u64]) -> Vec<TrackSnapshot> {
        ids.iter()
            .filter_map(|id| self.track_index_by_id.get(id).map(|&idx| &self.tracks[idx]))
            .map(TrackSnapshot::from_track)
            .collect()
    }

    pub fn push_tag_history(
        &mut self,
        label: impl Into<String>,
        before: Vec<TrackSnapshot>,
        coalesce_tag: Option<(u64, FieldKey)>,
    ) {
        let ids: Vec<u64> = before.iter().map(|s| s.track_id).collect();
        let after = self.capture_snapshots(&ids);
        let changed = before
            .iter()
            .zip(after.iter())
            .any(|(b, a)| b.tags != a.tags || b.cover_edit != a.cover_edit);
        if changed {
            self.history.push(HistoryEntry {
                label: label.into(),
                payload: HistoryPayload::Tags { before, after },
                coalesce_tag,
            });
        }
    }

    fn apply_snapshots(&mut self, snaps: &[TrackSnapshot]) {
        for snap in snaps {
            if let Some(&idx) = self.track_index_by_id.get(&snap.track_id) {
                self.tracks[idx].current_tags = snap.tags.clone();
                self.tracks[idx].cover_edit = snap.cover_edit.clone();
            }
        }
        self.cover_texture = None;
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
    }

    pub fn undo(&mut self) {
        let s = self.strings();
        if let Some(entry) = self.history.pop_undo() {
            let label = entry.label.clone();
            match entry.payload {
                HistoryPayload::Tags { before, .. } => {
                    self.apply_snapshots(&before);
                }
                HistoryPayload::Rename { moves } => {
                    let jobs: Vec<(u64, PathBuf, PathBuf)> = moves
                        .into_iter()
                        .map(|(id, old_p, new_p)| (id, new_p, old_p))
                        .collect();
                    self.worker_status.renaming = true;
                    self.worker.send(WorkerCommand::MoveTracksExact {
                        jobs,
                        label: format!("{} {label}", s.undone_prefix),
                    });
                }
            }
            self.status_message = format!("{} {label}", s.undone_prefix);
        }
    }

    pub fn redo(&mut self) {
        let s = self.strings();
        if let Some(entry) = self.history.pop_redo() {
            let label = entry.label.clone();
            match entry.payload {
                HistoryPayload::Tags { after, .. } => {
                    self.apply_snapshots(&after);
                }
                HistoryPayload::Rename { moves } => {
                    self.worker_status.renaming = true;
                    self.worker.send(WorkerCommand::MoveTracksExact {
                        jobs: moves,
                        label: format!("{} {label}", s.redone_prefix),
                    });
                }
            }
            self.status_message = format!("{} {label}", s.redone_prefix);
        }
    }


    pub fn selected_tracks_in_display_order(&self) -> Vec<&Track> {
        self.visible_indices
            .iter()
            .filter_map(|&idx| {
                let t = &self.tracks[idx];
                self.selected_ids.contains(&t.id).then_some(t)
            })
            .collect()
    }

    pub fn target_tracks_for_tool(&self) -> Vec<&Track> {
        let sel = self.selected_tracks_in_display_order();
        if !sel.is_empty() {
            sel
        } else {
            self.visible_indices.iter().map(|&i| &self.tracks[i]).collect()
        }
    }

    pub fn dirty_count(&self) -> usize {
        self.tracks.iter().filter(|t| t.is_dirty()).count()
    }

    pub fn on_selection_changed(&mut self, prev_selected: &HashSet<u64>) {
        if !self.settings.auto_save_on_selection_change || self.worker_status.saving {
            return;
        }
        let left_dirty: Vec<Track> = prev_selected
            .iter()
            .filter(|id| !self.selected_ids.contains(id))
            .filter_map(|id| self.track_index_by_id.get(id).map(|&i| &self.tracks[i]))
            .filter(|t| t.is_dirty())
            .cloned()
            .collect();
        if !left_dirty.is_empty() {
            self.dispatch_save_tracks(left_dirty);
        }
    }

    pub fn refresh_visible_view(&mut self) {
        let focused_id = self
            .selection_anchor_vis_idx
            .and_then(|vis| self.visible_indices.get(vis))
            .map(|&t_idx| self.tracks[t_idx].id)
            .or_else(|| self.selected_ids.iter().next().copied());
        let compiled = if self.settings.show_filter_bar {
            CompiledFilter::parse(&self.filter_query)
        } else {
            CompiledFilter::parse("")
        };
        let only_dirty = self.settings.show_only_dirty;
        let mut indices: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| compiled.matches(t, only_dirty))
            .map(|(i, _)| i)
            .collect();

        if !self.worker_status.scanning && !self.manual_order_mode {
            let stack = &self.sort_stack;
            let defs = &self.settings.column_defs;
            let tracks = &self.tracks;
            let natural = self.settings.natural_sorting;
            indices.sort_by(|&a, &b| {
                compare_tracks_multi_with_options(&tracks[a], &tracks[b], stack, defs, natural)
            });
            self.sort_needed = false;
        }

        if let Some(fid) = focused_id
            && indices != self.visible_indices
            && let Some(new_vis) = indices.iter().position(|&ti| self.tracks[ti].id == fid)
        {
            self.selection_anchor_vis_idx = Some(new_vis);
            if self.scroll_to_vis_idx.is_none() {
                self.scroll_to_vis_idx = Some(new_vis);
            }
        }

        self.visible_indices = indices;
        self.view_dirty = false;
    }

    fn rebuild_track_index(&mut self) {
        self.track_index_by_id.clear();
        for (i, t) in self.tracks.iter().enumerate() {
            self.track_index_by_id.insert(t.id, i);
        }
    }

    pub fn push_sort_column(&mut self, col: &ColumnDef, multi_shift: bool) {
        self.manual_order_mode = false;
        if multi_shift {
            if let Some(existing) = self.sort_stack.iter_mut().find(|s| s.column_id == col.id) {
                existing.ascending = !existing.ascending;
            } else {
                self.sort_stack.push(SortColumnSpec {
                    column_id: col.id.clone(),
                    builtin: col.builtin_id,
                    sort_pattern: col.sort_pattern.clone(),
                    numeric: col.numeric_sort,
                    ascending: true,
                });
            }
        } else if self.sort_stack.len() == 1 && self.sort_stack[0].column_id == col.id {
            self.sort_stack[0].ascending = !self.sort_stack[0].ascending;
        } else {
            self.sort_stack = vec![SortColumnSpec {
                column_id: col.id.clone(),
                builtin: col.builtin_id,
                sort_pattern: col.sort_pattern.clone(),
                numeric: col.numeric_sort,
                ascending: true,
            }];
        }
        self.view_dirty = true;
        self.sort_needed = true;
    }

    pub fn invert_selection(&mut self) {
        let prev = std::mem::take(&mut self.selected_ids);
        for &idx in &self.visible_indices {
            let id = self.tracks[idx].id;
            if !prev.contains(&id) {
                self.selected_ids.insert(id);
            }
        }
        self.editor_sync_needed = true;
    }

    pub fn unselect_all(&mut self) {
        self.selected_ids.clear();
        self.selection_anchor_vis_idx = None;
        self.editor_sync_needed = true;
    }

    pub fn remove_selected_from_list(&mut self) {
        if self.selected_ids.is_empty() {
            return;
        }
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.tracks.len());
        for (idx, t) in self.tracks.drain(..).enumerate() {
            if self.selected_ids.contains(&t.id) {
                removed.push((idx, t));
            } else {
                kept.push(t);
            }
        }
        self.tracks = kept;
        let count = removed.len();
        if count > 0 {
            self.removed_undo_stack.push(removed);
            if self.removed_undo_stack.len() > 25 {
                self.removed_undo_stack.remove(0);
            }
        }
        self.selected_ids.clear();
        self.selection_anchor_vis_idx = None;
        self.rebuild_track_index();
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.status_message = format!("Removed {count} file(s) from workspace list.");
    }

    pub fn undo_remove_from_list(&mut self) {
        let Some(entries) = self.removed_undo_stack.pop() else {
            return;
        };
        let count = entries.len();
        self.selected_ids.clear();
        for (idx, track) in entries {
            self.selected_ids.insert(track.id);
            let pos = idx.min(self.tracks.len());
            self.tracks.insert(pos, track);
        }
        self.rebuild_track_index();
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.status_message = format!("Restored {count} file(s) to workspace list.");
    }

    fn enter_manual_order_mode(&mut self) {
        if self.manual_order_mode {
            return;
        }
        let vis_set: HashSet<usize> = self.visible_indices.iter().copied().collect();
        let mut reordered = Vec::with_capacity(self.tracks.len());
        let mut placeholders: Vec<Option<Track>> = self.tracks.drain(..).map(Some).collect();
        for &idx in &self.visible_indices {
            if let Some(t) = placeholders[idx].take() {
                reordered.push(t);
            }
        }
        for (idx, slot) in placeholders.into_iter().enumerate() {
            if !vis_set.contains(&idx)
                && let Some(t) = slot
            {
                reordered.push(t);
            }
        }
        self.tracks = reordered;
        self.rebuild_track_index();
        self.manual_order_mode = true;
        self.refresh_visible_view();
    }

    pub fn move_selected_rows(&mut self, delta: isize) {
        if self.selected_ids.is_empty() || self.visible_indices.is_empty() || delta == 0 {
            return;
        }
        self.enter_manual_order_mode();
        let len = self.visible_indices.len();
        let mut moved = false;
        let mut first_moved_vis = None;

        if delta < 0 {
            for v in 1..len {
                let a = self.visible_indices[v - 1];
                let b = self.visible_indices[v];
                let a_sel = self.selected_ids.contains(&self.tracks[a].id);
                let b_sel = self.selected_ids.contains(&self.tracks[b].id);
                if b_sel && !a_sel {
                    self.tracks.swap(a, b);
                    moved = true;
                    if first_moved_vis.is_none() {
                        first_moved_vis = Some(v - 1);
                    }
                }
            }
        } else {
            for v in (0..len.saturating_sub(1)).rev() {
                let a = self.visible_indices[v];
                let b = self.visible_indices[v + 1];
                let a_sel = self.selected_ids.contains(&self.tracks[a].id);
                let b_sel = self.selected_ids.contains(&self.tracks[b].id);
                if a_sel && !b_sel {
                    self.tracks.swap(a, b);
                    moved = true;
                    first_moved_vis = Some(v + 1);
                }
            }
        }

        if moved {
            self.rebuild_track_index();
            if let Some(vis) = first_moved_vis {
                self.selection_anchor_vis_idx = Some(vis);
                self.scroll_to_vis_idx = Some(vis);
            }
        }
    }

    pub fn move_selected_to_bottom(&mut self) {
        if self.selected_ids.is_empty() || self.visible_indices.is_empty() {
            return;
        }
        self.enter_manual_order_mode();
        let vis = self.visible_indices.clone();
        let mut unselected = Vec::new();
        let mut selected = Vec::new();
        let mut slots: Vec<Option<Track>> = self.tracks.drain(..).map(Some).collect();
        for &idx in &vis {
            if let Some(t) = slots[idx].take() {
                if self.selected_ids.contains(&t.id) {
                    selected.push(t);
                } else {
                    unselected.push(t);
                }
            }
        }
        let mut ordered = unselected;
        ordered.extend(selected);
        let mut ord_iter = ordered.into_iter();
        for &idx in &vis {
            slots[idx] = ord_iter.next();
        }
        self.tracks = slots.into_iter().flatten().collect();
        self.rebuild_track_index();
        self.scroll_to_vis_idx = Some(self.visible_indices.len().saturating_sub(1));
    }


    pub fn start_inline_edit(&mut self, track_id: u64, field_name: &str) {
        if let Some(&idx) = self.track_index_by_id.get(&track_id) {
            let norm = field_name.trim().to_ascii_uppercase();
            let buffer = if norm == "_FILENAME" {
                self.tracks[idx].file_name.clone()
            } else {
                self.tracks[idx].current_tags.get_any(&norm)
            };
            self.inline_edit = Some(InlineCellEdit {
                track_id,
                buffer,
                field_name: norm,
                just_started: true,
            });
        }
    }

    pub fn commit_inline_edit(&mut self) {
        let Some(edit) = self.inline_edit.take() else {
            return;
        };
        let s = self.strings();
        if edit.field_name == "_FILENAME" {
            if let Some(&idx) = self.track_index_by_id.get(&edit.track_id) {
                let mut new_name = edit.buffer.trim().to_string();
                if new_name.is_empty() {
                    return;
                }
                if Path::new(&new_name).extension().is_none()
                    && let Some(orig_ext) = self.tracks[idx].path.extension().and_then(|e| e.to_str())
                {
                    new_name.push('.');
                    new_name.push_str(orig_ext);
                }
                if new_name != self.tracks[idx].file_name {
                    self.worker_status.renaming = true;
                    self.worker.send(WorkerCommand::RenameTracks {
                        jobs: vec![(edit.track_id, self.tracks[idx].path.clone(), new_name)],
                        prune_empty_dirs: false,
                        move_companion_files: false,
                    });
                }
            }
            return;
        }
        let before = self.capture_snapshots(&[edit.track_id]);
        if let Some(&idx) = self.track_index_by_id.get(&edit.track_id) {
            self.tracks[idx]
                .current_tags
                .set_any(&edit.field_name, edit.buffer);
        }
        let label = FieldKey::from_name(&edit.field_name)
            .map(|k| s.field_label(k).to_string())
            .unwrap_or_else(|| edit.field_name.clone());
        self.push_tag_history(format!("{label} {}", s.hist_edit_suffix), before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.maybe_auto_save();
    }

}
