use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::core::online_http::{build_agent, encode_query_component};
use crate::core::online_types::MbReleaseSummary;

const ACOUSTID_APP_API_KEY: &str = match option_env!("ACOUSTID_API_KEY") {
    Some(v) => v,
    None => "",
};

fn app_acoustid_api_key() -> Option<&'static str> {
    let app_key = ACOUSTID_APP_API_KEY.trim();
    (!app_key.is_empty()).then_some(app_key)
}

#[derive(Debug, Deserialize)]
struct FpCalcOutput {
    duration: f64,
    fingerprint: String,
}

#[derive(Debug, Deserialize)]
struct AcoustIdError {
    #[serde(default)]
    code: Option<u32>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdResponse {
    #[serde(default)]
    status: String,
    #[serde(default)]
    error: Option<AcoustIdError>,
    #[serde(default)]
    results: Vec<AcoustIdResult>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdResult {
    #[serde(default)]
    score: f64,
    #[serde(default)]
    recordings: Vec<AcoustIdRecording>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdRecording {
    #[serde(default)]
    artists: Vec<AcoustIdArtist>,
    #[serde(default)]
    releasegroups: Vec<AcoustIdReleaseGroup>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdArtist {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct AcoustIdReleaseGroup {
    #[serde(default)]
    title: String,
    #[serde(default)]
    releases: Vec<AcoustIdRelease>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdRelease {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    country: Option<String>,
    #[serde(default)]
    date: Option<AcoustIdDate>,
    #[serde(default)]
    track_count: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdDate {
    year: Option<u32>,
}

pub fn run_fpcalc(path: &Path) -> Result<(u64, String), String> {
    let output = Command::new("fpcalc")
        .arg("-json")
        .arg(path)
        .output()
        .map_err(|e| {
            format!(
                "Failed to launch Chromaprint 'fpcalc' CLI ({e}). Ensure fpcalc is installed in PATH."
            )
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("fpcalc failed: {}", stderr.trim()));
    }
    let parsed: FpCalcOutput = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Failed to parse fpcalc JSON: {e}"))?;
    Ok((parsed.duration.round().max(1.0) as u64, parsed.fingerprint))
}

pub fn parse_acoustid_json(json_str: &str) -> Result<Vec<MbReleaseSummary>, String> {
    let resp: AcoustIdResponse = serde_json::from_str(json_str)
        .map_err(|e| format!("AcoustID JSON parse error: {e}"))?;
    if resp.status != "ok" {
        let detail = resp
            .error
            .and_then(|err| match (err.code, err.message) {
                (Some(c), Some(m)) => Some(format!("code {c}: {m}")),
                (None, Some(m)) => Some(m),
                (Some(c), None) => Some(format!("code {c}")),
                (None, None) => None,
            })
            .unwrap_or_else(|| format!("status '{}'", resp.status));
        return Err(format!("AcoustID API error ({detail})"));
    }

    let mut seen_ids = std::collections::HashSet::new();
    let mut out = Vec::new();
    for res in resp.results {
        let score = (res.score * 100.0).round().clamp(0.0, 100.0) as u32;
        for rec in res.recordings {
            let rec_artist = rec
                .artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            for rg in rec.releasegroups {
                for rel in rg.releases {
                    if rel.id.is_empty() || !seen_ids.insert(rel.id.clone()) {
                        continue;
                    }
                    let title = rel.title.unwrap_or_else(|| rg.title.clone());
                    let year = rel
                        .date
                        .and_then(|d| d.year)
                        .map(|y| y.to_string())
                        .unwrap_or_default();
                    let preview_url = format!("https://musicbrainz.org/release/{}", rel.id);
                    out.push(MbReleaseSummary {
                        id: rel.id,
                        title,
                        artist: rec_artist.clone(),
                        date: year,
                        country: rel.country.unwrap_or_default(),
                        track_count: rel.track_count.unwrap_or(0),
                        score,
                        label: "AcoustID".to_string(),
                        catalog_no: String::new(),
                        preview_url,
                        ..Default::default()
                    });
                }
            }
        }
    }
    Ok(out)
}

pub fn lookup_acoustid_by_fingerprint(
    duration_secs: u64,
    fingerprint: &str,
) -> Result<Vec<MbReleaseSummary>, String> {
    let Some(key) = app_acoustid_api_key() else {
        return Err("AcoustID API key is missing (set ACOUSTID_API_KEY in .env.local).".to_string());
    };
    let url = format!(
        "https://api.acoustid.org/v2/lookup?client={}&meta=recordings+releasegroups+releases&duration={}&fingerprint={}",
        encode_query_component(key),
        duration_secs,
        encode_query_component(fingerprint)
    );
    let agent = build_agent();
    let body = agent
        .get(&url)
        .header("User-Agent", "Krate/0.1.0")
        .call()
        .map_err(|e| {
            let msg = crate::core::logging::redact_secrets(&e.to_string());
            format!("AcoustID HTTP request failed: {msg}")
        })?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("AcoustID read error: {e}"))?;
    parse_acoustid_json(&body)
}

pub fn lookup_acoustid(path: &Path) -> Result<Vec<MbReleaseSummary>, String> {
    let (duration_secs, fingerprint) = run_fpcalc(path)?;
    lookup_acoustid_by_fingerprint(duration_secs, &fingerprint)
}

#[cfg(test)]
mod tests {
    use super::{ACOUSTID_APP_API_KEY, app_acoustid_api_key};

    #[test]
    fn acoustid_api_key_uses_build_time_app_key() {
        if ACOUSTID_APP_API_KEY.trim().is_empty() {
            assert_eq!(app_acoustid_api_key(), None);
        } else {
            assert_eq!(app_acoustid_api_key(), Some(ACOUSTID_APP_API_KEY.trim()));
        }
    }
}
