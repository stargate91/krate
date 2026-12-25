use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::model::Track;
use crate::core::pattern::{
    EvalState, TemplateContext, eval_template_ctx, eval_template_with_state, format_track_template,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlaylistFormat {
    #[default]
    M3u8,
    M3u,
    Pls,
}

impl PlaylistFormat {
    pub fn ext(self) -> &'static str {
        match self {
            PlaylistFormat::M3u8 => "m3u8",
            PlaylistFormat::M3u => "m3u",
            PlaylistFormat::Pls => "pls",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PlaylistFormat::M3u8 => "M3U8 (UTF-8 Extended)",
            PlaylistFormat::M3u => "M3U (Extended)",
            PlaylistFormat::Pls => "PLS (INI Playlist)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlaylistOptions {
    pub format: PlaylistFormat,
    pub relative_paths: bool,
    pub title_template: String,
    pub ansi_encoding_for_m3u: bool,
}

impl Default for PlaylistOptions {
    fn default() -> Self {
        Self {
            format: PlaylistFormat::M3u8,
            relative_paths: true,
            title_template: "%artist% - %title%".to_string(),
            ansi_encoding_for_m3u: false,
        }
    }
}

pub fn render_playlist_bytes(
    tracks: &[&Track],
    playlist_path: &Path,
    opts: &PlaylistOptions,
) -> Vec<u8> {
    let text = render_playlist(tracks, playlist_path, opts);
    if opts.format == PlaylistFormat::M3u && opts.ansi_encoding_for_m3u {
        let (cow, _, _) = encoding_rs::WINDOWS_1252.encode(&text);
        cow.into_owned()
    } else {
        text.into_bytes()
    }
}

fn compute_relative_path(from_dir: &Path, target: &Path) -> String {
    let from_comps: Vec<_> = from_dir.components().collect();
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

    let mut rel = std::path::PathBuf::new();
    for _ in common..from_comps.len() {
        rel.push("..");
    }
    for comp in &target_comps[common..] {
        rel.push(comp.as_os_str());
    }
    rel.display().to_string()
}

pub fn render_playlist(
    tracks: &[&Track],
    playlist_path: &Path,
    opts: &PlaylistOptions,
) -> String {
    let base_dir = playlist_path.parent();
    let total = tracks.len().max(1);
    let mut out = String::new();

    match opts.format {
        PlaylistFormat::M3u8 | PlaylistFormat::M3u => {
            out.push_str("#EXTM3U\n");
            for (idx, tr) in tracks.iter().enumerate() {
                let mut disp = format_track_template(tr, idx + 1, total, &opts.title_template, false);
                if disp.trim().is_empty() || disp.trim() == "-" {
                    disp = tr.file_name.clone();
                }
                out.push_str(&format!("#EXTINF:{},{}\n", tr.properties.duration_secs, disp));
                let entry_path = if opts.relative_paths
                    && let Some(dir) = base_dir
                {
                    compute_relative_path(dir, &tr.path)
                } else {
                    tr.path.display().to_string()
                };
                out.push_str(&entry_path);
                out.push('\n');
            }
        }
        PlaylistFormat::Pls => {
            out.push_str("[playlist]\n");
            for (idx, tr) in tracks.iter().enumerate() {
                let num = idx + 1;
                let entry_path = if opts.relative_paths
                    && let Some(dir) = base_dir
                {
                    compute_relative_path(dir, &tr.path)
                } else {
                    tr.path.display().to_string()
                };
                let mut disp = format_track_template(tr, num, total, &opts.title_template, false);
                if disp.trim().is_empty() || disp.trim() == "-" {
                    disp = tr.file_name.clone();
                }
                out.push_str(&format!("File{num}={entry_path}\n"));
                out.push_str(&format!("Title{num}={disp}\n"));
                out.push_str(&format!("Length{num}={}\n", tr.properties.duration_secs));
            }
            out.push_str(&format!("NumberOfEntries={}\nVersion=2\n", tracks.len()));
        }
    }

    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Json,
    Html,
    Txt,
    Xml,
    CustomTemplate,
}

impl ExportFormat {
    pub fn ext(self) -> &'static str {
        match self {
            ExportFormat::Csv => "csv",
            ExportFormat::Json => "json",
            ExportFormat::Html => "html",
            ExportFormat::Txt => "txt",
            ExportFormat::Xml => "xml",
            ExportFormat::CustomTemplate => "txt",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Csv => "CSV (Spreadsheet)",
            ExportFormat::Json => "JSON (Structured)",
            ExportFormat::Html => "HTML (Styled Table)",
            ExportFormat::Txt => "TXT (Tab-separated / Report)",
            ExportFormat::Xml => "XML",
            ExportFormat::CustomTemplate => "Custom Template (Header / Row / Footer)",
        }
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Serialize)]
struct JsonExportRow<'a> {
    path: String,
    filename: &'a str,
    title: &'a str,
    artist: &'a str,
    album: &'a str,
    album_artist: &'a str,
    composer: &'a str,
    year: &'a str,
    track: String,
    disc: &'a str,
    genre: &'a str,
    comment: &'a str,
    duration_secs: u64,
    bitrate_kbps: Option<u32>,
    format: &'a str,
    tags: &'a str,
}

