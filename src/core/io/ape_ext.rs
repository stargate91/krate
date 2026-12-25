use std::fs;
use std::io::Write;
use std::path::Path;

use lofty::file::AudioFile;

use crate::core::io::{build_id3v1_slice, read_id3v1_slice};
use crate::core::model::{AudioProperties, CoverArt, CoverEdit, CoverKind, TagData};
use crate::core::settings::{FieldMappingRule, TagConfig, TagFamily};

pub fn is_ape_ext_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "tak" | "tta" | "ofr" | "ofs"
            )
        })
        .unwrap_or(false)
}

fn format_name_for_ext(path: &Path) -> String {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("tak") => "TAK".to_string(),
        Some("tta") => "TTA".to_string(),
        Some("ofr" | "ofs") => "OptimFROG".to_string(),
        _ => "Audio".to_string(),
    }
}

struct EnvelopeSlices {
    id3v2_len: usize,
    audio_end: usize,
    has_id3v1: bool,
    ape_start: Option<usize>,
    ape_end: usize,
}

fn locate_envelope(bytes: &[u8]) -> EnvelopeSlices {
    let id3v2_len = crate::core::io::id3v2_header_len(bytes);

    let mut end = bytes.len();
    let has_id3v1 = end >= id3v2_len + 128 && &bytes[end - 128..end - 125] == b"TAG";
    if has_id3v1 {
        end -= 128;
    }

    let mut ape_start = None;
    let ape_end = end;
    if end >= id3v2_len + 32 && &bytes[end - 32..end - 24] == b"APETAGEX" {
        let foot = &bytes[end - 32..end];
        let tag_size = u32::from_le_bytes([foot[12], foot[13], foot[14], foot[15]]) as usize;
        let flags = u32::from_le_bytes([foot[20], foot[21], foot[22], foot[23]]);
        let has_header = (flags & (1 << 31)) != 0;
        let total = tag_size.saturating_add(if has_header { 32 } else { 0 });
        if total >= 32 && end >= id3v2_len + total {
            ape_start = Some(end - total);
            end -= total;
        } else {
            tracing::warn!(total, end, id3v2_len, "Ignoring corrupt APETAGEX footer with invalid bounds");
        }
    }

    EnvelopeSlices {
        id3v2_len,
        audio_end: end,
        has_id3v1,
        ape_start,
        ape_end,
    }
}

