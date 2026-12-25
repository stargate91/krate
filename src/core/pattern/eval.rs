use std::collections::HashMap;
use std::path::{Path, PathBuf};

use regex::RegexBuilder;

use crate::core::date::{format_unix_date, parse_date_input_to_unix};
use crate::core::io::{
    compute_file_md5, compute_tag_size_breakdown, compute_tag_size_bytes, read_cover_from_disk,
};
use crate::core::model::{CoverArt, CoverEdit, TagData, Track};
use crate::core::platform::get_volume_label;

pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    let va: Vec<char> = a.chars().collect();
    let vb: Vec<char> = b.chars().collect();
    if va.is_empty() {
        return vb.len();
    }
    if vb.is_empty() {
        return va.len();
    }
    let mut prev: Vec<usize> = (0..=vb.len()).collect();
    let mut curr = vec![0usize; vb.len() + 1];
    for (i, &ca) in va.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in vb.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[vb.len()]
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePreview {
    pub track_id: u64,
    pub old_name: String,
    pub new_name: String,
    pub changed: bool,
    pub error: Option<String>,
}


#[derive(Debug, Clone, Copy)]
pub struct TemplateContext<'a> {
    pub tags: &'a TagData,
    pub track: Option<&'a Track>,
    pub counter: usize,
    pub total_files: usize,
    pub total_duration_secs: u64,
    pub total_size_bytes: u64,
    pub pad_track: bool,
    pub working_dir: Option<&'a Path>,
    pub export_target_dir: Option<&'a Path>,
    pub column_headers: Option<&'a [String]>,
    pub column_values: Option<&'a [String]>,
}

impl<'a> TemplateContext<'a> {
    pub fn from_tags(tags: &'a TagData, pad_track: bool) -> Self {
        Self {
            tags,
            track: None,
            counter: 1,
            total_files: 1,
            total_duration_secs: 0,
            total_size_bytes: 0,
            pad_track,
            working_dir: None,
            export_target_dir: None,
            column_headers: None,
            column_values: None,
        }
    }

    pub fn from_track(track: &'a Track, counter: usize, total_files: usize, pad_track: bool) -> Self {
        Self {
            tags: &track.current_tags,
            track: Some(track),
            counter,
            total_files,
            total_duration_secs: track.properties.duration_secs,
            total_size_bytes: track.file_size_bytes,
            pad_track,
            working_dir: None,
            export_target_dir: None,
            column_headers: None,
            column_values: None,
        }
    }

    pub fn with_totals(mut self, total_duration_secs: u64, total_size_bytes: u64) -> Self {
        self.total_duration_secs = total_duration_secs;
        self.total_size_bytes = total_size_bytes;
        self
    }

    pub fn with_working_dir(mut self, dir: Option<&'a Path>) -> Self {
        self.working_dir = dir;
        self
    }

    pub fn with_export_dir(mut self, dir: Option<&'a Path>) -> Self {
        self.export_target_dir = dir;
        self
    }

    pub fn with_columns(mut self, headers: &'a [String], values: &'a [String]) -> Self {
        self.column_headers = Some(headers);
        self.column_values = Some(values);
        self
    }
}

fn sanitize_segment_with(input: &str, replacement: &str) -> String {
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

#[derive(Debug, Default)]
pub struct EvalState {
    pub vars: HashMap<String, String>,
    cached_cover: Option<Option<CoverArt>>,
}

impl EvalState {
    fn cover_for_track(&mut self, tr: &Track) -> Option<&CoverArt> {
        if self.cached_cover.is_none() {
            let loaded = match &tr.cover_edit {
                CoverEdit::Modified(list) => list.first().cloned(),
                CoverEdit::Unchanged { cover_count: 0 } => None,
                CoverEdit::Unchanged { .. } => read_cover_from_disk(&tr.path).ok().flatten(),
            };
            self.cached_cover = Some(loaded);
        }
        self.cached_cover.as_ref().and_then(|o| o.as_ref())
    }
}

fn current_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn next_pseudo_rand() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut z = nanos ^ seq.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn relative_path_from(base_dir: &Path, target: &Path) -> String {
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

fn format_total_duration(secs: u64, force_hours: bool) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if force_hours || h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn format_human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn to_ansi_compat(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            'ő' | 'ö' | 'ó' => Some('o'),
            'Ő' | 'Ö' | 'Ó' => Some('O'),
            'ű' | 'ü' | 'ú' => Some('u'),
            'Ű' | 'Ü' | 'Ú' => Some('U'),
            'á' => Some('a'),
            'Á' => Some('A'),
            'é' => Some('e'),
            'É' => Some('E'),
            'í' => Some('i'),
            'Í' => Some('I'),
            '’' | '‘' => Some('\''),
            '“' | '”' => Some('"'),
            '–' | '—' => Some('-'),
            c if (c as u32) <= 0xFF => Some(c),
            _ => None,
        };
        if let Some(c) = mapped {
            out.push(c);
        }
    }
    out
}

