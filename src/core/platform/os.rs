use std::path::Path;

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

