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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Id3v2InspectInfo {
    pub char_encoding: String,
    pub unknown_frames: String,
}

fn id3v2_encoding_label(enc_byte: u8) -> Option<&'static str> {
    match enc_byte {
        0 => Some("ISO-8859-1"),
        1 => Some("UTF-16"),
        2 => Some("UTF-16BE"),
        3 => Some("UTF-8"),
        _ => None,
    }
}

fn is_known_id3v2_frame(id: &str) -> bool {
    matches!(
        id,
        "TIT1" | "TIT2" | "TIT3" | "TALB" | "TPE1" | "TPE2" | "TPE3" | "TPE4"
            | "TCOM" | "TYER" | "TDAT" | "TDRC" | "TRCK" | "TPOS" | "TCON" | "TPUB"
            | "TCOP" | "TENC" | "TSSE" | "TLAN" | "TBPM" | "TKEY" | "TMED" | "TSRC"
            | "TEXT" | "TOLY" | "TOAL" | "TOPE" | "TSOA" | "TSOP" | "TSOT" | "TSO2"
            | "TSOC" | "TCMP" | "TXXX" | "WXXX" | "WOAR" | "WOAS" | "WOAF" | "WCOM"
            | "WCOP" | "WPUB" | "WPAY" | "WORS" | "COMM" | "USLT" | "SYLT" | "APIC"
            | "UFID" | "POPM" | "PCNT" | "TMOO" | "TDOR" | "TDRL" | "TDTG" | "TSST"
            | "MVNM" | "MVIN" | "GRP1" | "TGID" | "PCST" | "TDES" | "WFED" | "TCAT"
            | "TKWD" | "TT1" | "TT2" | "TT3" | "TAL" | "TP1" | "TP2" | "TP3" | "TP4"
            | "TCM" | "TYE" | "TDA" | "TRK" | "TPA" | "TCO" | "TPB" | "TCR" | "TEN"
            | "TBP" | "TKE" | "TMT" | "TRC" | "TXX" | "WXX" | "COM" | "ULT" | "PIC"
    )
}

/// Inspects an audio file's prepended ID3v2 header/frames for text character encoding and unhandled frame IDs.
pub fn inspect_id3v2_info(path: &Path) -> Id3v2InspectInfo {
    let mut f = match fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Id3v2InspectInfo::default(),
    };
    let mut hdr = [0u8; 10];
    if f.read_exact(&mut hdr).is_err() || &hdr[0..3] != b"ID3" {
        return Id3v2InspectInfo::default();
    }
    let ver_major = hdr[3];
    let flags = hdr[5];
    let tag_size = ((hdr[6] as usize & 0x7f) << 21)
        | ((hdr[7] as usize & 0x7f) << 14)
        | ((hdr[8] as usize & 0x7f) << 7)
        | (hdr[9] as usize & 0x7f);
    let read_len = tag_size.min(4 * 1024 * 1024);
    let mut payload = vec![0u8; read_len];
    if f.read_exact(&mut payload).is_err() {
        return Id3v2InspectInfo::default();
    }

    let mut pos = 0usize;
    if (flags & 0x40) != 0 && payload.len() >= 4 {
        let ext_len = if ver_major >= 4 {
            ((payload[0] as usize & 0x7f) << 21)
                | ((payload[1] as usize & 0x7f) << 14)
                | ((payload[2] as usize & 0x7f) << 7)
                | (payload[3] as usize & 0x7f)
        } else {
            4 + u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize
        };
        pos = ext_len.min(payload.len());
    }

    let mut encodings: Vec<&'static str> = Vec::new();
    let mut unknowns: Vec<String> = Vec::new();

    if ver_major == 2 {
        while pos + 6 <= payload.len() {
            let id_bytes = &payload[pos..pos + 3];
            if id_bytes == [0, 0, 0] {
                break;
            }
            let fsz = ((payload[pos + 3] as usize) << 16)
                | ((payload[pos + 4] as usize) << 8)
                | (payload[pos + 5] as usize);
            pos += 6;
            if fsz == 0 || pos + fsz > payload.len() {
                break;
            }
            if let Ok(id_str) = std::str::from_utf8(id_bytes) {
                if (id_str.starts_with('T') || matches!(id_str, "COM" | "ULT"))
                    && let Some(lbl) = id3v2_encoding_label(payload[pos])
                    && !encodings.contains(&lbl)
                {
                    encodings.push(lbl);
                }
                if !is_known_id3v2_frame(id_str) && !unknowns.iter().any(|u| u == id_str) {
                    unknowns.push(id_str.to_string());
                }
            }
            pos += fsz;
        }
    } else if ver_major == 3 || ver_major == 4 {
        while pos + 10 <= payload.len() {
            let id_bytes = &payload[pos..pos + 4];
            if id_bytes == [0, 0, 0, 0] {
                break;
            }
            let fsz = if ver_major >= 4 {
                ((payload[pos + 4] as usize & 0x7f) << 21)
                    | ((payload[pos + 5] as usize & 0x7f) << 14)
                    | ((payload[pos + 6] as usize & 0x7f) << 7)
                    | (payload[pos + 7] as usize & 0x7f)
            } else {
                u32::from_be_bytes([
                    payload[pos + 4],
                    payload[pos + 5],
                    payload[pos + 6],
                    payload[pos + 7],
                ]) as usize
            };
            pos += 10;
            if fsz == 0 || pos + fsz > payload.len() {
                break;
            }
            if let Ok(id_str) = std::str::from_utf8(id_bytes) {
                if (id_str.starts_with('T') || matches!(id_str, "COMM" | "USLT" | "SYLT"))
                    && let Some(lbl) = id3v2_encoding_label(payload[pos])
                    && !encodings.contains(&lbl)
                {
                    encodings.push(lbl);
                }
                if !is_known_id3v2_frame(id_str) && !unknowns.iter().any(|u| u == id_str) {
                    unknowns.push(id_str.to_string());
                }
            }
            pos += fsz;
        }
    }

    Id3v2InspectInfo {
        char_encoding: encodings.join(", "),
        unknown_frames: unknowns.join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspect_id3v2_extracts_encoding_and_unknown_frames() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("test_id3.mp3");
        // Build ID3v2.4 header with TIT2 (UTF-8 = 3) and PRIV frame
        let tit2_body = b"\x03Hello";
        let priv_body = b"owner\0data";
        let frames_len = (10 + tit2_body.len()) + (10 + priv_body.len());
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"ID3\x04\x00\x00");
        bytes.extend_from_slice(&[
            ((frames_len >> 21) & 0x7f) as u8,
            ((frames_len >> 14) & 0x7f) as u8,
            ((frames_len >> 7) & 0x7f) as u8,
            (frames_len & 0x7f) as u8,
        ]);
        bytes.extend_from_slice(b"TIT2");
        bytes.extend_from_slice(&(tit2_body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(tit2_body);
        bytes.extend_from_slice(b"PRIV");
        bytes.extend_from_slice(&(priv_body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(priv_body);
        fs::write(&p, bytes).unwrap();

        let info = inspect_id3v2_info(&p);
        assert_eq!(info.char_encoding, "UTF-8");
        assert_eq!(info.unknown_frames, "PRIV");
    }
}

