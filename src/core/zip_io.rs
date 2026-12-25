use std::path::{Component, Path, PathBuf};

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut j = 0;
        while j < 8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            j += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        let idx = ((crc ^ b as u32) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32_TABLE[idx];
    }
    !crc
}

/// Writes an uncompressed (Method 0 Stored) ZIP archive compatible with all standard ZIP tools.
pub fn write_zip_stored(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central_dir = Vec::new();

    for (raw_name, data) in entries {
        let name = raw_name.replace('\\', "/");
        let name_bytes = name.as_bytes();
        let name_len = u16::try_from(name_bytes.len())
            .expect("ZIP entry filename exceeds 64 KiB limit");
        let crc = crc32(data);
        let size = u32::try_from(data.len())
            .expect("ZIP entry payload exceeds 4 GiB Stored ZIP limit");
        let local_offset = u32::try_from(out.len())
            .expect("ZIP archive exceeds 4 GiB offset limit");

        // Local file header (30 bytes + filename)
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        out.extend_from_slice(&0u16.to_le_bytes()); // method 0 (stored)
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory file header (46 bytes + filename)
        central_dir.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central_dir.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // method 0
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central_dir.extend_from_slice(&0x5421u16.to_le_bytes()); // mod date
        central_dir.extend_from_slice(&crc.to_le_bytes());
        central_dir.extend_from_slice(&size.to_le_bytes());
        central_dir.extend_from_slice(&size.to_le_bytes());
        central_dir.extend_from_slice(&name_len.to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // disk number
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central_dir.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central_dir.extend_from_slice(&local_offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);
    }

    let cd_offset = u32::try_from(out.len()).expect("ZIP central directory offset overflow");
    let cd_size = u32::try_from(central_dir.len()).expect("ZIP central directory size overflow");
    let count = u16::try_from(entries.len()).expect("ZIP entry count exceeds 65535 limit");

    out.extend_from_slice(&central_dir);
    // End of Central Directory (22 bytes)
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    out
}

pub fn sanitize_zip_rel_path(name: &str) -> Option<PathBuf> {
    let mut rel = PathBuf::new();
    for comp in Path::new(&name.replace('\\', "/")).components() {
        match comp {
            Component::Normal(p) => rel.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!rel.as_os_str().is_empty()).then_some(rel)
}

/// Reads Stored (Method 0) entries from a ZIP archive, validating CRC32 and paths.
pub fn read_zip_entries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let eocd_sig = [0x50, 0x4B, 0x05, 0x06];
    let min_tail = bytes.len().saturating_sub(65_557);
    let eocd_pos = bytes[min_tail..]
        .windows(4)
        .rposition(|w| w == eocd_sig)
        .map(|p| min_tail + p)
        .ok_or_else(|| "Invalid ZIP file (missing End of Central Directory).".to_string())?;
    if eocd_pos + 22 > bytes.len() {
        return Err("Truncated ZIP End of Central Directory.".to_string());
    }

    let entry_count = u16::from_le_bytes([bytes[eocd_pos + 10], bytes[eocd_pos + 11]]) as usize;
    let cd_offset = u32::from_le_bytes([
        bytes[eocd_pos + 16],
        bytes[eocd_pos + 17],
        bytes[eocd_pos + 18],
        bytes[eocd_pos + 19],
    ]) as usize;

    let mut pos = cd_offset;
    let mut out = Vec::with_capacity(entry_count);
    for _ in 0..entry_count {
        if pos + 46 > bytes.len() || bytes[pos..pos + 4] != [0x50, 0x4B, 0x01, 0x02] {
            return Err("Corrupt ZIP Central Directory.".to_string());
        }
        let flags = u16::from_le_bytes([bytes[pos + 8], bytes[pos + 9]]);
        let method = u16::from_le_bytes([bytes[pos + 10], bytes[pos + 11]]);
        let expected_crc = u32::from_le_bytes([
            bytes[pos + 16],
            bytes[pos + 17],
            bytes[pos + 18],
            bytes[pos + 19],
        ]);
        let comp_size = u32::from_le_bytes([
            bytes[pos + 20],
            bytes[pos + 21],
            bytes[pos + 22],
            bytes[pos + 23],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[pos + 28], bytes[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[pos + 30], bytes[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[pos + 32], bytes[pos + 33]]) as usize;
        let local_offset = u32::from_le_bytes([
            bytes[pos + 42],
            bytes[pos + 43],
            bytes[pos + 44],
            bytes[pos + 45],
        ]) as usize;

        let name_start = pos + 46;
        let name_end = name_start + name_len;
        if name_end > bytes.len() {
            return Err("Corrupt ZIP filename entry.".to_string());
        }
        let name = if (flags & 0x0800) != 0 {
            std::str::from_utf8(&bytes[name_start..name_end])
                .map_err(|e| format!("Invalid UTF-8 ZIP filename entry: {e}"))?
                .to_string()
        } else {
            String::from_utf8_lossy(&bytes[name_start..name_end]).to_string()
        };
        pos = name_end + extra_len + comment_len;

        if name.ends_with('/') {
            continue;
        }
        if method != 0 {
            return Err(format!(
                "ZIP entry '{name}' uses compression method {method} (only Stored method 0 is supported)."
            ));
        }
        if local_offset + 30 > bytes.len()
            || bytes[local_offset..local_offset + 4] != [0x50, 0x4B, 0x03, 0x04]
        {
            return Err(format!("Corrupt local header for '{name}'."));
        }
        let l_name_len =
            u16::from_le_bytes([bytes[local_offset + 26], bytes[local_offset + 27]]) as usize;
        let l_extra_len =
            u16::from_le_bytes([bytes[local_offset + 28], bytes[local_offset + 29]]) as usize;
        let data_start = local_offset + 30 + l_name_len + l_extra_len;
        let data_end = data_start.saturating_add(comp_size);
        if data_end > bytes.len() {
            return Err(format!("Truncated data for ZIP entry '{name}'."));
        }
        let payload = bytes[data_start..data_end].to_vec();
        if crc32(&payload) != expected_crc {
            return Err(format!("CRC mismatch for ZIP entry '{name}'."));
        }
        out.push((name, payload));
    }

    Ok(out)
}

