use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::ImageFormat;
use image::codecs::jpeg::JpegEncoder;
use serde::{Deserialize, Serialize};

use crate::core::actions::{CoverBatchAction, CoverExportOverwrite};
use crate::core::io::read_covers_from_disk;
use crate::core::model::{CoverArt, CoverEdit, CoverKind, Track};
use crate::core::pattern::format_track_template;

pub fn load_cover_from_image_file(path: &Path) -> Result<CoverArt, String> {
    load_cover_from_image_file_typed(path, CoverKind::Front)
}

pub fn load_cover_from_image_file_typed(path: &Path, pic_type: CoverKind) -> Result<CoverArt, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read image: {e}"))?;
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };

    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("Invalid or unsupported image file: {e}"))?;

    Ok(CoverArt {
        pic_type,
        mime_type: mime.to_string(),
        description: String::new(),
        data: std::sync::Arc::new(bytes),
        width: Some(img.width()),
        height: Some(img.height()),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CoverTargetFormat {
    #[default]
    KeepOriginal,
    Jpeg,
    Png,
}

impl CoverTargetFormat {
    pub fn label(self) -> &'static str {
        match self {
            CoverTargetFormat::KeepOriginal => "Keep original format",
            CoverTargetFormat::Jpeg => "JPEG (.jpg)",
            CoverTargetFormat::Png => "PNG (.png)",
        }
    }
}

pub fn adjust_cover_image_fmt(
    art: &CoverArt,
    max_dim: Option<u32>,
    target_format: CoverTargetFormat,
    jpeg_quality: u8,
) -> Result<CoverArt, String> {
    let mut img = image::load_from_memory(&art.data)
        .map_err(|e| format!("Failed to decode cover image: {e}"))?;

    let mut changed = false;
    if let Some(limit) = max_dim
        && limit > 0
        && (img.width() > limit || img.height() > limit)
    {
        img = img.resize(limit, limit, image::imageops::FilterType::Lanczos3);
        changed = true;
    }

    let need_reencode = match target_format {
        CoverTargetFormat::KeepOriginal => changed,
        CoverTargetFormat::Jpeg => changed || art.mime_type != "image/jpeg",
        CoverTargetFormat::Png => changed || art.mime_type != "image/png",
    };
    if !need_reencode {
        return Ok(art.clone());
    }

    let mut buf = Vec::new();
    let mime = match target_format {
        CoverTargetFormat::Jpeg => {
            let rgb = img.to_rgb8();
            let mut cursor = Cursor::new(&mut buf);
            let encoder = JpegEncoder::new_with_quality(&mut cursor, jpeg_quality.clamp(30, 100));
            rgb.write_with_encoder(encoder)
                .map_err(|e| format!("JPEG encode failed: {e}"))?;
            "image/jpeg".to_string()
        }
        CoverTargetFormat::Png => {
            let mut cursor = Cursor::new(&mut buf);
            img.write_to(&mut cursor, ImageFormat::Png)
                .map_err(|e| format!("PNG encode failed: {e}"))?;
            "image/png".to_string()
        }
        CoverTargetFormat::KeepOriginal => {
            if art.mime_type == "image/jpeg" {
                let rgb = img.to_rgb8();
                let mut cursor = Cursor::new(&mut buf);
                let encoder = JpegEncoder::new_with_quality(&mut cursor, jpeg_quality.clamp(30, 100));
                rgb.write_with_encoder(encoder)
                    .map_err(|e| format!("JPEG encode failed: {e}"))?;
                "image/jpeg".to_string()
            } else {
                let fmt = match art.mime_type.as_str() {
                    "image/png" => ImageFormat::Png,
                    "image/webp" => ImageFormat::WebP,
                    "image/gif" => ImageFormat::Gif,
                    "image/bmp" => ImageFormat::Bmp,
                    _ => ImageFormat::Png,
                };
                let mut cursor = Cursor::new(&mut buf);
                img.write_to(&mut cursor, fmt)
                    .map_err(|e| format!("Image encode failed: {e}"))?;
                art.mime_type.clone()
            }
        }
    };

    Ok(CoverArt {
        pic_type: art.pic_type,
        mime_type: mime,
        description: art.description.clone(),
        data: std::sync::Arc::new(buf),
        width: Some(img.width()),
        height: Some(img.height()),
    })
}

/// Simple case-insensitive glob match supporting `*` and `?` wildcards.
pub fn wildcard_matches_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Resolves an image path (direct or `*`/`?` glob inside `track_dir`, sorted alphabetically) for cover import.
pub fn resolve_cover_import_path(track_dir: &Path, pattern: &str) -> Option<PathBuf> {
    let pat = pattern.trim();
    if pat.is_empty() {
        return None;
    }
    let direct = if Path::new(pat).is_absolute() {
        PathBuf::from(pat)
    } else {
        track_dir.join(pat)
    };
    if direct.is_file() {
        return Some(direct);
    }
    if pat.contains(['*', '?']) {
        let pat_path = Path::new(pat);
        let search_dir = match pat_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            Some(rel) if rel.is_absolute() => rel.to_path_buf(),
            Some(rel) => track_dir.join(rel),
            None => track_dir.to_path_buf(),
        };
        let file_glob = pat_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(pat);
        if let Ok(entries) = std::fs::read_dir(&search_dir) {
            let mut candidates: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|name| {
                                let low = name.to_ascii_lowercase();
                                let is_img = ["jpg", "jpeg", "png", "webp", "bmp", "gif"]
                                    .iter()
                                    .any(|ext| low.ends_with(&format!(".{ext}")));
                                is_img && wildcard_matches_ci(file_glob, name)
                            })
                })
                .collect();
            candidates.sort();
            return candidates.into_iter().next();
        }
    }
    None
}

