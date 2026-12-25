use serde::Deserialize;

use crate::core::model::{CoverArt, CoverKind};
use crate::core::online_http::{build_agent, fetch_cover_from_url};
use crate::core::online_types::CoverResolution;

const USER_AGENT: &str = "Krate/0.1.0 (https://github.com/stargate91/krate)";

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
    let trimmed = mbid.trim();
    if trimmed.is_empty() {
        return Err("MusicBrainz release MBID cannot be empty.".to_string());
    }
    let agent = build_agent();
    let index_url = format!("https://coverartarchive.org/release/{trimmed}");
    match agent.get(&index_url).header("User-Agent", USER_AGENT).call() {
        Ok(resp) => {
            let idx = resp
                .into_body()
                .read_json::<CaaIndexResponse>()
                .map_err(|e| {
                    tracing::warn!(mbid = %trimmed, error = %e, "Failed parsing Cover Art Archive index JSON");
                    format!("Cover Art Archive index parse error: {e}")
                })?;
            if idx.images.is_empty() {
                return Err("No cover art entries returned by Cover Art Archive.".to_string());
            }
            let limit = if fetch_all { 6 } else { 1 };
            let mut covers = Vec::new();
            let mut last_err: Option<String> = None;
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
                match fetch_cover_from_url(
                    &agent,
                    chosen_url,
                    USER_AGENT,
                    caa_types_to_kind(img),
                    "Cover Art Archive download failed",
                    "Cover Art Archive read error",
                ) {
                    Ok(art) => covers.push(art),
                    Err(e) => {
                        tracing::warn!(mbid = %trimmed, url = %chosen_url, error = %e, "Cover Art Archive image download failed");
                        last_err = Some(e);
                    }
                }
            }
            if !covers.is_empty() {
                covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
                return Ok(covers);
            }
            return Err(last_err.unwrap_or_else(|| "No valid cover URLs in Cover Art Archive index.".to_string()));
        }
        Err(ureq::Error::StatusCode(404)) => {
            tracing::debug!(mbid = %trimmed, "Cover Art Archive index returned 404; trying direct /front endpoint");
        }
        Err(e) => {
            tracing::warn!(mbid = %trimmed, error = %e, "Cover Art Archive index request failed");
            return Err(format!("Cover Art Archive index request failed: {e}"));
        }
    }

    let suffix = match res {
        CoverResolution::Thumb250 => "front-250",
        CoverResolution::Medium500 => "front-500",
        CoverResolution::Large1200 => "front-1200",
        CoverResolution::Original => "front",
    };
    let url = format!("https://coverartarchive.org/release/{trimmed}/{suffix}");
    let art = fetch_cover_from_url(
        &agent,
        &url,
        USER_AGENT,
        CoverKind::Front,
        "Cover Art Archive download failed",
        "Cover Art Archive read error",
    )?;
    Ok(vec![art])
}

pub fn fetch_cover_art(mbid: &str) -> Result<CoverArt, String> {
    fetch_cover_art_with_options(mbid, CoverResolution::Medium500, false)?
        .into_iter()
        .next()
        .ok_or_else(|| "No cover art found.".to_string())
}