pub fn render_metadata_export(
    tracks: &[&Track],
    format: ExportFormat,
    custom_header: &str,
    custom_row_template: &str,
    custom_footer: &str,
) -> String {
    render_metadata_export_with_context(
        tracks,
        format,
        custom_header,
        custom_row_template,
        custom_footer,
        &ExportRenderContext::default(),
    )
}

pub fn render_metadata_export_with_context(
    tracks: &[&Track],
    format: ExportFormat,
    custom_header: &str,
    custom_row_template: &str,
    custom_footer: &str,
    ectx: &ExportRenderContext<'_>,
) -> String {
    let total = tracks.len().max(1);
    match format {
        ExportFormat::Csv => {
            let mut out = String::from(
                "Filename,Title,Artist,Album,AlbumArtist,Composer,Year,Track,Disc,Genre,Duration,Bitrate,Format,Path\n",
            );
            for tr in tracks {
                let t = &tr.current_tags;
                let row = [
                    csv_escape(&tr.file_name),
                    csv_escape(&t.title),
                    csv_escape(&t.artist),
                    csv_escape(&t.album),
                    csv_escape(&t.album_artist),
                    csv_escape(&t.composer),
                    csv_escape(&t.year),
                    csv_escape(&t.formatted_track()),
                    csv_escape(&t.disc),
                    csv_escape(&t.genre),
                    csv_escape(&tr.properties.formatted_duration()),
                    csv_escape(&tr.properties.formatted_bitrate()),
                    csv_escape(&tr.properties.format_name),
                    csv_escape(&tr.path.display().to_string()),
                ];
                out.push_str(&row.join(","));
                out.push('\n');
            }
            out
        }
        ExportFormat::Json => {
            let rows: Vec<JsonExportRow<'_>> = tracks
                .iter()
                .map(|tr| {
                    let t = &tr.current_tags;
                    JsonExportRow {
                        path: tr.path.display().to_string(),
                        filename: &tr.file_name,
                        title: &t.title,
                        artist: &t.artist,
                        album: &t.album,
                        album_artist: &t.album_artist,
                        composer: &t.composer,
                        year: &t.year,
                        track: t.formatted_track(),
                        disc: &t.disc,
                        genre: &t.genre,
                        comment: &t.comment,
                        duration_secs: tr.properties.duration_secs,
                        bitrate_kbps: tr.properties.bitrate_kbps,
                        format: &tr.properties.format_name,
                        tags: &tr.tag_summary,
                    }
                })
                .collect();
            serde_json::to_string_pretty(&rows).unwrap_or_else(|_| "[]".to_string())
        }
        ExportFormat::Txt => {
            let mut out = String::new();
            for (idx, tr) in tracks.iter().enumerate() {
                let line = format_track_template(
                    tr,
                    idx + 1,
                    total,
                    "%track%\t%artist%\t%album%\t%title%\t%_length%\t%_bitrate% kbps",
                    true,
                );
                out.push_str(&line);
                out.push('\n');
            }
            out
        }
        ExportFormat::Html => {
            let mut out = String::from(
                "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>Krate Export</title>\
                <style>body{font-family:system-ui,sans-serif;margin:24px;background:#16191f;color:#e4e7ec}\
                table{border-collapse:collapse;width:100%}th,td{border:1px solid #2b313c;padding:6px 10px;text-align:left}\
                th{background:#212630}tr:nth-child(even){background:#1b1f27}</style></head>\
                <body><h2>Krate Library Export</h2><table><thead><tr>\
                <th>Track</th><th>Title</th><th>Artist</th><th>Album</th><th>Year</th><th>Genre</th><th>Length</th><th>Bitrate</th>\
                </tr></thead><tbody>\n",
            );
            for tr in tracks {
                let t = &tr.current_tags;
                out.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                    html_escape(&t.formatted_track()),
                    html_escape(&t.title),
                    html_escape(&t.artist),
                    html_escape(&t.album),
                    html_escape(&t.year),
                    html_escape(&t.genre),
                    html_escape(&tr.properties.formatted_duration()),
                    html_escape(&tr.properties.formatted_bitrate()),
                ));
            }
            out.push_str("</tbody></table></body></html>\n");
            out
        }
        ExportFormat::Xml => {
            let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tracks>\n");
            for tr in tracks {
                let t = &tr.current_tags;
                out.push_str("  <track>\n");
                out.push_str(&format!("    <filename>{}</filename>\n", html_escape(&tr.file_name)));
                out.push_str(&format!("    <title>{}</title>\n", html_escape(&t.title)));
                out.push_str(&format!("    <artist>{}</artist>\n", html_escape(&t.artist)));
                out.push_str(&format!("    <album>{}</album>\n", html_escape(&t.album)));
                out.push_str(&format!("    <year>{}</year>\n", html_escape(&t.year)));
                out.push_str(&format!("    <number>{}</number>\n", html_escape(&t.formatted_track())));
                out.push_str(&format!("    <genre>{}</genre>\n", html_escape(&t.genre)));
                out.push_str(&format!("    <length>{}</length>\n", html_escape(&tr.properties.formatted_duration())));
                out.push_str("  </track>\n");
            }
            out.push_str("</tracks>\n");
            out
        }
        ExportFormat::CustomTemplate => {
            if custom_row_template.to_ascii_lowercase().contains("$loop(")
                || custom_header.to_ascii_lowercase().contains("$loop(")
            {
                let mut script = String::new();
                if !custom_header.is_empty() {
                    script.push_str(custom_header);
                    if !custom_header.ends_with('\n') {
                        script.push('\n');
                    }
                }
                script.push_str(custom_row_template);
                if !custom_footer.is_empty() {
                    if !script.ends_with('\n') {
                        script.push('\n');
                    }
                    script.push_str(custom_footer);
                }
                return render_export_script(tracks, &script).content;
            }
            let total_secs: u64 = tracks.iter().map(|t| t.properties.duration_secs).sum();
            let total_bytes: u64 = tracks.iter().map(|t| t.file_size_bytes).sum();
            let mut state = EvalState::default();
            let mut out = String::new();
            if !custom_header.is_empty() {
                if let Some(first) = tracks.first() {
                    out.push_str(&eval_export_for_track(
                        first,
                        1,
                        total,
                        total_secs,
                        total_bytes,
                        custom_header,
                        &mut state,
                        ectx,
                    ));
                } else {
                    out.push_str(custom_header);
                }
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            for (idx, tr) in tracks.iter().enumerate() {
                out.push_str(&eval_export_for_track(
                    tr,
                    idx + 1,
                    total,
                    total_secs,
                    total_bytes,
                    custom_row_template,
                    &mut state,
                    ectx,
                ));
                out.push('\n');
            }
            if !custom_footer.is_empty() {
                if let Some(last) = tracks.last() {
                    out.push_str(&eval_export_for_track(
                        last,
                        total,
                        total,
                        total_secs,
                        total_bytes,
                        custom_footer,
                        &mut state,
                        ectx,
                    ));
                } else {
                    out.push_str(custom_footer);
                }
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            out
        }
    }
}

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
fn eval_export_for_track(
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

/// Generates one playlist file per distinct partition (e.g. per folder via `%_folderpath%` or `%album%`).
pub fn generate_playlists_per_folder(
    tracks: &[&Track],
    filename_template: &str,
    opts: &PlaylistOptions,
) -> Result<Vec<(std::path::PathBuf, usize)>, String> {
    generate_playlists_with_options(tracks, filename_template, opts, "", false)
}

pub fn generate_playlists_with_options(
    tracks: &[&Track],
    filename_template: &str,
    opts: &PlaylistOptions,
    sort_pattern: &str,
    no_create_dirs: bool,
) -> Result<Vec<(std::path::PathBuf, usize)>, String> {
    if tracks.is_empty() {
        return Err("No tracks provided.".to_string());
    }
    let tpl = if filename_template.trim().is_empty() {
        "playlist"
    } else {
        filename_template.trim()
    };

    let mut groups: std::collections::BTreeMap<std::path::PathBuf, Vec<&Track>> =
        std::collections::BTreeMap::new();
    let total = tracks.len().max(1);
    let ext = opts.format.ext();

    for (idx, &tr) in tracks.iter().enumerate() {
        let mut evaluated = format_track_template(tr, idx + 1, total, tpl, true);
        let target_path = if evaluated.contains('/') || evaluated.contains('\\') {
            let p = Path::new(evaluated.trim());
            if p.is_absolute() {
                p.to_path_buf()
            } else if let Some(parent) = tr.path.parent() {
                parent.join(p)
            } else {
                continue;
            }
        } else {
            evaluated = evaluated
                .replace([':', '*', '?', '"', '<', '>', '|'], "_")
                .trim()
                .to_string();
            if evaluated.is_empty() {
                evaluated = "playlist".to_string();
            }
            if let Some(parent) = tr.path.parent() {
                parent.join(evaluated)
            } else {
                continue;
            }
        };

        let mut final_path = target_path;
        let low = final_path.to_string_lossy().to_ascii_lowercase();
        let has_pl_ext =
            low.ends_with(".m3u8") || low.ends_with(".m3u") || low.ends_with(".pls");
        if !has_pl_ext {
            let mut os = final_path.into_os_string();
            os.push(".");
            os.push(ext);
            final_path = std::path::PathBuf::from(os);
        }
        groups.entry(final_path).or_default().push(tr);
    }

    let sort_pat = sort_pattern.trim();
    let mut written = Vec::new();
    for (pl_path, mut group) in groups {
        if let Some(parent) = pl_path.parent() {
            if no_create_dirs && !parent.exists() {
                continue;
            }
            if !no_create_dirs {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        if !sort_pat.is_empty() {
            let grp_total = group.len().max(1);
            let mut keyed: Vec<(String, &Track)> = group
                .into_iter()
                .enumerate()
                .map(|(i, tr)| {
                    (
                        format_track_template(tr, i + 1, grp_total, sort_pat, false),
                        tr,
                    )
                })
                .collect();
            keyed.sort_by(|(a, _), (b, _)| cmp_natural_ci(a, b));
            group = keyed.into_iter().map(|(_, tr)| tr).collect();
        }
        let content = render_playlist_bytes(&group, &pl_path, opts);
        std::fs::write(&pl_path, content)
            .map_err(|e| format!("Failed to write '{}': {e}", pl_path.display()))?;
        written.push((pl_path, group.len()));
    }
    Ok(written)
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