/// Resizes/re-encodes `art` and optionally shrinks JPEG quality and/or scale to stay within `max_size_kb`.
pub fn adjust_cover_image_with_budget(
    art: &CoverArt,
    max_dim: Option<u32>,
    target_format: CoverTargetFormat,
    jpeg_quality: u8,
    max_size_kb: Option<u32>,
) -> Result<CoverArt, String> {
    let mut current = adjust_cover_image_fmt(art, max_dim, target_format, jpeg_quality)?;
    let Some(kb) = max_size_kb.filter(|&k| k > 0) else {
        return Ok(current);
    };
    let budget = (kb as usize) * 1024;
    if current.data.len() <= budget {
        return Ok(current);
    }

    let img = image::load_from_memory(&current.data)
        .map_err(|e| format!("Failed to decode cover image: {e}"))?;
    let mut w = img.width();
    let mut h = img.height();

    // First try stepping JPEG quality down, then progressively scale down dimensions if still over budget.
    for scale_round in 0..5 {
        let candidate_img = if scale_round == 0 {
            img.clone()
        } else {
            w = ((w as f32) * 0.82).round().max(64.0) as u32;
            h = ((h as f32) * 0.82).round().max(64.0) as u32;
            img.resize(w, h, image::imageops::FilterType::Lanczos3)
        };
        let start_q = jpeg_quality.min(85);
        for q in [start_q, 75, 65, 55, 45, 35, 30] {
            if q > jpeg_quality && scale_round == 0 {
                continue;
            }
            let mut buf = Vec::new();
            let rgb = candidate_img.to_rgb8();
            let mut cursor = Cursor::new(&mut buf);
            let encoder = JpegEncoder::new_with_quality(&mut cursor, q.clamp(30, 100));
            rgb.write_with_encoder(encoder)
                .map_err(|e| format!("JPEG encode failed: {e}"))?;
            current = CoverArt {
                pic_type: art.pic_type,
                mime_type: "image/jpeg".to_string(),
                description: art.description.clone(),
                data: std::sync::Arc::new(buf),
                width: Some(candidate_img.width()),
                height: Some(candidate_img.height()),
            };
            if current.data.len() <= budget {
                return Ok(current);
            }
        }
    }
    Ok(current)
}

