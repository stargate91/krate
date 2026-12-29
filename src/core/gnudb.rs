use crate::core::online_http::{build_agent, encode_query_component};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};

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
                ..Default::default()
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
                    ..Default::default()
                });
            }
        }
    }
    results
}

pub fn parse_cddb_read_response(id_key: &str, body: &str) -> Result<MbReleaseDetail, String> {
    let first_line = body.lines().next().map(str::trim).unwrap_or("");
    if first_line.starts_with('4') || first_line.starts_with('5') {
        return Err(format!("GnuDB server error: {first_line}"));
    }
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
                    match k["TTITLE".len()..].parse::<u32>() {
                        Ok(idx) => {
                            track_titles.entry(idx).or_default().push_str(v);
                        }
                        Err(e) => {
                            tracing::warn!(key = %k, error = %e, "Invalid GnuDB TTITLE index");
                        }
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
        ..Default::default()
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
    let header = body.lines().next().map(str::trim).unwrap_or("");
    if header.starts_with('4') || header.starts_with('5') {
        return Err(format!("GnuDB server error: {header}"));
    }
    if !(header.starts_with("200")
        || header.starts_with("202")
        || header.starts_with("210")
        || header.starts_with("211"))
    {
        return Err(format!("Unexpected GnuDB response: {header}"));
    }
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

