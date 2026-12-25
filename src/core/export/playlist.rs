use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::sort::cmp_natural_ci;
use crate::core::model::Track;
use crate::core::pattern::format_track_template;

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

