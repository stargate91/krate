mod parse;

use serde::{Deserialize, Serialize};

use crate::core::model::{CoverArt, CoverKind};
use crate::core::online_http::{build_agent, encode_query_component, fetch_cover_from_url};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary};

pub use parse::{parse_itunes_release_json, parse_itunes_search_json, rewrite_itunes_artwork_url};

pub const ITUNES_COUNTRIES: &[(&str, &str)] = &[
    ("us", "United States (US)"),
    ("gb", "United Kingdom (GB)"),
    ("de", "Germany (DE)"),
    ("hu", "Hungary (HU)"),
    ("fr", "France (FR)"),
    ("jp", "Japan (JP)"),
    ("ca", "Canada (CA)"),
    ("au", "Australia (AU)"),
    ("nl", "Netherlands (NL)"),
    ("it", "Italy (IT)"),
    ("es", "Spain (ES)"),
    ("se", "Sweden (SE)"),
    ("pl", "Poland (PL)"),
    ("at", "Austria (AT)"),
    ("ch", "Switzerland (CH)"),
    ("be", "Belgium (BE)"),
    ("br", "Brazil (BR)"),
    ("kr", "South Korea (KR)"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItunesSearchOptions {
    pub country: String,
    pub cover_size: u32,
    pub apple_music_mode: bool,
}

impl Default for ItunesSearchOptions {
    fn default() -> Self {
        Self {
            country: "us".to_string(),
            cover_size: 3000,
            apple_music_mode: false,
        }
    }
}

pub fn build_itunes_search_url(
    artist: &str,
    album: &str,
    opts: &ItunesSearchOptions,
) -> Result<String, String> {
    let query = format!("{} {}", artist.trim(), album.trim()).trim().to_string();
    if query.is_empty() {
        return Err("Enter an artist or album query.".to_string());
    }
    let cc = if opts.country.trim().is_empty() {
        "us".to_string()
    } else {
        opts.country.trim().to_ascii_lowercase()
    };
    Ok(format!(
        "https://itunes.apple.com/search?term={}&entity=album&country={}&limit=25",
        encode_query_component(&query),
        encode_query_component(&cc)
    ))
}

pub fn build_itunes_lookup_url(id: &str, opts: &ItunesSearchOptions) -> String {
    let cc = if opts.country.trim().is_empty() {
        "us".to_string()
    } else {
        opts.country.trim().to_ascii_lowercase()
    };
    format!(
        "https://itunes.apple.com/lookup?id={}&entity=song&country={}&limit=200",
        encode_query_component(id.trim()),
        encode_query_component(&cc)
    )
}

pub fn search_itunes_with_options(
    artist: &str,
    album: &str,
    opts: &ItunesSearchOptions,
) -> Result<Vec<MbReleaseSummary>, String> {
    let url = build_itunes_search_url(artist, album, opts)?;
    let agent = build_agent();
    let body = agent
        .get(&url)
        .header("User-Agent", "Krate/0.1.0")
        .call()
        .map_err(|e| format!("iTunes/Apple Music search failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("iTunes/Apple Music read error: {e}"))?;
    parse_itunes_search_json(&body)
}

pub fn fetch_itunes_release_with_options(
    id: &str,
    fetch_cover: bool,
    opts: &ItunesSearchOptions,
) -> (Result<MbReleaseDetail, String>, Option<Result<CoverArt, String>>) {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return (Err("iTunes/Apple Music collection ID cannot be empty.".to_string()), None);
    }
    let url = build_itunes_lookup_url(trimmed, opts);
    let agent = build_agent();
    let body = match agent
        .get(&url)
        .header("User-Agent", "Krate/0.1.0")
        .call()
        .map_err(|e| format!("iTunes/Apple Music lookup failed: {e}"))
        .and_then(|r| {
            r.into_body()
                .read_to_string()
                .map_err(|e| format!("iTunes/Apple Music read error: {e}"))
        }) {
        Ok(b) => b,
        Err(e) => return (Err(e), None),
    };
    match parse_itunes_release_json(id, &body, opts) {
        Ok((detail, cover_url_opt)) => {
            let cover = if fetch_cover && let Some(cu) = cover_url_opt {
                Some(fetch_cover_from_url(
                    &agent,
                    &cu,
                    "Krate/0.1.0",
                    CoverKind::Front,
                    "Cover download failed",
                    "Cover read error",
                ))
            } else {
                None
            };
            (Ok(detail), cover)
        }
        Err(e) => (Err(e), None),
    }
}

