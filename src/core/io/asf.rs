use std::fs;
use std::path::Path;

use crate::core::model::{AudioProperties, CoverArt, CoverEdit, CoverKind, TagData};
use crate::core::settings::{FieldMappingRule, TagFamily};

const GUID_HEADER: [u8; 16] = [
    0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C,
];
const GUID_FILE_PROPS: [u8; 16] = [
    0xA1, 0xDC, 0xAB, 0x8C, 0x47, 0xA9, 0xCF, 0x11, 0x8E, 0xE4, 0x00, 0xC0, 0x0C, 0x20, 0x53, 0x65,
];
const GUID_CONTENT_DESC: [u8; 16] = [
    0x33, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C,
];
const GUID_EXT_CONTENT_DESC: [u8; 16] = [
    0x40, 0xA4, 0xD0, 0xD2, 0x07, 0xE3, 0xD2, 0x11, 0x97, 0xF0, 0x00, 0xA0, 0xC9, 0x5E, 0xA8, 0x50,
];

fn read_u16_le(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

fn read_u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn read_u64_le(b: &[u8]) -> u64 {
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

fn decode_utf16_le(bytes: &[u8]) -> String {
    let u16s: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let s = String::from_utf16_lossy(&u16s);
    s.trim_end_matches('\0').to_string()
}

fn encode_utf16_le_nul(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity((s.len() + 1) * 2);
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out.extend_from_slice(&[0, 0]);
    out
}

fn parse_wm_picture(data: &[u8]) -> Option<CoverArt> {
    if data.len() < 6 {
        return None;
    }
    let pic_type_byte = data[0];
    let pic_len = read_u32_le(&data[1..5]) as usize;
    let mut pos = 5usize;
    let mut read_z_utf16 = || -> String {
        let start = pos;
        while pos + 1 < data.len() {
            if data[pos] == 0 && data[pos + 1] == 0 {
                let s = decode_utf16_le(&data[start..pos]);
                pos += 2;
                return s;
            }
            pos += 2;
        }
        String::new()
    };
    let mime = read_z_utf16();
    let desc = read_z_utf16();
    let end = pos.saturating_add(pic_len).min(data.len());
    if pos >= end {
        return None;
    }
    let kind = match pic_type_byte {
        3 => CoverKind::Front,
        4 => CoverKind::Back,
        5 => CoverKind::Leaflet,
        6 => CoverKind::Media,
        _ => CoverKind::Other,
    };
    Some(CoverArt::from_bytes_full(
        kind,
        if mime.is_empty() { "image/jpeg" } else { &mime },
        desc,
        data[pos..end].to_vec(),
    ))
}

fn build_wm_picture(art: &CoverArt) -> Vec<u8> {
    let pt: u8 = match art.pic_type {
        CoverKind::Front => 3,
        CoverKind::Back => 4,
        CoverKind::Leaflet => 5,
        CoverKind::Media => 6,
        _ => 0,
    };
    let mut out = Vec::new();
    out.push(pt);
    out.extend_from_slice(&(art.data.len() as u32).to_le_bytes());
    out.extend_from_slice(&encode_utf16_le_nul(&art.mime_type));
    out.extend_from_slice(&encode_utf16_le_nul(&art.description));
    out.extend_from_slice(&art.data);
    out
}

pub fn read_asf_tags(path: &Path) -> Result<(TagData, Vec<CoverArt>, AudioProperties), String> {
    read_asf_tags_with_mappings(path, &[])
}

pub fn read_asf_tags_with_mappings(
    path: &Path,
    rules: &[FieldMappingRule],
) -> Result<(TagData, Vec<CoverArt>, AudioProperties), String> {
    let (tags, _count, covers, props) = read_asf_tags_internal(path, rules, true)?;
    Ok((tags, covers, props))
}

pub(super) fn read_asf_tags_scan(
    path: &Path,
    rules: &[FieldMappingRule],
    parse_covers: bool,
) -> Result<(TagData, usize, Vec<CoverArt>, AudioProperties), String> {
    read_asf_tags_internal(path, rules, parse_covers)
}

fn read_asf_tags_internal(
    path: &Path,
    rules: &[FieldMappingRule],
    parse_covers: bool,
) -> Result<(TagData, usize, Vec<CoverArt>, AudioProperties), String> {
    use std::io::Read;
    let mut f = fs::File::open(path).map_err(|e| {
        tracing::warn!(path = %path.display(), error = %e, "Failed to open ASF/WMA file");
        format!("Failed to read ASF/WMA: {e}")
    })?;
    let file_len = f
        .metadata()
        .map_err(|e| {
            tracing::warn!(path = %path.display(), error = %e, "Failed to stat ASF/WMA file");
            format!("Failed to stat ASF/WMA: {e}")
        })?
        .len() as usize;
    let mut prefix = [0u8; 30];
    if file_len < 30 {
        return Err("Not a valid ASF/WMA header (file too small).".to_string());
    }
    f.read_exact(&mut prefix).map_err(|e| {
        tracing::warn!(path = %path.display(), error = %e, "Failed to read ASF/WMA header prefix");
        format!("Failed to read ASF/WMA header: {e}")
    })?;
    if prefix[0..16] != GUID_HEADER {
        return Err("Not a valid ASF/WMA header.".to_string());
    }
    let header_size = (read_u64_le(&prefix[16..24]) as usize).min(file_len);
    let num_objs = read_u32_le(&prefix[24..28]) as usize;
    let rem_len = header_size.saturating_sub(30);
    let mut header_body = vec![0u8; rem_len];
    f.read_exact(&mut header_body)
        .map_err(|e| format!("Failed to read ASF/WMA header: {e}"))?;

    let mut tags = TagData::default();
    let mut covers = Vec::new();
    let mut cover_count = 0usize;
    let mut props = AudioProperties {
        format_name: "WMA".to_string(),
        ..Default::default()
    };

    let mut pos = 0usize;
    for obj_idx in 0..num_objs {
        if pos + 24 > header_body.len() {
            tracing::warn!(path = %path.display(), obj_idx, pos, len = header_body.len(), "Truncated ASF header object list");
            break;
        }
        let guid = &header_body[pos..pos + 16];
        let obj_size = read_u64_le(&header_body[pos + 16..pos + 24]) as usize;
        if obj_size < 24 || pos + obj_size > header_body.len() {
            tracing::warn!(path = %path.display(), obj_idx, pos, obj_size, len = header_body.len(), "Corrupt ASF header object bounds");
            break;
        }
        let body = &header_body[pos + 24..pos + obj_size];

        if guid == GUID_FILE_PROPS && body.len() >= 80 {
            let play_100ns = read_u64_le(&body[40..48]);
            let preroll_ms = read_u64_le(&body[56..64]);
            let total_ms = (play_100ns / 10_000).saturating_sub(preroll_ms);
            props.duration_secs = total_ms / 1000;
            let max_bps = read_u32_le(&body[76..80]);
            if max_bps > 0 {
                props.bitrate_kbps = Some(max_bps / 1000);
            }
        } else if guid == GUID_CONTENT_DESC && body.len() >= 10 {
            let l_title = read_u16_le(&body[0..2]) as usize;
            let l_author = read_u16_le(&body[2..4]) as usize;
            let l_copy = read_u16_le(&body[4..6]) as usize;
            let l_desc = read_u16_le(&body[6..8]) as usize;
            let l_rating = read_u16_le(&body[8..10]) as usize;
            let mut off = 10usize;
            let mut take_str = |len: usize| -> String {
                let end = off.saturating_add(len).min(body.len());
                let s = decode_utf16_le(&body[off..end]);
                off = end;
                s
            };
            let title = take_str(l_title);
            let artist = take_str(l_author);
            let copy = take_str(l_copy);
            let desc = take_str(l_desc);
            let rating = take_str(l_rating);
            if !title.is_empty() {
                tags.title = title;
            }
            if !artist.is_empty() {
                tags.artist = artist;
            }
            if !desc.is_empty() {
                tags.comment = desc;
            }
            if !copy.is_empty() {
                tags.set_any("COPYRIGHT", copy);
            }
            if !rating.is_empty() {
                tags.set_any("RATING", rating);
            }
        } else if guid == GUID_EXT_CONTENT_DESC && body.len() >= 2 {
            let count = read_u16_le(&body[0..2]) as usize;
            let mut off = 2usize;
            for attr_idx in 0..count {
                if off + 2 > body.len() {
                    tracing::warn!(path = %path.display(), attr_idx, off, len = body.len(), "Truncated ASF extended content descriptor");
                    break;
                }
                let name_len = read_u16_le(&body[off..off + 2]) as usize;
                off += 2;
                if off + name_len + 4 > body.len() {
                    tracing::warn!(path = %path.display(), attr_idx, off, name_len, len = body.len(), "Truncated ASF attribute name/header");
                    break;
                }
                let name = decode_utf16_le(&body[off..off + name_len]);
                off += name_len;
                let dtype = read_u16_le(&body[off..off + 2]);
                let vlen = read_u16_le(&body[off + 2..off + 4]) as usize;
                off += 4;
                if off + vlen > body.len() {
                    tracing::warn!(path = %path.display(), attr = %name, vlen, len = body.len(), "Truncated ASF attribute payload");
                    break;
                }
                let vbytes = &body[off..off + vlen];
                off += vlen;

                if name.eq_ignore_ascii_case("WM/Picture") {
                    if parse_covers {
                        if let Some(art) = parse_wm_picture(vbytes) {
                            cover_count += 1;
                            covers.push(art);
                        } else {
                            tracing::warn!(path = %path.display(), bytes = vbytes.len(), "Skipping malformed ASF WM/Picture attribute");
                        }
                    } else if vbytes.len() >= 6 {
                        cover_count += 1;
                    }
                    continue;
                }

                let val = match dtype {
                    0 => decode_utf16_le(vbytes),
                    3 if vbytes.len() >= 4 => read_u32_le(vbytes).to_string(),
                    2 if vbytes.len() >= 4 => (read_u32_le(vbytes) != 0).to_string(),
                    _ => {
                        tracing::debug!(path = %path.display(), attr = %name, dtype, "Skipping non-text ASF attribute");
                        continue;
                    }
                };
                if val.is_empty() {
                    continue;
                }
                if let Some(rule) = rules
                    .iter()
                    .find(|r| r.tag_family == TagFamily::Asf && r.source_field.eq_ignore_ascii_case(&name))
                {
                    tags.set_any(&rule.target_field, val);
                    continue;
                }
                match name.as_str() {
                    "WM/AlbumTitle" => tags.album = val,
                    "WM/AlbumArtist" => tags.album_artist = val,
                    "WM/Year" => tags.year = val,
                    "WM/TrackNumber" => tags.track = val,
                    "WM/Track" => {
                        if tags.track.is_empty() {
                            if let Ok(n) = val.parse::<u32>() {
                                tags.track = (n + 1).to_string();
                            } else {
                                tracing::warn!(path = %path.display(), raw = %val, "Invalid numeric WM/Track value in ASF");
                                tags.track = val;
                            }
                        }
                    }
                    "WM/PartOfSet" => {
                        if let Some((d, tot)) = val.split_once('/') {
                            tags.disc = d.trim().to_string();
                            tags.disc_total = tot.trim().to_string();
                        } else {
                            tags.disc = val;
                        }
                    }
                    "WM/Genre" => tags.genre = val,
                    "WM/Composer" => tags.composer = val,
                    "WM/Publisher" => tags.set_any("PUBLISHER", val),
                    "WM/Lyrics" => tags.set_any("LYRICS", val),
                    "WM/ISRC" => tags.set_any("ISRC", val),
                    "WM/BeatsPerMinute" => tags.set_any("BPM", val),
                    other => {
                        let clean = other.strip_prefix("WM/").unwrap_or(other);
                        tags.set_any(clean, val);
                    }
                }
            }
        }
        pos += obj_size;
    }

    Ok((tags, cover_count, covers, props))
}

fn build_content_desc_object(tags: &TagData) -> Vec<u8> {
    let title = if tags.title.is_empty() { Vec::new() } else { encode_utf16_le_nul(&tags.title) };
    let artist = if tags.artist.is_empty() { Vec::new() } else { encode_utf16_le_nul(&tags.artist) };
    let copy = tags.get_any("COPYRIGHT");
    let copy_b = if copy.is_empty() { Vec::new() } else { encode_utf16_le_nul(&copy) };
    let desc_b = if tags.comment.is_empty() { Vec::new() } else { encode_utf16_le_nul(&tags.comment) };
    let rating = tags.get_any("RATING");
    let rating_b = if rating.is_empty() { Vec::new() } else { encode_utf16_le_nul(&rating) };

    let total_len = 24 + 10 + title.len() + artist.len() + copy_b.len() + desc_b.len() + rating_b.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&GUID_CONTENT_DESC);
    out.extend_from_slice(&(total_len as u64).to_le_bytes());
    out.extend_from_slice(&(title.len() as u16).to_le_bytes());
    out.extend_from_slice(&(artist.len() as u16).to_le_bytes());
    out.extend_from_slice(&(copy_b.len() as u16).to_le_bytes());
    out.extend_from_slice(&(desc_b.len() as u16).to_le_bytes());
    out.extend_from_slice(&(rating_b.len() as u16).to_le_bytes());
    out.extend_from_slice(&title);
    out.extend_from_slice(&artist);
    out.extend_from_slice(&copy_b);
    out.extend_from_slice(&desc_b);
    out.extend_from_slice(&rating_b);
    out
}

fn build_ext_content_desc_object(
    tags: &TagData,
    covers: &[CoverArt],
    rules: &[FieldMappingRule],
) -> Vec<u8> {
    let mut items: Vec<(String, u16, Vec<u8>)> = Vec::new();
    let mut push_str = |wm_name: &str, val: &str| {
        let t = val.trim();
        if !t.is_empty() {
            items.push((wm_name.to_string(), 0, encode_utf16_le_nul(t)));
        }
    };
    push_str("WM/AlbumTitle", &tags.album);
    push_str("WM/AlbumArtist", &tags.album_artist);
    push_str("WM/Year", &tags.year);
    push_str("WM/TrackNumber", &tags.track);
    if !tags.disc.is_empty() {
        let pos = if tags.disc_total.is_empty() {
            tags.disc.clone()
        } else {
            format!("{}/{}", tags.disc, tags.disc_total)
        };
        push_str("WM/PartOfSet", &pos);
    }
    push_str("WM/Genre", &tags.genre);
    push_str("WM/Composer", &tags.composer);

    for (k, vals) in &tags.extra {
        if matches!(k.as_str(), "COPYRIGHT" | "RATING") {
            continue;
        }
        let mapped_name = rules
            .iter()
            .find(|r| r.tag_family == TagFamily::Asf && r.target_field.eq_ignore_ascii_case(k))
            .map(|r| r.source_field.trim().to_string())
            .filter(|s| !s.is_empty());
        let wm_name = mapped_name.unwrap_or_else(|| match k.as_str() {
            "PUBLISHER" => "WM/Publisher".to_string(),
            "LYRICS" | "UNSYNCEDLYRICS" => "WM/Lyrics".to_string(),
            "ISRC" => "WM/ISRC".to_string(),
            "BPM" => "WM/BeatsPerMinute".to_string(),
            other => {
                if other.starts_with("WM/") {
                    other.to_string()
                } else {
                    format!("WM/{other}")
                }
            }
        });
        for v in vals {
            push_str(&wm_name, v);
        }
    }
    for art in covers {
        items.push(("WM/Picture".to_string(), 1, build_wm_picture(art)));
    }

    let mut body = Vec::new();
    body.extend_from_slice(&(items.len() as u16).to_le_bytes());
    for (name, dtype, vbytes) in items {
        let nb = encode_utf16_le_nul(&name);
        body.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        body.extend_from_slice(&nb);
        body.extend_from_slice(&dtype.to_le_bytes());
        body.extend_from_slice(&(vbytes.len() as u16).to_le_bytes());
        body.extend_from_slice(&vbytes);
    }

    let total_len = 24 + body.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&GUID_EXT_CONTENT_DESC);
    out.extend_from_slice(&(total_len as u64).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

pub fn save_asf_tags(path: &Path, tags: &TagData, cover_edit: &CoverEdit) -> Result<(), String> {
    save_asf_tags_with_mappings(path, tags, cover_edit, &[])
}

pub fn save_asf_tags_with_mappings(
    path: &Path,
    tags: &TagData,
    cover_edit: &CoverEdit,
    rules: &[FieldMappingRule],
) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read ASF/WMA: {e}"))?;
    if bytes.len() < 30 || bytes[0..16] != GUID_HEADER {
        return Err("Not a valid ASF/WMA header.".to_string());
    }
    let old_header_size = (read_u64_le(&bytes[16..24]) as usize).min(bytes.len());
    let old_num_objs = read_u32_le(&bytes[24..28]) as usize;

    let covers = match cover_edit {
        CoverEdit::Modified(list) => list.clone(),
        CoverEdit::Unchanged { cover_count: 0 } => Vec::new(),
        CoverEdit::Unchanged { .. } => read_asf_tags(path).map(|(_, c, _)| c)?,
    };

    let mut kept_children = Vec::new();
    let mut kept_count = 0u32;
    let mut pos = 30usize;
    for obj_idx in 0..old_num_objs {
        if pos + 24 > old_header_size {
            return Err(format!(
                "Corrupt ASF header while saving ({}): object {obj_idx} header out of bounds",
                path.display()
            ));
        }
        let guid = &bytes[pos..pos + 16];
        let obj_size = read_u64_le(&bytes[pos + 16..pos + 24]) as usize;
        if obj_size < 24 || pos + obj_size > old_header_size {
            return Err(format!(
                "Corrupt ASF header while saving ({}): object {obj_idx} size {obj_size} out of bounds",
                path.display()
            ));
        }
        if guid != GUID_CONTENT_DESC && guid != GUID_EXT_CONTENT_DESC {
            kept_children.extend_from_slice(&bytes[pos..pos + obj_size]);
            kept_count += 1;
        }
        pos += obj_size;
    }

    let cdesc = build_content_desc_object(tags);
    let ecdesc = build_ext_content_desc_object(tags, &covers, rules);
    let new_header_size = 30 + kept_children.len() + cdesc.len() + ecdesc.len();

    let mut out = Vec::with_capacity(new_header_size + (bytes.len() - old_header_size));
    out.extend_from_slice(&GUID_HEADER);
    out.extend_from_slice(&(new_header_size as u64).to_le_bytes());
    out.extend_from_slice(&(kept_count + 2).to_le_bytes());
    out.extend_from_slice(&bytes[28..30]);
    out.extend_from_slice(&kept_children);
    out.extend_from_slice(&cdesc);
    out.extend_from_slice(&ecdesc);
    out.extend_from_slice(&bytes[old_header_size..]);

    let tmp_path = path.with_extension("krate_tmp");
    fs::write(&tmp_path, out).map_err(|e| {
        if let Err(rm_err) = fs::remove_file(&tmp_path)
            && rm_err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(tmp = %tmp_path.display(), error = %rm_err, "Failed cleaning up temp ASF file");
        }
        format!("Failed to write temp ASF/WMA ({}): {e}", tmp_path.display())
    })?;
    fs::rename(&tmp_path, path).map_err(|e| {
        if let Err(rm_err) = fs::remove_file(&tmp_path)
            && rm_err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(tmp = %tmp_path.display(), error = %rm_err, "Failed cleaning up temp ASF file after rename failure");
        }
        format!("Failed to save ASF/WMA ({}): {e}", path.display())
    })
}

