use std::path::{Path, PathBuf};

use super::script::{ExportOutput, ExportRenderContext, render_export_script_with_context};
use crate::core::model::Track;
use crate::core::pattern::format_track_template;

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
    crate::core::platform::app_config_dir("export")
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
    out.sort_by_key(|a| a.0.to_lowercase());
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

