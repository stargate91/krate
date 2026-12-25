use std::collections::HashMap;
use std::path::Path;

use super::functions::eval_function;
use super::tokens::resolve_token;
use crate::core::model::{CoverArt, TagData, Track};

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

#[derive(Debug, Default)]
pub struct EvalState {
    pub vars: HashMap<String, String>,
    pub(super) cached_cover: Option<Option<CoverArt>>,
}

pub(super) fn split_top_level_args(input: &str) -> Vec<&str> {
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

pub(super) fn eval_arg(
    ctx: TemplateContext<'_>,
    raw: &str,
    pad_track: bool,
    state: &mut EvalState,
) -> String {
    let mut sub_ctx = ctx;
    sub_ctx.pad_track = pad_track;
    eval_template_with_state(sub_ctx, raw, state)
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

fn eval_with_state(
    ctx: TemplateContext<'_>,
    template: &str,
    state: &mut EvalState,
) -> (String, bool) {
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
        } else if let Some(after_bracket) = after.strip_prefix('[') {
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
                rest = after_bracket;
            }
        } else if let Some(after_pct) = after.strip_prefix('%') {
            // Support Mp3tag positional tokens %1..%9 (without closing '%')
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
                if ctx.tags.extra.keys().next().is_none()
                    || (1..=9).any(|d| ctx.tags.extra.contains_key(&d.to_string()))
                {
                    rest = &after_pct[1..];
                    continue;
                }
            }
            if let Some(end_rel) = after_pct.find('%') {
                let inner = &after_pct[..end_rel];
                if !inner.is_empty() && !inner.contains(['\n', '\r', '$', '[', ']']) {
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
