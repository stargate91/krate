use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::eval::{TemplateContext, eval_template_ctx, format_track_template};
use super::parser::GenericPatternParser;
use crate::core::model::Track;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePreview {
    pub track_id: u64,
    pub old_name: String,
    pub new_name: String,
    pub changed: bool,
    pub error: Option<String>,
}

pub(super) fn sanitize_segment_with(input: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => out.push_str(replacement),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.trim().trim_end_matches('.').to_string()
}

pub fn sanitize_segment_with_rules(input: &str, rules: &[(String, String)]) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_control() {
            continue;
        }
        if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            if let Some((_, repl)) = rules.iter().find(|(src, _)| src == s) {
                out.push_str(repl);
            } else {
                out.push('_');
            }
        } else {
            out.push(ch);
        }
    }
    out.trim().trim_end_matches('.').to_string()
}

/// Evaluates Tag -> Filename for a single track, returning the target relative filename (including extension).
pub fn format_filename(track: &Track, pattern: &str, pad_track: bool) -> Result<String, String> {
    format_filename_with_counter(track, 1, 1, pattern, pad_track)
}

pub fn format_filename_with_counter(
    track: &Track,
    counter: usize,
    total_files: usize,
    pattern: &str,
    pad_track: bool,
) -> Result<String, String> {
    format_filename_with_rules(track, counter, total_files, pattern, pad_track, &[])
}

pub fn format_filename_with_rules(
    track: &Track,
    counter: usize,
    total_files: usize,
    pattern: &str,
    pad_track: bool,
    char_rules: &[(String, String)],
) -> Result<String, String> {
    let trimmed_pattern = pattern.trim();
    if trimmed_pattern.is_empty() {
        return Err("Pattern cannot be empty.".to_string());
    }

    let bytes = trimmed_pattern.as_bytes();
    let (root_prefix, rel_pattern) = if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        (
            format!("{}:{}", bytes[0] as char, std::path::MAIN_SEPARATOR),
            &trimmed_pattern[3..],
        )
    } else if let Some(stripped) = trimmed_pattern.strip_prefix('/') {
        ("/".to_string(), stripped)
    } else {
        (String::new(), trimmed_pattern)
    };

    let segments: Vec<&str> = rel_pattern
        .split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .collect();
    if segments.is_empty() {
        return Err("Pattern produced an empty filename.".to_string());
    }
    let mut sanitized_parts = Vec::with_capacity(segments.len());
    for seg in segments {
        let formatted = format_track_template(track, counter, total_files, seg, pad_track);
        let cleaned = sanitize_segment_with_rules(&formatted, char_rules);
        if cleaned.is_empty() {
            return Err("Pattern produced an empty filename segment.".to_string());
        }
        sanitized_parts.push(cleaned);
    }

    let mut joined = format!(
        "{root_prefix}{}",
        sanitized_parts.join(std::path::MAIN_SEPARATOR_STR)
    );
    if let Some(ext_os) = track.path.extension() {
        let ext = ext_os.to_str().ok_or_else(|| {
            format!(
                "Track '{}' has a non-UTF-8 file extension.",
                track.path.display()
            )
        })?;
        if !ext.is_empty() {
            joined.push('.');
            joined.push_str(ext);
        }
    }

    Ok(joined)
}

pub fn preview_tag_to_filename(
    tracks: &[&Track],
    pattern: &str,
    pad_track: bool,
) -> Vec<RenamePreview> {
    preview_tag_to_filename_with_rules(tracks, pattern, pad_track, &[])
}

fn collision_key(path: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path.to_path_buf()
    }
}

fn finalize_rename_previews(
    tracks: &[&Track],
    resolved: Vec<(usize, Option<PathBuf>, RenamePreview)>,
    target_counts: HashMap<PathBuf, usize>,
) -> Vec<RenamePreview> {
    resolved
        .into_iter()
        .map(|(idx, target_path, mut preview)| {
            if preview.error.is_none()
                && let Some(tp) = target_path
            {
                let key = collision_key(&tp);
                let case_only = tracks[idx]
                    .path
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&tp.to_string_lossy());
                if target_counts.get(&key).copied().unwrap_or(0) > 1 {
                    preview.error = Some("Collision: multiple files map to the same path.".to_string());
                } else if preview.changed && tp != tracks[idx].path && !case_only && tp.exists() {
                    preview.error = Some("Collision: target file already exists on disk.".to_string());
                }
            }
            preview
        })
        .collect()
}

