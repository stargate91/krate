use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use lofty::file::FileType;

pub(super) fn detect_mpeg_vbr_and_mode_reader<R: Read + Seek>(
    f: &mut R,
    path: &Path,
) -> (Option<bool>, Option<String>) {
    if let Err(e) = f.seek(SeekFrom::Start(0)) {
        tracing::debug!(path = %path.display(), error = %e, "Could not rewind MPEG file to inspect VBR header");
        return (None, None);
    }
    let mut hdr10 = [0u8; 10];
    let n10 = match f.read(&mut hdr10) {
        Ok(n) => n,
        Err(e) => {
            tracing::debug!(path = %path.display(), error = %e, "Could not read MPEG header bytes");
            return (None, None);
        }
    };
    let start_pos = if n10 == 10 && &hdr10[0..3] == b"ID3" {
        let size = ((hdr10[6] as u64 & 0x7f) << 21)
            | ((hdr10[7] as u64 & 0x7f) << 14)
            | ((hdr10[8] as u64 & 0x7f) << 7)
            | (hdr10[9] as u64 & 0x7f);
        let footer = if (hdr10[5] & 0x10) != 0 { 10 } else { 0 };
        10 + size + footer
    } else {
        0
    };
    if let Err(e) = f.seek(SeekFrom::Start(start_pos)) {
        tracing::debug!(path = %path.display(), start_pos, error = %e, "Failed seeking past ID3v2 for MPEG VBR check");
        return (None, None);
    }
    let mut head_buf = [0u8; 4096];
    let n = match f.read(&mut head_buf) {
        Ok(n) => n,
        Err(e) => {
            tracing::debug!(path = %path.display(), error = %e, "Could not read MPEG frame header bytes");
            return (None, None);
        }
    };
    let head = &head_buf[..n];
    if head.is_empty() {
        return (None, None);
    }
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

fn detect_mpeg_vbr_and_mode(path: &Path) -> (Option<bool>, Option<String>) {
    let mut f = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) => {
            tracing::debug!(path = %path.display(), error = %e, "Could not open MPEG file to inspect VBR header");
            return (None, None);
        }
    };
    detect_mpeg_vbr_and_mode_reader(&mut f, path)
}

pub(super) fn detect_vbr_and_channel_mode(
    path: &Path,
    file_type: FileType,
    channels: Option<u8>,
) -> (Option<bool>, Option<String>) {
    if file_type == FileType::Mpeg {
        let (vbr, mode) = detect_mpeg_vbr_and_mode(path);
        let final_mode = mode.or_else(|| default_channel_mode(channels));
        return (vbr, final_mode);
    }
    non_mpeg_vbr_and_mode(file_type, channels)
}

pub(super) fn finish_mpeg_vbr_and_channel_mode(
    (vbr, mode): (Option<bool>, Option<String>),
    channels: Option<u8>,
) -> (Option<bool>, Option<String>) {
    (vbr, mode.or_else(|| default_channel_mode(channels)))
}

fn non_mpeg_vbr_and_mode(file_type: FileType, channels: Option<u8>) -> (Option<bool>, Option<String>) {
    let is_vbr = match file_type {
        FileType::Flac | FileType::WavPack | FileType::Ape | FileType::Vorbis | FileType::Opus => {
            Some(true)
        }
        FileType::Wav | FileType::Aiff | FileType::Dsf | FileType::Dff => Some(false),
        _ => None,
    };
    (is_vbr, default_channel_mode(channels))
}

fn default_channel_mode(channels: Option<u8>) -> Option<String> {
    match channels {
        Some(1) => Some("Mono".to_string()),
        Some(2) => Some("Stereo".to_string()),
        Some(n) if n > 2 => Some("Multichannel".to_string()),
        _ => None,
    }
}