fn resolve_token(ctx: TemplateContext<'_>, token: &str, state: &mut EvalState) -> Option<String> {
    let tags = ctx.tags;
    match token {
        "%title%" => Some(tags.title.clone()),
        "%artist%" => Some(tags.artist.clone()),
        "%album%" => Some(tags.album.clone()),
        "%albumartist%" | "%album_artist%" => Some(tags.album_artist.clone()),
        "%composer%" => Some(tags.composer.clone()),
        "%year%" => Some(tags.year.clone()),
        "%track%" => {
            let t = tags.track.trim();
            if ctx.pad_track && let Ok(n) = t.parse::<u32>() {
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
        "%_counter%" => Some(ctx.counter.to_string()),
        "%_total_files%" | "%_total%" => Some(ctx.total_files.to_string()),
        "%_path%" => ctx.track.map(|tr| tr.path.display().to_string()),
        "%_filename%" => ctx.track.map(|tr| {
            tr.path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&tr.file_name)
                .to_string()
        }),
        "%_filename_ext%" => ctx.track.map(|tr| tr.file_name.clone()),
        "%_extension%" => ctx.track.map(|tr| {
            tr.path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_string()
        }),
        "%_directory%" => ctx.track.map(|tr| {
            tr.path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string()
        }),
        "%_workingdir%" => ctx
            .working_dir
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(str::to_string)
            .or_else(|| {
                ctx.track.map(|tr| {
                    tr.path
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string()
                })
            }),
        "%_parent_directory%" => ctx.track.map(|tr| {
            tr.path
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string()
        }),
        "%_folderpath%" => ctx.track.map(|tr| {
            tr.path
                .parent()
                .map(|p| {
                    let mut s = p.display().to_string();
                    if !s.ends_with(std::path::MAIN_SEPARATOR) {
                        s.push(std::path::MAIN_SEPARATOR);
                    }
                    s
                })
                .unwrap_or_default()
        }),
        "%_workingpath%" => ctx
            .working_dir
            .map(|p| {
                let mut s = p.display().to_string();
                if !s.ends_with(std::path::MAIN_SEPARATOR) {
                    s.push(std::path::MAIN_SEPARATOR);
                }
                s
            })
            .or_else(|| {
                ctx.track.map(|tr| {
                    tr.path
                        .parent()
                        .map(|p| {
                            let mut s = p.display().to_string();
                            if !s.ends_with(std::path::MAIN_SEPARATOR) {
                                s.push(std::path::MAIN_SEPARATOR);
                            }
                            s
                        })
                        .unwrap_or_default()
                })
            }),
        "%_filename_rel%" => ctx.track.map(|tr| {
            if let Some(dir) = ctx.export_target_dir {
                relative_path_from(dir, &tr.path)
            } else {
                tr.file_name.clone()
            }
        }),
        "%_app%" => Some(format!("Krate v{}", env!("CARGO_PKG_VERSION"))),
        "%_date%" => Some(format_unix_date("%Y-%m-%d", current_unix_secs())),
        "%_datetime%" => Some(format_unix_date("%Y-%m-%d %H:%M:%S", current_unix_secs())),
        "%_mode%" => ctx.track.map(|tr| {
            tr.properties.channel_mode.clone().unwrap_or_else(|| {
                match tr.properties.channels {
                    Some(1) => "Mono".to_string(),
                    Some(2) => "Stereo".to_string(),
                    Some(n) if n > 2 => "Multichannel".to_string(),
                    _ => String::new(),
                }
            })
        }),
        "%_bitrate%" => ctx
            .track
            .map(|tr| tr.properties.bitrate_kbps.map(|b| b.to_string()).unwrap_or_default()),
        "%_samplerate%" => ctx
            .track
            .map(|tr| tr.properties.sample_rate_hz.map(|r| r.to_string()).unwrap_or_default()),
        "%_bitspersample%" => ctx
            .track
            .map(|tr| tr.properties.bit_depth.map(|d| d.to_string()).unwrap_or_default()),
        "%_channels%" => ctx
            .track
            .map(|tr| tr.properties.channels.map(|c| c.to_string()).unwrap_or_default()),
        "%_length%" => ctx.track.map(|tr| tr.properties.formatted_duration()),
        "%_length_seconds%" => ctx
            .track
            .map(|tr| tr.properties.duration_secs.to_string()),
        "%_total_time%" => Some(format_total_duration(ctx.total_duration_secs, false)),
        "%_total_time2%" => Some(format_total_duration(ctx.total_duration_secs, true)),
        "%_total_size%" => Some(format_human_size(ctx.total_size_bytes)),
        "%_total_size_raw%" => Some(ctx.total_size_bytes.to_string()),
        "%_file_size%" => ctx.track.map(|tr| tr.file_size_bytes.to_string()),
        "%_file_mod_date%" => ctx.track.map(|tr| tr.file_mod_date.clone()),
        "%_file_create_date%" => ctx.track.map(|tr| tr.file_create_date.clone()),
        "%_volume%" => ctx.track.map(|tr| get_volume_label(&tr.path)),
        "%_codec%" => ctx.track.map(|tr| tr.properties.format_name.clone()),
        "%_vbr%" => ctx.track.map(|tr| match tr.properties.is_vbr {
            Some(true) => "VBR".to_string(),
            Some(false) => "CBR".to_string(),
            None => String::new(),
        }),
        "%_tool%" => {
            let enc = tags.get_extra_joined("ENCODER");
            if !enc.is_empty() {
                Some(enc)
            } else {
                Some(tags.get_extra_joined("ENCODERSETTINGS"))
            }
        }
        "%_tag%" => ctx.track.map(|tr| tr.tag_summary.clone()),
        "%_tag_read%" => ctx.track.map(|tr| tr.tag_read.clone()),
        "%_tag_size%" => ctx
            .track
            .map(|tr| compute_tag_size_bytes(&tr.path).to_string()),
        "%_tag_size_prepended%" => ctx
            .track
            .map(|tr| compute_tag_size_breakdown(&tr.path).prepended.to_string()),
        "%_tag_size_appended%" => ctx
            .track
            .map(|tr| compute_tag_size_breakdown(&tr.path).appended.to_string()),
        "%_tag_size_padding%" => ctx
            .track
            .map(|tr| compute_tag_size_breakdown(&tr.path).padding.to_string()),
        "%_md5%" => ctx.track.map(|tr| compute_file_md5(&tr.path, false)),
        "%_md5audio%" => ctx.track.map(|tr| compute_file_md5(&tr.path, true)),
        "%_covers%" => ctx
            .track
            .map(|tr| tr.cover_edit.cover_count().to_string()),
        "%_cover_mimetype%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .map(|c| c.mime_type.clone())
                .unwrap_or_default()
        }),
        "%_cover_size%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .map(|c| c.data.len().to_string())
                .unwrap_or_default()
        }),
        "%_cover_type%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .map(|c| c.pic_type.label().to_string())
                .unwrap_or_default()
        }),
        "%_cover_width%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .and_then(|c| c.width)
                .map(|w| w.to_string())
                .unwrap_or_default()
        }),
        "%_cover_height%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .and_then(|c| c.height)
                .map(|h| h.to_string())
                .unwrap_or_default()
        }),
        "%_cover_description%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .map(|c| c.description.clone())
                .unwrap_or_default()
        }),
        "%_subsong%" => ctx.track.map(|tr| {
            tr.subsong_index
                .map(|i| i.to_string())
                .unwrap_or_default()
        }),
        "%_subsong_count%" => ctx.track.map(|tr| {
            tr.subsong_count
                .map(|c| c.to_string())
                .unwrap_or_default()
        }),
        _ => {
            let key = token.trim_matches('%').trim();
            if key.is_empty() || key.starts_with('_') {
                None
            } else {
                Some(tags.get_extra_joined(key))
            }
        }
    }
}

