use std::sync::OnceLock;

use regex::{Regex, RegexBuilder};
use serde_json::Value;

use super::BandcampDateFormat;
use super::BandcampSearchOptions;
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};
use crate::core::text_util::decode_html_entities;

fn decode_html(s: &str) -> String {
    decode_html_entities(s)
}

fn month_abbr_to_num(m: &str) -> Option<&'static str> {
    match m.to_ascii_lowercase().as_str() {
        "jan" | "january" => Some("01"),
        "feb" | "february" => Some("02"),
        "mar" | "march" => Some("03"),
        "apr" | "april" => Some("04"),
        "may" => Some("05"),
        "jun" | "june" => Some("06"),
        "jul" | "july" => Some("07"),
        "aug" | "august" => Some("08"),
        "sep" | "sept" | "september" => Some("09"),
        "oct" | "october" => Some("10"),
        "nov" | "november" => Some("11"),
        "dec" | "december" => Some("12"),
        _ => None,
    }
}

/// Parses Bandcamp release date strings like `"14 Nov 2023 00:00:00 GMT"` or `"2023-11-14"`
/// into either `YYYY` or `YYYY-MM-DD`.
pub fn format_bandcamp_date(raw: &str, fmt: BandcampDateFormat) -> String {
    let t = raw.trim();
    if t.len() >= 10
        && t.as_bytes()[4] == b'-'
        && t.as_bytes()[7] == b'-'
        && t[..4].chars().all(|c| c.is_ascii_digit())
    {
        return match fmt {
            BandcampDateFormat::YearOnly => t[..4].to_string(),
            BandcampDateFormat::FullDate => t[..10].to_string(),
        };
    }

    let parts: Vec<&str> = t.split_whitespace().collect();
    if parts.len() >= 3
        && let Some(mon) = month_abbr_to_num(parts[1])
        && parts[2].len() == 4
        && parts[2].chars().all(|c| c.is_ascii_digit())
        && let Ok(day) = parts[0].parse::<u32>()
    {
        return match fmt {
            BandcampDateFormat::YearOnly => parts[2].to_string(),
            BandcampDateFormat::FullDate => format!("{}-{mon}-{day:02}", parts[2]),
        };
    }

    for tok in t.split(|c: char| !c.is_ascii_digit()) {
        if tok.len() == 4 {
            return tok.to_string();
        }
    }
    String::new()
}

