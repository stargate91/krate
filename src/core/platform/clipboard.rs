use std::io::Cursor;

use image::ImageFormat;

use crate::core::model::{CoverArt, CoverKind, TagData};

const TAGS_CLIPBOARD_PREFIX: &str = "KRATE_TAGS_V1:";

pub fn encode_tags_clipboard_payload(tags: &[&TagData]) -> Result<String, String> {
    let json = serde_json::to_string(tags)
        .map_err(|e| format!("Failed serializing tags for clipboard: {e}"))?;
    Ok(format!("{TAGS_CLIPBOARD_PREFIX}{json}"))
}

pub fn decode_tags_clipboard_payload(text: &str) -> Result<Option<Vec<TagData>>, String> {
    let Some(payload) = text.strip_prefix(TAGS_CLIPBOARD_PREFIX) else {
        return Ok(None);
    };
    serde_json::from_str::<Vec<TagData>>(payload)
        .map(Some)
        .map_err(|e| format!("Invalid clipboard tag payload: {e}"))
}

pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {e}"))?;
    cb.set_text(text.to_string())
        .map_err(|e| format!("Failed writing text to clipboard: {e}"))
}

pub fn copy_tags_to_system_clipboard(tags: &[&TagData]) -> Result<(), String> {
    let payload = encode_tags_clipboard_payload(tags)?;
    copy_text_to_clipboard(&payload)
}

pub fn paste_tags_from_system_clipboard() -> Result<Option<Vec<TagData>>, String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {e}"))?;
    let txt = cb
        .get_text()
        .map_err(|e| format!("Failed reading clipboard: {e}"))?;
    decode_tags_clipboard_payload(&txt)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_clipboard_payload_roundtrip_and_prefix_handling() {
        let mut t1 = TagData {
            title: "Track One".to_string(),
            artist: "Artist A".to_string(),
            ..Default::default()
        };
        t1.set_any("BPM", "128".to_string());

        let encoded = encode_tags_clipboard_payload(&[&t1]).unwrap();
        assert!(encoded.starts_with(TAGS_CLIPBOARD_PREFIX));

        let decoded = decode_tags_clipboard_payload(&encoded).unwrap().unwrap();
        assert_eq!(decoded, vec![t1]);
        assert_eq!(decode_tags_clipboard_payload("plain text").unwrap(), None);
        assert!(decode_tags_clipboard_payload("KRATE_TAGS_V1:{bad").is_err());
    }
}

