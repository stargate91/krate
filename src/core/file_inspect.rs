use std::io::Read;
use std::path::Path;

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

pub fn compute_tag_size_bytes(path: &Path) -> u64 {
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

pub fn compute_file_md5(path: &Path, audio_only: bool) -> String {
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
pub fn get_volume_label(path: &Path) -> String {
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
pub fn get_volume_label(path: &Path) -> String {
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

pub fn parse_date_input_to_unix(raw: &str) -> Option<i64> {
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

