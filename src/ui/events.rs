use std::collections::HashSet;

use eframe::egui;

use crate::core::model::CoverEdit;
use crate::ui::KrateApp;
use crate::worker::WorkerEvent;

impl KrateApp {
    pub(super) fn process_worker_events(&mut self, ctx: &egui::Context) {
        let s = self.strings();
        loop {
            let ev = match self.worker.poll_event() {
                Ok(Some(ev)) => ev,
                Ok(None) => break,
                Err(e) => {
                    tracing::error!(error = ?e, "Background worker channel disconnected");
                    self.worker_status.scanning = false;
                    self.worker_status.saving = false;
                    self.worker_status.renaming = false;
                    self.worker_status.finish_io();
                    self.dialogs.online.loading = false;
                    self.covers.pending_history = None;
                    self.pending_cover_save_label = None;
                    self.status_message =
                        "Background worker stopped unexpectedly (see logs).".to_string();
                    break;
                }
            };
            match ev {
                WorkerEvent::ScanStarted { total_files, append } => {
                    if !append {
                        self.ws.clear_for_scan();
                        self.covers.clear_for_scan();
                        self.invalidate_selection_caches();
                        self.table.inline_edit = None;
                        self.scan_error_log.clear();
                        self.persistence.restored_drafts_count = 0;
                        self.refresh_active_drafts_cache();
                    } else if self.persistence.active_drafts_cache.is_empty() {
                        self.refresh_active_drafts_cache();
                    }
                    self.ui_rev = self.ui_rev.wrapping_add(1);
                    self.worker_status.scanning = true;
                    self.worker_status.scan_done = 0;
                    self.worker_status.scan_total = total_files;
                    self.worker_status.scan_errors = 0;
                    self.status_message = format!("{total_files} {}", s.scan_starting_suffix);
                }
                WorkerEvent::ScanBatch {
                    mut tracks,
                    scanned,
                    total,
                    errors,
                } => {
                    self.persistence.restored_drafts_count += self.apply_matching_drafts(&mut tracks);
                    self.ws.append_scanned_batch(
                        tracks,
                        self.settings.ui.show_filter_bar,
                        self.settings.ui.show_only_dirty,
                    );
                    self.worker_status.scan_done = scanned;
                    self.worker_status.scan_total = total;
                    self.worker_status.scan_errors += errors.len();
                    self.scan_error_log.extend(errors);
                    self.ui_rev = self.ui_rev.wrapping_add(1);
                }
                WorkerEvent::ScanFinished {
                    total,
                    errors,
                    cancelled,
                } => {
                    self.worker_status.scanning = false;
                    self.apply_pending_session_selection();
                    if self.settings.general.auto_select_files
                        && self.ws.selected_ids.is_empty()
                        && let Some(&first_idx) = self.ws.visible_indices.first()
                    {
                        self.ws.selected_ids.insert(self.ws.tracks[first_idx].id);
                        self.invalidate_selection_caches();
                    }
                    self.ws.view_dirty = true;
                    self.ws.sort_needed = true;
                    let draft_note = if self.persistence.restored_drafts_count > 0 {
                        format!(" (restored {} unsaved draft(s))", self.persistence.restored_drafts_count)
                    } else {
                        String::new()
                    };
                    self.status_message = if cancelled {
                        format!(
                            "{} ({total} {}).{draft_note}",
                            s.scan_cancelled_fmt_prefix, s.editor_files_word
                        )
                    } else if errors > 0 {
                        format!(
                            "{}: {} {}, {} {}.{draft_note}",
                            s.scan_done_errors_prefix,
                            self.ws.tracks.len(),
                            s.status_tracks.to_lowercase(),
                            errors,
                            s.status_errors.to_lowercase()
                        )
                    } else {
                        format!(
                            "{}: {} {}.{draft_note}",
                            s.scan_done_prefix,
                            self.ws.tracks.len(),
                            s.status_tracks.to_lowercase()
                        )
                    };
                }
                WorkerEvent::TracksReloaded { tracks, errors } => {
                    let count = tracks.len();
                    for fresh in tracks {
                        let id = fresh.id;
                        if let Some(existing) = self.ws.track_by_id_mut(id) {
                            *existing = fresh;
                        }
                        self.covers.cache.invalidate_track(id);
                    }
                    self.covers.covers_rev = self.covers.covers_rev.wrapping_add(1);
                    let err_count = errors.len();
                    self.scan_error_log.extend(errors);
                    self.invalidate_selection_caches();
                    self.ws.view_dirty = true;
                    self.ws.sort_needed = true;
                    self.ws.bump_drafts_rev();
                    self.ws.bump_vocab_rev();
                    self.ui_rev = self.ui_rev.wrapping_add(1);
                    self.status_message = if err_count == 0 {
                        format!("Read tags from {count} track(s).")
                    } else {
                        format!("Read tags from {count} track(s), {err_count} failed.")
                    };
                }
                WorkerEvent::IoProgress {
                    done,
                    total,
                    current_file,
                    errors,
                } => {
                    self.worker_status.save_done = done;
                    self.worker_status.save_total = total;
                    self.worker_status.io_done = done;
                    self.worker_status.io_total = total;
                    self.worker_status.io_errors = errors;
                    if !current_file.is_empty() {
                        self.worker_status.io_current_file = current_file;
                    }
                }
                WorkerEvent::TrackSaved {
                    track_id,
                    file_mod_date,
                    tags,
                    cover_count,
                } => {
                    let saved_path = if track_id > 0
                        && let Some(tr) = self.ws.track_by_id_mut(track_id)
                    {
                        tr.current_tags = tags.into();
                        tr.original_tags = tr.current_tags.clone();
                        tr.original_has_cover = cover_count > 0;
                        tr.original_cover_count = cover_count;
                        tr.cover_edit = CoverEdit::Unchanged { cover_count };
                        tr.file_mod_date = file_mod_date;
                        tr.last_error = None;
                        self.covers.cache.invalidate_track(track_id);
                        Some(tr.path.clone())
                    } else {
                        None
                    };
                    if let Some(p) = saved_path {
                        self.delete_draft_for_track_path(&p);
                    }
                    self.invalidate_selection_caches();
                    self.ws.view_dirty = true;
                    self.ws.sort_needed = true;
                    self.ws.bump_drafts_rev();
                    self.ws.bump_vocab_rev();
                }
                WorkerEvent::TrackSaveError { track_id, error } => {
                    self.worker_status.io_errors += 1;
                    if let Some(tr) = self.ws.track_by_id_mut(track_id) {
                        tr.last_error = Some(error);
                    }
                }
                WorkerEvent::SaveFinished {
                    saved,
                    failed,
                    cancelled,
                    undo_labels,
                } => {
                    self.worker_status.saving = false;
                    self.worker_status.finish_io();
                    if let Some((u, r)) = undo_labels {
                        self.undo_label = u;
                        self.redo_label = r;
                    }
                    self.editor.sync_needed = true;
                    self.ws.view_dirty = true;
                    self.status_message = if cancelled {
                        format!("Saved {saved} file(s) before cancellation ({failed} failed).")
                    } else if failed == 0 {
                        format!("{saved} {}", s.save_done_ok_suffix)
                    } else {
                        format!("{saved} {} {failed} failed.", s.save_done_err_mid)
                    };
                    if let Some(act) = self.pending_after_save_action.take()
                        && failed == 0
                        && !cancelled
                    {
                        self.execute_pending_selection_action(act);
                    }
                    if self.pending_close_after_save {
                        self.pending_close_after_save = false;
                        if failed == 0 && !cancelled {
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    } else if self.settings.messages.notify_after_saving_tags
                        && self.dialogs.active == crate::ui::ActiveDialog::None
                        && !cancelled
                    {
                        self.dialogs.info_notice = Some((
                            "Save tags".to_string(),
                            self.status_message.clone(),
                        ));
                        self.dialogs.active = crate::ui::ActiveDialog::InfoNotice;
                    }
                }
                WorkerEvent::TrackRenamed {
                    track_id,
                    old_path: _,
                    new_path,
                } => {
                    if let Some(tr) = self.ws.track_by_id_mut(track_id) {
                        tr.update_path(new_path);
                        tr.last_error = None;
                    }
                    self.ws.view_dirty = true;
                    self.ws.sort_needed = true;
                }
                WorkerEvent::TrackRenameError { track_id, error } => {
                    self.worker_status.io_errors += 1;
                    if let Some(tr) = self.ws.track_by_id_mut(track_id) {
                        tr.last_error = Some(error);
                    }
                }
                WorkerEvent::RenameFinished {
                    renamed,
                    failed,
                    cancelled,
                    label: _,
                    undo_labels,
                } => {
                    self.worker_status.renaming = false;
                    self.worker_status.finish_io();
                    if let Some((u, r)) = undo_labels {
                        self.undo_label = u;
                        self.redo_label = r;
                    }
                    self.ws.view_dirty = true;
                    self.ws.sort_needed = true;
                    self.status_message = if cancelled {
                        format!("Renamed {renamed} file(s) before cancellation ({failed} failed).")
                    } else if failed == 0 {
                        format!("{renamed} {}", s.rename_done_ok_suffix)
                    } else {
                        format!("{renamed} {} {failed} failed.", s.rename_done_err_mid)
                    };
                }
                WorkerEvent::DirectoryRenamed { old_dir, new_dir } => {
                    self.ws.apply_directory_rename(&old_dir, &new_dir);
                    self.editor.sync_needed = true;
                }
                WorkerEvent::DirectoryRenameFinished { renamed, failed } => {
                    self.worker_status.renaming = false;
                    self.worker_status.finish_io();
                    self.status_message = if failed == 0 {
                        format!("Renamed {renamed} folder(s).")
                    } else {
                        format!("Renamed {renamed} folder(s), {failed} failed.")
                    };
                }
                WorkerEvent::CoversLoaded {
                    track_id,
                    covers,
                    first_thumb,
                } => {
                    if let Some(thumb) = first_thumb {
                        self.covers.thumb_cache.push_predecoded(thumb);
                    }
                    match covers {
                        Ok(list) => {
                            self.covers.cache.finish_load(track_id, Some(list));
                            self.covers.covers_rev = self.covers.covers_rev.wrapping_add(1);
                        }
                        Err(e) => {
                            tracing::warn!(track_id, error = %e, "Failed loading embedded cover art");
                            self.covers.cache.finish_load(track_id, None);
                            self.status_message = format!("Cover load error: {e}");
                        }
                    }
                    if self.ws.selected_ids.contains(&track_id) {
                        self.covers.invalidate_selection();
                    }
                }
                WorkerEvent::CoverBatchTrackUpdated { track_id, covers } => {
                    if let Some(tr) = self.ws.track_by_id_mut(track_id) {
                        tr.cover_edit = CoverEdit::Modified(covers);
                    }
                    self.invalidate_selection_caches();
                    self.ws.view_dirty = true;
                    self.ws.bump_drafts_rev();
                }
                WorkerEvent::CoverBatchFinished {
                    processed,
                    failed,
                    summary,
                } => {
                    self.covers.pending_history = None;
                    if let Some((label, before)) = self.pending_cover_save_label.take() {
                        let target_ids: Vec<u64> = before.iter().map(|(id, _, _)| *id).collect();
                        self.commit_immediate_tag_changes(label, before, &target_ids);
                    } else {
                        self.status_message = if failed == 0 {
                            format!("{summary}: {processed} track(s).")
                        } else {
                            format!("{summary}: {processed} ok, {failed} failed.")
                        };
                    }
                }
                WorkerEvent::TagsStripped {
                    track_id,
                    tag_summary,
                    file_mod_date,
                } => {
                    let stripped_path = if let Some(tr) = self.ws.track_by_id_mut(track_id) {
                        tr.clear_tags_after_strip(tag_summary);
                        tr.file_mod_date = file_mod_date;
                        self.covers.cache.invalidate_track(track_id);
                        Some(tr.path.clone())
                    } else {
                        None
                    };
                    if let Some(p) = stripped_path {
                        self.delete_draft_for_track_path(&p);
                    }
                    self.invalidate_selection_caches();
                    self.ws.view_dirty = true;
                    self.ws.sort_needed = true;
                    self.ws.bump_drafts_rev();
                    self.ws.bump_vocab_rev();
                }
                WorkerEvent::StripFinished {
                    stripped,
                    failed,
                    cancelled,
                    undo_labels,
                } => {
                    self.worker_status.finish_io();
                    if let Some((u, r)) = undo_labels {
                        self.undo_label = u;
                        self.redo_label = r;
                    }
                    self.status_message = if cancelled {
                        format!("Stripped tags from {stripped} file(s) before cancellation ({failed} failed).")
                    } else if failed == 0 {
                        format!("Stripped tags from {stripped} file(s).")
                    } else {
                        format!("Stripped {stripped} file(s), {failed} failed.")
                    };
                    if self.settings.messages.notify_after_removing_tags
                        && self.dialogs.active == crate::ui::ActiveDialog::None
                        && !cancelled
                    {
                        self.dialogs.info_notice = Some((
                            "Remove tags".to_string(),
                            self.status_message.clone(),
                        ));
                        self.dialogs.active = crate::ui::ActiveDialog::InfoNotice;
                    }
                }
                WorkerEvent::TracksDeleted {
                    deleted_ids,
                    failed,
                } => {
                    self.worker_status.finish_io();
                    let del_set: HashSet<u64> = deleted_ids.iter().copied().collect();
                    if !del_set.is_empty() {
                        self.ws.retain_tracks(&del_set);
                        self.covers.cache.remove_tracks(&del_set);
                        self.invalidate_selection_caches();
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
                    self.worker_status.finish_io();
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
                            self.dialogs.online.selected_result_idx =
                                (!list.is_empty()).then_some(0);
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
                            self.dialogs.online.selected_match_pos = 0;
                            self.dialogs.online.step =
                                crate::ui::dialogs::OnlineSearchStep::AdjustTags;
                            match covers {
                                Some(Ok(list)) => {
                                    self.dialogs.online.covers = list;
                                    self.dialogs.online.error = None;
                                }
                                Some(Err(e)) => {
                                    tracing::warn!(error = %e, "Online release details loaded but cover fetch failed");
                                    self.dialogs.online.covers = Vec::new();
                                    self.dialogs.online.error =
                                        Some(format!("Release loaded, but cover fetch failed: {e}"));
                                }
                                None => {
                                    self.dialogs.online.covers = Vec::new();
                                    self.dialogs.online.error = None;
                                }
                            }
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
