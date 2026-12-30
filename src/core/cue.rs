use std::path::{Path, PathBuf};

pub(crate) fn resolve_cue_entry(base_dir: Option<&Path>, raw: &str) -> PathBuf {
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

fn parse_cue_file_line<'a>(trimmed_upper: &str, trimmed_raw: &'a str) -> Option<&'a str> {
    if !trimmed_upper.starts_with("FILE ") {
        return None;
    }
    let rest = trimmed_raw[5..].trim();
    let file_ref = if let Some(after_q) = rest.strip_prefix('"') {
        after_q.split('"').next().unwrap_or("")
    } else {
        rest.split_whitespace().next().unwrap_or("")
    };
    (!file_ref.is_empty()).then_some(file_ref)
}

/// Extracts unique referenced audio file paths from `.cue` text content.
pub fn parse_cue_file_paths_str(content: &str, base_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in content.lines() {
        let l = line.trim().trim_start_matches('\u{FEFF}');
        let upper = l.to_ascii_uppercase();
        if let Some(file_ref) = parse_cue_file_line(&upper, l) {
            let resolved = resolve_cue_entry(base_dir, file_ref);
            if seen.insert(resolved.clone()) {
                out.push(resolved);
            }
        }
    }
    out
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

/// Parses CUE sheet text into structured album & track metadata without touching the filesystem.
pub fn parse_cue_sheet_str(content: &str, base_dir: Option<&Path>) -> CueSheet {
    let mut sheet = CueSheet::default();
    let mut current_file: Option<PathBuf> = None;
    let mut current_track: Option<CueTrackInfo> = None;

    for raw_line in content.lines() {
        let l = raw_line.trim().trim_start_matches('\u{FEFF}');
        if l.is_empty() {
            continue;
        }
        let upper = l.to_ascii_uppercase();
        if let Some(file_ref) = parse_cue_file_line(&upper, l) {
            current_file = Some(resolve_cue_entry(base_dir, file_ref));
        } else if upper.starts_with("TRACK ") {
            if let Some(prev) = current_track.take() {
                sheet.tracks.push(prev);
            }
            let num = match l[6..].split_whitespace().next() {
                Some(tok) => match tok.parse::<u32>() {
                    Ok(n) => n,
                    Err(e) => {
                        tracing::warn!(token = %tok, error = %e, "Invalid CUE TRACK number; using sequential index");
                        (sheet.tracks.len() + 1) as u32
                    }
                },
                None => {
                    tracing::warn!("CUE TRACK line missing track number; using sequential index");
                    (sheet.tracks.len() + 1) as u32
                }
            };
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
    sheet
}

pub fn parse_cue_sheet(cue_path: &Path) -> Result<CueSheet, String> {
    let content = std::fs::read_to_string(cue_path)
        .map_err(|e| format!("Failed to read CUE '{}': {e}", cue_path.display()))?;
    Ok(parse_cue_sheet_str(&content, cue_path.parent()))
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
                .or_else(|| {
                    if let Some(fb) = sheet.tracks.get(pos) {
                        tracing::warn!(
                            track = %tr_path.display(),
                            cue_file = ?fb.file_path,
                            pos,
                            "CUE FILE path did not match track path; falling back to positional match"
                        );
                        Some(fb)
                    } else {
                        None
                    }
                });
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
