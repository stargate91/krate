use std::borrow::Cow;
use std::fs;
use std::path::Path;

use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst};
use lofty::tag::{ItemKey, Tag, TagType};

use super::generic::{populate_generic_tag, read_generic_tag_into};
use super::mapping::{
    apply_field_or_extra, extra_to_mp4_fourcc, item_key_to_extra_name, map_source_field,
    mp4_fourcc_to_extra, push_extra_unique,
};
use super::write::SaveOptions;
use crate::core::model::{ChapterInfo, FieldKey, TagData, Track};
use crate::core::settings::{FieldMappingRule, TagFamily};

/// Walks an ISO-BMFF/MP4 box tree (`moov`, `trak`, `mdia`, `minf`, `stbl`, `udta`, `meta`) looking for `target`,
/// returning `(full_box_len, payload_slice)` of the first matching atom.
pub(super) fn find_mp4_atom<'a>(bytes: &'a [u8], target: &[u8; 4]) -> Option<(u64, &'a [u8])> {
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
        if matches!(kind, b"moov" | b"udta" | b"trak" | b"mdia" | b"minf" | b"stbl") {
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

/// Extracts `(width, height)` for the first video track found in an MP4 `moov` box.
pub(super) fn inspect_mp4_video_dimensions(path: &Path) -> Option<(u32, u32)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path).ok()?;
    let file_len = f.metadata().ok()?.len();
    let mut pos = 0u64;
    let mut moov_bytes: Option<Vec<u8>> = None;

    while pos + 8 <= file_len {
        f.seek(SeekFrom::Start(pos)).ok()?;
        let mut hdr = [0u8; 8];
        f.read_exact(&mut hdr).ok()?;
        let sz32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
        let kind = [hdr[4], hdr[5], hdr[6], hdr[7]];
        let (atom_len, hdr_len) = if sz32 == 1 && pos + 16 <= file_len {
            let mut ext = [0u8; 8];
            f.read_exact(&mut ext).ok()?;
            (u64::from_be_bytes(ext), 16u64)
        } else if sz32 == 0 {
            (file_len - pos, 8u64)
        } else if sz32 >= 8 {
            (sz32, 8u64)
        } else {
            return None;
        };
        let end = pos.saturating_add(atom_len).min(file_len);
        if &kind == b"moov" {
            let payload_len = end.saturating_sub(pos + hdr_len).min(4 * 1024 * 1024) as usize;
            let mut buf = vec![0u8; payload_len];
            f.read_exact(&mut buf).ok()?;
            moov_bytes = Some(buf);
            break;
        }
        pos = end;
    }

    let bytes = moov_bytes?;
    let mut offset = 0usize;
    while offset + 8 <= bytes.len() {
        let sz = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        if sz < 8 {
            break;
        }
        let end = offset.saturating_add(sz).min(bytes.len());
        if &bytes[offset + 4..offset + 8] == b"trak" {
            let trak = &bytes[offset + 8..end];
            if let Some((_, hdlr)) = find_mp4_atom(trak, b"hdlr")
                && hdlr.len() >= 12
                && &hdlr[8..12] == b"vide"
                && let Some((_, tkhd)) = find_mp4_atom(trak, b"tkhd")
            {
                let ver = *tkhd.first()?;
                let wh_off = if ver == 1 { 88 } else { 76 };
                if tkhd.len() >= wh_off + 8 {
                    let w = u32::from_be_bytes([
                        tkhd[wh_off],
                        tkhd[wh_off + 1],
                        tkhd[wh_off + 2],
                        tkhd[wh_off + 3],
                    ]) >> 16;
                    let h = u32::from_be_bytes([
                        tkhd[wh_off + 4],
                        tkhd[wh_off + 5],
                        tkhd[wh_off + 6],
                        tkhd[wh_off + 7],
                    ]) >> 16;
                    if w > 0 && h > 0 {
                        return Some((w, h));
                    }
                }
            }
        }
        offset = end;
    }
    None
}

