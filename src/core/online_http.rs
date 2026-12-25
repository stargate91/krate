use std::time::Duration;

use crate::core::model::{CoverArt, CoverKind};

pub(crate) fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            b' ' => out.push('+'),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub(crate) fn build_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into()
}

pub(crate) fn detect_image_mime(bytes: &[u8]) -> &'static str {
    match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => "image/png",
        Ok(image::ImageFormat::WebP) => "image/webp",
        _ => "image/jpeg",
    }
}

pub(crate) fn fetch_cover_from_url(
    agent: &ureq::Agent,
    url: &str,
    user_agent: &str,
    kind: CoverKind,
    fetch_err_prefix: &str,
    read_err_prefix: &str,
) -> Result<CoverArt, String> {
    let bytes = agent
        .get(url)
        .header("User-Agent", user_agent)
        .call()
        .map_err(|e| format!("{fetch_err_prefix}: {e}"))?
        .into_body()
        .read_to_vec()
        .map_err(|e| format!("{read_err_prefix}: {e}"))?;
    Ok(CoverArt::from_bytes_typed(
        kind,
        detect_image_mime(&bytes),
        bytes,
    ))
}

