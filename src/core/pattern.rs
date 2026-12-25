use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};

use crate::core::io::read_cover_from_disk;
use crate::core::model::{CoverArt, CoverEdit, FieldKey, TagData, Track};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePreview {
    pub track_id: u64,
    pub old_name: String,
    pub new_name: String,
    pub changed: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTagPreview {
    pub track_id: u64,
    pub file_name: String,
    pub updates: Vec<(FieldKey, String, String)>, // (field, old, new)
    pub matched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAnyTagPreview {
    pub track_id: u64,
    pub file_name: String,
    pub updates: Vec<(String, String, String)>, // (field_name, old, new)
    pub matched: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct TemplateContext<'a> {
    pub tags: &'a TagData,
    pub track: Option<&'a Track>,
    pub counter: usize,
    pub total_files: usize,
    pub total_duration_secs: u64,
    pub total_size_bytes: u64,
    pub pad_track: bool,
    pub working_dir: Option<&'a Path>,
    pub export_target_dir: Option<&'a Path>,
    pub column_headers: Option<&'a [String]>,
    pub column_values: Option<&'a [String]>,
}

impl<'a> TemplateContext<'a> {
    pub fn from_tags(tags: &'a TagData, pad_track: bool) -> Self {
        Self {
            tags,
            track: None,
            counter: 1,
            total_files: 1,
            total_duration_secs: 0,
            total_size_bytes: 0,
            pad_track,
            working_dir: None,
            export_target_dir: None,
            column_headers: None,
            column_values: None,
        }
    }

    pub fn from_track(track: &'a Track, counter: usize, total_files: usize, pad_track: bool) -> Self {
        Self {
            tags: &track.current_tags,
            track: Some(track),
            counter,
            total_files,
            total_duration_secs: track.properties.duration_secs,
            total_size_bytes: track.file_size_bytes,
            pad_track,
            working_dir: None,
            export_target_dir: None,
            column_headers: None,
            column_values: None,
        }
    }

    pub fn with_totals(mut self, total_duration_secs: u64, total_size_bytes: u64) -> Self {
        self.total_duration_secs = total_duration_secs;
        self.total_size_bytes = total_size_bytes;
        self
    }

    pub fn with_working_dir(mut self, dir: Option<&'a Path>) -> Self {
        self.working_dir = dir;
        self
    }

    pub fn with_export_dir(mut self, dir: Option<&'a Path>) -> Self {
        self.export_target_dir = dir;
        self
    }

    pub fn with_columns(mut self, headers: &'a [String], values: &'a [String]) -> Self {
        self.column_headers = Some(headers);
        self.column_values = Some(values);
        self
    }
}

fn sanitize_segment_with(input: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => out.push_str(replacement),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.trim().trim_end_matches('.').to_string()
}

pub fn sanitize_segment_with_rules(input: &str, rules: &[(String, String)]) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_control() {
            continue;
        }
        if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            if let Some((_, repl)) = rules.iter().find(|(src, _)| src == s) {
                out.push_str(repl);
            } else {
                out.push('_');
            }
        } else {
            out.push(ch);
        }
    }
    out.trim().trim_end_matches('.').to_string()
}

#[derive(Debug, Default)]
pub struct EvalState {
    pub vars: HashMap<String, String>,
    cached_cover: Option<Option<CoverArt>>,
}

impl EvalState {
    fn cover_for_track(&mut self, tr: &Track) -> Option<&CoverArt> {
        if self.cached_cover.is_none() {
            let loaded = match &tr.cover_edit {
                CoverEdit::Modified(list) => list.first().cloned(),
                CoverEdit::Unchanged { cover_count: 0 } => None,
                CoverEdit::Unchanged { .. } => read_cover_from_disk(&tr.path).ok().flatten(),
            };
            self.cached_cover = Some(loaded);
        }
        self.cached_cover.as_ref().and_then(|o| o.as_ref())
    }
}

fn md5_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];

    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            m[i] = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = String::with_capacity(32);
    for w in [a0, b0, c0, d0] {
        for byte in w.to_le_bytes() {
            out.push_str(&format!("{byte:02x}"));
        }
    }
    out
}

fn id3v2_header_len(bytes: &[u8]) -> usize {
    if bytes.len() >= 10 && &bytes[0..3] == b"ID3" {
        let size = ((bytes[6] as usize & 0x7f) << 21)
            | ((bytes[7] as usize & 0x7f) << 14)
            | ((bytes[8] as usize & 0x7f) << 7)
            | (bytes[9] as usize & 0x7f);
        let footer = if (bytes[5] & 0x10) != 0 { 10 } else { 0 };
        (10 + size + footer).min(bytes.len())
    } else {
        0
    }
}

fn ape_footer_len(bytes: &[u8], end_limit: usize) -> usize {
    if end_limit < 32 {
        return 0;
    }
    let foot = &bytes[end_limit - 32..end_limit];
    if &foot[0..8] != b"APETAGEX" {
        return 0;
    }
    let tag_size = u32::from_le_bytes([foot[12], foot[13], foot[14], foot[15]]) as usize;
    let flags = u32::from_le_bytes([foot[20], foot[21], foot[22], foot[23]]);
    let has_header = (flags & (1 << 31)) != 0;
    let total = tag_size + if has_header { 32 } else { 0 };
    total.min(end_limit)
}

fn find_mp4_atom_size(bytes: &[u8], target: &[u8; 4]) -> Option<u64> {
    let mut pos = 0usize;
    while pos + 8 <= bytes.len() {
        let sz32 = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let (atom_len, hdr_len) = if sz32 == 1 && pos + 16 <= bytes.len() {
            let sz64 = u64::from_be_bytes([
                bytes[pos + 8], bytes[pos + 9], bytes[pos + 10], bytes[pos + 11],
                bytes[pos + 12], bytes[pos + 13], bytes[pos + 14], bytes[pos + 15],
            ]) as usize;
            (sz64, 16)
        } else if sz32 >= 8 {
            (sz32, 8)
        } else {
            break;
        };
        let end = pos.saturating_add(atom_len).min(bytes.len());
        if kind == target {
            return Some((end - pos) as u64);
        }
        if matches!(kind, b"moov" | b"udta") {
            if let Some(found) = find_mp4_atom_size(&bytes[pos + hdr_len..end], target) {
                return Some(found);
            }
        } else if kind == b"meta" && pos + hdr_len + 4 <= end
            && let Some(found) = find_mp4_atom_size(&bytes[pos + hdr_len + 4..end], target)
        {
            return Some(found);
        }
        pos = end;
    }
    None
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TagSizeBreakdown {
    pub total: u64,
    pub prepended: u64,
    pub appended: u64,
    pub padding: u64,
}

pub fn compute_tag_size_breakdown(path: &Path) -> TagSizeBreakdown {
    let Ok(mut f) = std::fs::File::open(path) else {
        return TagSizeBreakdown::default();
    };
    let Ok(meta) = f.metadata() else {
        return TagSizeBreakdown::default();
    };
    let file_len = meta.len();
    let mut head = vec![0u8; file_len.min(262_144) as usize];
    if f.read_exact(&mut head).is_err() {
        return TagSizeBreakdown::default();
    }

    let mut prepended = id3v2_header_len(&head) as u64;
    let mut padding = 0u64;
    if head.starts_with(b"fLaC") {
        let mut pos = 4usize;
        while pos + 4 <= head.len() {
            let hdr = head[pos];
            let is_last = (hdr & 0x80) != 0;
            let block_type = hdr & 0x7F;
            let len = ((head[pos + 1] as usize) << 16)
                | ((head[pos + 2] as usize) << 8)
                | (head[pos + 3] as usize);
            if block_type == 1 {
                // PADDING
                padding += (4 + len) as u64;
            } else if block_type == 4 {
                // VORBIS_COMMENT
                prepended += (4 + len) as u64;
            }
            pos = pos.saturating_add(4 + len);
            if is_last {
                break;
            }
        }
    } else if head.len() >= 12 && matches!(&head[4..8], b"ftyp") {
        if let Some(ilst_sz) = find_mp4_atom_size(&head, b"ilst") {
            prepended += ilst_sz;
        }
    } else if head.starts_with(b"OggS") {
        if let Some(pos) = head.windows(7).position(|w| w == b"\x03vorbis") {
            let _ = pos;
            if let Some(ogg2) = head[4..].windows(4).position(|w| w == b"OggS") {
                let page2_start = 4 + ogg2;
                if let Some(ogg3) = head[page2_start + 4..].windows(4).position(|w| w == b"OggS") {
                    prepended += ogg3 as u64;
                }
            }
        } else if let Some(pos) = head.windows(8).position(|w| w == b"OpusTags") {
            let _ = pos;
            if let Some(ogg2) = head[4..].windows(4).position(|w| w == b"OggS") {
                let page2_start = 4 + ogg2;
                if let Some(ogg3) = head[page2_start + 4..].windows(4).position(|w| w == b"OggS") {
                    prepended += ogg3 as u64;
                }
            }
        }
    }

    let mut appended = 0u64;
    if file_len >= 128 {
        use std::io::{Seek, SeekFrom};
        let tail_len = file_len.min(65536) as usize;
        if f.seek(SeekFrom::End(-(tail_len as i64))).is_ok() {
            let mut tail = vec![0u8; tail_len];
            if f.read_exact(&mut tail).is_ok() {
                let mut end = tail.len();
                if end >= 128 && &tail[end - 128..end - 125] == b"TAG" {
                    appended += 128;
                    end -= 128;
                }
                let ape_len = ape_footer_len(&tail, end);
                if ape_len > 0 {
                    appended += ape_len as u64;
                }
            }
        }
    }

    TagSizeBreakdown {
        total: prepended + appended + padding,
        prepended,
        appended,
        padding,
    }
}

fn compute_tag_size_bytes(path: &Path) -> u64 {
    compute_tag_size_breakdown(path).total
}

fn find_riff_chunk<'a>(bytes: &'a [u8], target: &[u8; 4], is_aiff: bool) -> Option<&'a [u8]> {
    if bytes.len() < 12 {
        return None;
    }
    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = if is_aiff {
            u32::from_be_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize
        } else {
            u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize
        };
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(size).min(bytes.len());
        if id == target {
            if is_aiff && data_start + 8 <= data_end {
                return Some(&bytes[data_start + 8..data_end]);
            }
            return Some(&bytes[data_start..data_end]);
        }
        let padded = size + (size & 1);
        pos = data_start.saturating_add(padded);
    }
    None
}

