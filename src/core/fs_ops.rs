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
            let _ = fs::rename(&tmp, old_path);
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
    match rename_track_to_path(src_path, &target) {
        Ok(p) => Ok(p),
        Err(_) => {
            // Cross-device move fallback: copy then remove source
            fs::copy(src_path, &target).map_err(|e| format!("Move (copy) failed: {e}"))?;
            fs::remove_file(src_path).map_err(|e| format!("Move (cleanup) failed: {e}"))?;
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
            if p.read_dir().map(|mut d| d.next().is_none()).unwrap_or(false) {
                if fs::remove_dir(p).is_err() {
                    break;
                }
                cur = p.parent();
            } else {
                break;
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
        let Ok(entries) = fs::read_dir(old_dir) else {
            continue;
        };
        let files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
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
                if !target.exists() && rename_track_to_path(&file, &target).is_ok() {
                    moved += 1;
                }
            }
        }
    }
    moved
}

/// Rebuilds a FLAC file's metadata block header to standardize a single trailing PADDING block
/// of `target_padding` bytes (default 4096). Returns `Ok(true)` if modified, `Ok(false)` if already optimal.
pub fn optimize_flac_file(path: &Path, target_padding: usize) -> Result<bool, String> {
    use std::io::Write;
    let bytes = fs::read(path).map_err(|e| format!("Failed to read FLAC ({}): {e}", path.display()))?;
    if bytes.len() < 8 || &bytes[0..4] != b"fLaC" {
        return Err(format!("Not a valid FLAC file: {}", path.display()));
    }

    let mut pos = 4usize;
    let mut blocks: Vec<(u8, &[u8])> = Vec::new();
    let mut padding_blocks = 0usize;
    let mut last_was_exact_padding = false;
    let mut finished = false;

    while pos + 4 <= bytes.len() {
        let hdr = bytes[pos];
        let is_last = (hdr & 0x80) != 0;
        let btype = hdr & 0x7F;
        let len = ((bytes[pos + 1] as usize) << 16)
            | ((bytes[pos + 2] as usize) << 8)
            | (bytes[pos + 3] as usize);
        let data_start = pos + 4;
        let data_end = data_start.saturating_add(len);
        if data_end > bytes.len() {
            return Err(format!("Corrupt FLAC metadata block in {}", path.display()));
        }
        if btype == 1 {
            padding_blocks += 1;
            if is_last && len == target_padding {
                last_was_exact_padding = true;
            }
        } else {
            blocks.push((btype, &bytes[data_start..data_end]));
        }
        pos = data_end;
        if is_last {
            finished = true;
            break;
        }
    }

    if !finished || blocks.is_empty() {
        return Err(format!("Incomplete FLAC metadata stream in {}", path.display()));
    }

    if (target_padding == 0 && padding_blocks == 0)
        || (target_padding > 0 && padding_blocks == 1 && last_was_exact_padding)
    {
        return Ok(false);
    }

    let audio_frames = &bytes[pos..];
    let mut out = Vec::with_capacity(bytes.len() + target_padding + 16);
    out.extend_from_slice(b"fLaC");

    let has_pad = target_padding > 0;
    for (idx, (btype, payload)) in blocks.iter().enumerate() {
        let is_last = !has_pad && idx + 1 == blocks.len();
        let hdr = (if is_last { 0x80 } else { 0x00 }) | (*btype & 0x7F);
        let len = payload.len();
        out.push(hdr);
        out.push(((len >> 16) & 0xFF) as u8);
        out.push(((len >> 8) & 0xFF) as u8);
        out.push((len & 0xFF) as u8);
        out.extend_from_slice(payload);
    }

    if has_pad {
        let pad_len = target_padding.min(0xFF_FFFF);
        out.push(0x80 | 1);
        out.push(((pad_len >> 16) & 0xFF) as u8);
        out.push(((pad_len >> 8) & 0xFF) as u8);
        out.push((pad_len & 0xFF) as u8);
        out.resize(out.len() + pad_len, 0);
    }

    out.extend_from_slice(audio_frames);

    let tmp_path = path.with_extension("flac_krate_tmp");
    {
        let mut f = fs::File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp FLAC: {e}"))?;
        f.write_all(&out)
            .map_err(|e| format!("Failed to write temp FLAC: {e}"))?;
    }
    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to replace FLAC ({}): {e}", path.display())
    })?;

    Ok(true)
}
