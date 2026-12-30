use std::cmp::Ordering;
use std::sync::OnceLock;

use regex::{Regex, RegexBuilder};

/// Computes the Levenshtein edit distance (in Unicode scalar values) between two strings.
pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    let va: Vec<char> = a.chars().collect();
    let vb: Vec<char> = b.chars().collect();
    let mut prev = Vec::new();
    let mut curr = Vec::new();
    levenshtein_chars_with_bufs(&va, &vb, &mut prev, &mut curr)
}

/// Computes Levenshtein distance on pre-decoded char slices reusing caller-provided scratch buffers.
pub fn levenshtein_chars_with_bufs(
    va: &[char],
    vb: &[char],
    prev: &mut Vec<usize>,
    curr: &mut Vec<usize>,
) -> usize {
    if va.is_empty() {
        return vb.len();
    }
    if vb.is_empty() {
        return va.len();
    }
    prev.clear();
    prev.extend(0..=vb.len());
    curr.resize(vb.len() + 1, 0);
    for (i, &ca) in va.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in vb.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(prev, curr);
    }
    prev[vb.len()]
}

/// Decodes common named, decimal (`&#123;`), and hex (`&#x1F;`) HTML entities.
pub fn decode_html_entities(s: &str) -> String {
    static RE_DEC: OnceLock<Regex> = OnceLock::new();
    static RE_HEX: OnceLock<Regex> = OnceLock::new();

    let mut out = s
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");
    let re_dec = RE_DEC.get_or_init(|| {
        RegexBuilder::new(r"&#(\d+);")
            .build()
            .expect("valid static decimal HTML entity regex")
    });
    out = re_dec
        .replace_all(&out, |caps: &regex::Captures| {
            caps[1]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_else(|| caps[0].to_string())
        })
        .into_owned();
    let re_hex = RE_HEX.get_or_init(|| {
        RegexBuilder::new(r"&#[xX]([0-9a-fA-F]+);")
            .build()
            .expect("valid static hex HTML entity regex")
    });
    out = re_hex
        .replace_all(&out, |caps: &regex::Captures| {
            u32::from_str_radix(&caps[1], 16)
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string())
                .unwrap_or_else(|| caps[0].to_string())
        })
        .into_owned();
    out
}

/// Percent-decodes URL query/form components (`+` -> space, `%XX` -> byte).
pub fn url_decode_str(s: &str) -> String {
    let mut bytes = Vec::with_capacity(s.len());
    let raw = s.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'+' {
            bytes.push(b' ');
            i += 1;
        } else if raw[i] == b'%'
            && i + 2 < raw.len()
            && let Ok(h1) = std::str::from_utf8(&raw[i + 1..i + 3])
            && let Ok(b) = u8::from_str_radix(h1, 16)
        {
            bytes.push(b);
            i += 3;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Zero-allocation case-insensitive ordering (ASCII fast-path).
pub fn cmp_ignore_case(a: &str, b: &str) -> Ordering {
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

pub fn cmp_natural_ci(a: &str, b: &str) -> Ordering {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let mut ia = 0usize;
    let mut ib = 0usize;

    while ia < ab.len() && ib < bb.len() {
        let ba = ab[ia];
        let bb_byte = bb[ib];
        if ba.is_ascii_digit() && bb_byte.is_ascii_digit() {
            let mut ea = ia + 1;
            while ea < ab.len() && ab[ea].is_ascii_digit() {
                ea += 1;
            }
            let mut eb = ib + 1;
            while eb < bb.len() && bb[eb].is_ascii_digit() {
                eb += 1;
            }
            let da = &ab[ia..ea];
            let db = &bb[ib..eb];
            let va_start = da.iter().position(|&c| c != b'0').unwrap_or(da.len());
            let vb_start = db.iter().position(|&c| c != b'0').unwrap_or(db.len());
            let va = &da[va_start..];
            let vb = &db[vb_start..];
            let ord = va
                .len()
                .cmp(&vb.len())
                .then_with(|| va.cmp(vb))
                .then_with(|| da.len().cmp(&db.len()));
            if ord != Ordering::Equal {
                return ord;
            }
            ia = ea;
            ib = eb;
        } else if ba < 0x80 && bb_byte < 0x80 {
            let ord = ba.to_ascii_lowercase().cmp(&bb_byte.to_ascii_lowercase());
            if ord != Ordering::Equal {
                return ord;
            }
            ia += 1;
            ib += 1;
        } else {
            let ca = a[ia..].chars().next().unwrap();
            let cb = b[ib..].chars().next().unwrap();
            let ord = ca.to_lowercase().cmp(cb.to_lowercase());
            if ord != Ordering::Equal {
                return ord;
            }
            ia += ca.len_utf8();
            ib += cb.len_utf8();
        }
    }

    (ab.len() - ia).cmp(&(bb.len() - ib))
}

pub fn parse_leading_num(s: &str) -> Option<u32> {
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

/// Decodes external text file bytes into UTF-8 `String` (handles UTF-8/UTF-16LE/UTF-16BE BOMs and Windows-1252 fallback).
pub fn decode_text_bytes_lossy(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return encoding_rs::UTF_16LE.decode_without_bom_handling(rest).0.into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return encoding_rs::UTF_16BE.decode_without_bom_handling(rest).0.into_owned();
    }
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_string();
    }
    encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned()
}

/// Zero-allocation case-insensitive substring check.
/// Expects `needle_lower` to already be lowercased.
pub fn contains_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let h = haystack.as_bytes();
        let n = needle_lower.as_bytes();
        if n.len() > h.len() {
            return false;
        }
        let n0 = n[0];
        let n_rest = &n[1..];
        return h.windows(n.len()).any(|win| {
            win[0].to_ascii_lowercase() == n0 && win[1..].eq_ignore_ascii_case(n_rest)
        });
    }

    let mut n_first_iter = needle_lower.chars();
    let Some(n0) = n_first_iter.next() else {
        return true;
    };
    let n_rest_str = n_first_iter.as_str();

    for (start_idx, ch) in haystack.char_indices() {
        let mut h_lower = ch.to_lowercase();
        let first_ok = match h_lower.next() {
            Some(hc) => hc == n0,
            None => false,
        };
        if !first_ok {
            continue;
        }
        // Remaining lowercased chars from `ch` (e.g. multi-char Unicode fold) plus tail of haystack.
        let mut h_tail = h_lower.chain(
            haystack[start_idx + ch.len_utf8()..]
                .chars()
                .flat_map(|c| c.to_lowercase()),
        );
        let mut n_chars = n_rest_str.chars();
        let matched = loop {
            match n_chars.next() {
                None => break true,
                Some(nc) => match h_tail.next() {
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

/// Zero-allocation case-insensitive equality check.
/// Expects `b_lower` to already be lowercased.
pub fn eq_ignore_case(a: &str, b_lower: &str) -> bool {
    if a.is_ascii() && b_lower.is_ascii() {
        return a.len() == b_lower.len() && a.eq_ignore_ascii_case(b_lower);
    }
    a.chars()
        .flat_map(|c| c.to_lowercase())
        .eq(b_lower.chars())
}

