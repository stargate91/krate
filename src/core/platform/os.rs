use std::path::Path;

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
            let st2 = Command::new("reg")
                .args(["add", &cmd_key, "/ve", "/t", "REG_SZ", "/d", &cmd_val, "/f"])
                .status()
                .map_err(|e| format!("reg.exe command write failed: {e}"))?;
            if !st2.success() {
                return Err("Registry command write failed.".to_string());
            }
        } else {
            match Command::new("reg").args(["query", &key]).output() {
                Ok(q) if !q.status.success() => {
                    tracing::debug!(key = %key, "Explorer context menu registry key already absent");
                }
                Ok(_) => {
                    let st = Command::new("reg")
                        .args(["delete", &key, "/f"])
                        .status()
                        .map_err(|e| format!("reg.exe delete failed: {e}"))?;
                    if !st.success() {
                        tracing::warn!(key = %key, code = ?st.code(), "Failed to delete Explorer context menu registry key");
                        return Err("Registry key deletion failed (administrator permission may be required).".to_string());
                    }
                }
                Err(e) => {
                    return Err(format!("reg.exe query failed: {e}"));
                }
            }
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn register_windows_explorer_menu(_enable: bool) -> Result<(), String> {
    Err("Explorer context menu integration is Windows-only.".to_string())
}

#[cfg(windows)]
pub fn get_volume_label(path: &Path) -> String {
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
    tracing::debug!(
        path = %path.display(),
        error = %std::io::Error::last_os_error(),
        "GetVolumeInformationW failed"
    );
    String::new()
}

#[cfg(not(windows))]
pub fn get_volume_label(path: &Path) -> String {
    let _ = path;
    String::new()
}

/// Returns the active Windows ANSI codepage (ACP) if available.
#[cfg(windows)]
pub fn system_ansi_code_page() -> Option<u32> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetACP() -> u32;
    }
    Some(unsafe { GetACP() })
}

#[cfg(not(windows))]
pub fn system_ansi_code_page() -> Option<u32> {
    None
}

