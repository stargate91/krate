mod parse;

use crate::core::model::{CoverArt, CoverKind};
use crate::core::online_http::{build_agent, encode_query_component, fetch_cover_from_url};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary};

pub use parse::{parse_deezer_release_json, parse_deezer_search_json};

const USER_AGENT: &str = "Krate/0.1.0 (+https://github.com/stargate91/krate)";

pub fn build_deezer_search_url(artist: &str, album: &str) -> Result<String, String> {
    let a = artist.trim();
    let al = album.trim();
    if a.is_empty() && al.is_empty() {
        return Err("Enter an artist or album query for Deezer.".to_string());
    }
    let query = match (a.is_empty(), al.is_empty()) {
        (false, false) => format!("artist:\"{a}\" album:\"{al}\""),
        (false, true) => a.to_string(),
        (true, false) => al.to_string(),
        (true, true) => unreachable!(),
    };
    Ok(format!(
        "https://api.deezer.com/search/album?q={}&limit=25",
        encode_query_component(&query)
    ))
}

pub fn search_deezer(artist: &str, album: &str) -> Result<Vec<MbReleaseSummary>, String> {
    let url = build_deezer_search_url(artist, album)?;
    let agent = build_agent();
    let body = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("Deezer search failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Deezer read error: {e}"))?;
    parse_deezer_search_json(&body)
}

pub fn fetch_deezer_release(
    id: &str,
    fetch_cover: bool,
) -> (Result<MbReleaseDetail, String>, Option<Result<CoverArt, String>>) {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return (Err("Deezer album ID cannot be empty.".to_string()), None);
    }
    let url = format!("https://api.deezer.com/album/{trimmed}");
    let agent = build_agent();
    let body = match agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("Deezer album fetch failed: {e}"))
        .and_then(|r| {
            r.into_body()
                .read_to_string()
                .map_err(|e| format!("Deezer read error: {e}"))
        }) {
        Ok(b) => b,
        Err(e) => return (Err(e), None),
    };
    match parse_deezer_release_json(&body) {
        Ok((detail, cover_url_opt)) => {
            let cover = if fetch_cover && let Some(cu) = cover_url_opt {
                Some(fetch_cover_from_url(
                    &agent,
                    &cu,
                    USER_AGENT,
                    CoverKind::Front,
                    "Deezer cover failed",
                    "Deezer cover read error",
                ))
            } else {
                None
            };
            (Ok(detail), cover)
        }
        Err(e) => (Err(e), None),
    }
}

