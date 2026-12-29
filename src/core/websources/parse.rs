use std::collections::HashMap;

use serde_json::Value;

use super::config::WebSourceDef;
use crate::core::online_http::{json_extract_string, json_get_value};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};

pub fn parse_websource_search_json(
    def: &WebSourceDef,
    body: &str,
) -> Result<Vec<MbReleaseSummary>, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| format!("{} JSON parse error: {e}", def.name))?;
    let arr_val = json_get_value(&root, &def.results_array_path)
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            format!(
                "{}: results array not found at '{}'",
                def.name, def.results_array_path
            )
        })?;

    let mut out = Vec::new();
    for (idx, item) in arr_val.iter().enumerate() {
        if let (Some(ff), Some(fe)) = (
            &def.search_mappings.filter_field,
            &def.search_mappings.filter_equals,
        ) && json_extract_string(item, ff) != *fe
        {
            continue;
        }
        let id = json_extract_string(item, &def.search_mappings.id);
        let title = json_extract_string(item, &def.search_mappings.title);
        if id.is_empty() && title.is_empty() {
            continue;
        }
        let date_raw = json_extract_string(item, &def.search_mappings.date);
        let date: String = date_raw.chars().take(10).collect();
        let track_count = json_extract_string(item, &def.search_mappings.track_count)
            .parse::<usize>()
            .unwrap_or(0);
        out.push(MbReleaseSummary {
            id,
            title,
            artist: json_extract_string(item, &def.search_mappings.artist),
            date,
            country: json_extract_string(item, &def.search_mappings.country),
            track_count,
            score: (100usize.saturating_sub(idx * 2)) as u32,
            label: json_extract_string(item, &def.search_mappings.label),
            catalog_no: String::new(),
            ..Default::default()
        });
    }
    Ok(out)
}

pub fn parse_websource_release_json(
    def: &WebSourceDef,
    fallback_id: &str,
    body: &str,
) -> Result<(MbReleaseDetail, Option<String>), String> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| format!("{} JSON parse error: {e}", def.name))?;
    let rel_path = def.release_mappings.release_object_path.trim();
    let rel_obj = if rel_path.is_empty() {
        &root
    } else {
        json_get_value(&root, rel_path).ok_or_else(|| {
            format!(
                "{} release JSON missing expected object path '{rel_path}'.",
                def.name
            )
        })?
    };
    let m = &def.release_mappings;

    let id = {
        let extracted = json_extract_string(rel_obj, &m.id);
        if extracted.is_empty() {
            fallback_id.to_string()
        } else {
            extracted
        }
    };
    let album_artist = json_extract_string(rel_obj, &m.artist);
    let year: String = json_extract_string(rel_obj, &m.year).chars().take(4).collect();
    let mut cover_url = json_extract_string(rel_obj, &m.cover_url);
    if !cover_url.is_empty()
        && let Some((from, to)) = &m.cover_url_replace
    {
        cover_url = cover_url.replace(from, to);
    }

    let arr = json_get_value(&root, &m.tracks_array_path)
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            format!(
                "{} release JSON missing tracks array at '{}'.",
                def.name, m.tracks_array_path
            )
        })?
        .clone();

    let mut filtered_items = Vec::new();
    for item in arr {
        if let (Some(ff), Some(fe)) = (&m.track_filter_field, &m.track_filter_equals)
            && json_extract_string(&item, ff) != *fe
        {
            continue;
        }
        filtered_items.push(item);
    }

    let mut disc_counts: HashMap<u32, usize> = HashMap::new();
    let mut parsed_rows = Vec::new();
    let mut disc_total = 1u32;
    for (idx, item) in filtered_items.iter().enumerate() {
        let disc = json_extract_string(item, &m.track_disc)
            .parse::<u32>()
            .unwrap_or(1)
            .max(1);
        disc_total = disc_total.max(disc);
        *disc_counts.entry(disc).or_insert(0) += 1;
        let pos = json_extract_string(item, &m.track_number)
            .parse::<u32>()
            .unwrap_or((idx + 1) as u32);
        let tr_artist = {
            let s = json_extract_string(item, &m.track_artist);
            if s.is_empty() { album_artist.clone() } else { s }
        };
        let dur_ms = json_extract_string(item, &m.track_duration_ms)
            .parse::<u64>()
            .ok();
        parsed_rows.push((
            disc,
            pos,
            json_extract_string(item, &m.track_title),
            tr_artist,
            dur_ms,
        ));
    }

    let tracks = parsed_rows
        .into_iter()
        .map(|(disc, position, title, artist, length_ms)| MbTrackEntry {
            disc,
            position,
            total_in_disc: disc_counts.get(&disc).copied().unwrap_or(0),
            title,
            artist,
            length_ms,
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        })
        .collect();

    let detail = MbReleaseDetail {
        id,
        title: json_extract_string(rel_obj, &m.title),
        artist: album_artist,
        year,
        genre: json_extract_string(rel_obj, &m.genre),
        label: json_extract_string(rel_obj, &m.label),
        catalog_no: String::new(),
        country: json_extract_string(rel_obj, &m.country),
        barcode: String::new(),
        release_type: String::new(),
        mb_album_id: String::new(),
        mb_artist_id: String::new(),
        release_group_id: String::new(),
        tracks,
        disc_total,
        credits: Vec::new(),
        ..Default::default()
    };
    Ok((detail, (!cover_url.is_empty()).then_some(cover_url)))
}

