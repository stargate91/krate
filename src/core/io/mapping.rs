use lofty::tag::{ItemKey, TagType};

use crate::core::model::TagData;
use crate::core::settings::{FieldMappingRule, TagFamily};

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

pub(super) fn map_source_field(family: TagFamily, raw: &str, rules: &[FieldMappingRule]) -> String {
    let trimmed = raw.trim();
    if let Some(rule) = rules
        .iter()
        .find(|r| r.tag_family == family && r.source_field.eq_ignore_ascii_case(trimmed))
    {
        return rule.target_field.trim().to_ascii_uppercase();
    }
    trimmed.to_ascii_uppercase()
}

pub(super) fn reverse_map_field<'a>(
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

pub(super) fn push_extra_unique(tags: &mut TagData, key: &str, value: &str) {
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

pub(super) fn apply_field_or_extra(tags: &mut TagData, canonical: &str, values: Vec<String>) {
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


pub(super) fn mp4_fourcc_to_extra(code: &str) -> Option<&'static str> {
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

pub(super) fn extra_to_mp4_fourcc(name: &str) -> Option<([u8; 4], bool)> {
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

