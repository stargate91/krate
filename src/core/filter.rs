use std::cmp::Ordering;

use crate::core::model::Track;
use crate::core::settings::ColumnId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortSpec {
    pub column: ColumnId,
    pub ascending: bool,
}

impl Default for SortSpec {
    fn default() -> Self {
        Self {
            column: ColumnId::FileName,
            ascending: true,
        }
    }
}

/// Zero-allocation case-insensitive substring check.
/// Expects `needle_lower` to already be lowercased.
fn contains_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let h = haystack.as_bytes();
        let n = needle_lower.as_bytes();
        if n.len() > h.len() {
            return false;
        }
        return h
            .windows(n.len())
            .any(|win| win.iter().zip(n).all(|(&a, &b)| a.to_ascii_lowercase() == b));
    }

    for (start_idx, _) in haystack.char_indices() {
        let mut h_lower = haystack[start_idx..].chars().flat_map(|c| c.to_lowercase());
        let mut n_chars = needle_lower.chars();
        let matched = loop {
            match n_chars.next() {
                None => break true,
                Some(nc) => match h_lower.next() {
                    Some(hc) if hc == nc => continue,
                    _ => break false,
                },
            }
        };
        if matched {
            return true;
        }
    }
    false
}

/// Zero-allocation case-insensitive ordering (ASCII fast-path).
fn cmp_ignore_case(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        for (&ca, &cb) in a.as_bytes().iter().zip(b.as_bytes().iter()) {
            let ord = ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase());
            if ord != Ordering::Equal {
                return ord;
            }
        }
        return a.len().cmp(&b.len());
    }

    let mut ia = a.chars().flat_map(|c| c.to_lowercase());
    let mut ib = b.chars().flat_map(|c| c.to_lowercase());
    loop {
        match (ia.next(), ib.next()) {
            (Some(ca), Some(cb)) => {
                let ord = ca.cmp(&cb);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
}

pub fn matches_filter(track: &Track, query: &str, only_dirty: bool) -> bool {
    if only_dirty && !track.is_dirty() {
        return false;
    }
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }

    let tags = &track.current_tags;
    for raw_token in trimmed.split_whitespace() {
        let token = raw_token.to_lowercase();
        if let Some((prefix, value)) = token.split_once(':') {
            let matched = match prefix {
                "artist" => contains_ignore_case(&tags.artist, value),
                "album" => contains_ignore_case(&tags.album, value),
                "title" => contains_ignore_case(&tags.title, value),
                "year" => contains_ignore_case(&tags.year, value),
                "genre" => contains_ignore_case(&tags.genre, value),
                "file" | "filename" => contains_ignore_case(&track.file_name, value),
                "ext" | "format" => track
                    .path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| contains_ignore_case(e, value))
                    .unwrap_or(false),
                "dirty" | "modified" => match value {
                    "true" | "1" | "yes" | "igen" => track.is_dirty(),
                    "false" | "0" | "no" | "nem" => !track.is_dirty(),
                    _ => true,
                },
                "cover" => match value {
                    "yes" | "true" | "1" | "igen" => track.cover_edit.has_cover(),
                    "no" | "false" | "0" | "nem" => !track.cover_edit.has_cover(),
                    _ => true,
                },
                _ => contains_any_field(track, &token),
            };
            if !matched {
                return false;
            }
        } else if !contains_any_field(track, &token) {
            return false;
        }
    }

    true
}

fn contains_any_field(track: &Track, needle_lower: &str) -> bool {
    let t = &track.current_tags;
    contains_ignore_case(&track.file_name, needle_lower)
        || contains_ignore_case(&t.title, needle_lower)
        || contains_ignore_case(&t.artist, needle_lower)
        || contains_ignore_case(&t.album, needle_lower)
        || contains_ignore_case(&t.album_artist, needle_lower)
        || contains_ignore_case(&t.composer, needle_lower)
        || contains_ignore_case(&t.genre, needle_lower)
        || contains_ignore_case(&t.year, needle_lower)
        || contains_ignore_case(&t.comment, needle_lower)
}

fn parse_leading_num(s: &str) -> Option<u32> {
    let mut num: u32 = 0;
    let mut found = false;
    for b in s.trim().bytes() {
        if b.is_ascii_digit() {
            found = true;
            num = num.saturating_mul(10).saturating_add((b - b'0') as u32);
        } else {
            break;
        }
    }
    found.then_some(num)
}

pub fn compare_tracks(a: &Track, b: &Track, sort: SortSpec) -> Ordering {
    let ord = match sort.column {
        ColumnId::Dirty => a.is_dirty().cmp(&b.is_dirty()),
        ColumnId::FileName => cmp_ignore_case(&a.file_name, &b.file_name),
        ColumnId::Title => cmp_ignore_case(&a.current_tags.title, &b.current_tags.title),
        ColumnId::Artist => cmp_ignore_case(&a.current_tags.artist, &b.current_tags.artist),
        ColumnId::Album => cmp_ignore_case(&a.current_tags.album, &b.current_tags.album),
        ColumnId::AlbumArtist => {
            cmp_ignore_case(&a.current_tags.album_artist, &b.current_tags.album_artist)
        }
        ColumnId::Composer => {
            cmp_ignore_case(&a.current_tags.composer, &b.current_tags.composer)
        }
        ColumnId::Year => a.current_tags.year.cmp(&b.current_tags.year),
        ColumnId::Track => {
            let na = parse_leading_num(&a.current_tags.track);
            let nb = parse_leading_num(&b.current_tags.track);
            match (na, nb) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => a.current_tags.track.cmp(&b.current_tags.track),
            }
        }
        ColumnId::Genre => cmp_ignore_case(&a.current_tags.genre, &b.current_tags.genre),
        ColumnId::Duration => a.properties.duration_secs.cmp(&b.properties.duration_secs),
        ColumnId::Bitrate => a.properties.bitrate_kbps.cmp(&b.properties.bitrate_kbps),
        ColumnId::Format => a.properties.format_name.cmp(&b.properties.format_name),
    };

    let ord = if ord == Ordering::Equal {
        cmp_ignore_case(&a.file_name, &b.file_name)
    } else {
        ord
    };

    if sort.ascending { ord } else { ord.reverse() }
}
