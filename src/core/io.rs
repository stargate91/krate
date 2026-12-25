use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::ImageFormat;
use image::codecs::jpeg::JpegEncoder;
use lofty::TextEncoding;
use lofty::aac::AacFile;
use lofty::ape::{ApeFile, ApeItem, ApeTag};
use lofty::config::{ParseOptions, ParsingMode, WriteOptions};
use lofty::dsf::DsfFile;
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::id3::v1::Id3v1Tag;
use lofty::id3::v2::{
    BinaryFrame, CommentFrame, ExtendedTextFrame, ExtendedUrlFrame, Frame, FrameFlags, FrameId,
    GeneralEncapsulatedObject, Id3v2Tag, PopularimeterFrame, SyncTextContentType,
    SynchronizedTextFrame, TimestampFormat, UniqueFileIdentifierFrame, UnsynchronizedTextFrame,
};
use lofty::iff::aiff::{AiffFile, AiffTextChunks};
use lofty::iff::dff::DffFile;
use lofty::iff::wav::{RiffInfoList, WavFile};
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::musepack::MpcFile;
use lofty::ogg::{OggPictureStorage, OpusFile, SpeexFile, VorbisFile, tag::VorbisComments};
use lofty::picture::{MimeType, Picture};
use lofty::probe::Probe;
use lofty::tag::items::Timestamp;
use lofty::tag::{Accessor, ItemKey, ItemValue, Tag, TagItem, TagType};
use lofty::wavpack::WavPackFile;
use serde::{Deserialize, Serialize};

use crate::core::model::{AudioProperties, CoverArt, CoverEdit, CoverKind, TagData, Track};
use crate::core::settings::{FieldMappingRule, Id3v2Encoding, TagConfig, TagFamily};

const SUPPORTED_EXTENSIONS: &[&str] = &[
    "mp3", "mp2", "mp1", "flac", "ogg", "oga", "opus", "m4a", "m4b", "m4p", "m4v", "mp4", "aac",
    "wav", "aiff", "aif", "aifc", "wma", "asf", "mka", "mkv", "webm", "wv", "mpc", "ape", "spx",
    "dsf", "dff", "tak", "tta", "ofr", "ofs",
];

pub const ID3V1_GENRES: &[&str] = &[
    "Blues", "Classic Rock", "Country", "Dance", "Disco", "Funk", "Grunge", "Hip-Hop", "Jazz",
    "Metal", "New Age", "Oldies", "Other", "Pop", "R&B", "Rap", "Reggae", "Rock", "Techno",
    "Industrial", "Alternative", "Ska", "Death Metal", "Pranks", "Soundtrack", "Euro-Techno",
    "Ambient", "Trip-Hop", "Vocal", "Jazz+Funk", "Fusion", "Trance", "Classical", "Instrumental",
    "Acid", "House", "Game", "Sound Clip", "Gospel", "Noise", "AlternRock", "Bass", "Soul",
    "Punk", "Space", "Meditative", "Instrumental Pop", "Instrumental Rock", "Ethnic", "Gothic",
    "Darkwave", "Techno-Industrial", "Electronic", "Pop-Folk", "Eurodance", "Dream",
    "Southern Rock", "Comedy", "Cult", "Gangsta", "Top 40", "Christian Rap", "Pop/Funk", "Jungle",
    "Native American", "Cabaret", "New Wave", "Psychedelic", "Rave", "Showtunes", "Trailer",
    "Lo-Fi", "Tribal", "Acid Punk", "Acid Jazz", "Polka", "Retro", "Musical", "Rock & Roll",
    "Hard Rock", "Folk", "Folk-Rock", "National Folk", "Swing", "Fast Fusion", "Bebop", "Latin",
    "Revival", "Celtic", "Bluegrass", "Avantgarde", "Gothic Rock", "Progressive Rock",
    "Psychedelic Rock", "Symphonic Rock", "Slow Rock", "Big Band", "Chorus", "Easy Listening",
    "Acoustic", "Humour", "Speech", "Chanson", "Opera", "Chamber Music", "Sonata", "Symphony",
    "Booty Bass", "Primus", "Porn Groove", "Satire", "Slow Jam", "Club", "Tango", "Samba",
    "Folklore", "Ballad", "Power Ballad", "Rhythmic Soul", "Freestyle", "Duet", "Punk Rock",
    "Drum Solo", "A capella", "Euro-House", "Dance Hall", "Goa", "Drum & Bass", "Club-House",
    "Hardcore", "Terror", "Indie", "BritPop", "Negerpunk", "Polsk Punk", "Beat",
    "Christian Gangsta Rap", "Heavy Metal", "Black Metal", "Crossover", "Contemporary Christian",
    "Christian Rock", "Merengue", "Salsa", "Thrash Metal", "Anime", "JPop", "Synthpop",
    "Abstract", "Art Rock", "Baroque", "Bhangra", "Big Beat", "Breakbeat", "Chillout", "Downtempo",
    "Dub", "EBM", "Eclectic", "Electro", "Electroclash", "Emo", "Experimental", "Garage", "Global",
    "IDM", "Illbient", "Industro-Goth", "Jam Band", "Krautrock", "Leftfield", "Lounge",
    "Math Rock", "New Romantic", "Nu-Breakz", "Post-Punk", "Post-Rock", "Psytrance", "Shoegaze",
    "Space Rock", "Trop Rock", "World Music", "Neoclassical", "Audiobook", "Audio Theatre",
    "Neue Deutsche Welle", "Podcast", "Indie Rock", "G-Funk", "Dubstep", "Garage Rock", "Psybient",
];

pub fn id3v1_truncation_warnings(track: &Track) -> Vec<String> {
    let mut warnings = Vec::new();
    let t = &track.current_tags;
    let first_len = |s: &str| s.split(r"\\").next().unwrap_or("").trim().chars().count();
    if first_len(&t.title) > 30 {
        warnings.push("Title (>30)".to_string());
    }
    if first_len(&t.artist) > 30 {
        warnings.push("Artist (>30)".to_string());
    }
    if first_len(&t.album) > 30 {
        warnings.push("Album (>30)".to_string());
    }
    let max_comment = if t.track.trim().is_empty() { 30 } else { 28 };
    if first_len(&t.comment) > max_comment {
        warnings.push(format!("Comment (>{max_comment})"));
    }
    warnings
}

fn is_asf_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("wma") || ext.eq_ignore_ascii_case("asf"))
        .unwrap_or(false)
}

fn is_matroska_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            ext.eq_ignore_ascii_case("mka")
                || ext.eq_ignore_ascii_case("mkv")
                || ext.eq_ignore_ascii_case("webm")
        })
        .unwrap_or(false)
}

fn is_mp4_path(path: &Path) -> bool {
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

fn format_label(ft: FileType) -> String {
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

fn tag_type_label(tt: TagType) -> &'static str {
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

/// Maps non-standard `ItemKey` variants to canonical Mp3tag-compatible uppercase field names.
pub fn item_key_to_extra_name(key: ItemKey) -> Option<&'static str> {
    match key {
        ItemKey::TrackSubtitle => Some("SUBTITLE"),
        ItemKey::SetSubtitle => Some("DISCSUBTITLE"),
        ItemKey::ContentGroup => Some("CONTENTGROUP"),
        ItemKey::Work => Some("WORK"),
        ItemKey::Movement => Some("MOVEMENT"),
        ItemKey::MovementNumber => Some("MOVEMENTNUMBER"),
        ItemKey::MovementTotal => Some("MOVEMENTTOTAL"),
        ItemKey::OriginalAlbumTitle => Some("ORIGALBUM"),
        ItemKey::OriginalArtist => Some("ORIGARTIST"),
        ItemKey::OriginalLyricist => Some("ORIGLYRICIST"),
        ItemKey::OriginalReleaseDate => Some("ORIGYEAR"),
        ItemKey::AlbumTitleSortOrder => Some("ALBUMSORT"),
        ItemKey::AlbumArtistSortOrder => Some("ALBUMARTISTSORT"),
        ItemKey::TrackTitleSortOrder => Some("TITLESORT"),
        ItemKey::TrackArtistSortOrder => Some("ARTISTSORT"),
        ItemKey::Arranger => Some("ARRANGER"),
        ItemKey::Writer => Some("WRITER"),
        ItemKey::Conductor => Some("CONDUCTOR"),
        ItemKey::Director => Some("DIRECTOR"),
        ItemKey::Engineer => Some("ENGINEER"),
        ItemKey::Lyricist => Some("LYRICIST"),
        ItemKey::MixDj => Some("DJMIXER"),
        ItemKey::MixEngineer => Some("MIXER"),
        ItemKey::Performer => Some("PERFORMER"),
        ItemKey::Producer => Some("PRODUCER"),
        ItemKey::Publisher => Some("PUBLISHER"),
        ItemKey::Label => Some("LABEL"),
        ItemKey::Remixer => Some("REMIXER"),
        ItemKey::Isrc => Some("ISRC"),
        ItemKey::Barcode => Some("BARCODE"),
        ItemKey::CatalogNumber => Some("CATALOGNUMBER"),
        ItemKey::ReleaseCountry => Some("RELEASECOUNTRY"),
        ItemKey::AcoustId => Some("ACOUSTID_ID"),
        ItemKey::AcoustIdFingerprint => Some("ACOUSTID_FINGERPRINT"),
        ItemKey::MusicBrainzRecordingId => Some("MUSICBRAINZ_TRACKID"),
        ItemKey::MusicBrainzTrackId => Some("MUSICBRAINZ_RELEASETRACKID"),
        ItemKey::MusicBrainzReleaseId => Some("MUSICBRAINZ_ALBUMID"),
        ItemKey::MusicBrainzReleaseGroupId => Some("MUSICBRAINZ_RELEASEGROUPID"),
        ItemKey::MusicBrainzArtistId => Some("MUSICBRAINZ_ARTISTID"),
        ItemKey::MusicBrainzReleaseArtistId => Some("MUSICBRAINZ_ALBUMARTISTID"),
        ItemKey::MusicBrainzWorkId => Some("MUSICBRAINZ_WORKID"),
        ItemKey::MusicBrainzReleaseType => Some("RELEASETYPE"),
        ItemKey::FlagCompilation => Some("COMPILATION"),
        ItemKey::FlagPodcast => Some("PODCAST"),
        ItemKey::OriginalFileName => Some("ORIGFILENAME"),
        ItemKey::OriginalMediaType => Some("MEDIATYPE"),
        ItemKey::EncodedBy => Some("ENCODEDBY"),
        ItemKey::EncoderSoftware => Some("ENCODER"),
        ItemKey::EncoderSettings => Some("ENCODERSETTINGS"),
        ItemKey::ReplayGainAlbumGain => Some("REPLAYGAIN_ALBUM_GAIN"),
        ItemKey::ReplayGainAlbumPeak => Some("REPLAYGAIN_ALBUM_PEAK"),
        ItemKey::ReplayGainTrackGain => Some("REPLAYGAIN_TRACK_GAIN"),
        ItemKey::ReplayGainTrackPeak => Some("REPLAYGAIN_TRACK_PEAK"),
        ItemKey::R128TrackGain => Some("R128_TRACK_GAIN"),
        ItemKey::R128AlbumGain => Some("R128_ALBUM_GAIN"),
        ItemKey::InitialKey => Some("INITIALKEY"),
        ItemKey::Mood => Some("MOOD"),
        ItemKey::Bpm | ItemKey::IntegerBpm => Some("BPM"),
        ItemKey::CopyrightMessage => Some("COPYRIGHT"),
        ItemKey::License => Some("LICENSE"),
        ItemKey::Language => Some("LANGUAGE"),
        ItemKey::Lyrics | ItemKey::UnsyncLyrics => Some("LYRICS"),
        ItemKey::Description => Some("DESCRIPTION"),
        ItemKey::AudioFileUrl => Some("WWWAUDIOFILE"),
        ItemKey::AudioSourceUrl => Some("WWWAUDIOSOURCE"),
        ItemKey::TrackArtistUrl => Some("WWWARTIST"),
        ItemKey::PublisherUrl => Some("WWWPUBLISHER"),
        ItemKey::Popularimeter => Some("RATING"),
        _ => None,
    }
}

pub fn extra_name_to_item_key(name: &str, tag_type: TagType) -> Option<ItemKey> {
    let norm = name.trim().to_ascii_uppercase();
    match norm.as_str() {
        "SUBTITLE" => Some(ItemKey::TrackSubtitle),
        "DISCSUBTITLE" | "SETSUBTITLE" => Some(ItemKey::SetSubtitle),
        "CONTENTGROUP" | "GROUPING" => Some(ItemKey::ContentGroup),
        "WORK" => Some(ItemKey::Work),
        "MOVEMENT" | "MOVEMENTNAME" => Some(ItemKey::Movement),
        "MOVEMENTNUMBER" => Some(ItemKey::MovementNumber),
        "MOVEMENTTOTAL" => Some(ItemKey::MovementTotal),
        "ORIGALBUM" => Some(ItemKey::OriginalAlbumTitle),
        "ORIGARTIST" => Some(ItemKey::OriginalArtist),
        "ORIGLYRICIST" => Some(ItemKey::OriginalLyricist),
        "ORIGYEAR" | "ORIGINALDATE" => Some(ItemKey::OriginalReleaseDate),
        "ALBUMSORT" => Some(ItemKey::AlbumTitleSortOrder),
        "ALBUMARTISTSORT" => Some(ItemKey::AlbumArtistSortOrder),
        "TITLESORT" => Some(ItemKey::TrackTitleSortOrder),
        "ARTISTSORT" => Some(ItemKey::TrackArtistSortOrder),
        "ARRANGER" => Some(ItemKey::Arranger),
        "WRITER" | "AUTHOR" => Some(ItemKey::Writer),
        "CONDUCTOR" => Some(ItemKey::Conductor),
        "DIRECTOR" => Some(ItemKey::Director),
        "ENGINEER" => Some(ItemKey::Engineer),
        "LYRICIST" => Some(ItemKey::Lyricist),
        "DJMIXER" => Some(ItemKey::MixDj),
        "MIXER" => Some(ItemKey::MixEngineer),
        "PERFORMER" => Some(ItemKey::Performer),
        "PRODUCER" => Some(ItemKey::Producer),
        "PUBLISHER" => Some(ItemKey::Publisher),
        "LABEL" | "ORGANIZATION" => Some(ItemKey::Label),
        "REMIXER" | "MIXARTIST" => Some(ItemKey::Remixer),
        "ISRC" => Some(ItemKey::Isrc),
        "BARCODE" => Some(ItemKey::Barcode),
        "CATALOGNUMBER" => Some(ItemKey::CatalogNumber),
        "RELEASECOUNTRY" => Some(ItemKey::ReleaseCountry),
        "ACOUSTID_ID" => Some(ItemKey::AcoustId),
        "ACOUSTID_FINGERPRINT" => Some(ItemKey::AcoustIdFingerprint),
        "MUSICBRAINZ_TRACKID" => Some(ItemKey::MusicBrainzRecordingId),
        "MUSICBRAINZ_RELEASETRACKID" => Some(ItemKey::MusicBrainzTrackId),
        "MUSICBRAINZ_ALBUMID" => Some(ItemKey::MusicBrainzReleaseId),
        "MUSICBRAINZ_RELEASEGROUPID" => Some(ItemKey::MusicBrainzReleaseGroupId),
        "MUSICBRAINZ_ARTISTID" => Some(ItemKey::MusicBrainzArtistId),
        "MUSICBRAINZ_ALBUMARTISTID" => Some(ItemKey::MusicBrainzReleaseArtistId),
        "MUSICBRAINZ_WORKID" => Some(ItemKey::MusicBrainzWorkId),
        "RELEASETYPE" => Some(ItemKey::MusicBrainzReleaseType),
        "COMPILATION" => Some(ItemKey::FlagCompilation),
        "PODCAST" => Some(ItemKey::FlagPodcast),
        "ORIGFILENAME" => Some(ItemKey::OriginalFileName),
        "MEDIATYPE" | "MEDIA" => Some(ItemKey::OriginalMediaType),
        "ENCODEDBY" => Some(ItemKey::EncodedBy),
        "ENCODER" => Some(ItemKey::EncoderSoftware),
        "ENCODERSETTINGS" => Some(ItemKey::EncoderSettings),
        "REPLAYGAIN_ALBUM_GAIN" => Some(ItemKey::ReplayGainAlbumGain),
        "REPLAYGAIN_ALBUM_PEAK" => Some(ItemKey::ReplayGainAlbumPeak),
        "REPLAYGAIN_TRACK_GAIN" => Some(ItemKey::ReplayGainTrackGain),
        "REPLAYGAIN_TRACK_PEAK" => Some(ItemKey::ReplayGainTrackPeak),
        "R128_TRACK_GAIN" => Some(ItemKey::R128TrackGain),
        "R128_ALBUM_GAIN" => Some(ItemKey::R128AlbumGain),
        "INITIALKEY" | "KEY" => Some(ItemKey::InitialKey),
        "MOOD" => Some(ItemKey::Mood),
        "BPM" => {
            if matches!(tag_type, TagType::Id3v2 | TagType::Mp4Ilst) {
                Some(ItemKey::IntegerBpm)
            } else {
                Some(ItemKey::Bpm)
            }
        }
        "COPYRIGHT" => Some(ItemKey::CopyrightMessage),
        "LICENSE" => Some(ItemKey::License),
        "LANGUAGE" => Some(ItemKey::Language),
        "LYRICS" | "UNSYNCEDLYRICS" => {
            if tag_type == TagType::Id3v2 {
                Some(ItemKey::UnsyncLyrics)
            } else {
                Some(ItemKey::Lyrics)
            }
        }
        "DESCRIPTION" => Some(ItemKey::Description),
        "WWWAUDIOFILE" => Some(ItemKey::AudioFileUrl),
        "WWWAUDIOSOURCE" => Some(ItemKey::AudioSourceUrl),
        "WWWARTIST" => Some(ItemKey::TrackArtistUrl),
        "WWWPUBLISHER" => Some(ItemKey::PublisherUrl),
        "RATING" => Some(ItemKey::Popularimeter),
        _ => ItemKey::from_key(tag_type, &norm)
            .or_else(|| ItemKey::from_key(TagType::VorbisComments, &norm)),
    }
}

pub fn common_extended_field_suggestions() -> &'static [&'static str] {
    &[
        "BPM",
        "ISRC",
        "BARCODE",
        "LABEL",
        "PUBLISHER",
        "CATALOGNUMBER",
        "MOOD",
        "INITIALKEY",
        "CONDUCTOR",
        "REMIXER",
        "PRODUCER",
        "LYRICIST",
        "DISCSUBTITLE",
        "COMPILATION",
        "COPYRIGHT",
        "LANGUAGE",
        "LYRICS",
        "RELEASECOUNTRY",
        "RELEASETYPE",
        "REPLAYGAIN_TRACK_GAIN",
        "REPLAYGAIN_ALBUM_GAIN",
        "MUSICBRAINZ_ALBUMID",
        "MUSICBRAINZ_ARTISTID",
        "MUSICBRAINZ_TRACKID",
    ]
}

