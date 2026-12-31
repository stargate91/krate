use std::io::Cursor;

use image::ImageFormat;
use image::codecs::jpeg::JpegEncoder;
use serde::{Deserialize, Serialize};

use crate::core::model::{CoverArt, DecodedThumb};

/// Fast content fingerprint for deduplicating and caching cover art thumbnails.
pub fn cover_content_key(bytes: &[u8]) -> (usize, u64) {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    (bytes.len(), hash)
}

/// Probes image width/height from raw bytes without full pixel decode when possible.
pub fn probe_cover_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    match image::ImageReader::new(Cursor::new(bytes)).with_guessed_format() {
        Ok(reader) => match reader.into_dimensions() {
            Ok(d) => Some(d),
            Err(e) => {
                tracing::debug!(error = %e, bytes = bytes.len(), "Failed decoding cover image dimensions");
                None
            }
        },
        Err(e) => {
            tracing::debug!(error = %e, bytes = bytes.len(), "Failed guessing cover image format");
            None
        }
    }
}

/// Decodes and resizes cover image bytes to a thumbnail RGBA buffer (safe to call off UI thread).
pub fn decode_cover_thumbnail(bytes: &[u8], max_dim: u32) -> Option<DecodedThumb> {
    let key = cover_content_key(bytes);
    let img = match image::load_from_memory(bytes) {
        Ok(i) => i,
        Err(e) => {
            tracing::debug!(error = %e, bytes = bytes.len(), "Failed decoding cover thumbnail");
            return None;
        }
    };
    let rgba = img.thumbnail(max_dim, max_dim).to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(DecodedThumb {
        key,
        width,
        height,
        rgba: rgba.into_raw(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CoverResizeMode {
    #[default]
    Proportional,
    ScaleToSquare,
    CropToSquare,
}

impl CoverResizeMode {
    pub const ALL: [Self; 3] = [Self::Proportional, Self::ScaleToSquare, Self::CropToSquare];

    pub fn label(self) -> &'static str {
        match self {
            CoverResizeMode::Proportional => "Keep aspect ratio",
            CoverResizeMode::ScaleToSquare => "Scale to square",
            CoverResizeMode::CropToSquare => "Crop to square",
        }
    }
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

fn encode_cover_image(
    img: &image::DynamicImage,
    orig_mime: &str,
    target_format: CoverTargetFormat,
    jpeg_quality: u8,
) -> Result<(String, Vec<u8>), String> {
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
            if orig_mime == "image/jpeg" {
                let rgb = img.to_rgb8();
                let mut cursor = Cursor::new(&mut buf);
                let encoder =
                    JpegEncoder::new_with_quality(&mut cursor, jpeg_quality.clamp(30, 100));
                rgb.write_with_encoder(encoder)
                    .map_err(|e| format!("JPEG encode failed: {e}"))?;
                "image/jpeg".to_string()
            } else {
                let (fmt, out_mime) = match orig_mime {
                    "image/png" => (ImageFormat::Png, "image/png".to_string()),
                    "image/webp" => (ImageFormat::WebP, "image/webp".to_string()),
                    "image/gif" => (ImageFormat::Gif, "image/gif".to_string()),
                    "image/bmp" => (ImageFormat::Bmp, "image/bmp".to_string()),
                    other => {
                        tracing::warn!(mime = %other, "Unknown cover MIME type in KeepOriginal; re-encoding as image/png");
                        (ImageFormat::Png, "image/png".to_string())
                    }
                };
                let mut cursor = Cursor::new(&mut buf);
                img.write_to(&mut cursor, fmt)
                    .map_err(|e| format!("Image encode failed: {e}"))?;
                out_mime
            }
        }
    };
    Ok((mime, buf))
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

    let (mime, buf) = encode_cover_image(&img, &art.mime_type, target_format, jpeg_quality)?;

    Ok(CoverArt {
        pic_type: art.pic_type,
        mime_type: mime,
        description: art.description.clone(),
        data: std::sync::Arc::new(buf),
        width: Some(img.width()),
        height: Some(img.height()),
    })
}

fn apply_cover_resize(
    img: image::DynamicImage,
    max_dim: Option<u32>,
    resize_mode: CoverResizeMode,
) -> (image::DynamicImage, bool) {
    let w = img.width();
    let h = img.height();
    match resize_mode {
        CoverResizeMode::Proportional => {
            if let Some(limit) = max_dim
                && limit > 0
                && (w > limit || h > limit)
            {
                (
                    img.resize(limit, limit, image::imageops::FilterType::Lanczos3),
                    true,
                )
            } else {
                (img, false)
            }
        }
        CoverResizeMode::ScaleToSquare => {
            let side = max_dim
                .filter(|&d| d > 0)
                .unwrap_or_else(|| w.min(h).max(1));
            if w != side || h != side {
                (
                    img.resize_exact(side, side, image::imageops::FilterType::Lanczos3),
                    true,
                )
            } else {
                (img, false)
            }
        }
        CoverResizeMode::CropToSquare => {
            let mut changed = false;
            let mut cur = if w != h {
                let side = w.min(h).max(1);
                let x = (w - side) / 2;
                let y = (h - side) / 2;
                changed = true;
                img.crop_imm(x, y, side, side)
            } else {
                img
            };
            if let Some(limit) = max_dim
                && limit > 0
                && (cur.width() > limit || cur.height() > limit)
            {
                cur = cur.resize(limit, limit, image::imageops::FilterType::Lanczos3);
                changed = true;
            }
            (cur, changed)
        }
    }
}

/// Resizes/re-encodes `art` and optionally shrinks JPEG quality and/or scale to stay within `max_size_kb`.
pub fn adjust_cover_image_with_budget(
    art: &CoverArt,
    max_dim: Option<u32>,
    resize_mode: CoverResizeMode,
    target_format: CoverTargetFormat,
    jpeg_quality: u8,
    max_size_kb: Option<u32>,
) -> Result<CoverArt, String> {
    let decoded = image::load_from_memory(&art.data)
        .map_err(|e| format!("Failed to decode cover image: {e}"))?;

    let (img, changed) = apply_cover_resize(decoded, max_dim, resize_mode);

    let need_reencode = match target_format {
        CoverTargetFormat::KeepOriginal => changed,
        CoverTargetFormat::Jpeg => changed || art.mime_type != "image/jpeg",
        CoverTargetFormat::Png => changed || art.mime_type != "image/png",
    };

    let budget = max_size_kb.filter(|&k| k > 0).map(|kb| (kb as usize) * 1024);
    if !need_reencode && budget.is_none_or(|b| art.data.len() <= b) {
        return Ok(art.clone());
    }

    let (mime, buf) = if need_reencode {
        encode_cover_image(&img, &art.mime_type, target_format, jpeg_quality)?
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
        let (_, min_buf) =
            encode_cover_image(&candidate_img, &art.mime_type, CoverTargetFormat::Jpeg, lo)?;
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
                let (_, q_buf) = encode_cover_image(
                    &candidate_img,
                    &art.mime_type,
                    CoverTargetFormat::Jpeg,
                    mid,
                )?;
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
    tracing::warn!(
        budget_bytes = budget,
        actual_bytes = current.data.len(),
        "Cover image still exceeds target size budget after quality/scale reduction"
    );
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::CoverKind;

    fn make_rect_png(w: u32, h: u32) -> CoverArt {
        let img = image::RgbaImage::new(w, h);
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
            .unwrap();
        CoverArt::from_bytes_full(CoverKind::Front, "image/png".to_string(), String::new(), buf)
    }

    #[test]
    fn adjust_cover_resize_modes_work() {
        let rect = make_rect_png(40, 20);

        let prop = adjust_cover_image_with_budget(
            &rect,
            Some(20),
            CoverResizeMode::Proportional,
            CoverTargetFormat::Png,
            90,
            None,
        )
        .unwrap();
        assert_eq!((prop.width, prop.height), (Some(20), Some(10)));

        let scaled = adjust_cover_image_with_budget(
            &rect,
            Some(16),
            CoverResizeMode::ScaleToSquare,
            CoverTargetFormat::Png,
            90,
            None,
        )
        .unwrap();
        assert_eq!((scaled.width, scaled.height), (Some(16), Some(16)));

        let cropped = adjust_cover_image_with_budget(
            &rect,
            None,
            CoverResizeMode::CropToSquare,
            CoverTargetFormat::Png,
            90,
            None,
        )
        .unwrap();
        assert_eq!((cropped.width, cropped.height), (Some(20), Some(20)));
    }
}
