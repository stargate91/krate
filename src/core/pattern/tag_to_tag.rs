use super::eval::format_track_template;
use super::rename::preview_tag_to_filename_with_rules;
use crate::core::actions::resolve_directory_target_with_rules;
use crate::core::model::Track;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagToTagPreviewRow {
    pub file_name: String,
    pub old_value: String,
    pub new_value: String,
    pub error: Option<String>,
    pub changed: bool,
}

/// Computes Tag -> Tag preview rows for `_FILENAME`, `_DIRECTORY`, or any metadata field.
pub fn preview_tag_to_tag(
    tracks: &[&Track],
    target_field: &str,
    pattern: &str,
    char_rules: &[(String, String)],
) -> Vec<TagToTagPreviewRow> {
    let total = tracks.len().max(1);
    let target_upper = target_field.trim().to_ascii_uppercase();
    if target_upper.is_empty() {
        return tracks
            .iter()
            .map(|tr| TagToTagPreviewRow {
                file_name: tr.file_name.clone(),
                old_value: String::new(),
                new_value: String::new(),
                error: Some("Target field cannot be empty.".to_string()),
                changed: false,
            })
            .collect();
    }
    if target_upper == "_FILENAME" {
        return preview_tag_to_filename_with_rules(tracks, pattern, true, char_rules)
            .into_iter()
            .zip(tracks.iter())
            .map(|(r, tr)| {
                let changed = r.changed && r.error.is_none();
                TagToTagPreviewRow {
                    file_name: tr.file_name.clone(),
                    old_value: r.old_name,
                    new_value: r.new_name,
                    error: r.error,
                    changed,
                }
            })
            .collect();
    }

    tracks
        .iter()
        .enumerate()
        .map(|(idx, tr)| {
            if target_upper == "_DIRECTORY" {
                let old_dir = tr
                    .path
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let formatted = format_track_template(tr, idx + 1, total, pattern, true);
                match tr.path.parent().and_then(|parent| {
                    resolve_directory_target_with_rules(parent, &formatted, char_rules)
                }) {
                    Some(resolved) => {
                        let new_dir = resolved.display().to_string();
                        let changed = old_dir != new_dir;
                        TagToTagPreviewRow {
                            file_name: tr.file_name.clone(),
                            old_value: old_dir,
                            new_value: new_dir,
                            error: None,
                            changed,
                        }
                    }
                    None => TagToTagPreviewRow {
                        file_name: tr.file_name.clone(),
                        old_value: old_dir.clone(),
                        new_value: old_dir,
                        error: Some("Invalid or empty directory target.".to_string()),
                        changed: false,
                    },
                }
            } else {
                let old_value = tr.current_tags.get_any(target_field);
                let new_value = format_track_template(tr, idx + 1, total, pattern, true);
                let changed = old_value != new_value;
                TagToTagPreviewRow {
                    file_name: tr.file_name.clone(),
                    old_value,
                    new_value,
                    error: None,
                    changed,
                }
            }
        })
        .collect()
}

