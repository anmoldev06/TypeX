use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint,
    FillRect, InvalidateRect, LineTo, MoveToEx, RoundRect, SelectObject, SetBkMode, SetTextColor,
    SetWindowRgn, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HGDIOBJ, PAINTSTRUCT, PS_SOLID, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, KillTimer, PostMessageW,
    RegisterClassW, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, CREATESTRUCTW,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HWND_TOPMOST, MSG, SWP_NOACTIVATE, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_APP, WM_CREATE, WM_LBUTTONDOWN, WM_NCDESTROY, WM_PAINT, WM_TIMER,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::engine::{CapsulePhase, DictationEngine};
use crate::paste;

const CAPSULE_W: i32 = 310;
const CAPSULE_H: i32 = 54;
const CAPSULE_BOTTOM_MARGIN: i32 = 16;
const WM_APP_UPDATE: u32 = WM_APP + 1;
const TIMER_ID: usize = 1;

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

struct SharedCapsuleData {
    phase: CapsulePhase,
    message: Option<String>,
    app_name: Option<String>,
    level: f32,
    bars: [f32; 10],
    hide_at: Option<Instant>,
    started_at: Instant,
}

impl Default for SharedCapsuleData {
    fn default() -> Self {
        Self {
            phase: CapsulePhase::Idle,
            message: None,
            app_name: None,
            level: 0.0,
            bars: [0.15; 10],
            hide_at: None,
            started_at: Instant::now(),
        }
    }
}

struct WindowCtx {
    engine: Arc<DictationEngine>,
    data: Arc<Mutex<SharedCapsuleData>>,
    stop_rect: RECT,
    cancel_rect: RECT,
}

#[derive(Clone)]
pub struct WinCapsuleHandle {
    hwnd: Arc<Mutex<isize>>,
    data: Arc<Mutex<SharedCapsuleData>>,
}

impl WinCapsuleHandle {
    pub fn spawn(engine: Arc<DictationEngine>) -> Self {
        let data = Arc::new(Mutex::new(SharedCapsuleData::default()));
        let hwnd_store = Arc::new(Mutex::new(0isize));

        let data_bg = Arc::clone(&data);
        let hwnd_bg = Arc::clone(&hwnd_store);

        thread::spawn(move || unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let class_name: Vec<u16> = "TypeXNativeCapsule\0".encode_utf16().collect();

            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(capsule_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);

            let ctx_box = Box::new(WindowCtx {
                engine,
                data: Arc::clone(&data_bg),
                stop_rect: RECT {
                    left: CAPSULE_W - 68,
                    top: (CAPSULE_H - 26) / 2,
                    right: CAPSULE_W - 42,
                    bottom: (CAPSULE_H + 26) / 2,
                },
                cancel_rect: RECT {
                    left: CAPSULE_W - 36,
                    top: (CAPSULE_H - 26) / 2,
                    right: CAPSULE_W - 10,
                    bottom: (CAPSULE_H + 26) / 2,
                },
            });
            let ctx_ptr = Box::into_raw(ctx_box);

            let title: Vec<u16> = "TypeX Capsule\0".encode_utf16().collect();
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                100,
                100,
                CAPSULE_W,
                CAPSULE_H,
                None,
                None,
                hinst,
                Some(ctx_ptr.cast::<c_void>()),
            );

            if let Ok(hwnd) = hwnd {
                let rgn = CreateRoundRectRgn(
                    0,
                    0,
                    CAPSULE_W + 1,
                    CAPSULE_H + 1,
                    CAPSULE_H + 1,
                    CAPSULE_H + 1,
                );
                if !rgn.0.is_null() {
                    let _ = SetWindowRgn(hwnd, rgn, false);
                }
                if let Ok(mut guard) = hwnd_bg.lock() {
                    *guard = hwnd.0 as isize;
                }

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });

