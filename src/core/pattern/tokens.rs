use std::path::Path;

use super::eval::{EvalState, TemplateContext};
use crate::core::date::format_unix_date;
use crate::core::fs_ops::relative_path_from;
use crate::core::io::{
    compute_file_md5, compute_tag_size_breakdown, compute_tag_size_bytes, read_cover_from_disk,
};
use crate::core::model::{CoverArt, CoverEdit, Track};
use crate::core::platform::get_volume_label;

fn cover_for_track<'a>(state: &'a mut EvalState, tr: &Track) -> Option<&'a CoverArt> {
    if state.cached_cover.is_none() {
        let loaded = match &tr.cover_edit {
            CoverEdit::Modified(list) => list.first().cloned(),
            CoverEdit::Unchanged { cover_count: 0 } => None,
            CoverEdit::Unchanged { .. } => match read_cover_from_disk(&tr.path) {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!(path = %tr.path.display(), error = %e, "Failed reading cover for template token");
                    None
                }
            },
        };
        state.cached_cover = Some(loaded);
    }
    state.cached_cover.as_ref().and_then(|o| o.as_ref())
}

fn current_unix_secs() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => {
            tracing::warn!(error = %e, "System clock precedes UNIX_EPOCH");
            0
        }
    }
}

fn format_total_duration(secs: u64, force_hours: bool) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if force_hours || h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn format_human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn dir_with_trailing_sep(dir: &Path) -> String {
    let mut s = dir.display().to_string();
    if !s.ends_with(std::path::MAIN_SEPARATOR) {
        s.push(std::path::MAIN_SEPARATOR);
    }
    s
}