/// Extracts Nero/MP4 `chpl` chapter entries from an MP4/M4A/M4B file by seeking over media boxes (`mdat`).
pub fn extract_mp4_chapters(path: &Path) -> Result<Vec<ChapterInfo>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path)
        .map_err(|e| format!("Failed to open MP4 for chapters ({}): {e}", path.display()))?;
    let file_len = f
        .metadata()
        .map_err(|e| format!("Failed to stat MP4 for chapters ({}): {e}", path.display()))?
        .len();
    let mut pos = 0u64;
    let mut moov_bytes: Option<Vec<u8>> = None;

    while pos + 8 <= file_len {
        f.seek(SeekFrom::Start(pos))
            .map_err(|e| format!("Failed seeking MP4 atom at {pos} ({}): {e}", path.display()))?;
        let mut hdr = [0u8; 8];
        f.read_exact(&mut hdr)
            .map_err(|e| format!("Failed reading MP4 atom header at {pos} ({}): {e}", path.display()))?;
        let sz32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
        let kind = [hdr[4], hdr[5], hdr[6], hdr[7]];
        let (atom_len, hdr_len) = if sz32 == 1 && pos + 16 <= file_len {
            let mut ext = [0u8; 8];
            f.read_exact(&mut ext).map_err(|e| {
                format!("Failed reading extended MP4 atom size at {pos} ({}): {e}", path.display())
            })?;
            (u64::from_be_bytes(ext), 16u64)
        } else if sz32 == 0 {
            (file_len - pos, 8u64)
        } else if sz32 >= 8 {
            (sz32, 8u64)
        } else {
            return Err(format!(
                "Corrupt MP4 atom size {sz32} at offset {pos} ({})",
                path.display()
            ));
        };
        let end = pos.saturating_add(atom_len).min(file_len);
        if &kind == b"moov" {
            let payload_len = end.saturating_sub(pos + hdr_len) as usize;
            let mut buf = vec![0u8; payload_len];
            f.read_exact(&mut buf).map_err(|e| {
                format!("Failed reading MP4 'moov' atom ({}): {e}", path.display())
            })?;
            moov_bytes = Some(buf);
            break;
        }
        pos = end;
    }

    let Some(bytes) = moov_bytes else {
        return Ok(Vec::new());
    };
    let Some((_, chpl)) = find_mp4_atom(&bytes, b"chpl") else {
        return Ok(Vec::new());
    };
    if chpl.len() < 9 {
        tracing::warn!(path = %path.display(), len = chpl.len(), "Truncated MP4 'chpl' atom");
        return Ok(Vec::new());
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
    Ok(out)
}