pub fn adjust_cover_image(
    art: &CoverArt,
    max_dim: Option<u32>,
    to_jpeg: bool,
    jpeg_quality: u8,
) -> Result<CoverArt, String> {
    let target = if to_jpeg {
        CoverTargetFormat::Jpeg
    } else {
        CoverTargetFormat::KeepOriginal
    };
    adjust_cover_image_fmt(art, max_dim, target, jpeg_quality)
}

pub fn copy_cover_to_clipboard(art: &CoverArt) -> Result<(), String> {
    let img = image::load_from_memory(&art.data)
        .map_err(|e| format!("Failed to decode cover image: {e}"))?
        .to_rgba8();
    let (w, h) = img.dimensions();
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {e}"))?;
    cb.set_image(arboard::ImageData {
        width: w as usize,
        height: h as usize,
        bytes: std::borrow::Cow::Owned(img.into_raw()),
    })
    .map_err(|e| format!("Failed to copy image to clipboard: {e}"))
}

pub fn paste_cover_from_clipboard(pic_type: CoverKind) -> Result<CoverArt, String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {e}"))?;
    let img_data = cb
        .get_image()
        .map_err(|e| format!("No image found in clipboard: {e}"))?;
    let w = img_data.width as u32;
    let h = img_data.height as u32;
    let rgba = image::RgbaImage::from_raw(w, h, img_data.bytes.into_owned())
        .ok_or_else(|| "Invalid clipboard image buffer.".to_string())?;
    let mut png_bytes = Vec::new();
    let mut cursor = Cursor::new(&mut png_bytes);
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|e| format!("Failed to encode clipboard image: {e}"))?;
    Ok(CoverArt {
        pic_type,
        mime_type: "image/png".to_string(),
        description: String::new(),
        data: std::sync::Arc::new(png_bytes),
        width: Some(w),
        height: Some(h),
    })
}

pub struct CoverBatchResult {
    pub processed: usize,
    pub failed: usize,
    pub summary: String,
}

fn next_non_colliding_cover_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("cover");
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("jpg");
    let parent = path.parent().unwrap_or(Path::new(""));
    for n in 2..10_000 {
        let cand = parent.join(format!("{stem}_{n}.{ext}"));
        if !cand.exists() {
            return cand;
        }
    }
    path.to_path_buf()
}

fn cover_content_signature(bytes: &[u8]) -> (usize, u64) {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    (bytes.len(), h)
}

