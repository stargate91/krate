#[cfg(windows)]
pub fn register_windows_explorer_menu(enable: bool) -> Result<(), String> {
    use std::process::Command;
    let exe = std::env::current_exe().map_err(|e| format!("Failed to locate exe: {e}"))?;
    let cmd_val = format!("\"{}\" \"%1\"", exe.display());
    let mut keys = vec![r"HKCU\Software\Classes\Directory\shell\Krate".to_string()];
    for ext in [
        "mp3", "flac", "ogg", "opus", "m4a", "m4b", "mp4", "aac", "wav", "aiff", "wv", "ape", "mpc",
    ] {
        keys.push(format!(
            r"HKCU\Software\Classes\SystemFileAssociations\.{ext}\shell\Krate"
        ));
    }
    for key in keys {
        if enable {
            let st1 = Command::new("reg")
                .args(["add", &key, "/ve", "/t", "REG_SZ", "/d", "Open in Krate", "/f"])
                .status()
                .map_err(|e| format!("reg.exe failed: {e}"))?;
            if !st1.success() {
                return Err("Registry write failed.".to_string());
            }
            let cmd_key = format!(r"{key}\command");
            let _ = Command::new("reg")
                .args(["add", &cmd_key, "/ve", "/t", "REG_SZ", "/d", &cmd_val, "/f"])
                .status();
        } else {
            let _ = Command::new("reg")
                .args(["delete", &key, "/f"])
                .status();
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn register_windows_explorer_menu(_enable: bool) -> Result<(), String> {
    Err("Explorer context menu integration is Windows-only.".to_string())
}


#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliArgs {
    pub paths: Vec<std::path::PathBuf>,
    pub append: bool,
    pub portable: bool,
}

pub fn parse_cli_args<I, S>(args: I) -> CliArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let mut out = CliArgs::default();
    let list: Vec<std::ffi::OsString> = args
        .into_iter()
        .map(|s| s.as_ref().to_os_string())
        .collect();
    let mut i = 0usize;
    while i < list.len() {
        let s = list[i].to_string_lossy();
        if s == "--portable" {
            out.portable = true;
        } else if s.eq_ignore_ascii_case("/add") || s == "--append" {
            out.append = true;
        } else if let Some(rest) = s
            .strip_prefix("/fp:")
            .or_else(|| s.strip_prefix("/FP:"))
            .or_else(|| s.strip_prefix("/fn:"))
            .or_else(|| s.strip_prefix("/FN:"))
        {
            let p = std::path::PathBuf::from(rest.trim_matches('"'));
            if p.exists() {
                out.paths.push(p);
            }
        } else if (s.eq_ignore_ascii_case("/fp")
            || s.eq_ignore_ascii_case("/fn")
            || s == "--folder"
            || s == "--file")
            && i + 1 < list.len()
        {
            i += 1;
            let p = std::path::PathBuf::from(&list[i]);
            if p.exists() {
                out.paths.push(p);
            }
        } else {
            let p = std::path::PathBuf::from(&list[i]);
            if p.exists() {
                out.paths.push(p);
            }
        }
        i += 1;
    }
    out
}

#[cfg(windows)]
pub fn get_volume_label(path: &std::path::Path) -> String {
    use std::os::windows::ffi::OsStrExt;
    let Some(std::path::Component::Prefix(prefix)) = path.components().next() else {
        return String::new();
    };
    let mut root = prefix.as_os_str().to_os_string();
    root.push("\\");
    let wide_root: Vec<u16> = root.encode_wide().chain(std::iter::once(0)).collect();
    let mut vol_buf = [0u16; 261];
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetVolumeInformationW(
            lpRootPathName: *const u16,
            lpVolumeNameBuffer: *mut u16,
            nVolumeNameSize: u32,
            lpVolumeSerialNumber: *mut u32,
            lpMaximumComponentLength: *mut u32,
            lpFileSystemFlags: *mut u32,
            lpFileSystemNameBuffer: *mut u16,
            nFileSystemNameSize: u32,
        ) -> i32;
    }
    let ok = unsafe {
        GetVolumeInformationW(
            wide_root.as_ptr(),
            vol_buf.as_mut_ptr(),
            vol_buf.len() as u32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    if ok != 0 {
        let nul = vol_buf.iter().position(|&c| c == 0).unwrap_or(vol_buf.len());
        return String::from_utf16_lossy(&vol_buf[..nul]);
    }
    String::new()
}

#[cfg(not(windows))]
pub fn get_volume_label(path: &std::path::Path) -> String {
    let _ = path;
    String::new()
}

/// Checks whether portable mode is active (`--portable` CLI arg or `krate.portable` beside exe).
pub fn detect_portable_dir() -> Option<std::path::PathBuf> {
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
    #[cfg_attr(windows, allow(unused_variables))] xdg_env: &str,
    #[cfg_attr(windows, allow(unused_variables))] unix_home_parts: &[&str],
) -> Option<std::path::PathBuf> {
    if let Some(portable) = detect_portable_dir() {
        return Some(portable.join("krate_data"));
    }
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return Some(std::path::PathBuf::from(appdata).join("krate"));
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os(xdg_env) {
            return Some(std::path::PathBuf::from(xdg).join("krate"));
        }
        if let Some(home) = std::env::var_os("HOME") {
            let mut path = std::path::PathBuf::from(home);
            for part in unix_home_parts {
                path.push(part);
            }
            return Some(path.join("krate"));
        }
    }
    None
}

/// Resolves a configuration subdirectory (portable `krate_data/<subdir>` or OS config dir).
pub fn app_config_dir(subdir: &str) -> std::path::PathBuf {
    resolve_app_base_dir("XDG_CONFIG_HOME", &[".config"])
        .map(|base| base.join(subdir))
        .unwrap_or_else(|| std::path::PathBuf::from(subdir))
}

/// Splits a command-line template string into arguments, preserving quoted substrings.
pub fn split_command_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for ch in input.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_token {
                    args.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            c => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        args.push(cur);
    }
    args
}

/// Resolves the library database file path (portable `krate_data/library.db` or OS data dir).
pub fn default_library_db_path() -> std::path::PathBuf {
    resolve_app_base_dir("XDG_DATA_HOME", &[".local", "share"])
        .map(|base| base.join("library.db"))
        .unwrap_or_else(|| std::path::PathBuf::from("krate_library.db"))
}