fn compute_file_md5(path: &Path, audio_only: bool) -> String {
    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    if !audio_only {
        return md5_hex(&bytes);
    }
    if bytes.starts_with(b"fLaC") && bytes.len() >= 42 && (bytes[4] & 0x7F) == 0 {
        let md5_slice = &bytes[26..42];
        if md5_slice.iter().any(|&b| b != 0) {
            let mut hex = String::with_capacity(32);
            for b in md5_slice {
                hex.push_str(&format!("{b:02x}"));
            }
            return hex;
        }
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE"
        && let Some(payload) = find_riff_chunk(&bytes, b"data", false)
    {
        return md5_hex(payload);
    }
    if bytes.len() >= 12
        && &bytes[0..4] == b"FORM"
        && matches!(&bytes[8..12], b"AIFF" | b"AIFC")
        && let Some(payload) = find_riff_chunk(&bytes, b"SSND", true)
    {
        return md5_hex(payload);
    }

    let start = id3v2_header_len(&bytes);
    let mut end = bytes.len();
    if end >= start + 128 && &bytes[end - 128..end - 125] == b"TAG" {
        end -= 128;
    }
    let ape_len = ape_footer_len(&bytes, end);
    if ape_len > 0 && end >= start + ape_len {
        end -= ape_len;
    }
    md5_hex(&bytes[start..end])
}

#[cfg(windows)]
fn get_volume_label(path: &Path) -> String {
    use std::os::windows::ffi::OsStrExt;
    let Some(std::path::Component::Prefix(prefix)) = path.components().next() else {
        return String::new();
    };
    let mut root = prefix.as_os_str().to_os_string();
    root.push("\\");
    let wide_root: Vec<u16> = root.encode_wide().chain(std::iter::once(0)).collect();
    let mut vol_buf = [0u16; 261];
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetVolumeInformationW(
            lpRootPathName: *const u16,
            lpVolumeNameBuffer: *mut u16,
            nVolumeNameSize: u32,
            lpVolumeSerialNumber: *mut u32,
            lpMaximumComponentLength: *mut u32,
            lpFileSystemFlags: *mut u32,
            lpFileSystemNameBuffer: *mut u16,
            nFileSystemNameSize: u32,
        ) -> i32;
    }
    let ok = unsafe {
        GetVolumeInformationW(
            wide_root.as_ptr(),
            vol_buf.as_mut_ptr(),
            vol_buf.len() as u32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    if ok != 0 {
        let nul = vol_buf.iter().position(|&c| c == 0).unwrap_or(vol_buf.len());
        return String::from_utf16_lossy(&vol_buf[..nul]);
    }
    String::new()
}

#[cfg(not(windows))]
fn get_volume_label(path: &Path) -> String {
    let _ = path;
    String::new()
}

pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    let va: Vec<char> = a.chars().collect();
    let vb: Vec<char> = b.chars().collect();
    if va.is_empty() {
        return vb.len();
    }
    if vb.is_empty() {
        return va.len();
    }
    let mut prev: Vec<usize> = (0..=vb.len()).collect();
    let mut curr = vec![0usize; vb.len() + 1];
    for (i, &ca) in va.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in vb.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[vb.len()]
}

fn civil_from_unix(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400) as u32;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, hour, min, sec)
}

pub fn format_unix_date(fmt: &str, unix_secs: i64) -> String {
    let (y, m, d, hh, mm, ss) = civil_from_unix(unix_secs);
    let f = if fmt.trim().is_empty() { "%Y-%m-%d" } else { fmt };
    f.replace("%F", &format!("{y:04}-{m:02}-{d:02}"))
        .replace("%T", &format!("{hh:02}:{mm:02}:{ss:02}"))
        .replace("%Y", &format!("{y:04}"))
        .replace("%y", &format!("{:02}", y.rem_euclid(100)))
        .replace("%m", &format!("{m:02}"))
        .replace("%d", &format!("{d:02}"))
        .replace("%H", &format!("{hh:02}"))
        .replace("%M", &format!("{mm:02}"))
        .replace("%S", &format!("{ss:02}"))
        .replace("yyyy", &format!("{y:04}"))
        .replace("MM", &format!("{m:02}"))
        .replace("dd", &format!("{d:02}"))
        .replace("HH", &format!("{hh:02}"))
        .replace("mm", &format!("{mm:02}"))
        .replace("ss", &format!("{ss:02}"))
}

fn parse_date_input_to_unix(raw: &str) -> Option<i64> {
    let t = raw.trim();
    if let Ok(ts) = t.parse::<i64>() {
        return Some(ts);
    }
    // Try YYYY-MM-DD[ HH:MM:SS]
    let (date_part, time_part) = t.split_once([' ', 'T']).unwrap_or((t, ""));
    let mut dp = date_part.split('-');
    let y: i64 = dp.next()?.parse().ok()?;
    let m: i64 = dp.next().unwrap_or("1").parse().ok()?;
    let d: i64 = dp.next().unwrap_or("1").parse().ok()?;
    let (hh, mm, ss) = if !time_part.is_empty() {
        let mut tp = time_part.trim_end_matches('Z').split(':');
        (
            tp.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
            tp.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
            tp.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
        )
    } else {
        (0, 0, 0)
    };
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let m_adj = (if m > 2 { m - 3 } else { m + 9 }) as u64;
    let doy = (153 * m_adj + 2) / 5 + (d.max(1) as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + (doe as i64) - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

fn current_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn next_pseudo_rand() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut z = nanos ^ seq.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn relative_path_from(base_dir: &Path, target: &Path) -> String {
    let from_comps: Vec<_> = base_dir.components().collect();
    let target_comps: Vec<_> = target.components().collect();
    let mut common = 0usize;
    while common < from_comps.len()
        && common < target_comps.len()
        && from_comps[common] == target_comps[common]
    {
        common += 1;
    }
    if common == 0 {
        return target.display().to_string();
    }
    let mut rel = PathBuf::new();
    for _ in common..from_comps.len() {
        rel.push("..");
    }
    for comp in &target_comps[common..] {
        rel.push(comp.as_os_str());
    }
    rel.display().to_string()
}

fn format_total_duration(secs: u64, force_hours: bool) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if force_hours || h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn format_human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn to_ansi_compat(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            'ő' | 'ö' | 'ó' => Some('o'),
            'Ő' | 'Ö' | 'Ó' => Some('O'),
            'ű' | 'ü' | 'ú' => Some('u'),
            'Ű' | 'Ü' | 'Ú' => Some('U'),
            'á' => Some('a'),
            'Á' => Some('A'),
            'é' => Some('e'),
            'É' => Some('E'),
            'í' => Some('i'),
            'Í' => Some('I'),
            '’' | '‘' => Some('\''),
            '“' | '”' => Some('"'),
            '–' | '—' => Some('-'),
            c if (c as u32) <= 0xFF => Some(c),
            _ => None,
        };
        if let Some(c) = mapped {
            out.push(c);
        }
    }
    out
}

