use std::path::Path;

use crate::core::model::Track;
use crate::core::pattern::{
    EvalState, TemplateContext, eval_template_ctx, eval_template_with_state,
};
use crate::core::settings::{ColumnDef, ColumnId};
use crate::core::text_util::cmp_natural_ci;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportEncoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
}

#[derive(Debug, Clone)]
pub struct ExportOutput {
    pub content: String,
    pub suggested_filename: Option<String>,
    pub encoding: ExportEncoding,
}

impl ExportOutput {
    pub fn to_bytes(&self) -> Vec<u8> {
        match self.encoding {
            ExportEncoding::Utf8 => self.content.as_bytes().to_vec(),
            ExportEncoding::Utf8Bom => {
                let mut out = vec![0xEF, 0xBB, 0xBF];
                out.extend_from_slice(self.content.as_bytes());
                out
            }
            ExportEncoding::Utf16Le => {
                let mut out = vec![0xFF, 0xFE];
                for u in self.content.encode_utf16() {
                    out.extend_from_slice(&u.to_le_bytes());
                }
                out
            }
        }
    }
}

fn find_ci(haystack: &str, needle_lower: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle_lower.as_bytes();
    if n.is_empty() {
        return Some(0);
    }
    if n.len() > h.len() {
        return None;
    }
    h.windows(n.len())
        .position(|win| win.iter().zip(n).all(|(&a, &b)| a.to_ascii_lowercase() == b))
}

fn find_matching_loop_end(body: &str) -> Option<(usize, usize)> {
    let mut pos = 0usize;
    let mut depth = 1usize;
    while pos < body.len() {
        let next_start = find_ci(&body[pos..], "$loop(").map(|p| pos + p);
        let next_end = find_ci(&body[pos..], "$loopend()").map(|p| pos + p);
        match (next_start, next_end) {
            (Some(s), Some(e)) if s < e => {
                depth += 1;
                pos = s + "$loop(".len();
            }
            (_, Some(e)) => {
                depth -= 1;
                if depth == 0 {
                    return Some((e, e + "$loopend()".len()));
                }
                pos = e + "$loopend()".len();
            }
            _ => return None,
        }
    }
    None
}

fn split_loop_args(raw: &str) -> (&str, Option<usize>) {
    let mut depth = 0usize;
    for (idx, ch) in raw.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                let key_expr = raw[..idx].trim();
                let lim_raw = raw[idx + 1..].trim();
                let limit = if lim_raw.is_empty() {
                    None
                } else {
                    match lim_raw.parse::<usize>() {
                        Ok(n) => Some(n),
                        Err(e) => {
                            tracing::warn!(limit = %lim_raw, error = %e, "Invalid numeric $loop() limit; running unlimited");
                            None
                        }
                    }
                };
                return (key_expr, limit);
            }
            _ => {}
        }
    }
    (raw.trim(), None)
}

pub fn strip_filename_directive(script: &str) -> (String, Option<String>, ExportEncoding) {
    let lower = script.to_ascii_lowercase();
    let Some(start) = lower.find("$filename(") else {
        return (script.to_string(), None, ExportEncoding::Utf8);
    };
    let args_start = start + "$filename(".len();
    let Some(rel_end) = script[args_start..].find(')') else {
        tracing::warn!("Unclosed $filename(...) directive in export script");
        return (script.to_string(), None, ExportEncoding::Utf8);
    };
    let args_end = args_start + rel_end;
    let raw_args = &script[args_start..args_end];
    let mut parts = raw_args.splitn(2, ',').map(str::trim);
    let fname = parts.next().filter(|s| !s.is_empty()).map(str::to_string);
    let enc_raw = parts.next().unwrap_or("");
    let enc = match enc_raw.to_ascii_lowercase().as_str() {
        "" | "utf-8" | "utf8" => ExportEncoding::Utf8,
        "utf-16" | "utf16" => ExportEncoding::Utf16Le,
        "utf-8-bom" | "utf8bom" => ExportEncoding::Utf8Bom,
        other => {
            tracing::warn!(encoding = %other, "Unrecognized $filename() encoding; defaulting to UTF-8");
            ExportEncoding::Utf8
        }
    };
    let mut cleaned = String::with_capacity(script.len());
    cleaned.push_str(&script[..start]);
    let after = &script[args_end + 1..];
    let after_trimmed = after.strip_prefix("\r\n").or_else(|| after.strip_prefix('\n')).unwrap_or(after);
    cleaned.push_str(after_trimmed);
    (cleaned, fname, enc)
}

