use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::fs_ops::relative_path_from;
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

fn default_true_pl() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaylistOptions {
    pub format: PlaylistFormat,
    pub relative_paths: bool,
    #[serde(default = "default_true_pl")]
    pub write_extended_info: bool,
    pub title_template: String,
}

impl Default for PlaylistOptions {
    fn default() -> Self {
        Self {
            format: PlaylistFormat::M3u8,
            relative_paths: true,
            write_extended_info: true,
            title_template: "%artist% - %title%".to_string(),
        }
    }
}

pub fn render_playlist_bytes(
    tracks: &[&Track],
    playlist_path: &Path,
    opts: &PlaylistOptions,
) -> Vec<u8> {
    render_playlist(tracks, playlist_path, opts).into_bytes()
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
            if opts.write_extended_info {
                out.push_str("#EXTM3U\n");
            }
            for (idx, tr) in tracks.iter().enumerate() {
                if opts.write_extended_info {
                    let mut disp =
                        format_track_template(tr, idx + 1, total, &opts.title_template, false);
                    if disp.trim().is_empty() || disp.trim() == "-" {
                        disp = tr.file_name.clone();
                    }
                    out.push_str(&format!("#EXTINF:{},{}\n", tr.properties.duration_secs, disp));
                }
                let entry_path = if opts.relative_paths
                    && let Some(dir) = base_dir
                {
                    relative_path_from(dir, &tr.path)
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
                    relative_path_from(dir, &tr.path)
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