fn resolve_token(ctx: TemplateContext<'_>, token: &str, state: &mut EvalState) -> Option<String> {
    let tags = ctx.tags;
    match token {
        "%title%" => Some(tags.title.clone()),
        "%artist%" => Some(tags.artist.clone()),
        "%album%" => Some(tags.album.clone()),
        "%albumartist%" | "%album_artist%" => Some(tags.album_artist.clone()),
        "%composer%" => Some(tags.composer.clone()),
        "%year%" => Some(tags.year.clone()),
        "%track%" => {
            let t = tags.track.trim();
            if ctx.pad_track && let Ok(n) = t.parse::<u32>() {
                Some(format!("{n:02}"))
            } else {
                Some(t.to_string())
            }
        }
        "%tracktotal%" => Some(tags.track_total.clone()),
        "%disc%" => Some(tags.disc.clone()),
        "%disctotal%" => Some(tags.disc_total.clone()),
        "%genre%" => Some(tags.genre.clone()),
        "%comment%" => Some(tags.comment.clone()),
        "%_counter%" => Some(ctx.counter.to_string()),
        "%_total_files%" | "%_total%" => Some(ctx.total_files.to_string()),
        "%_path%" => ctx.track.map(|tr| tr.path.display().to_string()),
        "%_filename%" => ctx.track.map(|tr| {
            tr.path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&tr.file_name)
                .to_string()
        }),
        "%_filename_ext%" => ctx.track.map(|tr| tr.file_name.clone()),
        "%_extension%" => ctx.track.map(|tr| {
            tr.path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_string()
        }),
        "%_directory%" => ctx.track.map(|tr| {
            tr.path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string()
        }),
        "%_workingdir%" => ctx
            .working_dir
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(str::to_string)
            .or_else(|| {
                ctx.track.map(|tr| {
                    tr.path
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string()
                })
            }),
        "%_parent_directory%" => ctx.track.map(|tr| {
            tr.path
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string()
        }),
        "%_folderpath%" => ctx.track.map(|tr| {
            tr.path
                .parent()
                .map(|p| {
                    let mut s = p.display().to_string();
                    if !s.ends_with(std::path::MAIN_SEPARATOR) {
                        s.push(std::path::MAIN_SEPARATOR);
                    }
                    s
                })
                .unwrap_or_default()
        }),
        "%_workingpath%" => ctx
            .working_dir
            .map(|p| {
                let mut s = p.display().to_string();
                if !s.ends_with(std::path::MAIN_SEPARATOR) {
                    s.push(std::path::MAIN_SEPARATOR);
                }
                s
            })
            .or_else(|| {
                ctx.track.map(|tr| {
                    tr.path
                        .parent()
                        .map(|p| {
                            let mut s = p.display().to_string();
                            if !s.ends_with(std::path::MAIN_SEPARATOR) {
                                s.push(std::path::MAIN_SEPARATOR);
                            }
                            s
                        })
                        .unwrap_or_default()
                })
            }),
        "%_filename_rel%" => ctx.track.map(|tr| {
            if let Some(dir) = ctx.export_target_dir {
                relative_path_from(dir, &tr.path)
            } else {
                tr.file_name.clone()
            }
        }),
        "%_app%" => Some(format!("Krate v{}", env!("CARGO_PKG_VERSION"))),
        "%_date%" => Some(format_unix_date("%Y-%m-%d", current_unix_secs())),
        "%_datetime%" => Some(format_unix_date("%Y-%m-%d %H:%M:%S", current_unix_secs())),
        "%_mode%" => ctx.track.map(|tr| {
            tr.properties.channel_mode.clone().unwrap_or_else(|| {
                match tr.properties.channels {
                    Some(1) => "Mono".to_string(),
                    Some(2) => "Stereo".to_string(),
                    Some(n) if n > 2 => "Multichannel".to_string(),
                    _ => String::new(),
                }
            })
        }),
        "%_bitrate%" => ctx
            .track
            .map(|tr| tr.properties.bitrate_kbps.map(|b| b.to_string()).unwrap_or_default()),
        "%_samplerate%" => ctx
            .track
            .map(|tr| tr.properties.sample_rate_hz.map(|r| r.to_string()).unwrap_or_default()),
        "%_bitspersample%" => ctx
            .track
            .map(|tr| tr.properties.bit_depth.map(|d| d.to_string()).unwrap_or_default()),
        "%_channels%" => ctx
            .track
            .map(|tr| tr.properties.channels.map(|c| c.to_string()).unwrap_or_default()),
        "%_length%" => ctx.track.map(|tr| tr.properties.formatted_duration()),
        "%_length_seconds%" => ctx
            .track
            .map(|tr| tr.properties.duration_secs.to_string()),
        "%_total_time%" => Some(format_total_duration(ctx.total_duration_secs, false)),
        "%_total_time2%" => Some(format_total_duration(ctx.total_duration_secs, true)),
        "%_total_size%" => Some(format_human_size(ctx.total_size_bytes)),
        "%_total_size_raw%" => Some(ctx.total_size_bytes.to_string()),
        "%_file_size%" => ctx.track.map(|tr| tr.file_size_bytes.to_string()),
        "%_file_mod_date%" => ctx.track.map(|tr| tr.file_mod_date.clone()),
        "%_file_create_date%" => ctx.track.map(|tr| tr.file_create_date.clone()),
        "%_volume%" => ctx.track.map(|tr| get_volume_label(&tr.path)),
        "%_codec%" => ctx.track.map(|tr| tr.properties.format_name.clone()),
        "%_vbr%" => ctx.track.map(|tr| match tr.properties.is_vbr {
            Some(true) => "VBR".to_string(),
            Some(false) => "CBR".to_string(),
            None => String::new(),
        }),
        "%_tool%" => {
            let enc = tags.get_extra_joined("ENCODER");
            if !enc.is_empty() {
                Some(enc)
            } else {
                Some(tags.get_extra_joined("ENCODERSETTINGS"))
            }
        }
        "%_tag%" => ctx.track.map(|tr| tr.tag_summary.clone()),
        "%_tag_read%" => ctx.track.map(|tr| tr.tag_read.clone()),
        "%_tag_size%" => ctx
            .track
            .map(|tr| compute_tag_size_bytes(&tr.path).to_string()),
        "%_tag_size_prepended%" => ctx
            .track
            .map(|tr| compute_tag_size_breakdown(&tr.path).prepended.to_string()),
        "%_tag_size_appended%" => ctx
            .track
            .map(|tr| compute_tag_size_breakdown(&tr.path).appended.to_string()),
        "%_tag_size_padding%" => ctx
            .track
            .map(|tr| compute_tag_size_breakdown(&tr.path).padding.to_string()),
        "%_md5%" => ctx.track.map(|tr| compute_file_md5(&tr.path, false)),
        "%_md5audio%" => ctx.track.map(|tr| compute_file_md5(&tr.path, true)),
        "%_covers%" => ctx
            .track
            .map(|tr| tr.cover_edit.cover_count().to_string()),
        "%_cover_mimetype%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .map(|c| c.mime_type.clone())
                .unwrap_or_default()
        }),
        "%_cover_size%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .map(|c| c.data.len().to_string())
                .unwrap_or_default()
        }),
        "%_cover_type%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .map(|c| c.pic_type.label().to_string())
                .unwrap_or_default()
        }),
        "%_cover_width%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .and_then(|c| c.width)
                .map(|w| w.to_string())
                .unwrap_or_default()
        }),
        "%_cover_height%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .and_then(|c| c.height)
                .map(|h| h.to_string())
                .unwrap_or_default()
        }),
        "%_cover_description%" => ctx.track.map(|tr| {
            state
                .cover_for_track(tr)
                .map(|c| c.description.clone())
                .unwrap_or_default()
        }),
        "%_subsong%" => ctx.track.map(|tr| {
            tr.subsong_index
                .map(|i| i.to_string())
                .unwrap_or_default()
        }),
        "%_subsong_count%" => ctx.track.map(|tr| {
            tr.subsong_count
                .map(|c| c.to_string())
                .unwrap_or_default()
        }),
        _ => {
            let key = token.trim_matches('%').trim();
            if key.is_empty() || key.starts_with('_') {
                None
            } else {
                Some(tags.get_extra_joined(key))
            }
        }
    }
}

fn split_top_level_args(input: &str) -> Vec<&str> {
    let mut args = Vec::new();
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut in_quotes = false;
    let mut start = 0usize;
    let bytes = input.as_bytes();
    let mut idx = 0usize;

    while idx < bytes.len() {
        let ch = bytes[idx] as char;
        if ch == '\'' {
            if in_quotes {
                if idx + 1 < bytes.len() && bytes[idx + 1] == b'\'' {
                    idx += 2;
                    continue;
                }
                in_quotes = false;
            } else if input[idx + 1..].contains('\'') {
                in_quotes = true;
            }
        } else if !in_quotes {
            match ch {
                '(' => paren_depth += 1,
                ')' => paren_depth = paren_depth.saturating_sub(1),
                '[' => bracket_depth += 1,
                ']' => bracket_depth = bracket_depth.saturating_sub(1),
                ',' if paren_depth == 0 && bracket_depth == 0 => {
                    args.push(&input[start..idx]);
                    start = idx + 1;
                }
                _ => {}
            }
        }
        idx += 1;
    }
    args.push(&input[start..]);
    args
}

fn eval_arg(ctx: TemplateContext<'_>, raw: &str, pad_track: bool, state: &mut EvalState) -> String {
    let mut sub_ctx = ctx;
    sub_ctx.pad_track = pad_track;
    eval_template_with_state(sub_ctx, raw, state)
}

