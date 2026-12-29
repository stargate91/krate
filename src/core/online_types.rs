use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MbReleaseDetail {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: String,
    #[serde(default)]
    pub release_date: String,
    pub genre: String,
    pub label: String,
    pub catalog_no: String,
    pub country: String,
    pub barcode: String,
    pub release_type: String,
    pub mb_album_id: String,
    pub mb_artist_id: String,
    pub release_group_id: String,
    #[serde(default)]
    pub release_url: String,
    #[serde(default)]
    pub discogs_release_id: String,
    pub tracks: Vec<MbTrackEntry>,
    pub disc_total: u32,
    pub credits: Vec<(String, String)>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineImportFields {
    pub title: bool,
    pub artist: bool,
    pub album: bool,
    pub album_artist: bool,
    pub year: bool,
    #[serde(default = "default_true")]
    pub release_time: bool,
    pub track: bool,
    pub disc: bool,
    pub genre: bool,
    pub label_catno: bool,
    pub ids_and_isrc: bool,
    #[serde(default = "default_true")]
    pub release_url: bool,
    #[serde(default = "default_true")]
    pub discogs_release_id: bool,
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
            release_time: true,
            track: true,
            disc: true,
            genre: true,
            label_catno: true,
            ids_and_isrc: true,
            release_url: true,
            discogs_release_id: true,
            release_meta: true,
            cover: true,
        }
    }
}
