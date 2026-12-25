use std::collections::HashMap;

use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};

use super::parser::SrcScriptDef;
use super::vm::execute_src_script_with_options;

pub fn parse_src_index_output(def: &SrcScriptDef, body: &str) -> Vec<MbReleaseSummary> {
    parse_src_index_output_with_settings(def, body, &HashMap::new())
}

pub fn parse_src_index_output_with_settings(
    def: &SrcScriptDef,
    body: &str,
    settings: &HashMap<String, String>,
) -> Vec<MbReleaseSummary> {
    let outputs = execute_src_script_with_options(&def.parser_index, body, None, settings);
    let raw = outputs
        .get("OUTPUT")
        .or_else(|| outputs.values().next())
        .map(String::as_str)
        .unwrap_or("");
    let fmt_cols: Vec<String> = def
        .index_format
        .split('|')
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();

    let mut results = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let cells: Vec<&str> = l.split('|').collect();
        let mut id = String::new();
        let mut title = String::new();
        let mut artist = String::new();
        let mut date = String::new();
        let mut country = String::new();
        let mut track_count = 0usize;
        let mut label = String::new();

        for (c_idx, col) in fmt_cols.iter().enumerate() {
            let val = cells.get(c_idx).copied().unwrap_or("").trim();
            match col.as_str() {
                "%_url%" => id = val.to_string(),
                "%album%" | "%title%" => title = val.to_string(),
                "%artist%" | "%albumartist%" => artist = val.to_string(),
                "%year%" | "%date%" => date = val.to_string(),
                "%country%" => country = val.to_string(),
                "%_tracks%" | "%tracks%" => track_count = val.parse().unwrap_or(0),
                "%publisher%" | "%label%" => label = val.to_string(),
                _ => {}
            }
        }
        if id.is_empty() && title.is_empty() {
            continue;
        }
        results.push(MbReleaseSummary {
            id,
            title,
            artist,
            date,
            country,
            track_count,
            score: (100usize.saturating_sub(idx * 2)) as u32,
            label,
            catalog_no: String::new(),
        });
    }
    results
}

pub fn parse_src_album_output(
    def: &SrcScriptDef,
    id: &str,
    body: &str,
) -> (MbReleaseDetail, Option<String>) {
    parse_src_album_output_with_settings(def, id, body, &HashMap::new())
}

pub fn parse_src_album_output_with_settings(
    def: &SrcScriptDef,
    id: &str,
    body: &str,
    settings: &HashMap<String, String>,
) -> (MbReleaseDetail, Option<String>) {
    let outputs = execute_src_script_with_options(&def.parser_album, body, None, settings);
    let get = |k: &str| outputs.get(k).map(|s| s.trim().to_string()).unwrap_or_default();
    let split_pipe = |k: &str| -> Vec<String> {
        outputs
            .get(k)
            .map(|s| s.split('|').map(|p| p.trim().to_string()).collect())
            .unwrap_or_default()
    };

    let album_title = get("ALBUM");
    let album_artist = {
        let aa = get("ALBUMARTIST");
        if aa.is_empty() { get("ARTIST") } else { aa }
    };
    let track_titles = split_pipe("TRACKS");
    let alt_titles = split_pipe("TITLE");
    let titles = if !track_titles.is_empty() && track_titles.iter().any(|t| !t.is_empty()) {
        track_titles
    } else {
        alt_titles
    };
    let artists = split_pipe("ARTIST");
    let lengths = split_pipe("_LENGTH");

    let track_total = titles.iter().filter(|t| !t.is_empty()).count();
    let mut tracks = Vec::new();
    for (idx, t_title) in titles.into_iter().enumerate() {
        if t_title.is_empty() {
            continue;
        }
        let tr_art = artists
            .get(idx)
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| album_artist.clone());
        let length_ms = lengths
            .get(idx)
            .and_then(|s| s.parse::<u64>().ok())
            .map(|v| if v < 10_000 { v * 1000 } else { v });
        tracks.push(MbTrackEntry {
            disc: 1,
            position: (idx + 1) as u32,
            total_in_disc: track_total,
            title: t_title,
            artist: tr_art,
            length_ms,
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        });
    }

    let cover_url = {
        let u = get("COVERURL");
        (!u.is_empty()).then_some(u)
    };

    let detail = MbReleaseDetail {
        id: id.to_string(),
        title: album_title,
        artist: album_artist,
        year: get("YEAR").chars().take(4).collect(),
        genre: get("GENRE"),
        label: get("PUBLISHER"),
        catalog_no: get("CATALOGNUMBER"),
        country: get("COUNTRY"),
        barcode: get("BARCODE"),
        release_type: get("MEDIATYPE"),
        mb_album_id: String::new(),
        mb_artist_id: String::new(),
        release_group_id: String::new(),
        tracks,
        disc_total: 1,
        credits: Vec::new(),
    };
    (detail, cover_url)
}

