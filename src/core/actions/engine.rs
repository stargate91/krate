use std::collections::{BTreeSet, HashSet};

use crate::core::model::{CoverEdit, FieldKey, Track};
use crate::core::pattern::format_track_template;

use super::io_steps::{execute_io_step, read_import_text_for_track};
use super::paths::resolve_directory_target;
use super::pure::{
    new_filename_from_stem, preview_pure_batch_action, push_change, run_pure_batch_action,
};
use super::types::{ActionGroup, BatchAction, BatchPreviewChange};

pub fn preview_batch_action(
    tracks: &[&Track],
    action: &BatchAction,
) -> Result<Vec<BatchPreviewChange>, String> {
    if let Some(pure_changes) = preview_pure_batch_action(tracks, action)? {
        return Ok(pure_changes);
    }

    let mut changes = Vec::new();
    match action {
        BatchAction::FormatAnyField {
            field_name,
            template,
            pad_track,
        } => {
            let canon = field_name.trim().to_ascii_uppercase();
            if canon.is_empty() {
                return Err("Target field cannot be empty.".to_string());
            }
            let total = tracks.len().max(1);
            for (idx, t) in tracks.iter().enumerate() {
                let new_val = format_track_template(t, idx + 1, total, template, *pad_track);
                if canon == "_FILENAME" {
                    if new_val.trim().is_empty() {
                        return Err(format!(
                            "Format _FILENAME produced an empty filename for '{}'",
                            t.file_name
                        ));
                    }
                    let new_file = new_filename_from_stem(t, &new_val);
                    push_change(
                        &mut changes,
                        t,
                        "_FILENAME".to_string(),
                        t.file_name.clone(),
                        new_file,
                    );
                } else if canon == "_DIRECTORY" {
                    let old_dir = t.path.parent().ok_or_else(|| {
                        format!("Track '{}' has no parent directory.", t.path.display())
                    })?;
                    let new_dir = resolve_directory_target(old_dir, &new_val).ok_or_else(|| {
                        format!(
                            "Invalid or empty target directory '{new_val}' for '{}'",
                            t.file_name
                        )
                    })?;
                    push_change(
                        &mut changes,
                        t,
                        "_DIRECTORY".to_string(),
                        old_dir.display().to_string(),
                        new_dir.display().to_string(),
                    );
                } else {
                    let old_val = t.current_tags.get_any(&canon);
                    push_change(&mut changes, t, canon.clone(), old_val, new_val);
                }
            }
        }
        BatchAction::ImportTextFile {
            target_field,
            file_pattern,
        } => {
            let canon = target_field.trim().to_ascii_uppercase();
            if canon.is_empty() {
                return Err("Target field cannot be empty.".to_string());
            }
            if file_pattern.trim().is_empty() {
                return Err("File pattern cannot be empty.".to_string());
            }
            let total = tracks.len().max(1);
            for (idx, t) in tracks.iter().enumerate() {
                let trimmed = read_import_text_for_track(t, idx, total, file_pattern)?;
                let old_val = t.current_tags.get_any(&canon);
                push_change(&mut changes, t, canon.clone(), old_val, trimmed);
            }
        }
        BatchAction::GeneratePlaylistStep { .. }
        | BatchAction::ExportStep { .. }
        | BatchAction::Cover(_) => {}
        _ => unreachable!("handled by preview_pure_batch_action"),
    }

    Ok(changes)
}

/// Applies only pure in-memory tag and cover mutations for a single `BatchAction`
/// (skipping `_FILENAME`/`_DIRECTORY` disk moves and playlist/export I/O steps).
pub fn apply_in_memory_batch_action(
    tracks: &mut [Track],
    selected_ids: &HashSet<u64>,
    action: &BatchAction,
) -> Result<usize, String> {
    let sel_indices: Vec<usize> = tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| selected_ids.contains(&t.id))
        .map(|(i, _)| i)
        .collect();
    if sel_indices.is_empty() {
        return Ok(0);
    }

    let mut updates: Vec<(usize, String, String)> = Vec::new();
    let mut clear_covers: Vec<usize> = Vec::new();
    let mut count = 0usize;

    let handled_pure = {
        let refs: Vec<&Track> = sel_indices.iter().map(|&i| &tracks[i]).collect();
        run_pure_batch_action(&refs, action, &mut |pos, _, field_name, _, new_val| {
            let track_idx = sel_indices[pos];
            if field_name == "_FILENAME" || field_name == "_DIRECTORY" {
                return;
            }
            count += 1;
            if field_name == "PICTURE" {
                clear_covers.push(track_idx);
            } else {
                updates.push((track_idx, field_name, new_val));
            }
        })?
    };

    if !handled_pure {
        match action {
            BatchAction::FormatAnyField {
                field_name,
                template,
                pad_track,
            } => {
                let canon = field_name.trim().to_ascii_uppercase();
                if canon.is_empty() {
                    return Err("Target field cannot be empty.".to_string());
                }
                if canon != "_FILENAME" && canon != "_DIRECTORY" {
                    let total = sel_indices.len().max(1);
                    for (pos, &track_idx) in sel_indices.iter().enumerate() {
                        let t = &tracks[track_idx];
                        let new_val = format_track_template(t, pos + 1, total, template, *pad_track);
                        if t.current_tags.get_any(&canon) != new_val {
                            count += 1;
                            updates.push((track_idx, canon.clone(), new_val));
                        }
                    }
                }
            }
            BatchAction::ImportTextFile {
                target_field,
                file_pattern,
            } => {
                let canon = target_field.trim().to_ascii_uppercase();
                if canon.is_empty() {
                    return Err("Target field cannot be empty.".to_string());
                }
                if file_pattern.trim().is_empty() {
                    return Err("File pattern cannot be empty.".to_string());
                }
                let total = sel_indices.len().max(1);
                for (pos, &track_idx) in sel_indices.iter().enumerate() {
                    let t = &tracks[track_idx];
                    let trimmed = read_import_text_for_track(t, pos, total, file_pattern)?;
                    if t.current_tags.get_any(&canon) != trimmed {
                        count += 1;
                        updates.push((track_idx, canon.clone(), trimmed));
                    }
                }
            }
            BatchAction::GeneratePlaylistStep { .. }
            | BatchAction::ExportStep { .. }
            | BatchAction::Cover(_) => {}
            _ => {}
        }
    }

    for track_idx in clear_covers {
        tracks[track_idx].cover_edit = CoverEdit::Modified(Vec::new());
    }
    for (track_idx, field_name, val) in updates {
        tracks[track_idx].current_tags.set_any(&field_name, val);
    }
    Ok(count)
}

