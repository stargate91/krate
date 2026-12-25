use std::io::Cursor;

use image::ImageFormat;

use crate::core::model::{CoverArt, CoverKind};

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

