use std::fs;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Rebuilds a FLAC file's metadata block header to standardize a single trailing PADDING block
/// of `target_padding` bytes (default 4096). Returns `Ok(true)` if modified, `Ok(false)` if already optimal.
pub fn optimize_flac_file(path: &Path, target_padding: usize) -> Result<bool, String> {
    let f = fs::File::open(path).map_err(|e| format!("Failed to read FLAC ({}): {e}", path.display()))?;
    let file_len = f
        .metadata()
        .map_err(|e| format!("Failed to stat FLAC ({}): {e}", path.display()))?
        .len();
    let mut reader = BufReader::new(f);

    let mut magic = [0u8; 4];
    if file_len < 8 {
        return Err(format!("Not a valid FLAC file (too small): {}", path.display()));
    }
    reader
        .read_exact(&mut magic)
        .map_err(|e| format!("Failed reading FLAC magic ({}): {e}", path.display()))?;
    if &magic != b"fLaC" {
        return Err(format!("Not a valid FLAC file: {}", path.display()));
    }

    let mut pos = 4u64;
    let mut blocks: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut padding_blocks = 0usize;
    let mut last_was_exact_padding = false;
    let mut finished = false;
    let mut hdr_buf = [0u8; 4];

    while pos + 4 <= file_len {
        reader
            .read_exact(&mut hdr_buf)
            .map_err(|e| format!("Corrupt FLAC metadata block in {}: {e}", path.display()))?;
        let hdr = hdr_buf[0];
        let is_last = (hdr & 0x80) != 0;
        let btype = hdr & 0x7F;
        let len = ((hdr_buf[1] as usize) << 16)
            | ((hdr_buf[2] as usize) << 8)
            | (hdr_buf[3] as usize);
        let data_start = pos + 4;
        let data_end = data_start.saturating_add(len as u64);
        if data_end > file_len {
            return Err(format!("Corrupt FLAC metadata block in {}", path.display()));
        }
        if btype == 1 {
            padding_blocks += 1;
            if is_last && len == target_padding {
                last_was_exact_padding = true;
            }
            reader
                .seek(SeekFrom::Current(len as i64))
                .map_err(|e| format!("Failed to seek FLAC ({}): {e}", path.display()))?;
        } else {
            let mut payload = vec![0u8; len];
            reader
                .read_exact(&mut payload)
                .map_err(|e| format!("Corrupt FLAC metadata block in {}: {e}", path.display()))?;
            blocks.push((btype, payload));
        }
        pos = data_end;
        if is_last {
            finished = true;
            break;
        }
    }

    if !finished || blocks.is_empty() {
        return Err(format!("Incomplete FLAC metadata stream in {}", path.display()));
    }

    if (target_padding == 0 && padding_blocks == 0)
        || (target_padding > 0 && padding_blocks == 1 && last_was_exact_padding)
    {
        return Ok(false);
    }

    let tmp_path = path.with_extension("flac_krate_tmp");
    {
        let out_file = fs::File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp FLAC: {e}"))?;
        let mut writer = BufWriter::with_capacity(65536, out_file);
        writer
            .write_all(b"fLaC")
            .map_err(|e| format!("Failed to write temp FLAC: {e}"))?;

        let has_pad = target_padding > 0;
        for (idx, (btype, payload)) in blocks.iter().enumerate() {
            let is_last = !has_pad && idx + 1 == blocks.len();
            let hdr = (if is_last { 0x80 } else { 0x00 }) | (*btype & 0x7F);
            let len = payload.len();
            let block_hdr = [
                hdr,
                ((len >> 16) & 0xFF) as u8,
                ((len >> 8) & 0xFF) as u8,
                (len & 0xFF) as u8,
            ];
            writer
                .write_all(&block_hdr)
                .and_then(|()| writer.write_all(payload))
                .map_err(|e| format!("Failed to write temp FLAC: {e}"))?;
        }

        if has_pad {
            let pad_len = target_padding.min(0xFF_FFFF);
            let pad_hdr = [
                0x80 | 1,
                ((pad_len >> 16) & 0xFF) as u8,
                ((pad_len >> 8) & 0xFF) as u8,
                (pad_len & 0xFF) as u8,
            ];
            writer
                .write_all(&pad_hdr)
                .and_then(|()| writer.write_all(&vec![0u8; pad_len]))
                .map_err(|e| format!("Failed to write temp FLAC: {e}"))?;
        }

        std::io::copy(&mut reader, &mut writer)
            .map_err(|e| format!("Failed to copy FLAC audio frames: {e}"))?;
        writer
            .flush()
            .map_err(|e| format!("Failed to flush temp FLAC: {e}"))?;
    }
    drop(reader);
    fs::rename(&tmp_path, path).map_err(|e| {
        if let Err(rm_err) = fs::remove_file(&tmp_path)
            && rm_err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(tmp = %tmp_path.display(), error = %rm_err, "Failed cleaning up temp FLAC file");
        }
        format!("Failed to replace FLAC ({}): {e}", path.display())
    })?;

    Ok(true)
}

