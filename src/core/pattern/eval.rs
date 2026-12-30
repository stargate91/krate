use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::functions::eval_function_args;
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

impl EvalState {
    pub fn set_cached_cover(&mut self, cover: Option<CoverArt>) {
        self.cached_cover = Some(cover);
    }

    pub fn reset(&mut self) {
        self.vars.clear();
        self.cached_cover = None;
    }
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

pub(super) trait TemplateArg {
    fn eval_with(&self, ctx: TemplateContext<'_>, pad_track: bool, state: &mut EvalState) -> String;
}

impl TemplateArg for CompiledTemplate {
    fn eval_with(&self, ctx: TemplateContext<'_>, pad_track: bool, state: &mut EvalState) -> String {
        let mut sub_ctx = ctx;
        sub_ctx.pad_track = pad_track;
        self.eval(sub_ctx, state).0
    }
}

#[derive(Debug, Clone)]
enum TemplateNode {
    Literal(String),
    Optional(CompiledTemplate),
    Token { lower: String, orig: String },
    Positional {
        digit_key: String,
        fallback_token: Option<String>,
        fallback_tail: Option<CompiledTemplate>,
    },
    Func {
        orig_name: String,
        name_lower: String,
        raw_args: String,
        args: Vec<CompiledTemplate>,
    },
}

#[derive(Debug, Clone)]
pub struct CompiledTemplate {
    nodes: Vec<TemplateNode>,
    cap_hint: usize,
}

impl CompiledTemplate {
    pub fn compile(template: &str) -> Self {
        let mut nodes = Vec::new();
        let mut rest = template;
        let mut literal_buf = String::new();

        let flush_lit = |buf: &mut String, out: &mut Vec<TemplateNode>| {
            if !buf.is_empty() {
                out.push(TemplateNode::Literal(std::mem::take(buf)));
            }
        };

        while !rest.is_empty() {
            let next_pos = rest
                .as_bytes()
                .iter()
                .position(|&b| matches!(b, b'%' | b'$' | b'[' | b'\''));
            let Some(pos) = next_pos else {
                literal_buf.push_str(rest);
                break;
            };
            literal_buf.push_str(&rest[..pos]);
            let after = &rest[pos..];

            if let Some(after_quote) = after.strip_prefix('\'') {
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
                        literal_buf.push('\'');
                    } else {
                        literal_buf.push_str(&literal);
                    }
                    rest = &after_quote[end_idx + 1..];
                } else {
                    literal_buf.push('\'');
                    rest = after_quote;
                }
            } else if let Some(after_bracket) = after.strip_prefix('[') {
                if let Some(end_idx) = find_matching_bracket(after) {
                    flush_lit(&mut literal_buf, &mut nodes);
                    let inner = &after[1..end_idx];
                    nodes.push(TemplateNode::Optional(CompiledTemplate::compile(inner)));
                    rest = &after[end_idx + 1..];
                } else {
                    literal_buf.push('[');
                    rest = after_bracket;
                }
            } else if let Some(after_pct) = after.strip_prefix('%') {
                if matches!(after_pct.as_bytes().first(), Some(b'1'..=b'9'))
                    && !matches!(after_pct.as_bytes().get(1), Some(b'0'..=b'9' | b'%'))
                {
                    let digit_key = after_pct[..1].to_string();
                    let fallback_token = after_pct.find('%').and_then(|end_rel| {
                        let inner = &after_pct[..end_rel];
                        if !inner.is_empty() && !inner.contains(['\n', '\r', '$', '[', ']']) {
                            Some(after[..end_rel + 2].to_ascii_lowercase())
                        } else {
                            None
                        }
                    });
                    let fallback_tail = fallback_token.as_ref().map(|tok| {
                        let consumed = tok.len() - 1;
                        CompiledTemplate::compile(&after_pct[consumed..])
                    });
                    flush_lit(&mut literal_buf, &mut nodes);
                    nodes.push(TemplateNode::Positional {
                        digit_key,
                        fallback_token,
                        fallback_tail,
                    });
                    rest = &after_pct[1..];
                    continue;
                }
                if let Some(end_rel) = after_pct.find('%') {
                    let inner = &after_pct[..end_rel];
                    if !inner.is_empty() && !inner.contains(['\n', '\r', '$', '[', ']']) {
                        let tok_lower = after[..end_rel + 2].to_ascii_lowercase();
                        if tok_lower == "%title%"
                            || !tok_lower.trim_matches('%').trim().starts_with('_')
                            || matches!(
                                tok_lower.as_str(),
                                "%_counter%" | "%_total_files%" | "%_total%" | "%_path%" | "%_filename%"
                                    | "%_filename_ext%" | "%_extension%" | "%_directory%" | "%_workingdir%"
                                    | "%_parent_directory%" | "%_folderpath%" | "%_workingpath%"
                                    | "%_filename_rel%" | "%_app%" | "%_date%" | "%_datetime%" | "%_mode%"
                                    | "%_bitrate%" | "%_samplerate%" | "%_bitspersample%" | "%_channels%"
                                    | "%_length%" | "%_length_seconds%" | "%_total_time%" | "%_total_time2%"
                                    | "%_total_size%" | "%_total_size_raw%" | "%_file_size%"
                                    | "%_file_size_bytes%" | "%_file_size_kb%" | "%_file_size_mb%"
                                    | "%_file_mod_date%" | "%_file_mod_datetime%"
                                    | "%_file_mod_datetime_raw%" | "%_file_create_date%"
                                    | "%_file_create_datetime%" | "%_file_create_datetime_raw%"
                                    | "%_id3v2_character_encoding%" | "%_id3v2_unknown_frames%"
                                    | "%_video_height%" | "%_video_width%" | "%_video_bitrate%"
                                    | "%_volume%" | "%_codec%"
                                    | "%_vbr%" | "%_tool%" | "%_tag%" | "%_tag_read%" | "%_tag_size%"
                                    | "%_tag_size_prepended%" | "%_tag_size_appended%"
                                    | "%_tag_size_padding%" | "%_md5%" | "%_md5audio%" | "%_covers%"
                                    | "%_cover_mimetype%" | "%_cover_size%" | "%_cover_type%"
                                    | "%_cover_width%" | "%_cover_height%" | "%_cover_description%"
                                    | "%_subsong%" | "%_subsong_count%"
                            )
                        {
                            flush_lit(&mut literal_buf, &mut nodes);
                            nodes.push(TemplateNode::Token {
                                lower: tok_lower,
                                orig: after[..end_rel + 2].to_string(),
                            });
                            rest = &after_pct[end_rel + 1..];
                            continue;
                        }
                    }
                }
                literal_buf.push('%');
                rest = after_pct;
            } else {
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
                            let args = split_top_level_args(raw_args)
                                .into_iter()
                                .map(CompiledTemplate::compile)
                                .collect();
                            flush_lit(&mut literal_buf, &mut nodes);
                            nodes.push(TemplateNode::Func {
                                orig_name: fn_name.to_string(),
                                name_lower: fn_name.to_ascii_lowercase(),
                                raw_args: raw_args.to_string(),
                                args,
                            });
                            rest = &after[end_idx + 1..];
                            continue;
                        }
                    }
                }
                literal_buf.push('$');
                rest = &after[1..];
            }
        }
        flush_lit(&mut literal_buf, &mut nodes);
        Self {
            nodes,
            cap_hint: template.len() + 32,
        }
    }

    fn eval(&self, ctx: TemplateContext<'_>, state: &mut EvalState) -> (String, bool) {
        if self.nodes.len() == 1
            && let TemplateNode::Token { lower, orig } = &self.nodes[0]
        {
            return match resolve_token(ctx, lower, state) {
                Some(val) => {
                    let active = !val.is_empty();
                    (val.into_owned(), active)
                }
                None => (orig.clone(), false),
            };
        }

        let mut result = String::with_capacity(self.cap_hint);
        let mut any_active = false;

        for node in &self.nodes {
            match node {
                TemplateNode::Literal(lit) => result.push_str(lit),
                TemplateNode::Optional(sub) => {
                    let (sub_out, sub_active) = sub.eval(ctx, state);
                    if sub_active {
                        result.push_str(&sub_out);
                        any_active = true;
                    }
                }
                TemplateNode::Token { lower, orig } => {
                    if let Some(val) = resolve_token(ctx, lower, state) {
                        if !val.is_empty() {
                            any_active = true;
                        }
                        result.push_str(&val);
                    } else {
                        result.push_str(orig);
                    }
                }
                TemplateNode::Positional {
                    digit_key,
                    fallback_token,
                    fallback_tail,
                } => {
                    let val = ctx.tags.get_extra_joined(digit_key);
                    if !val.is_empty() {
                        any_active = true;
                        result.push_str(&val);
                    } else if ctx.tags.extra.keys().next().is_none()
                        || (1..=9).any(|d| ctx.tags.extra.contains_key(&d.to_string()))
                    {
                        // Positional slot was empty and extra has digit keys (or no extra keys)
                    } else if let Some(tok_lower) = fallback_token
                        && let Some(tok_val) = resolve_token(ctx, tok_lower, state)
                    {
                        if !tok_val.is_empty() {
                            any_active = true;
                        }
                        result.push_str(&tok_val);
                        if let Some(tail) = fallback_tail {
                            let (tail_out, tail_active) = tail.eval(ctx, state);
                            result.push_str(&tail_out);
                            any_active |= tail_active;
                        }
                        return (result, any_active);
                    } else {
                        result.push('%');
                        result.push_str(digit_key);
                    }
                }
                TemplateNode::Func {
                    orig_name,
                    name_lower,
                    raw_args,
                    args,
                } => {
                    let val =
                        eval_function_args(name_lower, orig_name, raw_args, args, ctx, state);
                    if !val.is_empty() {
                        any_active = true;
                    }
                    result.push_str(&val);
                }
            }
        }

        (result, any_active)
    }
}

