use regex::RegexBuilder;
use serde_json::Value;

use crate::core::model::CoverArt;
use crate::core::online_types::{
    MbReleaseDetail, MbReleaseSummary, MbTrackEntry, build_agent, encode_query_component,
};

const USER_AGENT: &str = "Krate/0.1.0 (+https://github.com/stargate91/krate)";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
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

fn decode_html(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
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

pub fn build_bandcamp_search_url(artist: &str, album: &str, opts: &BandcampSearchOptions) -> Result<String, String> {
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

pub fn parse_bandcamp_search_html(
    html: &str,
    include_tracks: bool,
) -> Result<Vec<MbReleaseSummary>, String> {
    let block_re = RegexBuilder::new(r#"(?s)<li class="searchresult\b[^"]*">(.*?)</li>"#)
        .build()
        .map_err(|e| format!("Regex error: {e}"))?;
    let item_type_re = RegexBuilder::new(r#"(?s)<div class="itemtype">\s*([^<]+?)\s*</div>"#)
        .build()
        .map_err(|e| format!("Regex error: {e}"))?;
    let heading_re =
        RegexBuilder::new(r#"(?s)<div class="heading">\s*<a[^>]*href="([^"]+)"[^>]*>(.*?)</a>"#)
            .build()
            .map_err(|e| format!("Regex error: {e}"))?;
    let subhead_re = RegexBuilder::new(r#"(?s)<div class="subhead">(.*?)</div>"#)
        .build()
        .map_err(|e| format!("Regex error: {e}"))?;
    let released_re = RegexBuilder::new(r#"(?s)<div class="released">\s*released\s+([^<]+?)\s*</div>"#)
        .build()
        .map_err(|e| format!("Regex error: {e}"))?;
    let length_re = RegexBuilder::new(r#"(\d+)\s+tracks?"#)
        .case_insensitive(true)
        .build()
        .map_err(|e| format!("Regex error: {e}"))?;
    let strip_tags = RegexBuilder::new(r"<[^>]+>")
        .build()
        .map_err(|e| format!("Regex error: {e}"))?;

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
            id: url,
            title,
            artist,
            date,
            country: String::new(),
            track_count,
            score: (100usize.saturating_sub(idx * 2)) as u32,
            label: item_type,
            catalog_no: String::new(),
        });
    }
    Ok(out)
}

pub fn parse_bandcamp_release_html(
    html: &str,
    url: &str,
    opts: &BandcampSearchOptions,
) -> Result<(MbReleaseDetail, Option<String>), String> {
    let tralbum_re = RegexBuilder::new(r#"data-tralbum="([^"]+)""#)
        .build()
        .map_err(|e| format!("Regex error: {e}"))?;
    let og_img_re = RegexBuilder::new(r#"<meta\s+property="og:image"\s+content="([^"]+)""#)
        .case_insensitive(true)
        .build()
        .map_err(|e| format!("Regex error: {e}"))?;
    let tag_re = RegexBuilder::new(r#"class="tag"[^>]*>([^<]+)<"#)
        .build()
        .map_err(|e| format!("Regex error: {e}"))?;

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
        genre,
        label: String::new(),
        catalog_no: String::new(),
        country: String::new(),
        barcode: String::new(),
        release_type: tralbum
            .get("item_type")
            .and_then(|v| v.as_str())
            .unwrap_or("album")
            .to_string(),
        mb_album_id: String::new(),
        mb_artist_id: String::new(),
        release_group_id: String::new(),
        tracks,
        disc_total: 1,
        credits,
    };
    Ok((detail, cover_url))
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
    let agent = build_agent();
    let body = match agent
        .get(url.trim())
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
                Some(
                    agent
                        .get(&cu)
                        .header("User-Agent", USER_AGENT)
                        .call()
                        .map_err(|e| format!("Bandcamp cover failed: {e}"))
                        .and_then(|r| {
                            r.into_body()
                                .read_to_vec()
                                .map_err(|e| format!("Bandcamp cover read error: {e}"))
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
        Err(e) => (Err(e), None),
    }
}