#[derive(Debug, Clone, Default)]
pub struct ReadOptions {
    pub tag_config: TagConfig,
    pub field_mappings: Vec<FieldMappingRule>,
    pub list_chapters_as_files: bool,
    pub library_enabled: bool,
    pub library_include_dirs: Vec<PathBuf>,
    pub library_db_path: Option<PathBuf>,
}

fn map_source_field(family: TagFamily, raw: &str, rules: &[FieldMappingRule]) -> String {
    let trimmed = raw.trim();
    if let Some(rule) = rules
        .iter()
        .find(|r| r.tag_family == family && r.source_field.eq_ignore_ascii_case(trimmed))
    {
        return rule.target_field.trim().to_ascii_uppercase();
    }
    trimmed.to_ascii_uppercase()
}

fn reverse_map_field<'a>(
    family: TagFamily,
    canonical: &str,
    rules: &'a [FieldMappingRule],
) -> Option<&'a str> {
    rules
        .iter()
        .find(|r| r.tag_family == family && r.target_field.eq_ignore_ascii_case(canonical))
        .map(|r| r.source_field.trim())
        .filter(|s| !s.is_empty())
}

fn push_extra_unique(tags: &mut TagData, key: &str, value: &str) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return;
    }
    let norm = key.trim().to_ascii_uppercase();
    if norm.is_empty() {
        return;
    }
    let entry = tags.extra.entry(norm).or_default();
    let owned = trimmed.to_string();
    if !entry.contains(&owned) {
        entry.push(owned);
    }
}

fn apply_field_or_extra(tags: &mut TagData, canonical: &str, values: Vec<String>) {
    let cleaned: Vec<String> = values
        .into_iter()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect();
    if cleaned.is_empty() {
        return;
    }
    if let Some(fk) = crate::core::model::FieldKey::from_name(canonical) {
        tags.set(fk, cleaned.join(r"\\"));
    } else {
        for val in cleaned {
            push_extra_unique(tags, canonical, &val);
        }
    }
}

fn read_multi_joined(tag: &Tag, key: ItemKey) -> Option<String> {
    let vals: Vec<&str> = tag.get_strings(key).collect();
    if vals.is_empty() {
        None
    } else {
        Some(vals.join(r"\\"))
    }
}

