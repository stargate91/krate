use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use crate::core::library_db::{
    BatchDialogPrefs, ExportDialogPrefs, LibraryDb, OnlineDialogPrefs, PlayerPrefs,
    UI_PREF_BATCH_DIALOG, UI_PREF_EXPORT_DIALOG, UI_PREF_LAST_EDIT_FIELD, UI_PREF_ONLINE_DIALOG,
    UI_PREF_PLAYER, WorkspaceSessionRecord, normalize_path_key,
};
use crate::core::model::{CoverArt, CoverEdit, Track};
use crate::ui::dialogs::BatchTab;
use crate::ui::{DialogState, KrateApp};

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

fn batch_tab_to_index(tab: BatchTab) -> usize {
    BATCH_TABS_ORDER
        .iter()
        .position(|t| *t == tab)
        .unwrap_or(0)
}

fn batch_tab_from_index(idx: usize) -> BatchTab {
    BATCH_TABS_ORDER.get(idx).copied().unwrap_or(BatchTab::Case)
}

pub(super) fn apply_loaded_ui_prefs(
    db: &LibraryDb,
    dialogs: &mut DialogState,
    player: &mut crate::core::player::AudioPreviewPlayer,
    last_clicked_edit_field: &mut String,
) {
    if let Some(p) = db.get_ui_pref::<OnlineDialogPrefs>(UI_PREF_ONLINE_DIALOG) {
        let provider = if matches!(
            p.provider,
            crate::core::online_types::OnlineProvider::Bandcamp
                | crate::core::online_types::OnlineProvider::GnuDb
        ) {
            crate::core::online_types::OnlineProvider::MusicBrainz
        } else {
            p.provider
        };
        dialogs.online.provider = provider.clone();
        dialogs.online.last_provider = provider;
        dialogs.online.cover_resolution = if p.cover_max_v1 {
            p.cover_resolution
        } else {
            crate::core::online_types::CoverResolution::Original
        };
        dialogs.online.fetch_all_covers = p.fetch_all_covers;
        dialogs.online.fetch_cover = p.fetch_cover;
        dialogs.online.apply_cover = p.apply_cover;
        dialogs.online.discogs_mode = p.discogs_mode;
        dialogs.online.itunes_opts = p.itunes_opts;
        if !p.cover_max_v1 {
            dialogs.online.itunes_opts.cover_size = 3000;
        }
        dialogs.online.bandcamp_opts = p.bandcamp_opts;
        if !p.cover_max_v1 {
            dialogs.online.bandcamp_opts.highest_quality_cover = true;
        }
        dialogs.online.import_fields = p.import_fields;
    }
    if let Some(p) = db.get_ui_pref::<ExportDialogPrefs>(UI_PREF_EXPORT_DIALOG) {
        dialogs.export.tab = p.tab.min(1);
        dialogs.export.playlist_opts = p.playlist_opts;
        dialogs.export.format = p.format;
        dialogs.export.custom_header = p.custom_header;
        dialogs.export.custom_row = p.custom_row;
        dialogs.export.custom_footer = p.custom_footer;
        dialogs.export.per_file = p.per_file;
        dialogs.export.per_file_expr = p.per_file_expr;
        dialogs.export.append = p.append;
    }
    if let Some(p) = db.get_ui_pref::<BatchDialogPrefs>(UI_PREF_BATCH_DIALOG) {
        dialogs.batch.tab = batch_tab_from_index(p.tab_index);
        dialogs.batch.custom_target = p.custom_target;
        dialogs.batch.case = p.case;
        dialogs.batch.trim = p.trim;
        dialogs.batch.replace = p.replace;
        dialogs.batch.regex = p.regex;
        dialogs.batch.format = p.format;
        dialogs.batch.guess = p.guess;
        dialogs.batch.codepage = p.codepage;
        dialogs.batch.import_text = p.import_text;
        dialogs.batch.cleanup = p.cleanup;
        dialogs.batch.export_is_playlist = p.export_is_playlist;
        dialogs.batch.playlist_step = p.playlist_step;
        dialogs.batch.export_step = p.export_step;
        dialogs.batch.cover = p.cover;
        dialogs.batch.selected_group_idx = p.selected_group_idx;
    }
    if let Some(p) = db.get_ui_pref::<PlayerPrefs>(UI_PREF_PLAYER) {
        player.set_volume(p.volume);
    }
    if let Some(f) = db.get_ui_pref::<String>(UI_PREF_LAST_EDIT_FIELD)
        && !f.trim().is_empty()
    {
        *last_clicked_edit_field = f;
    }
}

impl KrateApp {
    pub fn restore_last_workspace_session(&mut self) {
        let session = self
            .state_db
            .as_ref()
            .and_then(|db| match db.load_workspace_session() {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!(error = %e, "Failed loading workspace session");
                    None
                }
            });

