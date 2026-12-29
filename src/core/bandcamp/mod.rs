mod parse;

use serde::{Deserialize, Serialize};

use crate::core::model::{CoverArt, CoverKind};
use crate::core::online_http::{build_agent, encode_query_component, fetch_cover_from_url};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary};

pub use parse::{format_bandcamp_date, parse_bandcamp_release_html, parse_bandcamp_search_html};

const USER_AGENT: &str = "Krate/0.1.0 (+https://github.com/stargate91/krate)";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BandcampDateFormat {
    #[default]
    YearOnly,
    FullDate,
}

impl BandcampDateFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::YearOnly => "yyyy",
            Self::FullDate => "yyyy-mm-dd",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BandcampSearchOptions {
    pub date_format: BandcampDateFormat,
    pub highest_quality_cover: bool,
    pub include_tracks: bool,
}

impl Default for BandcampSearchOptions {
    fn default() -> Self {
        Self {
            date_format: BandcampDateFormat::YearOnly,
            highest_quality_cover: true,
            include_tracks: true,
        }
    }
}

pub fn build_bandcamp_search_url(
    artist: &str,
    album: &str,
    opts: &BandcampSearchOptions,
) -> Result<String, String> {
    let q = format!("{} {}", artist.trim(), album.trim()).trim().to_string();
    if q.is_empty() {
        return Err("Enter an artist, album, or track query for Bandcamp.".to_string());
    }
    let item_type = if opts.include_tracks { "" } else { "&item_type=a" };
    Ok(format!(
        "https://bandcamp.com/search?q={}{item_type}",
        encode_query_component(&q)
    ))
}

pub fn search_bandcamp(
    artist: &str,
    album: &str,
    opts: &BandcampSearchOptions,
) -> Result<Vec<MbReleaseSummary>, String> {
    let url = build_bandcamp_search_url(artist, album, opts)?;
    let agent = build_agent();
    let body = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("Bandcamp search failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Bandcamp read error: {e}"))?;
    parse_bandcamp_search_html(&body, opts.include_tracks)
}

pub fn fetch_bandcamp_release(
    url: &str,
    fetch_cover: bool,
    opts: &BandcampSearchOptions,
) -> (Result<MbReleaseDetail, String>, Option<Result<CoverArt, String>>) {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return (Err("Bandcamp release URL cannot be empty.".to_string()), None);
    }
    let agent = build_agent();
    let body = match agent
        .get(trimmed)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("Bandcamp page fetch failed: {e}"))
        .and_then(|r| {
            r.into_body()
                .read_to_string()
                .map_err(|e| format!("Bandcamp page read error: {e}"))
        }) {
        Ok(b) => b,
        Err(e) => return (Err(e), None),
    };
    match parse_bandcamp_release_html(&body, url, opts) {
        Ok((detail, cover_url_opt)) => {
            let cover = if fetch_cover && let Some(cu) = cover_url_opt {
                Some(fetch_cover_from_url(
                    &agent,
                    &cu,
                    USER_AGENT,
                    CoverKind::Front,
                    "Bandcamp cover failed",
                    "Bandcamp cover read error",
                ))
            } else {
                None
            };
            (Ok(detail), cover)
        }
        Err(e) => (Err(e), None),
    }
}

