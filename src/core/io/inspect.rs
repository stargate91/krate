use std::fs;
use std::io::Read;
use std::path::Path;

use lofty::file::FileType;

use crate::core::model::ChapterInfo;

pub(crate) fn id3v2_header_len(bytes: &[u8]) -> usize {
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

pub(super) fn ape_footer_len(bytes: &[u8], end_limit: usize) -> usize {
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

/// Walks an ISO-BMFF/MP4 box tree (`moov`, `udta`, `meta`) looking for `target`,
/// returning `(full_box_len, payload_slice)` of the first matching atom.
fn find_mp4_atom<'a>(bytes: &'a [u8], target: &[u8; 4]) -> Option<(u64, &'a [u8])> {
    let mut pos = 0usize;
    while pos + 8 <= bytes.len() {
        let sz32 =
            u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let (atom_len, hdr_len) = if sz32 == 1 && pos + 16 <= bytes.len() {
            let sz64 = u64::from_be_bytes([
                bytes[pos + 8],
                bytes[pos + 9],
                bytes[pos + 10],
                bytes[pos + 11],
                bytes[pos + 12],
                bytes[pos + 13],
                bytes[pos + 14],
                bytes[pos + 15],
            ]) as usize;
            (sz64, 16)
        } else if sz32 >= 8 {
            (sz32, 8)
        } else {
            break;
        };
        let end = pos.saturating_add(atom_len).min(bytes.len());
        if kind == target {
            return Some(((end - pos) as u64, &bytes[pos + hdr_len..end]));
        }
        if matches!(kind, b"moov" | b"udta") {
            if let Some(found) = find_mp4_atom(&bytes[pos + hdr_len..end], target) {
                return Some(found);
            }
        } else if kind == b"meta"
            && pos + hdr_len + 4 <= end
            && let Some(found) = find_mp4_atom(&bytes[pos + hdr_len + 4..end], target)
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
    let Ok(mut f) = fs::File::open(path) else {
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
                padding += (4 + len) as u64;
            } else if block_type == 4 {
                prepended += (4 + len) as u64;
            }
            pos = pos.saturating_add(4 + len);
            if is_last {
                break;
            }
        }
    } else if head.len() >= 12 && matches!(&head[4..8], b"ftyp") {
        if let Some((ilst_sz, _)) = find_mp4_atom(&head, b"ilst") {
            prepended += ilst_sz;
        }
    } else if head.starts_with(b"OggS") {
        let has_tag_page = head.windows(7).any(|w| w == b"\x03vorbis")
            || head.windows(8).any(|w| w == b"OpusTags");
        if has_tag_page
            && let Some(ogg2) = head[4..].windows(4).position(|w| w == b"OggS")
        {
            let page2_start = 4 + ogg2;
            if let Some(ogg3) = head[page2_start + 4..].windows(4).position(|w| w == b"OggS") {
                prepended += ogg3 as u64;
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

/// Extracts Nero/MP4 `chpl` chapter entries from an MP4/M4A/M4B file if present.
pub fn extract_mp4_chapters(path: &Path) -> Vec<ChapterInfo> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let Some((_, chpl)) = find_mp4_atom(&bytes, b"chpl") else {
        return Vec::new();
    };
    if chpl.len() < 9 {
        return Vec::new();
    }
    let count = chpl[8] as usize;
    let mut pos = 9usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if pos + 9 > chpl.len() {
            break;
        }
        let ts_100ns = u64::from_be_bytes([
            chpl[pos],
            chpl[pos + 1],
            chpl[pos + 2],
            chpl[pos + 3],
            chpl[pos + 4],
            chpl[pos + 5],
            chpl[pos + 6],
            chpl[pos + 7],
        ]);
        let title_len = chpl[pos + 8] as usize;
        pos += 9;
        let end = pos.saturating_add(title_len).min(chpl.len());
        let title = String::from_utf8_lossy(&chpl[pos..end]).to_string();
        pos = end;
        out.push(ChapterInfo {
            title,
            start_ms: ts_100ns / 10_000,
            end_ms: None,
        });
    }
    out
}

fn detect_mpeg_vbr_and_mode(path: &Path) -> (Option<bool>, Option<String>) {
    let Ok(mut f) = fs::File::open(path) else {
        return (None, None);
    };
    let mut buf = vec![0u8; 65536];
    let Ok(n) = f.read(&mut buf) else {
        return (None, None);
    };
    let slice = &buf[..n];
    let pos = id3v2_header_len(slice);
    let head = &slice[pos..slice.len().min(pos + 4096)];
    let is_vbr = if head.windows(4).any(|w| w == b"Xing" || w == b"VBRI") {
        Some(true)
    } else {
        Some(false)
    };
    let mut mode = None;
    for i in 0..head.len().saturating_sub(4) {
        if head[i] == 0xFF && (head[i + 1] & 0xE0) == 0xE0 {
            let layer = (head[i + 1] >> 1) & 0x03;
            let br_idx = (head[i + 2] >> 4) & 0x0F;
            let sr_idx = (head[i + 2] >> 2) & 0x03;
            if layer != 0 && br_idx != 0x0F && sr_idx != 0x03 {
                let ch_mode = (head[i + 3] >> 6) & 0x03;
                mode = Some(
                    match ch_mode {
                        0 => "Stereo",
                        1 => "Joint Stereo",
                        2 => "Dual Channel",
                        _ => "Mono",
                    }
                    .to_string(),
                );
                break;
            }
        }
    }
    (is_vbr, mode)
}

pub(super) fn detect_vbr(path: &Path, file_type: FileType) -> Option<bool> {
    match file_type {
        FileType::Flac | FileType::WavPack | FileType::Ape | FileType::Vorbis | FileType::Opus => {
            Some(true)
        }
        FileType::Wav | FileType::Aiff | FileType::Dsf | FileType::Dff => Some(false),
        FileType::Mpeg => detect_mpeg_vbr_and_mode(path).0,
        _ => None,
    }
}

pub(super) fn detect_channel_mode(
    path: &Path,
    file_type: FileType,
    channels: Option<u8>,
) -> Option<String> {
    if file_type == FileType::Mpeg
        && let (_, Some(mode)) = detect_mpeg_vbr_and_mode(path)
    {
        return Some(mode);
    }
    match channels {
        Some(1) => Some("Mono".to_string()),
        Some(2) => Some("Stereo".to_string()),
        Some(n) if n > 2 => Some("Multichannel".to_string()),
        _ => None,
    }
}

