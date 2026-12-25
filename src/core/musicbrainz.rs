use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::core::model::{CoverArt, CoverKind, Track};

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

const USER_AGENT: &str = "Krate/0.1.0 (https://github.com/stargate91/krate)";
static LAST_MB_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);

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

fn enforce_mb_rate_limit() {
    let min_gap = Duration::from_millis(1100);
    if let Ok(mut guard) = LAST_MB_REQUEST.lock() {
        if let Some(prev) = *guard {
            let elapsed = prev.elapsed();
            if elapsed < min_gap {
                std::thread::sleep(min_gap - elapsed);
            }
        }
        *guard = Some(Instant::now());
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

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    releases: Vec<ApiRelease>,
}

#[derive(Debug, Deserialize)]
struct ApiRelease {
    id: String,
    title: String,
    #[serde(default)]
    score: Option<u32>,
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    country: Option<String>,
    #[serde(default)]
    barcode: Option<String>,
    #[serde(rename = "release-group", default)]
    release_group: Option<ApiReleaseGroup>,
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<ApiArtistCredit>,
    #[serde(rename = "track-count", default)]
    track_count: Option<usize>,
    #[serde(rename = "label-info", default)]
    label_info: Vec<ApiLabelInfo>,
    #[serde(default)]
    media: Vec<ApiMedium>,
}

#[derive(Debug, Deserialize)]
struct ApiReleaseGroup {
    #[serde(default)]
    id: Option<String>,
    #[serde(rename = "primary-type", default)]
    primary_type: Option<String>,
    #[serde(rename = "secondary-types", default)]
    secondary_types: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ApiLabelInfo {
    #[serde(rename = "catalog-number", default)]
    catalog_number: Option<String>,
    label: Option<ApiLabel>,
}

#[derive(Debug, Deserialize)]
struct ApiLabel {
    name: String,
}

#[derive(Debug, Deserialize)]
struct ApiArtistCredit {
    name: Option<String>,
    #[serde(default)]
    joinphrase: Option<String>,
    artist: Option<ApiArtist>,
}

#[derive(Debug, Deserialize)]
struct ApiArtist {
    #[serde(default)]
    id: Option<String>,
    name: String,
}

#[derive(Debug, Deserialize)]
struct ApiMedium {
    #[serde(default)]
    position: Option<u32>,
    #[serde(default)]
    tracks: Vec<ApiTrack>,
}

#[derive(Debug, Deserialize)]
struct ApiTrack {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    position: Option<u32>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    length: Option<u64>,
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<ApiArtistCredit>,
    recording: Option<ApiRecording>,
}

#[derive(Debug, Deserialize)]
struct ApiRecording {
    #[serde(default)]
    id: Option<String>,
    title: Option<String>,
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<ApiArtistCredit>,
    #[serde(default)]
    isrcs: Vec<String>,
}

fn format_artist_credit(credits: &[ApiArtistCredit]) -> String {
    let mut out = String::new();
    for c in credits {
        if let Some(name) = c
            .name
            .as_deref()
            .or_else(|| c.artist.as_ref().map(|a| a.name.as_str()))
        {
            out.push_str(name);
        }
        if let Some(join) = &c.joinphrase {
            out.push_str(join);
        }
    }
    out.trim().to_string()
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

pub fn search_releases(artist: &str, album: &str) -> Result<Vec<MbReleaseSummary>, String> {
    let artist_t = artist.trim().replace('"', "");
    let album_t = album.trim().replace('"', "");
    let mut parts = Vec::new();
    if !artist_t.is_empty() {
        parts.push(format!("artist:\"{artist_t}\""));
    }
    if !album_t.is_empty() {
        if album_t.chars().all(|c| c.is_ascii_digit()) && album_t.len() >= 8 {
            parts.push(format!("barcode:{album_t}"));
        } else {
            parts.push(format!("release:\"{album_t}\""));
        }
    }
    if parts.is_empty() {
        return Err("Enter an artist, album title, or barcode to search.".to_string());
    }

    let query = parts.join(" AND ");
    let url = format!(
        "https://musicbrainz.org/ws/2/release/?query={}&limit=20&fmt=json",
        encode_query_component(&query)
    );

    let agent = build_agent();
    enforce_mb_rate_limit();
    let resp: SearchResponse = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("MusicBrainz search failed: {e}"))?
        .into_body()
        .read_json()
        .map_err(|e| format!("MusicBrainz JSON parse error: {e}"))?;

    Ok(resp
        .releases
        .into_iter()
        .map(|r| {
            let label = r
                .label_info
                .first()
                .and_then(|li| li.label.as_ref().map(|l| l.name.clone()))
                .unwrap_or_default();
            let catalog_no = r
                .label_info
                .first()
                .and_then(|li| li.catalog_number.clone())
                .unwrap_or_default();
            MbReleaseSummary {
                id: r.id,
                title: r.title,
                artist: format_artist_credit(&r.artist_credit),
                date: r.date.unwrap_or_default(),
                country: r.country.unwrap_or_default(),
                track_count: r.track_count.unwrap_or(0),
                score: r.score.unwrap_or(0),
                label,
                catalog_no,
            }
        })
        .collect())
}

pub fn fetch_release_detail(mbid: &str) -> Result<MbReleaseDetail, String> {
    let url = format!(
        "https://musicbrainz.org/ws/2/release/{mbid}?inc=recordings+artist-credits+labels+release-groups+isrcs&fmt=json"
    );
    let agent = build_agent();
    enforce_mb_rate_limit();
    let body = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("MusicBrainz release lookup failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("MusicBrainz release read error: {e}"))?;
    parse_mb_release_json(&body)
}

pub fn parse_mb_release_json(json_str: &str) -> Result<MbReleaseDetail, String> {
    let r: ApiRelease =
        serde_json::from_str(json_str).map_err(|e| format!("MusicBrainz release JSON error: {e}"))?;

    let album_artist = format_artist_credit(&r.artist_credit);
    let mb_artist_id = r
        .artist_credit
        .first()
        .and_then(|c| c.artist.as_ref().and_then(|a| a.id.clone()))
        .unwrap_or_default();
    let year = r
        .date
        .as_deref()
        .unwrap_or("")
        .chars()
        .take(4)
        .collect::<String>();
    let label = r
        .label_info
        .first()
        .and_then(|li| li.label.as_ref().map(|l| l.name.clone()))
        .unwrap_or_default();
    let catalog_no = r
        .label_info
        .first()
        .and_then(|li| li.catalog_number.clone())
        .unwrap_or_default();
    let country = r.country.unwrap_or_default();
    let barcode = r.barcode.unwrap_or_default();
    let (release_group_id, release_type) = match r.release_group {
        Some(rg) => {
            let mut types = Vec::new();
            if let Some(pt) = rg.primary_type {
                types.push(pt);
            }
            types.extend(rg.secondary_types);
            (rg.id.unwrap_or_default(), types.join("; "))
        }
        None => (String::new(), String::new()),
    };

    let disc_total = r.media.len().max(1) as u32;
    let mut tracks = Vec::new();
    for (medium_idx, medium) in r.media.into_iter().enumerate() {
        let disc = medium.position.unwrap_or((medium_idx + 1) as u32);
        let total_in_disc = medium.tracks.len();
        for (t_idx, tr) in medium.tracks.into_iter().enumerate() {
            let title = tr
                .title
                .or_else(|| tr.recording.as_ref().and_then(|rec| rec.title.clone()))
                .unwrap_or_default();
            let mut tr_artist = format_artist_credit(&tr.artist_credit);
            if tr_artist.is_empty()
                && let Some(rec) = &tr.recording
            {
                tr_artist = format_artist_credit(&rec.artist_credit);
            }
            if tr_artist.is_empty() {
                tr_artist = album_artist.clone();
            }
            let (recording_id, isrc) = match tr.recording {
                Some(rec) => (
                    rec.id.unwrap_or_default(),
                    rec.isrcs.into_iter().next().unwrap_or_default(),
                ),
                None => (String::new(), String::new()),
            };
            let track_mbid = tr.id.unwrap_or_else(|| recording_id.clone());
            tracks.push(MbTrackEntry {
                disc,
                position: tr.position.unwrap_or((t_idx + 1) as u32),
                total_in_disc,
                title,
                artist: tr_artist,
                length_ms: tr.length,
                recording_id,
                track_mbid,
                isrc,
            });
        }
    }

    Ok(MbReleaseDetail {
        mb_album_id: r.id.clone(),
        id: r.id,
        title: r.title,
        artist: album_artist,
        year,
        genre: String::new(),
        label,
        catalog_no,
        country,
        barcode,
        release_type,
        mb_artist_id,
        release_group_id,
        tracks,
        disc_total,
        credits: Vec::new(),
    })
}

#[derive(Debug, Deserialize)]
struct CaaIndexResponse {
    #[serde(default)]
    images: Vec<CaaImageEntry>,
}

#[derive(Debug, Deserialize)]
struct CaaImageEntry {
    #[serde(default)]
    image: String,
    #[serde(default)]
    types: Vec<String>,
    #[serde(default)]
    front: bool,
    #[serde(default)]
    back: bool,
    #[serde(default)]
    thumbnails: CaaThumbnails,
}

#[derive(Debug, Default, Deserialize)]
struct CaaThumbnails {
    #[serde(default, rename = "250")]
    s250: Option<String>,
    #[serde(default, rename = "500")]
    s500: Option<String>,
    #[serde(default, rename = "1200")]
    s1200: Option<String>,
}

fn caa_types_to_kind(entry: &CaaImageEntry) -> CoverKind {
    if entry.front || entry.types.iter().any(|t| t.eq_ignore_ascii_case("Front")) {
        CoverKind::Front
    } else if entry.back || entry.types.iter().any(|t| t.eq_ignore_ascii_case("Back")) {
        CoverKind::Back
    } else if entry.types.iter().any(|t| t.eq_ignore_ascii_case("Medium")) {
        CoverKind::Media
    } else if entry.types.iter().any(|t| t.eq_ignore_ascii_case("Booklet")) {
        CoverKind::Leaflet
    } else {
        CoverKind::Other
    }
}

pub fn fetch_cover_art_with_options(
    mbid: &str,
    res: CoverResolution,
    fetch_all: bool,
) -> Result<Vec<CoverArt>, String> {
    let agent = build_agent();
    let index_url = format!("https://coverartarchive.org/release/{mbid}");
    if let Ok(resp) = agent.get(&index_url).header("User-Agent", USER_AGENT).call()
        && let Ok(idx) = resp.into_body().read_json::<CaaIndexResponse>()
        && !idx.images.is_empty()
    {
        let limit = if fetch_all { 6 } else { 1 };
        let mut covers = Vec::new();
        for img in idx.images.iter().take(limit) {
            let chosen_url = match res {
                CoverResolution::Thumb250 => img.thumbnails.s250.as_deref().unwrap_or(&img.image),
                CoverResolution::Medium500 => img.thumbnails.s500.as_deref().unwrap_or(&img.image),
                CoverResolution::Large1200 => img.thumbnails.s1200.as_deref().unwrap_or(&img.image),
                CoverResolution::Original => &img.image,
            };
            if chosen_url.is_empty() {
                continue;
            }
            if let Ok(r) = agent.get(chosen_url).header("User-Agent", USER_AGENT).call()
                && let Ok(bytes) = r.into_body().read_to_vec()
            {
                let mime = match image::guess_format(&bytes) {
                    Ok(image::ImageFormat::Png) => "image/png",
                    Ok(image::ImageFormat::WebP) => "image/webp",
                    _ => "image/jpeg",
                };
                covers.push(CoverArt::from_bytes_typed(
                    caa_types_to_kind(img),
                    mime,
                    bytes,
                ));
            }
        }
        if !covers.is_empty() {
            covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
            return Ok(covers);
        }
    }

    let suffix = match res {
        CoverResolution::Thumb250 => "front-250",
        CoverResolution::Medium500 => "front-500",
        CoverResolution::Large1200 => "front-1200",
        CoverResolution::Original => "front",
    };
    let url = format!("https://coverartarchive.org/release/{mbid}/{suffix}");
    let bytes = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("Cover Art Archive download failed: {e}"))?
        .into_body()
        .read_to_vec()
        .map_err(|e| format!("Cover Art Archive read error: {e}"))?;
    let mime = match image::guess_format(&bytes) {
        Ok(image::ImageFormat::Png) => "image/png",
        Ok(image::ImageFormat::WebP) => "image/webp",
        _ => "image/jpeg",
    };
    Ok(vec![CoverArt::from_bytes(mime, bytes)])
}

pub fn fetch_cover_art(mbid: &str) -> Result<CoverArt, String> {
    fetch_cover_art_with_options(mbid, CoverResolution::Medium500, false)?
        .into_iter()
        .next()
        .ok_or_else(|| "No cover art found.".to_string())
}

/// Orders `local_tracks` to best match `mb_tracks` by track duration (`length_ms`).
pub fn auto_align_by_duration(local_tracks: &[&Track], mb_tracks: &[MbTrackEntry]) -> Vec<u64> {
    let mut remaining: Vec<&Track> = local_tracks.to_vec();
    let mut ordered_ids = Vec::with_capacity(local_tracks.len());

    for mb in mb_tracks {
        if remaining.is_empty() {
            break;
        }
        let target_ms = mb.length_ms.unwrap_or(0);
        if target_ms == 0 {
            let next = remaining.remove(0);
            ordered_ids.push(next.id);
            continue;
        }
        let mut best_idx = 0usize;
        let mut best_diff = u64::MAX;
        for (i, tr) in remaining.iter().enumerate() {
            let local_ms = tr.properties.duration_secs * 1000;
            let diff = local_ms.abs_diff(target_ms);
            if diff < best_diff {
                best_diff = diff;
                best_idx = i;
            }
        }
        let chosen = remaining.remove(best_idx);
        ordered_ids.push(chosen.id);
    }

    for tr in remaining {
        ordered_ids.push(tr.id);
    }
    ordered_ids
}

/// Orders `local_tracks` to best match `mb_tracks` by title similarity (Levenshtein edit distance).
pub fn auto_align_by_title(local_tracks: &[&Track], mb_tracks: &[MbTrackEntry]) -> Vec<u64> {
    let mut remaining: Vec<&Track> = local_tracks.to_vec();
    let mut ordered_ids = Vec::with_capacity(local_tracks.len());

    for mb in mb_tracks {
        if remaining.is_empty() {
            break;
        }
        let target_norm = mb.title.trim().to_lowercase();
        if target_norm.is_empty() {
            let next = remaining.remove(0);
            ordered_ids.push(next.id);
            continue;
        }
        let mut best_idx = 0usize;
        let mut best_dist = usize::MAX;
        for (i, tr) in remaining.iter().enumerate() {
            let local_norm = tr.current_tags.title.trim().to_lowercase();
            let candidate = if local_norm.is_empty() {
                tr.file_name.to_lowercase()
            } else {
                local_norm
            };
            let dist = crate::core::pattern::levenshtein_distance(&candidate, &target_norm);
            if dist < best_dist {
                best_dist = dist;
                best_idx = i;
            }
        }
        let chosen = remaining.remove(best_idx);
        ordered_ids.push(chosen.id);
    }

    for tr in remaining {
        ordered_ids.push(tr.id);
    }
    ordered_ids
}
