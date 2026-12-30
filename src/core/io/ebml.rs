use std::fs;

pub(super) fn read_vint_id(b: &[u8], pos: usize) -> Option<(u32, usize)> {
    let first = *b.get(pos)?;
    let len = first.leading_zeros() as usize + 1;
    if len > 4 || pos + len > b.len() {
        return None;
    }
    let mut id = 0u32;
    for &byte in &b[pos..pos + len] {
        id = (id << 8) | (byte as u32);
    }
    Some((id, pos + len))
}

pub(super) fn read_vint_size(b: &[u8], pos: usize) -> Option<(u64, usize, bool)> {
    let first = *b.get(pos)?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || pos + len > b.len() {
        return None;
    }
    let mask = if len == 8 { 0 } else { 0xFFu8 >> len };
    let mut val = (first & mask) as u64;
    let mut all_ones = (first & mask) == mask;
    for &byte in &b[pos + 1..pos + len] {
        if byte != 0xFF {
            all_ones = false;
        }
        val = (val << 8) | (byte as u64);
    }
    Some((val, pos + len, all_ones))
}

pub(super) fn read_uint_be(b: &[u8]) -> u64 {
    let mut v = 0u64;
    for &byte in b.iter().take(8) {
        v = (v << 8) | (byte as u64);
    }
    v
}

pub(super) fn read_float_be(b: &[u8]) -> f64 {
    if b.len() == 4 {
        f32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64
    } else if b.len() == 8 {
        f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
    } else {
        tracing::warn!(len = b.len(), "Unexpected EBML float byte width");
        0.0
    }
}

pub(super) fn encode_vint_id(id: u32) -> Vec<u8> {
    if id <= 0xFF {
        vec![id as u8]
    } else if id <= 0xFFFF {
        (id as u16).to_be_bytes().to_vec()
    } else if id <= 0xFF_FFFF {
        let b = id.to_be_bytes();
        vec![b[1], b[2], b[3]]
    } else {
        id.to_be_bytes().to_vec()
    }
}

pub(super) fn encode_vint_size(len: u64) -> Vec<u8> {
    if len < 0x7F {
        vec![0x80 | (len as u8)]
    } else if len < 0x3FFF {
        let v = 0x4000u16 | (len as u16);
        v.to_be_bytes().to_vec()
    } else if len < 0x1F_FFFF {
        let v = 0x20_0000u32 | (len as u32);
        let b = v.to_be_bytes();
        vec![b[1], b[2], b[3]]
    } else {
        let v = 0x1000_0000u32 | (len as u32);
        v.to_be_bytes().to_vec()
    }
}

pub(super) fn ebml_elem(id: u32, payload: &[u8]) -> Vec<u8> {
    let id_b = encode_vint_id(id);
    let sz_b = encode_vint_size(payload.len() as u64);
    let mut out = Vec::with_capacity(id_b.len() + sz_b.len() + payload.len());
    out.extend_from_slice(&id_b);
    out.extend_from_slice(&sz_b);
    out.extend_from_slice(payload);
    out
}

pub(super) fn iter_children(data: &[u8], mut f: impl FnMut(u32, &[u8], usize, usize)) {
    let mut pos = 0usize;
    while pos < data.len() {
        let elem_start = pos;
        let Some((id, p1)) = read_vint_id(data, pos) else {
            break;
        };
        let Some((sz, p2, unknown)) = read_vint_size(data, p1) else {
            break;
        };
        let end = if unknown {
            data.len()
        } else {
            p2.saturating_add(sz as usize).min(data.len())
        };
        f(id, &data[p2..end], elem_start, end);
        pos = end;
        if unknown {
            break;
        }
    }
}

pub(super) fn read_vint_from_file(
    f: &mut fs::File,
    is_size: bool,
) -> Result<Option<(u64, usize, bool)>, String> {
    use std::io::Read;
    let mut first = [0u8; 1];
    match f.read_exact(&mut first) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(format!("Failed reading Matroska VINT lead byte: {e}")),
    }
    let len = first[0].leading_zeros() as usize + 1;
    let max_len = if is_size { 8 } else { 4 };
    if len > max_len {
        return Err(format!("Invalid Matroska VINT length {len} (max {max_len})"));
    }
    let mut rest = [0u8; 7];
    if len > 1 {
        f.read_exact(&mut rest[..len - 1])
            .map_err(|e| format!("Failed reading Matroska VINT payload: {e}"))?;
    }
    if !is_size {
        let mut id = first[0] as u64;
        for &b in &rest[..len - 1] {
            id = (id << 8) | (b as u64);
        }
        return Ok(Some((id, len, false)));
    }
    let mask = if len == 8 { 0 } else { 0xFFu8 >> len };
    let mut val = (first[0] & mask) as u64;
    let mut all_ones = (first[0] & mask) == mask;
    for &b in &rest[..len - 1] {
        if b != 0xFF {
            all_ones = false;
        }
        val = (val << 8) | (b as u64);
    }
    Ok(Some((val, len, all_ones)))
}

