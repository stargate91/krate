use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::core::filter::CompiledFilter;
use crate::core::model::{FieldKey, HistoryEntry, HistoryPayload, Track, TrackSnapshot, UndoHistory};
use crate::core::settings::{ColumnDef, ViewRefreshOpts};
use crate::core::sort::{SortColumnSpec, sort_visible_indices};

/// Pure UI-independent state for the loaded track list, filter/sort view, selection, and undo history.
pub struct WorkspaceState {
    pub tracks: Vec<Track>,
    pub track_index_by_id: HashMap<u64, usize>,
    pub sorted_indices: Vec<usize>,
    pub visible_indices: Vec<usize>,
    pub selected_ids: HashSet<u64>,
    pub selection_anchor_vis_idx: Option<usize>,
    pub scroll_to_vis_idx: Option<usize>,

    pub filter_query: String,
    pub sort_stack: Vec<SortColumnSpec>,
    pub manual_order_mode: bool,
    pub view_dirty: bool,
    pub sort_needed: bool,
    pub content_rev: u64,
    pub drafts_rev: u64,
    pub vocab_rev: u64,
    pub pending_coalesce_after: Option<((u64, FieldKey), Vec<u64>)>,
    pub compiled_filter_cache: Option<(String, CompiledFilter)>,

    pub history: UndoHistory,
    pub removed_undo_stack: Vec<Vec<(usize, Track)>>,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            tracks: Vec::new(),
            track_index_by_id: HashMap::new(),
            sorted_indices: Vec::new(),
            visible_indices: Vec::new(),
            selected_ids: HashSet::new(),
            selection_anchor_vis_idx: None,
            scroll_to_vis_idx: None,
            filter_query: String::new(),
            sort_stack: vec![SortColumnSpec::default()],
            manual_order_mode: false,
            view_dirty: false,
            sort_needed: false,
            content_rev: 1,
            drafts_rev: 1,
            vocab_rev: 1,
            pending_coalesce_after: None,
            compiled_filter_cache: None,
            history: UndoHistory::default(),
            removed_undo_stack: Vec::new(),
        }
    }
}

impl WorkspaceState {
    pub fn track_by_id(&self, id: u64) -> Option<&Track> {
        self.track_index_by_id.get(&id).map(|&idx| &self.tracks[idx])
    }

    pub fn track_by_id_mut(&mut self, id: u64) -> Option<&mut Track> {
        self.track_index_by_id
            .get(&id)
            .copied()
            .map(|idx| &mut self.tracks[idx])
    }

    pub fn rebuild_track_index(&mut self) {
        self.track_index_by_id.clear();
        for (i, t) in self.tracks.iter().enumerate() {
            self.track_index_by_id.insert(t.id, i);
        }
    }

    pub fn bump_content_rev(&mut self) {
        self.content_rev = self.content_rev.wrapping_add(1);
    }

    pub fn bump_drafts_rev(&mut self) {
        self.drafts_rev = self.drafts_rev.wrapping_add(1);
        self.content_rev = self.content_rev.wrapping_add(1);
    }

    pub fn bump_vocab_rev(&mut self) {
        self.vocab_rev = self.vocab_rev.wrapping_add(1);
    }

    pub fn flush_pending_coalesce(&mut self) {
        if let Some((tag, ids)) = self.pending_coalesce_after.take() {
            let after = self.capture_snapshots(&ids);
            if !self.history.update_coalesced_after(tag, after) {
                tracing::warn!(field = ?tag.1, "Coalesced history entry missing during flush");
            }
            self.bump_vocab_rev();
        }
    }

    pub fn clear_for_scan(&mut self) {
        self.tracks.clear();
        self.track_index_by_id.clear();
        self.sorted_indices.clear();
        self.visible_indices.clear();
        self.selected_ids.clear();
        self.selection_anchor_vis_idx = None;
        self.pending_coalesce_after = None;
        self.history.clear();
        self.removed_undo_stack.clear();
        self.bump_content_rev();
        self.bump_vocab_rev();
    }

