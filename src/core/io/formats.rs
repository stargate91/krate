use std::path::Path;

use lofty::file::FileType;
use lofty::tag::TagType;

pub(super) const SUPPORTED_EXTENSIONS: &[&str] = &[
    "mp3", "mp2", "mp1", "flac", "ogg", "oga", "opus", "m4a", "m4b", "m4p", "m4v", "mp4", "aac",
    "wav", "aiff", "aif", "aifc", "wma", "asf", "mka", "mkv", "webm", "wv", "mpc", "ape", "spx",
    "dsf", "dff", "tak", "tta", "ofr", "ofs",
];

pub(super) fn is_asf_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("wma") || ext.eq_ignore_ascii_case("asf"))
        .unwrap_or(false)
}

pub(super) fn is_matroska_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            ext.eq_ignore_ascii_case("mka")
                || ext.eq_ignore_ascii_case("mkv")
                || ext.eq_ignore_ascii_case("webm")
        })
        .unwrap_or(false)
}

pub(super) fn is_mp4_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            ext.eq_ignore_ascii_case("mp4")
                || ext.eq_ignore_ascii_case("m4a")
                || ext.eq_ignore_ascii_case("m4b")
                || ext.eq_ignore_ascii_case("m4p")
                || ext.eq_ignore_ascii_case("m4v")
        })
        .unwrap_or(false)
}

pub fn is_supported_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| SUPPORTED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub(super) fn format_label(ft: FileType) -> String {
    match ft {
        FileType::Aac => "AAC",
        FileType::Aiff => "AIFF",
        FileType::Ape => "APE",
        FileType::Dff => "DFF",
        FileType::Dsf => "DSF",
        FileType::Flac => "FLAC",
        FileType::Mpeg => "MP3",
        FileType::Mp4 => "MP4/M4A",
        FileType::Mpc => "MPC",
        FileType::Opus => "Opus",
        FileType::Vorbis => "Ogg Vorbis",
        FileType::Speex => "Speex",
        FileType::Wav => "WAV",
        FileType::WavPack => "WavPack",
        _ => "Audio",
    }
    .to_string()
}

pub(super) fn tag_type_label(tt: TagType) -> &'static str {
    match tt {
        TagType::Id3v1 => "ID3v1",
        TagType::Id3v2 => "ID3v2",
        TagType::Ape => "APEv2",
        TagType::VorbisComments => "Vorbis",
        TagType::Mp4Ilst => "MP4",
        TagType::RiffInfo => "RIFF",
        TagType::AiffText => "AIFF",
        TagType::Lyrics3 | TagType::Lyrics3v2 => "Lyrics3",
        TagType::DffText => "DFF",
        _ => "Tag",
    }
}