fn split_top_level_args(input: &str) -> Vec<&str> {
    let mut args = Vec::new();
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut in_quotes = false;
    let mut start = 0usize;
    let bytes = input.as_bytes();
    let mut idx = 0usize;

    while idx < bytes.len() {
        let ch = bytes[idx] as char;
        if ch == '\'' {
            if in_quotes {
                if idx + 1 < bytes.len() && bytes[idx + 1] == b'\'' {
                    idx += 2;
                    continue;
                }
                in_quotes = false;
            } else if input[idx + 1..].contains('\'') {
                in_quotes = true;
            }
        } else if !in_quotes {
            match ch {
                '(' => paren_depth += 1,
                ')' => paren_depth = paren_depth.saturating_sub(1),
                '[' => bracket_depth += 1,
                ']' => bracket_depth = bracket_depth.saturating_sub(1),
                ',' if paren_depth == 0 && bracket_depth == 0 => {
                    args.push(&input[start..idx]);
                    start = idx + 1;
                }
                _ => {}
            }
        }
        idx += 1;
    }
    args.push(&input[start..]);
    args
}

fn eval_arg(ctx: TemplateContext<'_>, raw: &str, pad_track: bool, state: &mut EvalState) -> String {
    let mut sub_ctx = ctx;
    sub_ctx.pad_track = pad_track;
    eval_template_with_state(sub_ctx, raw, state)
}