fn parse_ape_items(
    ape_bytes: &[u8],
    rules: &[FieldMappingRule],
    tags: &mut TagData,
    covers: &mut Vec<CoverArt>,
    parse_covers: bool,
) -> usize {
    if ape_bytes.len() < 32 {
        tracing::warn!(len = ape_bytes.len(), "APEv2 tag buffer shorter than 32-byte footer");
        return 0;
    }
    let foot = &ape_bytes[ape_bytes.len() - 32..];
    if &foot[0..8] != b"APETAGEX" {
        tracing::warn!("APEv2 tag buffer missing APETAGEX footer marker");
        return 0;
    }
    let flags = u32::from_le_bytes([foot[20], foot[21], foot[22], foot[23]]);
    let has_header = (flags & (1 << 31)) != 0;
    let item_count = u32::from_le_bytes([foot[16], foot[17], foot[18], foot[19]]) as usize;
    let items_start = if has_header { 32 } else { 0 };
    let items_end = ape_bytes.len() - 32;
    if items_start > items_end {
        tracing::warn!(items_start, items_end, "Corrupt APEv2 header/footer offsets");
        return 0;
    }

    let mut cover_count = 0usize;
    let mut pos = items_start;
    for item_idx in 0..item_count {
        if pos + 8 > items_end {
            tracing::warn!(item_idx, pos, items_end, "Truncated APEv2 item header");
            break;
        }
        let val_len = u32::from_le_bytes([
            ape_bytes[pos],
            ape_bytes[pos + 1],
            ape_bytes[pos + 2],
            ape_bytes[pos + 3],
        ]) as usize;
        let item_flags = u32::from_le_bytes([
            ape_bytes[pos + 4],
            ape_bytes[pos + 5],
            ape_bytes[pos + 6],
            ape_bytes[pos + 7],
        ]);
        pos += 8;
        let Some(nul_rel) = ape_bytes[pos..items_end].iter().position(|&b| b == 0) else {
            tracing::warn!(item_idx, pos, items_end, "Unterminated APEv2 item key");
            break;
        };
        let key_bytes = &ape_bytes[pos..pos + nul_rel];
        let key = match std::str::from_utf8(key_bytes) {
            Ok(k) => k.trim().to_string(),
            Err(e) => {
                tracing::warn!(item_idx, error = %e, "Non-UTF-8 APEv2 item key");
                String::from_utf8_lossy(key_bytes).trim().to_string()
            }
        };
        pos += nul_rel + 1;
        if pos + val_len > items_end {
            tracing::warn!(item_idx, key = %key, val_len, pos, items_end, "Truncated APEv2 item value");
            break;
        }
        let val_slice = &ape_bytes[pos..pos + val_len];
        pos += val_len;

        let is_binary = ((item_flags >> 1) & 0x03) == 1;
        if key.to_ascii_lowercase().starts_with("cover art") {
            if let Some(nul_pos) = val_slice.iter().position(|&b| b == 0) {
                let img_slice = &val_slice[nul_pos + 1..];
                if !img_slice.is_empty() {
                    cover_count += 1;
                    if parse_covers {
                        let fname = String::from_utf8_lossy(&val_slice[..nul_pos]).to_string();
                        let img_bytes = img_slice.to_vec();
                        let mime = match image::guess_format(&img_bytes) {
                            Ok(image::ImageFormat::Png) => "image/png",
                            Ok(image::ImageFormat::WebP) => "image/webp",
                            Ok(image::ImageFormat::Gif) => "image/gif",
                            Ok(image::ImageFormat::Bmp) => "image/bmp",
                            Ok(image::ImageFormat::Jpeg) => "image/jpeg",
                            Ok(other) => {
                                tracing::warn!(key = %key, format = ?other, "Unsupported APEv2 cover image format; labeling image/jpeg");
                                "image/jpeg"
                            }
                            Err(e) => {
                                tracing::warn!(key = %key, error = %e, "Failed to sniff APEv2 cover image format; labeling image/jpeg");
                                "image/jpeg"
                            }
                        };
                        let kind = if key.to_ascii_lowercase().contains("back")
                            || fname.to_ascii_lowercase().contains("back")
                        {
                            CoverKind::Back
                        } else {
                            CoverKind::Front
                        };
                        covers.push(CoverArt::from_bytes_typed(kind, mime, img_bytes));
                    }
                } else {
                    tracing::warn!(key = %key, "Empty APEv2 cover art payload");
                }
            } else {
                tracing::warn!(key = %key, "Malformed APEv2 cover art item missing NUL separator");
            }
            continue;
        }
        if is_binary {
            tracing::debug!(key = %key, len = val_slice.len(), "Skipping non-cover binary APEv2 item");
            continue;
        }

        let raw_text = match std::str::from_utf8(val_slice) {
            Ok(s) => std::borrow::Cow::Borrowed(s),
            Err(e) => {
                tracing::warn!(key = %key, error = %e, "Non-UTF-8 APEv2 item value");
                String::from_utf8_lossy(val_slice)
            }
        };
        let vals: Vec<String> = raw_text
            .split('\0')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if vals.is_empty() {
            continue;
        }
        let mapped = if let Some(rule) = rules
            .iter()
            .find(|r| r.tag_family == TagFamily::Ape && r.source_field.eq_ignore_ascii_case(&key))
        {
            rule.target_field.trim().to_ascii_uppercase()
        } else {
            key.to_ascii_uppercase()
        };
        let joined = vals.join(r"\\");
        match mapped.as_str() {
            "TITLE" => tags.title = joined,
            "ARTIST" => tags.artist = joined,
            "ALBUM" => tags.album = joined,
            "ALBUM ARTIST" | "ALBUMARTIST" => tags.album_artist = joined,
            "COMPOSER" => tags.composer = joined,
            "YEAR" | "DATE" => tags.year = joined,
            "TRACK" => {
                if let Some((t, tot)) = joined.split_once('/') {
                    tags.track = t.trim().to_string();
                    tags.track_total = tot.trim().to_string();
                } else {
                    tags.track = joined;
                }
            }
            "DISC" => {
                if let Some((d, tot)) = joined.split_once('/') {
                    tags.disc = d.trim().to_string();
                    tags.disc_total = tot.trim().to_string();
                } else {
                    tags.disc = joined;
                }
            }
            "GENRE" => tags.genre = joined,
            "COMMENT" => tags.comment = joined,
            other => tags.set_any(other, joined),
        }
    }
    cover_count
}