        Self {
            hwnd: hwnd_store,
            data,
        }
    }

    pub fn set_level(&self, level: f32) {
        if let Ok(mut d) = self.data.lock() {
            d.level = level;
        }
    }

    pub fn set_phase(&self, phase: CapsulePhase, message: Option<String>, app_name: Option<String>) {
        if let Ok(mut d) = self.data.lock() {
            d.phase = phase.clone();
            d.message = message;
            if app_name.is_some() {
                d.app_name = app_name;
            }
            d.hide_at = match phase {
                CapsulePhase::Done => Some(Instant::now() + Duration::from_millis(1400)),
                CapsulePhase::Error => Some(Instant::now() + Duration::from_millis(3200)),
                _ => None,
            };
            if matches!(phase, CapsulePhase::Idle | CapsulePhase::Done | CapsulePhase::Error) {
                d.level = 0.0;
            }
        }
        if let Ok(h) = self.hwnd.lock() {
            if *h != 0 {
                unsafe {
                    let _ = PostMessageW(HWND(*h as *mut c_void), WM_APP_UPDATE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
}

unsafe extern "system" fn capsule_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            // SAFETY: lparam points to CREATESTRUCTW supplied by CreateWindowExW;
            // lpCreateParams is the Box<WindowCtx> reclaimed in WM_NCDESTROY.
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                GWLP_USERDATA,
                cs.lpCreateParams as isize,
            );
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *mut WindowCtx;
            if !ptr.is_null() {
                windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                    hwnd,
                    GWLP_USERDATA,
                    0,
                );
                // SAFETY: ptr originated from Box::into_raw in WinCapsuleHandle::spawn.
                drop(Box::from_raw(ptr));
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_APP_UPDATE => {
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *const WindowCtx;
            if !ptr.is_null() {
                let ctx = &*ptr;
                let phase = ctx
                    .data
                    .lock()
                    .map(|d| d.phase.clone())
                    .unwrap_or(CapsulePhase::Idle);
                if phase == CapsulePhase::Idle {
                    let _ = KillTimer(hwnd, TIMER_ID);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                } else {
                    if let Some((left, top, right, bottom)) = paste::get_work_area() {
                        let x = left + ((right - left) - CAPSULE_W) / 2;
                        let y = bottom - CAPSULE_H - CAPSULE_BOTTOM_MARGIN;
                        let _ = SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            x,
                            y,
                            CAPSULE_W,
                            CAPSULE_H,
                            SWP_NOACTIVATE,
                        );
                        let _ = top;
                    }
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetTimer(hwnd, TIMER_ID, 33, None);
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *const WindowCtx;
            if !ptr.is_null() {
                let ctx = &*ptr;
                let mut should_hide = false;
                if let Ok(mut d) = ctx.data.lock() {
                    if let Some(deadline) = d.hide_at {
                        if Instant::now() >= deadline {
                            d.phase = CapsulePhase::Idle;
                            d.message = None;
                            d.app_name = None;
                            d.hide_at = None;
                            d.level = 0.0;
                            should_hide = true;
                        }
                    }
                    let t = d.started_at.elapsed().as_secs_f64();
                    let target_base = match d.phase {
                        CapsulePhase::Listening => (d.level * 1.4).clamp(0.14, 1.0),
                        CapsulePhase::Transcribing | CapsulePhase::Cleaning => 0.38,
                        _ => 0.12,
                    };
                    for i in 0..10 {
                        let phase_offset = i as f64 * 0.65;
                        let wave = match d.phase {
                            CapsulePhase::Listening => {
                                let m = ((t * 9.0 + phase_offset).sin() * 0.35 + 0.65) as f32;
                                let bias = 1.0 - ((i as f32 - 4.5).abs() / 6.0) * 0.35;
                                (target_base * m * bias).clamp(0.14, 1.0)
                            }
                            CapsulePhase::Transcribing | CapsulePhase::Cleaning => {
                                let p = ((t * 5.0 + phase_offset).sin() * 0.5 + 0.5) as f32;
                                (0.18_f32 + p * 0.45).clamp(0.15, 0.75)
                            }
                            _ => 0.12,
                        };
                        d.bars[i] = d.bars[i] * 0.55 + wave * 0.45;
                    }
                }
                if should_hide {
                    let _ = KillTimer(hwnd, TIMER_ID);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                } else {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *const WindowCtx;
            if !ptr.is_null() {
                let ctx = &*ptr;
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                if pt_in_rect(&ctx.cancel_rect, x, y) {
                    ctx.engine.cancel_dictation();
                } else if pt_in_rect(&ctx.stop_rect, x, y) {
                    let is_listening = ctx
                        .data
                        .lock()
                        .map(|d| d.phase == CapsulePhase::Listening)
                        .unwrap_or(false);
                    if is_listening {
                        ctx.engine.stop_dictation();
                    }
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
                as *const WindowCtx;
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !ptr.is_null() && !hdc.is_invalid() {
                let ctx = &*ptr;
                paint_capsule(hdc, ctx);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn pt_in_rect(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

fn truncate_for_capsule(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim().replace(['\r', '\n'], " ");
    let mut chars = trimmed.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

unsafe fn draw_capsule_text(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    text: &str,
    rect: &mut RECT,
    max_chars: usize,
) {
    let safe = truncate_for_capsule(text, max_chars);
    if safe.is_empty() {
        return;
    }
    // Null-terminate and avoid DT_END_ELLIPSIS so USER32!DrawTextW never writes past the slice.
    let mut wide: Vec<u16> = safe.encode_utf16().chain(std::iter::once(0)).collect();
    DrawTextW(hdc, &mut wide, rect, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
}

unsafe fn paint_capsule(hdc: windows::Win32::Graphics::Gdi::HDC, ctx: &WindowCtx) {
    let mem_dc = CreateCompatibleDC(hdc);
    let mem_bmp = CreateCompatibleBitmap(hdc, CAPSULE_W, CAPSULE_H);
    let old_bmp = SelectObject(mem_dc, HGDIOBJ(mem_bmp.0));

    let full = RECT {
        left: 0,
        top: 0,
        right: CAPSULE_W,
        bottom: CAPSULE_H,
    };
    let bg_brush = CreateSolidBrush(rgb(0x0a, 0x0a, 0x0a));
    FillRect(mem_dc, &full, bg_brush);

    let border_pen = CreatePen(PS_SOLID, 1, rgb(0x3a, 0x3a, 0x3a));
    let old_pen = SelectObject(mem_dc, HGDIOBJ(border_pen.0));
    let old_brush = SelectObject(mem_dc, HGDIOBJ(bg_brush.0));
    let _ = RoundRect(mem_dc, 0, 0, CAPSULE_W, CAPSULE_H, CAPSULE_H, CAPSULE_H);

    let (phase, message, app_name, bars) = match ctx.data.lock() {
        Ok(d) => (
            d.phase.clone(),
            d.message.clone(),
            d.app_name.clone(),
            d.bars,
        ),
        Err(_) => (CapsulePhase::Idle, None, None, [0.15; 10]),
    };

    // Status dot
    let dot_color = match phase {
        CapsulePhase::Listening | CapsulePhase::Done => rgb(0x22, 0xc5, 0x5e),
        CapsulePhase::Transcribing | CapsulePhase::Cleaning => rgb(0x68, 0xa8, 0x88),
        CapsulePhase::Error => rgb(0xef, 0x44, 0x44),
        CapsulePhase::Idle => rgb(0x88, 0x88, 0x88),
    };
    let dot_brush = CreateSolidBrush(dot_color);
    let dot_pen = CreatePen(PS_SOLID, 1, dot_color);
    SelectObject(mem_dc, HGDIOBJ(dot_brush.0));
    SelectObject(mem_dc, HGDIOBJ(dot_pen.0));
    let _ = Ellipse(mem_dc, 16, 22, 26, 32);

    // Text
    let _ = SetBkMode(mem_dc, TRANSPARENT);
    let title_str = match phase {
        CapsulePhase::Listening => "Listening",
        CapsulePhase::Transcribing => "Transcribing",
        CapsulePhase::Cleaning => "Cleaning",
        CapsulePhase::Done => "Done",
        CapsulePhase::Error => "Error",
        CapsulePhase::Idle => "",
    };
    let sub_str = match phase {
        CapsulePhase::Error => {
            let raw = message.as_deref().unwrap_or("Failed");
            raw.strip_prefix("Groq API error ")
                .unwrap_or(raw)
                .to_string()
        }
        _ => app_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("Active window")
            .to_string(),
    };

    let font_face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    let title_font = CreateFontW(
        17,
        0,
        0,
        0,
        700,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        PCWSTR(font_face.as_ptr()),
    );
    let sub_font = CreateFontW(
        14,
        0,
        0,
        0,
        600,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        PCWSTR(font_face.as_ptr()),
    );

    let old_font = SelectObject(mem_dc, HGDIOBJ(title_font.0));
    SetTextColor(mem_dc, rgb(0xff, 0xff, 0xff));
    let mut title_rc = RECT {
        left: 34,
        top: 9,
        right: 152,
        bottom: 28,
    };
    draw_capsule_text(mem_dc, title_str, &mut title_rc, 16);

    SelectObject(mem_dc, HGDIOBJ(sub_font.0));
    SetTextColor(mem_dc, rgb(0x88, 0x88, 0x88));
    let mut sub_rc = RECT {
        left: 34,
        top: 27,
        right: 152,
        bottom: 45,
    };
    draw_capsule_text(mem_dc, &sub_str, &mut sub_rc, 22);

    // 10 animated waveform bars
    let bar_color = match phase {
        CapsulePhase::Error => rgb(0xef, 0x44, 0x44),
        CapsulePhase::Done => rgb(0x22, 0xc5, 0x5e),
        _ => rgb(0x68, 0xa8, 0x88),
    };
    let bar_brush = CreateSolidBrush(bar_color);
    let bar_pen = CreatePen(PS_SOLID, 1, bar_color);
    SelectObject(mem_dc, HGDIOBJ(bar_brush.0));
    SelectObject(mem_dc, HGDIOBJ(bar_pen.0));
    let wave_left = 158;
    let wave_h = 26.0_f32;
    let center_y = CAPSULE_H / 2;
    for (i, &lvl) in bars.iter().enumerate() {
        let h = ((lvl * wave_h).round() as i32).max(4);
        let x = wave_left + (i as i32) * 7;
        let y = center_y - h / 2;
        let _ = RoundRect(mem_dc, x, y, x + 3, y + h, 3, 3);
    }

    // Stop button (when listening)
    if phase == CapsulePhase::Listening {
        let stop_brush = CreateSolidBrush(rgb(0x68, 0xa8, 0x88));
        let stop_pen = CreatePen(PS_SOLID, 1, rgb(0x68, 0xa8, 0x88));
        SelectObject(mem_dc, HGDIOBJ(stop_brush.0));
        SelectObject(mem_dc, HGDIOBJ(stop_pen.0));
        let r = ctx.stop_rect;
        let _ = Ellipse(mem_dc, r.left, r.top, r.right, r.bottom);

        let sq_brush = CreateSolidBrush(rgb(0x0a, 0x0a, 0x0a));
        let sq_pen = CreatePen(PS_SOLID, 1, rgb(0x0a, 0x0a, 0x0a));
        SelectObject(mem_dc, HGDIOBJ(sq_brush.0));
        SelectObject(mem_dc, HGDIOBJ(sq_pen.0));
        let cx = (r.left + r.right) / 2;
        let cy = (r.top + r.bottom) / 2;
        let _ = RoundRect(mem_dc, cx - 4, cy - 4, cx + 5, cy + 5, 2, 2);

        let _ = DeleteObject(HGDIOBJ(sq_brush.0));
        let _ = DeleteObject(HGDIOBJ(sq_pen.0));
        let _ = DeleteObject(HGDIOBJ(stop_brush.0));
        let _ = DeleteObject(HGDIOBJ(stop_pen.0));
    }

    // Cancel button
    let cancel_brush = CreateSolidBrush(rgb(0x24, 0x24, 0x24));
    let cancel_pen = CreatePen(PS_SOLID, 1, rgb(0x3a, 0x3a, 0x3a));
    SelectObject(mem_dc, HGDIOBJ(cancel_brush.0));
    SelectObject(mem_dc, HGDIOBJ(cancel_pen.0));
    let cr = ctx.cancel_rect;
    let _ = Ellipse(mem_dc, cr.left, cr.top, cr.right, cr.bottom);

    let x_pen = CreatePen(PS_SOLID, 2, rgb(0xcc, 0xcc, 0xcc));
    SelectObject(mem_dc, HGDIOBJ(x_pen.0));
    let ccx = (cr.left + cr.right) / 2;
    let ccy = (cr.top + cr.bottom) / 2;
    let _ = MoveToEx(mem_dc, ccx - 4, ccy - 4, None);
    let _ = LineTo(mem_dc, ccx + 5, ccy + 5);
    let _ = MoveToEx(mem_dc, ccx + 4, ccy - 4, None);
    let _ = LineTo(mem_dc, ccx - 5, ccy + 5);

    let _ = BitBlt(hdc, 0, 0, CAPSULE_W, CAPSULE_H, mem_dc, 0, 0, SRCCOPY);

    // Cleanup GDI objects
    SelectObject(mem_dc, old_font);
    SelectObject(mem_dc, old_pen);
    SelectObject(mem_dc, old_brush);
    SelectObject(mem_dc, old_bmp);

    let _ = DeleteObject(HGDIOBJ(x_pen.0));
    let _ = DeleteObject(HGDIOBJ(cancel_brush.0));
    let _ = DeleteObject(HGDIOBJ(cancel_pen.0));
    let _ = DeleteObject(HGDIOBJ(bar_brush.0));
    let _ = DeleteObject(HGDIOBJ(bar_pen.0));
    let _ = DeleteObject(HGDIOBJ(title_font.0));
    let _ = DeleteObject(HGDIOBJ(sub_font.0));
    let _ = DeleteObject(HGDIOBJ(dot_brush.0));
    let _ = DeleteObject(HGDIOBJ(dot_pen.0));
    let _ = DeleteObject(HGDIOBJ(border_pen.0));
    let _ = DeleteObject(HGDIOBJ(bg_brush.0));
    let _ = DeleteObject(HGDIOBJ(mem_bmp.0));
    let _ = DeleteDC(mem_dc);
}
