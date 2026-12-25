use std::path::{Path, PathBuf};

use super::playlist::{PlaylistOptions, render_playlist_bytes};
use super::script::{ExportOutput, ExportRenderContext, render_export_script_with_context};
use crate::core::cue::parse_cue_file_paths_str;
use crate::core::model::Track;
use crate::core::pattern::format_track_template;
use crate::core::text_util::cmp_natural_ci;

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
    let entries = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return out,
        Err(e) => {
            tracing::warn!(dir = %dir.display(), error = %e, "Failed reading export templates directory");
            return out;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!(dir = %dir.display(), error = %e, "Failed reading export template directory entry");
                continue;
            }
        };
        let p = entry.path();
        let is_tpl = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("txt"));
        if is_tpl && let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
            match std::fs::read_to_string(&p) {
                Ok(text) => out.push((stem.to_string(), text)),
                Err(e) => {
                    tracing::warn!(path = %p.display(), error = %e, "Failed reading export template file");
                }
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

pub fn generate_playlists_per_folder(
    tracks: &[&Track],
    filename_template: &str,
    opts: &PlaylistOptions,
) -> Result<Vec<(PathBuf, usize)>, String> {
    generate_playlists_with_options(tracks, filename_template, opts, "", false)
}

pub fn generate_playlists_with_options(
    tracks: &[&Track],
    filename_template: &str,
    opts: &PlaylistOptions,
    sort_pattern: &str,
    no_create_dirs: bool,
) -> Result<Vec<(PathBuf, usize)>, String> {
    if tracks.is_empty() {
        return Err("No tracks provided.".to_string());
    }
    let tpl = if filename_template.trim().is_empty() {
        "playlist"
    } else {
        filename_template.trim()
    };

    let mut groups: std::collections::BTreeMap<PathBuf, Vec<&Track>> =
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
                tracing::warn!(track = %tr.path.display(), "Skipping track without parent directory in relative playlist export");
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
                tracing::warn!(track = %tr.path.display(), "Skipping track without parent directory in playlist export");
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
            final_path = PathBuf::from(os);
        }
        groups.entry(final_path).or_default().push(tr);
    }

    let sort_pat = sort_pattern.trim();
    let mut written = Vec::new();
    for (pl_path, mut group) in groups {
        if let Some(parent) = pl_path.parent() {
            if no_create_dirs && !parent.exists() {
                tracing::debug!(dir = %parent.display(), playlist = %pl_path.display(), "Skipping playlist creation because no_create_dirs is set");
                continue;
            }
            if !no_create_dirs && !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    format!(
                        "Failed to create playlist directory '{}': {e}",
                        parent.display()
                    )
                })?;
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

fn resolve_playlist_entry(base_dir: Option<&Path>, raw: &str) -> PathBuf {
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
pub fn parse_playlist_or_cue_paths(playlist_path: &Path) -> Result<Vec<PathBuf>, String> {
    let content = std::fs::read_to_string(playlist_path)
        .map_err(|e| format!("Failed to read playlist '{}': {e}", playlist_path.display()))?;
    let base_dir = playlist_path.parent();
    let ext = playlist_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "cue" {
        return Ok(parse_cue_file_paths_str(&content, base_dir));
    }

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

