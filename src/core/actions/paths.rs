use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::core::model::Track;

use super::engine::preview_batch_action;
use super::types::BatchAction;

pub fn resolve_directory_target(old_dir: &Path, evaluated: &str) -> Option<PathBuf> {
    resolve_directory_target_with_rules(old_dir, evaluated, &[])
}

pub fn resolve_directory_target_with_rules(
    old_dir: &Path,
    evaluated: &str,
    char_rules: &[(String, String)],
) -> Option<PathBuf> {
    let trimmed = evaluated.trim();
    if trimmed.is_empty() {
        return None;
    }
    let clean_seg = |s: &str| -> String {
        crate::core::pattern::sanitize_segment_with_rules(s, char_rules)
    };

    let bytes = trimmed.as_bytes();
    if (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/'))
        || trimmed.starts_with('/')
    {
        let (prefix, rest) = if let Some(stripped) = trimmed.strip_prefix('/') {
            (PathBuf::from("/"), stripped)
        } else {
            (
                PathBuf::from(format!("{}:\\", bytes[0] as char)),
                &trimmed[3..],
            )
        };
        let mut p = prefix;
        for seg in rest.split(['/', '\\']).filter(|s| !s.is_empty()) {
            let cleaned = clean_seg(seg);
            if !cleaned.is_empty() {
                p.push(cleaned);
            }
        }
        return Some(p);
    }

    let parent = old_dir.parent()?;
    let mut p = parent.to_path_buf();
    let mut added = false;
    for seg in trimmed.split(['/', '\\']).filter(|s| !s.is_empty()) {
        if seg == ".." {
            p.pop();
        } else {
            let cleaned = clean_seg(seg);
            if !cleaned.is_empty() {
                p.push(cleaned);
                added = true;
            }
        }
    }
    added.then_some(p)
}

pub fn collect_directory_renames(
    tracks: &[&Track],
    action: &BatchAction,
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let changes = preview_batch_action(tracks, action)?;
    let track_map: HashMap<u64, &Track> = tracks.iter().map(|&t| (t.id, t)).collect();
    let mut seen = HashSet::new();
    let mut jobs = Vec::new();
    for ch in changes {
        if ch.field_name == "_DIRECTORY"
            && let Some(tr) = track_map.get(&ch.track_id)
            && let Some(old_dir) = tr.path.parent()
        {
            let old_pb = old_dir.to_path_buf();
            let new_pb = PathBuf::from(&ch.new_value);
            if old_pb != new_pb && seen.insert(old_pb.clone()) {
                jobs.push((old_pb, new_pb));
            }
        }
    }
    Ok(jobs)
}

pub fn collect_filename_renames(
    tracks: &[&Track],
    action: &BatchAction,
) -> Result<Vec<(u64, PathBuf, String)>, String> {
    let changes = preview_batch_action(tracks, action)?;
    let track_map: HashMap<u64, &Track> = tracks.iter().map(|&t| (t.id, t)).collect();
    let mut jobs = Vec::new();
    for ch in changes {
        if ch.field_name == "_FILENAME"
            && let Some(tr) = track_map.get(&ch.track_id)
        {
            jobs.push((tr.id, tr.path.clone(), ch.new_value));
        }
    }
    Ok(jobs)
}