fn compile_cached(slot: &'static OnceLock<Regex>, pattern: &str, case_insensitive: bool) -> &'static Regex {
    slot.get_or_init(|| {
        RegexBuilder::new(pattern)
            .case_insensitive(case_insensitive)
            .build()
            .expect("valid static Bandcamp regex")
    })
}

pub fn parse_bandcamp_search_html(
    html: &str,
    include_tracks: bool,
) -> Result<Vec<MbReleaseSummary>, String> {
    static BLOCK_RE: OnceLock<Regex> = OnceLock::new();
    static ITEM_TYPE_RE: OnceLock<Regex> = OnceLock::new();
    static HEADING_RE: OnceLock<Regex> = OnceLock::new();
    static SUBHEAD_RE: OnceLock<Regex> = OnceLock::new();
    static RELEASED_RE: OnceLock<Regex> = OnceLock::new();
    static LENGTH_RE: OnceLock<Regex> = OnceLock::new();
    static STRIP_TAGS_RE: OnceLock<Regex> = OnceLock::new();

    let block_re = compile_cached(&BLOCK_RE, r#"(?s)<li class="searchresult\b[^"]*">(.*?)</li>"#, false);
    let item_type_re = compile_cached(&ITEM_TYPE_RE, r#"(?s)<div class="itemtype">\s*([^<]+?)\s*</div>"#, false);
    let heading_re = compile_cached(&HEADING_RE, r#"(?s)<div class="heading">\s*<a[^>]*href="([^"]+)"[^>]*>(.*?)</a>"#, false);
    let subhead_re = compile_cached(&SUBHEAD_RE, r#"(?s)<div class="subhead">(.*?)</div>"#, false);
    let released_re = compile_cached(&RELEASED_RE, r#"(?s)<div class="released">\s*released\s+([^<]+?)\s*</div>"#, false);
    let length_re = compile_cached(&LENGTH_RE, r#"(\d+)\s+tracks?"#, true);
    let strip_tags = compile_cached(&STRIP_TAGS_RE, r"<[^>]+>", false);

    if html.contains("<title>Client Challenge</title>") || html.contains("/_fs-ch-") {
        return Err(
            "Bandcamp search is gated by an anti-bot JavaScript challenge (Client Challenge) and cannot be queried directly over HTTP."
                .to_string(),
        );
    }

    let mut out = Vec::new();
    for (idx, cap) in block_re.captures_iter(html).enumerate() {
        let block = &cap[1];
        let item_type = item_type_re
            .captures(block)
            .map(|c| c[1].trim().to_ascii_uppercase())
            .unwrap_or_default();
        if !include_tracks && item_type == "TRACK" {
            continue;
        }
        if item_type != "ALBUM" && item_type != "TRACK" {
            continue;
        }
        let Some(hcap) = heading_re.captures(block) else {
            continue;
        };
        let raw_url = decode_html(hcap[1].trim());
        let url = raw_url.split('?').next().unwrap_or(&raw_url).to_string();
        let title_clean = decode_html(&strip_tags.replace_all(&hcap[2], "")).trim().to_string();
        let title = if item_type == "TRACK" {
            format!("[Track] {title_clean}")
        } else {
            title_clean
        };

        let subhead = subhead_re
            .captures(block)
            .map(|c| decode_html(&strip_tags.replace_all(&c[1], "")).trim().to_string())
            .unwrap_or_default();
        let artist = subhead
            .strip_prefix("by ")
            .or_else(|| subhead.rsplit_once(" by ").map(|(_, a)| a))
            .unwrap_or(&subhead)
            .trim()
            .to_string();

        let date = released_re
            .captures(block)
            .map(|c| format_bandcamp_date(&c[1], BandcampDateFormat::FullDate))
            .unwrap_or_default();
        let track_count = length_re
            .captures(block)
            .and_then(|c| c[1].parse::<usize>().ok())
            .unwrap_or(if item_type == "TRACK" { 1 } else { 0 });

        out.push(MbReleaseSummary {
            id: url.clone(),
            title,
            artist,
            date,
            country: String::new(),
            track_count,
            score: (100usize.saturating_sub(idx * 2)) as u32,
            label: item_type.clone(),
            catalog_no: String::new(),
            format: item_type,
            preview_url: url,
            ..Default::default()
        });
    }
    Ok(out)
}

pub fn parse_bandcamp_release_html(
    html: &str,
    url: &str,
    opts: &BandcampSearchOptions,
) -> Result<(MbReleaseDetail, Option<String>), String> {
    static TRALBUM_RE: OnceLock<Regex> = OnceLock::new();
    static OG_IMG_RE: OnceLock<Regex> = OnceLock::new();
    static TAG_RE: OnceLock<Regex> = OnceLock::new();

    let tralbum_re = compile_cached(&TRALBUM_RE, r#"data-tralbum="([^"]+)""#, false);
    let og_img_re = compile_cached(&OG_IMG_RE, r#"<meta\s+property="og:image"\s+content="([^"]+)""#, true);
    let tag_re = compile_cached(&TAG_RE, r#"class="tag"[^>]*>([^<]+)<"#, false);

    let raw_json = tralbum_re
        .captures(html)
        .map(|c| decode_html(&c[1]))
        .ok_or_else(|| "Bandcamp data-tralbum metadata not found on page.".to_string())?;
    let tralbum: Value =
        serde_json::from_str(&raw_json).map_err(|e| format!("Bandcamp JSON error: {e}"))?;

    let current = tralbum.get("current").unwrap_or(&tralbum);
    let album_artist = tralbum
        .get("artist")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let cur_title = current
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let album_title = tralbum
        .get("album_title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cur_title)
        .to_string();
    let raw_date = current
        .get("release_date")
        .or_else(|| tralbum.get("album_release_date"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let year = format_bandcamp_date(raw_date, opts.date_format);
    let full_date = format_bandcamp_date(raw_date, BandcampDateFormat::FullDate);
    let release_date = if full_date.len() > 4 {
        full_date
    } else {
        String::new()
    };

    let art_id = tralbum.get("art_id").and_then(|v| v.as_u64());
    let cover_url = if let Some(aid) = art_id {
        let suffix = if opts.highest_quality_cover { "_0" } else { "_10" };
        Some(format!("https://f4.bcbits.com/img/a{aid:010}{suffix}.jpg"))
    } else {
        og_img_re.captures(html).map(|c| {
            let u = c[1].trim().to_string();
            if opts.highest_quality_cover {
                u.replace("_10.", "_0.").replace("_5.", "_0.")
            } else {
                u
            }
        })
    };

    let genres: Vec<String> = tag_re
        .captures_iter(html)
        .map(|c| decode_html(c[1].trim()))
        .filter(|s| !s.is_empty())
        .take(3)
        .collect();
    let genre = genres.join(r"\\");

    let trackinfo = tralbum
        .get("trackinfo")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let track_total = trackinfo.len().max(1);
    let mut tracks = Vec::new();
    for (idx, item) in trackinfo.iter().enumerate() {
        let pos = item
            .get("track_num")
            .and_then(|v| v.as_u64())
            .map(|n| n as u32)
            .filter(|&n| n > 0)
            .unwrap_or((idx + 1) as u32);
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or(&cur_title)
            .trim()
            .to_string();
        let tr_artist = item
            .get("artist")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&album_artist)
            .to_string();
        let dur_ms = item
            .get("duration")
            .and_then(|v| v.as_f64())
            .filter(|&d| d > 0.0)
            .map(|d| (d * 1000.0).round() as u64);
        tracks.push(MbTrackEntry {
            disc: 1,
            position: pos,
            total_in_disc: track_total,
            title,
            artist: tr_artist,
            length_ms: dur_ms,
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        });
    }
    if tracks.is_empty() && !cur_title.is_empty() {
        tracks.push(MbTrackEntry {
            disc: 1,
            position: 1,
            total_in_disc: 1,
            title: cur_title,
            artist: album_artist.clone(),
            length_ms: None,
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        });
    }

    let mut credits = Vec::new();
    if !url.trim().is_empty() {
        credits.push(("WWW".to_string(), url.trim().to_string()));
    }
    let detail = MbReleaseDetail {
        id: url.to_string(),
        title: album_title,
        artist: album_artist,
        year,
        release_date,
        genre,
        release_type: tralbum
            .get("item_type")
            .and_then(|v| v.as_str())
            .unwrap_or("album")
            .to_string(),
        release_url: url.trim().to_string(),
        tracks,
        disc_total: 1,
        credits,
        ..Default::default()
    };
    Ok((detail, cover_url))
}

#[cfg(test)]
mod tests {
    use super::parse_bandcamp_search_html;

    #[test]
    fn bandcamp_client_challenge_returns_clear_error() {
        let html = r#"<!DOCTYPE html><html><head><title>Client Challenge</title></head><body><script src="/_fs-ch-123/a.js"></script></body></html>"#;
        let err = parse_bandcamp_search_html(html, true).unwrap_err();
        assert!(err.contains("Client Challenge"));
    }
}

