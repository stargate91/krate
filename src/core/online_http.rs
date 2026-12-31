use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::core::model::{CoverArt, CoverKind};
use crate::core::settings::NetworkSettings;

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
        match self.last.lock() {
            Ok(mut guard) => {
                if let Some(prev) = *guard {
                    let elapsed = prev.elapsed();
                    if elapsed < self.min_gap {
                        std::thread::sleep(self.min_gap - elapsed);
                    }
                }
                *guard = Some(Instant::now());
            }
            Err(e) => {
                tracing::error!(error = %e, "RateLimiter mutex poisoned");
            }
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

fn build_agent_from_settings(net: &NetworkSettings) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let timeout = net.timeout_secs.clamp(3, 120);
    let mut builder = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(timeout)));
    if net.proxy_enabled {
        let raw = net.proxy_url.trim();
        if !raw.is_empty() {
            match ureq::Proxy::new(raw) {
                Ok(p) => {
                    builder = builder.proxy(Some(p));
                }
                Err(e) => {
                    tracing::warn!(proxy = %raw, error = %e, "Invalid HTTP proxy URL in settings; ignoring proxy");
                }
            }
        }
    }
    builder.build().into()
}

fn shared_http_state() -> &'static RwLock<(NetworkSettings, ureq::Agent)> {
    static HTTP_STATE: OnceLock<RwLock<(NetworkSettings, ureq::Agent)>> = OnceLock::new();
    HTTP_STATE.get_or_init(|| {
        let def = NetworkSettings::default();
        let agent = build_agent_from_settings(&def);
        RwLock::new((def, agent))
    })
}

pub fn configure_http_client(net: &NetworkSettings) {
    match shared_http_state().write() {
        Ok(mut guard) => {
            if guard.0 != *net {
                guard.1 = build_agent_from_settings(net);
                guard.0 = net.clone();
            }
        }
        Err(e) => tracing::error!(error = %e, "HTTP client config lock poisoned"),
    }
}

pub(crate) fn build_agent() -> ureq::Agent {
    match shared_http_state().read() {
        Ok(guard) => guard.1.clone(),
        Err(e) => {
            tracing::error!(error = %e, "HTTP client config lock poisoned; using defaults");
            build_agent_from_settings(&NetworkSettings::default())
        }
    }
}

pub(crate) fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => Some("image/png"),
        Ok(image::ImageFormat::WebP) => Some("image/webp"),
        Ok(image::ImageFormat::Jpeg) => Some("image/jpeg"),
        Ok(image::ImageFormat::Gif) => Some("image/gif"),
        Ok(image::ImageFormat::Bmp) => Some("image/bmp"),
        _ => None,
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
        .map_err(|e| {
            let safe = crate::core::logging::redact_secrets(&e.to_string());
            format!("{fetch_err_prefix}: {safe}")
        })?
        .into_body()
        .read_to_vec()
        .map_err(|e| {
            let safe = crate::core::logging::redact_secrets(&e.to_string());
            format!("{read_err_prefix}: {safe}")
        })?;
    let Some(mime) = detect_image_mime(&bytes) else {
        let safe_url = crate::core::logging::redact_secrets(url);
        tracing::warn!(url = %safe_url, len = bytes.len(), "Cover download did not return a recognized image format");
        return Err("Downloaded cover payload is not a valid image.".to_string());
    };
    Ok(CoverArt::from_bytes_typed(kind, mime, bytes))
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
            let idx: usize = match after[..br_end].parse() {
                Ok(n) => n,
                Err(e) => {
                    tracing::warn!(path = %path, token = %&after[..br_end], error = %e, "Invalid JSON array index");
                    return None;
                }
            };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_agent_configures_native_tls_without_panic() {
        let agent = build_agent();
        assert_eq!(
            agent.config().tls_config().provider(),
            ureq::tls::TlsProvider::NativeTls
        );
    }
}