fn eval_caps(input: &str, extra_triggers: &str, preserve_upper: bool) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cap_next = true;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            if cap_next || (preserve_upper && ch.is_uppercase()) {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
                cap_next = false;
            } else {
                for low in ch.to_lowercase() {
                    out.push(low);
                }
            }
        } else {
            out.push(ch);
            cap_next = if extra_triggers.is_empty() {
                !matches!(ch, '\'' | '’')
            } else {
                ch.is_whitespace() || extra_triggers.contains(ch)
            };
        }
    }
    out
}

fn cmp_values(a: &str, b: &str) -> std::cmp::Ordering {
    if let (Ok(na), Ok(nb)) = (a.trim().parse::<i64>(), b.trim().parse::<i64>()) {
        na.cmp(&nb)
    } else {
        a.to_lowercase().cmp(&b.to_lowercase())
    }
}

fn eval_function(
    name: &str,
    raw_args: &str,
    ctx: TemplateContext<'_>,
    state: &mut EvalState,
) -> String {
    let args = split_top_level_args(raw_args);
    let pad = ctx.pad_track;
    match name.to_ascii_lowercase().as_str() {
        "puts" => {
            let key = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let val = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !key.is_empty() {
                state.vars.insert(key, val);
            }
            String::new()
        }
        "put" => {
            let key = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let val = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !key.is_empty() {
                state.vars.insert(key, val.clone());
            }
            val
        }
        "get" => {
            let key = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            state.vars.get(&key).cloned().unwrap_or_default()
        }
        "num" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a.trim(), false, state))
                .unwrap_or_default();
            let width = args
                .get(1)
                .and_then(|w| eval_arg(ctx, w, false, state).trim().parse::<usize>().ok())
                .unwrap_or(2)
                .clamp(1, 12);
            if let Ok(n) = val.trim().parse::<u64>() {
                format!("{n:0width$}")
            } else {
                val
            }
        }
        "pad" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let width = args
                .get(1)
                .and_then(|w| eval_arg(ctx, w, false, state).trim().parse::<usize>().ok())
                .unwrap_or(2)
                .clamp(1, 64);
            let fill = args
                .get(2)
                .map(|c| eval_arg(ctx, c, false, state))
                .and_then(|s| s.chars().next())
                .unwrap_or('0');
            let char_len = val.chars().count();
            if char_len >= width {
                val
            } else {
                let mut out = String::with_capacity(width);
                for _ in 0..(width - char_len) {
                    out.push(fill);
                }
                out.push_str(&val);
                out
            }
        }
        "lower" => args
            .first()
            .map(|a| eval_arg(ctx, a, pad, state))
            .unwrap_or_default()
            .to_lowercase(),
        "upper" => args
            .first()
            .map(|a| eval_arg(ctx, a, pad, state))
            .unwrap_or_default()
            .to_uppercase(),
        "caps" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let triggers = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            eval_caps(&val, &triggers, false)
        }
        "caps2" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let triggers = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            eval_caps(&val, &triggers, true)
        }
        "caps3" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let mut chars = val.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    let mut out: String = first.to_uppercase().collect();
                    out.push_str(&chars.as_str().to_lowercase());
                    out
                }
            }
        }
        "trim" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            match args.get(1).map(|c| eval_arg(ctx, c, false, state)) {
                Some(chars) if !chars.is_empty() => {
                    let pat: Vec<char> = chars.chars().collect();
                    val.trim_matches(pat.as_slice()).to_string()
                }
                _ => val.trim().to_string(),
            }
        }
        "trimleft" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            match args.get(1).map(|c| eval_arg(ctx, c, false, state)) {
                Some(chars) if !chars.is_empty() => {
                    let pat: Vec<char> = chars.chars().collect();
                    val.trim_start_matches(pat.as_slice()).to_string()
                }
                _ => val.trim_start().to_string(),
            }
        }
        "trimright" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            match args.get(1).map(|c| eval_arg(ctx, c, false, state)) {
                Some(chars) if !chars.is_empty() => {
                    let pat: Vec<char> = chars.chars().collect();
                    val.trim_end_matches(pat.as_slice()).to_string()
                }
                _ => val.trim_end().to_string(),
            }
        }
        "left" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            val.chars().take(n).collect()
        }
        "right" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            let total = val.chars().count();
            val.chars().skip(total.saturating_sub(n)).collect()
        }
        "cutleft" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            val.chars().skip(n).collect()
        }
        "cutright" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            let total = val.chars().count();
            val.chars().take(total.saturating_sub(n)).collect()
        }
        "mid" | "substr" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let start_1 = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(1)
                .max(1);
            if let Some(len_arg) = args.get(2) {
                let len = eval_arg(ctx, len_arg, false, state)
                    .trim()
                    .parse::<usize>()
                    .unwrap_or(0);
                val.chars().skip(start_1 - 1).take(len).collect()
            } else {
                val.chars().skip(start_1 - 1).collect()
            }
        }
        "distance" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            levenshtein_distance(&a, &b).to_string()
        }
        "fmtdate" => {
            let fmt = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let raw = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            match parse_date_input_to_unix(&raw) {
                Some(ts) => format_unix_date(&fmt, ts),
                None => raw,
            }
        }
        "rand" => {
            let max_val = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<u64>().ok())
                .filter(|&m| m > 0);
            let r = next_pseudo_rand();
            match max_val {
                Some(m) => (r % m).to_string(),
                None => (r % 100_000).to_string(),
            }
        }
        "columnnames" => {
            let prefix = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let suffix = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_else(|| "\t".to_string());
            ctx.column_headers
                .map(|cols| {
                    cols.iter()
                        .map(|c| format!("{prefix}{c}{suffix}"))
                        .collect::<String>()
                })
                .unwrap_or_default()
        }
        "columnvalues" => {
            let prefix = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let suffix = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_else(|| "\t".to_string());
            ctx.column_values
                .map(|vals| {
                    vals.iter()
                        .map(|v| format!("{prefix}{v}{suffix}"))
                        .collect::<String>()
                })
                .unwrap_or_default()
        }
        "len" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            val.chars().count().to_string()
        }
        "reverse" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            val.chars().rev().collect()
        }
        "char" => {
            let code = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<u32>().ok())
                .unwrap_or(0);
            char::from_u32(code).map(|c| c.to_string()).unwrap_or_default()
        }
        "ansi" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            to_ansi_compat(&val)
        }
        "fmtduration" => {
            let raw_val = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let num: f64 = raw_val.trim().parse::<f64>().unwrap_or(0.0).max(0.0);
            let unit = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state).trim().to_ascii_lowercase())
                .unwrap_or_else(|| "s".to_string());
            let show_hours = args
                .get(2)
                .map(|x| eval_arg(ctx, x, false, state).trim() == "1")
                .unwrap_or(false);
            let show_ms = args
                .get(3)
                .map(|x| eval_arg(ctx, x, false, state).trim() == "1")
                .unwrap_or(false);

            let total_ms = match unit.as_str() {
                "m" => (num * 60_000.0).round() as u64,
                "ms" => num.round() as u64,
                _ => (num * 1000.0).round() as u64,
            };
            let ms_part = total_ms % 1000;
            let total_secs = total_ms / 1000;
            let h = total_secs / 3600;
            let m = (total_secs % 3600) / 60;
            let s = total_secs % 60;
            let base = if show_hours || h > 0 {
                format!("{h}:{m:02}:{s:02}")
            } else {
                format!("{m}:{s:02}")
            };
            if show_ms {
                format!("{base}.{ms_part:03}")
            } else {
                base
            }
        }
        "dedup" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let sep = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let ci = args
                .get(2)
                .map(|a| eval_arg(ctx, a, false, state).trim() == "1")
                .unwrap_or(false);
            if sep.is_empty() {
                val
            } else {
                let mut seen = std::collections::HashSet::new();
                let mut kept = Vec::new();
                for part in val.split(&sep) {
                    let key = if ci {
                        part.to_lowercase()
                    } else {
                        part.to_string()
                    };
                    if seen.insert(key) {
                        kept.push(part);
                    }
                }
                kept.join(&sep)
            }
        }
        "isdigit" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if val.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "stricmp" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if a.to_lowercase() == b.to_lowercase() {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "strcmp" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if a == b {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "min" => {
            args.iter()
                .filter_map(|a| eval_arg(ctx, a, false, state).trim().parse::<i64>().ok())
                .min()
                .map(|n| n.to_string())
                .unwrap_or_default()
        }
        "max" => {
            args.iter()
                .filter_map(|a| eval_arg(ctx, a, false, state).trim().parse::<i64>().ok())
                .max()
                .map(|n| n.to_string())
                .unwrap_or_default()
        }
        "strstr" | "strchr" => {
            let hay = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let needle = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if needle.is_empty() {
                "0".to_string()
            } else if let Some(byte_idx) = hay.find(&needle) {
                (hay[..byte_idx].chars().count() + 1).to_string()
            } else {
                "0".to_string()
            }
        }
        "strrchr" => {
            let hay = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let needle = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if needle.is_empty() {
                "0".to_string()
            } else if let Some(byte_idx) = hay.rfind(&needle) {
                (hay[..byte_idx].chars().count() + 1).to_string()
            } else {
                "0".to_string()
            }
        }
        "replace" => {
            let mut val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let mut idx = 1;
            while idx + 1 < args.len() {
                let from = eval_arg(ctx, args[idx], pad, state);
                let to = eval_arg(ctx, args[idx + 1], pad, state);
                if !from.is_empty() {
                    val = val.replace(&from, &to);
                }
                idx += 2;
            }
            val
        }
        "regexp" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let pattern = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let repl = args
                .get(2)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let ci = args
                .get(3)
                .map(|a| eval_arg(ctx, a, false, state).trim() == "1")
                .unwrap_or(false);
            if pattern.is_empty() {
                return val;
            }
            match RegexBuilder::new(&pattern).case_insensitive(ci).build() {
                Ok(re) => re.replace_all(&val, repl.as_str()).into_owned(),
                Err(_) => val,
            }
        }
        "validate" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let repl = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| "_".to_string());
            sanitize_segment_with(&val, &repl)
        }
        "repeat" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0)
                .min(256);
            val.repeat(n)
        }
        "if" => {
            let cond = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !cond.trim().is_empty() {
                args.get(1)
                    .map(|a| eval_arg(ctx, a, pad, state))
                    .unwrap_or_default()
            } else {
                args.get(2)
                    .map(|a| eval_arg(ctx, a, pad, state))
                    .unwrap_or_default()
            }
        }
        "if2" => {
            let primary = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !primary.trim().is_empty() {
                primary
            } else {
                args.get(1)
                    .map(|a| eval_arg(ctx, a, pad, state))
                    .unwrap_or_default()
            }
        }
        "ifgreater" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Greater {
                args.get(2)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            } else {
                args.get(3)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            }
        }
        "iflonger" => {
            let s = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            if s.chars().count() > n {
                args.get(2)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            } else {
                args.get(3)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            }
        }
        "eql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Equal {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "neql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) != std::cmp::Ordering::Equal {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "grtr" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Greater {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "less" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Less {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "geql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) != std::cmp::Ordering::Less {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "leql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) != std::cmp::Ordering::Greater {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "odd" => {
            let n = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(0);
            if n.rem_euclid(2) != 0 {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "even" => {
            let n = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(1);
            if n.rem_euclid(2) == 0 {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "and" => {
            let ok = args
                .iter()
                .all(|a| !eval_arg(ctx, a, pad, state).trim().is_empty());
            if ok { "1".to_string() } else { String::new() }
        }
        "or" => {
            let ok = args
                .iter()
                .any(|a| !eval_arg(ctx, a, pad, state).trim().is_empty());
            if ok { "1".to_string() } else { String::new() }
        }
        "not" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if val.trim().is_empty() {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "add" => {
            let sum: i64 = args
                .iter()
                .filter_map(|a| eval_arg(ctx, a, false, state).trim().parse::<i64>().ok())
                .sum();
            sum.to_string()
        }
        "sub" => {
            let mut acc = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(0);
            for a in args.iter().skip(1) {
                let v = eval_arg(ctx, a, false, state)
                    .trim()
                    .parse::<i64>()
                    .unwrap_or(0);
                acc = acc.saturating_sub(v);
            }
            acc.to_string()
        }
        "mul" => {
            let prod: i64 = args
                .iter()
                .map(|a| {
                    eval_arg(ctx, a, false, state)
                        .trim()
                        .parse::<i64>()
                        .unwrap_or(1)
                })
                .product();
            prod.to_string()
        }
        "div" => {
            let a = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(0);
            let b = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(1);
            if b == 0 {
                "0".to_string()
            } else {
                (a / b).to_string()
            }
        }
        "mod" => {
            let a = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(0);
            let b = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(1);
            if b == 0 {
                "0".to_string()
            } else {
                (a % b).to_string()
            }
        }
        "meta" => {
            let field = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let vals = ctx.tags.get_any_values(&field);
            if let Some(idx_raw) = args.get(1)
                && let Ok(idx) = eval_arg(ctx, idx_raw, false, state).trim().parse::<usize>()
            {
                vals.get(idx).cloned().unwrap_or_default()
            } else {
                vals.join(", ")
            }
        }
        "meta_sep" => {
            let field = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let sep = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| ", ".to_string());
            ctx.tags.get_any_values(&field).join(&sep)
        }
        "list" => {
            let prefix = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let sep = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| ": ".to_string());
            let suffix = args
                .get(2)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| "\n".to_string());
            let val_limit = args
                .get(3)
                .and_then(|a| eval_arg(ctx, a, false, state).trim().parse::<usize>().ok());
            let mut out = String::new();
            for (k, v) in ctx.tags.all_entries() {
                if k.starts_with('_')
                    || matches!(
                        k.to_ascii_uppercase().as_str(),
                        "METADATA_BLOCK_PICTURE" | "APIC"
                    )
                {
                    continue;
                }
                let val = match val_limit {
                    Some(lim) if lim > 0 && v.chars().count() > lim => {
                        let mut s: String = v.chars().take(lim).collect();
                        s.push_str("...");
                        s
                    }
                    _ => v,
                };
                out.push_str(&prefix);
                out.push_str(&k);
                out.push_str(&sep);
                out.push_str(&val);
                out.push_str(&suffix);
            }
            out
        }
        _ => format!("${name}({raw_args})"),
    }
}

fn find_matching_bracket(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 1usize;
    let mut paren_depth = 0usize;
    let mut in_quotes = false;
    let mut i = 1usize;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch == '\'' {
            if in_quotes {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else if s[i + 1..].contains('\'') {
                in_quotes = true;
            }
        } else if !in_quotes {
            match ch {
                '(' => paren_depth += 1,
                ')' => paren_depth = paren_depth.saturating_sub(1),
                '[' if paren_depth == 0 => depth += 1,
                ']' if paren_depth == 0 => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn find_matching_paren(s: &str, body_start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 1usize;
    let mut in_quotes = false;
    let mut i = body_start;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch == '\'' {
            if in_quotes {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else if s[i + 1..].contains('\'') {
                in_quotes = true;
            }
        } else if !in_quotes {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn eval_with_state(ctx: TemplateContext<'_>, template: &str, state: &mut EvalState) -> (String, bool) {
    let mut result = String::with_capacity(template.len() + 32);
    let mut any_active = false;
    let mut rest = template;

    while !rest.is_empty() {
        let next_pos = rest
            .char_indices()
            .find(|&(_, c)| matches!(c, '%' | '$' | '[' | '\''))
            .map(|(idx, _)| idx);

        let Some(pos) = next_pos else {
            result.push_str(rest);
            break;
        };

        result.push_str(&rest[..pos]);
        let after = &rest[pos..];

        if let Some(after_quote) = after.strip_prefix('\'') {
            // Raw literal `'...'` (with `''` as escaped `'`). Only treat as quoted if closed.
            let mut literal = String::new();
            let mut closed_end: Option<usize> = None;
            let bytes = after_quote.as_bytes();
            let mut idx = 0usize;
            while idx < bytes.len() {
                if bytes[idx] == b'\'' {
                    if idx + 1 < bytes.len() && bytes[idx + 1] == b'\'' {
                        literal.push('\'');
                        idx += 2;
                        continue;
                    }
                    closed_end = Some(idx);
                    break;
                }
                let ch = after_quote[idx..].chars().next().unwrap();
                literal.push(ch);
                idx += ch.len_utf8();
            }
            if let Some(end_idx) = closed_end {
                if end_idx == 0 {
                    result.push('\'');
                } else {
                    result.push_str(&literal);
                }
                rest = &after_quote[end_idx + 1..];
            } else {
                result.push('\'');
                rest = after_quote;
            }
        } else if after.starts_with('[') {
            if let Some(end_idx) = find_matching_bracket(after) {
                let inner = &after[1..end_idx];
                let (sub_out, sub_active) = eval_with_state(ctx, inner, state);
                if sub_active {
                    result.push_str(&sub_out);
                    any_active = true;
                }
                rest = &after[end_idx + 1..];
            } else {
                result.push('[');
                rest = &after[1..];
            }
        } else if let Some(after_pct) = after.strip_prefix('%') {
            // Support Mp3tag positional tokens %1..%9 (without closing '%', e.g. Filename -> Filename)
            if matches!(after_pct.as_bytes().first(), Some(b'1'..=b'9'))
                && !matches!(after_pct.as_bytes().get(1), Some(b'0'..=b'9' | b'%'))
            {
                let key = &after_pct[..1];
                let val = ctx.tags.get_extra_joined(key);
                if !val.is_empty() {
                    any_active = true;
                    result.push_str(&val);
                    rest = &after_pct[1..];
                    continue;
                }
                // Only treat as empty placeholder if key actually came from positional capture or is inside [...]?
                // Even if absent in temp_tags, in Mp3tag %1..%9 resolves to "" so [ %3 ] hides cleanly!
                if ctx.tags.extra.keys().next().is_none()
                    || (1..=9).any(|d| ctx.tags.extra.contains_key(&d.to_string()))
                {
                    rest = &after_pct[1..];
                    continue;
                }
            }
            if let Some(end_rel) = after_pct.find('%') {
                let inner = &after_pct[..end_rel];
                if !inner.is_empty()
                    && !inner.contains(['\n', '\r', '$', '[', ']'])
                {
                    let token = &after[..end_rel + 2];
                    if let Some(val) = resolve_token(ctx, &token.to_ascii_lowercase(), state) {
                        if !val.is_empty() {
                            any_active = true;
                        }
                        result.push_str(&val);
                        rest = &after_pct[end_rel + 1..];
                        continue;
                    }
                }
            }
            result.push('%');
            rest = after_pct;
        } else {
            // Starts with '$'
            if let Some(open_paren) = after[1..].find('(') {
                let fn_name = &after[1..1 + open_paren];
                if !fn_name.is_empty()
                    && fn_name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    let body_start = 1 + open_paren + 1;
                    if let Some(end_idx) = find_matching_paren(after, body_start) {
                        let raw_args = &after[body_start..end_idx];
                        let val = eval_function(fn_name, raw_args, ctx, state);
                        if !val.is_empty() {
                            any_active = true;
                        }
                        result.push_str(&val);
                        rest = &after[end_idx + 1..];
                        continue;
                    }
                }
            }
            result.push('$');
            rest = &after[1..];
        }
    }

    (result, any_active)
}

pub fn eval_template_with_state(
    ctx: TemplateContext<'_>,
    template: &str,
    state: &mut EvalState,
) -> String {
    eval_with_state(ctx, template, state).0
}

pub fn eval_template_ctx(ctx: TemplateContext<'_>, template: &str) -> String {
    let mut state = EvalState::default();
    eval_with_state(ctx, template, &mut state).0
}

/// Evaluates a format string using only TagData (backwards-compatible helper).
pub fn format_tag_template(tags: &TagData, template: &str, pad_track: bool) -> String {
    eval_template_ctx(TemplateContext::from_tags(tags, pad_track), template)
}

/// Evaluates a format string with full track properties, path info, and batch counter.
pub fn format_track_template(
    track: &Track,
    counter: usize,
    total_files: usize,
    template: &str,
    pad_track: bool,
) -> String {
    eval_template_ctx(
        TemplateContext::from_track(track, counter, total_files, pad_track),
        template,
    )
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
    } else if trimmed_pattern.starts_with('/') {
        ("/".to_string(), &trimmed_pattern[1..])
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
    preview_tag_to_filename_with_rules(tracks, pattern, pad_track, &[])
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
