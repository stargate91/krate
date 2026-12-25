use std::fs;
use std::io::Read;
use std::path::Path;

use lofty::file::FileType;

use super::inspect::id3v2_header_len;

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

