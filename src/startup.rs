use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{
    RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::Foundation::ERROR_SUCCESS;

pub fn set_auto_start(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_str = exe.to_string_lossy();

    let key: Vec<u16> =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0".encode_utf16().collect();

    unsafe {
        let mut hkey = HKEY::default();
        let rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if rc != ERROR_SUCCESS {
            return Err(format!("RegOpenKeyExW: {:?}", rc));
        }

        if enabled {
            let val: Vec<u16> = exe_str.encode_utf16().chain(std::iter::once(0)).collect();
            let data = std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2);
            let rc = RegSetValueExW(hkey, w!("sys-monitor"), 0, REG_SZ, Some(data));
            if rc != ERROR_SUCCESS {
                return Err(format!("RegSetValueExW: {:?}", rc));
            }
        } else {
            let _ = RegDeleteValueW(hkey, w!("sys-monitor"));
        }
    }
    Ok(())
}
