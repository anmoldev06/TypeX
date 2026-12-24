use arboard::Clipboard;
use std::ffi::c_void;
use std::path::Path;
use std::time::Duration;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, FindWindowW, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId,
    LoadIconW, SendMessageW, SetForegroundWindow, ShowWindow, SystemParametersInfoW, ICON_BIG,
    ICON_SMALL, SPI_GETWORKAREA, SW_RESTORE, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WM_SETICON,
};

#[derive(Debug, Clone)]
pub struct TargetWindow {
    pub hwnd: isize,
    pub process_name: String,
}

pub fn capture_foreground_window() -> TargetWindow {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return TargetWindow {
                hwnd: 0,
                process_name: String::new(),
            };
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process_name = if pid != 0 {
            query_process_name(pid).unwrap_or_default()
        } else {
            String::new()
        };

        TargetWindow {
            hwnd: hwnd.0 as isize,
            process_name,
        }
    }
}

unsafe fn query_process_name(pid: u32) -> Option<String> {
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = vec![0u16; 512];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(
        handle,
        PROCESS_NAME_FORMAT(0),
        PWSTR(buf.as_mut_ptr()),
        &mut len,
    )
    .is_ok();
    let _ = CloseHandle(handle);

    if !ok || len == 0 {
        return None;
    }

    let full_path = String::from_utf16_lossy(&buf[..len as usize]);
    Path::new(&full_path)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
}

/// Sets ICON_BIG and ICON_SMALL on a Win32 window from the embedded exe icon resource (ID 1).
pub fn apply_exe_icon_to_window(title: &str) {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            return;
        };
        #[expect(
            clippy::manual_dangling_ptr,
            reason = "Win32 MAKEINTRESOURCEW(1) integer icon resource ID"
        )]
        let Ok(hicon) = LoadIconW(hinst, PCWSTR(1usize as *const u16)) else {
            return;
        };
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) {
            if !hwnd.0.is_null() {
                let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(hicon.0 as isize));
                let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_SMALL as usize), LPARAM(hicon.0 as isize));
            }
        }
    }
}

/// Shows and focuses a Win32 window by its exact title (works even when hidden by eframe/winit).
pub fn restore_window_by_title(title: &str) {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) {
            if !hwnd.0.is_null() {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = ShowWindow(hwnd, SW_RESTORE);
                focus_window(hwnd);
            }
        }
    }
}

/// Clips a Win32 window by title to an exact pill region (eliminates rectangular OpenGL/DWM background).
pub fn clip_window_to_pill(title: &str, width_px: i32, height_px: i32) -> bool {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) {
            if !hwnd.0.is_null() {
                let rgn = CreateRoundRectRgn(
                    0,
                    0,
                    width_px + 1,
                    height_px + 1,
                    height_px + 1,
                    height_px + 1,
                );
                if !rgn.0.is_null() {
                    return SetWindowRgn(hwnd, rgn, true) != 0;
                }
            }
        }
    }
    false
}

/// Returns the primary monitor work area (left, top, right, bottom) in physical pixels.
pub fn get_work_area() -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let mut rect = RECT::default();
        let ok = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut rect as *mut RECT).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok();
        if ok {
            Some((rect.left, rect.top, rect.right, rect.bottom))
        } else {
            None
        }
    }
}

pub fn write_clipboard_text(text: &str) -> Result<(), String> {
    let mut last_err = String::new();
    for attempt in 0..5 {
        match Clipboard::new().and_then(|mut cb| cb.set_text(text.to_string())) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = format!("Failed to write clipboard: {e}");
                if attempt < 4 {
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
        }
    }
    Err(last_err)
}

pub fn read_clipboard_text() -> Option<String> {
    Clipboard::new().ok()?.get_text().ok()
}

pub fn clipboard_sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

