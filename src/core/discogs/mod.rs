mod parse;

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::core::model::{CoverArt, CoverKind};
use crate::core::online_dispatch::OnlineReleaseFetchResult;
use crate::core::online_http::{RateLimiter, build_agent, encode_query_component};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary};

pub use parse::{
    parse_discogs_image_urls, parse_discogs_position, parse_discogs_release_and_images_json,
    parse_discogs_release_json, parse_discogs_search_json,
};

const USER_AGENT: &str = "Krate/0.1.0 (+https://github.com/stargate91/krate)";
const DISCOGS_CONSUMER_KEY: &str = match option_env!("DISCOGS_CONSUMER_KEY") {
    Some(v) => v,
    None => "",
};
const DISCOGS_CONSUMER_SECRET: &str = match option_env!("DISCOGS_CONSUMER_SECRET") {
    Some(v) => v,
    None => "",
};
static DISCOGS_RATE_LIMITER: RateLimiter = RateLimiter::new(Duration::from_millis(1100));

fn discogs_auth_header(token: &str) -> Option<String> {
    let trimmed = token.trim();
    if !trimmed.is_empty() {
        return Some(format!("Discogs token={trimmed}"));
    }
    let key = DISCOGS_CONSUMER_KEY.trim();
    let secret = DISCOGS_CONSUMER_SECRET.trim();
    if !key.is_empty() && !secret.is_empty() {
        return Some(format!("Discogs key={key}, secret={secret}"));
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DiscogsSearchMode {
    #[default]
    ArtistAlbum,
    ArtistTitle,
    ArtistYear,
    ReleaseId,
}

impl DiscogsSearchMode {
    pub const ALL: [Self; 4] = [
        Self::ArtistAlbum,
        Self::ArtistTitle,
        Self::ArtistYear,
        Self::ReleaseId,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ArtistAlbum => "Artist + Album",
            Self::ArtistTitle => "Artist + Title",
            Self::ArtistYear => "Artist + Year",
            Self::ReleaseId => "Release ID",
        }
    }

    pub fn secondary_label(self) -> &'static str {
        match self {
            Self::ArtistAlbum => "Album:",
            Self::ArtistTitle => "Track Title:",
            Self::ArtistYear => "Year:",
            Self::ReleaseId => "Release ID:",
        }
    }
}

pub fn clean_discogs_release_id(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_start_matches(['[', 'r', 'R'])
        .trim_end_matches(']')
        .trim();
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        return trimmed.to_string();
    }
    if let Some(pos) = trimmed.find("/release/") {
        let after = &trimmed[pos + "/release/".len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            return digits;
        }
    }
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        return digits;
    }
    String::new()
}

pub fn build_discogs_search_url(
    artist: &str,
    secondary: &str,
    mode: DiscogsSearchMode,
) -> Result<String, String> {
    let artist_t = artist.trim();
    let sec_t = secondary.trim();
    let mut url = String::from("https://api.discogs.com/database/search?type=release&per_page=25");
    match mode {
        DiscogsSearchMode::ArtistAlbum => {
            if artist_t.is_empty() && sec_t.is_empty() {
                return Err("Enter an artist, album title, or Discogs Release ID.".to_string());
            }
            if !artist_t.is_empty() {
                url.push_str("&artist=");
                url.push_str(&encode_query_component(artist_t));
            }
            if !sec_t.is_empty() {
                url.push_str("&release_title=");
                url.push_str(&encode_query_component(sec_t));
            }
        }
        DiscogsSearchMode::ArtistTitle => {
            if artist_t.is_empty() && sec_t.is_empty() {
                return Err("Enter an artist and/or track title for Discogs.".to_string());
            }
            if !artist_t.is_empty() {
                url.push_str("&artist=");
                url.push_str(&encode_query_component(artist_t));
            }
            if !sec_t.is_empty() {
                url.push_str("&track=");
                url.push_str(&encode_query_component(sec_t));
            }
        }
        DiscogsSearchMode::ArtistYear => {
            if artist_t.is_empty() && sec_t.is_empty() {
                return Err("Enter an artist and/or release year for Discogs.".to_string());
            }
            if !artist_t.is_empty() {
                url.push_str("&artist=");
                url.push_str(&encode_query_component(artist_t));
            }
            if !sec_t.is_empty() {
                url.push_str("&year=");
                url.push_str(&encode_query_component(sec_t));
            }
        }
        DiscogsSearchMode::ReleaseId => {
            let id = clean_discogs_release_id(if sec_t.is_empty() { artist_t } else { sec_t });
            if id.is_empty() {
                return Err("Enter a numeric Discogs Release ID.".to_string());
            }
            return Ok(format!("https://api.discogs.com/releases/{id}"));
        }
    }
    Ok(url)
}

fn discogs_get_text(url: &str, token: &str, err_msg: &str) -> Result<String, String> {
    let agent = build_agent();
    DISCOGS_RATE_LIMITER.wait();
    let mut req = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json");
    if let Some(auth) = discogs_auth_header(token) {
        req = req.header("Authorization", &auth);
    }
    req.call()
        .map_err(|e| format!("{err_msg}: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Discogs read error: {e}"))
}