pub fn run_cover_batch(
    tracks: &[Track],
    action: CoverBatchAction,
    on_track_updated: &mut dyn FnMut(u64, Vec<CoverArt>),
) -> CoverBatchResult {
    let total = tracks.len().max(1);
    let mut processed = 0usize;
    let mut failed = 0usize;

    match action {
        CoverBatchAction::ImportFromFile {
            pattern,
            pic_type,
            delete_existing,
        } => {
            for (idx, tr) in tracks.iter().enumerate() {
                let Some(dir) = tr.path.parent() else {
                    failed += 1;
                    continue;
                };
                let evaluated = format_track_template(tr, idx + 1, total, &pattern, true);
                let Some(img_path) = resolve_cover_import_path(dir, &evaluated) else {
                    failed += 1;
                    continue;
                };
                match load_cover_from_image_file_typed(&img_path, pic_type) {
                    Ok(art) => {
                        let mut existing = if delete_existing {
                            Vec::new()
                        } else {
                            match &tr.cover_edit {
                                CoverEdit::Modified(list) => list.clone(),
                                CoverEdit::Unchanged { .. } => {
                                    read_covers_from_disk(&tr.path).unwrap_or_default()
                                }
                            }
                        };
                        existing.retain(|c| c.pic_type != pic_type);
                        existing.push(art);
                        existing.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
                        processed += 1;
                        on_track_updated(tr.id, existing);
                    }
                    Err(_) => failed += 1,
                }
            }
            CoverBatchResult {
                processed,
                failed,
                summary: format!("Imported cover art on {processed} track(s) ({failed} skipped)."),
            }
        }
        CoverBatchAction::ExportToFile {
            pattern,
            filter_kind,
            export_all,
            overwrite_mode,
            skip_duplicates,
        } => {
            let mut seen_sigs_by_dir: HashMap<PathBuf, HashSet<(usize, u64)>> = HashMap::new();
            for (idx, tr) in tracks.iter().enumerate() {
                let covers: Vec<CoverArt> = match &tr.cover_edit {
                    CoverEdit::Modified(list) => list.clone(),
                    CoverEdit::Unchanged { .. } => {
                        read_covers_from_disk(&tr.path).unwrap_or_default()
                    }
                }
                .into_iter()
                .filter(|c| filter_kind.is_none_or(|fk| fk == c.pic_type))
                .collect();

                if covers.is_empty() {
                    failed += 1;
                    continue;
                }
                let to_export: Vec<CoverArt> = if export_all {
                    covers
                } else {
                    covers.into_iter().take(1).collect()
                };
                let multi = to_export.len() > 1;
                let mut track_ok = false;
                for (c_idx, art) in to_export.iter().enumerate() {
                    let ext = match art.mime_type.as_str() {
                        "image/png" => "png",
                        "image/webp" => "webp",
                        _ => "jpg",
                    };
                    let mut evaluated = format_track_template(tr, idx + 1, total, &pattern, true);
                    if multi {
                        if let Some((stem, file_ext)) = evaluated.rsplit_once('.') {
                            evaluated = format!("{stem}_{}.{file_ext}", c_idx + 1);
                        } else {
                            evaluated = format!("{evaluated}_{}", c_idx + 1);
                        }
                    }
                    if !evaluated.to_ascii_lowercase().ends_with(&format!(".{ext}"))
                        && Path::new(&evaluated).extension().is_none()
                    {
                        evaluated.push('.');
                        evaluated.push_str(ext);
                    }
                    let base_out_path = if Path::new(&evaluated).is_absolute() {
                        PathBuf::from(evaluated)
                    } else if let Some(dir) = tr.path.parent() {
                        dir.join(evaluated)
                    } else {
                        continue;
                    };
                    if let Some(parent) = base_out_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }

                    if skip_duplicates {
                        let sig = cover_content_signature(art.data.as_ref());
                        let dir_key = base_out_path
                            .parent()
                            .unwrap_or(Path::new(""))
                            .to_path_buf();
                        let set = seen_sigs_by_dir.entry(dir_key).or_default();
                        if !set.insert(sig) {
                            continue;
                        }
                        if base_out_path.exists()
                            && let Ok(existing_bytes) = std::fs::read(&base_out_path)
                            && cover_content_signature(&existing_bytes) == sig
                        {
                            continue;
                        }
                    }

                    let final_path = match overwrite_mode {
                        CoverExportOverwrite::Overwrite => base_out_path,
                        CoverExportOverwrite::Skip => {
                            if base_out_path.exists() {
                                continue;
                            }
                            base_out_path
                        }
                        CoverExportOverwrite::Rename => {
                            next_non_colliding_cover_path(&base_out_path)
                        }
                    };
                    if std::fs::write(&final_path, art.data.as_ref()).is_ok() {
                        track_ok = true;
                    }
                }
                if track_ok {
                    processed += 1;
                } else {
                    failed += 1;
                }
            }
            CoverBatchResult {
                processed,
                failed,
                summary: format!("Exported cover art for {processed} track(s) ({failed} skipped)."),
            }
        }
        CoverBatchAction::AdjustCover {
            max_dim,
            target_format,
            quality,
            max_size_kb,
            filter_kind,
        } => {
            for tr in tracks {
                let covers = match &tr.cover_edit {
                    CoverEdit::Modified(list) => list.clone(),
                    CoverEdit::Unchanged { .. } => {
                        read_covers_from_disk(&tr.path).unwrap_or_default()
                    }
                };
                if covers.is_empty() {
                    continue;
                }
                let mut adjusted = Vec::with_capacity(covers.len());
                let mut err = false;
                for c in &covers {
                    if filter_kind.is_some_and(|fk| fk != c.pic_type) {
                        adjusted.push(c.clone());
                        continue;
                    }
                    match adjust_cover_image_with_budget(
                        c,
                        max_dim,
                        target_format,
                        quality,
                        max_size_kb,
                    ) {
                        Ok(next) => adjusted.push(next),
                        Err(_) => {
                            err = true;
                            break;
                        }
                    }
                }
                if err {
                    failed += 1;
                } else {
                    processed += 1;
                    on_track_updated(tr.id, adjusted);
                }
            }
            CoverBatchResult {
                processed,
                failed,
                summary: format!(
                    "Adjusted cover art on {processed} track(s) (Ctrl+S to save; {failed} failed)."
                ),
            }
        }
        CoverBatchAction::SetCoverProperties {
            pic_type,
            description,
            update_type,
            filter_kind,
        } => {
            for (idx, tr) in tracks.iter().enumerate() {
                let mut covers = match &tr.cover_edit {
                    CoverEdit::Modified(list) => list.clone(),
                    CoverEdit::Unchanged { .. } => {
                        read_covers_from_disk(&tr.path).unwrap_or_default()
                    }
                };
                if covers.is_empty() {
                    continue;
                }
                let evaluated_desc = description
                    .as_ref()
                    .map(|tpl| format_track_template(tr, idx + 1, total, tpl, true));
                let mut modified_any = false;
                for c in &mut covers {
                    if filter_kind.is_some_and(|fk| fk != c.pic_type) {
                        continue;
                    }
                    if update_type {
                        c.pic_type = pic_type;
                        modified_any = true;
                    }
                    if let Some(ref desc) = evaluated_desc {
                        c.description = desc.clone();
                        modified_any = true;
                    }
                }
                if modified_any {
                    processed += 1;
                    on_track_updated(tr.id, covers);
                }
            }
            CoverBatchResult {
                processed,
                failed,
                summary: format!("Updated cover properties on {processed} track(s) (Ctrl+S to save)."),
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum CoverModifyOp {
    Append(CoverArt),
    RemoveAt(usize),
    SetKind { cover_idx: usize, kind: CoverKind },
}

/// Applies a single `CoverModifyOp` to an in-memory cover list.
/// Returns `true` if the list was modified.
pub fn apply_cover_modify_to_list(covers: &mut Vec<CoverArt>, op: &CoverModifyOp) -> bool {
    match op {
        CoverModifyOp::Append(art) => {
            covers.push(art.clone());
            true
        }
        CoverModifyOp::RemoveAt(idx) => {
            if covers.len() > 1 && *idx < covers.len() {
                covers.remove(*idx);
            } else {
                covers.clear();
            }
            true
        }
        CoverModifyOp::SetKind { cover_idx, kind } => {
            if let Some(art) = covers.get_mut(*cover_idx) {
                art.pic_type = *kind;
                true
            } else {
                false
            }
        }
    }
}

pub fn run_cover_modify(
    tracks: &[Track],
    op: &CoverModifyOp,
    on_track_updated: &mut dyn FnMut(u64, Vec<CoverArt>),
) -> CoverBatchResult {
    let mut processed = 0usize;
    let mut failed = 0usize;
    for tr in tracks {
        let mut covers = match &tr.cover_edit {
            CoverEdit::Modified(list) => list.clone(),
            CoverEdit::Unchanged { cover_count: 0 } => Vec::new(),
            CoverEdit::Unchanged { .. } => match read_covers_from_disk(&tr.path) {
                Ok(list) => list,
                Err(_) => {
                    failed += 1;
                    continue;
                }
            },
        };
        if apply_cover_modify_to_list(&mut covers, op) {
            processed += 1;
            on_track_updated(tr.id, covers);
        }
    }
    let summary = match op {
        CoverModifyOp::Append(_) => {
            format!("Added cover art on {processed} track(s) (Ctrl+S to save)")
        }
        CoverModifyOp::RemoveAt(_) => {
            format!("Removed cover art on {processed} track(s) (Ctrl+S to save)")
        }
        CoverModifyOp::SetKind { .. } => {
            format!("Updated cover type on {processed} track(s) (Ctrl+S to save)")
        }
    };
    CoverBatchResult {
        processed,
        failed,
        summary,
    }
}
