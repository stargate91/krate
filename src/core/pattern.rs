use std::collections::HashMap;
use std::path::PathBuf;

use regex::Regex;

use crate::core::model::{FieldKey, TagData, Track};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePreview {
    pub track_id: u64,
    pub old_name: String,
    pub new_name: String,
    pub changed: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTagPreview {
    pub track_id: u64,
    pub file_name: String,
    pub updates: Vec<(FieldKey, String, String)>, // (field, old, new)
    pub matched: bool,
}

fn sanitize_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => out.push('_'),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.trim().trim_end_matches('.').to_string()
}

fn resolve_token(tags: &TagData, token: &str, pad_track: bool) -> Option<String> {
    match token {
        "%title%" => Some(tags.title.clone()),
        "%artist%" => Some(tags.artist.clone()),
        "%album%" => Some(tags.album.clone()),
        "%albumartist%" | "%album_artist%" => Some(tags.album_artist.clone()),
        "%year%" => Some(tags.year.clone()),
        "%track%" => {
            let t = tags.track.trim();
            if pad_track && let Ok(n) = t.parse::<u32>() {
                Some(format!("{n:02}"))
            } else {
                Some(t.to_string())
            }
        }
        "%tracktotal%" => Some(tags.track_total.clone()),
        "%disc%" => Some(tags.disc.clone()),
        "%disctotal%" => Some(tags.disc_total.clone()),
        "%genre%" => Some(tags.genre.clone()),
        "%comment%" => Some(tags.comment.clone()),
        _ => None,
    }
}

/// Evaluates a format string for Tag->Tag formatting (no filename sanitization).
pub fn format_tag_template(tags: &TagData, template: &str, pad_track: bool) -> String {
    let mut result = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(start) = rest.find('%') {
        result.push_str(&rest[..start]);
        let after = &rest[start..];
        if let Some(end_rel) = after[1..].find('%') {
            let token = &after[..end_rel + 2];
            if let Some(val) = resolve_token(tags, &token.to_ascii_lowercase(), pad_track) {
                result.push_str(&val);
                rest = &after[end_rel + 2..];
                continue;
            }
        }
        result.push('%');
        rest = &after[1..];
    }
    result.push_str(rest);
    result
}

/// Evaluates Tag -> Filename for a single track, returning the target relative filename (including extension).
pub fn format_filename(track: &Track, pattern: &str, pad_track: bool) -> Result<String, String> {
    let trimmed_pattern = pattern.trim();
    if trimmed_pattern.is_empty() {
        return Err("A minta nem lehet üres.".to_string());
    }

    // Split on '/' or '\' so directory structuring like `%artist%/%album%/%track% - %title%` works safely.
    let segments: Vec<&str> = trimmed_pattern.split(['/', '\\']).collect();
    let mut sanitized_parts = Vec::with_capacity(segments.len());
    for seg in segments {
        let formatted = format_tag_template(&track.current_tags, seg, pad_track);
        let cleaned = sanitize_segment(&formatted);
        if cleaned.is_empty() {
            return Err("Üres fájlnév-szegmens keletkezett a mintából.".to_string());
        }
        sanitized_parts.push(cleaned);
    }

    let mut joined = sanitized_parts.join(std::path::MAIN_SEPARATOR_STR);
    let ext = track
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if !ext.is_empty() {
        joined.push('.');
        joined.push_str(ext);
    }

    Ok(joined)
}

