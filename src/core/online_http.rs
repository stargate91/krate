use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::core::model::{CoverArt, CoverKind};

/// Shared per-provider minimum-interval rate limiter.
pub(crate) struct RateLimiter {
    last: Mutex<Option<Instant>>,
    min_gap: Duration,
}

impl RateLimiter {
    pub const fn new(min_gap: Duration) -> Self {
        Self {
            last: Mutex::new(None),
            min_gap,
        }
    }

    pub fn wait(&self) {
        if let Ok(mut guard) = self.last.lock() {
            if let Some(prev) = *guard {
                let elapsed = prev.elapsed();
                if elapsed < self.min_gap {
                    std::thread::sleep(self.min_gap - elapsed);
                }
            }
            *guard = Some(Instant::now());
        }
    }
}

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
    static SHARED_AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    SHARED_AGENT
        .get_or_init(|| {
            ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(15)))
                .build()
                .into()
        })
        .clone()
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

/// Navigates a dot/bracket JSON path (e.g. `"results[0].artistName"`) inside a `serde_json::Value`.
pub fn json_get_value<'a>(mut cur: &'a Value, path: &str) -> Option<&'a Value> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Some(cur);
    }
    for segment in trimmed.split('.') {
        let mut s = segment;
        while let Some(br_start) = s.find('[') {
            let key = &s[..br_start];
            if !key.is_empty() {
                cur = cur.get(key)?;
            }
            let after = &s[br_start + 1..];
            let br_end = after.find(']')?;
            let idx: usize = after[..br_end].parse().ok()?;
            cur = cur.get(idx)?;
            s = &after[br_end + 1..];
        }
        if !s.is_empty() {
            cur = cur.get(s)?;
        }
    }
    Some(cur)
}

/// Extracts a scalar or `\\`-joined string array at `path` from a `serde_json::Value`.
pub fn json_extract_string(root: &Value, path: &str) -> String {
    let Some(val) = json_get_value(root, path) else {
        return String::new();
    };
    match val {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Array(arr) => arr
            .iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(r"\\"),
        _ => String::new(),
    }
}

