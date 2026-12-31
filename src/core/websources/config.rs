use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::mp3tag_src::Mp3tagSrcDef;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSourceDef {
    pub name: String,
    pub base_search_url: String,
    pub base_release_url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub results_array_path: String,
    pub search_mappings: SearchFieldMappings,
    pub release_mappings: ReleaseFieldMappings,
    #[serde(default)]
    pub mp3tag_src: Option<Mp3tagSrcDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchFieldMappings {
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub track_count: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub filter_field: Option<String>,
    #[serde(default)]
    pub filter_equals: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseFieldMappings {
    #[serde(default)]
    pub release_object_path: String,
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub year: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub cover_url_replace: Option<(String, String)>,
    pub tracks_array_path: String,
    #[serde(default)]
    pub track_filter_field: Option<String>,
    #[serde(default)]
    pub track_filter_equals: Option<String>,
    pub track_title: String,
    #[serde(default)]
    pub track_artist: String,
    #[serde(default)]
    pub track_number: String,
    #[serde(default)]
    pub track_disc: String,
    #[serde(default)]
    pub track_duration_ms: String,
}

pub fn builtin_web_sources() -> Vec<WebSourceDef> {
    vec![WebSourceDef {
        name: "iTunes Store".to_string(),
        base_search_url: "https://itunes.apple.com/search?term={query}&entity=album&limit=20"
            .to_string(),
        base_release_url: "https://itunes.apple.com/lookup?id={id}&entity=song&limit=200"
            .to_string(),
        headers: HashMap::new(),
        results_array_path: "results".to_string(),
        search_mappings: SearchFieldMappings {
            id: "collectionId".to_string(),
            title: "collectionName".to_string(),
            artist: "artistName".to_string(),
            date: "releaseDate".to_string(),
            country: "country".to_string(),
            track_count: "trackCount".to_string(),
            label: "copyright".to_string(),
            filter_field: None,
            filter_equals: None,
        },
        release_mappings: ReleaseFieldMappings {
            release_object_path: "results[0]".to_string(),
            id: "collectionId".to_string(),
            title: "collectionName".to_string(),
            artist: "artistName".to_string(),
            year: "releaseDate".to_string(),
            genre: "primaryGenreName".to_string(),
            label: "copyright".to_string(),
            country: "country".to_string(),
            cover_url: "artworkUrl100".to_string(),
            cover_url_replace: Some(("100x100bb".to_string(), "600x600bb".to_string())),
            tracks_array_path: "results".to_string(),
            track_filter_field: Some("wrapperType".to_string()),
            track_filter_equals: Some("track".to_string()),
            track_title: "trackName".to_string(),
            track_artist: "artistName".to_string(),
            track_number: "trackNumber".to_string(),
            track_disc: "discNumber".to_string(),
            track_duration_ms: "trackTimeMillis".to_string(),
        },
        mp3tag_src: None,
    }]
}

pub fn default_websources_dir() -> PathBuf {
    crate::core::platform::app_config_dir("websources")
}

pub fn load_web_sources(extra_dir: Option<&Path>) -> Vec<WebSourceDef> {
    let mut sources = builtin_web_sources();
    let dir = extra_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(default_websources_dir);
    match std::fs::read_dir(&dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = match entry {
                    Ok(e) => e,
                    Err(e) => {
                        tracing::warn!(dir = %dir.display(), error = %e, "Failed reading WebSources directory entry");
                        continue;
                    }
                };
                let p = entry.path();
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase());
                if ext.as_deref() == Some("json") {
                    match std::fs::read_to_string(&p) {
                        Ok(text) => match serde_json::from_str::<WebSourceDef>(&text) {
                            Ok(def) => sources.push(def),
                            Err(e) => tracing::warn!(path = %p.display(), error = %e, "Invalid WebSource JSON config"),
                        },
                        Err(e) => tracing::warn!(path = %p.display(), error = %e, "Failed reading WebSource JSON config"),
                    }
                } else if ext.as_deref() == Some("src") {
                    let fallback = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Mp3tag Source");
                    match std::fs::read_to_string(&p) {
                        Ok(text) => match super::mp3tag_src::parse_mp3tag_src(&text, fallback) {
                            Ok(src_def) => sources.push(WebSourceDef {
                                name: src_def.name.clone(),
                                base_search_url: src_def.index_url.clone(),
                                base_release_url: src_def.album_url.clone(),
                                headers: HashMap::new(),
                                results_array_path: String::new(),
                                search_mappings: SearchFieldMappings {
                                    id: String::new(),
                                    title: String::new(),
                                    artist: String::new(),
                                    date: String::new(),
                                    country: String::new(),
                                    track_count: String::new(),
                                    label: String::new(),
                                    filter_field: None,
                                    filter_equals: None,
                                },
                                release_mappings: ReleaseFieldMappings {
                                    release_object_path: String::new(),
                                    id: String::new(),
                                    title: String::new(),
                                    artist: String::new(),
                                    year: String::new(),
                                    genre: String::new(),
                                    label: String::new(),
                                    country: String::new(),
                                    cover_url: String::new(),
                                    cover_url_replace: None,
                                    tracks_array_path: String::new(),
                                    track_filter_field: None,
                                    track_filter_equals: None,
                                    track_title: String::new(),
                                    track_artist: String::new(),
                                    track_number: String::new(),
                                    track_disc: String::new(),
                                    track_duration_ms: String::new(),
                                },
                                mp3tag_src: Some(src_def),
                            }),
                            Err(e) => tracing::warn!(path = %p.display(), error = %e, "Invalid Mp3tag .src script"),
                        },
                        Err(e) => tracing::warn!(path = %p.display(), error = %e, "Failed reading Mp3tag .src script"),
                    }
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            tracing::warn!(dir = %dir.display(), error = %e, "Failed listing WebSources directory");
        }
    }
    sources
}

