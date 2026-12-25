use std::path::PathBuf;

/// Checks whether portable mode is active (`--portable` CLI arg or `krate.portable` beside exe).
pub fn detect_portable_dir() -> Option<PathBuf> {
    let has_flag = std::env::args_os().any(|a| a == "--portable");
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?.to_path_buf();
    if has_flag || exe_dir.join("krate.portable").exists() || exe_dir.join("krate_data").is_dir() {
        Some(exe_dir)
    } else {
        None
    }
}

fn resolve_app_base_dir(
    #[cfg_attr(not(windows), allow(unused_variables))] win_env: &str,
    #[cfg_attr(windows, allow(unused_variables))] xdg_env: &str,
    #[cfg_attr(windows, allow(unused_variables))] unix_home_parts: &[&str],
) -> Option<PathBuf> {
    if let Some(portable) = detect_portable_dir() {
        return Some(portable.join("krate_data"));
    }
    #[cfg(windows)]
    if let Some(dir) = std::env::var_os(win_env) {
        return Some(PathBuf::from(dir).join("krate"));
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os(xdg_env) {
            return Some(PathBuf::from(xdg).join("krate"));
        }
        if let Some(home) = std::env::var_os("HOME") {
            let mut path = PathBuf::from(home);
            for part in unix_home_parts {
                path.push(part);
            }
            return Some(path.join("krate"));
        }
    }
    None
}

/// Resolves a configuration subdirectory (portable `krate_data/<subdir>` or OS config dir).
pub fn app_config_dir(subdir: &str) -> PathBuf {
    resolve_app_base_dir("APPDATA", "XDG_CONFIG_HOME", &[".config"])
        .map(|base| base.join(subdir))
        .unwrap_or_else(|| PathBuf::from(subdir))
}

/// Resolves the library database file path (portable `krate_data/library.db` or OS data dir).
pub fn default_library_db_path() -> PathBuf {
    resolve_app_base_dir("APPDATA", "XDG_DATA_HOME", &[".local", "share"])
        .map(|base| base.join("library.db"))
        .unwrap_or_else(|| PathBuf::from("krate_library.db"))
}

/// Resolves the single-instance IPC port/token lock file path.
pub fn instance_lock_path() -> PathBuf {
    resolve_app_base_dir("LOCALAPPDATA", "XDG_CACHE_HOME", &[".cache"])
        .map(|base| base.join("instance.port"))
        .unwrap_or_else(|| std::env::temp_dir().join("krate_instance.port"))
}