thread_local! {
    static TEMPLATE_CACHE: RefCell<HashMap<String, Arc<CompiledTemplate>>> =
        RefCell::new(HashMap::new());
}

pub(super) fn compile_cached_template(template: &str) -> Arc<CompiledTemplate> {
    TEMPLATE_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(hit) = map.get(template) {
            return Arc::clone(hit);
        }
        if map.len() > 128 {
            map.clear();
        }
        let compiled = Arc::new(CompiledTemplate::compile(template));
        map.insert(template.to_string(), Arc::clone(&compiled));
        compiled
    })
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

pub fn eval_template_with_state(
    ctx: TemplateContext<'_>,
    template: &str,
    state: &mut EvalState,
) -> String {
    let compiled = compile_cached_template(template);
    compiled.eval(ctx, state).0
}

pub fn eval_track_template_reusing(
    compiled: &CompiledTemplate,
    track: &Track,
    counter: usize,
    total_files: usize,
    pad_track: bool,
    state: &mut EvalState,
) -> String {
    state.reset();
    compiled
        .eval(
            TemplateContext::from_track(track, counter, total_files, pad_track),
            state,
        )
        .0
}

pub fn compile_cached(template: &str) -> Arc<CompiledTemplate> {
    compile_cached_template(template)
}

pub fn eval_template_ctx(ctx: TemplateContext<'_>, template: &str) -> String {
    let mut state = EvalState::default();
    let compiled = compile_cached_template(template);
    compiled.eval(ctx, &mut state).0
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
