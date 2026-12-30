use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::script::{
    ExportEncoding, ExportOutput, ExportRenderContext, eval_export_for_track,
    render_export_script_with_context,
};
use crate::core::model::Track;
use crate::core::pattern::{EvalState, format_track_template};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

pub fn render_metadata_export_output(
    tracks: &[&Track],
    format: ExportFormat,
    custom_header: &str,
    custom_row_template: &str,
    custom_footer: &str,
    ectx: &ExportRenderContext<'_>,
) -> ExportOutput {
    if format == ExportFormat::CustomTemplate
        && (custom_row_template.to_ascii_lowercase().contains("$loop(")
            || custom_row_template.to_ascii_lowercase().contains("$filename(")
            || custom_header.to_ascii_lowercase().contains("$loop("))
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
        return render_export_script_with_context(tracks, &script, ectx);
    }

    ExportOutput {
        content: render_metadata_export_with_context(
            tracks,
            format,
            custom_header,
            custom_row_template,
            custom_footer,
            ectx,
        ),
        suggested_filename: None,
        encoding: ExportEncoding::Utf8,
    }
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
            serde_json::to_string_pretty(&rows).unwrap_or_else(|e| {
                tracing::error!(error = %e, rows = rows.len(), "Failed serializing JSON metadata export");
                "[]".to_string()
            })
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
                return render_export_script_with_context(tracks, &script, ectx).content;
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
                tracing::warn!(track = %tr.path.display(), "Skipping track without parent directory in one-file-per-dir export");
                continue;
            }
        } else if p.is_absolute() {
            p.to_path_buf()
        } else if let Some(parent) = tr.path.parent() {
            parent.join(p)
        } else {
            tracing::warn!(track = %tr.path.display(), "Skipping track without parent directory in relative metadata export");
            continue;
        };
        if target.is_dir() || evaluated.ends_with('/') || evaluated.ends_with('\\') {
            target = target.join("export.txt");
        }
        groups.entry(target).or_default().push(tr);
    }

    let mut written = Vec::new();
    for (out_path, grp) in groups {
        if let Some(parent) = out_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!("Failed to create export directory '{}': {e}", parent.display())
            })?;
        }
        let output = render_metadata_export_output(
            &grp,
            ExportFormat::CustomTemplate,
            "",
            script,
            "",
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

        write_export_output_to_path(&final_path, &output, append)?;
        written.push((final_path, grp.len()));
    }
    Ok(written)
}

pub fn write_export_output_to_path(
    path: &Path,
    output: &ExportOutput,
    append: bool,
) -> Result<(), String> {
    if append && path.exists() {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .map_err(|e| format!("Failed to append '{}': {e}", path.display()))?;
        f.write_all(output.content.as_bytes())
            .map_err(|e| format!("Failed to write '{}': {e}", path.display()))
    } else {
        std::fs::write(path, output.to_bytes())
            .map_err(|e| format!("Failed to write '{}': {e}", path.display()))
    }
}