/// Resolves a `%token%` placeholder against tags, track file metadata, properties, and cover art.
pub(super) fn resolve_token(
    ctx: TemplateContext<'_>,
    token: &str,
    state: &mut EvalState,
) -> Option<String> {
    let tags = ctx.tags;
    match token {
        "%title%" => Some(tags.title.clone()),
        "%artist%" => Some(tags.artist.clone()),
        "%album%" => Some(tags.album.clone()),
        "%albumartist%" | "%album_artist%" => Some(tags.album_artist.clone()),
        "%composer%" => Some(tags.composer.clone()),
        "%year%" => Some(tags.year.clone()),
        "%track%" => {
            let t = tags.track.trim();
            if ctx.pad_track && let Ok(n) = t.parse::<u32>() {
                Some(format!("{n:02}"))
            } else {
                Some(t.to_string())
            }
        }
        "%tracktotal%" | "%totaltracks%" => Some(tags.track_total.clone()),
        "%disc%" | "%discnumber%" => Some(tags.disc.clone()),
        "%disctotal%" | "%totaldiscs%" => Some(tags.disc_total.clone()),
        "%genre%" => Some(tags.genre.clone()),
        "%comment%" => Some(tags.comment.clone()),
        "%_counter%" => Some(ctx.counter.to_string()),
        "%_total_files%" | "%_total%" => Some(ctx.total_files.to_string()),
        "%_path%" => ctx.track.map(|tr| tr.path.display().to_string()),
        "%_filename%" => ctx.track.map(|tr| {
            tr.path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&tr.file_name)
                .to_string()
        }),
        "%_filename_ext%" => ctx.track.map(|tr| tr.file_name.clone()),
        "%_extension%" => ctx.track.map(|tr| {
            tr.path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_string()
        }),
        "%_directory%" => ctx.track.map(|tr| {
            tr.path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string()
        }),
        "%_workingdir%" => ctx
            .working_dir
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(str::to_string)
            .or_else(|| {
                ctx.track.map(|tr| {
                    tr.path
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string()
                })
            }),
        "%_parent_directory%" => ctx.track.map(|tr| {
            tr.path
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string()
        }),
        "%_folderpath%" => ctx
            .track
            .map(|tr| tr.path.parent().map(dir_with_trailing_sep).unwrap_or_default()),
        "%_workingpath%" => ctx.working_dir.map(dir_with_trailing_sep).or_else(|| {
            ctx.track
                .map(|tr| tr.path.parent().map(dir_with_trailing_sep).unwrap_or_default())
        }),
        "%_filename_rel%" => ctx.track.map(|tr| {
            if let Some(dir) = ctx.export_target_dir {
                relative_path_from(dir, &tr.path)
            } else {
                tr.file_name.clone()
            }
        }),
        "%_app%" => Some(format!("Krate v{}", env!("CARGO_PKG_VERSION"))),
        "%_date%" => Some(format_unix_date("%Y-%m-%d", current_unix_secs())),
        "%_datetime%" => Some(format_unix_date("%Y-%m-%d %H:%M:%S", current_unix_secs())),
        "%_mode%" => ctx.track.map(|tr| {
            tr.properties.channel_mode.clone().unwrap_or_else(|| {
                match tr.properties.channels {
                    Some(1) => "Mono".to_string(),
                    Some(2) => "Stereo".to_string(),
                    Some(n) if n > 2 => "Multichannel".to_string(),
                    _ => String::new(),
                }
            })
        }),
        "%_bitrate%" => ctx
            .track
            .map(|tr| tr.properties.bitrate_kbps.map(|b| b.to_string()).unwrap_or_default()),
        "%_samplerate%" => ctx
            .track
            .map(|tr| tr.properties.sample_rate_hz.map(|r| r.to_string()).unwrap_or_default()),
        "%_bitspersample%" => ctx
            .track
            .map(|tr| tr.properties.bit_depth.map(|d| d.to_string()).unwrap_or_default()),
        "%_channels%" => ctx
            .track
            .map(|tr| tr.properties.channels.map(|c| c.to_string()).unwrap_or_default()),
        "%_length%" => ctx.track.map(|tr| tr.properties.formatted_duration()),
        "%_length_seconds%" => ctx
            .track
            .map(|tr| tr.properties.duration_secs.to_string()),
        "%_total_time%" => Some(format_total_duration(ctx.total_duration_secs, false)),
        "%_total_time2%" => Some(format_total_duration(ctx.total_duration_secs, true)),
        "%_total_size%" => Some(format_human_size(ctx.total_size_bytes)),
        "%_total_size_raw%" => Some(ctx.total_size_bytes.to_string()),
        "%_file_size%" | "%_file_size_bytes%" => {
            ctx.track.map(|tr| tr.file_size_bytes.to_string())
        }
        "%_file_size_kb%" => ctx.track.map(|tr| (tr.file_size_bytes / 1024).to_string()),
        "%_file_size_mb%" => ctx
            .track
            .map(|tr| format!("{:.2}", tr.file_size_bytes as f64 / 1_048_576.0)),
        "%_file_mod_date%" | "%_file_mod_datetime%" => {
            ctx.track.map(|tr| tr.file_mod_date.clone())
        }
        "%_file_mod_datetime_raw%" => ctx.track.map(|tr| {
            std::fs::metadata(&tr.path)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs().to_string())
                .unwrap_or_default()
        }),
        "%_file_create_date%" | "%_file_create_datetime%" => {
            ctx.track.map(|tr| tr.file_create_date.clone())
        }
        "%_file_create_datetime_raw%" => ctx.track.map(|tr| {
            std::fs::metadata(&tr.path)
                .ok()
                .and_then(|m| m.created().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs().to_string())
                .unwrap_or_default()
        }),
        "%_id3v2_character_encoding%"
        | "%_id3v2_unknown_frames%"
        | "%_video_height%"
        | "%_video_width%"
        | "%_video_bitrate%" => Some(String::new()),
        "%_volume%" => ctx.track.map(|tr| get_volume_label(&tr.path)),
        "%_codec%" => ctx.track.map(|tr| tr.properties.format_name.clone()),
        "%_vbr%" => ctx.track.map(|tr| match tr.properties.is_vbr {
            Some(true) => "VBR".to_string(),
            Some(false) => "CBR".to_string(),
            None => String::new(),
        }),
        "%_tool%" => {
            let enc = tags.get_extra_joined("ENCODER");
            if !enc.is_empty() {
                Some(enc)
            } else {
                Some(tags.get_extra_joined("ENCODERSETTINGS"))
            }
        }
        "%_tag%" => ctx.track.map(|tr| tr.tag_summary.clone()),
        "%_tag_read%" => ctx.track.map(|tr| tr.tag_read.clone()),
        "%_tag_size%" => ctx
            .track
            .map(|tr| compute_tag_size_bytes(&tr.path).to_string()),
        "%_tag_size_prepended%" => ctx
            .track
            .map(|tr| compute_tag_size_breakdown(&tr.path).prepended.to_string()),
        "%_tag_size_appended%" => ctx
            .track
            .map(|tr| compute_tag_size_breakdown(&tr.path).appended.to_string()),
        "%_tag_size_padding%" => ctx
            .track
            .map(|tr| compute_tag_size_breakdown(&tr.path).padding.to_string()),
        "%_md5%" => ctx.track.map(|tr| match compute_file_md5(&tr.path, false) {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!(path = %tr.path.display(), error = %e, "Failed computing %_md5%");
                String::new()
            }
        }),
        "%_md5audio%" => ctx.track.map(|tr| match compute_file_md5(&tr.path, true) {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!(path = %tr.path.display(), error = %e, "Failed computing %_md5audio%");
                String::new()
            }
        }),
        "%_covers%" => ctx
            .track
            .map(|tr| tr.cover_edit.cover_count().to_string()),
        "%_cover_mimetype%" => ctx.track.map(|tr| {
            cover_for_track(state, tr)
                .map(|c| c.mime_type.clone())
                .unwrap_or_default()
        }),
        "%_cover_size%" => ctx.track.map(|tr| {
            cover_for_track(state, tr)
                .map(|c| c.data.len().to_string())
                .unwrap_or_default()
        }),
        "%_cover_type%" => ctx.track.map(|tr| {
            cover_for_track(state, tr)
                .map(|c| c.pic_type.label().to_string())
                .unwrap_or_default()
        }),
        "%_cover_width%" => ctx.track.map(|tr| {
            cover_for_track(state, tr)
                .and_then(|c| c.width)
                .map(|w| w.to_string())
                .unwrap_or_default()
        }),
        "%_cover_height%" => ctx.track.map(|tr| {
            cover_for_track(state, tr)
                .and_then(|c| c.height)
                .map(|h| h.to_string())
                .unwrap_or_default()
        }),
        "%_cover_description%" => ctx.track.map(|tr| {
            cover_for_track(state, tr)
                .map(|c| c.description.clone())
                .unwrap_or_default()
        }),
        "%_subsong%" => ctx.track.map(|tr| {
            tr.subsong_index
                .map(|i| i.to_string())
                .unwrap_or_default()
        }),
        "%_subsong_count%" => ctx.track.map(|tr| {
            tr.subsong_count
                .map(|c| c.to_string())
                .unwrap_or_default()
        }),
        _ => {
            let key = token.trim_matches('%').trim();
            if key.is_empty() || key.starts_with('_') {
                None
            } else {
                Some(tags.get_field_with_aliases(key))
            }
        }
    }
}