fn build_ape_tag_bytes(tags: &TagData, covers: &[CoverArt], rules: &[FieldMappingRule]) -> Vec<u8> {
    let mut items: Vec<(String, u32, Vec<u8>)> = Vec::new();
    let mut push_txt = |canon: &str, val: &str| {
        let t = val.trim();
        if t.is_empty() {
            return;
        }
        let key = rules
            .iter()
            .find(|r| r.tag_family == TagFamily::Ape && r.target_field.eq_ignore_ascii_case(canon))
            .map(|r| r.source_field.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| canon.to_string());
        let joined_nul = t
            .split(r"\\")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\0");
        if !joined_nul.is_empty() {
            items.push((key, 0, joined_nul.into_bytes()));
        }
    };

    push_txt("Title", &tags.title);
    push_txt("Artist", &tags.artist);
    push_txt("Album", &tags.album);
    push_txt("Album Artist", &tags.album_artist);
    push_txt("Composer", &tags.composer);
    push_txt("Year", &tags.year);
    if !tags.track.trim().is_empty() {
        let v = if tags.track_total.trim().is_empty() {
            tags.track.trim().to_string()
        } else {
            format!("{}/{}", tags.track.trim(), tags.track_total.trim())
        };
        push_txt("Track", &v);
    }
    if !tags.disc.trim().is_empty() {
        let v = if tags.disc_total.trim().is_empty() {
            tags.disc.trim().to_string()
        } else {
            format!("{}/{}", tags.disc.trim(), tags.disc_total.trim())
        };
        push_txt("Disc", &v);
    }
    push_txt("Genre", &tags.genre);
    push_txt("Comment", &tags.comment);
    for (k, vals) in &tags.extra {
        if !vals.is_empty() {
            push_txt(k, &vals.join(r"\\"));
        }
    }
    for (idx, art) in covers.iter().enumerate() {
        let ext = match art.mime_type.as_str() {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        };
        let key = if art.pic_type == CoverKind::Back {
            "Cover Art (Back)".to_string()
        } else if idx == 0 {
            "Cover Art (Front)".to_string()
        } else {
            format!("Cover Art ({})", idx + 1)
        };
        let fname = format!("cover_{}.{ext}", idx + 1);
        let mut payload = fname.into_bytes();
        payload.push(0);
        payload.extend_from_slice(&art.data);
        items.push((key, 1 << 1, payload));
    }

    if items.is_empty() {
        return Vec::new();
    }

    let mut body = Vec::new();
    for (key, flags, val) in &items {
        body.extend_from_slice(&(val.len() as u32).to_le_bytes());
        body.extend_from_slice(&flags.to_le_bytes());
        body.extend_from_slice(key.as_bytes());
        body.push(0);
        body.extend_from_slice(val);
    }

    let tag_size = (body.len() + 32) as u32;
    let item_count = items.len() as u32;
    let write_hdr_or_ftr = |is_header: bool| -> [u8; 32] {
        let mut b = [0u8; 32];
        b[0..8].copy_from_slice(b"APETAGEX");
        b[8..12].copy_from_slice(&2000u32.to_le_bytes());
        b[12..16].copy_from_slice(&tag_size.to_le_bytes());
        b[16..20].copy_from_slice(&item_count.to_le_bytes());
        let mut flags = (1u32 << 31) | (1u32 << 30);
        if is_header {
            flags |= 1u32 << 29;
        }
        b[20..24].copy_from_slice(&flags.to_le_bytes());
        b
    };

    let mut out = Vec::with_capacity(64 + body.len());
    out.extend_from_slice(&write_hdr_or_ftr(true));
    out.extend_from_slice(&body);
    out.extend_from_slice(&write_hdr_or_ftr(false));
    out
}

pub fn read_ape_ext_tags(
    path: &Path,
    tag_cfg: &TagConfig,
    rules: &[FieldMappingRule],
) -> Result<(TagData, Vec<CoverArt>, AudioProperties, String, String), String> {
    let (tags, _cnt, covers, props, summary, tag_read) =
        read_ape_ext_tags_internal(path, tag_cfg, rules, true)?;
    Ok((tags, covers, props, summary, tag_read))
}

pub(super) type ApeExtScanResult = (TagData, usize, Vec<CoverArt>, AudioProperties, String, String);

pub(super) fn read_ape_ext_tags_scan(
    path: &Path,
    tag_cfg: &TagConfig,
    rules: &[FieldMappingRule],
    parse_covers: bool,
) -> Result<ApeExtScanResult, String> {
    read_ape_ext_tags_internal(path, tag_cfg, rules, parse_covers)
}

