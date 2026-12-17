pub mod dialogs;
pub mod editor;
pub mod icons;
pub mod status;
pub mod table;
pub mod toolbar;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;

use crate::core::actions::{BatchAction, CaseMode, FieldTarget, NumberingOptions};
use crate::core::filter::{SortSpec, compare_tracks, matches_filter};
use crate::core::i18n::Strings;
use crate::core::io::{SaveOptions, load_cover_from_image_file};
use crate::core::model::{
    CoverArt, CoverEdit, FieldKey, HistoryEntry, HistoryPayload, MultiCoverSummary, Track,
    TrackSnapshot, UndoHistory,
};
use crate::core::musicbrainz::{MbReleaseDetail, MbReleaseSummary};
use crate::core::player::AudioPreviewPlayer;
use crate::core::settings::{AppSettings, ThemeMode};
use crate::worker::{WorkerCommand, WorkerEvent, WorkerHandle};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveDialog {
    None,
    TagToFilename,
    FilenameToTag,
    TrackNumbering,
    BatchActions,
    MusicBrainz,
    Columns,
    ScanErrors,
    ConfirmClose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchTab {
    Case,
    Trim,
    Regex,
    Format,
    Groups,
}

#[derive(Debug, Clone)]
pub struct InlineCellEdit {
    pub track_id: u64,
    pub field: FieldKey,
    pub buffer: String,
    pub just_started: bool,
}

pub struct DialogState {
    pub active: ActiveDialog,
    pub numbering: NumberingOptions,
    pub batch_tab: BatchTab,
    pub batch_target: FieldTarget,
    pub batch_case_mode: CaseMode,
    pub batch_collapse_spaces: bool,
    pub batch_regex_pattern: String,
    pub batch_regex_replacement: String,
    pub batch_regex_case_insensitive: bool,
    pub batch_format_target: FieldKey,
    pub batch_format_template: String,
    pub batch_error: Option<String>,
    pub selected_group_idx: usize,
    pub draft_group_name: String,
    pub draft_group_actions: Vec<BatchAction>,
    pub mb_artist_query: String,
    pub mb_album_query: String,
    pub mb_loading: bool,
    pub mb_results: Vec<MbReleaseSummary>,
    pub mb_selected_detail: Option<MbReleaseDetail>,
    pub mb_cover: Option<CoverArt>,
    pub mb_cover_texture: Option<(String, egui::TextureHandle)>,
    pub mb_fetch_cover: bool,
    pub mb_apply_cover: bool,
    pub mb_error: Option<String>,
    pub mb_local_track_ids: Vec<u64>,
    pub mb_track_offset: usize,
}

impl Default for DialogState {
    fn default() -> Self {
        Self {
            active: ActiveDialog::None,
            numbering: NumberingOptions::default(),
            batch_tab: BatchTab::Case,
            batch_target: FieldTarget::AllTextFields,
            batch_case_mode: CaseMode::TitleCase,
            batch_collapse_spaces: true,
            batch_regex_pattern: String::new(),
            batch_regex_replacement: String::new(),
            batch_regex_case_insensitive: true,
            batch_format_target: FieldKey::AlbumArtist,
            batch_format_template: "%artist%".to_string(),
            batch_error: None,
            selected_group_idx: 0,
            draft_group_name: String::new(),
            draft_group_actions: Vec::new(),
            mb_artist_query: String::new(),
            mb_album_query: String::new(),
            mb_loading: false,
            mb_results: Vec::new(),
            mb_selected_detail: None,
            mb_cover: None,
            mb_cover_texture: None,
            mb_fetch_cover: true,
            mb_apply_cover: true,
            mb_error: None,
            mb_local_track_ids: Vec::new(),
            mb_track_offset: 0,
        }
    }
}

impl DialogState {
    pub fn current_batch_action(&self) -> BatchAction {
        match self.batch_tab {
            BatchTab::Case => BatchAction::ChangeCase {
                target: self.batch_target,
                mode: self.batch_case_mode,
            },
            BatchTab::Trim => BatchAction::TrimWhitespace {
                target: self.batch_target,
                collapse_inner: self.batch_collapse_spaces,
            },
            BatchTab::Regex => BatchAction::RegexReplace {
                target: self.batch_target,
                pattern: self.batch_regex_pattern.clone(),
                replacement: self.batch_regex_replacement.clone(),
                case_insensitive: self.batch_regex_case_insensitive,
            },
            BatchTab::Format | BatchTab::Groups => BatchAction::FormatField {
                target: self.batch_format_target,
                template: self.batch_format_template.clone(),
                pad_track: true,
            },
        }
    }
}

#[derive(Debug, Default)]
pub struct WorkerStatus {
    pub scanning: bool,
    pub scan_done: usize,
    pub scan_total: usize,
    pub scan_errors: usize,
    pub saving: bool,
    pub save_done: usize,
    pub save_total: usize,
    pub renaming: bool,
}

pub struct KrateApp {
    pub settings: AppSettings,
    pub tracks: Vec<Track>,
    pub track_index_by_id: HashMap<u64, usize>,
    pub visible_indices: Vec<usize>,
    pub selected_ids: HashSet<u64>,
    pub selection_anchor_vis_idx: Option<usize>,
    pub scroll_to_vis_idx: Option<usize>,
    pub last_clicked_editable_field: FieldKey,

    pub filter_query: String,
    pub filter_focus_requested: bool,
    pub sort_spec: SortSpec,
    pub view_dirty: bool,
    pub sort_needed: bool,

    pub history: UndoHistory,
    pub inline_edit: Option<InlineCellEdit>,

    pub editor_buffers: HashMap<FieldKey, String>,
    pub editor_keep: HashMap<FieldKey, bool>,
    pub editor_sync_needed: bool,

    pub loaded_covers: HashMap<u64, Option<CoverArt>>,
    pub pending_cover_loads: HashSet<u64>,
    pub cover_texture: Option<(u64, usize, egui::TextureHandle)>,

    pub player: AudioPreviewPlayer,
    pub scan_error_log: Vec<(PathBuf, String)>,

    pub allow_close: bool,
    pub pending_close_after_save: bool,

    pub worker: WorkerHandle,
    pub worker_status: WorkerStatus,
    pub status_message: String,
    pub dialogs: DialogState,
}

impl KrateApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut settings: AppSettings = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        settings.normalize();

        apply_theme(&cc.egui_ctx, settings.theme);

        let ctx_clone = cc.egui_ctx.clone();
        let worker = WorkerHandle::spawn(Arc::new(move || {
            ctx_clone.request_repaint();
        }));

        let initial_msg = settings.locale.strings().ready_hint.to_string();

        Self {
            settings,
            tracks: Vec::new(),
            track_index_by_id: HashMap::new(),
            visible_indices: Vec::new(),
            selected_ids: HashSet::new(),
            selection_anchor_vis_idx: None,
            scroll_to_vis_idx: None,
            last_clicked_editable_field: FieldKey::Title,
            filter_query: String::new(),
            filter_focus_requested: false,
            sort_spec: SortSpec::default(),
            view_dirty: false,
            sort_needed: false,
            history: UndoHistory::default(),
            inline_edit: None,
            editor_buffers: HashMap::new(),
            editor_keep: HashMap::new(),
            editor_sync_needed: true,
            loaded_covers: HashMap::new(),
            pending_cover_loads: HashSet::new(),
            cover_texture: None,
            player: AudioPreviewPlayer::default(),
            scan_error_log: Vec::new(),
            allow_close: false,
            pending_close_after_save: false,
            worker,
            worker_status: WorkerStatus::default(),
            status_message: initial_msg,
            dialogs: DialogState::default(),
        }
    }

    pub fn strings(&self) -> &'static Strings {
        self.settings.locale.strings()
    }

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

    pub fn open_folder_dialog(&mut self, append: bool) {
        let mut dlg = rfd::FileDialog::new();
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        if let Some(folder) = dlg.pick_folder() {
            self.settings.last_folder = Some(folder.display().to_string());
            self.scan_paths(vec![folder], append);
        }
    }

    pub fn open_files_dialog(&mut self, append: bool) {
        let mut dlg = rfd::FileDialog::new().add_filter(
            "Audio",
            &[
                "mp3", "flac", "ogg", "opus", "m4a", "mp4", "aac", "wav", "aiff", "wma", "wv",
                "ape",
            ],
        );
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        if let Some(files) = dlg.pick_files()
            && !files.is_empty()
        {
            if let Some(parent) = files[0].parent() {
                self.settings.last_folder = Some(parent.display().to_string());
            }
            self.scan_paths(files, append);
        }
    }

    pub fn scan_paths(&mut self, paths: Vec<PathBuf>, append: bool) {
        if paths.is_empty() {
            return;
        }
        self.worker.send(WorkerCommand::ScanPaths { paths, append });
    }

    pub fn save_dirty_tracks(&mut self, only_selected: bool) {
        let s = self.strings();
        let to_save: Vec<Track> = self
            .tracks
            .iter()
            .filter(|t| t.is_dirty() && (!only_selected || self.selected_ids.contains(&t.id)))
            .cloned()
            .collect();

        if to_save.is_empty() {
            self.status_message = s.no_modified_to_save.to_string();
            return;
        }

        self.worker_status.saving = true;
        self.worker_status.save_done = 0;
        self.worker_status.save_total = to_save.len();
        self.status_message = format!("{} {}", to_save.len(), s.saving_progress_suffix);
        self.worker.send(WorkerCommand::SaveTracks {
            tracks: to_save,
            options: SaveOptions {
                use_id3v23: self.settings.use_id3v23,
                remove_others: self.settings.remove_legacy_tags,
            },
        });
    }

    pub fn revert_selected(&mut self) {
        let s = self.strings();
        let dirty_ids: Vec<u64> = self
            .selected_ids
            .iter()
            .copied()
            .filter(|id| {
                self.track_index_by_id
                    .get(id)
                    .is_some_and(|&idx| self.tracks[idx].is_dirty())
            })
            .collect();
        if dirty_ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&dirty_ids);
        for &id in &dirty_ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].revert_all();
            }
        }
        self.push_tag_history(s.hist_revert_selected, before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!("{} {}", dirty_ids.len(), s.reverted_selected_suffix);
    }

    pub fn revert_all_dirty(&mut self) {
        let s = self.strings();
        let dirty_ids: Vec<u64> = self
            .tracks
            .iter()
            .filter(|t| t.is_dirty())
            .map(|t| t.id)
            .collect();
        if dirty_ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&dirty_ids);
        for &id in &dirty_ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].revert_all();
            }
        }
        self.push_tag_history(s.hist_revert_all, before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!(
            "{} {} {}",
            s.reverted_all_prefix,
            dirty_ids.len(),
            s.reverted_all_suffix
        );
    }

    pub fn replace_selected_cover_from_dialog(&mut self) {
        if self.selected_ids.is_empty() {
            return;
        }
        if let Some(img_path) = rfd::FileDialog::new()
            .add_filter("Images", &["jpg", "jpeg", "png", "webp", "bmp", "gif"])
            .pick_file()
        {
            let s = self.strings();
            match load_cover_from_image_file(&img_path) {
                Ok(art) => {
                    self.apply_cover_to_selected(Some(art));
                    self.status_message = format!(
                        "{} ({}).",
                        s.cover_set_prefix,
                        img_path.file_name().and_then(|n| n.to_str()).unwrap_or("")
                    );
                }
                Err(err) => {
                    self.status_message = err;
                }
            }
        }
    }

    pub fn apply_cover_to_selected(&mut self, cover: Option<CoverArt>) {
        let s = self.strings();
        let ids: Vec<u64> = self.selected_ids.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&ids);
        for &id in &ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].cover_edit = CoverEdit::Modified(cover.clone());
            }
        }
        let label = if cover.is_some() {
            s.hist_cover_replace
        } else {
            s.hist_cover_remove
        };
        self.push_tag_history(label, before, None);
        self.cover_texture = None;
        self.editor_sync_needed = true;
        self.view_dirty = true;
    }

    pub fn export_selected_cover(&mut self) {
        let s = self.strings();
        let Some(first_id) = self.selected_ids.iter().next().copied() else {
            return;
        };
        let Some(&idx) = self.track_index_by_id.get(&first_id) else {
            return;
        };
        let track = &self.tracks[idx];
        let art = match &track.cover_edit {
            CoverEdit::Modified(opt) => opt.clone(),
            CoverEdit::Unchanged { .. } => self.loaded_covers.get(&first_id).cloned().flatten(),
        };
        let Some(art) = art else {
            self.status_message = s.cover_none_to_export.to_string();
            return;
        };
        let ext = match art.mime_type.as_str() {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        };
        if let Some(save_path) = rfd::FileDialog::new()
            .set_file_name(format!("cover.{ext}"))
            .save_file()
        {
            match std::fs::write(&save_path, art.data.as_ref()) {
                Ok(()) => {
                    self.status_message =
                        format!("{} {}", s.cover_saved_prefix, save_path.display());
                }
                Err(e) => {
                    self.status_message = format!("{} {e}", s.cover_export_err_prefix);
                }
            }
        }
    }

    pub fn preview_selected_internally(&mut self) {
        let s = self.strings();
        let target = self
            .visible_indices
            .iter()
            .map(|&i| &self.tracks[i])
            .find(|t| self.selected_ids.contains(&t.id))
            .cloned();

        if let Some(track) = target {
            let label = if track.current_tags.title.is_empty() {
                track.file_name.clone()
            } else if track.current_tags.artist.is_empty() {
                track.current_tags.title.clone()
            } else {
                format!("{} - {}", track.current_tags.artist, track.current_tags.title)
            };
            match self
                .player
                .play(&track.path, label.clone(), track.properties.duration_secs)
            {
                Ok(()) => {
                    self.status_message = format!("{} {label}", s.previewing_prefix);
                }
                Err(err) => {
                    self.status_message = err;
                }
            }
        }
    }

    pub fn open_selected_in_player(&mut self) {
        let s = self.strings();
        let target = self
            .visible_indices
            .iter()
            .map(|&i| &self.tracks[i])
            .find(|t| self.selected_ids.contains(&t.id));

        if let Some(track) = target {
            if let Err(e) = open::that(&track.path) {
                self.status_message = format!("{} {e}", s.open_player_err_prefix);
            } else {
                self.status_message = format!("{} {}", s.opened_player_prefix, track.file_name);
            }
        }
    }

    pub fn open_musicbrainz_dialog(&mut self) {
        let targets = self.target_tracks_for_tool();
        let ids: Vec<u64> = targets.iter().map(|t| t.id).collect();
        let initial = targets.first().map(|first| {
            (
                first.current_tags.artist.clone(),
                first.current_tags.album.clone(),
            )
        });
        if let Some((artist, album)) = initial {
            self.dialogs.mb_artist_query = artist;
            self.dialogs.mb_album_query = album;
        }
        self.dialogs.mb_local_track_ids = ids;
        self.dialogs.mb_track_offset = 0;
        self.dialogs.mb_error = None;
        self.dialogs.active = ActiveDialog::MusicBrainz;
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

    pub fn refresh_visible_view(&mut self) {
        let query = &self.filter_query;
        let only_dirty = self.settings.show_only_dirty;
        let mut indices: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| matches_filter(t, query, only_dirty))
            .map(|(i, _)| i)
            .collect();

        if !self.worker_status.scanning {
            let sort = self.sort_spec;
            let tracks = &self.tracks;
            indices.sort_by(|&a, &b| compare_tracks(&tracks[a], &tracks[b], sort));
            self.sort_needed = false;
        }

        self.visible_indices = indices;
        self.view_dirty = false;
    }

    pub fn ensure_selected_covers_loaded(&mut self) {
        let mut queued = 0usize;
        for &id in self.selected_ids.iter().take(32) {
            let Some(&idx) = self.track_index_by_id.get(&id) else {
                continue;
            };
            let track = &self.tracks[idx];
            if let CoverEdit::Unchanged { has_cover: true } = track.cover_edit
                && !self.loaded_covers.contains_key(&id)
                && !self.pending_cover_loads.contains(&id)
            {
                self.pending_cover_loads.insert(id);
                self.worker.send(WorkerCommand::LoadCover {
                    track_id: id,
                    path: track.path.clone(),
                });
                queued += 1;
                if queued >= 8 {
                    break;
                }
            }
        }
    }

    pub fn summarize_selected_cover(&self) -> MultiCoverSummary {
        if self.selected_ids.is_empty() {
            return MultiCoverSummary::Empty;
        }
        let mut has_any = false;
        let mut has_none = false;
        let mut sample_art: Option<CoverArt> = None;
        let mut has_unloaded_disk_cover = false;

        for &id in &self.selected_ids {
            let Some(&idx) = self.track_index_by_id.get(&id) else {
                continue;
            };
            let track = &self.tracks[idx];
            match &track.cover_edit {
                CoverEdit::Modified(Some(art)) => {
                    has_any = true;
                    if let Some(prev) = &sample_art {
                        if prev.data != art.data {
                            return MultiCoverSummary::Mixed;
                        }
                    } else if has_unloaded_disk_cover {
                        return MultiCoverSummary::Mixed;
                    } else {
                        sample_art = Some(art.clone());
                    }
                }
                CoverEdit::Modified(None) | CoverEdit::Unchanged { has_cover: false } => {
                    has_none = true;
                    if has_any {
                        return MultiCoverSummary::Mixed;
                    }
                }
                CoverEdit::Unchanged { has_cover: true } => {
                    has_any = true;
                    if has_none {
                        return MultiCoverSummary::Mixed;
                    }
                    if let Some(Some(art)) = self.loaded_covers.get(&id) {
                        if let Some(prev) = &sample_art {
                            if prev.data != art.data {
                                return MultiCoverSummary::Mixed;
                            }
                        } else {
                            sample_art = Some(art.clone());
                        }
                    } else {
                        has_unloaded_disk_cover = true;
                    }
                }
            }
        }

        if has_any && has_none {
            return MultiCoverSummary::Mixed;
        }
        if has_unloaded_disk_cover {
            MultiCoverSummary::SingleOnDisk
        } else if let Some(art) = sample_art {
            MultiCoverSummary::SingleLoaded(art)
        } else {
            MultiCoverSummary::None
        }
    }

    pub fn start_inline_edit(&mut self, track_id: u64, field: FieldKey) {
        if let Some(&idx) = self.track_index_by_id.get(&track_id) {
            self.inline_edit = Some(InlineCellEdit {
                track_id,
                field,
                buffer: self.tracks[idx].current_tags.get(field).to_string(),
                just_started: true,
            });
        }
    }

    pub fn commit_inline_edit(&mut self) {
        let Some(edit) = self.inline_edit.take() else {
            return;
        };
        let s = self.strings();
        let before = self.capture_snapshots(&[edit.track_id]);
        if let Some(&idx) = self.track_index_by_id.get(&edit.track_id) {
            self.tracks[idx].current_tags.set(edit.field, edit.buffer);
        }
        self.push_tag_history(
            format!("{} {}", s.field_label(edit.field), s.hist_edit_suffix),
            before,
            None,
        );
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
    }

    fn process_worker_events(&mut self, ctx: &egui::Context) {
        let s = self.strings();
        while let Some(ev) = self.worker.try_recv() {
            match ev {
                WorkerEvent::ScanStarted { total_files, append } => {
                    if !append {
                        self.tracks.clear();
                        self.track_index_by_id.clear();
                        self.visible_indices.clear();
                        self.selected_ids.clear();
                        self.selection_anchor_vis_idx = None;
                        self.loaded_covers.clear();
                        self.pending_cover_loads.clear();
                        self.cover_texture = None;
                        self.history.clear();
                        self.inline_edit = None;
                        self.scan_error_log.clear();
                        self.editor_sync_needed = true;
                    }
                    self.worker_status.scanning = true;
                    self.worker_status.scan_done = 0;
                    self.worker_status.scan_total = total_files;
                    self.worker_status.scan_errors = 0;
                    self.status_message = format!("{total_files} {}", s.scan_starting_suffix);
                }
                WorkerEvent::ScanBatch {
                    tracks,
                    scanned,
                    total,
                    errors,
                } => {
                    let start_idx = self.tracks.len();
                    let query = &self.filter_query;
                    let only_dirty = self.settings.show_only_dirty;
                    for (offset, t) in tracks.into_iter().enumerate() {
                        let global_idx = start_idx + offset;
                        self.track_index_by_id.insert(t.id, global_idx);
                        if matches_filter(&t, query, only_dirty) {
                            self.visible_indices.push(global_idx);
                        }
                        self.tracks.push(t);
                    }
                    self.worker_status.scan_done = scanned;
                    self.worker_status.scan_total = total;
                    self.worker_status.scan_errors += errors.len();
                    self.scan_error_log.extend(errors);
                }
                WorkerEvent::ScanFinished {
                    total,
                    errors,
                    cancelled,
                } => {
                    self.worker_status.scanning = false;
                    self.view_dirty = true;
                    self.sort_needed = true;
                    self.status_message = if cancelled {
                        format!(
                            "{} ({total} {}).",
                            s.scan_cancelled_fmt_prefix, s.editor_files_word
                        )
                    } else if errors > 0 {
                        format!(
                            "{}: {} {}, {} {}.",
                            s.scan_done_errors_prefix,
                            self.tracks.len(),
                            s.status_tracks.to_lowercase(),
                            errors,
                            s.status_errors.to_lowercase()
                        )
                    } else {
                        format!(
                            "{}: {} {}.",
                            s.scan_done_prefix,
                            self.tracks.len(),
                            s.status_tracks.to_lowercase()
                        )
                    };
                }
                WorkerEvent::SaveProgress { done, total } => {
                    self.worker_status.save_done = done;
                    self.worker_status.save_total = total;
                }
                WorkerEvent::TrackSaved { track_id } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].mark_saved();
                        self.loaded_covers.remove(&track_id);
                    }
                    self.editor_sync_needed = true;
                    self.view_dirty = true;
                }
                WorkerEvent::TrackSaveError { track_id, error } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].last_error = Some(error);
                    }
                }
                WorkerEvent::SaveFinished { saved, failed } => {
                    self.worker_status.saving = false;
                    self.editor_sync_needed = true;
                    self.view_dirty = true;
                    self.status_message = if failed == 0 {
                        format!("{saved} {}", s.save_done_ok_suffix)
                    } else {
                        format!("{saved} {} {failed} failed.", s.save_done_err_mid)
                    };
                    if self.pending_close_after_save {
                        self.pending_close_after_save = false;
                        if failed == 0 {
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
                WorkerEvent::TrackRenamed {
                    track_id,
                    old_path: _,
                    new_path,
                } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].update_path(new_path);
                        self.tracks[idx].last_error = None;
                    }
                    self.view_dirty = true;
                    self.sort_needed = true;
                }
                WorkerEvent::TrackRenameError { track_id, error } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].last_error = Some(error);
                    }
                }
                WorkerEvent::RenameFinished {
                    renamed,
                    failed,
                    moves,
                    record_history,
                    label,
                } => {
                    self.worker_status.renaming = false;
                    if record_history && !moves.is_empty() {
                        self.history.push(HistoryEntry {
                            label,
                            payload: HistoryPayload::Rename { moves },
                            coalesce_tag: None,
                        });
                    }
                    self.view_dirty = true;
                    self.sort_needed = true;
                    self.status_message = if failed == 0 {
                        format!("{renamed} {}", s.rename_done_ok_suffix)
                    } else {
                        format!("{renamed} {} {failed} failed.", s.rename_done_err_mid)
                    };
                }
                WorkerEvent::CoverLoaded { track_id, cover } => {
                    self.pending_cover_loads.remove(&track_id);
                    if let Ok(opt) = cover {
                        self.loaded_covers.insert(track_id, opt);
                    }
                    self.cover_texture = None;
                }
                WorkerEvent::MusicBrainzSearchResult(res) => {
                    self.dialogs.mb_loading = false;
                    match res {
                        Ok(list) => {
                            self.dialogs.mb_results = list;
                            self.dialogs.mb_error = None;
                        }
                        Err(e) => {
                            self.dialogs.mb_error = Some(e);
                        }
                    }
                }
                WorkerEvent::MusicBrainzReleaseResult { detail, cover } => {
                    self.dialogs.mb_loading = false;
                    match detail {
                        Ok(d) => {
                            self.dialogs.mb_selected_detail = Some(d);
                            self.dialogs.mb_cover = cover.and_then(|c| c.ok());
                            self.dialogs.mb_error = None;
                        }
                        Err(e) => {
                            self.dialogs.mb_error = Some(e);
                        }
                    }
                }
            }
        }
    }

    fn handle_shortcuts_and_dnd(&mut self, ctx: &egui::Context) {
        let wants_kb = ctx.egui_wants_keyboard_input();

        let (ctrl_s, ctrl_o, ctrl_f, ctrl_a, ctrl_z, ctrl_y, f2_key, dropped) = ctx.input(|i| {
            let ctrl_s = i.modifiers.command && i.key_pressed(egui::Key::S);
            let ctrl_o = i.modifiers.command && i.key_pressed(egui::Key::O);
            let ctrl_f = i.modifiers.command && i.key_pressed(egui::Key::F);
            let ctrl_a = !wants_kb && i.modifiers.command && i.key_pressed(egui::Key::A);
            let ctrl_z =
                !wants_kb && i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z);
            let ctrl_y = !wants_kb
                && i.modifiers.command
                && (i.key_pressed(egui::Key::Y)
                    || (i.modifiers.shift && i.key_pressed(egui::Key::Z)));
            let f2_key = !wants_kb && i.key_pressed(egui::Key::F2);
            let dropped: Vec<PathBuf> = i
                .raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect();
            (ctrl_s, ctrl_o, ctrl_f, ctrl_a, ctrl_z, ctrl_y, f2_key, dropped)
        });

        if ctrl_s {
            self.save_dirty_tracks(false);
        }
        if ctrl_o {
            self.open_folder_dialog(false);
        }
        if ctrl_f {
            self.filter_focus_requested = true;
        }
        if ctrl_z {
            self.undo();
        }
        if ctrl_y {
            self.redo();
        }
        if f2_key
            && self.inline_edit.is_none()
            && let Some(first) = self.selected_tracks_in_display_order().first()
        {
            let id = first.id;
            let field = self.last_clicked_editable_field;
            self.start_inline_edit(id, field);
        }
        if ctrl_a {
            self.selected_ids.clear();
            for &idx in &self.visible_indices {
                self.selected_ids.insert(self.tracks[idx].id);
            }
            self.editor_sync_needed = true;
        }
        if !dropped.is_empty() {
            let append = ctx.input(|i| i.modifiers.shift);
            self.scan_paths(dropped, append);
        }
    }

    fn handle_close_guard(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && !self.allow_close && self.dirty_count() > 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialogs.active = ActiveDialog::ConfirmClose;
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let pref = match mode {
        ThemeMode::Dark => egui::ThemePreference::Dark,
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::System => egui::ThemePreference::System,
    };
    ctx.set_theme(pref);

    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(46, 98, 158);
        style.visuals.selection.stroke =
            egui::Stroke::new(1.0, egui::Color32::from_rgb(100, 165, 235));
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(7.0, 3.5);
    });
    ctx.style_mut_of(egui::Theme::Light, |style| {
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(56, 118, 194);
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(7.0, 3.5);
    });
}

impl eframe::App for KrateApp {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.settings);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_close_guard(&ctx);
        self.process_worker_events(&ctx);
        self.handle_shortcuts_and_dnd(&ctx);

        if self.view_dirty {
            self.refresh_visible_view();
        }
        self.ensure_selected_covers_loaded();

        toolbar::show_toolbar(self, ui);
        status::show_status_bar(self, ui);
        editor::show_editor_panel(self, ui);
        table::show_table_panel(self, ui);
        dialogs::show_dialogs(self, &ctx);

        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering {
            let s = self.strings();
            let screen_rect = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("dnd_overlay"),
            ));
            painter.rect_filled(
                screen_rect,
                0.0,
                egui::Color32::from_rgba_unmultiplied(24, 82, 148, 120),
            );
            painter.text(
                screen_rect.center(),
                egui::Align2::CENTER_CENTER,
                s.dnd_overlay,
                egui::FontId::proportional(18.0),
                egui::Color32::WHITE,
            );
        }
    }
}
