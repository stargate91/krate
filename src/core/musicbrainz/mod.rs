mod parse;

use std::time::Duration;

use crate::core::online_http::{RateLimiter, build_agent, encode_query_component};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary};

pub use crate::core::cover_art_archive::{fetch_cover_art, fetch_cover_art_with_options};
pub use parse::{parse_mb_release_json, parse_mb_search_json};

const USER_AGENT: &str = "Krate/0.1.0 (https://github.com/stargate91/krate)";
static MB_RATE_LIMITER: RateLimiter = RateLimiter::new(Duration::from_millis(1150));

fn mb_get_json(url: &str, err_prefix: &str) -> Result<String, String> {
    let agent = build_agent();
    let max_attempts = 3usize;
    for attempt in 0..max_attempts {
        MB_RATE_LIMITER.wait();
        match agent
            .get(url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/json")
            .call()
        {
            Ok(resp) => {
                return resp
                    .into_body()
                    .read_to_string()
                    .map_err(|e| format!("{err_prefix} read error: {e}"));
            }
            Err(ureq::Error::StatusCode(code)) if (code == 503 || code == 429) && attempt + 1 < max_attempts => {
                let backoff_ms = 1500 * (attempt as u64 + 1);
                tracing::debug!(code, attempt, backoff_ms, "MusicBrainz returned transient busy/rate status; retrying");
                std::thread::sleep(Duration::from_millis(backoff_ms));
            }
            Err(ureq::Error::StatusCode(503)) => {
                return Err(format!(
                    "{err_prefix}: MusicBrainz server is temporarily busy (HTTP 503). Please try again in a few seconds."
                ));
            }
            Err(e) => {
                return Err(format!("{err_prefix}: {e}"));
            }
        }
    }
    Err(format!("{err_prefix}: MusicBrainz request failed after retries."))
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

    let body = mb_get_json(&url, "MusicBrainz search failed")?;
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
    let body = mb_get_json(&url, "MusicBrainz release lookup failed")?;
    parse_mb_release_json(&body)
}