#[derive(Debug, Clone, Default)]
pub struct ExportRenderContext<'a> {
    pub working_dir: Option<&'a Path>,
    pub export_target_dir: Option<&'a Path>,
    pub column_headers: Vec<String>,
    pub column_patterns: Vec<String>,
}

impl<'a> ExportRenderContext<'a> {
    pub fn from_visible_columns(working_dir: Option<&'a Path>, columns: &[ColumnDef]) -> Self {
        let visible: Vec<&ColumnDef> = columns
            .iter()
            .filter(|c| c.visible && c.builtin_id != Some(ColumnId::Dirty))
            .collect();
        Self {
            working_dir,
            export_target_dir: working_dir,
            column_headers: visible.iter().map(|c| c.name.clone()).collect(),
            column_patterns: visible.iter().map(|c| c.value_pattern.clone()).collect(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn eval_export_for_track(
    tr: &Track,
    idx_1: usize,
    total_files: usize,
    total_secs: u64,
    total_bytes: u64,
    tpl: &str,
    state: &mut EvalState,
    ectx: &ExportRenderContext<'_>,
) -> String {
    let needs_cols = !ectx.column_headers.is_empty()
        && (find_ci(tpl, "columnvalues").is_some() || find_ci(tpl, "columnnames").is_some());
    let col_vals: Vec<String> = if needs_cols {
        ectx.column_patterns
            .iter()
            .map(|pat| {
                let c = TemplateContext::from_track(tr, idx_1, total_files, false)
                    .with_totals(total_secs, total_bytes)
                    .with_working_dir(ectx.working_dir)
                    .with_export_dir(ectx.export_target_dir);
                eval_template_ctx(c, pat)
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut ctx = TemplateContext::from_track(tr, idx_1, total_files, true)
        .with_totals(total_secs, total_bytes)
        .with_working_dir(ectx.working_dir)
        .with_export_dir(ectx.export_target_dir);
    if needs_cols {
        ctx = ctx.with_columns(&ectx.column_headers, &col_vals);
    }
    eval_template_with_state(ctx, tpl, state)
}

fn render_loop_block_ctx(
    tracks: &[&Track],
    template: &str,
    state: &mut EvalState,
    ectx: &ExportRenderContext<'_>,
) -> String {
    let mut out = String::new();
    let mut rest = template;
    let total_secs: u64 = tracks.iter().map(|t| t.properties.duration_secs).sum();
    let total_bytes: u64 = tracks.iter().map(|t| t.file_size_bytes).sum();

    while !rest.is_empty() {
        let Some(loop_pos) = find_ci(rest, "$loop(") else {
            if let Some(first) = tracks.first() {
                out.push_str(&eval_export_for_track(
                    first,
                    1,
                    tracks.len().max(1),
                    total_secs,
                    total_bytes,
                    rest,
                    state,
                    ectx,
                ));
            } else {
                out.push_str(rest);
            }
            break;
        };

        let prefix = &rest[..loop_pos];
        if !prefix.is_empty() {
            if let Some(first) = tracks.first() {
                out.push_str(&eval_export_for_track(
                    first,
                    1,
                    tracks.len().max(1),
                    total_secs,
                    total_bytes,
                    prefix,
                    state,
                    ectx,
                ));
            } else {
                out.push_str(prefix);
            }
        }

        let header_start = loop_pos + "$loop(".len();
        let mut h_depth = 1usize;
        let mut header_end_rel = None;
        for (i, ch) in rest[header_start..].char_indices() {
            match ch {
                '(' => h_depth += 1,
                ')' => {
                    h_depth -= 1;
                    if h_depth == 0 {
                        header_end_rel = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(header_end_rel) = header_end_rel else {
            tracing::warn!("Unclosed $loop( header in export script");
            out.push_str(&rest[loop_pos..]);
            break;
        };
        let header_end = header_start + header_end_rel;
        let header_args = &rest[header_start..header_end];
        let after_header = &rest[header_end + 1..];

        let Some((body_end, after_end)) = find_matching_loop_end(after_header) else {
            tracing::warn!(header = %header_args, "Missing matching $loopend() in export script");
            out.push_str(&rest[loop_pos..]);
            break;
        };

        let body = &after_header[..body_end];
        rest = &after_header[after_end..];

        if tracks.is_empty() {
            continue;
        }

        let (key_expr, limit) = split_loop_args(header_args);
        let mut keyed: Vec<(String, usize, &Track)> = tracks
            .iter()
            .enumerate()
            .map(|(i, &tr)| {
                let ctx = TemplateContext::from_track(tr, i + 1, tracks.len(), true)
                    .with_working_dir(ectx.working_dir)
                    .with_export_dir(ectx.export_target_dir);
                let k = eval_template_with_state(ctx, key_expr, state);
                (k, i, tr)
            })
            .collect();
        keyed.sort_by(|a, b| cmp_natural_ci(&a.0, &b.0).then_with(|| a.1.cmp(&b.1)));

        let has_nested_loop = find_ci(body, "$loop(").is_some();
        if has_nested_loop || limit.is_some() {
            let mut groups: Vec<Vec<&Track>> = Vec::new();
            let mut prev_key: Option<String> = None;
            for (k, _, tr) in keyed {
                let kl = k.to_ascii_lowercase();
                if prev_key.as_ref() == Some(&kl) {
                    if let Some(last) = groups.last_mut() {
                        last.push(tr);
                    }
                } else {
                    prev_key = Some(kl);
                    groups.push(vec![tr]);
                }
            }
            for grp in groups {
                let slice: Vec<&Track> = if let Some(lim) = limit {
                    grp.into_iter().take(lim.max(1)).collect()
                } else {
                    grp
                };
                if has_nested_loop {
                    out.push_str(&render_loop_block_ctx(&slice, body, state, ectx));
                } else {
                    let grp_len = slice.len().max(1);
                    let grp_secs: u64 = slice.iter().map(|t| t.properties.duration_secs).sum();
                    let grp_bytes: u64 = slice.iter().map(|t| t.file_size_bytes).sum();
                    for (idx, &tr) in slice.iter().enumerate() {
                        out.push_str(&eval_export_for_track(
                            tr,
                            idx + 1,
                            grp_len,
                            grp_secs,
                            grp_bytes,
                            body,
                            state,
                            ectx,
                        ));
                    }
                }
            }
        } else {
            let total_sorted = keyed.len().max(1);
            for (idx, (_, _, tr)) in keyed.into_iter().enumerate() {
                out.push_str(&eval_export_for_track(
                    tr,
                    idx + 1,
                    total_sorted,
                    total_secs,
                    total_bytes,
                    body,
                    state,
                    ectx,
                ));
            }
        }
    }

    out
}

pub fn render_export_script_with_context(
    tracks: &[&Track],
    script: &str,
    ectx: &ExportRenderContext<'_>,
) -> ExportOutput {
    let (cleaned, suggested_filename, encoding) = strip_filename_directive(script);
    let mut state = EvalState::default();
    let content = render_loop_block_ctx(tracks, &cleaned, &mut state, ectx);
    ExportOutput {
        content,
        suggested_filename,
        encoding,
    }
}

pub fn render_export_script(tracks: &[&Track], script: &str) -> ExportOutput {
    render_export_script_with_context(tracks, script, &ExportRenderContext::default())
}