pub fn foreground_window_class(hwnd_raw: isize) -> String {
    if hwnd_raw == 0 {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(HWND(hwnd_raw as *mut c_void), &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

pub fn is_terminal_window(class_name: &str) -> bool {
    matches!(
        class_name,
        "ConsoleWindowClass" | "CASCADIA_HOSTING_WINDOW_CLASS" | "mintty"
    )
}

/// Captures currently selected text from the active window via Ctrl+C.
/// Returns `(selected_text, original_clipboard)` so caller can restore on error.
pub async fn capture_selection_via_copy() -> Result<(String, Option<String>), String> {
    let original = read_clipboard_text();
    let seq_before = clipboard_sequence_number();

    wait_for_modifiers_release().await;
    release_stuck_modifiers();
    send_ctrl_key(VK_C).await?;

    let mut changed = false;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if clipboard_sequence_number() != seq_before {
            changed = true;
            break;
        }
    }

    if !changed {
        return Err("Select text first".to_string());
    }

    let selected = read_clipboard_text().unwrap_or_default().trim().to_string();
    if selected.is_empty() {
        if let Some(prev) = &original {
            let _ = write_clipboard_text(prev);
        }
        return Err("Select text first".to_string());
    }

    Ok((selected, original))
}

/// Replaces selection in the target window only if it is still focused.
/// Returns `Ok(true)` if pasted in place, `Ok(false)` if window changed (result copied only).
pub async fn replace_selection_if_focused(
    text: &str,
    target_hwnd: isize,
) -> Result<bool, String> {
    write_clipboard_text(text)?;
    let current = capture_foreground_window();
    if target_hwnd != 0 && current.hwnd != target_hwnd {
        return Ok(false);
    }
    tokio::time::sleep(Duration::from_millis(20)).await;
    wait_for_modifiers_release().await;
    release_stuck_modifiers();
    send_ctrl_key(VK_V).await?;
    Ok(true)
}

pub async fn paste_text(
    text: &str,
    target: Option<&TargetWindow>,
    restore_clipboard: bool,
) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }

    let previous_clipboard = if restore_clipboard {
        read_clipboard_text()
    } else {
        None
    };

    write_clipboard_text(text)?;
    tokio::time::sleep(Duration::from_millis(20)).await;

    // Prefer current foreground window if user switched apps while speaking (unless it's TypeX itself)
    let current_fg = capture_foreground_window();
    let effective_target = if current_fg.hwnd != 0
        && !current_fg.process_name.eq_ignore_ascii_case("typex.exe")
    {
        Some(current_fg)
    } else {
        target.cloned()
    };

    if let Some(t) = &effective_target {
        if t.hwnd != 0 {
            let need_wait = {
                let hwnd = HWND(t.hwnd as *mut c_void);
                let fg = unsafe { GetForegroundWindow() };
                if fg != hwnd {
                    focus_window(hwnd);
                    true
                } else {
                    false
                }
            };
            if need_wait {
                tokio::time::sleep(Duration::from_millis(45)).await;
            }
        }
    }

    // Wait briefly if user is still releasing their hotkey (e.g. Ctrl+Space / Alt+Space)
    wait_for_modifiers_release().await;
    release_stuck_modifiers();
    send_ctrl_v().await?;

    if let Some(prev) = previous_clipboard {
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(700)).await;
            let _ = write_clipboard_text(&prev);
        });
    }

    Ok(())
}

async fn wait_for_modifiers_release() {
    let modifiers = [
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_LWIN,
        VK_RWIN,
    ];
    for _ in 0..14 {
        let any_down = unsafe {
            modifiers
                .iter()
                .any(|vk| GetAsyncKeyState(vk.0 as i32) < 0)
        };
        if !any_down {
            break;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

fn focus_window(target_hwnd: HWND) {
    unsafe {
        let fg = GetForegroundWindow();
        if fg == target_hwnd {
            return;
        }
        let cur_thread = GetCurrentThreadId();
        let fg_thread = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let target_thread = GetWindowThreadProcessId(target_hwnd, None);

        let attached_fg = fg_thread != 0
            && fg_thread != cur_thread
            && AttachThreadInput(cur_thread, fg_thread, true).as_bool();
        let attached_target = target_thread != 0
            && target_thread != cur_thread
            && target_thread != fg_thread
            && AttachThreadInput(cur_thread, target_thread, true).as_bool();

        let _ = SetForegroundWindow(target_hwnd);
        let _ = BringWindowToTop(target_hwnd);

        if attached_target {
            let _ = AttachThreadInput(cur_thread, target_thread, false);
        }
        if attached_fg {
            let _ = AttachThreadInput(cur_thread, fg_thread, false);
        }
    }
}

fn release_stuck_modifiers() {
    let modifiers = [
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_LWIN,
        VK_RWIN,
    ];
    let mut releases = Vec::new();
    unsafe {
        for vk in modifiers {
            if GetAsyncKeyState(vk.0 as i32) < 0 {
                releases.push(key_input(vk, true));
            }
        }
        if !releases.is_empty() {
            let _ = SendInput(&releases, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

async fn send_ctrl_v() -> Result<(), String> {
    send_ctrl_key(VK_V).await
}

async fn send_ctrl_key(key: VIRTUAL_KEY) -> Result<(), String> {
    let steps = [
        key_input(VK_LCONTROL, false),
        key_input(key, false),
        key_input(key, true),
        key_input(VK_LCONTROL, true),
    ];

    for (idx, input) in steps.iter().enumerate() {
        let sent =
            unsafe { SendInput(std::slice::from_ref(input), std::mem::size_of::<INPUT>() as i32) };
        if sent != 1 {
            return Err(format!("SendInput failed at step {idx} (sent={sent})"));
        }
        if idx + 1 < steps.len() {
            tokio::time::sleep(Duration::from_millis(12)).await;
        }
    }
    Ok(())
}

fn key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: if key_up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
