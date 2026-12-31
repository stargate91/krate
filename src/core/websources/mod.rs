mod config;
pub mod mp3tag_src;
mod parse;

use crate::core::model::{CoverArt, CoverKind};
use crate::core::online_http::{build_agent, encode_query_component, fetch_cover_from_url};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary};

pub use config::{
    ReleaseFieldMappings, SearchFieldMappings, WebSourceDef, builtin_web_sources,
    default_websources_dir, load_web_sources,
};
pub use mp3tag_src::{
    Mp3tagSrcDef, parse_mp3tag_src, parse_mp3tag_src_album, parse_mp3tag_src_index,
};
pub use parse::{parse_websource_release_json, parse_websource_search_json};

pub fn search_websource(
    def: &WebSourceDef,
    artist: &str,
    album: &str,
) -> Result<Vec<MbReleaseSummary>, String> {
    let joined = format!("{} {}", artist.trim(), album.trim()).trim().to_string();
    if joined.is_empty() {
        return Err("Enter an artist or album query.".to_string());
    }
    if let Some(ref src) = def.mp3tag_src {
        let url = mp3tag_src::build_mp3tag_src_search_url(src, artist, album);
        let ua = if src.user_agent.trim().is_empty() {
            "Krate/0.1.0"
        } else {
            src.user_agent.trim()
        };
        let body = build_agent()
            .get(&url)
            .header("User-Agent", ua)
            .call()
            .map_err(|e| format!("{} search failed: {e}", def.name))?
            .into_body()
            .read_to_string()
            .map_err(|e| format!("{} read error: {e}", def.name))?;
        return parse_mp3tag_src_index(src, &body);
    }

    if def.base_search_url.trim().is_empty() {
        return Err(format!("Web source '{}' has empty base_search_url.", def.name));
    }
    let url = def
        .base_search_url
        .replace("{artist}", &encode_query_component(artist.trim()))
        .replace("{album}", &encode_query_component(album.trim()))
        .replace("{query}", &encode_query_component(&joined));

    let agent = build_agent();
    let mut req = agent.get(&url).header("User-Agent", "Krate/0.1.0");
    for (k, v) in &def.headers {
        req = req.header(k, v);
    }
    let body = req
        .call()
        .map_err(|e| format!("{} search failed: {e}", def.name))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("{} read error: {e}", def.name))?;
    parse_websource_search_json(def, &body)
}

pub fn fetch_websource_release(
    def: &WebSourceDef,
    id: &str,
    fetch_cover: bool,
) -> (Result<MbReleaseDetail, String>, Option<Result<CoverArt, String>>) {
    if let Some(ref src) = def.mp3tag_src {
        let url = mp3tag_src::build_mp3tag_src_album_url(src, id);
        let ua = if src.user_agent.trim().is_empty() {
            "Krate/0.1.0"
        } else {
            src.user_agent.trim()
        };
        let agent = build_agent();
        let body = match agent
            .get(&url)
            .header("User-Agent", ua)
            .call()
            .map_err(|e| format!("{} release fetch failed: {e}", def.name))
            .and_then(|resp| {
                resp.into_body()
                    .read_to_string()
                    .map_err(|e| format!("{} read error: {e}", def.name))
            }) {
            Ok(b) => b,
            Err(e) => return (Err(e), None),
        };
        return match parse_mp3tag_src_album(src, id, &body) {
            Ok((detail, cover_url_opt)) => {
                let cover = if fetch_cover && let Some(cu) = cover_url_opt {
                    Some(fetch_cover_from_url(
                        &agent,
                        &cu,
                        ua,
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
        };
    }

    if def.base_release_url.trim().is_empty() {
        return (
            Err(format!("Web source '{}' has empty base_release_url.", def.name)),
            None,
        );
    }
    let url = def
        .base_release_url
        .replace("{id}", &encode_query_component(id.trim()));
    let agent = build_agent();
    let mut req = agent.get(&url).header("User-Agent", "Krate/0.1.0");
    for (k, v) in &def.headers {
        req = req.header(k, v);
    }
    let body = match req
        .call()
        .map_err(|e| format!("{} release fetch failed: {e}", def.name))
        .and_then(|resp| {
            resp.into_body()
                .read_to_string()
                .map_err(|e| format!("{} read error: {e}", def.name))
        }) {
        Ok(b) => b,
        Err(e) => return (Err(e), None),
    };

    match parse_websource_release_json(def, id, &body) {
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

