use std::collections::HashMap;
use std::path::{Path, PathBuf};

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
        "%composer%" => Some(tags.composer.clone()),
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

fn split_top_level_args(input: &str) -> Vec<&str> {
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in input.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                args.push(&input[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    args.push(&input[start..]);
    args
}

fn eval_function(name: &str, raw_args: &str, tags: &TagData, pad_track: bool) -> String {
    let args = split_top_level_args(raw_args);
    match name.to_ascii_lowercase().as_str() {
        "num" => {
            let val = args
                .first()
                .map(|a| format_tag_template(tags, a.trim(), false))
                .unwrap_or_default();
            let width = args
                .get(1)
                .and_then(|w| w.trim().parse::<usize>().ok())
                .unwrap_or(2)
                .clamp(1, 8);
            if let Ok(n) = val.trim().parse::<u32>() {
                format!("{n:0width$}")
            } else {
                val
            }
        }
        "lower" => {
            let val = args
                .first()
                .map(|a| format_tag_template(tags, a, pad_track))
                .unwrap_or_default();
            val.to_lowercase()
        }
        "upper" => {
            let val = args
                .first()
                .map(|a| format_tag_template(tags, a, pad_track))
                .unwrap_or_default();
            val.to_uppercase()
        }
        "if" => {
            let cond = args
                .first()
                .map(|a| format_tag_template(tags, a, pad_track))
                .unwrap_or_default();
            if !cond.trim().is_empty() {
                args.get(1)
                    .map(|a| format_tag_template(tags, a.trim_start(), pad_track))
                    .unwrap_or_default()
            } else {
                args.get(2)
                    .map(|a| format_tag_template(tags, a.trim_start(), pad_track))
                    .unwrap_or_default()
            }
        }
        _ => format!("${name}({raw_args})"),
    }
}

/// Evaluates a format string for Tag->Tag formatting (supports `%token%` and `$num`, `$if`, `$lower`, `$upper`).
pub fn format_tag_template(tags: &TagData, template: &str, pad_track: bool) -> String {
    let mut result = String::with_capacity(template.len() + 32);
    let mut rest = template;

    while !rest.is_empty() {
        let next_pct = rest.find('%');
        let next_fn = rest.find('$');
        let next_pos = match (next_pct, next_fn) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };

        let Some(pos) = next_pos else {
            result.push_str(rest);
            break;
        };

        result.push_str(&rest[..pos]);
        let after = &rest[pos..];

        if let Some(after_pct) = after.strip_prefix('%') {
            if let Some(end_rel) = after_pct.find('%') {
                let token = &after[..end_rel + 2];
                if let Some(val) = resolve_token(tags, &token.to_ascii_lowercase(), pad_track) {
                    result.push_str(&val);
                    rest = &after_pct[end_rel + 1..];
                    continue;
                }
            }
            result.push('%');
            rest = after_pct;
        } else {
            // Function call like $num(%track%, 2)
            if let Some(open_paren) = after[1..].find('(') {
                let fn_name = &after[1..1 + open_paren];
                if !fn_name.is_empty() && fn_name.chars().all(|c| c.is_ascii_alphanumeric()) {
                    let body_start = 1 + open_paren + 1;
                    let mut depth = 1usize;
                    let mut close_idx = None;
                    for (i, ch) in after[body_start..].char_indices() {
                        match ch {
                            '(' => depth += 1,
                            ')' => {
                                depth -= 1;
                                if depth == 0 {
                                    close_idx = Some(body_start + i);
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    if let Some(end_idx) = close_idx {
                        let raw_args = &after[body_start..end_idx];
                        result.push_str(&eval_function(fn_name, raw_args, tags, pad_track));
                        rest = &after[end_idx + 1..];
                        continue;
                    }
                }
            }
            result.push('$');
            rest = &after[1..];
        }
    }

    result
}

/// Evaluates Tag -> Filename for a single track, returning the target relative filename (including extension).
pub fn format_filename(track: &Track, pattern: &str, pad_track: bool) -> Result<String, String> {
    let trimmed_pattern = pattern.trim();
    if trimmed_pattern.is_empty() {
        return Err("Pattern cannot be empty.".to_string());
    }

    let segments: Vec<&str> = trimmed_pattern.split(['/', '\\']).collect();
    let mut sanitized_parts = Vec::with_capacity(segments.len());
    for seg in segments {
        let formatted = format_tag_template(&track.current_tags, seg, pad_track);
        let cleaned = sanitize_segment(&formatted);
        if cleaned.is_empty() {
            return Err("Pattern produced an empty filename segment.".to_string());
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
        "%composer%" => Some(CaptureKind::Field(FieldKey::Composer)),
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
    dir_depth: usize,
}

impl FilenameParser {
    pub fn compile(pattern: &str) -> Result<Self, String> {
        let trimmed = pattern.trim().replace('\\', "/");
        if trimmed.is_empty() {
            return Err("Pattern cannot be empty.".to_string());
        }

        let dir_depth = trimmed.matches('/').count();
        let mut regex_src = String::from("^");
        let mut captures = Vec::new();
        let mut rest = trimmed.as_str();

        while let Some(start) = rest.find('%') {
            regex_src.push_str(&regex::escape(&rest[..start]));
            let after = &rest[start..];
            if let Some(end_rel) = after[1..].find('%') {
                let token = &after[..end_rel + 2];
                if let Some(kind) = token_to_capture_kind(token) {
                    let remaining = &after[end_rel + 2..];
                    let is_segment_end = remaining.is_empty() || remaining.starts_with('/');
                    let group = match &kind {
                        CaptureKind::Field(
                            FieldKey::Track
                            | FieldKey::TrackTotal
                            | FieldKey::Disc
                            | FieldKey::DiscTotal
                            | FieldKey::Year,
                        ) => r"(\d+)",
                        _ if dir_depth > 0 && is_segment_end => "([^/]+)",
                        _ if dir_depth > 0 => "([^/]+?)",
                        _ if remaining.is_empty() => "(.+)",
                        _ => "(.+?)",
                    };
                    regex_src.push_str(group);
                    captures.push(kind);
                    rest = remaining;
                    continue;
                }
            }
            regex_src.push_str(&regex::escape("%"));
            rest = &after[1..];
        }
        regex_src.push_str(&regex::escape(rest));
        regex_src.push('$');

        if captures.is_empty() {
            return Err("Include at least one tag token (e.g. %artist% - %title%).".to_string());
        }

        let regex = Regex::new(&regex_src).map_err(|e| format!("Pattern compile error: {e}"))?;
        Ok(Self {
            regex,
            captures,
            dir_depth,
        })
    }

    pub fn parse_stem(&self, file_stem: &str) -> Option<Vec<(FieldKey, String)>> {
        self.parse_target(file_stem)
    }

    pub fn parse_path(&self, path: &Path, fallback_name: &str) -> Option<Vec<(FieldKey, String)>> {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(fallback_name);

        if self.dir_depth == 0 {
            return self.parse_target(stem);
        }

        let mut segments = Vec::with_capacity(self.dir_depth + 1);
        let mut cur = path.parent();
        for _ in 0..self.dir_depth {
            let dir = cur?;
            let name = dir.file_name().and_then(|s| s.to_str())?;
            segments.push(name);
            cur = dir.parent();
        }
        segments.reverse();
        segments.push(stem);
        let joined = segments.join("/");
        self.parse_target(&joined)
    }

    fn parse_target(&self, target: &str) -> Option<Vec<(FieldKey, String)>> {
        let caps = self.regex.captures(target)?;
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
        .map(|track| match parser.parse_path(&track.path, &track.file_name) {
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
        })
        .collect())
}
