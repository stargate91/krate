use std::path::{Path, PathBuf};

fn resolve_playlist_entry(base_dir: Option<&Path>, raw: &str) -> std::path::PathBuf {
    let cleaned = raw.trim();
    let p = Path::new(cleaned);
    if p.is_absolute() {
        p.to_path_buf()
    } else if let Some(dir) = base_dir {
        dir.join(p)
    } else {
        p.to_path_buf()
    }
}

/// Parses `.m3u`, `.m3u8`, `.pls`, or `.cue` files into referenced audio track paths.
pub fn parse_playlist_or_cue_paths(playlist_path: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let content = std::fs::read_to_string(playlist_path)
        .map_err(|e| format!("Failed to read playlist '{}': {e}", playlist_path.display()))?;
    let base_dir = playlist_path.parent();
    let ext = playlist_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    match ext.as_str() {
        "pls" => {
            for line in content.lines() {
                let l = line.trim();
                if let Some((k, v)) = l.split_once('=')
                    && k.trim().to_ascii_lowercase().starts_with("file")
                    && !v.trim().is_empty()
                {
                    let resolved = resolve_playlist_entry(base_dir, v);
                    if seen.insert(resolved.clone()) {
                        out.push(resolved);
                    }
                }
            }
        }
        "cue" => {
            for line in content.lines() {
                let l = line.trim();
                if l.to_ascii_uppercase().starts_with("FILE ") {
                    let rest = l[5..].trim();
                    let file_ref = if let Some(after_q) = rest.strip_prefix('"') {
                        after_q.split('"').next().unwrap_or("")
                    } else {
                        rest.split_whitespace().next().unwrap_or("")
                    };
                    if !file_ref.is_empty() {
                        let resolved = resolve_playlist_entry(base_dir, file_ref);
                        if seen.insert(resolved.clone()) {
                            out.push(resolved);
                        }
                    }
                }
            }
        }
        _ => {
            // M3U / M3U8
            for line in content.lines() {
                let l = line.trim().trim_start_matches('\u{FEFF}');
                if l.is_empty() || l.starts_with('#') {
                    continue;
                }
                let resolved = resolve_playlist_entry(base_dir, l);
                if seen.insert(resolved.clone()) {
                    out.push(resolved);
                }
            }
        }
    }

    Ok(out)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CueTrackInfo {
    pub track_number: u32,
    pub title: String,
    pub performer: String,
    pub file_path: Option<PathBuf>,
    pub index01: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CueSheet {
    pub album_title: String,
    pub album_performer: String,
    pub genre: String,
    pub year: String,
    pub tracks: Vec<CueTrackInfo>,
}

fn unquote_cue_value(s: &str) -> String {
    let t = s.trim();
    if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

pub fn parse_cue_sheet(cue_path: &Path) -> Result<CueSheet, String> {
    let content = std::fs::read_to_string(cue_path)
        .map_err(|e| format!("Failed to read CUE '{}': {e}", cue_path.display()))?;
    let base_dir = cue_path.parent();
    let mut sheet = CueSheet::default();
    let mut current_file: Option<PathBuf> = None;
    let mut current_track: Option<CueTrackInfo> = None;

    for raw_line in content.lines() {
        let l = raw_line.trim().trim_start_matches('\u{FEFF}');
        if l.is_empty() {
            continue;
        }
        let upper = l.to_ascii_uppercase();
        if upper.starts_with("FILE ") {
            let rest = l[5..].trim();
            let file_ref = if let Some(after_q) = rest.strip_prefix('"') {
                after_q.split('"').next().unwrap_or("")
            } else {
                rest.split_whitespace().next().unwrap_or("")
            };
            if !file_ref.is_empty() {
                current_file = Some(resolve_playlist_entry(base_dir, file_ref));
            }
        } else if upper.starts_with("TRACK ") {
            if let Some(prev) = current_track.take() {
                sheet.tracks.push(prev);
            }
            let num = l[6..]
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<u32>().ok())
                .unwrap_or((sheet.tracks.len() + 1) as u32);
            current_track = Some(CueTrackInfo {
                track_number: num,
                title: String::new(),
                performer: String::new(),
                file_path: current_file.clone(),
                index01: String::new(),
            });
        } else if upper.starts_with("TITLE ") {
            let val = unquote_cue_value(&l[6..]);
            if let Some(tr) = &mut current_track {
                tr.title = val;
            } else {
                sheet.album_title = val;
            }
        } else if upper.starts_with("PERFORMER ") {
            let val = unquote_cue_value(&l[10..]);
            if let Some(tr) = &mut current_track {
                tr.performer = val;
            } else {
                sheet.album_performer = val;
            }
        } else if upper.starts_with("INDEX 01 ")
            && let Some(tr) = &mut current_track
        {
            tr.index01 = l[9..].trim().to_string();
        } else if upper.starts_with("REM GENRE ") {
            sheet.genre = unquote_cue_value(&l[10..]);
        } else if upper.starts_with("REM DATE ") {
            sheet.year = unquote_cue_value(&l[9..]);
        }
    }
    if let Some(last) = current_track.take() {
        sheet.tracks.push(last);
    }
    Ok(sheet)
}

/// Applies parsed CUE sheet metadata onto the selected/target tracks in place.
/// Matches tracks by exact file path first, falling back to positional order.
pub fn apply_cue_sheet_to_tracks(
    tracks: &mut [crate::core::model::Track],
    track_index_by_id: &std::collections::HashMap<u64, usize>,
    target_ids: &[u64],
    sheet: &CueSheet,
) -> usize {
    let total_str = format!("{:02}", sheet.tracks.len());
    let mut applied = 0usize;
    for (pos, id) in target_ids.iter().enumerate() {
        if let Some(&idx) = track_index_by_id.get(id) {
            let tr_path = tracks[idx].path.clone();
            let cue_tr = sheet
                .tracks
                .iter()
                .find(|ct| ct.file_path.as_ref() == Some(&tr_path))
                .or_else(|| sheet.tracks.get(pos));
            if let Some(ct) = cue_tr {
                let tags = &mut tracks[idx].current_tags;
                if !ct.title.is_empty() {
                    tags.title = ct.title.clone();
                }
                let artist = if !ct.performer.is_empty() {
                    ct.performer.clone()
                } else {
                    sheet.album_performer.clone()
                };
                if !artist.is_empty() {
                    tags.artist = artist;
                }
                if !sheet.album_title.is_empty() {
                    tags.album = sheet.album_title.clone();
                }
                if !sheet.album_performer.is_empty() {
                    tags.album_artist = sheet.album_performer.clone();
                }
                if !sheet.genre.is_empty() {
                    tags.genre = sheet.genre.clone();
                }
                if !sheet.year.is_empty() {
                    tags.year = sheet.year.clone();
                }
                tags.track = format!("{:02}", ct.track_number);
                tags.track_total = total_str.clone();
                applied += 1;
            }
        }
    }
    applied
}