fn read_ape_ext_tags_internal(
    path: &Path,
    tag_cfg: &TagConfig,
    rules: &[FieldMappingRule],
    parse_covers: bool,
) -> Result<ApeExtScanResult, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path).map_err(|e| format!("Failed to read file ({}): {e}", path.display()))?;
    let file_len = f
        .metadata()
        .map_err(|e| format!("Failed to stat file ({}): {e}", path.display()))?
        .len() as usize;

    // Read ID3v2 prefix (10 bytes header + exact tag size)
    let mut id3_bytes = Vec::new();
    let mut id3v2_len = 0usize;
    if file_len >= 10 {
        let mut hdr = [0u8; 10];
        f.read_exact(&mut hdr)
            .map_err(|e| format!("Failed reading header ({}): {e}", path.display()))?;
        if &hdr[0..3] == b"ID3" {
            let sz = ((hdr[6] as usize & 0x7f) << 21)
                | ((hdr[7] as usize & 0x7f) << 14)
                | ((hdr[8] as usize & 0x7f) << 7)
                | (hdr[9] as usize & 0x7f);
            let footer = if (hdr[5] & 0x10) != 0 { 10 } else { 0 };
            id3v2_len = (10 + sz + footer).min(file_len);
            if tag_cfg.read.id3v2 && id3v2_len >= 10 {
                id3_bytes.resize(id3v2_len, 0);
                id3_bytes[..10].copy_from_slice(&hdr);
                f.read_exact(&mut id3_bytes[10..])
                    .map_err(|e| format!("Failed reading ID3v2 tag ({}): {e}", path.display()))?;
            }
        }
    }

    // Read tail for ID3v1 (128B) and APEv2 footer (32B) + exact APEv2 body
    let mut id3v1_buf = [0u8; 128];
    let mut has_id3v1 = false;
    let mut tail_end = file_len;
    if file_len >= id3v2_len + 128 {
        f.seek(SeekFrom::Start((file_len - 128) as u64))
            .map_err(|e| format!("Failed seeking ID3v1 tail ({}): {e}", path.display()))?;
        f.read_exact(&mut id3v1_buf)
            .map_err(|e| format!("Failed reading ID3v1 tail ({}): {e}", path.display()))?;
        if &id3v1_buf[0..3] == b"TAG" {
            has_id3v1 = true;
            tail_end -= 128;
        }
    }

    let mut ape_bytes = Vec::new();
    let mut has_ape = false;
    if tail_end >= id3v2_len + 32 {
        let mut foot = [0u8; 32];
        f.seek(SeekFrom::Start((tail_end - 32) as u64))
            .map_err(|e| format!("Failed seeking APEv2 footer ({}): {e}", path.display()))?;
        f.read_exact(&mut foot)
            .map_err(|e| format!("Failed reading APEv2 footer ({}): {e}", path.display()))?;
        if &foot[0..8] == b"APETAGEX" {
            let tag_size = u32::from_le_bytes([foot[12], foot[13], foot[14], foot[15]]) as usize;
            let flags = u32::from_le_bytes([foot[20], foot[21], foot[22], foot[23]]);
            let has_header = (flags & (1 << 31)) != 0;
            let total = tag_size.saturating_add(if has_header { 32 } else { 0 });
            if total >= 32 && tail_end >= id3v2_len + total {
                has_ape = true;
                if tag_cfg.read.ape {
                    ape_bytes.resize(total, 0);
                    f.seek(SeekFrom::Start((tail_end - total) as u64))
                        .map_err(|e| format!("Failed seeking APEv2 body ({}): {e}", path.display()))?;
                    f.read_exact(&mut ape_bytes)
                        .map_err(|e| format!("Failed reading APEv2 body ({}): {e}", path.display()))?;
                }
            } else {
                tracing::warn!(path = %path.display(), total, tail_end, id3v2_len, "Ignoring corrupt APEv2 footer bounds");
            }
        }
    }

    let mut present = Vec::new();
    if id3v2_len > 0 {
        present.push("ID3v2");
    }
    if has_ape {
        present.push("APEv2");
    }
    if has_id3v1 {
        present.push("ID3v1");
    }

    let mut tags = TagData::default();
    let mut covers = Vec::new();
    let mut cover_count = 0usize;
    let mut tag_read = String::new();

    if tag_cfg.read.ape && has_ape {
        cover_count = parse_ape_items(&ape_bytes, rules, &mut tags, &mut covers, parse_covers);
        tag_read = "APEv2".to_string();
    } else if tag_cfg.read.id3v2 && !id3_bytes.is_empty() {
        let mut cursor = std::io::Cursor::new(&id3_bytes);
        match lofty::mpeg::MpegFile::read_from(&mut cursor, lofty::config::ParseOptions::new()) {
            Ok(mpeg) => {
                if let Some(id3v2) = mpeg.id3v2() {
                    cover_count = super::id3v2::read_id3v2_into(id3v2, rules, &mut tags);
                    tag_read = "ID3v2".to_string();
                } else {
                    tracing::warn!(path = %path.display(), "ID3v2 header bytes present but lofty yielded no ID3v2 tag");
                }
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed parsing embedded ID3v2 tag in APE container");
            }
        }
    } else if tag_cfg.read.id3v1 && has_id3v1 {
        read_id3v1_slice(&id3v1_buf, &mut tags);
        tag_read = "ID3v1".to_string();
    }

    let props = AudioProperties {
        format_name: format_name_for_ext(path),
        is_vbr: Some(true),
        ..Default::default()
    };
    let summary = if present.is_empty() {
        "-".to_string()
    } else {
        present.join(", ")
    };
    Ok((tags, cover_count, covers, props, summary, tag_read))
}

