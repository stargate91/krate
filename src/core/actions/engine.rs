use std::collections::HashSet;

use crate::core::model::Track;
use crate::core::pattern::format_track_template;

use super::io_steps::{execute_io_step, read_import_text_for_track};
use super::paths::resolve_directory_target;
use super::pure::{
    apply_in_memory_batch_action, new_filename_from_stem, preview_pure_batch_action, push_change,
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
