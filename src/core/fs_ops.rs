use std::fs;
use std::path::{Path, PathBuf};

use crate::core::io::is_supported_audio;

pub fn rename_track_file(old_path: &Path, new_file_name: &str) -> Result<PathBuf, String> {
    let trimmed = new_file_name.trim();
    if trimmed.is_empty() {
        return Err("New filename cannot be empty.".to_string());
    }
    let p = Path::new(trimmed);
    let target = if p.is_absolute() {
        p.to_path_buf()
    } else {
        let parent = old_path
            .parent()
            .ok_or_else(|| "Missing parent directory.".to_string())?;
        parent.join(trimmed)
    };
    rename_track_to_path(old_path, &target)
}

pub fn rename_track_to_path(old_path: &Path, target_path: &Path) -> Result<PathBuf, String> {
    if target_path == old_path {
        return Ok(old_path.to_path_buf());
    }
    let is_case_only = old_path
        .to_string_lossy()
        .eq_ignore_ascii_case(&target_path.to_string_lossy());
    if target_path.exists() && !is_case_only {
        return Err(format!("Target file already exists: {}", target_path.display()));
    }
    if let Some(parent) = target_path.parent()
        && !parent.exists()
    {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    if is_case_only {
        let parent = old_path
            .parent()
            .ok_or_else(|| "Missing parent directory.".to_string())?;
        let tmp = parent.join(format!(".__krate_tmp_{}", std::process::id()));
        fs::rename(old_path, &tmp).map_err(|e| format!("Temp rename failed: {e}"))?;
        if let Err(e) = fs::rename(&tmp, target_path) {
            if let Err(rb_err) = fs::rename(&tmp, old_path) {
                tracing::error!(
                    tmp = %tmp.display(),
                    old = %old_path.display(),
                    error = %rb_err,
                    "Failed to roll back case-only temp rename"
                );
            }
            return Err(format!("Rename failed: {e}"));
        }
    } else {
        fs::rename(old_path, target_path).map_err(|e| format!("Rename failed: {e}"))?;
    }
    Ok(target_path.to_path_buf())
}

pub fn copy_track_to_dir(src_path: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    let name = src_path
        .file_name()
        .ok_or_else(|| "Invalid source filename.".to_string())?;
    if !dest_dir.exists() {
        fs::create_dir_all(dest_dir).map_err(|e| format!("Failed to create folder: {e}"))?;
    }
    let target = dest_dir.join(name);
    if target == src_path {
        return Ok(target);
    }
    if target.exists() {
        return Err(format!("Target already exists: {}", target.display()));
    }
    fs::copy(src_path, &target).map_err(|e| format!("Copy failed: {e}"))?;
    Ok(target)
}

pub fn move_track_to_dir(src_path: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    let name = src_path
        .file_name()
        .ok_or_else(|| "Invalid source filename.".to_string())?;
    if !dest_dir.exists() {
        fs::create_dir_all(dest_dir).map_err(|e| format!("Failed to create folder: {e}"))?;
    }
    let target = dest_dir.join(name);
    if target == src_path {
        return Ok(target);
    }
    let is_case_only = src_path
        .to_string_lossy()
        .eq_ignore_ascii_case(&target.to_string_lossy());
    if target.exists() && !is_case_only {
        return Err(format!("Target already exists: {}", target.display()));
    }
    match fs::rename(src_path, &target) {
        Ok(()) => Ok(target),
        Err(rename_err) => {
            if is_case_only {
                return rename_track_to_path(src_path, &target);
            }
            if rename_err.kind() != std::io::ErrorKind::CrossesDevices {
                return Err(format!("Move failed: {rename_err}"));
            }
            // Cross-device move fallback: copy then remove source cleanly
            fs::copy(src_path, &target).map_err(|e| format!("Move (copy) failed: {e}"))?;
            if let Err(e) = fs::remove_file(src_path) {
                if let Err(cleanup_err) = fs::remove_file(&target) {
                    tracing::error!(
                        target = %target.display(),
                        error = %cleanup_err,
                        "Failed to remove partial copied destination after source delete failure"
                    );
                }
                return Err(format!("Move (cleanup) failed: {e}"));
            }
            Ok(target)
        }
    }
}

pub fn delete_track_file(path: &Path) -> Result<(), String> {
    fs::remove_file(path).map_err(|e| format!("Delete failed ({}): {e}", path.display()))
}

pub fn prune_empty_parent_dirs(dirs: &[PathBuf]) {
    for dir in dirs {
        let mut cur = Some(dir.as_path());
        while let Some(p) = cur {
            match p.read_dir() {
                Ok(mut d) => {
                    if d.next().is_none() {
                        if let Err(e) = fs::remove_dir(p) {
                            tracing::debug!(path = %p.display(), error = %e, "Could not remove empty directory");
                            break;
                        }
                        cur = p.parent();
                    } else {
                        break;
                    }
                }
                Err(e) => {
                    tracing::debug!(path = %p.display(), error = %e, "Could not inspect directory for pruning");
                    break;
                }
            }
        }
    }
}

const COMPANION_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "cue", "log", "m3u", "m3u8", "pls", "txt", "nfo",
    "md5", "sfv",
];

