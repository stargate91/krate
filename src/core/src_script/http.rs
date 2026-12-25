use std::collections::HashMap;

use crate::core::model::CoverArt;
use crate::core::online_types::{
    MbReleaseDetail, MbReleaseSummary, build_agent, encode_query_component,
};

use super::mapper::{parse_src_album_output_with_settings, parse_src_index_output_with_settings};
use super::parser::SrcScriptDef;
use super::vm::apply_src_settings_placeholders;

pub fn search_src_script(def: &SrcScriptDef, query: &str) -> Result<Vec<MbReleaseSummary>, String> {
    search_src_script_with_settings(def, query, &HashMap::new())
}

pub fn search_src_script_with_settings(
    def: &SrcScriptDef,
    query: &str,
    settings: &HashMap<String, String>,
) -> Result<Vec<MbReleaseSummary>, String> {
    let encoded = encode_query_component(query.trim()).replace('+', &def.word_separator);
    let url = apply_src_settings_placeholders(&def.index_url.replace("%s", &encoded), settings);
    let agent = build_agent();
    let body = agent
        .get(&url)
        .header("User-Agent", &def.user_agent)
        .call()
        .map_err(|e| format!("{} search failed: {e}", def.name))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("{} read error: {e}", def.name))?;
    Ok(parse_src_index_output_with_settings(def, &body, settings))
}

pub fn fetch_src_release(
    def: &SrcScriptDef,
    id: &str,
    fetch_cover: bool,
) -> (Result<MbReleaseDetail, String>, Option<Result<CoverArt, String>>) {
    fetch_src_release_with_settings(def, id, fetch_cover, &HashMap::new())
}

pub fn fetch_src_release_with_settings(
    def: &SrcScriptDef,
    id: &str,
    fetch_cover: bool,
    settings: &HashMap<String, String>,
) -> (Result<MbReleaseDetail, String>, Option<Result<CoverArt, String>>) {
    let raw_url = if id.starts_with("http://") || id.starts_with("https://") {
        id.to_string()
    } else if def.album_url.contains("%s") {
        def.album_url.replace("%s", id)
    } else {
        format!("{}{}", def.album_url, id)
    };
    let url = apply_src_settings_placeholders(&raw_url, settings);
    let agent = build_agent();
    let body = match agent
        .get(&url)
        .header("User-Agent", &def.user_agent)
        .call()
        .map_err(|e| format!("{} release fetch failed: {e}", def.name))
        .and_then(|r| {
            r.into_body()
                .read_to_string()
                .map_err(|e| format!("{} read error: {e}", def.name))
        }) {
        Ok(b) => b,
        Err(e) => return (Err(e), None),
    };
    let (detail, cover_url) = parse_src_album_output_with_settings(def, id, &body, settings);
    let cover = if fetch_cover && let Some(cu) = cover_url {
        Some(
            agent
                .get(&cu)
                .header("User-Agent", &def.user_agent)
                .call()
                .map_err(|e| format!("Cover fetch failed: {e}"))
                .and_then(|r| {
                    r.into_body()
                        .read_to_vec()
                        .map_err(|e| format!("Cover read error: {e}"))
                })
                .map(|bytes| {
                    let mime = match image::guess_format(&bytes) {
                        Ok(image::ImageFormat::Png) => "image/png",
                        Ok(image::ImageFormat::WebP) => "image/webp",
                        _ => "image/jpeg",
                    };
                    CoverArt::from_bytes(mime, bytes)
                }),
        )
    } else {
        None
    };
    (Ok(detail), cover)
}

