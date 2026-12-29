use std::collections::HashMap;
use std::path::Path;

fn load_env_file(path: &Path, out: &mut HashMap<String, String>) {
    let Ok(contents) = std::fs::read_to_string(path) else {
        return;
    };
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        if key.is_empty() {
            continue;
        }
        let val = v.trim();
        let unquoted = val
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| val.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
            .unwrap_or(val);
        out.insert(key.to_string(), unquoted.to_string());
    }
}

fn main() {
    println!("cargo:rerun-if-changed=migrations");
    println!("cargo:rerun-if-changed=.env");
    println!("cargo:rerun-if-changed=.env.local");
    println!("cargo:rerun-if-env-changed=DISCOGS_CONSUMER_KEY");
    println!("cargo:rerun-if-env-changed=DISCOGS_CONSUMER_SECRET");
    println!("cargo:rerun-if-env-changed=ACOUSTID_API_KEY");

    let mut file_vars = HashMap::new();
    load_env_file(Path::new(".env"), &mut file_vars);
    load_env_file(Path::new(".env.local"), &mut file_vars);

    for key in [
        "DISCOGS_CONSUMER_KEY",
        "DISCOGS_CONSUMER_SECRET",
        "ACOUSTID_API_KEY",
    ] {
        let val = std::env::var(key)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| file_vars.get(key).cloned())
            .unwrap_or_default();
        println!("cargo:rustc-env={key}={}", val.trim());
    }
}