fn read_generic_tag_into(
    tag: &Tag,
    family: Option<TagFamily>,
    rules: &[FieldMappingRule],
    tags: &mut TagData,
) {
    tags.title = read_multi_joined(tag, ItemKey::TrackTitle)
        .or_else(|| tag.title().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.artist = read_multi_joined(tag, ItemKey::TrackArtist)
        .or_else(|| tag.artist().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.album = read_multi_joined(tag, ItemKey::AlbumTitle)
        .or_else(|| tag.album().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.album_artist = read_multi_joined(tag, ItemKey::AlbumArtist).unwrap_or_default();
    tags.composer = read_multi_joined(tag, ItemKey::Composer).unwrap_or_default();
    tags.year = tag
        .date()
        .map(|d| d.to_string())
        .or_else(|| {
            tag.get_string(ItemKey::RecordingDate)
                .or_else(|| tag.get_string(ItemKey::Year))
                .map(str::to_owned)
        })
        .unwrap_or_default();
    tags.track = tag.track().map(|n| n.to_string()).unwrap_or_default();
    tags.track_total = tag.track_total().map(|n| n.to_string()).unwrap_or_default();
    tags.disc = tag.disk().map(|n| n.to_string()).unwrap_or_default();
    tags.disc_total = tag.disk_total().map(|n| n.to_string()).unwrap_or_default();
    tags.genre = read_multi_joined(tag, ItemKey::Genre)
        .or_else(|| tag.genre().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.comment = read_multi_joined(tag, ItemKey::Comment)
        .or_else(|| tag.comment().map(|s| s.into_owned()))
        .unwrap_or_default();

    let tag_type = tag.tag_type();
    for item in tag.items() {
        if let Some(extra_name) = item_key_to_extra_name(item.key())
            && let Some(txt) = item.value().text().or_else(|| item.value().locator())
            && !txt.is_empty()
        {
            let target = if let Some(fam) = family {
                let raw_name = item.key().map_key(tag_type).unwrap_or(extra_name);
                if rules.iter().any(|r| {
                    r.tag_family == fam && r.source_field.eq_ignore_ascii_case(raw_name)
                }) {
                    map_source_field(fam, raw_name, rules)
                } else {
                    extra_name.to_string()
                }
            } else {
                extra_name.to_string()
            };
            apply_field_or_extra(tags, &target, vec![txt.to_string()]);
        }
    }
}

fn read_id3v2_into(id3v2: &Id3v2Tag, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let generic = Tag::from(id3v2.clone());
    read_generic_tag_into(&generic, Some(TagFamily::Id3v2), rules, tags);

    for frame in id3v2.iter() {
        match frame {
            Frame::UserText(ut) => {
                let desc = ut.description.trim();
                if desc.is_empty() {
                    continue;
                }
                let mapped = map_source_field(TagFamily::Id3v2, desc, rules);
                let vals: Vec<String> = ut
                    .content
                    .split('\0')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !vals.is_empty() {
                    apply_field_or_extra(tags, &mapped, vals);
                }
            }
            Frame::Text(tf) => {
                let fid = tf.id().as_str();
                if let Some(rule) = rules.iter().find(|r| {
                    r.tag_family == TagFamily::Id3v2 && r.source_field.eq_ignore_ascii_case(fid)
                }) {
                    let vals: Vec<String> = tf
                        .value
                        .split('\0')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    apply_field_or_extra(tags, &rule.target_field.to_ascii_uppercase(), vals);
                }
            }
            Frame::Comment(cf) => {
                let desc = cf.description.trim();
                let content = cf.content.trim();
                if content.is_empty() {
                    continue;
                }
                let lang = std::str::from_utf8(&cf.language).unwrap_or("eng").to_ascii_uppercase();
                let raw_key = if desc.is_empty() {
                    if lang != "ENG" && !lang.trim().is_empty() {
                        format!("COMMENT:{lang}")
                    } else {
                        continue;
                    }
                } else if lang != "ENG" && !lang.trim().is_empty() {
                    format!("COMMENT:{lang}:{desc}")
                } else {
                    format!("COMMENT:{desc}")
                };
                let has_rule = rules.iter().any(|r| {
                    r.tag_family == TagFamily::Id3v2
                        && (r.source_field.eq_ignore_ascii_case(desc)
                            || r.source_field.eq_ignore_ascii_case(&raw_key))
                });
                let target = if has_rule {
                    if rules.iter().any(|r| {
                        r.tag_family == TagFamily::Id3v2
                            && r.source_field.eq_ignore_ascii_case(&raw_key)
                    }) {
                        map_source_field(TagFamily::Id3v2, &raw_key, rules)
                    } else {
                        map_source_field(TagFamily::Id3v2, desc, rules)
                    }
                } else {
                    raw_key.to_ascii_uppercase()
                };
                push_extra_unique(tags, &target, content);
            }
            Frame::UnsynchronizedText(uslt) => {
                let content = uslt.content.trim();
                if content.is_empty() {
                    continue;
                }
                let lang = std::str::from_utf8(&uslt.language)
                    .unwrap_or("eng")
                    .to_ascii_uppercase();
                let desc = uslt.description.trim();
                if !desc.is_empty() {
                    push_extra_unique(tags, &format!("UNSYNCEDLYRICS:{lang}:{desc}"), content);
                } else if lang != "ENG" && !lang.trim().is_empty() {
                    push_extra_unique(tags, &format!("UNSYNCEDLYRICS:{lang}"), content);
                } else {
                    push_extra_unique(tags, "LYRICS", content);
                }
            }
            Frame::UserUrl(wxxx) => {
                let url = wxxx.content.trim();
                if url.is_empty() {
                    continue;
                }
                let desc = wxxx.description.trim();
                let key = if desc.is_empty() {
                    "WXXX".to_string()
                } else {
                    format!("WXXX:{}", desc.to_ascii_uppercase())
                };
                push_extra_unique(tags, &key, url);
            }
            Frame::UniqueFileIdentifier(ufid) => {
                let owner = ufid.owner.trim();
                if !owner.is_empty() {
                    let hex_or_txt = match std::str::from_utf8(&ufid.identifier) {
                        Ok(s) if s.chars().all(|c| c.is_ascii_graphic() || c == ' ') => s.to_string(),
                        _ => ufid
                            .identifier
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<String>(),
                    };
                    push_extra_unique(tags, &format!("UFID:{}", owner.to_ascii_uppercase()), &hex_or_txt);
                }
            }
            Frame::Private(priv_f) => {
                let owner = priv_f.owner.trim();
                if !owner.is_empty() {
                    let preview = format!("({} bytes)", priv_f.private_data.len());
                    push_extra_unique(tags, &format!("PRIV:{}", owner.to_ascii_uppercase()), &preview);
                }
            }
            Frame::Binary(bf) if bf.id().as_str() == "GEOB" => {
                if let Ok(geob) =
                    GeneralEncapsulatedObject::parse(&bf.data, ParsingMode::Relaxed, bf.flags())
                {
                    let desc = geob
                        .descriptor
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .or(geob.file_name.as_deref())
                        .unwrap_or("OBJECT");
                    let info = format!(
                        "{} ({} bytes)",
                        geob.mime_type.as_deref().unwrap_or("application/octet-stream"),
                        geob.data.len()
                    );
                    push_extra_unique(tags, &format!("GEOB:{}", desc.to_ascii_uppercase()), &info);
                }
            }
            Frame::Popularimeter(popm) => {
                let email = popm.email.trim();
                let popm_val = format!("{email}|{}|{}", popm.rating, popm.counter);
                push_extra_unique(tags, "POPULARIMETER", &popm_val);
                if popm.counter > 0 {
                    push_extra_unique(tags, "PLAYCOUNTER", &popm.counter.to_string());
                }
                if popm.rating > 0 && !tags.extra.contains_key("RATING") {
                    push_extra_unique(tags, "RATING", &popm.rating.to_string());
                }
            }
            Frame::Binary(bf) if bf.id().as_str() == "SYLT" => {
                if let Ok(sylt) =
                    SynchronizedTextFrame::parse(&bf.data, ParsingMode::Relaxed, bf.flags())
                {
                    let lines: Vec<String> = sylt
                        .content
                        .iter()
                        .map(|(ms, txt)| {
                            let mins = ms / 60_000;
                            let secs = (ms % 60_000) / 1000;
                            let cs = (ms % 1000) / 10;
                            format!("[{mins:02}:{secs:02}.{cs:02}]{}", txt.trim())
                        })
                        .collect();
                    if !lines.is_empty() {
                        push_extra_unique(tags, "SYNCEDLYRICS", &lines.join("\n"));
                    }
                }
            }
            _ => {}
        }
    }

    generic.pictures().len()
}

fn is_standard_vorbis_key(key: &str) -> bool {
    matches!(
        key.trim().to_ascii_uppercase().as_str(),
        "TITLE"
            | "ARTIST"
            | "ALBUM"
            | "ALBUMARTIST"
            | "ALBUM ARTIST"
            | "COMPOSER"
            | "DATE"
            | "YEAR"
            | "TRACKNUMBER"
            | "TRACKNUM"
            | "TRACKTOTAL"
            | "TOTALTRACKS"
            | "DISCNUMBER"
            | "DISCTOTAL"
            | "TOTALDISCS"
            | "GENRE"
            | "COMMENT"
            | "METADATA_BLOCK_PICTURE"
            | "COVERART"
    )
}

fn read_vorbis_into(vc: &VorbisComments, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let generic = Tag::from(vc.clone());
    read_generic_tag_into(&generic, Some(TagFamily::Vorbis), rules, tags);

    for (k, v) in vc.items() {
        let trimmed_k = k.trim();
        if trimmed_k.is_empty() || v.trim().is_empty() {
            continue;
        }
        let mapped = map_source_field(TagFamily::Vorbis, trimmed_k, rules);
        let has_rule = rules.iter().any(|r| {
            r.tag_family == TagFamily::Vorbis && r.source_field.eq_ignore_ascii_case(trimmed_k)
        });
        if has_rule {
            apply_field_or_extra(tags, &mapped, vec![v.to_string()]);
            continue;
        }
        if is_standard_vorbis_key(trimmed_k) {
            continue;
        }
        let known = ItemKey::from_key(TagType::VorbisComments, trimmed_k)
            .and_then(item_key_to_extra_name);
        if known.is_none() {
            push_extra_unique(tags, &mapped, v);
        }
    }

    vc.pictures().len()
}

fn is_standard_ape_key(key: &str) -> bool {
    matches!(
        key.trim().to_ascii_uppercase().as_str(),
        "TITLE"
            | "ARTIST"
            | "ALBUM"
            | "ALBUM ARTIST"
            | "ALBUMARTIST"
            | "COMPOSER"
            | "YEAR"
            | "DATE"
            | "TRACK"
            | "DISC"
            | "GENRE"
            | "COMMENT"
            | "COVER ART (FRONT)"
            | "COVER ART (BACK)"
    )
}

fn read_ape_into(ape: &ApeTag, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let generic = Tag::from(ape.clone());
    read_generic_tag_into(&generic, Some(TagFamily::Ape), rules, tags);

    for item in ape {
        let key = item.key().trim();
        if key.is_empty() {
            continue;
        }
        let Some(txt) = item.value().text().or_else(|| item.value().locator()) else {
            continue;
        };
        let vals: Vec<String> = txt
            .split('\0')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if vals.is_empty() {
            continue;
        }
        let has_rule = rules
            .iter()
            .any(|r| r.tag_family == TagFamily::Ape && r.source_field.eq_ignore_ascii_case(key));
        let mapped = map_source_field(TagFamily::Ape, key, rules);
        if has_rule {
            apply_field_or_extra(tags, &mapped, vals);
            continue;
        }
        if is_standard_ape_key(key) {
            continue;
        }
        let known = ItemKey::from_key(TagType::Ape, key).and_then(item_key_to_extra_name);
        if known.is_none() {
            for v in vals {
                push_extra_unique(tags, &mapped, &v);
            }
        }
    }

    generic.pictures().len()
}

fn mp4_fourcc_to_extra(code: &str) -> Option<&'static str> {
    match code {
        "rtng" => Some("ITUNESADVISORY"),
        "stik" => Some("ITUNESMEDIATYPE"),
        "pgap" => Some("ITUNESGAPLESS"),
        "cnID" => Some("ITUNESCATALOGID"),
        "atID" => Some("ITUNESARTISTID"),
        "plID" => Some("ITUNESALBUMID"),
        "geID" => Some("ITUNESGENREID"),
        "sfID" => Some("ITUNESCOUNTRYID"),
        _ => None,
    }
}

fn extra_to_mp4_fourcc(name: &str) -> Option<([u8; 4], bool)> {
    match name.trim().to_ascii_uppercase().as_str() {
        "ITUNESADVISORY" => Some((*b"rtng", false)),
        "ITUNESMEDIATYPE" => Some((*b"stik", false)),
        "ITUNESGAPLESS" => Some((*b"pgap", true)),
        "ITUNESCATALOGID" => Some((*b"cnID", false)),
        "ITUNESARTISTID" => Some((*b"atID", false)),
        "ITUNESALBUMID" => Some((*b"plID", false)),
        "ITUNESGENREID" => Some((*b"geID", false)),
        "ITUNESCOUNTRYID" => Some((*b"sfID", false)),
        _ => None,
    }
}

fn read_ilst_into(ilst: &Ilst, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let generic = Tag::from(ilst.clone());
    read_generic_tag_into(&generic, Some(TagFamily::Mp4), rules, tags);

    for atom in ilst {
        let vals: Vec<String> = atom
            .data()
            .filter_map(|d| match d {
                AtomData::UTF8(s) | AtomData::UTF16(s) => {
                    let t = s.trim();
                    (!t.is_empty()).then(|| t.to_string())
                }
                AtomData::SignedInteger(v) => Some(v.to_string()),
                AtomData::UnsignedInteger(v) => Some(v.to_string()),
                AtomData::Bool(b) => Some(if *b { "1" } else { "0" }.to_string()),
                _ => None,
            })
            .collect();
        if vals.is_empty() {
            continue;
        }
        match atom.ident() {
            AtomIdent::Freeform { mean, name } => {
                let name_str = name.as_ref();
                let full = format!("----:{mean}:{name_str}");
                let has_rule = rules.iter().any(|r| {
                    r.tag_family == TagFamily::Mp4
                        && (r.source_field.eq_ignore_ascii_case(name_str)
                            || r.source_field.eq_ignore_ascii_case(&full))
                });
                let mapped = if rules.iter().any(|r| {
                    r.tag_family == TagFamily::Mp4 && r.source_field.eq_ignore_ascii_case(&full)
                }) {
                    map_source_field(TagFamily::Mp4, &full, rules)
                } else {
                    map_source_field(TagFamily::Mp4, name_str, rules)
                };
                if has_rule {
                    apply_field_or_extra(tags, &mapped, vals);
                    continue;
                }
                let known = ItemKey::from_key(TagType::Mp4Ilst, &full)
                    .and_then(item_key_to_extra_name)
                    .or_else(|| {
                        ItemKey::from_key(TagType::Mp4Ilst, name_str)
                            .and_then(item_key_to_extra_name)
                    });
                if known.is_none()
                    && crate::core::model::FieldKey::from_name(name_str).is_none()
                {
                    for v in vals {
                        push_extra_unique(tags, &mapped, &v);
                    }
                }
            }
            AtomIdent::Fourcc(fourcc) => {
                if let Ok(code) = std::str::from_utf8(fourcc.as_slice()) {
                    if let Some(rule) = rules.iter().find(|r| {
                        r.tag_family == TagFamily::Mp4 && r.source_field.eq_ignore_ascii_case(code)
                    }) {
                        apply_field_or_extra(tags, &rule.target_field.to_ascii_uppercase(), vals);
                    } else if let Some(extra_key) = mp4_fourcc_to_extra(code) {
                        for v in vals {
                            push_extra_unique(tags, extra_key, &v);
                        }
                    }
                }
            }
        }
    }

    generic.pictures().len()
}

pub fn read_track(path: &Path, id: u64) -> Result<Track, String> {
    read_track_with_options(path, id, &ReadOptions::default())
}

fn format_system_time(st: std::io::Result<std::time::SystemTime>) -> String {
    let Ok(time) = st else {
        return String::new();
    };
    let Ok(dur) = time.duration_since(std::time::UNIX_EPOCH) else {
        return String::new();
    };
    let secs = dur.as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    // Howard Hinnant civil_from_days (UTC)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{min:02}:{sec:02}")
}

fn detect_mpeg_vbr_and_mode(path: &Path) -> (Option<bool>, Option<String>) {
    use std::io::Read;
    let Ok(mut f) = fs::File::open(path) else {
        return (None, None);
    };
    let mut buf = vec![0u8; 65536];
    let Ok(n) = f.read(&mut buf) else {
        return (None, None);
    };
    let slice = &buf[..n];
    let mut pos = 0usize;
    if slice.len() >= 10 && &slice[0..3] == b"ID3" {
        let sz = ((slice[6] as usize & 0x7f) << 21)
            | ((slice[7] as usize & 0x7f) << 14)
            | ((slice[8] as usize & 0x7f) << 7)
            | (slice[9] as usize & 0x7f);
        pos = (10 + sz).min(slice.len());
    }
    let head = &slice[pos..slice.len().min(pos + 4096)];
    let is_vbr = if head.windows(4).any(|w| w == b"Xing" || w == b"VBRI") {
        Some(true)
    } else {
        Some(false)
    };
    let mut mode = None;
    for i in 0..head.len().saturating_sub(4) {
        if head[i] == 0xFF && (head[i + 1] & 0xE0) == 0xE0 {
            let layer = (head[i + 1] >> 1) & 0x03;
            let br_idx = (head[i + 2] >> 4) & 0x0F;
            let sr_idx = (head[i + 2] >> 2) & 0x03;
            if layer != 0 && br_idx != 0x0F && sr_idx != 0x03 {
                let ch_mode = (head[i + 3] >> 6) & 0x03;
                mode = Some(
                    match ch_mode {
                        0 => "Stereo",
                        1 => "Joint Stereo",
                        2 => "Dual Channel",
                        _ => "Mono",
                    }
                    .to_string(),
                );
                break;
            }
        }
    }
    (is_vbr, mode)
}

fn detect_vbr(path: &Path, file_type: FileType) -> Option<bool> {
    match file_type {
        FileType::Flac | FileType::WavPack | FileType::Ape | FileType::Vorbis | FileType::Opus => {
            Some(true)
        }
        FileType::Wav | FileType::Aiff | FileType::Dsf | FileType::Dff => Some(false),
        FileType::Mpeg => detect_mpeg_vbr_and_mode(path).0,
        _ => None,
    }
}

fn detect_channel_mode(path: &Path, file_type: FileType, channels: Option<u8>) -> Option<String> {
    if file_type == FileType::Mpeg
        && let (_, Some(mode)) = detect_mpeg_vbr_and_mode(path)
    {
        return Some(mode);
    }
    match channels {
        Some(1) => Some("Mono".to_string()),
        Some(2) => Some("Stereo".to_string()),
        Some(n) if n > 2 => Some("Multichannel".to_string()),
        _ => None,
    }
}

pub fn read_track_with_options(
    path: &Path,
    id: u64,
    opts: &ReadOptions,
) -> Result<Track, String> {
    let meta = fs::metadata(path).ok();
    let file_size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let file_mod_date = meta
        .as_ref()
        .map(|m| format_system_time(m.modified()))
        .unwrap_or_default();
    let file_create_date = meta
        .as_ref()
        .map(|m| format_system_time(m.created()))
        .unwrap_or_default();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();

    if is_asf_path(path) {
        let (tags, covers, properties) =
            crate::core::asf::read_asf_tags_with_mappings(path, &opts.field_mappings)?;
        let cover_count = covers.len();
        return Ok(Track {
            id,
            path: path.to_path_buf(),
            file_name,
            original_tags: tags.clone(),
            current_tags: tags,
            original_has_cover: cover_count > 0,
            original_cover_count: cover_count,
            cover_edit: CoverEdit::Unchanged { cover_count },
            properties,
            tag_summary: "WMA".to_string(),
            tag_read: "ASF".to_string(),
            file_size_bytes,
            file_mod_date,
            file_create_date,
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        });
    }

    if is_matroska_path(path) {
        let (tags, covers, properties, _chapters) =
            crate::core::matroska::read_matroska_tags_with_mappings(path, &opts.field_mappings)?;
        let cover_count = covers.len();
        return Ok(Track {
            id,
            path: path.to_path_buf(),
            file_name,
            original_tags: tags.clone(),
            current_tags: tags,
            original_has_cover: cover_count > 0,
            original_cover_count: cover_count,
            cover_edit: CoverEdit::Unchanged { cover_count },
            properties,
            tag_summary: "Matroska".to_string(),
            tag_read: "Matroska".to_string(),
            file_size_bytes,
            file_mod_date,
            file_create_date,
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        });
    }

    if crate::core::ape_ext::is_ape_ext_path(path) {
        let (tags, covers, properties, tag_summary, tag_read) =
            crate::core::ape_ext::read_ape_ext_tags(path, &opts.tag_config, &opts.field_mappings)?;
        let cover_count = covers.len();
        return Ok(Track {
            id,
            path: path.to_path_buf(),
            file_name,
            original_tags: tags.clone(),
            current_tags: tags,
            original_has_cover: cover_count > 0,
            original_cover_count: cover_count,
            cover_edit: CoverEdit::Unchanged { cover_count },
            properties,
            tag_summary,
            tag_read,
            file_size_bytes,
            file_mod_date,
            file_create_date,
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        });
    }

    let probe = Probe::open(path)
        .map_err(|e| format!("Failed to open file ({}): {e}", path.display()))?
        .guess_file_type()
        .map_err(|e| format!("Failed to probe file ({}): {e}", path.display()))?;

    let parse_opts = ParseOptions::new();
    let file_type = probe.file_type();
    let mut tags = TagData::default();
    let mut cover_count = 0usize;
    let mut present_types: Vec<&str> = Vec::new();
    let mut tag_read = String::new();
    let tagged_file_opt: Option<TaggedFile>;

    match file_type {
        Some(FileType::Mpeg) => {
            let mut r = probe.into_inner();
            let mpeg = MpegFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP3 ({}): {e}", path.display()))?;
            if mpeg.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if mpeg.ape().is_some() {
                present_types.push("APEv2");
            }
            if mpeg.id3v1().is_some() {
                present_types.push("ID3v1");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = mpeg.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.ape
                && let Some(ape) = mpeg.ape()
            {
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = mpeg.id3v1()
            {
                let generic = Tag::from(id3v1.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(mpeg.into());
        }
        Some(FileType::Flac) => {
            let mut r = probe.into_inner();
            let flac = FlacFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read FLAC ({}): {e}", path.display()))?;
            if flac.vorbis_comments().is_some() {
                present_types.push("Vorbis");
            }
            if flac.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if let Some(vc) = flac.vorbis_comments() {
                read_vorbis_into(vc, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v2
                && let Some(id3v2) = flac.id3v2()
            {
                read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            }
            cover_count = flac.pictures().len();
            tagged_file_opt = Some(flac.into());
        }
        Some(FileType::Vorbis) => {
            let mut r = probe.into_inner();
            let vf = VorbisFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Vorbis ({}): {e}", path.display()))?;
            present_types.push("Vorbis");
            cover_count = read_vorbis_into(vf.vorbis_comments(), &opts.field_mappings, &mut tags);
            tagged_file_opt = Some(vf.into());
        }
        Some(FileType::Opus) => {
            let mut r = probe.into_inner();
            let of = OpusFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Opus ({}): {e}", path.display()))?;
            present_types.push("Vorbis");
            cover_count = read_vorbis_into(of.vorbis_comments(), &opts.field_mappings, &mut tags);
            tagged_file_opt = Some(of.into());
        }
        Some(FileType::Speex) => {
            let mut r = probe.into_inner();
            let sf = SpeexFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Speex ({}): {e}", path.display()))?;
            present_types.push("Vorbis");
            cover_count = read_vorbis_into(sf.vorbis_comments(), &opts.field_mappings, &mut tags);
            tagged_file_opt = Some(sf.into());
        }
        Some(FileType::Mp4) => {
            let mut r = probe.into_inner();
            let mp4 = Mp4File::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP4 ({}): {e}", path.display()))?;
            if let Some(ilst) = mp4.ilst() {
                present_types.push("MP4");
                cover_count = read_ilst_into(ilst, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(mp4.into());
        }
        Some(FileType::Ape) => {
            let mut r = probe.into_inner();
            let ape_f = ApeFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read APE ({}): {e}", path.display()))?;
            if ape_f.ape().is_some() {
                present_types.push("APEv2");
            }
            if ape_f.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if ape_f.id3v1().is_some() {
                present_types.push("ID3v1");
            }
            if opts.tag_config.read.ape
                && let Some(ape) = ape_f.ape()
            {
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v2
                && let Some(id3v2) = ape_f.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = ape_f.id3v1()
            {
                let generic = Tag::from(id3v1.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(ape_f.into());
        }
        Some(FileType::WavPack) => {
            let mut r = probe.into_inner();
            let wv = WavPackFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read WavPack ({}): {e}", path.display()))?;
            if wv.ape().is_some() {
                present_types.push("APEv2");
            }
            if wv.id3v1().is_some() {
                present_types.push("ID3v1");
            }
            if opts.tag_config.read.ape
                && let Some(ape) = wv.ape()
            {
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = wv.id3v1()
            {
                let generic = Tag::from(id3v1.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(wv.into());
        }
        Some(FileType::Mpc) => {
            let mut r = probe.into_inner();
            let mpc = MpcFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MPC ({}): {e}", path.display()))?;
            if mpc.ape().is_some() {
                present_types.push("APEv2");
            }
            if mpc.id3v1().is_some() {
                present_types.push("ID3v1");
            }
            if opts.tag_config.read.ape
                && let Some(ape) = mpc.ape()
            {
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = mpc.id3v1()
            {
                let generic = Tag::from(id3v1.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(mpc.into());
        }
        Some(FileType::Wav) => {
            let mut r = probe.into_inner();
            let wav = WavFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read WAV ({}): {e}", path.display()))?;
            if wav.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if wav.riff_info().is_some() {
                present_types.push("RIFF");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = wav.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if let Some(riff) = wav.riff_info() {
                let generic = Tag::from(riff.clone());
                read_generic_tag_into(
                    &generic,
                    Some(TagFamily::Riff),
                    &opts.field_mappings,
                    &mut tags,
                );
            }
            tagged_file_opt = Some(wav.into());
        }
        Some(FileType::Aiff) => {
            let mut r = probe.into_inner();
            let aiff = AiffFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read AIFF ({}): {e}", path.display()))?;
            if aiff.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if aiff.text_chunks().is_some() {
                present_types.push("AIFF");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = aiff.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if let Some(chunks) = aiff.text_chunks() {
                let generic = Tag::from(chunks.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(aiff.into());
        }
        Some(FileType::Dsf) => {
            let mut r = probe.into_inner();
            let dsf = DsfFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DSF ({}): {e}", path.display()))?;
            if dsf.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = dsf.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(dsf.into());
        }
        Some(FileType::Dff) => {
            let mut r = probe.into_inner();
            let dff = DffFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DFF ({}): {e}", path.display()))?;
            if dff.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if dff.text_chunks().is_some() {
                present_types.push("DFF");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = dff.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if let Some(chunks) = dff.text_chunks() {
                let generic = Tag::from(chunks.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(dff.into());
        }
        Some(FileType::Aac) => {
            let mut r = probe.into_inner();
            let aac = AacFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read AAC ({}): {e}", path.display()))?;
            if aac.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if aac.id3v1().is_some() {
                present_types.push("ID3v1");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = aac.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = aac.id3v1()
            {
                let generic = Tag::from(id3v1.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(aac.into());
        }
        _ => {
            let tf = probe
                .read()
                .map_err(|e| format!("Failed to read tags ({}): {e}", path.display()))?;
            for t in tf.tags() {
                present_types.push(tag_type_label(t.tag_type()));
            }
            if let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) {
                tag_read = tag_type_label(tag.tag_type()).to_string();
                read_generic_tag_into(tag, None, &opts.field_mappings, &mut tags);
                cover_count = tag.pictures().len();
            }
            tagged_file_opt = Some(tf);
        }
    }

    let tf = tagged_file_opt.ok_or_else(|| "Unreadable audio file.".to_string())?;
    let props = tf.properties();
    let properties = AudioProperties {
        duration_secs: props.duration().as_secs(),
        bitrate_kbps: props.audio_bitrate().or_else(|| props.overall_bitrate()),
        sample_rate_hz: props.sample_rate(),
        channels: props.channels(),
        bit_depth: props.bit_depth(),
        is_vbr: detect_vbr(path, tf.file_type()),
        channel_mode: detect_channel_mode(path, tf.file_type(), props.channels()),
        format_name: format_label(tf.file_type()),
    };

    let tag_summary = if present_types.is_empty() {
        "-".to_string()
    } else {
        present_types.join(", ")
    };
    if tag_read.is_empty() && !present_types.is_empty() {
        tag_read = present_types[0].to_string();
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();

    Ok(Track {
        id,
        path: path.to_path_buf(),
        file_name,
        original_tags: tags.clone(),
        current_tags: tags,
        original_has_cover: cover_count > 0,
        original_cover_count: cover_count,
        cover_edit: CoverEdit::Unchanged { cover_count },
        properties,
        tag_summary,
        tag_read,
        file_size_bytes,
        file_mod_date,
        file_create_date,
        subsong_index: None,
        subsong_count: None,
        last_error: None,
    })
}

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
        crate::core::matroska::read_matroska_tags(path)
            .map(|(_, _, _, ch)| ch)
            .unwrap_or_default()
    } else if is_mp4_path(path) {
        crate::core::matroska::extract_mp4_chapters(path)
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

pub fn read_covers_from_disk(path: &Path) -> Result<Vec<CoverArt>, String> {
    if is_asf_path(path) {
        let (_, mut covers, _) = crate::core::asf::read_asf_tags(path)?;
        covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
        return Ok(covers);
    }
    if is_matroska_path(path) {
        let (_, mut covers, _, _) = crate::core::matroska::read_matroska_tags(path)?;
        covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
        return Ok(covers);
    }
    if crate::core::ape_ext::is_ape_ext_path(path) {
        let (_, mut covers, _, _, _) =
            crate::core::ape_ext::read_ape_ext_tags(path, &TagConfig::default(), &[])?;
        covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
        return Ok(covers);
    }

    let tagged_file = Probe::open(path)
        .map_err(|e| format!("Failed to open cover ({}): {e}", path.display()))?
        .read()
        .map_err(|e| format!("Failed to read cover ({}): {e}", path.display()))?;

    let Some(tag) = tagged_file.primary_tag().or_else(|| tagged_file.first_tag()) else {
        return Ok(Vec::new());
    };

    let mut covers: Vec<CoverArt> = tag
        .pictures()
        .iter()
        .map(|p| {
            let mime = p
                .mime_type()
                .map(|m| m.as_str().to_string())
                .unwrap_or_else(|| "image/jpeg".to_string());
            let desc = p.description().unwrap_or("").to_string();
            CoverArt::from_bytes_full(
                CoverKind::from_lofty(p.pic_type()),
                mime,
                desc,
                p.data().to_vec(),
            )
        })
        .collect();

    // Put front cover first for intuitive display.
    covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
    Ok(covers)
}

pub fn read_cover_from_disk(path: &Path) -> Result<Option<CoverArt>, String> {
    Ok(read_covers_from_disk(path)?.into_iter().next())
}

pub fn load_cover_from_image_file(path: &Path) -> Result<CoverArt, String> {
    load_cover_from_image_file_typed(path, CoverKind::Front)
}

pub fn load_cover_from_image_file_typed(path: &Path, pic_type: CoverKind) -> Result<CoverArt, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read image: {e}"))?;
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };

    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("Invalid or unsupported image file: {e}"))?;

    Ok(CoverArt {
        pic_type,
        mime_type: mime.to_string(),
        description: String::new(),
        data: std::sync::Arc::new(bytes),
        width: Some(img.width()),
        height: Some(img.height()),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CoverTargetFormat {
    #[default]
    KeepOriginal,
    Jpeg,
    Png,
}

impl CoverTargetFormat {
    pub fn label(self) -> &'static str {
        match self {
            CoverTargetFormat::KeepOriginal => "Keep original format",
            CoverTargetFormat::Jpeg => "JPEG (.jpg)",
            CoverTargetFormat::Png => "PNG (.png)",
        }
    }
}

pub fn adjust_cover_image_fmt(
    art: &CoverArt,
    max_dim: Option<u32>,
    target_format: CoverTargetFormat,
    jpeg_quality: u8,
) -> Result<CoverArt, String> {
    let mut img = image::load_from_memory(&art.data)
        .map_err(|e| format!("Failed to decode cover image: {e}"))?;

    let mut changed = false;
    if let Some(limit) = max_dim
        && limit > 0
        && (img.width() > limit || img.height() > limit)
    {
        img = img.resize(limit, limit, image::imageops::FilterType::Lanczos3);
        changed = true;
    }

    let need_reencode = match target_format {
        CoverTargetFormat::KeepOriginal => changed,
        CoverTargetFormat::Jpeg => changed || art.mime_type != "image/jpeg",
        CoverTargetFormat::Png => changed || art.mime_type != "image/png",
    };
    if !need_reencode {
        return Ok(art.clone());
    }

    let mut buf = Vec::new();
    let mime = match target_format {
        CoverTargetFormat::Jpeg => {
            let rgb = img.to_rgb8();
            let mut cursor = Cursor::new(&mut buf);
            let encoder = JpegEncoder::new_with_quality(&mut cursor, jpeg_quality.clamp(30, 100));
            rgb.write_with_encoder(encoder)
                .map_err(|e| format!("JPEG encode failed: {e}"))?;
            "image/jpeg".to_string()
        }
        CoverTargetFormat::Png => {
            let mut cursor = Cursor::new(&mut buf);
            img.write_to(&mut cursor, ImageFormat::Png)
                .map_err(|e| format!("PNG encode failed: {e}"))?;
            "image/png".to_string()
        }
        CoverTargetFormat::KeepOriginal => {
            if art.mime_type == "image/jpeg" {
                let rgb = img.to_rgb8();
                let mut cursor = Cursor::new(&mut buf);
                let encoder = JpegEncoder::new_with_quality(&mut cursor, jpeg_quality.clamp(30, 100));
                rgb.write_with_encoder(encoder)
                    .map_err(|e| format!("JPEG encode failed: {e}"))?;
                "image/jpeg".to_string()
            } else {
                let fmt = match art.mime_type.as_str() {
                    "image/png" => ImageFormat::Png,
                    "image/webp" => ImageFormat::WebP,
                    "image/gif" => ImageFormat::Gif,
                    "image/bmp" => ImageFormat::Bmp,
                    _ => ImageFormat::Png,
                };
                let mut cursor = Cursor::new(&mut buf);
                img.write_to(&mut cursor, fmt)
                    .map_err(|e| format!("Image encode failed: {e}"))?;
                art.mime_type.clone()
            }
        }
    };

    Ok(CoverArt {
        pic_type: art.pic_type,
        mime_type: mime,
        description: art.description.clone(),
        data: std::sync::Arc::new(buf),
        width: Some(img.width()),
        height: Some(img.height()),
    })
}

/// Simple case-insensitive glob match supporting `*` and `?` wildcards.
pub fn wildcard_matches_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Resolves an image path (direct or `*`/`?` glob inside `track_dir`, sorted alphabetically) for cover import.
pub fn resolve_cover_import_path(track_dir: &Path, pattern: &str) -> Option<PathBuf> {
    let pat = pattern.trim();
    if pat.is_empty() {
        return None;
    }
    let direct = if Path::new(pat).is_absolute() {
        PathBuf::from(pat)
    } else {
        track_dir.join(pat)
    };
    if direct.is_file() {
        return Some(direct);
    }
    if pat.contains(['*', '?']) {
        let pat_path = Path::new(pat);
        let search_dir = match pat_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            Some(rel) if rel.is_absolute() => rel.to_path_buf(),
            Some(rel) => track_dir.join(rel),
            None => track_dir.to_path_buf(),
        };
        let file_glob = pat_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(pat);
        if let Ok(entries) = std::fs::read_dir(&search_dir) {
            let mut candidates: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|name| {
                                let low = name.to_ascii_lowercase();
                                let is_img = ["jpg", "jpeg", "png", "webp", "bmp", "gif"]
                                    .iter()
                                    .any(|ext| low.ends_with(&format!(".{ext}")));
                                is_img && wildcard_matches_ci(file_glob, name)
                            })
                })
                .collect();
            candidates.sort();
            return candidates.into_iter().next();
        }
    }
    None
}

/// Resizes/re-encodes `art` and optionally shrinks JPEG quality and/or scale to stay within `max_size_kb`.
pub fn adjust_cover_image_with_budget(
    art: &CoverArt,
    max_dim: Option<u32>,
    target_format: CoverTargetFormat,
    jpeg_quality: u8,
    max_size_kb: Option<u32>,
) -> Result<CoverArt, String> {
    let mut current = adjust_cover_image_fmt(art, max_dim, target_format, jpeg_quality)?;
    let Some(kb) = max_size_kb.filter(|&k| k > 0) else {
        return Ok(current);
    };
    let budget = (kb as usize) * 1024;
    if current.data.len() <= budget {
        return Ok(current);
    }

    let img = image::load_from_memory(&current.data)
        .map_err(|e| format!("Failed to decode cover image: {e}"))?;
    let mut w = img.width();
    let mut h = img.height();

    // First try stepping JPEG quality down, then progressively scale down dimensions if still over budget.
    for scale_round in 0..5 {
        let candidate_img = if scale_round == 0 {
            img.clone()
        } else {
            w = ((w as f32) * 0.82).round().max(64.0) as u32;
            h = ((h as f32) * 0.82).round().max(64.0) as u32;
            img.resize(w, h, image::imageops::FilterType::Lanczos3)
        };
        let start_q = jpeg_quality.min(85);
        for q in [start_q, 75, 65, 55, 45, 35, 30] {
            if q > jpeg_quality && scale_round == 0 {
                continue;
            }
            let mut buf = Vec::new();
            let rgb = candidate_img.to_rgb8();
            let mut cursor = Cursor::new(&mut buf);
            let encoder = JpegEncoder::new_with_quality(&mut cursor, q.clamp(30, 100));
            rgb.write_with_encoder(encoder)
                .map_err(|e| format!("JPEG encode failed: {e}"))?;
            current = CoverArt {
                pic_type: art.pic_type,
                mime_type: "image/jpeg".to_string(),
                description: art.description.clone(),
                data: std::sync::Arc::new(buf),
                width: Some(candidate_img.width()),
                height: Some(candidate_img.height()),
            };
            if current.data.len() <= budget {
                return Ok(current);
            }
        }
    }
    Ok(current)
}

pub fn adjust_cover_image(
    art: &CoverArt,
    max_dim: Option<u32>,
    to_jpeg: bool,
    jpeg_quality: u8,
) -> Result<CoverArt, String> {
    let target = if to_jpeg {
        CoverTargetFormat::Jpeg
    } else {
        CoverTargetFormat::KeepOriginal
    };
    adjust_cover_image_fmt(art, max_dim, target, jpeg_quality)
}

pub fn copy_cover_to_clipboard(art: &CoverArt) -> Result<(), String> {
    let img = image::load_from_memory(&art.data)
        .map_err(|e| format!("Failed to decode cover image: {e}"))?
        .to_rgba8();
    let (w, h) = img.dimensions();
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {e}"))?;
    cb.set_image(arboard::ImageData {
        width: w as usize,
        height: h as usize,
        bytes: std::borrow::Cow::Owned(img.into_raw()),
    })
    .map_err(|e| format!("Failed to copy image to clipboard: {e}"))
}

pub fn paste_cover_from_clipboard(pic_type: CoverKind) -> Result<CoverArt, String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {e}"))?;
    let img_data = cb
        .get_image()
        .map_err(|e| format!("No image found in clipboard: {e}"))?;
    let w = img_data.width as u32;
    let h = img_data.height as u32;
    let rgba = image::RgbaImage::from_raw(w, h, img_data.bytes.into_owned())
        .ok_or_else(|| "Invalid clipboard image buffer.".to_string())?;
    let mut png_bytes = Vec::new();
    let mut cursor = Cursor::new(&mut png_bytes);
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|e| format!("Failed to encode clipboard image: {e}"))?;
    Ok(CoverArt {
        pic_type,
        mime_type: "image/png".to_string(),
        description: String::new(),
        data: std::sync::Arc::new(png_bytes),
        width: Some(w),
        height: Some(h),
    })
}

fn apply_multi_string_field(tag: &mut Tag, key: ItemKey, value: &str, single_set: impl FnOnce(&mut Tag, String), remove: impl FnOnce(&mut Tag)) {
    let parts: Vec<String> = value
        .split(r"\\")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        remove(tag);
    } else if parts.len() == 1 {
        single_set(tag, parts.into_iter().next().unwrap());
    } else {
        tag.remove_key(key);
        for part in parts {
            tag.push(TagItem::new(key, ItemValue::Text(part)));
        }
    }
}

fn parse_u32_field(value: &str) -> Result<Option<u32>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<u32>()
        .map(Some)
        .map_err(|_| format!("Invalid number: '{trimmed}'"))
}

#[derive(Debug, Clone, Default)]
pub struct SaveOptions {
    pub use_id3v23: bool,
    pub remove_others: bool,
    pub tag_config: TagConfig,
    pub preserve_mtime: bool,
    pub field_mappings: Vec<FieldMappingRule>,
    pub library_db_path: Option<PathBuf>,
}

impl SaveOptions {
    pub fn effective_id3v2_encoding(&self) -> Id3v2Encoding {
        if self.tag_config.id3v2_encoding != Id3v2Encoding::V24Utf8 {
            self.tag_config.id3v2_encoding
        } else if self.use_id3v23 {
            Id3v2Encoding::V23Utf16
        } else {
            Id3v2Encoding::V24Utf8
        }
    }

    pub fn effective_text_encoding(&self) -> TextEncoding {
        match self.effective_id3v2_encoding() {
            Id3v2Encoding::V24Utf8 => TextEncoding::UTF8,
            Id3v2Encoding::V23Utf16 => TextEncoding::UTF16,
            Id3v2Encoding::V23Iso8859_1 => TextEncoding::Latin1,
        }
    }
}

pub fn save_track(track: &Track) -> Result<(), String> {
    save_track_with_options(track, SaveOptions::default())
}

fn populate_generic_tag(
    tag: &mut Tag,
    track: &Track,
    family: Option<TagFamily>,
    rules: &[FieldMappingRule],
    include_pictures: bool,
) -> Result<Vec<(String, Vec<String>)>, String> {
    let tag_type = tag.tag_type();
    let tags = &track.current_tags;

    apply_multi_string_field(
        tag,
        ItemKey::TrackTitle,
        &tags.title,
        |t, v| t.set_title(v),
        |t| t.remove_title(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::TrackArtist,
        &tags.artist,
        |t, v| t.set_artist(v),
        |t| t.remove_artist(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::AlbumTitle,
        &tags.album,
        |t, v| t.set_album(v),
        |t| t.remove_album(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::AlbumArtist,
        &tags.album_artist,
        |t, v| {
            t.insert_text(ItemKey::AlbumArtist, v);
        },
        |t| t.remove_key(ItemKey::AlbumArtist),
    );
    apply_multi_string_field(
        tag,
        ItemKey::Composer,
        &tags.composer,
        |t, v| {
            t.insert_text(ItemKey::Composer, v);
        },
        |t| t.remove_key(ItemKey::Composer),
    );
    apply_multi_string_field(
        tag,
        ItemKey::Genre,
        &tags.genre,
        |t, v| t.set_genre(v),
        |t| t.remove_genre(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::Comment,
        &tags.comment,
        |t, v| t.set_comment(v),
        |t| t.remove_comment(),
    );

    let year_trimmed = tags.year.trim();
    if year_trimmed.is_empty() {
        tag.remove_date();
        tag.remove_key(ItemKey::Year);
        tag.remove_key(ItemKey::RecordingDate);
    } else if let Ok(ts) = year_trimmed.parse::<Timestamp>()
        && ts.year > 0
    {
        tag.set_date(ts);
    } else {
        tag.insert_text(ItemKey::RecordingDate, year_trimmed.to_string());
    }

    match parse_u32_field(&tags.track)? {
        Some(n) => tag.set_track(n),
        None => tag.remove_track(),
    }
    match parse_u32_field(&tags.track_total)? {
        Some(n) => tag.set_track_total(n),
        None => tag.remove_track_total(),
    }
    match parse_u32_field(&tags.disc)? {
        Some(n) => tag.set_disk(n),
        None => tag.remove_disk(),
    }
    match parse_u32_field(&tags.disc_total)? {
        Some(n) => tag.set_disk_total(n),
        None => tag.remove_disk_total(),
    }

    let mut keys_to_sync: BTreeSet<String> = track.original_tags.extra.keys().cloned().collect();
    keys_to_sync.extend(tags.extra.keys().cloned());

    let mut unmapped_custom: Vec<(String, Vec<String>)> = Vec::new();
    for key_name in keys_to_sync {
        let raw_target = family
            .and_then(|fam| reverse_map_field(fam, &key_name, rules))
            .unwrap_or(&key_name);
        let vals = tags.extra.get(&key_name).cloned().unwrap_or_default();

        if let Some(item_key) = extra_name_to_item_key(raw_target, tag_type)
            .filter(|ik| ik.map_key(tag_type).is_some() || tag_type == TagType::VorbisComments)
        {
            tag.remove_key(item_key);
            if matches!(item_key, ItemKey::Bpm | ItemKey::IntegerBpm) {
                tag.remove_key(ItemKey::Bpm);
                tag.remove_key(ItemKey::IntegerBpm);
            }
            if matches!(item_key, ItemKey::Lyrics | ItemKey::UnsyncLyrics) {
                tag.remove_key(ItemKey::Lyrics);
                tag.remove_key(ItemKey::UnsyncLyrics);
            }
            for val in &vals {
                let trimmed = val.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if item_key == ItemKey::IntegerBpm
                    && let Ok(float_bpm) = trimmed.parse::<f64>()
                {
                    let int_bpm = float_bpm.round() as u32;
                    tag.push(TagItem::new(
                        ItemKey::IntegerBpm,
                        ItemValue::Text(int_bpm.to_string()),
                    ));
                } else {
                    tag.push(TagItem::new(item_key, ItemValue::Text(trimmed.to_string())));
                }
            }
        } else {
            unmapped_custom.push((raw_target.to_string(), vals));
        }
    }

    if include_pictures && let CoverEdit::Modified(covers) = &track.cover_edit {
        while !tag.pictures().is_empty() {
            tag.remove_picture(0);
        }
        for art in covers {
            let mut builder = Picture::unchecked(art.data.as_ref().clone())
                .pic_type(art.pic_type.to_lofty())
                .mime_type(MimeType::from_str(&art.mime_type));
            if !art.description.is_empty() {
                builder = builder.description(art.description.clone());
            }
            tag.push_picture(builder.build());
        }
    }

    Ok(unmapped_custom)
}

fn set_frame_text_encoding(frame: &mut Frame<'_>, enc: TextEncoding) {
    match frame {
        Frame::Text(f) => f.encoding = enc,
        Frame::UserText(f) => f.encoding = enc,
        Frame::Comment(f) => f.encoding = enc,
        Frame::UnsynchronizedText(f) => f.encoding = enc,
        Frame::Timestamp(f) => f.encoding = enc,
        Frame::Picture(f) => f.encoding = enc,
        Frame::Ownership(f) => f.encoding = enc,
        _ => {}
    }
}

fn parse_lrc_line_to_ms(line: &str) -> Option<(u32, String)> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix('[')?;
    let (ts, lyric) = rest.split_once(']')?;
    let (min_s, sec_part) = ts.split_once(':')?;
    let mins: u32 = min_s.trim().parse().ok()?;
    let (secs, ms_part): (u32, u32) = if let Some((s, frac)) = sec_part.split_once('.') {
        let sec_val: u32 = s.trim().parse().ok()?;
        let frac_trimmed = frac.trim();
        let ms_val: u32 = match frac_trimmed.len() {
            0 => 0,
            1 => frac_trimmed.parse::<u32>().ok()? * 100,
            2 => frac_trimmed.parse::<u32>().ok()? * 10,
            _ => frac_trimmed[..3].parse::<u32>().ok()?,
        };
        (sec_val, ms_val)
    } else {
        (sec_part.trim().parse().ok()?, 0)
    };
    Some((mins * 60_000 + secs * 1000 + ms_part, lyric.trim().to_string()))
}

fn build_updated_id3v2(
    existing: Option<Id3v2Tag>,
    track: &Track,
    opts: &SaveOptions,
) -> Result<Id3v2Tag, String> {
    let mut tag = existing.map(Tag::from).unwrap_or_else(|| Tag::new(TagType::Id3v2));
    let custom = populate_generic_tag(&mut tag, track, Some(TagFamily::Id3v2), &opts.field_mappings, true)?;
    let mut id3v2 = Id3v2Tag::from(tag);
    let enc = opts.effective_text_encoding();
    let default_lang = opts.tag_config.effective_id3v2_lang();
    let write_opts = WriteOptions::new().use_id3v23(opts.effective_id3v2_encoding().is_v23());

    // Handle explicit removal of UFID/PRIV/GEOB frames when user cleared them in Extended Tags
    let removed_raw_keys: Vec<String> = track
        .original_tags
        .extra
        .keys()
        .filter(|k| {
            (k.starts_with("UFID:") || k.starts_with("PRIV:") || k.starts_with("GEOB:"))
                && !track.current_tags.extra.contains_key(*k)
        })
        .cloned()
        .collect();
    if !removed_raw_keys.is_empty() {
        let kept: Vec<Frame<'static>> = id3v2
            .into_iter()
            .filter(|f| match f {
                Frame::UniqueFileIdentifier(u) => {
                    let k = format!("UFID:{}", u.owner.trim().to_ascii_uppercase());
                    !removed_raw_keys.contains(&k)
                }
                Frame::Private(p) => {
                    let k = format!("PRIV:{}", p.owner.trim().to_ascii_uppercase());
                    !removed_raw_keys.contains(&k)
                }
                Frame::Binary(bf) if bf.id().as_str() == "GEOB" => {
                    if let Ok(geob) =
                        GeneralEncapsulatedObject::parse(&bf.data, ParsingMode::Relaxed, bf.flags())
                    {
                        let desc = geob
                            .descriptor
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .or(geob.file_name.as_deref())
                            .unwrap_or("OBJECT");
                        let k = format!("GEOB:{}", desc.to_ascii_uppercase());
                        !removed_raw_keys.contains(&k)
                    } else {
                        true
                    }
                }
                _ => true,
            })
            .collect();
        let mut rebuilt = Id3v2Tag::new();
        for f in kept {
            let _ = rebuilt.insert(f);
        }
        id3v2 = rebuilt;
    }

    if !custom.is_empty() {
        let existing_descs: Vec<String> = id3v2
            .iter()
            .filter_map(|f| match f {
                Frame::UserText(ut) => Some(ut.description.to_string()),
                _ => None,
            })
            .collect();

        let playcounter_override: Option<u64> = custom
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("PLAYCOUNTER"))
            .and_then(|(_, vals)| vals.first())
            .and_then(|s| s.trim().parse::<u64>().ok());

        for (raw_key, vals) in &custom {
            let cleaned: Vec<&str> = vals.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
            if cleaned.is_empty() {
                continue;
            }
            let key_upper = raw_key.to_ascii_uppercase();

            if let Some(comm_spec) = key_upper.strip_prefix("COMMENT:") {
                let (lang, target_desc) = if let Some((l_part, d_part)) = comm_spec.split_once(':')
                    && l_part.len() == 3
                    && l_part.bytes().all(|b| b.is_ascii_alphabetic())
                {
                    let lb = l_part.to_ascii_lowercase();
                    let b = lb.as_bytes();
                    ([b[0], b[1], b[2]], d_part.trim().to_string())
                } else if comm_spec.len() == 3
                    && comm_spec.bytes().all(|b| b.is_ascii_alphabetic())
                    && !comm_spec.eq_ignore_ascii_case("ENG")
                {
                    let lb = comm_spec.to_ascii_lowercase();
                    let b = lb.as_bytes();
                    ([b[0], b[1], b[2]], String::new())
                } else {
                    (default_lang, comm_spec.trim().to_string())
                };
                let frames_kept: Vec<Frame<'static>> = id3v2
                    .into_iter()
                    .filter(|f| {
                        !matches!(f, Frame::Comment(cf) if cf.description.eq_ignore_ascii_case(&target_desc) && cf.language == lang)
                    })
                    .collect();
                let flags = FrameFlags::default();
                let _ = flags;
                let mut rebuilt = Id3v2Tag::new();
                for f in frames_kept {
                    let _ = rebuilt.insert(f);
                }
                let _ = rebuilt.insert(Frame::Comment(CommentFrame::new(
                    enc,
                    lang,
                    Cow::Owned(target_desc),
                    Cow::Owned(cleaned.join("\0")),
                )));
                id3v2 = rebuilt;
                continue;
            }

            if key_upper == "WXXX" || key_upper.starts_with("WXXX:") {
                let target_desc = key_upper
                    .strip_prefix("WXXX:")
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let frames_kept: Vec<Frame<'static>> = id3v2
                    .into_iter()
                    .filter(|f| {
                        !matches!(f, Frame::UserUrl(uf) if uf.description.eq_ignore_ascii_case(&target_desc))
                    })
                    .collect();
                let mut rebuilt = Id3v2Tag::new();
                for f in frames_kept {
                    let _ = rebuilt.insert(f);
                }
                let _ = rebuilt.insert(Frame::UserUrl(ExtendedUrlFrame::new(
                    enc,
                    Cow::Owned(target_desc),
                    Cow::Owned(cleaned[0].to_string()),
                )));
                id3v2 = rebuilt;
                continue;
            }

            if let Some(uslt_spec) = key_upper.strip_prefix("UNSYNCEDLYRICS:") {
                let (lang, target_desc) = if let Some((l_part, d_part)) = uslt_spec.split_once(':')
                    && l_part.len() == 3
                    && l_part.bytes().all(|b| b.is_ascii_alphabetic())
                {
                    let lb = l_part.to_ascii_lowercase();
                    let b = lb.as_bytes();
                    ([b[0], b[1], b[2]], d_part.trim().to_string())
                } else if uslt_spec.len() == 3 && uslt_spec.bytes().all(|b| b.is_ascii_alphabetic()) {
                    let lb = uslt_spec.to_ascii_lowercase();
                    let b = lb.as_bytes();
                    ([b[0], b[1], b[2]], String::new())
                } else {
                    (default_lang, uslt_spec.trim().to_string())
                };
                let frames_kept: Vec<Frame<'static>> = id3v2
                    .into_iter()
                    .filter(|f| {
                        !matches!(f, Frame::UnsynchronizedText(uf) if uf.description.eq_ignore_ascii_case(&target_desc) && uf.language == lang)
                    })
                    .collect();
                let mut rebuilt = Id3v2Tag::new();
                for f in frames_kept {
                    let _ = rebuilt.insert(f);
                }
                let _ = rebuilt.insert(Frame::UnsynchronizedText(UnsynchronizedTextFrame::new(
                    enc,
                    lang,
                    Cow::Owned(target_desc),
                    Cow::Owned(cleaned.join("\n")),
                )));
                id3v2 = rebuilt;
                continue;
            }

            if key_upper.starts_with("UFID:") {
                let owner = raw_key.split_once(':').map(|(_, o)| o.trim()).unwrap_or("");
                if !owner.is_empty() {
                    let frames_kept: Vec<Frame<'static>> = id3v2
                        .into_iter()
                        .filter(|f| {
                            !matches!(f, Frame::UniqueFileIdentifier(u) if u.owner.eq_ignore_ascii_case(owner))
                        })
                        .collect();
                    let mut rebuilt = Id3v2Tag::new();
                    for f in frames_kept {
                        let _ = rebuilt.insert(f);
                    }
                    let _ = rebuilt.insert(Frame::UniqueFileIdentifier(
                        UniqueFileIdentifierFrame::new(
                            Cow::Owned(owner.to_string()),
                            Cow::Owned(cleaned[0].as_bytes().to_vec()),
                        ),
                    ));
                    id3v2 = rebuilt;
                }
                continue;
            }

            if key_upper.starts_with("PRIV:") || key_upper.starts_with("GEOB:") {
                continue;
            }

            if key_upper == "POPULARIMETER" || key_upper == "POPM" {
                let parts: Vec<&str> = cleaned[0].split('|').collect();
                let (email, rating, counter) = if parts.len() >= 3 {
                    (
                        parts[0].trim().to_string(),
                        parts[1].trim().parse::<u8>().unwrap_or(0),
                        parts[2].trim().parse::<u64>().unwrap_or(0),
                    )
                } else if parts.len() == 2 {
                    (
                        parts[0].trim().to_string(),
                        parts[1].trim().parse::<u8>().unwrap_or(0),
                        playcounter_override.unwrap_or(0),
                    )
                } else {
                    (
                        String::new(),
                        cleaned[0].parse::<u8>().unwrap_or(0),
                        playcounter_override.unwrap_or(0),
                    )
                };
                let frames_kept: Vec<Frame<'static>> = id3v2
                    .into_iter()
                    .filter(|f| {
                        !matches!(f, Frame::Popularimeter(p) if p.email.eq_ignore_ascii_case(&email))
                    })
                    .collect();
                let mut rebuilt = Id3v2Tag::new();
                for f in frames_kept {
                    let _ = rebuilt.insert(f);
                }
                let _ = rebuilt.insert(Frame::Popularimeter(PopularimeterFrame::new(
                    email, rating, counter,
                )));
                id3v2 = rebuilt;
                continue;
            }

            if key_upper == "PLAYCOUNTER" {
                // Skip generating TXXX:PLAYCOUNTER if POPULARIMETER was already set, or update POPM counter.
                if !custom
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("POPULARIMETER") || k.eq_ignore_ascii_case("POPM"))
                    && let Ok(cnt) = cleaned[0].parse::<u64>()
                {
                    let mut updated_existing = false;
                    let mut frames_new = Vec::new();
                    for f in id3v2.into_iter() {
                        match f {
                            Frame::Popularimeter(mut p) if !updated_existing => {
                                p.counter = cnt;
                                updated_existing = true;
                                frames_new.push(Frame::Popularimeter(p));
                            }
                            other => frames_new.push(other),
                        }
                    }
                    if !updated_existing {
                        frames_new.push(Frame::Popularimeter(PopularimeterFrame::new("", 0, cnt)));
                    }
                    let mut rebuilt = Id3v2Tag::new();
                    for f in frames_new {
                        let _ = rebuilt.insert(f);
                    }
                    id3v2 = rebuilt;
                }
                continue;
            }

            if key_upper == "SYNCEDLYRICS" || key_upper == "SYLT" {
                let entries: Vec<(u32, String)> = cleaned
                    .join("\n")
                    .lines()
                    .filter_map(parse_lrc_line_to_ms)
                    .collect();
                if !entries.is_empty() {
                    let sylt = SynchronizedTextFrame::new(
                        enc,
                        default_lang,
                        TimestampFormat::MS,
                        SyncTextContentType::Lyrics,
                        None,
                        entries,
                    );
                    if let Ok(bytes) = sylt.as_bytes(write_opts) {
                        let frames_kept: Vec<Frame<'static>> = id3v2
                            .into_iter()
                            .filter(|f| !matches!(f, Frame::Binary(bf) if bf.id().as_str() == "SYLT"))
                            .collect();
                        let mut rebuilt = Id3v2Tag::new();
                        for f in frames_kept {
                            let _ = rebuilt.insert(f);
                        }
                        let _ = rebuilt.insert(Frame::Binary(BinaryFrame::new(
                            FrameId::Valid(Cow::Borrowed("SYLT")),
                            bytes,
                        )));
                        id3v2 = rebuilt;
                        continue;
                    }
                }
            }

            for desc in &existing_descs {
                if desc.eq_ignore_ascii_case(raw_key) {
                    let _ = id3v2.remove_user_text(desc);
                }
            }
            id3v2.insert(Frame::UserText(ExtendedTextFrame::new(
                enc,
                Cow::Owned(key_upper),
                Cow::Owned(cleaned.join("\0")),
            )));
        }
    }

    let flags = *id3v2.flags();
    let all_frames: Vec<Frame<'static>> = id3v2.into_iter().collect();
    let mut encoded = Id3v2Tag::new();
    encoded.set_flags(flags);
    for mut frame in all_frames {
        set_frame_text_encoding(&mut frame, enc);
        let _ = encoded.insert(frame);
    }

    Ok(encoded)
}

fn build_updated_vorbis(
    existing: Option<VorbisComments>,
    track: &Track,
    opts: &SaveOptions,
    include_pictures: bool,
) -> Result<VorbisComments, String> {
    let mut tag = existing
        .map(Tag::from)
        .unwrap_or_else(|| Tag::new(TagType::VorbisComments));
    let custom = populate_generic_tag(
        &mut tag,
        track,
        Some(TagFamily::Vorbis),
        &opts.field_mappings,
        include_pictures,
    )?;
    let mut vc = VorbisComments::from(tag);

    for (raw_key, vals) in custom {
        let key_upper = raw_key.trim().to_ascii_uppercase();
        if key_upper.is_empty() {
            continue;
        }
        // Case-insensitive remove via insert + remove
        vc.insert(key_upper.clone(), String::new());
        let _ = vc.remove(&key_upper);
        for val in vals {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                vc.push(key_upper.clone(), trimmed.to_string());
            }
        }
    }

    Ok(vc)
}

fn build_updated_ape(
    existing: Option<ApeTag>,
    track: &Track,
    opts: &SaveOptions,
) -> Result<ApeTag, String> {
    let mut tag = existing.map(Tag::from).unwrap_or_else(|| Tag::new(TagType::Ape));
    let custom = populate_generic_tag(&mut tag, track, Some(TagFamily::Ape), &opts.field_mappings, true)?;
    let mut ape = ApeTag::from(tag);

    for (raw_key, vals) in custom {
        let key_upper = raw_key.trim().to_ascii_uppercase();
        if key_upper.is_empty() {
            continue;
        }
        ape.remove(&key_upper);
        let cleaned: Vec<&str> = vals.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
        if !cleaned.is_empty()
            && let Ok(item) = ApeItem::new(key_upper, ItemValue::Text(cleaned.join("\0")))
        {
            ape.insert(item);
        }
    }

    Ok(ape)
}

fn build_updated_ilst(
    existing: Option<Ilst>,
    track: &Track,
    opts: &SaveOptions,
) -> Result<Ilst, String> {
    let mut tag = existing.map(Tag::from).unwrap_or_else(|| Tag::new(TagType::Mp4Ilst));
    let custom = populate_generic_tag(&mut tag, track, Some(TagFamily::Mp4), &opts.field_mappings, true)?;
    let mut ilst = Ilst::from(tag);

    for (raw_key, vals) in custom {
        let key_name = raw_key.trim();
        if key_name.is_empty() {
            continue;
        }
        if let Some((fourcc, is_bool)) = extra_to_mp4_fourcc(key_name) {
            let ident = AtomIdent::Fourcc(fourcc);
            let _ = ilst.remove(&ident);
            if let Some(first) = vals.iter().map(|s| s.trim()).find(|s| !s.is_empty()) {
                let data = if is_bool {
                    let b = first == "1"
                        || first.eq_ignore_ascii_case("true")
                        || first.eq_ignore_ascii_case("yes");
                    AtomData::Bool(b)
                } else if let Ok(n) = first.parse::<u32>() {
                    AtomData::UnsignedInteger(n)
                } else {
                    AtomData::UTF8(first.to_string())
                };
                ilst.insert(Atom::new(ident, data));
            }
            continue;
        }
        let ident = AtomIdent::Freeform {
            mean: Cow::Borrowed("com.apple.iTunes"),
            name: Cow::Owned(key_name.to_ascii_uppercase()),
        };
        let _ = ilst.remove(&ident);
        for val in vals {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                ilst.insert(Atom::new(
                    ident.clone(),
                    AtomData::UTF8(trimmed.to_string()),
                ));
            }
        }
    }

    Ok(ilst)
}

fn populate_id3v1(id3v1: &mut Id3v1Tag, track: &Track) {
    let tags = &track.current_tags;
    let first_part = |s: &str| -> String {
        s.split(r"\\")
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let set_or_rm = |val: String, set: &mut dyn FnMut(String), rm: &mut dyn FnMut()| {
        if val.is_empty() {
            rm();
        } else {
            set(val);
        }
    };
    let title = first_part(&tags.title);
    if title.is_empty() { id3v1.remove_title(); } else { id3v1.set_title(title); }
    let artist = first_part(&tags.artist);
    if artist.is_empty() { id3v1.remove_artist(); } else { id3v1.set_artist(artist); }
    let album = first_part(&tags.album);
    if album.is_empty() { id3v1.remove_album(); } else { id3v1.set_album(album); }
    let comment = first_part(&tags.comment);
    if comment.is_empty() { id3v1.remove_comment(); } else { id3v1.set_comment(comment); }
    let genre = first_part(&tags.genre);
    if genre.is_empty() { id3v1.remove_genre(); } else { id3v1.set_genre(genre); }
    let year_num = tags.year.trim().chars().take(4).collect::<String>().parse::<u16>().ok();
    if let Some(y) = year_num {
        id3v1.set_date(Timestamp { year: y, ..Default::default() });
    } else {
        id3v1.remove_date();
    }
    if let Ok(Some(tr)) = parse_u32_field(&tags.track) {
        id3v1.set_track(tr);
    } else {
        id3v1.remove_track();
    }
    let _ = set_or_rm;
}

pub fn save_track_with_options(track: &Track, opts: SaveOptions) -> Result<(), String> {
    let orig_mtime = if opts.preserve_mtime {
        fs::metadata(&track.path).and_then(|m| m.modified()).ok()
    } else {
        None
    };

    if is_asf_path(&track.path) {
        crate::core::asf::save_asf_tags_with_mappings(
            &track.path,
            &track.current_tags,
            &track.cover_edit,
            &opts.field_mappings,
        )?;
        if let Some(mtime) = orig_mtime
            && let Ok(f) = OpenOptions::new().write(true).open(&track.path)
        {
            let _ = f.set_modified(mtime);
        }
        return Ok(());
    }

    if is_matroska_path(&track.path) {
        crate::core::matroska::save_matroska_tags_with_mappings(
            &track.path,
            &track.current_tags,
            &track.cover_edit,
            &opts.field_mappings,
        )?;
        if let Some(mtime) = orig_mtime
            && let Ok(f) = OpenOptions::new().write(true).open(&track.path)
        {
            let _ = f.set_modified(mtime);
        }
        return Ok(());
    }

    if crate::core::ape_ext::is_ape_ext_path(&track.path) {
        crate::core::ape_ext::save_ape_ext_tags(
            &track.path,
            &track.current_tags,
            &track.cover_edit,
            &opts.tag_config,
            &opts.field_mappings,
        )?;
        if let Some(mtime) = orig_mtime
            && let Ok(f) = OpenOptions::new().write(true).open(&track.path)
        {
            let _ = f.set_modified(mtime);
        }
        return Ok(());
    }

    let enc_v23 = opts.effective_id3v2_encoding().is_v23();
    let write_opts = WriteOptions::new()
        .use_id3v23(enc_v23)
        .remove_others(opts.remove_others);

    let probe = Probe::open(&track.path)
        .map_err(|e| format!("Failed to open before save ({}): {e}", track.path.display()))?
        .guess_file_type()
        .map_err(|e| format!("Failed to probe before save ({}): {e}", track.path.display()))?;
    let parse_opts = ParseOptions::new();

    match probe.file_type() {
        Some(FileType::Mpeg) => {
            let mut r = probe.into_inner();
            let mut mpeg = MpegFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP3 before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.id3v2 {
                mpeg.remove_id3v2();
            } else if opts.tag_config.write.id3v2 {
                let existing = mpeg.id3v2().cloned();
                let updated = build_updated_id3v2(existing, track, &opts)?;
                mpeg.set_id3v2(updated);
            }

            if opts.tag_config.remove.id3v1 || (opts.remove_others && opts.tag_config.write.id3v2 && !opts.tag_config.write.id3v1) {
                mpeg.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = mpeg.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                mpeg.set_id3v1(v1);
            }

            if opts.tag_config.remove.ape || (opts.remove_others && opts.tag_config.write.id3v2 && !opts.tag_config.write.ape) {
                mpeg.remove_ape();
            } else if opts.tag_config.write.ape {
                let existing = mpeg.ape().cloned();
                let updated = build_updated_ape(existing, track, &opts)?;
                mpeg.set_ape(updated);
            }

            mpeg.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save MP3 ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Flac) => {
            let mut r = probe.into_inner();
            let mut flac = FlacFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read FLAC before save: {e}"))?;
            drop(r);

            let existing = flac.vorbis_comments().cloned();
            let updated = build_updated_vorbis(existing, track, &opts, false)?;
            flac.set_vorbis_comments(updated);

            if let CoverEdit::Modified(covers) = &track.cover_edit {
                flac.remove_pictures();
                for art in covers {
                    let mut builder = Picture::unchecked(art.data.as_ref().clone())
                        .pic_type(art.pic_type.to_lofty())
                        .mime_type(MimeType::from_str(&art.mime_type));
                    if !art.description.is_empty() {
                        builder = builder.description(art.description.clone());
                    }
                    let _ = flac.insert_picture(builder.build(), None);
                }
            }

            flac.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save FLAC ({}): {e}", track.path.display()))?;
            if opts.tag_config.remove.id3v2 || opts.remove_others {
                let _ = TagType::Id3v2.remove_from_path(&track.path, write_opts);
            }
        }
        Some(FileType::Vorbis) => {
            let mut r = probe.into_inner();
            let mut vf = VorbisFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Vorbis before save: {e}"))?;
            drop(r);

            let existing = vf.vorbis_comments().clone();
            let updated = build_updated_vorbis(Some(existing), track, &opts, true)?;
            *vf.vorbis_comments_mut() = updated;

            vf.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save Vorbis ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Opus) => {
            let mut r = probe.into_inner();
            let mut of = OpusFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Opus before save: {e}"))?;
            drop(r);

            let existing = of.vorbis_comments().clone();
            let updated = build_updated_vorbis(Some(existing), track, &opts, true)?;
            *of.vorbis_comments_mut() = updated;

            of.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save Opus ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Speex) => {
            let mut r = probe.into_inner();
            let mut sf = SpeexFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Speex before save: {e}"))?;
            drop(r);

            let existing = sf.vorbis_comments().clone();
            let updated = build_updated_vorbis(Some(existing), track, &opts, true)?;
            *sf.vorbis_comments_mut() = updated;

            sf.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save Speex ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Mp4) => {
            let mut r = probe.into_inner();
            let mut mp4 = Mp4File::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP4 before save: {e}"))?;
            drop(r);

            let existing = mp4.ilst().cloned();
            let updated = build_updated_ilst(existing, track, &opts)?;
            mp4.set_ilst(updated);

            mp4.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save MP4 ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Ape) => {
            let mut r = probe.into_inner();
            let mut ape_f = ApeFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read APE before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.ape {
                ape_f.remove_ape();
            } else if opts.tag_config.write.ape || !opts.tag_config.write.id3v1 {
                let existing = ape_f.ape().cloned();
                let updated = build_updated_ape(existing, track, &opts)?;
                ape_f.set_ape(updated);
            }
            if opts.tag_config.remove.id3v1 || opts.remove_others {
                ape_f.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = ape_f.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                ape_f.set_id3v1(v1);
            }

            ape_f.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save APE ({}): {e}", track.path.display()))?;
        }
        Some(FileType::WavPack) => {
            let mut r = probe.into_inner();
            let mut wv = WavPackFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read WavPack before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.ape {
                wv.remove_ape();
            } else {
                let existing = wv.ape().cloned();
                let updated = build_updated_ape(existing, track, &opts)?;
                wv.set_ape(updated);
            }
            if opts.tag_config.remove.id3v1 || opts.remove_others {
                wv.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = wv.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                wv.set_id3v1(v1);
            }

            wv.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save WavPack ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Mpc) => {
            let mut r = probe.into_inner();
            let mut mpc = MpcFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MPC before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.ape {
                mpc.remove_ape();
            } else {
                let existing = mpc.ape().cloned();
                let updated = build_updated_ape(existing, track, &opts)?;
                mpc.set_ape(updated);
            }
            if opts.tag_config.remove.id3v1 || opts.remove_others {
                mpc.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = mpc.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                mpc.set_id3v1(v1);
            }

            mpc.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save MPC ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Wav) => {
            let mut r = probe.into_inner();
            let mut wav = WavFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read WAV before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.id3v2 {
                wav.remove_id3v2();
            } else if opts.tag_config.write.id3v2 {
                let existing = wav.id3v2().cloned();
                let updated = build_updated_id3v2(existing, track, &opts)?;
                wav.set_id3v2(updated);
            }
            if opts.remove_others && opts.tag_config.write.id3v2 {
                wav.remove_riff_info();
            } else {
                let mut riff_tag = wav
                    .riff_info()
                    .cloned()
                    .map(Tag::from)
                    .unwrap_or_else(|| Tag::new(TagType::RiffInfo));
                let _ = populate_generic_tag(
                    &mut riff_tag,
                    track,
                    Some(TagFamily::Riff),
                    &opts.field_mappings,
                    false,
                )?;
                wav.set_riff_info(RiffInfoList::from(riff_tag));
            }
            wav.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save WAV ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Aiff) => {
            let mut r = probe.into_inner();
            let mut aiff = AiffFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read AIFF before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.id3v2 {
                aiff.remove_id3v2();
            } else if opts.tag_config.write.id3v2 {
                let existing = aiff.id3v2().cloned();
                let updated = build_updated_id3v2(existing, track, &opts)?;
                aiff.set_id3v2(updated);
            }
            if opts.remove_others && opts.tag_config.write.id3v2 {
                aiff.remove_text_chunks();
            } else {
                let mut text_tag = aiff
                    .text_chunks()
                    .cloned()
                    .map(Tag::from)
                    .unwrap_or_else(|| Tag::new(TagType::AiffText));
                let _ = populate_generic_tag(
                    &mut text_tag,
                    track,
                    None,
                    &opts.field_mappings,
                    false,
                )?;
                aiff.set_text_chunks(AiffTextChunks::from(text_tag));
            }
            aiff.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save AIFF ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Dsf) => {
            let mut r = probe.into_inner();
            let mut dsf = DsfFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DSF before save: {e}"))?;
            drop(r);

            let existing = dsf.id3v2().cloned();
            let updated = build_updated_id3v2(existing, track, &opts)?;
            dsf.set_id3v2(updated);
            dsf.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save DSF ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Dff) => {
            let mut r = probe.into_inner();
            let mut dff = DffFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DFF before save: {e}"))?;
            drop(r);

            let existing = dff.id3v2().cloned();
            let updated = build_updated_id3v2(existing, track, &opts)?;
            dff.set_id3v2(updated);
            dff.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save DFF ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Aac) => {
            let mut r = probe.into_inner();
            let mut aac = AacFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read AAC before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.id3v2 {
                aac.remove_id3v2();
            } else if opts.tag_config.write.id3v2 {
                let existing = aac.id3v2().cloned();
                let updated = build_updated_id3v2(existing, track, &opts)?;
                aac.set_id3v2(updated);
            }
            if opts.tag_config.remove.id3v1 || opts.remove_others {
                aac.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = aac.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                aac.set_id3v1(v1);
            }

            aac.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save AAC ({}): {e}", track.path.display()))?;
        }
        _ => {
            let mut tagged_file = probe
                .read()
                .map_err(|e| format!("Failed to read before save: {e}"))?;
            let primary_type = tagged_file.primary_tag_type();
            if tagged_file.tag(primary_type).is_none() {
                tagged_file.insert_tag(Tag::new(primary_type));
            }
            let tag = tagged_file
                .tag_mut(primary_type)
                .ok_or_else(|| "Failed to create tag for file.".to_string())?;
            let _ = populate_generic_tag(tag, track, None, &opts.field_mappings, true)?;
            tagged_file
                .save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save file ({}): {e}", track.path.display()))?;
        }
    }

    if let Some(mtime) = orig_mtime
        && let Ok(f) = OpenOptions::new().write(true).open(&track.path)
    {
        let _ = f.set_modified(mtime);
    }

    Ok(())
}

pub fn strip_all_tags_from_path(path: &Path) -> Result<String, String> {
    if is_asf_path(path) {
        crate::core::asf::save_asf_tags(
            path,
            &TagData::default(),
            &CoverEdit::Modified(Vec::new()),
        )?;
        return Ok("-".to_string());
    }
    if is_matroska_path(path) {
        crate::core::matroska::save_matroska_tags(
            path,
            &TagData::default(),
            &CoverEdit::Modified(Vec::new()),
        )?;
        return Ok("-".to_string());
    }
    if crate::core::ape_ext::is_ape_ext_path(path) {
        crate::core::ape_ext::strip_ape_ext_tags(path)?;
        return Ok("-".to_string());
    }

    let tagged_file = Probe::open(path)
        .map_err(|e| format!("Failed to open file ({}): {e}", path.display()))?
        .read()
        .map_err(|e| format!("Failed to read file ({}): {e}", path.display()))?;
    let types: Vec<TagType> = tagged_file.tags().iter().map(|t| t.tag_type()).collect();
    drop(tagged_file);

    for tt in types {
        tt.remove_from_path(path, WriteOptions::default())
            .map_err(|e| format!("Failed to remove {:?} tag: {e}", tt))?;
    }
    Ok("-".to_string())
}

pub fn rename_track_file(old_path: &Path, new_file_name: &str) -> Result<PathBuf, String> {
    let trimmed = new_file_name.trim();
    if trimmed.is_empty() {
        return Err("New filename cannot be empty.".to_string());
    }
    let p = Path::new(trimmed);
    let target = if p.is_absolute() {
        p.to_path_buf()
    } else {
        let parent = old_path
            .parent()
            .ok_or_else(|| "Missing parent directory.".to_string())?;
        parent.join(trimmed)
    };
    rename_track_to_path(old_path, &target)
}

pub fn rename_track_to_path(old_path: &Path, target_path: &Path) -> Result<PathBuf, String> {
    if target_path == old_path {
        return Ok(old_path.to_path_buf());
    }
    let is_case_only = old_path
        .to_string_lossy()
        .eq_ignore_ascii_case(&target_path.to_string_lossy());
    if target_path.exists() && !is_case_only {
        return Err(format!("Target file already exists: {}", target_path.display()));
    }
    if let Some(parent) = target_path.parent()
        && !parent.exists()
    {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    if is_case_only {
        let parent = old_path
            .parent()
            .ok_or_else(|| "Missing parent directory.".to_string())?;
        let tmp = parent.join(format!(".__krate_tmp_{}", std::process::id()));
        fs::rename(old_path, &tmp).map_err(|e| format!("Temp rename failed: {e}"))?;
        if let Err(e) = fs::rename(&tmp, target_path) {
            let _ = fs::rename(&tmp, old_path);
            return Err(format!("Rename failed: {e}"));
        }
    } else {
        fs::rename(old_path, target_path).map_err(|e| format!("Rename failed: {e}"))?;
    }
    Ok(target_path.to_path_buf())
}

pub fn copy_track_to_dir(src_path: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    let name = src_path
        .file_name()
        .ok_or_else(|| "Invalid source filename.".to_string())?;
    if !dest_dir.exists() {
        fs::create_dir_all(dest_dir).map_err(|e| format!("Failed to create folder: {e}"))?;
    }
    let target = dest_dir.join(name);
    if target == src_path {
        return Ok(target);
    }
    if target.exists() {
        return Err(format!("Target already exists: {}", target.display()));
    }
    fs::copy(src_path, &target).map_err(|e| format!("Copy failed: {e}"))?;
    Ok(target)
}

pub fn move_track_to_dir(src_path: &Path, dest_dir: &Path) -> Result<PathBuf, String> {
    let name = src_path
        .file_name()
        .ok_or_else(|| "Invalid source filename.".to_string())?;
    if !dest_dir.exists() {
        fs::create_dir_all(dest_dir).map_err(|e| format!("Failed to create folder: {e}"))?;
    }
    let target = dest_dir.join(name);
    match rename_track_to_path(src_path, &target) {
        Ok(p) => Ok(p),
        Err(_) => {
            // Cross-device move fallback: copy then remove source
            fs::copy(src_path, &target).map_err(|e| format!("Move (copy) failed: {e}"))?;
            fs::remove_file(src_path).map_err(|e| format!("Move (cleanup) failed: {e}"))?;
            Ok(target)
        }
    }
}

pub fn delete_track_file(path: &Path) -> Result<(), String> {
    fs::remove_file(path).map_err(|e| format!("Delete failed ({}): {e}", path.display()))
}

pub fn prune_empty_parent_dirs(dirs: &[PathBuf]) {
    for dir in dirs {
        let mut cur = Some(dir.as_path());
        while let Some(p) = cur {
            if p.read_dir().map(|mut d| d.next().is_none()).unwrap_or(false) {
                if fs::remove_dir(p).is_err() {
                    break;
                }
                cur = p.parent();
            } else {
                break;
            }
        }
    }
}

const COMPANION_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "cue", "log", "m3u", "m3u8", "pls", "txt", "nfo",
    "md5", "sfv",
];

/// Moves companion non-audio files (cover images, cue sheets, logs, playlists) from `old_dir`
/// to `new_dir` when no supported audio files remain in `old_dir`.
pub fn move_companion_files_between_dirs(dir_moves: &[(PathBuf, PathBuf)]) -> usize {
    let mut seen_pairs = std::collections::HashSet::new();
    let mut moved = 0usize;

    for (old_dir, new_dir) in dir_moves {
        if old_dir == new_dir || !seen_pairs.insert((old_dir.clone(), new_dir.clone())) {
            continue;
        }
        let Ok(entries) = fs::read_dir(old_dir) else {
            continue;
        };
        let files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        if files.iter().any(|p| is_supported_audio(p)) {
            continue;
        }
        for file in files {
            let is_companion = file
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| COMPANION_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
            if !is_companion {
                continue;
            }
            if let Some(name) = file.file_name() {
                let target = new_dir.join(name);
                if !target.exists() && rename_track_to_path(&file, &target).is_ok() {
                    moved += 1;
                }
            }
        }
    }
    moved
}

/// Rebuilds a FLAC file's metadata block header to standardize a single trailing PADDING block
/// of `target_padding` bytes (default 4096). Returns `Ok(true)` if modified, `Ok(false)` if already optimal.
pub fn optimize_flac_file(path: &Path, target_padding: usize) -> Result<bool, String> {
    use std::io::Write;
    let bytes = fs::read(path).map_err(|e| format!("Failed to read FLAC ({}): {e}", path.display()))?;
    if bytes.len() < 8 || &bytes[0..4] != b"fLaC" {
        return Err(format!("Not a valid FLAC file: {}", path.display()));
    }

    let mut pos = 4usize;
    let mut blocks: Vec<(u8, &[u8])> = Vec::new();
    let mut padding_blocks = 0usize;
    let mut last_was_exact_padding = false;
    let mut finished = false;

    while pos + 4 <= bytes.len() {
        let hdr = bytes[pos];
        let is_last = (hdr & 0x80) != 0;
        let btype = hdr & 0x7F;
        let len = ((bytes[pos + 1] as usize) << 16)
            | ((bytes[pos + 2] as usize) << 8)
            | (bytes[pos + 3] as usize);
        let data_start = pos + 4;
        let data_end = data_start.saturating_add(len);
        if data_end > bytes.len() {
            return Err(format!("Corrupt FLAC metadata block in {}", path.display()));
        }
        if btype == 1 {
            padding_blocks += 1;
            if is_last && len == target_padding {
                last_was_exact_padding = true;
            }
        } else {
            blocks.push((btype, &bytes[data_start..data_end]));
        }
        pos = data_end;
        if is_last {
            finished = true;
            break;
        }
    }

    if !finished || blocks.is_empty() {
        return Err(format!("Incomplete FLAC metadata stream in {}", path.display()));
    }

    if (target_padding == 0 && padding_blocks == 0)
        || (target_padding > 0 && padding_blocks == 1 && last_was_exact_padding)
    {
        return Ok(false);
    }

    let audio_frames = &bytes[pos..];
    let mut out = Vec::with_capacity(bytes.len() + target_padding + 16);
    out.extend_from_slice(b"fLaC");

    let has_pad = target_padding > 0;
    for (idx, (btype, payload)) in blocks.iter().enumerate() {
        let is_last = !has_pad && idx + 1 == blocks.len();
        let hdr = (if is_last { 0x80 } else { 0x00 }) | (*btype & 0x7F);
        let len = payload.len();
        out.push(hdr);
        out.push(((len >> 16) & 0xFF) as u8);
        out.push(((len >> 8) & 0xFF) as u8);
        out.push((len & 0xFF) as u8);
        out.extend_from_slice(payload);
    }

    if has_pad {
        let pad_len = target_padding.min(0xFF_FFFF);
        out.push(0x80 | 1);
        out.push(((pad_len >> 16) & 0xFF) as u8);
        out.push(((pad_len >> 8) & 0xFF) as u8);
        out.push((pad_len & 0xFF) as u8);
        out.resize(out.len() + pad_len, 0);
    }

    out.extend_from_slice(audio_frames);

    let tmp_path = path.with_extension("flac_krate_tmp");
    {
        let mut f = fs::File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp FLAC: {e}"))?;
        f.write_all(&out)
            .map_err(|e| format!("Failed to write temp FLAC: {e}"))?;
    }
    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to replace FLAC ({}): {e}", path.display())
    })?;

    Ok(true)
}
