use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::core::online_types::{
    MbReleaseDetail, MbReleaseSummary, MbTrackEntry, build_agent, encode_query_component,
};

#[derive(Debug, Deserialize)]
struct FpCalcOutput {
    duration: f64,
    fingerprint: String,
}

#[derive(Debug, Deserialize)]
struct AcoustIdResponse {
    #[serde(default)]
    status: String,
    #[serde(default)]
    results: Vec<AcoustIdResult>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdResult {
    #[serde(default)]
    score: f64,
    #[serde(default)]
    recordings: Vec<AcoustIdRecording>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdRecording {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    artists: Vec<AcoustIdArtist>,
    #[serde(default)]
    releasegroups: Vec<AcoustIdReleaseGroup>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdArtist {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct AcoustIdReleaseGroup {
    #[serde(default)]
    title: String,
    #[serde(default)]
    releases: Vec<AcoustIdRelease>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdRelease {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    country: Option<String>,
    #[serde(default)]
    date: Option<AcoustIdDate>,
    #[serde(default)]
    track_count: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdDate {
    year: Option<u32>,
}

pub fn run_fpcalc(path: &Path) -> Result<(u64, String), String> {
    let output = Command::new("fpcalc")
        .arg("-json")
        .arg(path)
        .output()
        .map_err(|e| {
            format!(
                "Failed to launch Chromaprint 'fpcalc' CLI ({e}). Ensure fpcalc is installed in PATH."
            )
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("fpcalc failed: {}", stderr.trim()));
    }
    let parsed: FpCalcOutput = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Failed to parse fpcalc JSON: {e}"))?;
    Ok((parsed.duration.round().max(1.0) as u64, parsed.fingerprint))
}

pub fn parse_acoustid_json(json_str: &str) -> Result<Vec<MbReleaseSummary>, String> {
    let resp: AcoustIdResponse = serde_json::from_str(json_str)
        .map_err(|e| format!("AcoustID JSON parse error: {e}"))?;
    if !resp.status.is_empty() && resp.status != "ok" {
        return Err(format!("AcoustID returned status '{}'", resp.status));
    }

    let mut seen_ids = std::collections::HashSet::new();
    let mut out = Vec::new();
    for res in resp.results {
        let score = (res.score * 100.0).round().clamp(0.0, 100.0) as u32;
        for rec in res.recordings {
            let rec_artist = rec
                .artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            for rg in rec.releasegroups {
                for rel in rg.releases {
                    if rel.id.is_empty() || !seen_ids.insert(rel.id.clone()) {
                        continue;
                    }
                    let title = rel.title.unwrap_or_else(|| rg.title.clone());
                    let year = rel
                        .date
                        .and_then(|d| d.year)
                        .map(|y| y.to_string())
                        .unwrap_or_default();
                    out.push(MbReleaseSummary {
                        id: rel.id,
                        title,
                        artist: if rec_artist.is_empty() {
                            rec.title.clone().unwrap_or_default()
                        } else {
                            rec_artist.clone()
                        },
                        date: year,
                        country: rel.country.unwrap_or_default(),
                        track_count: rel.track_count.unwrap_or(0),
                        score,
                        label: "AcoustID".to_string(),
                        catalog_no: String::new(),
                    });
                }
            }
        }
    }
    Ok(out)
}

pub fn lookup_acoustid(path: &Path, api_key: &str) -> Result<Vec<MbReleaseSummary>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Enter your AcoustID client API key in Settings / Provider bar.".to_string());
    }
    let (duration_secs, fingerprint) = run_fpcalc(path)?;
    let url = format!(
        "https://api.acoustid.org/v2/lookup?client={}&meta=recordings+releasegroups+releases&duration={}&fingerprint={}",
        encode_query_component(key),
        duration_secs,
        encode_query_component(&fingerprint)
    );
    let agent = build_agent();
    let body = agent
        .get(&url)
        .header("User-Agent", "Krate/0.1.0")
        .call()
        .map_err(|e| format!("AcoustID HTTP request failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("AcoustID read error: {e}"))?;
    parse_acoustid_json(&body)
}

fn cddb_sum_digits(mut n: u32) -> u32 {
    let mut sum = 0;
    while n > 0 {
        sum += n % 10;
        n /= 10;
    }
    sum
}

/// Computes a Freedb/CDDB 8-hex disc ID, frame offsets (75 fps), and total disc length in seconds.
pub fn compute_cddb_discid(track_durations_secs: &[u64]) -> (String, Vec<u32>, u32) {
    if track_durations_secs.is_empty() {
        return ("00000000".to_string(), Vec::new(), 0);
    }
    let mut offsets = Vec::with_capacity(track_durations_secs.len());
    let mut current_frames: u32 = 150; // standard 2s CD lead-in
    let mut digit_sum: u32 = 0;
    for &dur in track_durations_secs {
        offsets.push(current_frames);
        let sec_pos = current_frames / 75;
        digit_sum += cddb_sum_digits(sec_pos);
        current_frames = current_frames.saturating_add((dur.max(1) as u32) * 75);
    }
    let total_secs = current_frames / 75;
    let lead_out_secs = total_secs.saturating_sub(2);
    let disc_id = ((digit_sum % 255) << 24)
        | (lead_out_secs << 8)
        | ((track_durations_secs.len() as u32) & 0xFF);
    (format!("{disc_id:08x}"), offsets, total_secs)
}

pub fn parse_cddb_query_response(body: &str) -> Vec<MbReleaseSummary> {
    let mut results = Vec::new();
    let mut lines = body.lines();
    let Some(header) = lines.next() else {
        return results;
    };
    let trimmed_hdr = header.trim();
    if let Some(rest) = trimmed_hdr.strip_prefix("200 ") {
        if let Some((cat, after_cat)) = rest.split_once(' ')
            && let Some((disc_id, title_line)) = after_cat.split_once(' ')
        {
            let (artist, album) = title_line
                .split_once(" / ")
                .unwrap_or(("", title_line));
            results.push(MbReleaseSummary {
                id: format!("{cat}/{disc_id}"),
                title: album.trim().to_string(),
                artist: artist.trim().to_string(),
                date: String::new(),
                country: String::new(),
                track_count: 0,
                score: 100,
                label: format!("GnuDB ({cat})"),
                catalog_no: disc_id.to_string(),
            });
        }
        return results;
    }

    if trimmed_hdr.starts_with("210 ") || trimmed_hdr.starts_with("211 ") {
        for line in lines {
            let l = line.trim();
            if l == "." {
                break;
            }
            if let Some((cat, after_cat)) = l.split_once(' ')
                && let Some((disc_id, title_line)) = after_cat.split_once(' ')
            {
                let (artist, album) = title_line
                    .split_once(" / ")
                    .unwrap_or(("", title_line));
                results.push(MbReleaseSummary {
                    id: format!("{cat}/{disc_id}"),
                    title: album.trim().to_string(),
                    artist: artist.trim().to_string(),
                    date: String::new(),
                    country: String::new(),
                    track_count: 0,
                    score: 90,
                    label: format!("GnuDB ({cat})"),
                    catalog_no: disc_id.to_string(),
                });
            }
        }
    }
    results
}

pub fn parse_cddb_read_response(id_key: &str, body: &str) -> Result<MbReleaseDetail, String> {
    let mut dtitle = String::new();
    let mut dyear = String::new();
    let mut dgenre = String::new();
    let mut track_titles: std::collections::BTreeMap<u32, String> = std::collections::BTreeMap::new();

    for line in body.lines() {
        let l = line.trim();
        if l == "." || l.starts_with('#') || l.starts_with("210 ") {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            match k {
                "DTITLE" => dtitle.push_str(v),
                "DYEAR" => dyear.push_str(v),
                "DGENRE" => dgenre.push_str(v),
                _ if k.starts_with("TTITLE") => {
                    if let Ok(idx) = k["TTITLE".len()..].parse::<u32>() {
                        track_titles.entry(idx).or_default().push_str(v);
                    }
                }
                _ => {}
            }
        }
    }

    if track_titles.is_empty() && dtitle.is_empty() {
        return Err("No valid CDDB release entry found.".to_string());
    }

    let (album_artist, album_title) = dtitle
        .split_once(" / ")
        .map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
        .unwrap_or_else(|| (String::new(), dtitle.trim().to_string()));

    let total_tracks = track_titles.len();
    let tracks = track_titles
        .into_iter()
        .map(|(idx, title)| {
            let (tr_artist, tr_title) = title
                .split_once(" / ")
                .map(|(a, t)| (a.trim().to_string(), t.trim().to_string()))
                .unwrap_or_else(|| (album_artist.clone(), title.trim().to_string()));
            MbTrackEntry {
                disc: 1,
                position: idx + 1,
                total_in_disc: total_tracks,
                title: tr_title,
                artist: tr_artist,
                length_ms: None,
                recording_id: String::new(),
                track_mbid: String::new(),
                isrc: String::new(),
            }
        })
        .collect();

    Ok(MbReleaseDetail {
        id: id_key.to_string(),
        title: album_title,
        artist: album_artist,
        year: dyear.trim().chars().take(4).collect(),
        genre: dgenre.trim().to_string(),
        label: "GnuDB".to_string(),
        catalog_no: id_key.to_string(),
        country: String::new(),
        barcode: String::new(),
        release_type: String::new(),
        mb_album_id: String::new(),
        mb_artist_id: String::new(),
        release_group_id: String::new(),
        tracks,
        disc_total: 1,
        credits: Vec::new(),
    })
}

pub fn search_gnudb(track_durations_secs: &[u64]) -> Result<Vec<MbReleaseSummary>, String> {
    if track_durations_secs.is_empty() {
        return Err("Load tracks before running a GnuDB CDDB TOC lookup.".to_string());
    }
    let (disc_id, offsets, total_secs) = compute_cddb_discid(track_durations_secs);
    let offsets_str = offsets
        .iter()
        .map(|o| o.to_string())
        .collect::<Vec<_>>()
        .join("+");
    let cmd = format!(
        "cddb+query+{}+{}+{}+{}",
        disc_id,
        offsets.len(),
        offsets_str,
        total_secs
    );
    let url = format!(
        "https://gnudb.gnudb.org/~cddb/cddb.cgi?cmd={cmd}&hello=user+localhost+Krate+0.1&proto=6"
    );
    let agent = build_agent();
    let body = agent
        .get(&url)
        .header("User-Agent", "Krate/0.1.0")
        .call()
        .map_err(|e| format!("GnuDB query failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("GnuDB response error: {e}"))?;
    Ok(parse_cddb_query_response(&body))
}

pub fn fetch_gnudb_release(category_discid: &str) -> Result<MbReleaseDetail, String> {
    let (cat, disc_id) = category_discid
        .split_once('/')
        .ok_or_else(|| "Invalid GnuDB ID (expected category/discid).".to_string())?;
    let url = format!(
        "https://gnudb.gnudb.org/~cddb/cddb.cgi?cmd=cddb+read+{}+{}&hello=user+localhost+Krate+0.1&proto=6",
        encode_query_component(cat),
        encode_query_component(disc_id)
    );
    let agent = build_agent();
    let body = agent
        .get(&url)
        .header("User-Agent", "Krate/0.1.0")
        .call()
        .map_err(|e| format!("GnuDB read failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("GnuDB read error: {e}"))?;
    parse_cddb_read_response(category_discid, &body)
}

