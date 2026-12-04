//! A small native overlay uses physical monitor pixels, including negative monitor origins.
use super::targets::{Crop, Target};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
static PICKING: AtomicBool = AtomicBool::new(false);
struct PickerGuard;
impl Drop for PickerGuard {
    fn drop(&mut self) {
        PICKING.store(false, Ordering::Release);
    }
}
unsafe fn clamped(hwnd: HWND, lparam: LPARAM) -> (i32, i32) {
    let mut rect = RECT::default();
    let _ = GetClientRect(hwnd, &mut rect);
    let (x, y) = point(lparam);
    (x.clamp(0, rect.right), y.clamp(0, rect.bottom))
}
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        UI::{
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus},
            WindowsAndMessaging::*,
        },
    },
};
struct Selection {
    start: Option<(i32, i32)>,
    end: (i32, i32),
    result: Option<Crop>,
}
thread_local! {static SELECTION:RefCell<Option<Selection>>=const {RefCell::new(None)};}
fn point(l: LPARAM) -> (i32, i32) {
    (
        (l.0 as u16 as i16) as i32,
        ((l.0 >> 16) as u16 as i16) as i32,
    )
}
unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            SELECTION.with(|s| {
                if let Some(s) = s.borrow_mut().as_mut() {
                    s.start = Some(clamped(hwnd, lparam));
                    s.end = clamped(hwnd, lparam);
                }
            });
            SetCapture(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            SELECTION.with(|s| {
                if let Some(s) = s.borrow_mut().as_mut() {
                    s.end = clamped(hwnd, lparam);
                }
            });
            let _ = InvalidateRect(Some(hwnd), None, true);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            SELECTION.with(|s| {
                if let Some(s) = s.borrow_mut().as_mut() {
                    if let Some((x, y)) = s.start {
                        let (a, b) = clamped(hwnd, lparam);
                        let width = (a - x).unsigned_abs();
                        let height = (b - y).unsigned_abs();
                        if width >= 2 && height >= 2 {
                            s.result = Some(Crop {
                                x: x.min(a) as u32,
                                y: y.min(b) as u32,
                                width,
                                height,
                            });
                        }
                    }
                }
            });
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == 27 => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_CLOSE => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut paint);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            FillRect(dc, &rect, HBRUSH(GetStockObject(BLACK_BRUSH).0));
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xffffff));
            let text: Vec<u16> = "拖动鼠标框选录制区域 · Esc 取消".encode_utf16().collect();
            let _ = TextOutW(dc, 24, 24, &text);
            SELECTION.with(|s| {
                if let Some(s) = s.borrow().as_ref() {
                    if let Some((x, y)) = s.start {
                        let (a, b) = s.end;
                        let pen = CreatePen(PS_SOLID, 2, COLORREF(0x4db6e0));
                        let old = SelectObject(dc, pen.into());
                        let brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
                        let _ = Rectangle(dc, x.min(a), y.min(b), x.max(a), y.max(b));
                        let size: Vec<u16> =
                            format!("{} × {}", (a - x).unsigned_abs(), (b - y).unsigned_abs())
                                .encode_utf16()
                                .collect();
                        let _ = TextOutW(dc, x.min(a) + 8, y.min(b) + 8, &size);
                        SelectObject(dc, old);
                        SelectObject(dc, brush);
                        let _ = DeleteObject(pen.into());
                    }
                }
            });
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
pub fn pick(target: &Target) -> Result<Option<Crop>, String> {
    if target.kind != "screen" {
        return Err("区域录制需要选择显示器。".into());
    }
    super::capture::ensure_desktop()?;
    if PICKING.swap(true, Ordering::AcqRel) {
        return Err("已经有一个区域选择正在进行。".into());
    }
    let _guard = PickerGuard;
    SELECTION.with(|s| {
        *s.borrow_mut() = Some(Selection {
            start: None,
            end: (0, 0),
            result: None,
        })
    });
    unsafe {
        use windows::Win32::UI::HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        struct Dpi(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT);
        impl Drop for Dpi {
            fn drop(&mut self) {
                unsafe {
                    SetThreadDpiAwarenessContext(self.0);
                }
            }
        }
        let _dpi = Dpi(SetThreadDpiAwarenessContext(
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        ));
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("CasualRecordRegion"),
            hCursor: LoadCursorW(None, IDC_CROSS).map_err(|e| e.to_string())?,
            ..Default::default()
        };
        let _ = RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            w!("CasualRecordRegion"),
            w!("框选录制区域"),
            WS_POPUP,
            target.x,
            target.y,
            target.width as i32,
            target.height as i32,
            None,
            None,
            None,
            None,
        )
        .map_err(|e| e.to_string())?;
        if let Err(e) = SetLayeredWindowAttributes(hwnd, COLORREF(0), 115, LWA_ALPHA) {
            let _ = DestroyWindow(hwnd);
            return Err(e.to_string());
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let _ = DestroyWindow(hwnd);
    }
    Ok(SELECTION.with(|s| s.borrow_mut().take().and_then(|s| s.result)))
}
