use std::path::{Path, PathBuf};

use crate::core::model::Track;
use crate::core::pattern::{
    EvalState, TemplateContext, eval_template_ctx, eval_template_with_state, format_track_template,
};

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

pub fn cmp_natural_ci(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ia = a.chars().peekable();
    let mut ib = b.chars().peekable();
    loop {
        match (ia.peek().copied(), ib.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(ca), Some(cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(&c) = ia.peek() {
                    if c.is_ascii_digit() {
                        na.push(c);
                        ia.next();
                    } else {
                        break;
                    }
                }
                let mut nb = String::new();
                while let Some(&c) = ib.peek() {
                    if c.is_ascii_digit() {
                        nb.push(c);
                        ib.next();
                    } else {
                        break;
                    }
                }
                let va = na.trim_start_matches('0');
                let vb = nb.trim_start_matches('0');
                let ord = va.len().cmp(&vb.len()).then_with(|| va.cmp(vb)).then_with(|| na.len().cmp(&nb.len()));
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            (Some(ca), Some(cb)) => {
                ia.next();
                ib.next();
                let ord = ca.to_lowercase().cmp(cb.to_lowercase());
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

fn find_ci(haystack: &str, needle_lower: &str) -> Option<usize> {
    let lower = haystack.to_ascii_lowercase();
    lower.find(needle_lower)
}

fn find_matching_loop_end(body: &str) -> Option<(usize, usize)> {
    let lower = body.to_ascii_lowercase();
    let mut pos = 0usize;
    let mut depth = 1usize;
    while pos < lower.len() {
        let next_start = lower[pos..].find("$loop(").map(|p| pos + p);
        let next_end = lower[pos..].find("$loopend()").map(|p| pos + p);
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
                let limit = raw[idx + 1..].trim().parse::<usize>().ok();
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
        return (script.to_string(), None, ExportEncoding::Utf8);
    };
    let args_end = args_start + rel_end;
    let raw_args = &script[args_start..args_end];
    let mut parts = raw_args.splitn(2, ',').map(str::trim);
    let fname = parts.next().filter(|s| !s.is_empty()).map(str::to_string);
    let enc = match parts
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "utf-16" | "utf16" => ExportEncoding::Utf16Le,
        "utf-8-bom" | "utf8bom" => ExportEncoding::Utf8Bom,
        _ => ExportEncoding::Utf8,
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
    let col_vals: Vec<String> = ectx
        .column_patterns
        .iter()
        .map(|pat| {
            let c = TemplateContext::from_track(tr, idx_1, total_files, false)
                .with_totals(total_secs, total_bytes)
                .with_working_dir(ectx.working_dir)
                .with_export_dir(ectx.export_target_dir);
            eval_template_ctx(c, pat)
        })
        .collect();
    let mut ctx = TemplateContext::from_track(tr, idx_1, total_files, true)
        .with_totals(total_secs, total_bytes)
        .with_working_dir(ectx.working_dir)
        .with_export_dir(ectx.export_target_dir);
    if !ectx.column_headers.is_empty() {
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
            out.push_str(&rest[loop_pos..]);
            break;
        };
        let header_end = header_start + header_end_rel;
        let header_args = &rest[header_start..header_end];
        let after_header = &rest[header_end + 1..];

        let Some((body_end, after_end)) = find_matching_loop_end(after_header) else {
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

pub fn export_script_presets() -> &'static [(&'static str, &'static str)] {
    &[
        (
            "Markdown Album Catalog",
            "$filename(catalog.md,utf-8)\n# Music Catalog (%_total_files% tracks)\n\n\
            $loop(%albumartist%)\n## $if2(%albumartist%,%artist%)\n\
            $loop(%album%)\n### %album%[ (%year%)]\n\
            $loop(%track%)- %track%. %title% (%_length%)\n$loopend()\n\
            $loopend()\n$loopend()",
        ),
        (
            "Unique Artists Summary",
            "$filename(artists.txt,utf-8)\n$loop(%artist%,1)%artist%\n$loopend()",
        ),
        (
            "Simple Tab-Separated",
            "%track%\t%artist%\t%album%\t%title%\t%_length%\n",
        ),
    ]
}


pub fn default_export_configs_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("krate").join("export")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".config").join("krate").join("export")
    } else {
        PathBuf::from("export")
    }
}

pub fn load_export_templates(dir_override: Option<&Path>) -> Vec<(String, String)> {
    let dir = dir_override
        .map(Path::to_path_buf)
        .unwrap_or_else(default_export_configs_dir);
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let is_tpl = p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("mte") || e.eq_ignore_ascii_case("txt"));
            if is_tpl
                && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                && let Ok(text) = std::fs::read_to_string(&p)
            {
                out.push((stem.to_string(), text));
            }
        }
    }
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    out
}

