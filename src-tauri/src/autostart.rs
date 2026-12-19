use crate::session::Result;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
struct Prefs {
    enabled: bool,
}

fn path(root: &Path) -> PathBuf {
    root.join("autostart.json")
}

pub fn read(root: &Path) -> bool {
    fs::read(path(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Prefs>(&bytes).ok())
        .map(|prefs| prefs.enabled)
        .unwrap_or(false)
}

fn write(root: &Path, enabled: bool) -> Result<()> {
    fs::create_dir_all(root).map_err(|_| "storage")?;
    let temp = path(root).with_extension("part");
    fs::write(
        &temp,
        serde_json::to_vec(&Prefs { enabled }).map_err(|_| "storage")?,
    )
    .and_then(|_| fs::rename(&temp, path(root)))
    .map_err(|_| {
        let _ = fs::remove_file(&temp);
        "storage"
    })
}

fn apply(enabled: bool) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn gs_autostart_set(enable: i32) -> i32;
        }
        if unsafe { gs_autostart_set(i32::from(enabled)) } != 0 {
            return Err("settings");
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        windows_run(enabled)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = enabled;
        Err("settings")
    }
}

#[cfg(windows)]
fn windows_run(enabled: bool) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    fn wide(value: &str) -> Vec<u16> {
        std::ffi::OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    let sub = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = wide("GlowSnip");
    let mut key = std::ptr::null_mut();
    let opened =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_SET_VALUE, &mut key) };
    if opened != ERROR_SUCCESS {
        return Err("settings");
    }
    let result = if enabled {
        let exe = std::env::current_exe().map_err(|_| "settings")?;
        let mut value: Vec<u16> = exe.as_os_str().encode_wide().collect();
        value.push(0);
        let status = unsafe {
            RegSetValueExW(
                key,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr() as *const u8,
                (value.len() * 2) as u32,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err("settings")
        }
    } else {
        let status = unsafe { RegDeleteValueW(key, name.as_ptr()) };
        if status == ERROR_SUCCESS || status == 2 {
            Ok(())
        } else {
            Err("settings")
        }
    };
    unsafe { RegCloseKey(key) };
    result
}

pub fn set(root: &Path, enabled: bool) -> Result<bool> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    apply(enabled)?;
    write(root, enabled)?;
    Ok(enabled)
}

pub fn restore(root: &Path) {
    if cfg!(feature = "smoke-test") {
        return;
    }
    if read(root) {
        let _ = apply(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_pref_stays_off_and_roundtrip_keeps_the_choice() {
        let root = std::env::temp_dir().join(format!(
            "glowsnip-autostart-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        assert!(!read(&root));
        write(&root, true).unwrap();
        assert!(read(&root));
        write(&root, false).unwrap();
        assert!(!read(&root));
        let _ = fs::remove_dir_all(root);
    }
}
