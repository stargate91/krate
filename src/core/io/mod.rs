mod covers;
mod id3v2;
mod inspect;
mod mapping;
mod read;
mod write;

pub use covers::{read_cover_from_disk, read_covers_from_disk};
pub use inspect::{
    TagSizeBreakdown, compute_file_md5, compute_tag_size_breakdown, compute_tag_size_bytes,
    extract_mp4_chapters,
};
pub(crate) use inspect::id3v2_header_len;
pub use mapping::{
    ID3V1_GENRES, common_extended_field_suggestions, extra_name_to_item_key,
    id3v1_truncation_warnings, is_supported_audio, item_key_to_extra_name,
};
pub use read::{
    ReadOptions, read_track, read_track_with_options, read_tracks_with_chapters,
};
pub use write::{SaveOptions, save_track, save_track_with_options, strip_all_tags_from_path};
