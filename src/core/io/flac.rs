use std::fs;
use std::io::Write;
use std::path::Path;

/// Rebuilds a FLAC file's metadata block header to standardize a single trailing PADDING block
/// of `target_padding` bytes (default 4096). Returns `Ok(true)` if modified, `Ok(false)` if already optimal.
pub fn optimize_flac_file(path: &Path, target_padding: usize) -> Result<bool, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read FLAC ({}): {e}", path.display()))?;
    if bytes.len() < 8 || &bytes[0..4] != b"fLaC" {
        return Err(format!("Not a valid FLAC file: {}", path.display()));
    }

    let mut pos = 4usize;
    let mut blocks: Vec<(u8, &[u8])> = Vec::new();
    let mut padding_blocks = 0usize;
    let mut last_was_exact_padding = false;
    let mut finished = false;

    while pos + 4 <= bytes.len() {
        let hdr = bytes[pos];
        let is_last = (hdr & 0x80) != 0;
        let btype = hdr & 0x7F;
        let len = ((bytes[pos + 1] as usize) << 16)
            | ((bytes[pos + 2] as usize) << 8)
            | (bytes[pos + 3] as usize);
        let data_start = pos + 4;
        let data_end = data_start.saturating_add(len);
        if data_end > bytes.len() {
            return Err(format!("Corrupt FLAC metadata block in {}", path.display()));
        }
        if btype == 1 {
            padding_blocks += 1;
            if is_last && len == target_padding {
                last_was_exact_padding = true;
            }
        } else {
            blocks.push((btype, &bytes[data_start..data_end]));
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

    let audio_frames = &bytes[pos..];
    let mut out = Vec::with_capacity(bytes.len() + target_padding + 16);
    out.extend_from_slice(b"fLaC");

    let has_pad = target_padding > 0;
    for (idx, (btype, payload)) in blocks.iter().enumerate() {
        let is_last = !has_pad && idx + 1 == blocks.len();
        let hdr = (if is_last { 0x80 } else { 0x00 }) | (*btype & 0x7F);
        let len = payload.len();
        out.push(hdr);
        out.push(((len >> 16) & 0xFF) as u8);
        out.push(((len >> 8) & 0xFF) as u8);
        out.push((len & 0xFF) as u8);
        out.extend_from_slice(payload);
    }

    if has_pad {
        let pad_len = target_padding.min(0xFF_FFFF);
        out.push(0x80 | 1);
        out.push(((pad_len >> 16) & 0xFF) as u8);
        out.push(((pad_len >> 8) & 0xFF) as u8);
        out.push((pad_len & 0xFF) as u8);
        out.resize(out.len() + pad_len, 0);
    }

    out.extend_from_slice(audio_frames);

    let tmp_path = path.with_extension("flac_krate_tmp");
    {
        let mut f = fs::File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp FLAC: {e}"))?;
        f.write_all(&out)
            .map_err(|e| format!("Failed to write temp FLAC: {e}"))?;
    }
    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to replace FLAC ({}): {e}", path.display())
    })?;

    Ok(true)
}