pub fn save_ape_ext_tags(
    path: &Path,
    tags: &TagData,
    cover_edit: &CoverEdit,
    tag_cfg: &TagConfig,
    rules: &[FieldMappingRule],
) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read file ({}): {e}", path.display()))?;
    let env = locate_envelope(&bytes);
    let covers = match cover_edit {
        CoverEdit::Modified(list) => list.clone(),
        CoverEdit::Unchanged { cover_count: 0 } => Vec::new(),
        CoverEdit::Unchanged { .. } => {
            if let Some(s) = env.ape_start {
                let mut tmp_tags = TagData::default();
                let mut existing_covers = Vec::new();
                parse_ape_items(&bytes[s..env.ape_end], rules, &mut tmp_tags, &mut existing_covers, true);
                existing_covers
            } else {
                Vec::new()
            }
        }
    };

    let audio_slice = &bytes[env.id3v2_len..env.audio_end];
    let mut out = Vec::with_capacity(bytes.len() + 4096);
    if !tag_cfg.remove.id3v2 && env.id3v2_len > 0 {
        out.extend_from_slice(&bytes[..env.id3v2_len]);
    }
    out.extend_from_slice(audio_slice);

    // Default TagConfig leaves write.ape=false (for MP3), so native APE containers still
    // write APEv2 unless APE removal is requested or ID3v1-only writing was chosen.
    if !tag_cfg.remove.ape && (tag_cfg.write.ape || !tag_cfg.write.id3v1) {
        let ape_bytes = build_ape_tag_bytes(tags, &covers, rules);
        out.extend_from_slice(&ape_bytes);
    } else if !tag_cfg.remove.ape
        && let Some(s) = env.ape_start
    {
        out.extend_from_slice(&bytes[s..env.ape_end]);
    }

    if !tag_cfg.remove.id3v1 && tag_cfg.write.id3v1 {
        out.extend_from_slice(&build_id3v1_slice(tags));
    } else if !tag_cfg.remove.id3v1 && env.has_id3v1 {
        out.extend_from_slice(&bytes[bytes.len() - 128..]);
    }

    let tmp_path = path.with_extension("krate_tmp");
    {
        let mut f = fs::File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp file: {e}"))?;
        f.write_all(&out)
            .map_err(|e| format!("Failed to write temp file: {e}"))?;
    }
    fs::rename(&tmp_path, path).map_err(|e| {
        if let Err(rm_err) = fs::remove_file(&tmp_path)
            && rm_err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(tmp = %tmp_path.display(), error = %rm_err, "Failed cleaning up temp APE file");
        }
        format!("Failed to finalize save ({}): {e}", path.display())
    })
}

pub fn strip_ape_ext_tags(path: &Path) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read file ({}): {e}", path.display()))?;
    let env = locate_envelope(&bytes);
    let audio_slice = &bytes[env.id3v2_len..env.audio_end];
    let tmp_path = path.with_extension("krate_tmp");
    fs::write(&tmp_path, audio_slice).map_err(|e| {
        format!("Failed to write temp stripped file ({}): {e}", tmp_path.display())
    })?;
    fs::rename(&tmp_path, path).map_err(|e| {
        if let Err(rm_err) = fs::remove_file(&tmp_path)
            && rm_err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(tmp = %tmp_path.display(), error = %rm_err, "Failed cleaning up temp APE strip file");
        }
        format!("Failed to strip tags ({}): {e}", path.display())
    })
}