pub fn preview_action_group(
    tracks: &[&Track],
    group: &ActionGroup,
) -> Result<Vec<BatchPreviewChange>, String> {
    let active_actions: Vec<&BatchAction> = group
        .actions
        .iter()
        .enumerate()
        .filter(|(idx, act)| {
            !group.disabled_steps.contains(idx)
                && !matches!(
                    act,
                    BatchAction::GeneratePlaylistStep { .. }
                        | BatchAction::ExportStep { .. }
                        | BatchAction::Cover(_)
                )
        })
        .map(|(_, act)| act)
        .collect();

    if active_actions.is_empty() {
        return Ok(Vec::new());
    }
    if active_actions.len() == 1 {
        return preview_batch_action(tracks, active_actions[0]);
    }

    let mut sim: Vec<Track> = tracks.iter().map(|&t| t.clone()).collect();
    let ids: HashSet<u64> = sim.iter().map(|t| t.id).collect();
    for action in active_actions {
        let _ = apply_in_memory_batch_action(&mut sim, &ids, action)?;
    }
    let mut changes = Vec::new();
    let mut extra_keys: BTreeSet<&str> = BTreeSet::new();
    for (orig, after) in tracks.iter().zip(sim.iter()) {
        if orig.current_tags == after.current_tags {
            continue;
        }
        for fk in FieldKey::ALL {
            let old_v = orig.current_tags.get(fk);
            let new_v = after.current_tags.get(fk);
            if old_v != new_v {
                changes.push(BatchPreviewChange {
                    track_id: orig.id,
                    file_name: orig.file_name.clone(),
                    field_name: fk.canonical_name().to_string(),
                    old_value: old_v.to_string(),
                    new_value: new_v.to_string(),
                });
            }
        }
        if orig.current_tags.extra != after.current_tags.extra {
            extra_keys.clear();
            for k in orig.current_tags.extra.keys() {
                extra_keys.insert(k.as_str());
            }
            for k in after.current_tags.extra.keys() {
                extra_keys.insert(k.as_str());
            }
            for k in &extra_keys {
                let old_slice = orig.current_tags.get_extra(k);
                let new_slice = after.current_tags.get_extra(k);
                if old_slice != new_slice {
                    changes.push(BatchPreviewChange {
                        track_id: orig.id,
                        file_name: orig.file_name.clone(),
                        field_name: (*k).to_string(),
                        old_value: old_slice.join(r"\\"),
                        new_value: new_slice.join(r"\\"),
                    });
                }
            }
        }
    }
    Ok(changes)
}

pub fn apply_batch_action(
    tracks: &mut [Track],
    selected_ids: &HashSet<u64>,
    action: &BatchAction,
) -> Result<usize, String> {
    if matches!(action, BatchAction::Cover(_)) {
        return Err(
            "Cover batch actions must be executed via asynchronous cover batch runner."
                .to_string(),
        );
    }
    let mut count = apply_in_memory_batch_action(tracks, selected_ids, action)?;
    if matches!(
        action,
        BatchAction::GeneratePlaylistStep { .. } | BatchAction::ExportStep { .. }
    ) {
        let refs: Vec<&Track> = tracks.iter().filter(|t| selected_ids.contains(&t.id)).collect();
        count += execute_io_step(&refs, action)?;
    }
    Ok(count)
}

pub fn apply_action_group(
    tracks: &mut [Track],
    selected_ids: &HashSet<u64>,
    group: &ActionGroup,
) -> Result<usize, String> {
    let mut total_changes = 0usize;
    for (idx, action) in group.actions.iter().enumerate() {
        if group.disabled_steps.contains(&idx) {
            continue;
        }
        total_changes += apply_batch_action(tracks, selected_ids, action)?;
    }
    Ok(total_changes)
}
