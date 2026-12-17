use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::core::model::{CoverArt, Track};

const USER_AGENT: &str = "Krate/0.1.0 (https://github.com/krate-audio/krate)";
static LAST_MB_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);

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
}

#[derive(Debug, Clone)]
pub struct MbTrackEntry {
    pub disc: u32,
    pub position: u32,
    pub total_in_disc: usize,
    pub title: String,
    pub artist: String,
    pub length_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct MbReleaseDetail {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: String,
    pub tracks: Vec<MbTrackEntry>,
    pub disc_total: u32,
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
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<ApiArtistCredit>,
    #[serde(rename = "track-count", default)]
    track_count: Option<usize>,
    #[serde(default)]
    media: Vec<ApiMedium>,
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
    title: Option<String>,
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<ApiArtistCredit>,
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

fn encode_query_component(input: &str) -> String {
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

fn build_agent() -> ureq::Agent {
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
        .map(|r| MbReleaseSummary {
            id: r.id,
            title: r.title,
            artist: format_artist_credit(&r.artist_credit),
            date: r.date.unwrap_or_default(),
            country: r.country.unwrap_or_default(),
            track_count: r.track_count.unwrap_or(0),
            score: r.score.unwrap_or(0),
        })
        .collect())
}

pub fn fetch_release_detail(mbid: &str) -> Result<MbReleaseDetail, String> {
    let url = format!(
        "https://musicbrainz.org/ws/2/release/{mbid}?inc=recordings+artist-credits&fmt=json"
    );
    let agent = build_agent();
    enforce_mb_rate_limit();
    let r: ApiRelease = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("MusicBrainz release lookup failed: {e}"))?
        .into_body()
        .read_json()
        .map_err(|e| format!("MusicBrainz release JSON error: {e}"))?;

    let album_artist = format_artist_credit(&r.artist_credit);
    let year = r
        .date
        .as_deref()
        .unwrap_or("")
        .chars()
        .take(4)
        .collect::<String>();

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
            tracks.push(MbTrackEntry {
                disc,
                position: tr.position.unwrap_or((t_idx + 1) as u32),
                total_in_disc,
                title,
                artist: tr_artist,
                length_ms: tr.length,
            });
        }
    }

    Ok(MbReleaseDetail {
        id: r.id,
        title: r.title,
        artist: album_artist,
        year,
        tracks,
        disc_total,
    })
}

pub fn fetch_cover_art(mbid: &str) -> Result<CoverArt, String> {
    let url = format!("https://coverartarchive.org/release/{mbid}/front-500");
    let agent = build_agent();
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

    Ok(CoverArt::from_bytes(mime, bytes))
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

