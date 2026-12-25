use std::collections::HashMap;
use std::path::{Path, PathBuf};

use regex::Regex;

use super::eval::{RenamePreview, TemplateContext, eval_template_ctx, sanitize_segment_with_rules};
use crate::core::model::{FieldKey, Track};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTagPreview {
    pub track_id: u64,
    pub file_name: String,
    pub updates: Vec<(FieldKey, String, String)>, // (field, old, new)
    pub matched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAnyTagPreview {
    pub track_id: u64,
    pub file_name: String,
    pub updates: Vec<(String, String, String)>, // (field_name, old, new)
    pub matched: bool,
}


#[derive(Debug, Clone)]
enum CaptureKind {
    Field(FieldKey),
    Custom(String),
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
        _ => {
            let inner = token.strip_prefix('%')?.strip_suffix('%')?;
            if !inner.is_empty()
                && !inner.starts_with('_')
                && inner
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            {
                Some(CaptureKind::Custom(inner.to_ascii_uppercase()))
            } else {
                None
            }
        }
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

    pub fn parse_stem_any(&self, file_stem: &str) -> Option<Vec<(String, String)>> {
        self.parse_target_any(file_stem)
    }

    pub fn parse_path(&self, path: &Path, fallback_name: &str) -> Option<Vec<(FieldKey, String)>> {
        let joined = self.extract_target_str(path, fallback_name)?;
        self.parse_target(&joined)
    }

    pub fn parse_path_any(&self, path: &Path, fallback_name: &str) -> Option<Vec<(String, String)>> {
        let joined = self.extract_target_str(path, fallback_name)?;
        self.parse_target_any(&joined)
    }

    fn extract_target_str(&self, path: &Path, fallback_name: &str) -> Option<String> {
        extract_path_segments_for_pattern(path, fallback_name, self.dir_depth)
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

    fn parse_target_any(&self, target: &str) -> Option<Vec<(String, String)>> {
        let caps = self.regex.captures(target)?;
        let mut out = Vec::new();
        for (idx, kind) in self.captures.iter().enumerate() {
            let Some(m) = caps.get(idx + 1) else {
                continue;
            };
            let mut val = m.as_str().trim().to_string();
            match kind {
                CaptureKind::Field(field) => {
                    if matches!(field, FieldKey::Track | FieldKey::Disc)
                        && let Ok(n) = val.parse::<u32>()
                    {
                        val = n.to_string();
                    }
                    out.push((field.canonical_name().to_string(), val));
                }
                CaptureKind::Custom(name) => {
                    out.push((name.clone(), val));
                }
                CaptureKind::Dummy => {}
            }
        }
        Some(out)
    }
}

pub fn preview_filename_to_tag_any(
    tracks: &[&Track],
    pattern: &str,
) -> Result<Vec<ParsedAnyTagPreview>, String> {
    let parser = FilenameParser::compile(pattern)?;
    Ok(tracks
        .iter()
        .map(|track| match parser.parse_path_any(&track.path, &track.file_name) {
            Some(fields) => {
                let updates = fields
                    .into_iter()
                    .map(|(name, new_val)| {
                        let old_val = track.current_tags.get_any(&name);
                        (name, old_val, new_val)
                    })
                    .collect();
                ParsedAnyTagPreview {
                    track_id: track.id,
                    file_name: track.file_name.clone(),
                    updates,
                    matched: true,
                }
            }
            None => ParsedAnyTagPreview {
                track_id: track.id,
                file_name: track.file_name.clone(),
                updates: Vec::new(),
                matched: false,
            },
        })
        .collect())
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

fn extract_path_segments_for_pattern(
    path: &Path,
    fallback_name: &str,
    dir_depth: usize,
) -> Option<String> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(fallback_name);

    if dir_depth == 0 {
        return Some(stem.to_string());
    }

    let mut segments = Vec::with_capacity(dir_depth + 1);
    let mut cur = path.parent();
    for _ in 0..dir_depth {
        let dir = cur?;
        let name = dir.file_name().and_then(|s| s.to_str())?;
        segments.push(name);
        cur = dir.parent();
    }
    segments.reverse();
    segments.push(stem);
    Some(segments.join("/"))
}

#[derive(Debug, Clone)]
enum AnyCaptureKind {
    Named(String),
    FilenameExt,
    FilenameStem,
    Dummy,
}

pub struct GenericPatternParser {
    regex: Regex,
    captures: Vec<AnyCaptureKind>,
    dir_depth: usize,
}

pub type ParsedLineCaptures = (Option<String>, Vec<(String, String)>);

impl GenericPatternParser {
    pub fn compile(pattern: &str) -> Result<Self, String> {
        Self::compile_inner(pattern, false)
    }

    pub fn compile_path(pattern: &str) -> Result<Self, String> {
        Self::compile_inner(pattern, true)
    }

    fn compile_inner(pattern: &str, path_mode: bool) -> Result<Self, String> {
        let trimmed_raw = pattern.trim();
        let normalized;
        let trimmed = if path_mode {
            normalized = trimmed_raw.replace('\\', "/");
            normalized.as_str()
        } else {
            trimmed_raw
        };
        if trimmed.is_empty() {
            return Err("Pattern cannot be empty.".to_string());
        }
        let dir_depth = if path_mode {
            trimmed.matches('/').count()
        } else {
            0
        };
        let mut regex_src = String::from("^");
        let mut captures = Vec::new();
        let mut rest = trimmed;

        while let Some(start) = rest.find('%') {
            regex_src.push_str(&regex::escape(&rest[..start]));
            let after = &rest[start..];
            if matches!(after.as_bytes().get(1), Some(b'1'..=b'9'))
                && !matches!(after.as_bytes().get(2), Some(b'0'..=b'9' | b'%'))
            {
                let digit = &after[1..2];
                let remaining = &after[2..];
                let is_segment_end = remaining.is_empty() || remaining.starts_with('/');
                let group = if dir_depth > 0 && is_segment_end {
                    "([^/]+)"
                } else if dir_depth > 0 {
                    "([^/]+?)"
                } else if remaining.is_empty() {
                    "(.+)"
                } else {
                    "(.+?)"
                };
                regex_src.push_str(group);
                captures.push(AnyCaptureKind::Named(digit.to_string()));
                rest = remaining;
                continue;
            }
            if let Some(end_rel) = after[1..].find('%') {
                let token = &after[..end_rel + 2];
                let inner = &token[1..token.len() - 1];
                if !inner.is_empty()
                    && inner
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    let remaining = &after[end_rel + 2..];
                    let upper = inner.to_ascii_uppercase();
                    let kind = match upper.as_str() {
                        "DUMMY" => AnyCaptureKind::Dummy,
                        "_FILENAME_EXT" => AnyCaptureKind::FilenameExt,
                        "_FILENAME" => AnyCaptureKind::FilenameStem,
                        _ => AnyCaptureKind::Named(upper),
                    };
                    let is_segment_end = remaining.is_empty() || remaining.starts_with('/');
                    let group = if dir_depth > 0 && is_segment_end {
                        "([^/]+)"
                    } else if dir_depth > 0 {
                        "([^/]+?)"
                    } else if remaining.is_empty() {
                        "(.+)"
                    } else {
                        "(.+?)"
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
            return Err("Include at least one %field% token.".to_string());
        }
        let regex = Regex::new(&regex_src).map_err(|e| format!("Pattern compile error: {e}"))?;
        Ok(Self {
            regex,
            captures,
            dir_depth,
        })
    }

    pub fn parse_path(&self, path: &Path, fallback_name: &str) -> Option<ParsedLineCaptures> {
        let target = extract_path_segments_for_pattern(path, fallback_name, self.dir_depth)?;
        self.parse_line(&target)
    }

    pub fn parse_line(&self, line: &str) -> Option<ParsedLineCaptures> {
        let caps = self.regex.captures(line.trim_end_matches(['\r', '\n']))?;
        let mut file_key = None;
        let mut fields = Vec::new();
        for (idx, kind) in self.captures.iter().enumerate() {
            let val = caps
                .get(idx + 1)
                .map(|m| m.as_str().trim().to_string())
                .unwrap_or_default();
            match kind {
                AnyCaptureKind::Dummy => {}
                AnyCaptureKind::FilenameExt | AnyCaptureKind::FilenameStem => {
                    file_key = Some(val);
                }
                AnyCaptureKind::Named(name) => {
                    fields.push((name.clone(), val));
                }
            }
        }
        Some((file_key, fields))
    }
}

/// Decodes external text file bytes into UTF-8 `String` (handles UTF-8/UTF-16LE/UTF-16BE BOMs and Windows-1252 fallback).
pub fn decode_text_bytes_lossy(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return encoding_rs::UTF_16LE.decode_without_bom_handling(rest).0.into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return encoding_rs::UTF_16BE.decode_without_bom_handling(rest).0.into_owned();
    }
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_string();
    }
    encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned()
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
            if let Some(ext) = track.path.extension().and_then(|e| e.to_str())
                && !ext.is_empty()
            {
                new_name.push('.');
                new_name.push_str(ext);
            }
            let changed = new_name != track.file_name;
            let tp = track.path.parent().map(|p| p.join(&new_name));
            if let Some(p) = &tp {
                let key = if cfg!(windows) {
                    PathBuf::from(p.to_string_lossy().to_lowercase())
                } else {
                    p.clone()
                };
                *target_counts.entry(key).or_insert(0) += 1;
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

    Ok(resolved
        .into_iter()
        .map(|(idx, tp, mut prev)| {
            if prev.error.is_none()
                && let Some(p) = tp
            {
                let key = if cfg!(windows) {
                    PathBuf::from(p.to_string_lossy().to_lowercase())
                } else {
                    p.clone()
                };
                let case_only = tracks[idx]
                    .path
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&p.to_string_lossy());
                if target_counts.get(&key).copied().unwrap_or(0) > 1 {
                    prev.error = Some("Collision: multiple files map to the same path.".to_string());
                } else if prev.changed && p != tracks[idx].path && !case_only && p.exists() {
                    prev.error = Some("Collision: target file already exists on disk.".to_string());
                }
            }
            prev
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextTagPreview {
    pub track_id: u64,
    pub file_name: String,
    pub updates: Vec<(String, String, String)>,
    pub matched: bool,
}

/// Text file -> Tag preview. If pattern contains `%_filename%` or `%_filename_ext%`, matches lines by filename;
/// otherwise maps non-empty lines sequentially to `tracks`.
pub fn preview_text_file_to_tag(
    tracks: &[&Track],
    text_content: &str,
    pattern: &str,
) -> Result<Vec<TextTagPreview>, String> {
    let parser = GenericPatternParser::compile(pattern)?;
    let lines: Vec<&str> = text_content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    let uses_filename_key = pattern.to_ascii_lowercase().contains("%_filename");
    if uses_filename_key {
        let mut by_key: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for line in lines {
            if let Some((Some(fk), fields)) = parser.parse_line(line) {
                by_key.insert(fk.to_lowercase(), fields);
            }
        }
        return Ok(tracks
            .iter()
            .map(|tr| {
                let ext_key = tr.file_name.to_lowercase();
                let stem_key = tr
                    .path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&tr.file_name)
                    .to_lowercase();
                let matched_fields = by_key.get(&ext_key).or_else(|| by_key.get(&stem_key));
                if let Some(fields) = matched_fields {
                    let updates = fields
                        .iter()
                        .map(|(k, new_v)| (k.clone(), tr.current_tags.get_any(k), new_v.clone()))
                        .collect();
                    TextTagPreview {
                        track_id: tr.id,
                        file_name: tr.file_name.clone(),
                        updates,
                        matched: true,
                    }
                } else {
                    TextTagPreview {
                        track_id: tr.id,
                        file_name: tr.file_name.clone(),
                        updates: Vec::new(),
                        matched: false,
                    }
                }
            })
            .collect());
    }

    Ok(tracks
        .iter()
        .enumerate()
        .map(|(idx, tr)| {
            if let Some(line) = lines.get(idx)
                && let Some((_, fields)) = parser.parse_line(line)
            {
                let updates = fields
                    .into_iter()
                    .map(|(k, new_v)| {
                        let old_v = tr.current_tags.get_any(&k);
                        (k, old_v, new_v)
                    })
                    .collect();
                TextTagPreview {
                    track_id: tr.id,
                    file_name: tr.file_name.clone(),
                    updates,
                    matched: true,
                }
            } else {
                TextTagPreview {
                    track_id: tr.id,
                    file_name: tr.file_name.clone(),
                    updates: Vec::new(),
                    matched: false,
                }
            }
        })
        .collect())
}
