use std::path::{Path, PathBuf};

use crate::core::export::{
    PlaylistOptions, export_metadata_with_options, generate_playlists_with_options,
};
use crate::core::model::Track;
use crate::core::pattern::format_track_template;
use crate::core::text_util::decode_text_bytes_lossy;

use super::types::BatchAction;

/// Resolves and reads a text file referenced by `ImportTextFile` for a single track.
pub(super) fn read_import_text_for_track(
    track: &Track,
    idx: usize,
    total: usize,
    file_pattern: &str,
) -> Option<String> {
    let evaluated = format_track_template(track, idx + 1, total, file_pattern, true);
    let path = if Path::new(&evaluated).is_absolute() {
        PathBuf::from(&evaluated)
    } else if let Some(dir) = track.path.parent() {
        dir.join(&evaluated)
    } else {
        return None;
    };
    let bytes = std::fs::read(&path).ok()?;
    let content = decode_text_bytes_lossy(&bytes);
    Some(content.trim_end_matches(&['\r', '\n'][..]).to_string())
}

/// Executes filesystem-writing batch action steps (playlist generation and metadata export).
pub(super) fn execute_io_step(tracks: &[&Track], action: &BatchAction) -> Result<usize, String> {
    match action {
        BatchAction::GeneratePlaylistStep {
            template_path,
            format,
            relative_paths,
            title_template,
            sort_pattern,
            no_create_dirs,
        } => {
            let opts = PlaylistOptions {
                format: *format,
                relative_paths: *relative_paths,
                title_template: title_template.clone(),
                ansi_encoding_for_m3u: false,
            };
            let written = generate_playlists_with_options(
                tracks,
                template_path,
                &opts,
                sort_pattern,
                *no_create_dirs,
            )?;
            Ok(written.len())
        }
        BatchAction::ExportStep {
            script,
            output_path_pattern,
            append,
            one_file_per_dir,
        } => {
            let written = export_metadata_with_options(
                tracks,
                script,
                output_path_pattern,
                *append,
                *one_file_per_dir,
            )?;
            Ok(written.len())
        }
        _ => Ok(0),
    }
}

