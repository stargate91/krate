use std::fs;
use std::path::Path;

use crate::core::model::{AudioProperties, ChapterInfo, CoverArt, CoverEdit, CoverKind, TagData};
use crate::core::settings::{FieldMappingRule, TagFamily};

fn read_vint_id(b: &[u8], pos: usize) -> Option<(u32, usize)> {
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

fn read_vint_size(b: &[u8], pos: usize) -> Option<(u64, usize, bool)> {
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

fn read_uint_be(b: &[u8]) -> u64 {
    let mut v = 0u64;
    for &byte in b.iter().take(8) {
        v = (v << 8) | (byte as u64);
    }
    v
}

fn read_float_be(b: &[u8]) -> f64 {
    if b.len() == 4 {
        f32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64
    } else if b.len() == 8 {
        f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
    } else {
        tracing::warn!(len = b.len(), "Unexpected EBML float byte width");
        0.0
    }
}

fn encode_vint_id(id: u32) -> Vec<u8> {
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

fn encode_vint_size(len: u64) -> Vec<u8> {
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

fn ebml_elem(id: u32, payload: &[u8]) -> Vec<u8> {
    let id_b = encode_vint_id(id);
    let sz_b = encode_vint_size(payload.len() as u64);
    let mut out = Vec::with_capacity(id_b.len() + sz_b.len() + payload.len());
    out.extend_from_slice(&id_b);
    out.extend_from_slice(&sz_b);
    out.extend_from_slice(payload);
    out
}

fn iter_children(data: &[u8], mut f: impl FnMut(u32, &[u8], usize, usize)) {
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

fn parse_simple_tag(data: &[u8], tags: &mut TagData, rules: &[FieldMappingRule]) {
    let mut name = String::new();
    let mut value = String::new();
    iter_children(data, |id, body, _, _| match id {
        0x45A3 => name = String::from_utf8_lossy(body).trim().to_string(),
        0x4487 => value = String::from_utf8_lossy(body).trim().to_string(),
        _ => {}
    });
    if name.is_empty() || value.is_empty() {
        return;
    }
    if let Some(rule) = rules
        .iter()
        .find(|r| r.tag_family == TagFamily::Matroska && r.source_field.eq_ignore_ascii_case(&name))
    {
        tags.set_any(&rule.target_field, value);
        return;
    }
    match name.to_ascii_uppercase().as_str() {
        "TITLE" => tags.title = value,
        "ARTIST" => tags.artist = value,
        "ALBUM" => tags.album = value,
        "ALBUM_ARTIST" | "ALBUMARTIST" => tags.album_artist = value,
        "COMPOSER" => tags.composer = value,
        "DATE_RELEASED" | "DATE" | "YEAR" => tags.year = value,
        "PART_NUMBER" | "TRACKNUMBER" | "TRACK" => tags.track = value,
        "TOTAL_PARTS" | "TRACKTOTAL" => tags.track_total = value,
        "DISC" | "DISCNUMBER" => tags.disc = value,
        "GENRE" => tags.genre = value,
        "COMMENT" | "DESCRIPTION" => tags.comment = value,
        other => tags.set_any(other, value),
    }
}

pub fn read_matroska_tags(
    path: &Path,
) -> Result<(TagData, Vec<CoverArt>, AudioProperties, Vec<ChapterInfo>), String> {
    read_matroska_tags_with_mappings(path, &[])
}

pub fn read_matroska_tags_with_mappings(
    path: &Path,
    rules: &[FieldMappingRule],
) -> Result<(TagData, Vec<CoverArt>, AudioProperties, Vec<ChapterInfo>), String> {
    let (tags, _count, covers, props, chapters) =
        read_matroska_tags_internal(path, rules, true, true)?;
    Ok((tags, covers, props, chapters))
}

pub(super) type MatroskaScanResult = (TagData, usize, Vec<CoverArt>, AudioProperties, Vec<ChapterInfo>);

pub(super) fn read_matroska_tags_scan(
    path: &Path,
    rules: &[FieldMappingRule],
    parse_covers: bool,
    parse_chapters: bool,
) -> Result<MatroskaScanResult, String> {
    read_matroska_tags_internal(path, rules, parse_covers, parse_chapters)
}

fn read_vint_from_file(f: &mut fs::File, is_size: bool) -> Result<Option<(u64, usize, bool)>, String> {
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

fn read_matroska_tags_internal(
    path: &Path,
    rules: &[FieldMappingRule],
    parse_covers: bool,
    parse_chapters: bool,
) -> Result<MatroskaScanResult, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path).map_err(|e| format!("Failed to read Matroska file: {e}"))?;
    let file_len = f
        .metadata()
        .map_err(|e| format!("Failed to stat Matroska file: {e}"))?
        .len();
    let mut magic = [0u8; 4];
    if file_len < 4 {
        return Err("Not a valid EBML / Matroska file (file too small).".to_string());
    }
    f.read_exact(&mut magic)
        .map_err(|e| format!("Failed reading Matroska EBML header: {e}"))?;
    if magic != [0x1A, 0x45, 0xDF, 0xA3] {
        return Err("Not a valid EBML / Matroska file.".to_string());
    }
    f.seek(SeekFrom::Start(0))
        .map_err(|e| format!("Failed to seek Matroska file: {e}"))?;

    let mut tags = TagData::default();
    let mut covers = Vec::new();
    let mut cover_count = 0usize;
    let mut chapters = Vec::new();
    let mut timecode_scale_ns = 1_000_000u64;
    let mut raw_duration = 0.0f64;

    // Walk top-level EBML elements to locate Segment (0x18538067), skipping EBML header payload.
    let mut seg_range: Option<(u64, u64)> = None;
    let mut pos = 0u64;
    while pos < file_len {
        f.seek(SeekFrom::Start(pos))
            .map_err(|e| format!("Failed seeking Matroska top-level element at {pos}: {e}"))?;
        let Some((id, id_len, _)) = read_vint_from_file(&mut f, false)? else {
            break;
        };
        let Some((sz, sz_len, unknown)) = read_vint_from_file(&mut f, true)? else {
            return Err(format!("Truncated EBML element size at offset {pos}"));
        };
        let body_start = pos + id_len as u64 + sz_len as u64;
        let end = if unknown {
            file_len
        } else {
            body_start.saturating_add(sz).min(file_len)
        };
        if id as u32 == 0x18538067 {
            seg_range = Some((body_start, end));
            break;
        }
        pos = end;
        if unknown {
            break;
        }
    }

    if let Some((seg_body_start, seg_end)) = seg_range {
        let mut spos = seg_body_start;
        while spos < seg_end {
            f.seek(SeekFrom::Start(spos))
                .map_err(|e| format!("Failed seeking Matroska Segment child at {spos}: {e}"))?;
            let Some((sid, id_len, _)) = read_vint_from_file(&mut f, false)? else {
                break;
            };
            let Some((sz, sz_len, unknown)) = read_vint_from_file(&mut f, true)? else {
                return Err(format!("Truncated Matroska Segment child size at offset {spos}"));
            };
            let body_start = spos + id_len as u64 + sz_len as u64;
            let end = if unknown {
                seg_end
            } else {
                body_start.saturating_add(sz).min(seg_end)
            };
            let payload_len = end.saturating_sub(body_start) as usize;
            match sid as u32 {
                0x1549A966 => {
                    let mut sbody = vec![0u8; payload_len];
                    f.read_exact(&mut sbody)
                        .map_err(|e| format!("Failed reading Matroska Segment Info: {e}"))?;
                    iter_children(&sbody, |iid, ibody, _, _| match iid {
                        0x2AD7B1 => {
                            let v = read_uint_be(ibody);
                            if v > 0 {
                                timecode_scale_ns = v;
                            }
                        }
                        0x4489 => raw_duration = read_float_be(ibody),
                        _ => {}
                    });
                }
                0x1254C367 => {
                    let mut sbody = vec![0u8; payload_len];
                    f.read_exact(&mut sbody)
                        .map_err(|e| format!("Failed reading Matroska Tags: {e}"))?;
                    iter_children(&sbody, |tid, tbody, _, _| {
                        if tid == 0x7373 {
                            iter_children(tbody, |ctid, ctbody, _, _| {
                                if ctid == 0x67C8 {
                                    parse_simple_tag(ctbody, &mut tags, rules);
                                }
                            });
                        }
                    });
                }
                0x1941A469 => {
                    let mut sbody = vec![0u8; payload_len];
                    f.read_exact(&mut sbody)
                        .map_err(|e| format!("Failed reading Matroska Attachments: {e}"))?;
                    iter_children(&sbody, |aid, abody, _, _| {
                        if aid == 0x61A7 {
                            let mut fname = String::new();
                            let mut mime = String::new();
                            let mut has_data = false;
                            let mut fdata = Vec::new();
                            iter_children(abody, |fid, fbody, _, _| match fid {
                                0x466E => fname = String::from_utf8_lossy(fbody).to_string(),
                                0x4660 => mime = String::from_utf8_lossy(fbody).to_string(),
                                0x465C => {
                                    has_data = !fbody.is_empty();
                                    if parse_covers {
                                        fdata = fbody.to_vec();
                                    }
                                }
                                _ => {}
                            });
                            if has_data && mime.starts_with("image/") {
                                cover_count += 1;
                                if parse_covers && !fdata.is_empty() {
                                    let kind = if fname.to_ascii_lowercase().contains("back") {
                                        CoverKind::Back
                                    } else {
                                        CoverKind::Front
                                    };
                                    covers.push(CoverArt::from_bytes_typed(kind, mime, fdata));
                                }
                            }
                        }
                    });
                }
                0x1043A770 if parse_chapters => {
                    let mut sbody = vec![0u8; payload_len];
                    f.read_exact(&mut sbody)
                        .map_err(|e| format!("Failed reading Matroska Chapters: {e}"))?;
                    iter_children(&sbody, |eid, ebody, _, _| {
                            if eid == 0x45B9 {
                                iter_children(ebody, |chid, chbody, _, _| {
                                    if chid == 0xB6 {
                                        let mut start_ns = 0u64;
                                        let mut end_ns = None;
                                        let mut title = String::new();
                                        iter_children(chbody, |aid, abody, _, _| match aid {
                                            0x91 => start_ns = read_uint_be(abody),
                                            0x92 => end_ns = Some(read_uint_be(abody)),
                                            0x80 => {
                                                iter_children(abody, |did, dbody, _, _| {
                                                    if did == 0x85 {
                                                        title = String::from_utf8_lossy(dbody)
                                                            .to_string();
                                                    }
                                                });
                                            }
                                            _ => {}
                                        });
                                        chapters.push(ChapterInfo {
                                            title,
                                            start_ms: start_ns / 1_000_000,
                                            end_ms: end_ns.map(|v| v / 1_000_000),
                                        });
                                    }
                                });
                            }
                        });
                }
                _ => {}
            }
            spos = end;
            if unknown {
                break;
            }
        }
    }

    let duration_secs = ((raw_duration * (timecode_scale_ns as f64)) / 1_000_000_000.0)
        .round()
        .max(0.0) as u64;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_uppercase())
        .unwrap_or_else(|| "MKA".to_string());

    let props = AudioProperties {
        duration_secs,
        bitrate_kbps: (duration_secs > 0).then(|| ((file_len * 8) / (duration_secs * 1000)) as u32),
        sample_rate_hz: None,
        channels: None,
        bit_depth: None,
        is_vbr: Some(true),
        channel_mode: None,
        format_name: ext,
    };

    Ok((tags, cover_count, covers, props, chapters))
}

fn build_matroska_tags_elem(tags: &TagData, rules: &[FieldMappingRule]) -> Vec<u8> {
    let mut simple_tags = Vec::new();
    let mut push_st = |name: &str, val: &str| {
        let t = val.trim();
        if !t.is_empty() {
            let mut inner = ebml_elem(0x45A3, name.as_bytes());
            inner.extend_from_slice(&ebml_elem(0x4487, t.as_bytes()));
            simple_tags.extend_from_slice(&ebml_elem(0x67C8, &inner));
        }
    };
    push_st("TITLE", &tags.title);
    push_st("ARTIST", &tags.artist);
    push_st("ALBUM", &tags.album);
    push_st("ALBUM_ARTIST", &tags.album_artist);
    push_st("COMPOSER", &tags.composer);
    push_st("DATE_RELEASED", &tags.year);
    push_st("PART_NUMBER", &tags.track);
    push_st("TOTAL_PARTS", &tags.track_total);
    push_st("DISC", &tags.disc);
    push_st("GENRE", &tags.genre);
    push_st("COMMENT", &tags.comment);
    for (k, vals) in &tags.extra {
        let mapped = rules
            .iter()
            .find(|r| r.tag_family == TagFamily::Matroska && r.target_field.eq_ignore_ascii_case(k))
            .map(|r| r.source_field.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| k.clone());
        for v in vals {
            push_st(&mapped, v);
        }
    }
    let tag_inner = {
        let mut t = ebml_elem(0x63C0, &ebml_elem(0x68CA, &[50])); // Targets: TargetTypeValue 50 (Album/Track)
        t.extend_from_slice(&simple_tags);
        t
    };
    ebml_elem(0x1254C367, &ebml_elem(0x7373, &tag_inner))
}

fn build_matroska_attachments_elem(covers: &[CoverArt]) -> Vec<u8> {
    let mut attached_files = Vec::new();
    for (idx, art) in covers.iter().enumerate() {
        let ext = match art.mime_type.as_str() {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        };
        let fname = if art.pic_type == CoverKind::Back {
            format!("back.{ext}")
        } else if idx == 0 {
            format!("cover.{ext}")
        } else {
            format!("cover_{}.{ext}", idx + 1)
        };
        let mut inner = ebml_elem(0x466E, fname.as_bytes());
        inner.extend_from_slice(&ebml_elem(0x4660, art.mime_type.as_bytes()));
        inner.extend_from_slice(&ebml_elem(0x465C, &art.data));
        inner.extend_from_slice(&ebml_elem(0x46AE, &((idx + 1) as u64).to_be_bytes()));
        attached_files.extend_from_slice(&ebml_elem(0x61A7, &inner));
    }
    ebml_elem(0x1941A469, &attached_files)
}

/// Updates Matroska `Tags` (and `Attachments` if modified) while voiding prior blocks in-place to preserve offsets.
pub fn save_matroska_tags(path: &Path, tags: &TagData, cover_edit: &CoverEdit) -> Result<(), String> {
    save_matroska_tags_with_mappings(path, tags, cover_edit, &[])
}

pub fn save_matroska_tags_with_mappings(
    path: &Path,
    tags: &TagData,
    cover_edit: &CoverEdit,
    rules: &[FieldMappingRule],
) -> Result<(), String> {
    let mut bytes = fs::read(path).map_err(|e| format!("Failed to read Matroska: {e}"))?;
    if bytes.len() < 4 || bytes[0..4] != [0x1A, 0x45, 0xDF, 0xA3] {
        return Err("Not a valid EBML / Matroska file.".to_string());
    }

    let mut seg_info = None;
    iter_children(&bytes, |id, _, start, end| {
        if id == 0x18538067 {
            seg_info = Some((start, end));
        }
    });
    let Some((seg_start, seg_end)) = seg_info else {
        return Err("Missing Matroska Segment.".to_string());
    };
    let Some((_, p_after_id)) = read_vint_id(&bytes, seg_start) else {
        return Err("Invalid Segment ID.".to_string());
    };
    let Some((_, seg_body_start, seg_unknown)) = read_vint_size(&bytes, p_after_id) else {
        return Err("Invalid Segment size.".to_string());
    };

    let replace_attachments = matches!(cover_edit, CoverEdit::Modified(_));
    let mut void_ranges: Vec<(usize, usize)> = Vec::new();
    let seg_body = &bytes[seg_body_start..seg_end];
    iter_children(seg_body, |sid, _, rel_start, rel_end| {
        if sid == 0x1254C367 || (replace_attachments && sid == 0x1941A469) {
            void_ranges.push((seg_body_start + rel_start, seg_body_start + rel_end));
        }
    });

    for (abs_s, abs_e) in void_ranges {
        let span = abs_e - abs_s;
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

    let mut appended = build_matroska_tags_elem(tags, rules);
    if let CoverEdit::Modified(covers) = cover_edit
        && !covers.is_empty()
    {
        appended.extend_from_slice(&build_matroska_attachments_elem(covers));
    }

    // Splice new Tags at end of Segment and update Segment VINT size if finite
    let mut out = Vec::with_capacity(bytes.len() + appended.len());
    out.extend_from_slice(&bytes[..seg_end]);
    out.extend_from_slice(&appended);
    out.extend_from_slice(&bytes[seg_end..]);

    if !seg_unknown {
        let size_len = seg_body_start - p_after_id;
        let new_seg_payload_len = (seg_end - seg_body_start + appended.len()) as u64;
        let max_fit = if size_len >= 8 {
            u64::MAX >> 8
        } else {
            (1u64 << (7 * size_len)).saturating_sub(1)
        };
        if (1..=8).contains(&size_len) && new_seg_payload_len < max_fit {
            let marker = if size_len == 8 {
                0x0100_0000_0000_0000u64
            } else {
                1u64 << (7 * size_len)
            };
            let v = (marker | new_seg_payload_len).to_be_bytes();
            out[p_after_id..seg_body_start].copy_from_slice(&v[8 - size_len..8]);
        } else {
            // Upgrade Segment size VINT to 8-byte VINT (relative Segment payload offsets stay identical)
            let v = (0x0100_0000_0000_0000u64 | new_seg_payload_len).to_be_bytes();
            let mut upgraded = Vec::with_capacity(out.len() + 8);
            upgraded.extend_from_slice(&out[..p_after_id]);
            upgraded.extend_from_slice(&v);
            upgraded.extend_from_slice(&out[seg_body_start..]);
            out = upgraded;
        }
    }

    let tmp_path = path.with_extension("krate_tmp");
    fs::write(&tmp_path, out).map_err(|e| {
        if let Err(rm_err) = fs::remove_file(&tmp_path)
            && rm_err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(tmp = %tmp_path.display(), error = %rm_err, "Failed cleaning up temp Matroska file");
        }
        format!("Failed to write temp Matroska ({}): {e}", tmp_path.display())
    })?;
    fs::rename(&tmp_path, path).map_err(|e| {
        if let Err(rm_err) = fs::remove_file(&tmp_path)
            && rm_err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(tmp = %tmp_path.display(), error = %rm_err, "Failed cleaning up temp Matroska file after rename failure");
        }
        format!("Failed to save Matroska ({}): {e}", path.display())
    })
}

