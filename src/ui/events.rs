use std::collections::HashSet;

use eframe::egui;

use crate::core::filter::CompiledFilter;
use crate::core::model::{CoverEdit, HistoryEntry, HistoryPayload};
use crate::ui::KrateApp;
use crate::worker::WorkerEvent;

impl KrateApp {
    pub(super) fn process_worker_events(&mut self, ctx: &egui::Context) {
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
                        self.removed_undo_stack.clear();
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
                    let compiled = if self.settings.show_filter_bar {
                        CompiledFilter::parse(&self.filter_query)
                    } else {
                        CompiledFilter::parse("")
                    };
                    let only_dirty = self.settings.show_only_dirty;
                    for (offset, t) in tracks.into_iter().enumerate() {
                        let global_idx = start_idx + offset;
                        self.track_index_by_id.insert(t.id, global_idx);
                        if compiled.matches(&t, only_dirty) {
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
                WorkerEvent::DirectoryRenamed { old_dir, new_dir } => {
                    let mut moves = Vec::new();
                    for tr in &mut self.tracks {
                        if let Ok(rel) = tr.path.strip_prefix(&old_dir) {
                            let old_p = tr.path.clone();
                            let new_p = new_dir.join(rel);
                            tr.update_path(new_p.clone());
                            moves.push((tr.id, old_p, new_p));
                        }
                    }
                    if !moves.is_empty() {
                        self.history.push(HistoryEntry {
                            label: "Format _DIRECTORY".to_string(),
                            payload: HistoryPayload::Rename { moves },
                            coalesce_tag: None,
                        });
                    }
                    self.editor_sync_needed = true;
                    self.view_dirty = true;
                    self.sort_needed = true;
                }
                WorkerEvent::DirectoryRenameFinished { renamed, failed } => {
                    self.worker_status.renaming = false;
                    self.status_message = if failed == 0 {
                        format!("Renamed {renamed} folder(s).")
                    } else {
                        format!("Renamed {renamed} folder(s), {failed} failed.")
                    };
                }
                WorkerEvent::CoversLoaded { track_id, covers } => {
                    self.pending_cover_loads.remove(&track_id);
                    if let Ok(list) = covers {
                        self.loaded_covers.insert(track_id, list);
                    }
                    self.cover_texture = None;
                }
                WorkerEvent::CoverBatchTrackUpdated { track_id, covers } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].cover_edit = CoverEdit::Modified(covers);
                    }
                    self.cover_texture = None;
                    self.editor_sync_needed = true;
                    self.view_dirty = true;
                }
                WorkerEvent::CoverBatchFinished {
                    processed,
                    failed,
                    summary,
                } => {
                    if let Some((label, before)) = self.pending_cover_history.take() {
                        self.push_tag_history(label, before, None);
                    }
                    self.status_message = if failed == 0 {
                        format!("{summary}: {processed} track(s).")
                    } else {
                        format!("{summary}: {processed} ok, {failed} failed.")
                    };
                }
                WorkerEvent::TagsStripped {
                    track_id,
                    tag_summary,
                } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].original_tags.clear_all();
                        self.tracks[idx].current_tags.clear_all();
                        self.tracks[idx].original_cover_count = 0;
                        self.tracks[idx].cover_edit = CoverEdit::Unchanged { cover_count: 0 };
                        self.tracks[idx].tag_summary = tag_summary;
                        self.loaded_covers.remove(&track_id);
                    }
                    self.cover_texture = None;
                    self.editor_sync_needed = true;
                    self.view_dirty = true;
                    self.sort_needed = true;
                }
                WorkerEvent::StripFinished { stripped, failed } => {
                    self.status_message = if failed == 0 {
                        format!("Stripped tags from {stripped} file(s).")
                    } else {
                        format!("Stripped {stripped} file(s), {failed} failed.")
                    };
                }
                WorkerEvent::FlacOptimized {
                    optimized,
                    skipped,
                    failed,
                } => {
                    self.status_message = format!(
                        "Optimize FLAC: {optimized} optimized, {skipped} already optimal, {failed} failed."
                    );
                }
                WorkerEvent::TracksDeleted {
                    deleted_ids,
                    failed,
                } => {
                    let del_set: HashSet<u64> = deleted_ids.iter().copied().collect();
                    if !del_set.is_empty() {
                        self.tracks.retain(|t| !del_set.contains(&t.id));
                        self.track_index_by_id.clear();
                        for (i, t) in self.tracks.iter().enumerate() {
                            self.track_index_by_id.insert(t.id, i);
                        }
                        self.selected_ids.retain(|id| !del_set.contains(id));
                        for id in &del_set {
                            self.loaded_covers.remove(id);
                            self.pending_cover_loads.remove(id);
                        }
                        self.cover_texture = None;
                        self.editor_sync_needed = true;
                        self.view_dirty = true;
                        self.sort_needed = true;
                    }
                    self.status_message = if failed == 0 {
                        format!("Deleted {} file(s) from disk.", deleted_ids.len())
                    } else {
                        format!("Deleted {}, {failed} failed.", deleted_ids.len())
                    };
                }
                WorkerEvent::TracksCopied {
                    copied,
                    failed,
                    dest_dir,
                } => {
                    self.status_message = if failed == 0 {
                        format!("Copied {copied} file(s) to {}.", dest_dir.display())
                    } else {
                        format!("Copied {copied}, {failed} failed.")
                    };
                }
                WorkerEvent::OnlineSearchResult(res) => {
                    self.dialogs.online.loading = false;
                    match res {
                        Ok(list) => {
                            self.dialogs.online.results = list;
                            self.dialogs.online.error = None;
                        }
                        Err(e) => {
                            self.dialogs.online.error = Some(e);
                        }
                    }
                }
                WorkerEvent::OnlineReleaseResult { detail, covers } => {
                    self.dialogs.online.loading = false;
                    match *detail {
                        Ok(d) => {
                            self.dialogs.online.selected_detail = Some(d);
                            self.dialogs.online.covers =
                                covers.and_then(|c| c.ok()).unwrap_or_default();
                            self.dialogs.online.error = None;
                        }
                        Err(e) => {
                            self.dialogs.online.error = Some(e);
                        }
                    }
                }
                WorkerEvent::LibraryStatsUpdated { stats, message } => {
                    self.dialogs.options.library_stats = Some(stats);
                    if let Some(msg) = message {
                        self.status_message = msg;
                    }
                }
            }
        }
    }

}