/// Overwrites each `(abs_start, abs_end)` span with an EBML `Void` (`0xEC`) element and zero-fill.
pub(super) fn void_ebml_ranges(bytes: &mut [u8], ranges: &[(usize, usize)]) {
    for &(abs_s, abs_e) in ranges {
        let span = abs_e.saturating_sub(abs_s);
        if span >= 2 {
            // Void element: ID 0xEC (1 byte) + VINT size
            let size_bytes = if span - 2 < 0x7F {
                vec![0xEC, 0x80 | ((span - 2) as u8)]
            } else if span - 3 < 0x3FFF {
                let v = 0x4000u16 | ((span - 3) as u16);
                let b = v.to_be_bytes();
                vec![0xEC, b[0], b[1]]
            } else if span >= 5 {
                let v = 0x1000_0000u32 | ((span - 5) as u32);
                let b = v.to_be_bytes();
                vec![0xEC, b[0], b[1], b[2], b[3]]
            } else {
                tracing::warn!(abs_s, abs_e, span, "Cannot void old Matroska element span; skipping");
                continue;
            };
            bytes[abs_s..abs_s + size_bytes.len()].copy_from_slice(&size_bytes);
            for b in &mut bytes[abs_s + size_bytes.len()..abs_e] {
                *b = 0;
            }
        } else {
            tracing::warn!(abs_s, abs_e, span, "Matroska element span < 2 bytes; cannot void");
        }
    }
}

/// Updates an EBML container's VINT size field in-place, upgrading it to an 8-byte VINT if needed.
pub(super) fn update_size_vint(
    out: Vec<u8>,
    size_pos: usize,
    body_start: usize,
    new_payload_len: u64,
) -> Vec<u8> {
    let size_len = body_start - size_pos;
    let max_fit = if size_len >= 8 {
        u64::MAX >> 8
    } else {
        (1u64 << (7 * size_len)).saturating_sub(1)
    };
    if (1..=8).contains(&size_len) && new_payload_len < max_fit {
        let mut out = out;
        let marker = if size_len == 8 {
            0x0100_0000_0000_0000u64
        } else {
            1u64 << (7 * size_len)
        };
        let v = (marker | new_payload_len).to_be_bytes();
        out[size_pos..body_start].copy_from_slice(&v[8 - size_len..8]);
        out
    } else {
        let v = (0x0100_0000_0000_0000u64 | new_payload_len).to_be_bytes();
        let mut upgraded = Vec::with_capacity(out.len() + 8);
        upgraded.extend_from_slice(&out[..size_pos]);
        upgraded.extend_from_slice(&v);
        upgraded.extend_from_slice(&out[body_start..]);
        upgraded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vint_roundtrips_and_void_preserves_framing() {
        for id in [0xECu32, 0x45A3, 0x18538067] {
            let enc = encode_vint_id(id);
            assert_eq!(read_vint_id(&enc, 0), Some((id, enc.len())));
        }
        for len in [0u64, 5, 0x7E, 0x7F, 0x3FFE, 0x3FFF, 0x20_0000] {
            let enc = encode_vint_size(len);
            assert_eq!(read_vint_size(&enc, 0), Some((len, enc.len(), false)));
        }

        let elem_a = ebml_elem(0x45A3, b"TITLE");
        let elem_b = ebml_elem(0x4487, b"Song");
        let mut buf = [elem_a.as_slice(), elem_b.as_slice()].concat();
        void_ebml_ranges(&mut buf, &[(0, elem_a.len())]);

        let mut seen = Vec::new();
        iter_children(&buf, |id, body, _, _| seen.push((id, body.to_vec())));
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].0, 0xEC);
        assert_eq!(seen[1], (0x4487, b"Song".to_vec()));
    }
}

