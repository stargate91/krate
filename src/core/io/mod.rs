mod ape;
mod audio_props;
mod chapters;
mod containers;
mod covers;
mod flac;
mod formats;
mod generic;
mod hash;
mod id3v1;
mod id3v2;
mod inspect;
mod mapping;
mod md5;
mod mp4;
mod read;
mod vorbis;
mod write;

pub use chapters::{read_tracks_with_chapters, read_tracks_with_chapters_and_covers};
pub use covers::{read_cover_from_disk, read_covers_from_disk};
pub use flac::optimize_flac_file;
pub use formats::{SUPPORTED_EXTENSIONS, is_supported_audio};
pub use hash::compute_file_md5;
pub use id3v1::{ID3V1_GENRES, id3v1_truncation_warnings};
pub use inspect::{
    Id3v2InspectInfo, TagSizeBreakdown, compute_tag_size_breakdown, compute_tag_size_bytes,
    inspect_id3v2_info,
};
pub use mapping::{extra_name_to_item_key, item_key_to_extra_name};
pub use mp4::extract_mp4_chapters;
pub use read::{
    ReadOptions, read_track, read_track_and_covers_with_options, read_track_with_options,
};
pub use write::{SaveOptions, save_track, save_track_with_options, strip_all_tags_from_path};