pub fn preview_tag_to_filename(
    tracks: &[&Track],
    pattern: &str,
    pad_track: bool,
) -> Vec<RenamePreview> {
    let mut target_counts: HashMap<PathBuf, usize> = HashMap::new();
    let mut resolved: Vec<(usize, Option<PathBuf>, RenamePreview)> = Vec::with_capacity(tracks.len());

    for (idx, track) in tracks.iter().enumerate() {
        match format_filename(track, pattern, pad_track) {
            Ok(new_name) => {
                let changed = new_name != track.file_name;
                let target_path = track.path.parent().map(|p| p.join(&new_name));
                if let Some(tp) = &target_path {
                    let key = if cfg!(windows) {
                        PathBuf::from(tp.to_string_lossy().to_lowercase())
                    } else {
                        tp.clone()
                    };
                    *target_counts.entry(key).or_insert(0) += 1;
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

    resolved
        .into_iter()
        .map(|(idx, target_path, mut preview)| {
            if preview.error.is_none()
                && let Some(tp) = target_path
            {
                let key = if cfg!(windows) {
                    PathBuf::from(tp.to_string_lossy().to_lowercase())
                } else {
                    tp.clone()
                };
                if target_counts.get(&key).copied().unwrap_or(0) > 1 {
                    preview.error = Some("Ütközés: több fájl azonos célútvonalra mutat.".to_string());
                } else if preview.changed && tp != tracks[idx].path && tp.exists() {
                    preview.error = Some("Ütközés: a célfájl már létezik a lemezen.".to_string());
                }
            }
            preview
        })
        .collect()
}

#[derive(Debug, Clone)]
enum CaptureKind {
    Field(FieldKey),
    Dummy,
}

fn token_to_capture_kind(token: &str) -> Option<CaptureKind> {
    match token.to_ascii_lowercase().as_str() {
        "%title%" => Some(CaptureKind::Field(FieldKey::Title)),
        "%artist%" => Some(CaptureKind::Field(FieldKey::Artist)),
        "%album%" => Some(CaptureKind::Field(FieldKey::Album)),
        "%albumartist%" | "%album_artist%" => Some(CaptureKind::Field(FieldKey::AlbumArtist)),
        "%year%" => Some(CaptureKind::Field(FieldKey::Year)),
        "%track%" => Some(CaptureKind::Field(FieldKey::Track)),
        "%tracktotal%" => Some(CaptureKind::Field(FieldKey::TrackTotal)),
        "%disc%" => Some(CaptureKind::Field(FieldKey::Disc)),
        "%disctotal%" => Some(CaptureKind::Field(FieldKey::DiscTotal)),
        "%genre%" => Some(CaptureKind::Field(FieldKey::Genre)),
        "%comment%" => Some(CaptureKind::Field(FieldKey::Comment)),
        "%dummy%" => Some(CaptureKind::Dummy),
        _ => None,
    }
}

pub struct FilenameParser {
    regex: Regex,
    captures: Vec<CaptureKind>,
}

impl FilenameParser {
    pub fn compile(pattern: &str) -> Result<Self, String> {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            return Err("A minta nem lehet üres.".to_string());
        }

        let mut regex_src = String::from("^");
        let mut captures = Vec::new();
        let mut rest = trimmed;

        while let Some(start) = rest.find('%') {
            regex_src.push_str(&regex::escape(&rest[..start]));
            let after = &rest[start..];
            if let Some(end_rel) = after[1..].find('%') {
                let token = &after[..end_rel + 2];
                if let Some(kind) = token_to_capture_kind(token) {
                    let is_last = after[end_rel + 2..].is_empty();
                    let group = match &kind {
                        CaptureKind::Field(FieldKey::Track | FieldKey::TrackTotal | FieldKey::Disc | FieldKey::DiscTotal | FieldKey::Year) => {
                            r"(\d+)"
                        }
                        _ if is_last => "(.+)",
                        _ => "(.+?)",
                    };
                    regex_src.push_str(group);
                    captures.push(kind);
                    rest = &after[end_rel + 2..];
                    continue;
                }
            }
            regex_src.push_str(&regex::escape("%"));
            rest = &after[1..];
        }
        regex_src.push_str(&regex::escape(rest));
        regex_src.push('$');

        if captures.is_empty() {
            return Err("Adj meg legalább egy tag tokent (pl. %artist% - %title%).".to_string());
        }

        let regex = Regex::new(&regex_src).map_err(|e| format!("Minta fordítási hiba: {e}"))?;
        Ok(Self { regex, captures })
    }

    pub fn parse_stem(&self, file_stem: &str) -> Option<Vec<(FieldKey, String)>> {
        let caps = self.regex.captures(file_stem)?;
        let mut out = Vec::new();
        for (idx, kind) in self.captures.iter().enumerate() {
            if let CaptureKind::Field(field) = kind
                && let Some(m) = caps.get(idx + 1)
            {
                let mut val = m.as_str().trim().to_string();
                if matches!(field, FieldKey::Track | FieldKey::Disc)
                    && let Ok(n) = val.parse::<u32>()
                {
                    val = n.to_string();
                }
                out.push((*field, val));
            }
        }
        Some(out)
    }
}

pub fn preview_filename_to_tag(
    tracks: &[&Track],
    pattern: &str,
) -> Result<Vec<ParsedTagPreview>, String> {
    let parser = FilenameParser::compile(pattern)?;
    Ok(tracks
        .iter()
        .map(|track| {
            let stem = track
                .path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&track.file_name);
            match parser.parse_stem(stem) {
                Some(fields) => {
                    let updates = fields
                        .into_iter()
                        .map(|(k, new_val)| {
                            let old_val = track.current_tags.get(k).to_string();
                            (k, old_val, new_val)
                        })
                        .collect();
                    ParsedTagPreview {
                        track_id: track.id,
                        file_name: track.file_name.clone(),
                        updates,
                        matched: true,
                    }
                }
                None => ParsedTagPreview {
                    track_id: track.id,
                    file_name: track.file_name.clone(),
                    updates: Vec::new(),
                    matched: false,
                },
            }
        })
        .collect())
}