    fn cached_filter(&mut self, query: &str) -> &CompiledFilter {
        let matches_cached = self
            .compiled_filter_cache
            .as_ref()
            .is_some_and(|(q, _)| q == query);
        if !matches_cached {
            let compiled = CompiledFilter::parse(query);
            self.compiled_filter_cache = Some((query.to_string(), compiled));
        }
        &self.compiled_filter_cache.as_ref().unwrap().1
    }

    pub fn append_scanned_batch(
        &mut self,
        tracks: Vec<Track>,
        show_filter_bar: bool,
        show_only_dirty: bool,
    ) {
        let start_idx = self.tracks.len();
        let has_query = show_filter_bar && !self.filter_query.trim().is_empty();
        if has_query {
            let query = self.filter_query.clone();
            let _ = self.cached_filter(&query);
        }
        let compiled = if has_query {
            self.compiled_filter_cache.as_ref().map(|(_, c)| c)
        } else {
            None
        };
        for (offset, t) in tracks.into_iter().enumerate() {
            let global_idx = start_idx + offset;
            self.track_index_by_id.insert(t.id, global_idx);
            self.sorted_indices.push(global_idx);
            let visible = (!show_only_dirty || t.is_dirty())
                && compiled.is_none_or(|c| c.matches(&t, show_only_dirty));
            if visible {
                self.visible_indices.push(global_idx);
            }
            self.tracks.push(t);
        }
        self.bump_content_rev();
        self.bump_vocab_rev();
    }

    pub fn retain_tracks(&mut self, del_set: &HashSet<u64>) {
        if del_set.is_empty() {
            return;
        }
        self.flush_pending_coalesce();
        self.tracks.retain(|t| !del_set.contains(&t.id));
        self.rebuild_track_index();
        self.selected_ids.retain(|id| !del_set.contains(id));
        self.view_dirty = true;
        self.sort_needed = true;
        self.bump_content_rev();
        self.bump_vocab_rev();
    }

    pub fn capture_snapshots(&self, ids: &[u64]) -> Vec<TrackSnapshot> {
        ids.iter()
            .filter_map(|id| self.track_by_id(*id))
            .map(TrackSnapshot::from_track)
            .collect()
    }

