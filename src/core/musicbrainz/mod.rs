mod parse;

use std::time::Duration;

use crate::core::online_http::{RateLimiter, build_agent, encode_query_component};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary};

pub use crate::core::cover_art_archive::{fetch_cover_art, fetch_cover_art_with_options};
pub use parse::{parse_mb_release_json, parse_mb_search_json};

const USER_AGENT: &str = "Krate/0.1.0 (https://github.com/stargate91/krate)";
static MB_RATE_LIMITER: RateLimiter = RateLimiter::new(Duration::from_millis(1100));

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
    MB_RATE_LIMITER.wait();
    let body = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| format!("MusicBrainz search failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("MusicBrainz read error: {e}"))?;

    parse_mb_search_json(&body)
}

pub fn fetch_release_detail(mbid: &str) -> Result<MbReleaseDetail, String> {
    let trimmed = mbid.trim();
    if trimmed.is_empty() {
        return Err("MusicBrainz release MBID cannot be empty.".to_string());
    }
    let url = format!(
        "https://musicbrainz.org/ws/2/release/{}?inc=recordings+artist-credits+labels+release-groups+isrcs&fmt=json",
        encode_query_component(trimmed)
    );
    let agent = build_agent();
    MB_RATE_LIMITER.wait();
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