        if let Some(sess) = session {
            let valid_paths: Vec<PathBuf> =
                sess.paths.into_iter().filter(|p| p.exists()).collect();
            if !valid_paths.is_empty() {
                self.ws.filter_query = sess.filter_query;
                if !sess.sort_stack.is_empty() {
                    self.ws.sort_stack = sess.sort_stack;
                }
                self.pending_restore_selected_paths = sess.selected_paths;
                self.scan_paths_with_order(valid_paths, false, sess.manual_order_mode);
                return;
            }
        }

        if let Some(last) = self.settings.last_folder.clone() {
            let p = PathBuf::from(last);
            if p.exists() {
                self.scan_paths(vec![p], false);
            } else {
                tracing::warn!(path = %p.display(), "Configured last_folder does not exist on startup");
            }
        }
    }

    pub(super) fn refresh_active_drafts_cache(&mut self) {
        if let Some(ref db) = self.state_db {
            match db.load_tag_drafts_map() {
                Ok(map) => self.active_drafts_cache = map,
                Err(e) => tracing::warn!(error = %e, "Failed loading tag drafts cache"),
            }
        }
    }

    pub(super) fn apply_matching_drafts(&mut self, tracks: &mut [Track]) -> usize {
        if self.active_drafts_cache.is_empty() {
            return 0;
        }
        let mut applied = 0usize;
        for tr in tracks.iter_mut() {
            if tr.subsong_index.is_some() {
                continue;
            }
            let key = normalize_path_key(&tr.path);
            let Some(draft) = self.active_drafts_cache.get(&key) else {
                continue;
            };
            let Ok((mtime_ns, file_size)) = LibraryDb::file_mtime_and_size(&tr.path) else {
                continue;
            };
            if mtime_ns == draft.mtime_ns && file_size == draft.file_size {
                tr.current_tags = draft.tags.clone();
                if let Some(covs) = &draft.covers {
                    tr.cover_edit = CoverEdit::Modified(covs.clone());
                }
                applied += 1;
            }
        }
        applied
    }

    pub(super) fn delete_draft_for_track_path(&mut self, path: &std::path::Path) {
        let key = normalize_path_key(path);
        self.active_drafts_cache.remove(&key);
        if let Some(ref mut db) = self.state_db
            && let Err(e) = db.delete_tag_drafts_for_paths(&[path.to_path_buf()])
        {
            tracing::warn!(path = %path.display(), error = %e, "Failed removing saved tag draft");
        }
    }

    pub(super) fn sync_tag_drafts_to_db(&mut self) {
        if self.discarded_drafts_on_close {
            return;
        }
        let Some(ref mut db) = self.state_db else {
            return;
        };
        let mut dirty_items: Vec<(&Track, Option<&[CoverArt]>)> = Vec::new();
        let mut clean_paths: Vec<PathBuf> = Vec::new();
        for tr in &self.ws.tracks {
            if tr.subsong_index.is_some() {
                continue;
            }
            if tr.is_dirty() {
                let covs = match &tr.cover_edit {
                    CoverEdit::Modified(list) => Some(list.as_slice()),
                    CoverEdit::Unchanged { .. } => None,
                };
                dirty_items.push((tr, covs));
            } else {
                clean_paths.push(tr.path.clone());
            }
        }
        if !dirty_items.is_empty()
            && let Err(e) = db.upsert_tag_drafts_batch(&dirty_items)
        {
            tracing::warn!(count = dirty_items.len(), error = %e, "Failed saving tag drafts");
        }
        if !clean_paths.is_empty()
            && let Err(e) = db.delete_tag_drafts_for_paths(&clean_paths)
        {
            tracing::warn!(count = clean_paths.len(), error = %e, "Failed pruning clean tag drafts");
        }
    }

    pub(super) fn discard_current_workspace_drafts(&mut self) {
        self.discarded_drafts_on_close = true;
        let paths: Vec<PathBuf> = self.ws.tracks.iter().map(|t| t.path.clone()).collect();
        for p in &paths {
            self.active_drafts_cache.remove(&normalize_path_key(p));
        }
        if let Some(ref mut db) = self.state_db
            && let Err(e) = db.delete_tag_drafts_for_paths(&paths)
        {
            tracing::warn!(error = %e, "Failed discarding workspace drafts");
        }
    }

    pub(super) fn apply_pending_session_selection(&mut self) {
        if self.pending_restore_selected_paths.is_empty() {
            return;
        }
        let wanted: HashSet<String> = self
            .pending_restore_selected_paths
            .drain(..)
            .map(|p| normalize_path_key(&p))
            .collect();
        let mut restored_ids = HashSet::new();
        for tr in &self.ws.tracks {
            if wanted.contains(&normalize_path_key(&tr.path)) {
                restored_ids.insert(tr.id);
            }
        }
        if !restored_ids.is_empty() {
            self.ws.selected_ids = restored_ids;
            self.invalidate_selection_caches();
        }
    }

    pub(super) fn persist_all_state(&mut self) {
        self.sync_tag_drafts_to_db();

        let selected_paths: Vec<PathBuf> = self
            .ws
            .selected_tracks_in_display_order()
            .into_iter()
            .map(|t| t.path.clone())
            .collect();
        let session = WorkspaceSessionRecord {
            paths: self.last_scan_paths.clone(),
            filter_query: self.ws.filter_query.clone(),
            sort_stack: self.ws.sort_stack.clone(),
            manual_order_mode: self.ws.manual_order_mode,
            selected_paths,
        };

        let online_prefs = OnlineDialogPrefs {
            provider: self.dialogs.online.last_provider.clone(),
            cover_resolution: self.dialogs.online.cover_resolution,
            fetch_all_covers: self.dialogs.online.fetch_all_covers,
            fetch_cover: self.dialogs.online.fetch_cover,
            apply_cover: self.dialogs.online.apply_cover,
            discogs_mode: self.dialogs.online.discogs_mode,
            itunes_opts: self.dialogs.online.itunes_opts.clone(),
            bandcamp_opts: self.dialogs.online.bandcamp_opts.clone(),
            import_fields: self.dialogs.online.import_fields.clone(),
            cover_max_v1: true,
        };
        let export_prefs = ExportDialogPrefs {
            tab: self.dialogs.export.tab,
            playlist_opts: self.dialogs.export.playlist_opts.clone(),
            format: self.dialogs.export.format,
            custom_header: self.dialogs.export.custom_header.clone(),
            custom_row: self.dialogs.export.custom_row.clone(),
            custom_footer: self.dialogs.export.custom_footer.clone(),
            per_file: self.dialogs.export.per_file,
            per_file_expr: self.dialogs.export.per_file_expr.clone(),
            append: self.dialogs.export.append,
        };
        let batch_prefs = BatchDialogPrefs {
            tab_index: batch_tab_to_index(self.dialogs.batch.tab),
            custom_target: self.dialogs.batch.custom_target.clone(),
            case: self.dialogs.batch.case.clone(),
            trim: self.dialogs.batch.trim.clone(),
            replace: self.dialogs.batch.replace.clone(),
            regex: self.dialogs.batch.regex.clone(),
            format: self.dialogs.batch.format.clone(),
            guess: self.dialogs.batch.guess.clone(),
            codepage: self.dialogs.batch.codepage.clone(),
            import_text: self.dialogs.batch.import_text.clone(),
            cleanup: self.dialogs.batch.cleanup.clone(),
            export_is_playlist: self.dialogs.batch.export_is_playlist,
            playlist_step: self.dialogs.batch.playlist_step.clone(),
            export_step: self.dialogs.batch.export_step.clone(),
            cover: self.dialogs.batch.cover.clone(),
            selected_group_idx: self.dialogs.batch.selected_group_idx,
        };
        let player_prefs = PlayerPrefs {
            volume: self.player.volume(),
        };
        let last_edit = self.last_clicked_edit_field.clone();

        let Some(ref mut db) = self.state_db else {
            return;
        };
        if let Err(e) = db.save_app_settings(&self.settings) {
            tracing::warn!(error = %e, "Failed saving AppSettings to SQLite");
        }
        if let Err(e) = db.save_workspace_session(&session) {
            tracing::warn!(error = %e, "Failed saving workspace session to SQLite");
        }
        if let Err(e) = db.set_ui_pref(UI_PREF_ONLINE_DIALOG, &online_prefs) {
            tracing::warn!(error = %e, "Failed saving online dialog prefs");
        }
        if let Err(e) = db.set_ui_pref(UI_PREF_EXPORT_DIALOG, &export_prefs) {
            tracing::warn!(error = %e, "Failed saving export dialog prefs");
        }
        if let Err(e) = db.set_ui_pref(UI_PREF_BATCH_DIALOG, &batch_prefs) {
            tracing::warn!(error = %e, "Failed saving batch dialog prefs");
        }
        if let Err(e) = db.set_ui_pref(UI_PREF_PLAYER, &player_prefs) {
            tracing::warn!(error = %e, "Failed saving player prefs");
        }
        if let Err(e) = db.set_ui_pref(UI_PREF_LAST_EDIT_FIELD, &last_edit) {
            tracing::warn!(error = %e, "Failed saving last_clicked_edit_field");
        }
    }

    pub(super) fn maybe_persist_debounced(&mut self) {
        if self.last_persisted_rev == self.ui_rev {
            return;
        }
        if self.last_persist_at.elapsed() >= Duration::from_secs(3) {
            self.sync_tag_drafts_to_db();
            self.last_persisted_rev = self.ui_rev;
            self.last_persist_at = std::time::Instant::now();
        }
    }
}

