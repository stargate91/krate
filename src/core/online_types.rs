use std::collections::HashMap;
use std::time::Duration;

use crate::core::model::{CoverArt, CoverEdit, Track};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CoverResolution {
    Thumb250,
    #[default]
    Medium500,
    Large1200,
    Original,
}

impl CoverResolution {
    pub fn label(self) -> &'static str {
        match self {
            CoverResolution::Thumb250 => "250 px",
            CoverResolution::Medium500 => "500 px",
            CoverResolution::Large1200 => "1200 px",
            CoverResolution::Original => "Original",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnlineProvider {
    MusicBrainz,
    Discogs,
    AppleMusic,
    Itunes,
    Deezer,
    Bandcamp,
    AcoustId,
    GnuDb,
    WebSource(String),
    SrcScript(String),
}

impl OnlineProvider {
    pub fn label(&self) -> String {
        match self {
            OnlineProvider::MusicBrainz => "MusicBrainz + Cover Art Archive".to_string(),
            OnlineProvider::Discogs => "Discogs".to_string(),
            OnlineProvider::AppleMusic => "Apple Music (Countries)".to_string(),
            OnlineProvider::Itunes => "iTunes Store (Countries)".to_string(),
            OnlineProvider::Deezer => "Deezer".to_string(),
            OnlineProvider::Bandcamp => "Bandcamp".to_string(),
            OnlineProvider::AcoustId => "AcoustID (Audio Fingerprint)".to_string(),
            OnlineProvider::GnuDb => "GnuDB / Freedb (TOC)".to_string(),
            OnlineProvider::WebSource(name) => format!("Web Source: {name}"),
            OnlineProvider::SrcScript(name) => format!("Mp3tag .src: {name}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct MbReleaseSummary {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub date: String,
    pub country: String,
    pub track_count: usize,
    pub score: u32,
    pub label: String,
    pub catalog_no: String,
}

#[derive(Debug, Clone)]
pub struct MbTrackEntry {
    pub disc: u32,
    pub position: u32,
    pub total_in_disc: usize,
    pub title: String,
    pub artist: String,
    pub length_ms: Option<u64>,
    pub recording_id: String,
    pub track_mbid: String,
    pub isrc: String,
}

#[derive(Debug, Clone)]
pub struct MbReleaseDetail {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: String,
    pub genre: String,
    pub label: String,
    pub catalog_no: String,
    pub country: String,
    pub barcode: String,
    pub release_type: String,
    pub mb_album_id: String,
    pub mb_artist_id: String,
    pub release_group_id: String,
    pub tracks: Vec<MbTrackEntry>,
    pub disc_total: u32,
    pub credits: Vec<(String, String)>,
}

pub(crate) fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            b' ' => out.push('+'),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub(crate) fn build_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
}

#[derive(Debug, Clone)]
pub struct OnlineImportFields {
    pub title: bool,
    pub artist: bool,
    pub album: bool,
    pub album_artist: bool,
    pub year: bool,
    pub track: bool,
    pub disc: bool,
    pub genre: bool,
    pub label_catno: bool,
    pub ids_and_isrc: bool,
    pub release_meta: bool,
    pub cover: bool,
}

impl Default for OnlineImportFields {
    fn default() -> Self {
        Self {
            title: true,
            artist: true,
            album: true,
            album_artist: true,
            year: true,
            track: true,
            disc: true,
            genre: true,
            label_catno: true,
            ids_and_isrc: true,
            release_meta: true,
            cover: true,
        }
    }
}

/// Applies a fetched online release and optional cover art onto local tracks aligned by `slot_ids`.
#[allow(clippy::too_many_arguments)]
pub fn apply_online_release_to_tracks(
    tracks: &mut [Track],
    track_index_by_id: &HashMap<u64, usize>,
    slot_ids: &[Option<u64>],
    detail: &MbReleaseDetail,
    covers: &[CoverArt],
    track_offset: usize,
    fields: &OnlineImportFields,
    apply_cover: bool,
    cover_only_mode: bool,
) -> usize {
    let mut updated = 0usize;

    for (pos, track_opt) in slot_ids.iter().enumerate() {
        let Some(track_id) = track_opt else {
            continue;
        };
        let Some(&idx) = track_index_by_id.get(track_id) else {
            continue;
        };
        let tr = &mut tracks[idx];
        if !cover_only_mode {
            if fields.album {
                tr.current_tags.album = detail.title.clone();
            }
            if fields.album_artist {
                tr.current_tags.album_artist = detail.artist.clone();
            }
            if fields.year && !detail.year.is_empty() {
                tr.current_tags.year = detail.year.clone();
            }
            if fields.disc {
                tr.current_tags.disc_total = detail.disc_total.to_string();
            }
            if fields.genre && !detail.genre.is_empty() {
                tr.current_tags.genre = detail.genre.clone();
            }
            if fields.label_catno {
                if !detail.label.is_empty() {
                    tr.current_tags.set_any("PUBLISHER", detail.label.clone());
                }
                if !detail.catalog_no.is_empty() {
                    tr.current_tags
                        .set_any("CATALOGNUMBER", detail.catalog_no.clone());
                }
            }
            if fields.release_meta {
                if !detail.barcode.is_empty() {
                    tr.current_tags.set_any("BARCODE", detail.barcode.clone());
                }
                if !detail.country.is_empty() {
                    tr.current_tags
                        .set_any("RELEASECOUNTRY", detail.country.clone());
                }
                if !detail.release_type.is_empty() {
                    tr.current_tags
                        .set_any("RELEASETYPE", detail.release_type.clone());
                }
            }
            if fields.ids_and_isrc {
                if !detail.mb_album_id.is_empty() {
                    tr.current_tags
                        .set_any("MUSICBRAINZ_ALBUMID", detail.mb_album_id.clone());
                }
                if !detail.mb_artist_id.is_empty() {
                    tr.current_tags
                        .set_any("MUSICBRAINZ_ARTISTID", detail.mb_artist_id.clone());
                }
                if !detail.release_group_id.is_empty() {
                    tr.current_tags.set_any(
                        "MUSICBRAINZ_RELEASEGROUPID",
                        detail.release_group_id.clone(),
                    );
                }
                for (cred_key, cred_val) in &detail.credits {
                    tr.current_tags.set_any(cred_key, cred_val.clone());
                }
            }

            if let Some(mb_tr) = detail.tracks.get(pos + track_offset) {
                if fields.title {
                    tr.current_tags.title = mb_tr.title.clone();
                }
                if fields.artist {
                    tr.current_tags.artist = mb_tr.artist.clone();
                }
                if fields.track {
                    tr.current_tags.track = format!("{:02}", mb_tr.position);
                    tr.current_tags.track_total = format!("{:02}", mb_tr.total_in_disc);
                }
                if fields.disc {
                    tr.current_tags.disc = mb_tr.disc.to_string();
                }
                if fields.ids_and_isrc {
                    if !mb_tr.track_mbid.is_empty() {
                        tr.current_tags
                            .set_any("MUSICBRAINZ_TRACKID", mb_tr.track_mbid.clone());
                    }
                    if !mb_tr.isrc.is_empty() {
                        tr.current_tags.set_any("ISRC", mb_tr.isrc.clone());
                    }
                }
            }
        }
        if (apply_cover || cover_only_mode) && !covers.is_empty() {
            tr.cover_edit = CoverEdit::Modified(covers.to_vec());
        }
        updated += 1;
    }

    updated
}