    pub fn push_tag_history(
        &mut self,
        label: impl Into<String>,
        before: Vec<TrackSnapshot>,
        coalesce_tag: Option<(u64, FieldKey)>,
    ) {
        self.flush_pending_coalesce();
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
            self.bump_drafts_rev();
            self.bump_vocab_rev();
        }
    }

    pub fn apply_snapshots(&mut self, snaps: &[TrackSnapshot]) {
        self.flush_pending_coalesce();
        for snap in snaps {
            if let Some(tr) = self.track_by_id_mut(snap.track_id) {
                tr.current_tags = snap.tags.clone();
                tr.cover_edit = snap.cover_edit.clone();
            }
        }
        self.view_dirty = true;
        self.sort_needed = true;
        self.bump_drafts_rev();
        self.bump_vocab_rev();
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

    pub fn refresh_visible_view<'a>(&mut self, opts: impl Into<ViewRefreshOpts<'a>>, scanning: bool) {
        let opts = opts.into();
        let focused_id = self
            .selection_anchor_vis_idx
            .and_then(|vis| self.visible_indices.get(vis))
            .map(|&t_idx| self.tracks[t_idx].id)
            .or_else(|| self.selected_ids.iter().next().copied());
        let query = if opts.show_filter_bar {
            self.filter_query.clone()
        } else {
            String::new()
        };
        let only_dirty = opts.show_only_dirty;

        // Sort master permutation only when sort order or track list actually changed, so
        // filter-only typing runs in O(N) without re-sorting O(N log N).
        let use_sorted = !scanning && !self.manual_order_mode;
        if use_sorted && (self.sort_needed || self.sorted_indices.len() != self.tracks.len()) {
            self.sorted_indices.clear();
            self.sorted_indices.extend(0..self.tracks.len());
            sort_visible_indices(
                &self.tracks,
                &mut self.sorted_indices,
                &self.sort_stack,
                opts.column_defs,
                opts.natural_sorting,
            );
            self.sort_needed = false;
        }

        let indices: Vec<usize> = if query.trim().is_empty() {
            if !only_dirty {
                if use_sorted {
                    self.sorted_indices.clone()
                } else {
                    (0..self.tracks.len()).collect()
                }
            } else if use_sorted {
                self.sorted_indices
                    .iter()
                    .copied()
                    .filter(|&i| self.tracks[i].is_dirty())
                    .collect()
            } else {
                self.tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| t.is_dirty())
                    .map(|(i, _)| i)
                    .collect()
            }
        } else {
            let _ = self.cached_filter(&query);
            let compiled = &self.compiled_filter_cache.as_ref().unwrap().1;
            if use_sorted {
                self.sorted_indices
                    .iter()
                    .copied()
                    .filter(|&i| compiled.matches(&self.tracks[i], only_dirty))
                    .collect()
            } else {
                self.tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| compiled.matches(t, only_dirty))
                    .map(|(i, _)| i)
                    .collect()
            }
        };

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

    pub fn select_all_visible(&mut self) {
        self.selected_ids.clear();
        for &idx in &self.visible_indices {
            self.selected_ids.insert(self.tracks[idx].id);
        }
    }

    pub fn invert_selection(&mut self) {
        let prev = std::mem::take(&mut self.selected_ids);
        for &idx in &self.visible_indices {
            let id = self.tracks[idx].id;
            if !prev.contains(&id) {
                self.selected_ids.insert(id);
            }
        }
    }

    pub fn unselect_all(&mut self) {
        self.selected_ids.clear();
        self.selection_anchor_vis_idx = None;
    }

    /// Applies mouse click selection (`ctrl` toggle / `shift` range) on `visible_indices[vis_idx]`.
    pub fn select_row_with_modifiers(
        &mut self,
        vis_idx: usize,
        track_id: u64,
        ctrl: bool,
        shift: bool,
    ) {
        if shift {
            let anchor = self.selection_anchor_vis_idx.unwrap_or(vis_idx);
            let start = anchor.min(vis_idx);
            let end = anchor.max(vis_idx);
            if !ctrl {
                self.selected_ids.clear();
            }
            for i in start..=end {
                if let Some(&t_idx) = self.visible_indices.get(i) {
                    self.selected_ids.insert(self.tracks[t_idx].id);
                }
            }
        } else if ctrl {
            if !self.selected_ids.remove(&track_id) {
                self.selected_ids.insert(track_id);
            }
            self.selection_anchor_vis_idx = Some(vis_idx);
        } else {
            self.selected_ids.clear();
            self.selected_ids.insert(track_id);
            self.selection_anchor_vis_idx = Some(vis_idx);
        }
    }

    /// Steps selection up/down in `visible_indices` by `delta` rows, extending when `extend` is true.
    pub fn step_selection_by(&mut self, delta: isize, extend: bool) -> Option<usize> {
        let row_count = self.visible_indices.len();
        if row_count == 0 {
            return None;
        }
        let cur = self.selection_anchor_vis_idx.unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, (row_count - 1) as isize) as usize;
        let id = self.tracks[self.visible_indices[next]].id;
        if !extend {
            self.selected_ids.clear();
        }
        self.selected_ids.insert(id);
        self.selection_anchor_vis_idx = Some(next);
        self.scroll_to_vis_idx = Some(next);
        Some(next)
    }

    /// Updates track paths under `old_dir` to `new_dir` and records a rename history entry.
    pub fn apply_directory_rename(&mut self, old_dir: &Path, new_dir: &Path) -> bool {
        let mut moves = Vec::new();
        for tr in &mut self.tracks {
            if let Ok(rel) = tr.path.strip_prefix(old_dir) {
                let old_p = tr.path.clone();
                let new_p = new_dir.join(rel);
                tr.update_path(new_p.clone());
                moves.push((tr.id, old_p, new_p));
            }
        }
        if moves.is_empty() {
            return false;
        }
        self.history.push(HistoryEntry {
            label: "Format _DIRECTORY".to_string(),
            payload: HistoryPayload::Rename { moves },
            coalesce_tag: None,
        });
        self.view_dirty = true;
        self.sort_needed = true;
        true
    }

    pub fn remove_selected_from_list(&mut self) -> usize {
        if self.selected_ids.is_empty() {
            return 0;
        }
        self.flush_pending_coalesce();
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
        self.view_dirty = true;
        self.sort_needed = true;
        self.bump_content_rev();
        self.bump_vocab_rev();
        count
    }

    pub fn undo_remove_from_list(&mut self) -> Option<usize> {
        self.flush_pending_coalesce();
        let entries = self.removed_undo_stack.pop()?;
        let count = entries.len();
        self.selected_ids.clear();
        for (idx, track) in entries {
            self.selected_ids.insert(track.id);
            let pos = idx.min(self.tracks.len());
            self.tracks.insert(pos, track);
        }
        self.rebuild_track_index();
        self.view_dirty = true;
        self.sort_needed = true;
        self.bump_content_rev();
        self.bump_vocab_rev();
        Some(count)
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
        let vis_count = reordered.len();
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
        self.visible_indices = (0..vis_count).collect();
        self.view_dirty = false;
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
            for &vis_idx in &self.visible_indices {
                self.track_index_by_id
                    .insert(self.tracks[vis_idx].id, vis_idx);
            }
            if let Some(vis) = first_moved_vis {
                self.selection_anchor_vis_idx = Some(vis);
                self.scroll_to_vis_idx = Some(vis);
            }
        }
    }

    pub fn move_selected_to_top(&mut self) {
        self.move_selected_to_edge(false);
    }

    pub fn move_selected_to_bottom(&mut self) {
        self.move_selected_to_edge(true);
    }

    fn move_selected_to_edge(&mut self, to_bottom: bool) {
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
        let ordered = if to_bottom {
            unselected.into_iter().chain(selected).collect::<Vec<_>>()
        } else {
            selected.into_iter().chain(unselected).collect::<Vec<_>>()
        };
        let mut ord_iter = ordered.into_iter();
        for &idx in &vis {
            slots[idx] = ord_iter.next();
        }
        self.tracks = slots.into_iter().flatten().collect();
        self.rebuild_track_index();
        self.scroll_to_vis_idx = Some(if to_bottom {
            self.visible_indices.len().saturating_sub(1)
        } else {
            0
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{AudioProperties, CoverEdit, SharedTagData};

    fn mk_track(id: u64, path: &str) -> Track {
        let p = std::path::PathBuf::from(path);
        let file_name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        Track {
            id,
            path: p,
            file_name,
            original_tags: SharedTagData::default(),
            current_tags: SharedTagData::default(),
            original_has_cover: false,
            original_cover_count: 0,
            cover_edit: CoverEdit::Unchanged { cover_count: 0 },
            tag_summary: String::new(),
            tag_read: String::new(),
            properties: AudioProperties::default(),
            file_size_bytes: 0,
            file_mod_date: String::new(),
            file_create_date: String::new(),
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        }
    }

    #[test]
    fn selection_modifiers_step_and_dir_rename_work() {
        let mut ws = WorkspaceState {
            tracks: vec![
                mk_track(10, "/music/old/01.flac"),
                mk_track(20, "/music/old/02.flac"),
                mk_track(30, "/music/old/03.flac"),
            ],
            ..Default::default()
        };
        ws.rebuild_track_index();
        ws.visible_indices = vec![0, 1, 2];

        ws.select_row_with_modifiers(0, 10, false, false);
        assert_eq!(ws.selected_ids, HashSet::from([10]));

        ws.select_row_with_modifiers(2, 30, false, true);
        assert_eq!(ws.selected_ids, HashSet::from([10, 20, 30]));

        ws.select_row_with_modifiers(1, 20, true, false);
        assert_eq!(ws.selected_ids, HashSet::from([10, 30]));

        assert_eq!(ws.step_selection_by(1, false), Some(2));
        assert_eq!(ws.selected_ids, HashSet::from([30]));

        assert!(ws.apply_directory_rename(Path::new("/music/old"), Path::new("/music/new")));
        assert_eq!(ws.tracks[0].path, std::path::PathBuf::from("/music/new/01.flac"));
        assert!(ws.history.can_undo());
    }
}