/// Moves companion non-audio files (cover images, cue sheets, logs, playlists) from `old_dir`
/// to `new_dir` when no supported audio files remain in `old_dir`.
pub fn move_companion_files_between_dirs(dir_moves: &[(PathBuf, PathBuf)]) -> usize {
    let mut seen_pairs = std::collections::HashSet::new();
    let mut moved = 0usize;

    for (old_dir, new_dir) in dir_moves {
        if old_dir == new_dir || !seen_pairs.insert((old_dir.clone(), new_dir.clone())) {
            continue;
        }
        let entries = match fs::read_dir(old_dir) {
            Ok(rd) => rd,
            Err(e) => {
                tracing::warn!(dir = %old_dir.display(), error = %e, "Failed to list directory for companion files");
                continue;
            }
        };
        let files: Vec<PathBuf> = entries
            .filter_map(|ent| match ent {
                Ok(e) => Some(e.path()),
                Err(e) => {
                    tracing::warn!(dir = %old_dir.display(), error = %e, "Failed reading directory entry");
                    None
                }
            })
            .filter(|p| p.is_file())
            .collect();
        if files.iter().any(|p| is_supported_audio(p)) {
            continue;
        }
        for file in files {
            let is_companion = file
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| COMPANION_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
            if !is_companion {
                continue;
            }
            if let Some(name) = file.file_name() {
                let target = new_dir.join(name);
                if !target.exists() {
                    match rename_track_to_path(&file, &target) {
                        Ok(_) => moved += 1,
                        Err(e) => {
                            tracing::warn!(
                                src = %file.display(),
                                dest = %target.display(),
                                error = %e,
                                "Failed to move companion file"
                            );
                        }
                    }
                } else {
                    tracing::debug!(
                        src = %file.display(),
                        dest = %target.display(),
                        "Skipping companion file move because destination already exists"
                    );
                }
            }
        }
    }
    moved
}

/// Computes a relative path from `base_dir` to `target` (falling back to full `target` if roots differ).
pub fn relative_path_from(base_dir: &Path, target: &Path) -> String {
    let from_comps: Vec<_> = base_dir.components().collect();
    let target_comps: Vec<_> = target.components().collect();
    let mut common = 0usize;
    while common < from_comps.len()
        && common < target_comps.len()
        && from_comps[common] == target_comps[common]
    {
        common += 1;
    }
    if common == 0 {
        return target.display().to_string();
    }
    let mut rel = PathBuf::new();
    for _ in common..from_comps.len() {
        rel.push("..");
    }
    for comp in &target_comps[common..] {
        rel.push(comp.as_os_str());
    }
    rel.display().to_string()
}

/// Simple case-insensitive glob match supporting `*` and `?` wildcards.
pub fn wildcard_matches_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Resolves an image path (direct or `*`/`?` glob inside `track_dir`, sorted alphabetically) for cover import.
pub fn resolve_cover_import_path(track_dir: &Path, pattern: &str) -> Option<PathBuf> {
    let pat = pattern.trim();
    if pat.is_empty() {
        return None;
    }
    let direct = if Path::new(pat).is_absolute() {
        PathBuf::from(pat)
    } else {
        track_dir.join(pat)
    };
    if direct.is_file() {
        return Some(direct);
    }
    if pat.contains(['*', '?']) {
        let pat_path = Path::new(pat);
        let search_dir = match pat_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            Some(rel) if rel.is_absolute() => rel.to_path_buf(),
            Some(rel) => track_dir.join(rel),
            None => track_dir.to_path_buf(),
        };
        let file_glob = pat_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(pat);
        match std::fs::read_dir(&search_dir) {
            Ok(entries) => {
                let mut candidates: Vec<PathBuf> = entries
                    .filter_map(|res| match res {
                        Ok(e) => Some(e.path()),
                        Err(e) => {
                            tracing::warn!(dir = %search_dir.display(), error = %e, "Failed reading cover glob directory entry");
                            None
                        }
                    })
                    .filter(|p| {
                        p.is_file()
                            && p.file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|name| {
                                    let low = name.to_ascii_lowercase();
                                    let is_img = ["jpg", "jpeg", "png", "webp", "bmp", "gif"]
                                        .iter()
                                        .any(|ext| low.ends_with(&format!(".{ext}")));
                                    is_img && wildcard_matches_ci(file_glob, name)
                                })
                    })
                    .collect();
                candidates.sort();
                return candidates.into_iter().next();
            }
            Err(e) => {
                tracing::debug!(dir = %search_dir.display(), error = %e, "Failed to search cover glob directory");
            }
        }
    }
    None
}
