//! Lets PowerShell find `voxshift` from any folder, by editing the user's PATH.

use std::path::PathBuf;

pub fn here() -> Option<PathBuf> { std::env::current_exe().ok()?.parent().map(PathBuf::from) }

#[cfg(windows)]
mod win {
    use winreg::enums::*;
    use winreg::{RegKey, RegValue};

    fn read() -> std::io::Result<(RegKey, String, RegType)> {
        let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE)?;
        match k.get_raw_value("Path") {
            Ok(v) => {
                let w: Vec<u16> = v.bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                Ok((k, String::from_utf16_lossy(&w).trim_end_matches('\0').to_string(), v.vtype))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((k, String::new(), REG_EXPAND_SZ)),
            Err(e) => Err(e),
        }
    }
    fn same(a: &str, b: &str) -> bool { a.trim().trim_end_matches('\\').eq_ignore_ascii_case(b.trim_end_matches('\\')) }

    pub fn is_on(dir: &str) -> bool { read().is_ok_and(|(_, p, _)| p.split(';').any(|x| same(x, dir))) }

    pub fn set(dir: &str, on: bool) -> std::io::Result<()> {
        let (k, p, t) = read()?;
        let mut v: Vec<&str> = p.split(';').filter(|x| !x.is_empty() && !same(x, dir)).collect();
        if on { v.push(dir); }
        let bytes = v.join(";").encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect();
        k.set_raw_value("Path", &RegValue { bytes, vtype: t })?;
        // Tell Windows, so new terminals see the change without signing out.
        unsafe {
            use windows::core::w;
            use windows::Win32::Foundation::{LPARAM, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::*;
            let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("Environment").as_ptr() as isize), SMTO_ABORTIFHUNG, 2000, None);
        }
        Ok(())
    }
}

pub fn is_on() -> bool {
    #[cfg(windows)]
    { here().is_some_and(|d| win::is_on(&d.to_string_lossy())) }
    #[cfg(not(windows))]
    { false }
}
pub fn set(on: bool) -> Result<PathBuf, String> {
    #[allow(unused_variables)]
    let d = here().ok_or("can't find the Voxshift folder")?;
    #[cfg(windows)]
    win::set(&d.to_string_lossy(), on).map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    { let _ = on; return Err("this only works on Windows. Add the folder to PATH yourself.".into()); }
    #[allow(unreachable_code)]
    Ok(d)
}