pub fn export_metadata_partitioned(
    tracks: &[&Track],
    script: &str,
    per_file_expr: &str,
    append: bool,
) -> Result<Vec<(PathBuf, usize)>, String> {
    export_metadata_with_options(tracks, script, per_file_expr, append, false)
}

pub fn export_metadata_with_options(
    tracks: &[&Track],
    script: &str,
    per_file_expr: &str,
    append: bool,
    one_file_per_dir: bool,
) -> Result<Vec<(PathBuf, usize)>, String> {
    if tracks.is_empty() {
        return Err("No tracks provided.".to_string());
    }
    let expr = per_file_expr.trim();
    if expr.is_empty() {
        return Err("Output path template cannot be empty.".to_string());
    }
    let total = tracks.len().max(1);
    let mut groups: std::collections::BTreeMap<PathBuf, Vec<&Track>> =
        std::collections::BTreeMap::new();

    for (idx, &tr) in tracks.iter().enumerate() {
        let evaluated = format_track_template(tr, idx + 1, total, expr, true);
        let p = Path::new(evaluated.trim());
        let mut target = if one_file_per_dir {
            let file_name = p
                .file_name()
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| std::ffi::OsStr::new("export.txt"));
            if let Some(parent) = tr.path.parent() {
                parent.join(file_name)
            } else if p.is_absolute() {
                p.to_path_buf()
            } else {
                continue;
            }
        } else if p.is_absolute() {
            p.to_path_buf()
        } else if let Some(parent) = tr.path.parent() {
            parent.join(p)
        } else {
            continue;
        };
        if target.is_dir() || evaluated.ends_with('/') || evaluated.ends_with('\\') {
            target = target.join("export.txt");
        }
        groups.entry(target).or_default().push(tr);
    }

    let mut written = Vec::new();
    for (out_path, grp) in groups {
        if let Some(parent) = out_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let output = render_export_script_with_context(
            &grp,
            script,
            &ExportRenderContext {
                working_dir: None,
                export_target_dir: out_path.parent(),
                column_headers: Vec::new(),
                column_patterns: Vec::new(),
            },
        );
        let final_path = if let Some(suggested) = &output.suggested_filename {
            let sp = Path::new(suggested);
            if sp.is_absolute() {
                sp.to_path_buf()
            } else if out_path.file_name().is_some() && !per_file_expr.contains('.') {
                out_path.with_file_name(suggested)
            } else {
                out_path
            }
        } else {
            out_path
        };

        if append && final_path.exists() {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&final_path)
                .map_err(|e| format!("Failed to append '{}': {e}", final_path.display()))?;
            f.write_all(output.content.as_bytes())
                .map_err(|e| format!("Failed to write '{}': {e}", final_path.display()))?;
        } else {
            std::fs::write(&final_path, output.to_bytes())
                .map_err(|e| format!("Failed to write '{}': {e}", final_path.display()))?;
        }
        written.push((final_path, grp.len()));
    }
    Ok(written)
}