pub(super) fn read_ilst_into(ilst: &Ilst, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let mut pic_count = 0usize;
    for atom in ilst {
        if matches!(atom.ident(), AtomIdent::Fourcc(f) if f.as_slice() == b"covr") {
            pic_count += atom
                .data()
                .filter(|d| matches!(d, AtomData::Picture(_)))
                .count();
        }
    }
    let generic = if pic_count == 0 {
        Tag::from(ilst.clone())
    } else {
        let mut stripped = Ilst::new();
        for atom in ilst {
            if !matches!(atom.ident(), AtomIdent::Fourcc(f) if f.as_slice() == b"covr") {
                stripped.insert(atom.clone());
            }
        }
        Tag::from(stripped)
    };
    read_generic_tag_into(&generic, Some(TagFamily::Mp4), rules, tags);

    for atom in ilst {
        let vals: Vec<String> = atom
            .data()
            .filter_map(|d| match d {
                AtomData::UTF8(s) | AtomData::UTF16(s) => {
                    let t = s.trim();
                    (!t.is_empty()).then(|| t.to_string())
                }
                AtomData::SignedInteger(v) => Some(v.to_string()),
                AtomData::UnsignedInteger(v) => Some(v.to_string()),
                AtomData::Bool(b) => Some(if *b { "1" } else { "0" }.to_string()),
                _ => None,
            })
            .collect();
        if vals.is_empty() {
            continue;
        }
        match atom.ident() {
            AtomIdent::Freeform { mean, name } => {
                let name_str = name.as_ref();
                let full = format!("----:{mean}:{name_str}");
                let has_rule = rules.iter().any(|r| {
                    r.tag_family == TagFamily::Mp4
                        && (r.source_field.eq_ignore_ascii_case(name_str)
                            || r.source_field.eq_ignore_ascii_case(&full))
                });
                let mapped = if rules.iter().any(|r| {
                    r.tag_family == TagFamily::Mp4 && r.source_field.eq_ignore_ascii_case(&full)
                }) {
                    map_source_field(TagFamily::Mp4, &full, rules)
                } else {
                    map_source_field(TagFamily::Mp4, name_str, rules)
                };
                if has_rule {
                    apply_field_or_extra(tags, &mapped, vals);
                    continue;
                }
                let known = ItemKey::from_key(TagType::Mp4Ilst, &full)
                    .and_then(item_key_to_extra_name)
                    .or_else(|| {
                        ItemKey::from_key(TagType::Mp4Ilst, name_str)
                            .and_then(item_key_to_extra_name)
                    });
                if known.is_none() && FieldKey::from_name(name_str).is_none() {
                    for v in vals {
                        push_extra_unique(tags, &mapped, &v);
                    }
                }
            }
            AtomIdent::Fourcc(fourcc) => {
                if let Ok(code) = std::str::from_utf8(fourcc.as_slice()) {
                    if let Some(rule) = rules.iter().find(|r| {
                        r.tag_family == TagFamily::Mp4 && r.source_field.eq_ignore_ascii_case(code)
                    }) {
                        apply_field_or_extra(tags, &rule.target_field.to_ascii_uppercase(), vals);
                    } else if let Some(extra_key) = mp4_fourcc_to_extra(code) {
                        for v in vals {
                            push_extra_unique(tags, extra_key, &v);
                        }
                    }
                } else {
                    tracing::debug!(fourcc = ?fourcc.as_slice(), "Skipping non-UTF-8 MP4 FourCC atom");
                }
            }
        }
    }

    pic_count
}

pub(super) fn build_updated_ilst(
    existing: Option<Ilst>,
    track: &Track,
    opts: &SaveOptions,
) -> Result<Ilst, String> {
    let mut tag = existing.map(Tag::from).unwrap_or_else(|| Tag::new(TagType::Mp4Ilst));
    let custom =
        populate_generic_tag(&mut tag, track, Some(TagFamily::Mp4), &opts.field_mappings, true)?;
    let mut ilst = Ilst::from(tag);

    for (raw_key, vals) in custom {
        let key_name = raw_key.trim();
        if key_name.is_empty() {
            continue;
        }
        if let Some((fourcc, is_bool)) = extra_to_mp4_fourcc(key_name) {
            let ident = AtomIdent::Fourcc(fourcc);
            let _ = ilst.remove(&ident);
            if let Some(first) = vals.iter().map(|s| s.trim()).find(|s| !s.is_empty()) {
                let data = if is_bool {
                    let b = first == "1"
                        || first.eq_ignore_ascii_case("true")
                        || first.eq_ignore_ascii_case("yes");
                    AtomData::Bool(b)
                } else if let Ok(n) = first.parse::<u32>() {
                    AtomData::UnsignedInteger(n)
                } else {
                    tracing::warn!(key = %key_name, value = %first, "MP4 numeric FourCC field has non-integer value; writing as UTF-8");
                    AtomData::UTF8(first.to_string())
                };
                ilst.insert(Atom::new(ident, data));
            }
            continue;
        }
        let ident = AtomIdent::Freeform {
            mean: Cow::Borrowed("com.apple.iTunes"),
            name: Cow::Owned(key_name.to_ascii_uppercase()),
        };
        let _ = ilst.remove(&ident);
        for val in vals {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                ilst.insert(Atom::new(
                    ident.clone(),
                    AtomData::UTF8(trimmed.to_string()),
                ));
            }
        }
    }

    Ok(ilst)
}

