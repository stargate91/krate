pub use std::collections::HashSet;
pub use std::fs;
pub use std::path::Path;
pub use std::sync::Arc;
pub use std::time::{Duration, Instant};

pub use krate::core::acoustid::parse_acoustid_json;
pub use krate::core::gnudb::{
    compute_cddb_discid, parse_cddb_query_response, parse_cddb_read_response,
};
pub use krate::core::discogs::{parse_discogs_position, parse_discogs_release_json};
pub use krate::core::musicbrainz::parse_mb_release_json;
pub use krate::core::src_script::{parse_src_album_output, parse_src_file, parse_src_index_output};
pub use krate::core::websources::{
    builtin_web_sources, parse_websource_release_json, parse_websource_search_json,
};
pub use krate::core::actions::{
    BatchAction, CaseMode, CoverBatchAction, FieldTarget, apply_action_group,
    apply_batch_action, collect_directory_renames,
    collect_filename_renames, convert_codepage_str, default_action_groups, format_mta_ini,
    parse_mta_ini, preview_batch_action, resolve_directory_target,
    to_sentence_case, to_title_case, to_title_case_with_delimiters, trim_spaces,
};
pub use krate::core::cue::{parse_cue_sheet, parse_playlist_or_cue_paths};
pub use krate::core::export::{
    ExportEncoding, ExportFormat, PlaylistFormat, PlaylistOptions, export_metadata_partitioned,
    generate_playlists_per_folder,
    render_export_script, render_metadata_export, render_playlist, render_playlist_bytes,
};
pub use krate::core::numbering::{
    NumberingOptions, apply_track_numbering, preview_track_numbering,
};
pub use krate::core::filter::{CompiledFilter, matches_filter};
pub use krate::core::sort::{SortColumnSpec, SortSpec, compare_tracks, compare_tracks_multi};
pub use krate::core::i18n::Locale;
pub use krate::core::cover_ops::{
    CoverTargetFormat, adjust_cover_image, adjust_cover_image_fmt,
};
pub use krate::core::fs_ops::rename_track_file;
pub use krate::core::io::{
    ReadOptions, SaveOptions, is_supported_audio, read_covers_from_disk, read_track,
    read_track_with_options, save_track, save_track_with_options, strip_all_tags_from_path,
};
pub use krate::core::model::{
    AudioProperties, CoverArt, CoverEdit, CoverKind, FieldKey, HistoryEntry, HistoryPayload,
    MultiFieldValue, TagData, Track, TrackSnapshot, UndoHistory, aggregate_field,
};
pub use krate::core::pattern::{
    FilenameParser, format_filename, format_tag_template, format_track_template,
    preview_filename_to_filename, preview_filename_to_tag, preview_filename_to_tag_any,
    preview_tag_to_filename, preview_text_file_to_tag,
};
pub use krate::core::settings::{
    AppSettings, ColumnDef, ColumnId, ExternalToolDef, FieldMappingRule, Id3v2Encoding, TagConfig,
    TagFamily, TagFamilyFlags,
};
pub use krate::worker::{LibraryScanOptions, WorkerCommand, WorkerEvent, WorkerHandle};


pub fn make_track(id: u64, file_name: &str, title: &str, artist: &str, album: &str) -> Track {
    let tags = TagData {
        title: title.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
        ..Default::default()
    };
    Track {
        id,
        path: Path::new("/music").join(file_name),
        file_name: file_name.to_string(),
        original_tags: tags.clone(),
        current_tags: tags,
        original_has_cover: false,
        original_cover_count: 0,
        cover_edit: CoverEdit::Unchanged { cover_count: 0 },
        tag_summary: "FLAC".to_string(),
        tag_read: "Vorbis".to_string(),
        properties: AudioProperties {
            duration_secs: 185,
            bitrate_kbps: Some(320),
            sample_rate_hz: Some(44100),
            channels: Some(2),
            bit_depth: None,
            is_vbr: None,
            channel_mode: None,
            format_name: "FLAC".to_string(),
        },
        file_size_bytes: 1024,
        file_mod_date: "2026-01-01 00:00:00".to_string(),
        file_create_date: "2026-01-01 00:00:00".to_string(),
        subsong_index: None,
        subsong_count: None,
        last_error: None,
    }
}


/// Builds a minimal valid FLAC file (4-byte "fLaC" + 4-byte STREAMINFO header + 34-byte STREAMINFO).
pub fn write_minimal_flac(path: &Path) {
    let mut bytes = Vec::with_capacity(42);
    bytes.extend_from_slice(b"fLaC");
    // Last-metadata-block flag (0x80) | STREAMINFO (0x00), length = 34 (0x000022)
    bytes.extend_from_slice(&[0x80, 0x00, 0x00, 0x22]);
    // STREAMINFO (34 bytes): min/max block size 4096, min/max frame 0, 44100 Hz, 2ch, 16-bit, 44100 samples
    let mut streaminfo = [0u8; 34];
    streaminfo[0..2].copy_from_slice(&4096u16.to_be_bytes());
    streaminfo[2..4].copy_from_slice(&4096u16.to_be_bytes());
    // Sample rate 44100 (20 bits) | channels-1=1 (3 bits) | bps-1=15 (5 bits) | total samples=44100 (36 bits)
    // Byte 10..18 packed:
    // 44100 = 0x0AC44 -> bits: 0000_1010_1100_0100_0100
    // + (1 << 12) + (15 << 7) ... easiest: pack u64
    let packed: u64 = (44100u64 << 44) | (1u64 << 41) | (15u64 << 36) | 44100u64;
    streaminfo[10..18].copy_from_slice(&packed.to_be_bytes());
    bytes.extend_from_slice(&streaminfo);
    fs::write(path, bytes).expect("write minimal flac");
}


pub fn minimal_1x1_png() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .expect("encode 1x1 png");
    out.into_inner()
}


pub fn write_minimal_mp3(path: &Path) {
    // 2 valid MPEG-1 Layer III frames: 128 kbps, 44100 Hz, Stereo -> frame size = 417 bytes
    let mut bytes = Vec::with_capacity(417 * 2);
    for _ in 0..2 {
        bytes.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
        bytes.resize(bytes.len() + 413, 0);
    }
    fs::write(path, bytes).expect("write minimal mp3");
}

/// Builds a synthetic Matroska / EBML element with minimal big-endian ID and VINT size.
pub fn build_ebml(id: u32, body: &[u8]) -> Vec<u8> {
    let mut out = if id <= 0xFF {
        vec![id as u8]
    } else if id <= 0xFFFF {
        (id as u16).to_be_bytes().to_vec()
    } else if id <= 0xFF_FFFF {
        let b = id.to_be_bytes();
        vec![b[1], b[2], b[3]]
    } else {
        id.to_be_bytes().to_vec()
    };
    let len = body.len() as u64;
    if len < 0x7F {
        out.push(0x80 | (len as u8));
    } else {
        let v = 0x4000u16 | (len as u16);
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.extend_from_slice(body);
    out
}

