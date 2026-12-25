use std::fs;
use std::io::Read;
use std::path::Path;

use super::mp4::find_mp4_atom;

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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TagSizeBreakdown {
    pub total: u64,
    pub prepended: u64,
    pub appended: u64,
    pub padding: u64,
}

pub fn compute_tag_size_breakdown(path: &Path) -> TagSizeBreakdown {
    let mut f = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) => {
            tracing::debug!(path = %path.display(), error = %e, "Failed to open file for tag size breakdown");
            return TagSizeBreakdown::default();
        }
    };
    let meta = match f.metadata() {
        Ok(m) => m,
        Err(e) => {
            tracing::debug!(path = %path.display(), error = %e, "Failed to stat file for tag size breakdown");
            return TagSizeBreakdown::default();
        }
    };
    let file_len = meta.len();
    let mut head = vec![0u8; file_len.min(262_144) as usize];
    if let Err(e) = f.read_exact(&mut head) {
        tracing::debug!(path = %path.display(), error = %e, "Failed to read header bytes for tag size breakdown");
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