fn eval_caps(input: &str, extra_triggers: &str, preserve_upper: bool) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cap_next = true;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            if cap_next || (preserve_upper && ch.is_uppercase()) {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
                cap_next = false;
            } else {
                for low in ch.to_lowercase() {
                    out.push(low);
                }
            }
        } else {
            out.push(ch);
            cap_next = if extra_triggers.is_empty() {
                !matches!(ch, '\'' | '’')
            } else {
                ch.is_whitespace() || extra_triggers.contains(ch)
            };
        }
    }
    out
}

fn cmp_values(a: &str, b: &str) -> std::cmp::Ordering {
    if let (Ok(na), Ok(nb)) = (a.trim().parse::<i64>(), b.trim().parse::<i64>()) {
        na.cmp(&nb)
    } else {
        a.to_lowercase().cmp(&b.to_lowercase())
    }
}

fn eval_function(
    name: &str,
    raw_args: &str,
    ctx: TemplateContext<'_>,
    state: &mut EvalState,
) -> String {
    let args = split_top_level_args(raw_args);
    let pad = ctx.pad_track;
    match name.to_ascii_lowercase().as_str() {
        "puts" => {
            let key = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let val = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !key.is_empty() {
                state.vars.insert(key, val);
            }
            String::new()
        }
        "put" => {
            let key = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let val = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !key.is_empty() {
                state.vars.insert(key, val.clone());
            }
            val
        }
        "get" => {
            let key = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            state.vars.get(&key).cloned().unwrap_or_default()
        }
        "num" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a.trim(), false, state))
                .unwrap_or_default();
            let width = args
                .get(1)
                .and_then(|w| eval_arg(ctx, w, false, state).trim().parse::<usize>().ok())
                .unwrap_or(2)
                .clamp(1, 12);
            if let Ok(n) = val.trim().parse::<u64>() {
                format!("{n:0width$}")
            } else {
                val
            }
        }
        "pad" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let width = args
                .get(1)
                .and_then(|w| eval_arg(ctx, w, false, state).trim().parse::<usize>().ok())
                .unwrap_or(2)
                .clamp(1, 64);
            let fill = args
                .get(2)
                .map(|c| eval_arg(ctx, c, false, state))
                .and_then(|s| s.chars().next())
                .unwrap_or('0');
            let char_len = val.chars().count();
            if char_len >= width {
                val
            } else {
                let mut out = String::with_capacity(width);
                for _ in 0..(width - char_len) {
                    out.push(fill);
                }
                out.push_str(&val);
                out
            }
        }
        "lower" => args
            .first()
            .map(|a| eval_arg(ctx, a, pad, state))
            .unwrap_or_default()
            .to_lowercase(),
        "upper" => args
            .first()
            .map(|a| eval_arg(ctx, a, pad, state))
            .unwrap_or_default()
            .to_uppercase(),
        "caps" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let triggers = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            eval_caps(&val, &triggers, false)
        }
        "caps2" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let triggers = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            eval_caps(&val, &triggers, true)
        }
        "caps3" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let mut chars = val.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    let mut out: String = first.to_uppercase().collect();
                    out.push_str(&chars.as_str().to_lowercase());
                    out
                }
            }
        }
        "trim" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            match args.get(1).map(|c| eval_arg(ctx, c, false, state)) {
                Some(chars) if !chars.is_empty() => {
                    let pat: Vec<char> = chars.chars().collect();
                    val.trim_matches(pat.as_slice()).to_string()
                }
                _ => val.trim().to_string(),
            }
        }
        "trimleft" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            match args.get(1).map(|c| eval_arg(ctx, c, false, state)) {
                Some(chars) if !chars.is_empty() => {
                    let pat: Vec<char> = chars.chars().collect();
                    val.trim_start_matches(pat.as_slice()).to_string()
                }
                _ => val.trim_start().to_string(),
            }
        }
        "trimright" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            match args.get(1).map(|c| eval_arg(ctx, c, false, state)) {
                Some(chars) if !chars.is_empty() => {
                    let pat: Vec<char> = chars.chars().collect();
                    val.trim_end_matches(pat.as_slice()).to_string()
                }
                _ => val.trim_end().to_string(),
            }
        }
        "left" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            val.chars().take(n).collect()
        }
        "right" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            let total = val.chars().count();
            val.chars().skip(total.saturating_sub(n)).collect()
        }
        "cutleft" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            val.chars().skip(n).collect()
        }
        "cutright" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            let total = val.chars().count();
            val.chars().take(total.saturating_sub(n)).collect()
        }
        "mid" | "substr" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let start_1 = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(1)
                .max(1);
            if let Some(len_arg) = args.get(2) {
                let len = eval_arg(ctx, len_arg, false, state)
                    .trim()
                    .parse::<usize>()
                    .unwrap_or(0);
                val.chars().skip(start_1 - 1).take(len).collect()
            } else {
                val.chars().skip(start_1 - 1).collect()
            }
        }
        "distance" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            levenshtein_distance(&a, &b).to_string()
        }
        "fmtdate" => {
            let fmt = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let raw = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            match parse_date_input_to_unix(&raw) {
                Some(ts) => format_unix_date(&fmt, ts),
                None => raw,
            }
        }
        "rand" => {
            let max_val = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<u64>().ok())
                .filter(|&m| m > 0);
            let r = next_pseudo_rand();
            match max_val {
                Some(m) => (r % m).to_string(),
                None => (r % 100_000).to_string(),
            }
        }
        "columnnames" => {
            let prefix = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let suffix = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_else(|| "\t".to_string());
            ctx.column_headers
                .map(|cols| {
                    cols.iter()
                        .map(|c| format!("{prefix}{c}{suffix}"))
                        .collect::<String>()
                })
                .unwrap_or_default()
        }
        "columnvalues" => {
            let prefix = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let suffix = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_else(|| "\t".to_string());
            ctx.column_values
                .map(|vals| {
                    vals.iter()
                        .map(|v| format!("{prefix}{v}{suffix}"))
                        .collect::<String>()
                })
                .unwrap_or_default()
        }
        "len" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            val.chars().count().to_string()
        }
        "reverse" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            val.chars().rev().collect()
        }
        "char" => {
            let code = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<u32>().ok())
                .unwrap_or(0);
            char::from_u32(code).map(|c| c.to_string()).unwrap_or_default()
        }
        "ansi" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            to_ansi_compat(&val)
        }
        "fmtduration" => {
            let raw_val = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let num: f64 = raw_val.trim().parse::<f64>().unwrap_or(0.0).max(0.0);
            let unit = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state).trim().to_ascii_lowercase())
                .unwrap_or_else(|| "s".to_string());
            let show_hours = args
                .get(2)
                .map(|x| eval_arg(ctx, x, false, state).trim() == "1")
                .unwrap_or(false);
            let show_ms = args
                .get(3)
                .map(|x| eval_arg(ctx, x, false, state).trim() == "1")
                .unwrap_or(false);

            let total_ms = match unit.as_str() {
                "m" => (num * 60_000.0).round() as u64,
                "ms" => num.round() as u64,
                _ => (num * 1000.0).round() as u64,
            };
            let ms_part = total_ms % 1000;
            let total_secs = total_ms / 1000;
            let h = total_secs / 3600;
            let m = (total_secs % 3600) / 60;
            let s = total_secs % 60;
            let base = if show_hours || h > 0 {
                format!("{h}:{m:02}:{s:02}")
            } else {
                format!("{m}:{s:02}")
            };
            if show_ms {
                format!("{base}.{ms_part:03}")
            } else {
                base
            }
        }
        "dedup" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let sep = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let ci = args
                .get(2)
                .map(|a| eval_arg(ctx, a, false, state).trim() == "1")
                .unwrap_or(false);
            if sep.is_empty() {
                val
            } else {
                let mut seen = std::collections::HashSet::new();
                let mut kept = Vec::new();
                for part in val.split(&sep) {
                    let key = if ci {
                        part.to_lowercase()
                    } else {
                        part.to_string()
                    };
                    if seen.insert(key) {
                        kept.push(part);
                    }
                }
                kept.join(&sep)
            }
        }
        "isdigit" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if val.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "stricmp" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if a.to_lowercase() == b.to_lowercase() {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "strcmp" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if a == b {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "min" => {
            args.iter()
                .filter_map(|a| eval_arg(ctx, a, false, state).trim().parse::<i64>().ok())
                .min()
                .map(|n| n.to_string())
                .unwrap_or_default()
        }
        "max" => {
            args.iter()
                .filter_map(|a| eval_arg(ctx, a, false, state).trim().parse::<i64>().ok())
                .max()
                .map(|n| n.to_string())
                .unwrap_or_default()
        }
        "strstr" | "strchr" => {
            let hay = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let needle = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if needle.is_empty() {
                "0".to_string()
            } else if let Some(byte_idx) = hay.find(&needle) {
                (hay[..byte_idx].chars().count() + 1).to_string()
            } else {
                "0".to_string()
            }
        }
        "strrchr" => {
            let hay = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let needle = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if needle.is_empty() {
                "0".to_string()
            } else if let Some(byte_idx) = hay.rfind(&needle) {
                (hay[..byte_idx].chars().count() + 1).to_string()
            } else {
                "0".to_string()
            }
        }
        "replace" => {
            let mut val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let mut idx = 1;
            while idx + 1 < args.len() {
                let from = eval_arg(ctx, args[idx], pad, state);
                let to = eval_arg(ctx, args[idx + 1], pad, state);
                if !from.is_empty() {
                    val = val.replace(&from, &to);
                }
                idx += 2;
            }
            val
        }
        "regexp" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let pattern = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let repl = args
                .get(2)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let ci = args
                .get(3)
                .map(|a| eval_arg(ctx, a, false, state).trim() == "1")
                .unwrap_or(false);
            if pattern.is_empty() {
                return val;
            }
            match RegexBuilder::new(&pattern).case_insensitive(ci).build() {
                Ok(re) => re.replace_all(&val, repl.as_str()).into_owned(),
                Err(_) => val,
            }
        }
        "validate" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let repl = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| "_".to_string());
            sanitize_segment_with(&val, &repl)
        }
        "repeat" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0)
                .min(256);
            val.repeat(n)
        }
        "if" => {
            let cond = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !cond.trim().is_empty() {
                args.get(1)
                    .map(|a| eval_arg(ctx, a, pad, state))
                    .unwrap_or_default()
            } else {
                args.get(2)
                    .map(|a| eval_arg(ctx, a, pad, state))
                    .unwrap_or_default()
            }
        }
        "if2" => {
            let primary = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !primary.trim().is_empty() {
                primary
            } else {
                args.get(1)
                    .map(|a| eval_arg(ctx, a, pad, state))
                    .unwrap_or_default()
            }
        }
        "ifgreater" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Greater {
                args.get(2)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            } else {
                args.get(3)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            }
        }
        "iflonger" => {
            let s = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            if s.chars().count() > n {
                args.get(2)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            } else {
                args.get(3)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            }
        }
        "eql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Equal {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "neql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) != std::cmp::Ordering::Equal {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "grtr" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Greater {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "less" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Less {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "geql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) != std::cmp::Ordering::Less {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "leql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) != std::cmp::Ordering::Greater {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "odd" => {
            let n = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(0);
            if n.rem_euclid(2) != 0 {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "even" => {
            let n = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(1);
            if n.rem_euclid(2) == 0 {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "and" => {
            let ok = args
                .iter()
                .all(|a| !eval_arg(ctx, a, pad, state).trim().is_empty());
            if ok { "1".to_string() } else { String::new() }
        }
        "or" => {
            let ok = args
                .iter()
                .any(|a| !eval_arg(ctx, a, pad, state).trim().is_empty());
            if ok { "1".to_string() } else { String::new() }
        }
        "not" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if val.trim().is_empty() {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "add" => {
            let sum: i64 = args
                .iter()
                .filter_map(|a| eval_arg(ctx, a, false, state).trim().parse::<i64>().ok())
                .sum();
            sum.to_string()
        }
        "sub" => {
            let mut acc = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(0);
            for a in args.iter().skip(1) {
                let v = eval_arg(ctx, a, false, state)
                    .trim()
                    .parse::<i64>()
                    .unwrap_or(0);
                acc = acc.saturating_sub(v);
            }
            acc.to_string()
        }
        "mul" => {
            let prod: i64 = args
                .iter()
                .map(|a| {
                    eval_arg(ctx, a, false, state)
                        .trim()
                        .parse::<i64>()
                        .unwrap_or(1)
                })
                .product();
            prod.to_string()
        }
        "div" => {
            let a = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(0);
            let b = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(1);
            if b == 0 {
                "0".to_string()
            } else {
                (a / b).to_string()
            }
        }
        "mod" => {
            let a = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(0);
            let b = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(1);
            if b == 0 {
                "0".to_string()
            } else {
                (a % b).to_string()
            }
        }
        "meta" => {
            let field = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let vals = ctx.tags.get_any_values(&field);
            if let Some(idx_raw) = args.get(1)
                && let Ok(idx) = eval_arg(ctx, idx_raw, false, state).trim().parse::<usize>()
            {
                vals.get(idx).cloned().unwrap_or_default()
            } else {
                vals.join(", ")
            }
        }
        "meta_sep" => {
            let field = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let sep = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| ", ".to_string());
            ctx.tags.get_any_values(&field).join(&sep)
        }
        "list" => {
            let prefix = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let sep = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| ": ".to_string());
            let suffix = args
                .get(2)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| "\n".to_string());
            let val_limit = args
                .get(3)
                .and_then(|a| eval_arg(ctx, a, false, state).trim().parse::<usize>().ok());
            let mut out = String::new();
            for (k, v) in ctx.tags.all_entries() {
                if k.starts_with('_')
                    || matches!(
                        k.to_ascii_uppercase().as_str(),
                        "METADATA_BLOCK_PICTURE" | "APIC"
                    )
                {
                    continue;
                }
                let val = match val_limit {
                    Some(lim) if lim > 0 && v.chars().count() > lim => {
                        let mut s: String = v.chars().take(lim).collect();
                        s.push_str("...");
                        s
                    }
                    _ => v,
                };
                out.push_str(&prefix);
                out.push_str(&k);
                out.push_str(&sep);
                out.push_str(&val);
                out.push_str(&suffix);
            }
            out
        }
        _ => format!("${name}({raw_args})"),
    }
}

fn find_matching_bracket(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 1usize;
    let mut paren_depth = 0usize;
    let mut in_quotes = false;
    let mut i = 1usize;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch == '\'' {
            if in_quotes {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else if s[i + 1..].contains('\'') {
                in_quotes = true;
            }
        } else if !in_quotes {
            match ch {
                '(' => paren_depth += 1,
                ')' => paren_depth = paren_depth.saturating_sub(1),
                '[' if paren_depth == 0 => depth += 1,
                ']' if paren_depth == 0 => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn find_matching_paren(s: &str, body_start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 1usize;
    let mut in_quotes = false;
    let mut i = body_start;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch == '\'' {
            if in_quotes {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else if s[i + 1..].contains('\'') {
                in_quotes = true;
            }
        } else if !in_quotes {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn eval_with_state(ctx: TemplateContext<'_>, template: &str, state: &mut EvalState) -> (String, bool) {
    let mut result = String::with_capacity(template.len() + 32);
    let mut any_active = false;
    let mut rest = template;

    while !rest.is_empty() {
        let next_pos = rest
            .char_indices()
            .find(|&(_, c)| matches!(c, '%' | '$' | '[' | '\''))
            .map(|(idx, _)| idx);

        let Some(pos) = next_pos else {
            result.push_str(rest);
            break;
        };

        result.push_str(&rest[..pos]);
        let after = &rest[pos..];

        if let Some(after_quote) = after.strip_prefix('\'') {
            // Raw literal `'...'` (with `''` as escaped `'`). Only treat as quoted if closed.
            let mut literal = String::new();
            let mut closed_end: Option<usize> = None;
            let bytes = after_quote.as_bytes();
            let mut idx = 0usize;
            while idx < bytes.len() {
                if bytes[idx] == b'\'' {
                    if idx + 1 < bytes.len() && bytes[idx + 1] == b'\'' {
                        literal.push('\'');
                        idx += 2;
                        continue;
                    }
                    closed_end = Some(idx);
                    break;
                }
                let ch = after_quote[idx..].chars().next().unwrap();
                literal.push(ch);
                idx += ch.len_utf8();
            }
            if let Some(end_idx) = closed_end {
                if end_idx == 0 {
                    result.push('\'');
                } else {
                    result.push_str(&literal);
                }
                rest = &after_quote[end_idx + 1..];
            } else {
                result.push('\'');
                rest = after_quote;
            }
        } else if after.starts_with('[') {
            if let Some(end_idx) = find_matching_bracket(after) {
                let inner = &after[1..end_idx];
                let (sub_out, sub_active) = eval_with_state(ctx, inner, state);
                if sub_active {
                    result.push_str(&sub_out);
                    any_active = true;
                }
                rest = &after[end_idx + 1..];
            } else {
                result.push('[');
                rest = &after[1..];
            }
        } else if let Some(after_pct) = after.strip_prefix('%') {
            // Support Mp3tag positional tokens %1..%9 (without closing '%', e.g. Filename -> Filename)
            if matches!(after_pct.as_bytes().first(), Some(b'1'..=b'9'))
                && !matches!(after_pct.as_bytes().get(1), Some(b'0'..=b'9' | b'%'))
            {
                let key = &after_pct[..1];
                let val = ctx.tags.get_extra_joined(key);
                if !val.is_empty() {
                    any_active = true;
                    result.push_str(&val);
                    rest = &after_pct[1..];
                    continue;
                }
                // Only treat as empty placeholder if key actually came from positional capture or is inside [...]?
                // Even if absent in temp_tags, in Mp3tag %1..%9 resolves to "" so [ %3 ] hides cleanly!
                if ctx.tags.extra.keys().next().is_none()
                    || (1..=9).any(|d| ctx.tags.extra.contains_key(&d.to_string()))
                {
                    rest = &after_pct[1..];
                    continue;
                }
            }
            if let Some(end_rel) = after_pct.find('%') {
                let inner = &after_pct[..end_rel];
                if !inner.is_empty()
                    && !inner.contains(['\n', '\r', '$', '[', ']'])
                {
                    let token = &after[..end_rel + 2];
                    if let Some(val) = resolve_token(ctx, &token.to_ascii_lowercase(), state) {
                        if !val.is_empty() {
                            any_active = true;
                        }
                        result.push_str(&val);
                        rest = &after_pct[end_rel + 1..];
                        continue;
                    }
                }
            }
            result.push('%');
            rest = after_pct;
        } else {
            // Starts with '$'
            if let Some(open_paren) = after[1..].find('(') {
                let fn_name = &after[1..1 + open_paren];
                if !fn_name.is_empty()
                    && fn_name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    let body_start = 1 + open_paren + 1;
                    if let Some(end_idx) = find_matching_paren(after, body_start) {
                        let raw_args = &after[body_start..end_idx];
                        let val = eval_function(fn_name, raw_args, ctx, state);
                        if !val.is_empty() {
                            any_active = true;
                        }
                        result.push_str(&val);
                        rest = &after[end_idx + 1..];
                        continue;
                    }
                }
            }
            result.push('$');
            rest = &after[1..];
        }
    }

    (result, any_active)
}

pub fn eval_template_with_state(
    ctx: TemplateContext<'_>,
    template: &str,
    state: &mut EvalState,
) -> String {
    eval_with_state(ctx, template, state).0
}

pub fn eval_template_ctx(ctx: TemplateContext<'_>, template: &str) -> String {
    let mut state = EvalState::default();
    eval_with_state(ctx, template, &mut state).0
}

/// Evaluates a format string using only TagData (backwards-compatible helper).
pub fn format_tag_template(tags: &TagData, template: &str, pad_track: bool) -> String {
    eval_template_ctx(TemplateContext::from_tags(tags, pad_track), template)
}

/// Evaluates a format string with full track properties, path info, and batch counter.
pub fn format_track_template(
    track: &Track,
    counter: usize,
    total_files: usize,
    template: &str,
    pad_track: bool,
) -> String {
    eval_template_ctx(
        TemplateContext::from_track(track, counter, total_files, pad_track),
        template,
    )
}

/// Evaluates Tag -> Filename for a single track, returning the target relative filename (including extension).
pub fn format_filename(track: &Track, pattern: &str, pad_track: bool) -> Result<String, String> {
    format_filename_with_counter(track, 1, 1, pattern, pad_track)
}

pub fn format_filename_with_counter(
    track: &Track,
    counter: usize,
    total_files: usize,
    pattern: &str,
    pad_track: bool,
) -> Result<String, String> {
    format_filename_with_rules(track, counter, total_files, pattern, pad_track, &[])
}

pub fn format_filename_with_rules(
    track: &Track,
    counter: usize,
    total_files: usize,
    pattern: &str,
    pad_track: bool,
    char_rules: &[(String, String)],
) -> Result<String, String> {
    let trimmed_pattern = pattern.trim();
    if trimmed_pattern.is_empty() {
        return Err("Pattern cannot be empty.".to_string());
    }

    let bytes = trimmed_pattern.as_bytes();
    let (root_prefix, rel_pattern) = if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        (
            format!("{}:{}", bytes[0] as char, std::path::MAIN_SEPARATOR),
            &trimmed_pattern[3..],
        )
    } else if trimmed_pattern.starts_with('/') {
        ("/".to_string(), &trimmed_pattern[1..])
    } else {
        (String::new(), trimmed_pattern)
    };

    let segments: Vec<&str> = rel_pattern
        .split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .collect();
    if segments.is_empty() {
        return Err("Pattern produced an empty filename.".to_string());
    }
    let mut sanitized_parts = Vec::with_capacity(segments.len());
    for seg in segments {
        let formatted = format_track_template(track, counter, total_files, seg, pad_track);
        let cleaned = sanitize_segment_with_rules(&formatted, char_rules);
        if cleaned.is_empty() {
            return Err("Pattern produced an empty filename segment.".to_string());
        }
        sanitized_parts.push(cleaned);
    }

    let mut joined = format!(
        "{root_prefix}{}",
        sanitized_parts.join(std::path::MAIN_SEPARATOR_STR)
    );
    let ext = track
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if !ext.is_empty() {
        joined.push('.');
        joined.push_str(ext);
    }

    Ok(joined)
}

pub fn preview_tag_to_filename(
    tracks: &[&Track],
    pattern: &str,
    pad_track: bool,
) -> Vec<RenamePreview> {
    preview_tag_to_filename_with_rules(tracks, pattern, pad_track, &[])
}

pub fn preview_tag_to_filename_with_rules(
    tracks: &[&Track],
    pattern: &str,
    pad_track: bool,
    char_rules: &[(String, String)],
) -> Vec<RenamePreview> {
    let total = tracks.len().max(1);
    let mut target_counts: HashMap<PathBuf, usize> = HashMap::new();
    let mut resolved: Vec<(usize, Option<PathBuf>, RenamePreview)> = Vec::with_capacity(tracks.len());

    for (idx, track) in tracks.iter().enumerate() {
        match format_filename_with_rules(track, idx + 1, total, pattern, pad_track, char_rules) {
            Ok(new_name) => {
                let p_new = Path::new(&new_name);
                let target_path = if p_new.is_absolute() {
                    Some(p_new.to_path_buf())
                } else {
                    track.path.parent().map(|p| p.join(&new_name))
                };
                let changed = target_path.as_ref() != Some(&track.path);
                if let Some(tp) = &target_path {
                    let key = if cfg!(windows) {
                        PathBuf::from(tp.to_string_lossy().to_lowercase())
                    } else {
                        tp.clone()
                    };
                    *target_counts.entry(key).or_insert(0) += 1;
                }
                resolved.push((
                    idx,
                    target_path,
                    RenamePreview {
                        track_id: track.id,
                        old_name: track.file_name.clone(),
                        new_name,
                        changed,
                        error: None,
                    },
                ));
            }
            Err(err) => {
                resolved.push((
                    idx,
                    None,
                    RenamePreview {
                        track_id: track.id,
                        old_name: track.file_name.clone(),
                        new_name: track.file_name.clone(),
                        changed: false,
                        error: Some(err),
                    },
                ));
            }
        }
    }

    resolved
        .into_iter()
        .map(|(idx, target_path, mut preview)| {
            if preview.error.is_none()
                && let Some(tp) = target_path
            {
                let key = if cfg!(windows) {
                    PathBuf::from(tp.to_string_lossy().to_lowercase())
                } else {
                    tp.clone()
                };
                let case_only = tracks[idx]
                    .path
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&tp.to_string_lossy());
                if target_counts.get(&key).copied().unwrap_or(0) > 1 {
                    preview.error = Some("Collision: multiple files map to the same path.".to_string());
                } else if preview.changed && tp != tracks[idx].path && !case_only && tp.exists() {
                    preview.error = Some("Collision: target file already exists on disk.".to_string());
                }
            }
            preview
        })
        .collect()
}

#[derive(Debug, Clone)]
enum CaptureKind {
    Field(FieldKey),
    Custom(String),
    Dummy,
}

fn token_to_capture_kind(token: &str) -> Option<CaptureKind> {
    match token.to_ascii_lowercase().as_str() {
        "%title%" => Some(CaptureKind::Field(FieldKey::Title)),
        "%artist%" => Some(CaptureKind::Field(FieldKey::Artist)),
        "%album%" => Some(CaptureKind::Field(FieldKey::Album)),
        "%albumartist%" | "%album_artist%" => Some(CaptureKind::Field(FieldKey::AlbumArtist)),
        "%composer%" => Some(CaptureKind::Field(FieldKey::Composer)),
        "%year%" => Some(CaptureKind::Field(FieldKey::Year)),
        "%track%" => Some(CaptureKind::Field(FieldKey::Track)),
        "%tracktotal%" => Some(CaptureKind::Field(FieldKey::TrackTotal)),
        "%disc%" => Some(CaptureKind::Field(FieldKey::Disc)),
        "%disctotal%" => Some(CaptureKind::Field(FieldKey::DiscTotal)),
        "%genre%" => Some(CaptureKind::Field(FieldKey::Genre)),
        "%comment%" => Some(CaptureKind::Field(FieldKey::Comment)),
        "%dummy%" => Some(CaptureKind::Dummy),
        _ => {
            let inner = token.strip_prefix('%')?.strip_suffix('%')?;
            if !inner.is_empty()
                && !inner.starts_with('_')
                && inner
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            {
                Some(CaptureKind::Custom(inner.to_ascii_uppercase()))
            } else {
                None
            }
        }
    }
}

pub struct FilenameParser {
    regex: Regex,
    captures: Vec<CaptureKind>,
    dir_depth: usize,
}

impl FilenameParser {
    pub fn compile(pattern: &str) -> Result<Self, String> {
        let trimmed = pattern.trim().replace('\\', "/");
        if trimmed.is_empty() {
            return Err("Pattern cannot be empty.".to_string());
        }

        let dir_depth = trimmed.matches('/').count();
        let mut regex_src = String::from("^");
        let mut captures = Vec::new();
        let mut rest = trimmed.as_str();

        while let Some(start) = rest.find('%') {
            regex_src.push_str(&regex::escape(&rest[..start]));
            let after = &rest[start..];
            if let Some(end_rel) = after[1..].find('%') {
                let token = &after[..end_rel + 2];
                if let Some(kind) = token_to_capture_kind(token) {
                    let remaining = &after[end_rel + 2..];
                    let is_segment_end = remaining.is_empty() || remaining.starts_with('/');
                    let group = match &kind {
                        CaptureKind::Field(
                            FieldKey::Track
                            | FieldKey::TrackTotal
                            | FieldKey::Disc
                            | FieldKey::DiscTotal
                            | FieldKey::Year,
                        ) => r"(\d+)",
                        _ if dir_depth > 0 && is_segment_end => "([^/]+)",
                        _ if dir_depth > 0 => "([^/]+?)",
                        _ if remaining.is_empty() => "(.+)",
                        _ => "(.+?)",
                    };
                    regex_src.push_str(group);
                    captures.push(kind);
                    rest = remaining;
                    continue;
                }
            }
            regex_src.push_str(&regex::escape("%"));
            rest = &after[1..];
        }
        regex_src.push_str(&regex::escape(rest));
        regex_src.push('$');

        if captures.is_empty() {
            return Err("Include at least one tag token (e.g. %artist% - %title%).".to_string());
        }

        let regex = Regex::new(&regex_src).map_err(|e| format!("Pattern compile error: {e}"))?;
        Ok(Self {
            regex,
            captures,
            dir_depth,
        })
    }

    pub fn parse_stem(&self, file_stem: &str) -> Option<Vec<(FieldKey, String)>> {
        self.parse_target(file_stem)
    }

    pub fn parse_stem_any(&self, file_stem: &str) -> Option<Vec<(String, String)>> {
        self.parse_target_any(file_stem)
    }

    pub fn parse_path(&self, path: &Path, fallback_name: &str) -> Option<Vec<(FieldKey, String)>> {
        let joined = self.extract_target_str(path, fallback_name)?;
        self.parse_target(&joined)
    }

    pub fn parse_path_any(&self, path: &Path, fallback_name: &str) -> Option<Vec<(String, String)>> {
        let joined = self.extract_target_str(path, fallback_name)?;
        self.parse_target_any(&joined)
    }

    fn extract_target_str(&self, path: &Path, fallback_name: &str) -> Option<String> {
        extract_path_segments_for_pattern(path, fallback_name, self.dir_depth)
    }

    fn parse_target(&self, target: &str) -> Option<Vec<(FieldKey, String)>> {
        let caps = self.regex.captures(target)?;
        let mut out = Vec::new();
        for (idx, kind) in self.captures.iter().enumerate() {
            if let CaptureKind::Field(field) = kind
                && let Some(m) = caps.get(idx + 1)
            {
                let mut val = m.as_str().trim().to_string();
                if matches!(field, FieldKey::Track | FieldKey::Disc)
                    && let Ok(n) = val.parse::<u32>()
                {
                    val = n.to_string();
                }
                out.push((*field, val));
            }
        }
        Some(out)
    }

    fn parse_target_any(&self, target: &str) -> Option<Vec<(String, String)>> {
        let caps = self.regex.captures(target)?;
        let mut out = Vec::new();
        for (idx, kind) in self.captures.iter().enumerate() {
            let Some(m) = caps.get(idx + 1) else {
                continue;
            };
            let mut val = m.as_str().trim().to_string();
            match kind {
                CaptureKind::Field(field) => {
                    if matches!(field, FieldKey::Track | FieldKey::Disc)
                        && let Ok(n) = val.parse::<u32>()
                    {
                        val = n.to_string();
                    }
                    out.push((field.canonical_name().to_string(), val));
                }
                CaptureKind::Custom(name) => {
                    out.push((name.clone(), val));
                }
                CaptureKind::Dummy => {}
            }
        }
        Some(out)
    }
}

pub fn preview_filename_to_tag_any(
    tracks: &[&Track],
    pattern: &str,
) -> Result<Vec<ParsedAnyTagPreview>, String> {
    let parser = FilenameParser::compile(pattern)?;
    Ok(tracks
        .iter()
        .map(|track| match parser.parse_path_any(&track.path, &track.file_name) {
            Some(fields) => {
                let updates = fields
                    .into_iter()
                    .map(|(name, new_val)| {
                        let old_val = track.current_tags.get_any(&name);
                        (name, old_val, new_val)
                    })
                    .collect();
                ParsedAnyTagPreview {
                    track_id: track.id,
                    file_name: track.file_name.clone(),
                    updates,
                    matched: true,
                }
            }
            None => ParsedAnyTagPreview {
                track_id: track.id,
                file_name: track.file_name.clone(),
                updates: Vec::new(),
                matched: false,
            },
        })
        .collect())
}

pub fn preview_filename_to_tag(
    tracks: &[&Track],
    pattern: &str,
) -> Result<Vec<ParsedTagPreview>, String> {
    let parser = FilenameParser::compile(pattern)?;
    Ok(tracks
        .iter()
        .map(|track| match parser.parse_path(&track.path, &track.file_name) {
            Some(fields) => {
                let updates = fields
                    .into_iter()
                    .map(|(k, new_val)| {
                        let old_val = track.current_tags.get(k).to_string();
                        (k, old_val, new_val)
                    })
                    .collect();
                ParsedTagPreview {
                    track_id: track.id,
                    file_name: track.file_name.clone(),
                    updates,
                    matched: true,
                }
            }
            None => ParsedTagPreview {
                track_id: track.id,
                file_name: track.file_name.clone(),
                updates: Vec::new(),
                matched: false,
            },
        })
        .collect())
}

fn extract_path_segments_for_pattern(
    path: &Path,
    fallback_name: &str,
    dir_depth: usize,
) -> Option<String> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(fallback_name);

    if dir_depth == 0 {
        return Some(stem.to_string());
    }

    let mut segments = Vec::with_capacity(dir_depth + 1);
    let mut cur = path.parent();
    for _ in 0..dir_depth {
        let dir = cur?;
        let name = dir.file_name().and_then(|s| s.to_str())?;
        segments.push(name);
        cur = dir.parent();
    }
    segments.reverse();
    segments.push(stem);
    Some(segments.join("/"))
}

#[derive(Debug, Clone)]
enum AnyCaptureKind {
    Named(String),
    FilenameExt,
    FilenameStem,
    Dummy,
}

pub struct GenericPatternParser {
    regex: Regex,
    captures: Vec<AnyCaptureKind>,
    dir_depth: usize,
}

pub type ParsedLineCaptures = (Option<String>, Vec<(String, String)>);

impl GenericPatternParser {
    pub fn compile(pattern: &str) -> Result<Self, String> {
        Self::compile_inner(pattern, false)
    }

    pub fn compile_path(pattern: &str) -> Result<Self, String> {
        Self::compile_inner(pattern, true)
    }

    fn compile_inner(pattern: &str, path_mode: bool) -> Result<Self, String> {
        let trimmed_raw = pattern.trim();
        let normalized;
        let trimmed = if path_mode {
            normalized = trimmed_raw.replace('\\', "/");
            normalized.as_str()
        } else {
            trimmed_raw
        };
        if trimmed.is_empty() {
            return Err("Pattern cannot be empty.".to_string());
        }
        let dir_depth = if path_mode {
            trimmed.matches('/').count()
        } else {
            0
        };
        let mut regex_src = String::from("^");
        let mut captures = Vec::new();
        let mut rest = trimmed;

        while let Some(start) = rest.find('%') {
            regex_src.push_str(&regex::escape(&rest[..start]));
            let after = &rest[start..];
            if matches!(after.as_bytes().get(1), Some(b'1'..=b'9'))
                && !matches!(after.as_bytes().get(2), Some(b'0'..=b'9' | b'%'))
            {
                let digit = &after[1..2];
                let remaining = &after[2..];
                let is_segment_end = remaining.is_empty() || remaining.starts_with('/');
                let group = if dir_depth > 0 && is_segment_end {
                    "([^/]+)"
                } else if dir_depth > 0 {
                    "([^/]+?)"
                } else if remaining.is_empty() {
                    "(.+)"
                } else {
                    "(.+?)"
                };
                regex_src.push_str(group);
                captures.push(AnyCaptureKind::Named(digit.to_string()));
                rest = remaining;
                continue;
            }
            if let Some(end_rel) = after[1..].find('%') {
                let token = &after[..end_rel + 2];
                let inner = &token[1..token.len() - 1];
                if !inner.is_empty()
                    && inner
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    let remaining = &after[end_rel + 2..];
                    let upper = inner.to_ascii_uppercase();
                    let kind = match upper.as_str() {
                        "DUMMY" => AnyCaptureKind::Dummy,
                        "_FILENAME_EXT" => AnyCaptureKind::FilenameExt,
                        "_FILENAME" => AnyCaptureKind::FilenameStem,
                        _ => AnyCaptureKind::Named(upper),
                    };
                    let is_segment_end = remaining.is_empty() || remaining.starts_with('/');
                    let group = if dir_depth > 0 && is_segment_end {
                        "([^/]+)"
                    } else if dir_depth > 0 {
                        "([^/]+?)"
                    } else if remaining.is_empty() {
                        "(.+)"
                    } else {
                        "(.+?)"
                    };
                    regex_src.push_str(group);
                    captures.push(kind);
                    rest = remaining;
                    continue;
                }
            }
            regex_src.push_str(&regex::escape("%"));
            rest = &after[1..];
        }
        regex_src.push_str(&regex::escape(rest));
        regex_src.push('$');

        if captures.is_empty() {
            return Err("Include at least one %field% token.".to_string());
        }
        let regex = Regex::new(&regex_src).map_err(|e| format!("Pattern compile error: {e}"))?;
        Ok(Self {
            regex,
            captures,
            dir_depth,
        })
    }

    pub fn parse_path(&self, path: &Path, fallback_name: &str) -> Option<ParsedLineCaptures> {
        let target = extract_path_segments_for_pattern(path, fallback_name, self.dir_depth)?;
        self.parse_line(&target)
    }

    pub fn parse_line(&self, line: &str) -> Option<ParsedLineCaptures> {
        let caps = self.regex.captures(line.trim_end_matches(['\r', '\n']))?;
        let mut file_key = None;
        let mut fields = Vec::new();
        for (idx, kind) in self.captures.iter().enumerate() {
            let val = caps
                .get(idx + 1)
                .map(|m| m.as_str().trim().to_string())
                .unwrap_or_default();
            match kind {
                AnyCaptureKind::Dummy => {}
                AnyCaptureKind::FilenameExt | AnyCaptureKind::FilenameStem => {
                    file_key = Some(val);
                }
                AnyCaptureKind::Named(name) => {
                    fields.push((name.clone(), val));
                }
            }
        }
        Some((file_key, fields))
    }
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

/// Filename -> Filename preview (no tag modification, purely pattern-rearranged rename).
pub fn preview_filename_to_filename(
    tracks: &[&Track],
    from_pattern: &str,
    to_pattern: &str,
) -> Result<Vec<RenamePreview>, String> {
    preview_filename_to_filename_with_rules(tracks, from_pattern, to_pattern, &[])
}

/// Filename -> Filename preview with custom illegal-char rules and parent folder pattern support.
pub fn preview_filename_to_filename_with_rules(
    tracks: &[&Track],
    from_pattern: &str,
    to_pattern: &str,
    char_rules: &[(String, String)],
) -> Result<Vec<RenamePreview>, String> {
    let parser = GenericPatternParser::compile_path(from_pattern)?;
    let mut target_counts: HashMap<PathBuf, usize> = HashMap::new();
    let mut resolved: Vec<(usize, Option<PathBuf>, RenamePreview)> = Vec::with_capacity(tracks.len());

    for (idx, track) in tracks.iter().enumerate() {
        if let Some((_, pairs)) = parser.parse_path(&track.path, &track.file_name) {
            let mut temp_tags = track.current_tags.clone();
            // Reset positional slots %1..%9 so stale extra tags don't leak into Filename -> Filename
            for d in '1'..='9' {
                let mut b = [0u8; 1];
                temp_tags.extra.remove(d.encode_utf8(&mut b));
            }
            for (k, v) in pairs {
                temp_tags.set_any(&k, v);
            }
            let ctx = TemplateContext {
                tags: &temp_tags,
                track: Some(track),
                counter: idx + 1,
                total_files: tracks.len().max(1),
                total_duration_secs: track.properties.duration_secs,
                total_size_bytes: track.file_size_bytes,
                pad_track: false,
                working_dir: None,
                export_target_dir: None,
                column_headers: None,
                column_values: None,
            };
            let segments: Vec<&str> = to_pattern.trim().split(['/', '\\']).collect();
            let mut cleaned_parts = Vec::with_capacity(segments.len());
            let mut seg_err = None;
            for seg in segments {
                let raw = eval_template_ctx(ctx, seg);
                let cleaned = sanitize_segment_with_rules(&raw, char_rules);
                if cleaned.is_empty() {
                    seg_err = Some("Pattern produced an empty filename segment.".to_string());
                    break;
                }
                cleaned_parts.push(cleaned);
            }
            if let Some(err) = seg_err {
                resolved.push((
                    idx,
                    None,
                    RenamePreview {
                        track_id: track.id,
                        old_name: track.file_name.clone(),
                        new_name: track.file_name.clone(),
                        changed: false,
                        error: Some(err),
                    },
                ));
                continue;
            }
            let mut new_name = cleaned_parts.join(std::path::MAIN_SEPARATOR_STR);
            if let Some(ext) = track.path.extension().and_then(|e| e.to_str())
                && !ext.is_empty()
            {
                new_name.push('.');
                new_name.push_str(ext);
            }
            let changed = new_name != track.file_name;
            let tp = track.path.parent().map(|p| p.join(&new_name));
            if let Some(p) = &tp {
                let key = if cfg!(windows) {
                    PathBuf::from(p.to_string_lossy().to_lowercase())
                } else {
                    p.clone()
                };
                *target_counts.entry(key).or_insert(0) += 1;
            }
            resolved.push((
                idx,
                tp,
                RenamePreview {
                    track_id: track.id,
                    old_name: track.file_name.clone(),
                    new_name,
                    changed,
                    error: None,
                },
            ));
        } else {
            resolved.push((
                idx,
                None,
                RenamePreview {
                    track_id: track.id,
                    old_name: track.file_name.clone(),
                    new_name: track.file_name.clone(),
                    changed: false,
                    error: Some("Source pattern did not match filename.".to_string()),
                },
            ));
        }
    }

    Ok(resolved
        .into_iter()
        .map(|(idx, tp, mut prev)| {
            if prev.error.is_none()
                && let Some(p) = tp
            {
                let key = if cfg!(windows) {
                    PathBuf::from(p.to_string_lossy().to_lowercase())
                } else {
                    p.clone()
                };
                let case_only = tracks[idx]
                    .path
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&p.to_string_lossy());
                if target_counts.get(&key).copied().unwrap_or(0) > 1 {
                    prev.error = Some("Collision: multiple files map to the same path.".to_string());
                } else if prev.changed && p != tracks[idx].path && !case_only && p.exists() {
                    prev.error = Some("Collision: target file already exists on disk.".to_string());
                }
            }
            prev
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextTagPreview {
    pub track_id: u64,
    pub file_name: String,
    pub updates: Vec<(String, String, String)>,
    pub matched: bool,
}

/// Text file -> Tag preview. If pattern contains `%_filename%` or `%_filename_ext%`, matches lines by filename;
/// otherwise maps non-empty lines sequentially to `tracks`.
pub fn preview_text_file_to_tag(
    tracks: &[&Track],
    text_content: &str,
    pattern: &str,
) -> Result<Vec<TextTagPreview>, String> {
    let parser = GenericPatternParser::compile(pattern)?;
    let lines: Vec<&str> = text_content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    let uses_filename_key = pattern.to_ascii_lowercase().contains("%_filename");
    if uses_filename_key {
        let mut by_key: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for line in lines {
            if let Some((Some(fk), fields)) = parser.parse_line(line) {
                by_key.insert(fk.to_lowercase(), fields);
            }
        }
        return Ok(tracks
            .iter()
            .map(|tr| {
                let ext_key = tr.file_name.to_lowercase();
                let stem_key = tr
                    .path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&tr.file_name)
                    .to_lowercase();
                let matched_fields = by_key.get(&ext_key).or_else(|| by_key.get(&stem_key));
                if let Some(fields) = matched_fields {
                    let updates = fields
                        .iter()
                        .map(|(k, new_v)| (k.clone(), tr.current_tags.get_any(k), new_v.clone()))
                        .collect();
                    TextTagPreview {
                        track_id: tr.id,
                        file_name: tr.file_name.clone(),
                        updates,
                        matched: true,
                    }
                } else {
                    TextTagPreview {
                        track_id: tr.id,
                        file_name: tr.file_name.clone(),
                        updates: Vec::new(),
                        matched: false,
                    }
                }
            })
            .collect());
    }

    Ok(tracks
        .iter()
        .enumerate()
        .map(|(idx, tr)| {
            if let Some(line) = lines.get(idx)
                && let Some((_, fields)) = parser.parse_line(line)
            {
                let updates = fields
                    .into_iter()
                    .map(|(k, new_v)| {
                        let old_v = tr.current_tags.get_any(&k);
                        (k, old_v, new_v)
                    })
                    .collect();
                TextTagPreview {
                    track_id: tr.id,
                    file_name: tr.file_name.clone(),
                    updates,
                    matched: true,
                }
            } else {
                TextTagPreview {
                    track_id: tr.id,
                    file_name: tr.file_name.clone(),
                    updates: Vec::new(),
                    matched: false,
                }
            }
        })
        .collect())
}
