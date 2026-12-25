use std::fs;
use std::io::Cursor;
use std::path::Path;

use image::ImageFormat;
use image::codecs::jpeg::JpegEncoder;
use serde::{Deserialize, Serialize};

use crate::core::model::{CoverArt, CoverKind};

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

    let (w, h) = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| format!("Invalid or unsupported image file: {e}"))?
        .into_dimensions()
        .map_err(|e| format!("Invalid or unsupported image file: {e}"))?;

    Ok(CoverArt {
        pic_type,
        mime_type: mime.to_string(),
        description: String::new(),
        data: std::sync::Arc::new(bytes),
        width: Some(w),
        height: Some(h),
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

/// Resizes/re-encodes `art` and optionally shrinks JPEG quality and/or scale to stay within `max_size_kb`.
pub fn adjust_cover_image_with_budget(
    art: &CoverArt,
    max_dim: Option<u32>,
    target_format: CoverTargetFormat,
    jpeg_quality: u8,
    max_size_kb: Option<u32>,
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

    let budget = max_size_kb.filter(|&k| k > 0).map(|kb| (kb as usize) * 1024);
    if !need_reencode && budget.is_none_or(|b| art.data.len() <= b) {
        return Ok(art.clone());
    }

    let encode_fmt = |image: &image::DynamicImage, fmt: CoverTargetFormat, q: u8| -> Result<(String, Vec<u8>), String> {
        let mut buf = Vec::new();
        let mime = match fmt {
            CoverTargetFormat::Jpeg => {
                let rgb = image.to_rgb8();
                let mut cursor = Cursor::new(&mut buf);
                let encoder = JpegEncoder::new_with_quality(&mut cursor, q.clamp(30, 100));
                rgb.write_with_encoder(encoder)
                    .map_err(|e| format!("JPEG encode failed: {e}"))?;
                "image/jpeg".to_string()
            }
            CoverTargetFormat::Png => {
                let mut cursor = Cursor::new(&mut buf);
                image
                    .write_to(&mut cursor, ImageFormat::Png)
                    .map_err(|e| format!("PNG encode failed: {e}"))?;
                "image/png".to_string()
            }
            CoverTargetFormat::KeepOriginal => {
                if art.mime_type == "image/jpeg" {
                    let rgb = image.to_rgb8();
                    let mut cursor = Cursor::new(&mut buf);
                    let encoder = JpegEncoder::new_with_quality(&mut cursor, q.clamp(30, 100));
                    rgb.write_with_encoder(encoder)
                        .map_err(|e| format!("JPEG encode failed: {e}"))?;
                    "image/jpeg".to_string()
                } else {
                    let img_fmt = match art.mime_type.as_str() {
                        "image/png" => ImageFormat::Png,
                        "image/webp" => ImageFormat::WebP,
                        "image/gif" => ImageFormat::Gif,
                        "image/bmp" => ImageFormat::Bmp,
                        _ => ImageFormat::Png,
                    };
                    let mut cursor = Cursor::new(&mut buf);
                    image
                        .write_to(&mut cursor, img_fmt)
                        .map_err(|e| format!("Image encode failed: {e}"))?;
                    art.mime_type.clone()
                }
            }
        };
        Ok((mime, buf))
    };

    let (mime, buf) = if need_reencode {
        encode_fmt(&img, target_format, jpeg_quality)?
    } else {
        (art.mime_type.clone(), art.data.as_ref().clone())
    };
    let mut current = CoverArt {
        pic_type: art.pic_type,
        mime_type: mime,
        description: art.description.clone(),
        data: std::sync::Arc::new(buf),
        width: Some(img.width()),
        height: Some(img.height()),
    };

    let Some(budget) = budget else {
        return Ok(current);
    };
    if current.data.len() <= budget {
        return Ok(current);
    }

    // Binary search JPEG quality on the already-decoded image, stepping scale down only when q=30 still exceeds budget.
    let mut w = img.width();
    let mut h = img.height();
    for scale_round in 0..5 {
        let candidate_img = if scale_round == 0 {
            std::borrow::Cow::Borrowed(&img)
        } else {
            w = ((w as f32) * 0.82).round().max(64.0) as u32;
            h = ((h as f32) * 0.82).round().max(64.0) as u32;
            std::borrow::Cow::Owned(img.resize(w, h, image::imageops::FilterType::Lanczos3))
        };

        let mut lo = 30u8;
        let mut hi = if scale_round == 0 {
            jpeg_quality.clamp(30, 85)
        } else {
            85u8
        };

        // Quick check at q=30 to see if this scale can even fit the budget
        let (_, min_buf) = encode_fmt(&candidate_img, CoverTargetFormat::Jpeg, lo)?;
        let min_art = CoverArt {
            pic_type: art.pic_type,
            mime_type: "image/jpeg".to_string(),
            description: art.description.clone(),
            data: std::sync::Arc::new(min_buf),
            width: Some(candidate_img.width()),
            height: Some(candidate_img.height()),
        };
        current = min_art.clone();
        if min_art.data.len() <= budget {
            let mut best = min_art;
            lo = 31;
            while lo <= hi {
                let mid = lo + (hi - lo) / 2;
                let (_, q_buf) = encode_fmt(&candidate_img, CoverTargetFormat::Jpeg, mid)?;
                if q_buf.len() <= budget {
                    best = CoverArt {
                        pic_type: art.pic_type,
                        mime_type: "image/jpeg".to_string(),
                        description: art.description.clone(),
                        data: std::sync::Arc::new(q_buf),
                        width: Some(candidate_img.width()),
                        height: Some(candidate_img.height()),
                    };
                    lo = mid + 1;
                } else {
                    if mid == 0 {
                        break;
                    }
                    hi = mid - 1;
                }
            }
            return Ok(best);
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
