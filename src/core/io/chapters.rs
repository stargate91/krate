use std::path::Path;

use super::formats::{is_matroska_path, is_mp4_path};
use super::inspect::extract_mp4_chapters;
use super::matroska::read_matroska_tags;
use super::read::{ReadOptions, read_track_with_options};
use crate::core::model::Track;

/// Reads a track and, when `opts.list_chapters_as_files` is enabled and the container
/// embeds chapters (Matroska / MP4), expands each chapter into its own subsong `Track`.
pub fn read_tracks_with_chapters(
    path: &Path,
    alloc_id: &dyn Fn() -> u64,
    opts: &ReadOptions,
) -> Result<Vec<Track>, String> {
    let base = read_track_with_options(path, alloc_id(), opts)?;
    if !opts.list_chapters_as_files {
        return Ok(vec![base]);
    }

    let chapters = if is_matroska_path(path) {
        read_matroska_tags(path)
            .map(|(_, _, _, ch)| ch)
            .unwrap_or_default()
    } else if is_mp4_path(path) {
        extract_mp4_chapters(path)
    } else {
        Vec::new()
    };

    if chapters.is_empty() {
        return Ok(vec![base]);
    }

    let total_secs = base.properties.duration_secs;
    let count = chapters.len() as u32;
    let mut out = Vec::with_capacity(chapters.len());
    for (idx, ch) in chapters.iter().enumerate() {
        let mut tr = base.clone();
        if idx > 0 {
            tr.id = alloc_id();
        }
        tr.subsong_index = Some((idx + 1) as u32);
        tr.subsong_count = Some(count);
        let end_ms = ch
            .end_ms
            .or_else(|| chapters.get(idx + 1).map(|next| next.start_ms))
            .unwrap_or(total_secs.saturating_mul(1000));
        if end_ms >= ch.start_ms {
            tr.properties.duration_secs = (end_ms - ch.start_ms) / 1000;
        }
        if !ch.title.trim().is_empty() {
            tr.current_tags.title = ch.title.trim().to_string();
            tr.original_tags.title = tr.current_tags.title.clone();
        }
        let track_str = (idx + 1).to_string();
        tr.current_tags.track = track_str.clone();
        tr.original_tags.track = track_str;
        out.push(tr);
    }

    Ok(out)
}