fn download_discogs_images(
    urls: Vec<(CoverKind, String)>,
    token: &str,
    max_images: usize,
) -> Result<Vec<CoverArt>, String> {
    let agent = build_agent();
    let auth = discogs_auth_header(token);
    let mut covers = Vec::new();
    let mut last_err: Option<String> = None;
    for (kind, img_url) in urls.into_iter().take(max_images.max(1)) {
        let mut img_req = agent.get(&img_url).header("User-Agent", USER_AGENT);
        if let Some(auth_hdr) = &auth {
            img_req = img_req.header("Authorization", auth_hdr);
        }
        match img_req
            .call()
            .map_err(|e| format!("Discogs cover download failed: {e}"))
            .and_then(|resp| {
                resp.into_body()
                    .read_to_vec()
                    .map_err(|e| format!("Discogs cover read failed: {e}"))
            }) {
            Ok(bytes) => match crate::core::online_http::detect_image_mime(&bytes) {
                Some(mime) => {
                    let mut art = CoverArt::from_bytes(mime, bytes);
                    art.pic_type = kind;
                    covers.push(art);
                }
                None => {
                    tracing::warn!(url = %img_url, len = bytes.len(), "Discogs cover response is not a valid image");
                    last_err = Some("Discogs cover response was not a valid image.".to_string());
                }
            },
            Err(e) => {
                tracing::warn!(url = %img_url, error = %e, "Failed downloading Discogs cover image");
                last_err = Some(e);
            }
        }
    }
    if covers.is_empty() {
        return Err(last_err.unwrap_or_else(|| "No cover image available on Discogs.".to_string()));
    }
    Ok(covers)
}

pub fn search_discogs(
    artist: &str,
    album: &str,
    token: &str,
) -> Result<Vec<MbReleaseSummary>, String> {
    search_discogs_with_mode(artist, album, DiscogsSearchMode::ArtistAlbum, token)
}

pub fn search_discogs_with_mode(
    artist: &str,
    secondary: &str,
    mode: DiscogsSearchMode,
    token: &str,
) -> Result<Vec<MbReleaseSummary>, String> {
    let artist_t = artist.trim();
    let sec_t = secondary.trim();

    if mode == DiscogsSearchMode::ReleaseId {
        let id = clean_discogs_release_id(if sec_t.is_empty() { artist_t } else { sec_t });
        if id.is_empty() {
            return Err("Enter a numeric Discogs Release ID.".to_string());
        }
        let detail = fetch_discogs_release(&id, token)?;
        return Ok(vec![MbReleaseSummary {
            id: detail.id,
            title: detail.title,
            artist: detail.artist,
            date: detail.year,
            country: detail.country,
            track_count: detail.tracks.len(),
            score: 100,
            label: detail.label,
            catalog_no: detail.catalog_no,
        }]);
    }

    if discogs_auth_header(token).is_none() {
        return Err(
            "Discogs search requires app credentials (.env.local at build time) or a Personal Access Token in Options -> Tag Sources."
                .to_string(),
        );
    }

    let url = build_discogs_search_url(artist_t, sec_t, mode)?;
    let body = discogs_get_text(&url, token, "Discogs search failed")?;
    parse_discogs_search_json(&body)
}

pub fn fetch_discogs_release(release_id: &str, token: &str) -> Result<MbReleaseDetail, String> {
    let url = format!("https://api.discogs.com/releases/{}", release_id.trim());
    let body = discogs_get_text(&url, token, "Discogs release lookup failed")?;
    parse_discogs_release_json(&body)
}

/// Fetches a Discogs release and optionally downloads its cover images from the same API response
/// without hitting `/releases/{id}` a second time.
pub fn fetch_discogs_release_and_covers(
    release_id: &str,
    token: &str,
    fetch_cover: bool,
    max_images: usize,
) -> OnlineReleaseFetchResult {
    let url = format!("https://api.discogs.com/releases/{}", release_id.trim());
    let body = match discogs_get_text(&url, token, "Discogs release lookup failed") {
        Ok(b) => b,
        Err(e) => return (Err(e), None),
    };
    match parse_discogs_release_and_images_json(&body) {
        Ok((detail, image_urls)) => {
            let covers = fetch_cover.then(|| download_discogs_images(image_urls, token, max_images));
            (Ok(detail), covers)
        }
        Err(e) => (Err(e), None),
    }
}

pub fn fetch_discogs_covers(
    release_id: &str,
    token: &str,
    max_images: usize,
) -> Result<Vec<CoverArt>, String> {
    let url = format!("https://api.discogs.com/releases/{}", release_id.trim());
    let body = discogs_get_text(&url, token, "Discogs cover metadata failed")?;
    let urls = parse_discogs_image_urls(&body)?;
    download_discogs_images(urls, token, max_images)
}

pub fn fetch_discogs_cover(release_id: &str, token: &str) -> Result<CoverArt, String> {
    fetch_discogs_covers(release_id, token, 1)?
        .into_iter()
        .next()
        .ok_or_else(|| "No cover image available on Discogs.".to_string())
}

#[cfg(test)]
mod tests {
    use super::{DISCOGS_CONSUMER_KEY, DISCOGS_CONSUMER_SECRET, discogs_auth_header};

    #[test]
    fn discogs_auth_header_uses_app_credentials_when_token_empty() {
        let hdr = discogs_auth_header("   ");
        if DISCOGS_CONSUMER_KEY.is_empty() || DISCOGS_CONSUMER_SECRET.is_empty() {
            assert_eq!(hdr, None);
        } else {
            let expected = format!(
                "Discogs key={}, secret={}",
                DISCOGS_CONSUMER_KEY, DISCOGS_CONSUMER_SECRET
            );
            assert_eq!(hdr.as_deref(), Some(expected.as_str()));
        }
    }

    #[test]
    fn discogs_auth_header_prefers_user_token_when_set() {
        assert_eq!(
            discogs_auth_header(" my_tok ").as_deref(),
            Some("Discogs token=my_tok")
        );
    }
}

