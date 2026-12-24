use std::path::PathBuf;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, HANDLE, HWND, LPARAM,
    MAX_PATH, WPARAM,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_APP};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

pub struct SingleInstanceGuard(HANDLE);

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub const WM_APP_SHOW_UI: u32 = WM_APP + 10;
pub const WM_APP_RELOAD_STATE: u32 = WM_APP + 11;
pub const WM_APP_START_DICTATION: u32 = WM_APP + 12;
pub const WM_APP_STOP_DICTATION: u32 = WM_APP + 13;
pub const WM_APP_QUIT_FOR_UPDATE: u32 = WM_APP + 14;
pub const WM_APP_TEXT_FIX_HINGLISH: u32 = WM_APP + 15;
pub const WM_APP_TEXT_FIX_HINDI: u32 = WM_APP + 16;
pub const WM_APP_TEXT_FIX_ENGLISH: u32 = WM_APP + 17;

pub fn post_to_tray_host(msg: u32) -> bool {
    let title: Vec<u16> = "TypeX_TrayHost\0".encode_utf16().collect();
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
            if !hwnd.0.is_null() {
                return PostMessageW(hwnd, msg, WPARAM(0), LPARAM(0)).is_ok();
            }
        }
    }
    false
}

/// Ensures only one TypeX instance runs. If already running, signals the tray host to show UI and returns None.
pub fn acquire_single_instance_or_focus(restore_existing: bool) -> Option<SingleInstanceGuard> {
    let name: Vec<u16> = "Local\\TypeX_SingleInstance_Mutex_v1\0"
        .encode_utf16()
        .collect();
    unsafe {
        let Ok(handle) = CreateMutexW(None, true, PCWSTR(name.as_ptr())) else {
            return None;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            if restore_existing && !post_to_tray_host(WM_APP_SHOW_UI) {
                crate::paste::restore_window_by_title("TypeX");
            }
            return None;
        }
        Some(SingleInstanceGuard(handle))
    }
}

/// Ensures only one `TypeX --ui` dashboard window exists at a time.
/// If another UI instance is already running or starting up, focuses it and returns `None`.
pub fn acquire_ui_single_instance() -> Option<SingleInstanceGuard> {
    let name: Vec<u16> = "Local\\TypeX_UiInstance_Mutex_v1\0"
        .encode_utf16()
        .collect();
    unsafe {
        let Ok(handle) = CreateMutexW(None, true, PCWSTR(name.as_ptr())) else {
            return None;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            crate::paste::restore_window_by_title("TypeX");
            return None;
        }
        Some(SingleInstanceGuard(handle))
    }
}

/// Hints Windows to trim unused working-set pages when minimized/hidden to tray.
pub fn trim_working_set() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

pub fn set_launch_on_startup(enabled: bool) -> Result<(), String> {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "TypeX\0".encode_utf16().collect();

    unsafe {
        let mut hkey = HKEY::default();
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Failed to resolve executable path: {e}"))?;
            let cmd = format!("\"{}\" --minimized", exe.display());
            let wide_cmd: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes: &[u8] = std::slice::from_raw_parts(
                wide_cmd.as_ptr().cast::<u8>(),
                wide_cmd.len() * std::mem::size_of::<u16>(),
            );

            let status = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut hkey,
                None,
            );
            if status.is_err() {
                return Err(format!("Failed to open startup registry key: {:?}", status));
            }
            let set_res = RegSetValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                0,
                REG_SZ,
                Some(bytes),
            );
            let _ = RegCloseKey(hkey);
            if set_res.is_err() {
                return Err(format!("Failed to write startup registry value: {:?}", set_res));
            }
        } else {
            let status = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            );
            if status.is_ok() {
                let del_res = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
                let _ = RegCloseKey(hkey);
                if del_res.is_err() && del_res != ERROR_FILE_NOT_FOUND {
                    return Err(format!("Failed to remove startup registry value: {:?}", del_res));
                }
            }
        }
    }
    Ok(())
}

pub fn pick_save_backup_path() -> Option<PathBuf> {
    let mut buf = vec![0u16; MAX_PATH as usize * 2];
    let default_name: Vec<u16> = "TypeX-backup.json\0".encode_utf16().collect();
    buf[..default_name.len()].copy_from_slice(&default_name);

    let filter: Vec<u16> = "TypeX Backup (*.json)\0*.json\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Export TypeX Backup\0".encode_utf16().collect();
    let def_ext: Vec<u16> = "json\0".encode_utf16().collect();

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND::default(),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(def_ext.as_ptr()),
        Flags: OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };

    unsafe {
        if GetSaveFileNameW(&mut ofn).as_bool() {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(PathBuf::from(String::from_utf16_lossy(&buf[..end])))
        } else {
            None
        }
    }
}

pub fn pick_open_backup_path() -> Option<PathBuf> {
    let mut buf = vec![0u16; MAX_PATH as usize * 2];
    let filter: Vec<u16> = "TypeX Backup (*.json)\0*.json\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Import TypeX Backup\0".encode_utf16().collect();

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND::default(),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };

    unsafe {
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(PathBuf::from(String::from_utf16_lossy(&buf[..end])))
        } else {
            None
        }
    }
}
