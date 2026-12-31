use std::path::PathBuf;

use crate::core::model::{CoverEdit, FieldKey, SharedTagData, Track};

#[derive(Debug, Clone)]
pub struct TrackSnapshot {
    pub track_id: u64,
    pub path: PathBuf,
    pub tags: SharedTagData,
    pub cover_edit: CoverEdit,
}

impl TrackSnapshot {
    pub fn from_track(track: &Track) -> Self {
        Self {
            track_id: track.id,
            path: track.path.clone(),
            tags: track.current_tags.clone(),
            cover_edit: track.cover_edit.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum HistoryPayload {
    Tags {
        before: Vec<TrackSnapshot>,
        after: Vec<TrackSnapshot>,
    },
    Rename {
        /// (track_id, old_path, new_path)
        moves: Vec<(u64, PathBuf, PathBuf)>,
    },
}

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub label: String,
    pub payload: HistoryPayload,
    pub coalesce_tag: Option<(u64, FieldKey)>,
}

#[derive(Debug, Default)]
pub struct UndoHistory {
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
}

impl UndoHistory {
    const MAX_ENTRIES: usize = 64;

    pub fn push(&mut self, entry: HistoryEntry) {
        let is_empty = match &entry.payload {
            HistoryPayload::Tags { before, .. } => before.is_empty(),
            HistoryPayload::Rename { moves } => moves.is_empty(),
        };
        if is_empty {
            return;
        }
        self.redo_stack.clear();

        if let Some(tag) = entry.coalesce_tag
            && let HistoryPayload::Tags {
                after: new_after, ..
            } = &entry.payload
            && let Some(last) = self.undo_stack.last_mut()
            && last.coalesce_tag == Some(tag)
            && let HistoryPayload::Tags { after, .. } = &mut last.payload
            && after.len() == new_after.len()
        {
            *after = new_after.clone();
            return;
        }

        self.undo_stack.push(entry);
        if self.undo_stack.len() > Self::MAX_ENTRIES {
            self.undo_stack.remove(0);
        }
    }

    pub fn matches_coalesce(&self, tag: Option<(u64, FieldKey)>, track_count: usize) -> bool {
        let Some(tag) = tag else {
            return false;
        };
        let Some(last) = self.undo_stack.last() else {
            return false;
        };
        last.coalesce_tag == Some(tag)
            && matches!(&last.payload, HistoryPayload::Tags { after, .. } if after.len() == track_count)
    }

    pub fn update_coalesced_after(
        &mut self,
        tag: (u64, FieldKey),
        new_after: Vec<TrackSnapshot>,
    ) -> bool {
        if let Some(last) = self.undo_stack.last_mut()
            && last.coalesce_tag == Some(tag)
            && let HistoryPayload::Tags { after, .. } = &mut last.payload
            && after.len() == new_after.len()
        {
            self.redo_stack.clear();
            *after = new_after;
            return true;
        }
        false
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo_stack.last().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo_stack.last().map(|e| e.label.as_str())
    }

    pub fn pop_undo(&mut self) -> Option<HistoryEntry> {
        let entry = self.undo_stack.pop()?;
        self.redo_stack.push(entry.clone());
        Some(entry)
    }

    pub fn pop_redo(&mut self) -> Option<HistoryEntry> {
        let entry = self.redo_stack.pop()?;
        self.undo_stack.push(entry.clone());
        Some(entry)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