pub fn preview_tag_to_filename_with_rules(
    tracks: &[&Track],
    pattern: &str,
    pad_track: bool,
    char_rules: &[(String, String)],
) -> Vec<RenamePreview> {
    let total = tracks.len().max(1);
    let mut target_counts: HashMap<PathBuf, usize> = HashMap::new();
    let mut resolved: Vec<(usize, Option<PathBuf>, RenamePreview)> = Vec::with_capacity(tracks.len());

    for (idx, track) in tracks.iter().enumerate() {
        match format_filename_with_rules(track, idx + 1, total, pattern, pad_track, char_rules) {
            Ok(new_name) => {
                let p_new = Path::new(&new_name);
                let target_path = if p_new.is_absolute() {
                    Some(p_new.to_path_buf())
                } else {
                    track.path.parent().map(|p| p.join(&new_name))
                };
                let changed = target_path.as_ref() != Some(&track.path);
                if let Some(tp) = &target_path {
                    *target_counts.entry(collision_key(tp)).or_insert(0) += 1;
                }
                resolved.push((
                    idx,
                    target_path,
                    RenamePreview {
                        track_id: track.id,
                        old_name: track.file_name.clone(),
                        new_name,
                        changed,
                        error: None,
                    },
                ));
            }
            Err(err) => {
                resolved.push((
                    idx,
                    None,
                    RenamePreview {
                        track_id: track.id,
                        old_name: track.file_name.clone(),
                        new_name: track.file_name.clone(),
                        changed: false,
                        error: Some(err),
                    },
                ));
            }
        }
    }

    finalize_rename_previews(tracks, resolved, target_counts)
}

/// Filename -> Filename preview (no tag modification, purely pattern-rearranged rename).
pub fn preview_filename_to_filename(
    tracks: &[&Track],
    from_pattern: &str,
    to_pattern: &str,
) -> Result<Vec<RenamePreview>, String> {
    preview_filename_to_filename_with_rules(tracks, from_pattern, to_pattern, &[])
}

/// Filename -> Filename preview with custom illegal-char rules and parent folder pattern support.
pub fn preview_filename_to_filename_with_rules(
    tracks: &[&Track],
    from_pattern: &str,
    to_pattern: &str,
    char_rules: &[(String, String)],
) -> Result<Vec<RenamePreview>, String> {
    let parser = GenericPatternParser::compile_path(from_pattern)?;
    let mut target_counts: HashMap<PathBuf, usize> = HashMap::new();
    let mut resolved: Vec<(usize, Option<PathBuf>, RenamePreview)> = Vec::with_capacity(tracks.len());

    for (idx, track) in tracks.iter().enumerate() {
        if let Some((_, pairs)) = parser.parse_path(&track.path, &track.file_name) {
            let mut temp_tags = track.current_tags.clone();
            // Reset positional slots %1..%9 so stale extra tags don't leak into Filename -> Filename
            for d in '1'..='9' {
                let mut b = [0u8; 1];
                temp_tags.extra.remove(d.encode_utf8(&mut b));
            }
            for (k, v) in pairs {
                temp_tags.set_any(&k, v);
            }
            let ctx = TemplateContext {
                tags: &temp_tags,
                track: Some(track),
                counter: idx + 1,
                total_files: tracks.len().max(1),
                total_duration_secs: track.properties.duration_secs,
                total_size_bytes: track.file_size_bytes,
                pad_track: false,
                working_dir: None,
                export_target_dir: None,
                column_headers: None,
                column_values: None,
            };
            let segments: Vec<&str> = to_pattern.trim().split(['/', '\\']).collect();
            let mut cleaned_parts = Vec::with_capacity(segments.len());
            let mut seg_err = None;
            for seg in segments {
                let raw = eval_template_ctx(ctx, seg);
                let cleaned = sanitize_segment_with_rules(&raw, char_rules);
                if cleaned.is_empty() {
                    seg_err = Some("Pattern produced an empty filename segment.".to_string());
                    break;
                }
                cleaned_parts.push(cleaned);
            }
            if let Some(err) = seg_err {
                resolved.push((
                    idx,
                    None,
                    RenamePreview {
                        track_id: track.id,
                        old_name: track.file_name.clone(),
                        new_name: track.file_name.clone(),
                        changed: false,
                        error: Some(err),
                    },
                ));
                continue;
            }
            let mut new_name = cleaned_parts.join(std::path::MAIN_SEPARATOR_STR);
            if let Some(ext_os) = track.path.extension() {
                match ext_os.to_str() {
                    Some(ext) if !ext.is_empty() => {
                        new_name.push('.');
                        new_name.push_str(ext);
                    }
                    Some(_) => {}
                    None => {
                        resolved.push((
                            idx,
                            None,
                            RenamePreview {
                                track_id: track.id,
                                old_name: track.file_name.clone(),
                                new_name: track.file_name.clone(),
                                changed: false,
                                error: Some("Track has a non-UTF-8 file extension.".to_string()),
                            },
                        ));
                        continue;
                    }
                }
            }
            let changed = new_name != track.file_name;
            let tp = track.path.parent().map(|p| p.join(&new_name));
            if let Some(p) = &tp {
                *target_counts.entry(collision_key(p)).or_insert(0) += 1;
            }
            resolved.push((
                idx,
                tp,
                RenamePreview {
                    track_id: track.id,
                    old_name: track.file_name.clone(),
                    new_name,
                    changed,
                    error: None,
                },
            ));
        } else {
            resolved.push((
                idx,
                None,
                RenamePreview {
                    track_id: track.id,
                    old_name: track.file_name.clone(),
                    new_name: track.file_name.clone(),
                    changed: false,
                    error: Some("Source pattern did not match filename.".to_string()),
                },
            ));
        }
    }

    Ok(finalize_rename_previews(tracks, resolved, target_counts))
}

