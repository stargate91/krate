use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::inspect::{ape_footer_len, id3v2_header_len};
use super::md5::Md5Hasher;

fn hash_reader_range(f: &mut fs::File, start: u64, len: u64) -> Result<String, String> {
    f.seek(SeekFrom::Start(start))
        .map_err(|e| format!("Failed seeking for MD5 at offset {start}: {e}"))?;
    let mut hasher = Md5Hasher::new();
    let mut buf = [0u8; 65536];
    let mut remaining = len;
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        match f.read(&mut buf[..to_read]) {
            Ok(0) => {
                return Err(format!(
                    "Unexpected EOF while computing MD5 ({remaining} bytes remaining)"
                ));
            }
            Ok(n) => {
                hasher.update(&buf[..n]);
                remaining -= n as u64;
            }
            Err(e) => return Err(format!("Failed reading file for MD5: {e}")),
        }
    }
    Ok(hasher.finish())
}

fn find_riff_chunk_range(
    f: &mut fs::File,
    file_len: u64,
    target: &[u8; 4],
    is_aiff: bool,
) -> Result<Option<(u64, u64)>, String> {
    if file_len < 12 {
        return Ok(None);
    }
    let mut pos = 12u64;
    let mut hdr = [0u8; 8];
    while pos + 8 <= file_len {
        f.seek(SeekFrom::Start(pos))
            .map_err(|e| format!("Failed seeking RIFF/AIFF chunk at {pos}: {e}"))?;
        f.read_exact(&mut hdr)
            .map_err(|e| format!("Failed reading RIFF/AIFF chunk header at {pos}: {e}"))?;
        let id = &hdr[0..4];
        let size = if is_aiff {
            u32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64
        } else {
            u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64
        };
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(size).min(file_len);
        if id == target {
            if is_aiff && data_start + 8 <= data_end {
                return Ok(Some((data_start + 8, data_end - (data_start + 8))));
            }
            return Ok(Some((data_start, data_end - data_start)));
        }
        let padded = size + (size & 1);
        pos = data_start.saturating_add(padded);
    }
    Ok(None)
}

/// Computes MD5 hex digest of either the full file or its audio payload (excluding prepended/appended tags)
/// using streaming 64 KB reads without loading the whole file into memory.
pub fn compute_file_md5(path: &Path, audio_only: bool) -> Result<String, String> {
    let mut f = fs::File::open(path)
        .map_err(|e| format!("Failed to open file for MD5 ({}): {e}", path.display()))?;
    let meta = f
        .metadata()
        .map_err(|e| format!("Failed to stat file for MD5 ({}): {e}", path.display()))?;
    let file_len = meta.len();
    if !audio_only {
        return hash_reader_range(&mut f, 0, file_len);
    }

    let mut head = [0u8; 42];
    let mut head_read = 0usize;
    while head_read < head.len() {
        match f.read(&mut head[head_read..]) {
            Ok(0) => break,
            Ok(n) => head_read += n,
            Err(e) => {
                return Err(format!(
                    "Failed reading file header for MD5 ({}): {e}",
                    path.display()
                ));
            }
        }
    }
    let head_slice = &head[..head_read];

    if head_slice.starts_with(b"fLaC") && head_read >= 42 && (head_slice[4] & 0x7F) == 0 {
        let md5_slice = &head_slice[26..42];
        if md5_slice.iter().any(|&b| b != 0) {
            let mut hex = String::with_capacity(32);
            for b in md5_slice {
                use std::fmt::Write;
                let _ = write!(hex, "{b:02x}");
            }
            return Ok(hex);
        }
    }
    if head_read >= 12 && &head_slice[0..4] == b"RIFF" && &head_slice[8..12] == b"WAVE" {
        let (start, len) = find_riff_chunk_range(&mut f, file_len, b"data", false)?
            .ok_or_else(|| format!("WAVE file missing 'data' chunk ({})", path.display()))?;
        return hash_reader_range(&mut f, start, len);
    }
    if head_read >= 12
        && &head_slice[0..4] == b"FORM"
        && matches!(&head_slice[8..12], b"AIFF" | b"AIFC")
    {
        let (start, len) = find_riff_chunk_range(&mut f, file_len, b"SSND", true)?
            .ok_or_else(|| format!("AIFF file missing 'SSND' chunk ({})", path.display()))?;
        return hash_reader_range(&mut f, start, len);
    }

    let start = (id3v2_header_len(head_slice) as u64).min(file_len);

    let mut end = file_len;
    if file_len >= start + 128 {
        let tail_len = (file_len - start).min(65536) as usize;
        f.seek(SeekFrom::End(-(tail_len as i64)))
            .map_err(|e| format!("Failed seeking file tail for MD5 ({}): {e}", path.display()))?;
        let mut tail = vec![0u8; tail_len];
        f.read_exact(&mut tail)
            .map_err(|e| format!("Failed reading file tail for MD5 ({}): {e}", path.display()))?;
        let mut rel_end = tail.len();
        if rel_end >= 128 && &tail[rel_end - 128..rel_end - 125] == b"TAG" {
            end -= 128;
            rel_end -= 128;
        }
        let ape_len = ape_footer_len(&tail, rel_end);
        if ape_len > 0 && end >= start + ape_len as u64 {
            end -= ape_len as u64;
        }
    }
    hash_reader_range(&mut f, start, end.saturating_sub(start))
}

