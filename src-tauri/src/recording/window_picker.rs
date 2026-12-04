//! Native, input-consuming window picker. No global hook or synthesized clicks.
use super::targets::{self, Target};
use std::{
    cell::RefCell,
    sync::atomic::{AtomicBool, Ordering},
};
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
            Gdi::*,
        },
        UI::{
            HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            WindowsAndMessaging::*,
        },
    },
};

static PICKING: AtomicBool = AtomicBool::new(false);
struct Selection {
    candidate: Option<Target>,
    result: Option<Target>,
    windows: Vec<HWND>,
    outlines: Vec<HWND>,
    pressed: bool,
    error: Option<String>,
}
impl Selection {
    fn finish_click(&mut self) -> bool {
        if !std::mem::take(&mut self.pressed) {
            return false;
        }
        self.result = self.candidate.take();
        self.result.is_some()
    }
}
fn contains(rect: RECT, point: POINT) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}
thread_local! {static SELECTION: RefCell<Option<Selection>> = const {RefCell::new(None)};}

fn from_hit(hwnd: HWND) -> Option<Target> {
    if hwnd.0.is_null() {
        return None;
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    if root.0.is_null() {
        return None;
    }
    // Reuse the exact eligibility rules used by the dropdown/recording engine.
    targets::resolve(&format!("window:{}", root.0 as usize)).ok()
}

fn target_at(point: POINT, overlays: &[HWND]) -> Option<Target> {
    // Walk physical z-order. The overlay owns the click but must not be the hit target.
    // WindowFromPoint would just return our overlay; iterating the app list could pick
    // a window behind a non-recordable desktop/menu, so stop at the first real hit.
    let mut current = unsafe { GetTopWindow(None) }.ok()?;
    while !current.0.is_null() {
        if !overlays.contains(&current)
            && unsafe { IsWindowVisible(current) }.as_bool()
            && !unsafe { IsIconic(current) }.as_bool()
        {
            let mut rect = RECT::default();
            let mut cloaked = 0u32;
            let hidden = unsafe {
                DwmGetWindowAttribute(
                    current,
                    windows::Win32::Graphics::Dwm::DWMWA_CLOAKED,
                    &mut cloaked as *mut _ as *mut _,
                    size_of::<u32>() as u32,
                )
            }
            .is_ok()
                && cloaked != 0;
            if !hidden
                && unsafe { GetWindowRect(current, &mut rect) }.is_ok()
                && contains(rect, point)
            {
                return from_hit(current);
            }
        }
        current = match unsafe { GetWindow(current, GW_HWNDNEXT) } {
            Ok(next) => next,
            Err(_) => break,
        };
    }
    None
}

fn update_candidate() {
    SELECTION.with(|state| {
        let mut state = state.borrow_mut();
        let Some(state) = state.as_mut() else {
            return;
        };
        let mut point = POINT::default();
        state.candidate = if unsafe { GetCursorPos(&mut point) }.is_ok() {
            target_at(point, &state.windows)
        } else {
            None
        };
        for hwnd in &state.windows {
            unsafe {
                let _ = InvalidateRect(Some(*hwnd), None, true);
            }
        }
    });
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut client = RECT::default();
    let _ = GetClientRect(hwnd, &mut client);
    // Alpha=1 input windows consume the pick without visibly dimming the desktop.
    FillRect(dc, &client, HBRUSH(GetStockObject(BLACK_BRUSH).0));
    SELECTION.with(|state| {
        let state = state.borrow();
        let Some(state) = state.as_ref() else {
            return;
        };
        if !state.outlines.contains(&hwnd) {
            return;
        }
        let label = RECT {
            left: 20,
            top: 20,
            right: client.right.min(660) - 20,
            bottom: 80,
        };
        let background = CreateSolidBrush(COLORREF(0x202020));
        FillRect(dc, &label, background);
        let _ = DeleteObject(background.into());
        let old_font = SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0xeaeaea));
        let instruction: Vec<u16> = "点击目标窗口 · Esc / 右键取消".encode_utf16().collect();
        let _ = TextOutW(dc, 32, 30, &instruction);
        let name: Vec<u16> = state
            .candidate
            .as_ref()
            .map(|target| target.name.as_str())
            .unwrap_or("将鼠标移到需要录制的窗口")
            .chars()
            .take(60)
            .collect::<String>()
            .encode_utf16()
            .collect();
        let _ = TextOutW(dc, 32, 53, &name);
        SelectObject(dc, old_font);
        let Some(target) = &state.candidate else {
            return;
        };
        let Ok(raw) = targets::handle(&target.id) else {
            return;
        };
        let mut bounds = RECT::default();
        if DwmGetWindowAttribute(
            HWND(raw as *mut _),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut bounds as *mut _ as *mut _,
            size_of::<RECT>() as u32,
        )
        .is_err()
        {
            return;
        }
        let mut origin = POINT::default();
        if !ClientToScreen(hwnd, &mut origin).as_bool() {
            return;
        }
        let pen = CreatePen(PS_SOLID, 3, COLORREF(0x4db6e0));
        let old_pen = SelectObject(dc, pen.into());
        let old_brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
        let _ = Rectangle(
            dc,
            bounds.left - origin.x,
            bounds.top - origin.y,
            bounds.right - origin.x,
            bounds.bottom - origin.y,
        );
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        let _ = DeleteObject(pen.into());
    });
    let _ = EndPaint(hwnd, &ps);
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEMOVE | WM_TIMER => {
            if message == WM_TIMER && super::capture::ensure_desktop().is_err() {
                SELECTION.with(|state| {
                    if let Some(state) = state.borrow_mut().as_mut() {
                        state.error = Some("桌面已锁定，已取消窗口选择。".into());
                    }
                });
                PostQuitMessage(0);
            } else {
                update_candidate();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SELECTION.with(|state| {
                if let Some(state) = state.borrow_mut().as_mut() {
                    state.pressed = true;
                }
            });
            windows::Win32::UI::Input::KeyboardAndMouse::SetCapture(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
            update_candidate();
            let selected = SELECTION.with(|state| {
                let mut state = state.borrow_mut();
                let Some(state) = state.as_mut() else {
                    return false;
                };
                state.finish_click()
            });
            if selected {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_RBUTTONDOWN => LRESULT(0),
        WM_RBUTTONUP | WM_CLOSE => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == 27 => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        // DestroyWindow dispatches messages synchronously; release the RefCell first.
        let state = SELECTION.with(|state| state.borrow_mut().take());
        if let Some(state) = state {
            for hwnd in state.windows {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
        PICKING.store(false, Ordering::Release);
    }
}

pub fn pick() -> Result<Option<Target>, String> {
    super::capture::ensure_desktop()?;
    if PICKING.swap(true, Ordering::AcqRel) {
        return Err("窗口选择已经在进行中。".into());
    }
    let _guard = Guard;
    SELECTION.with(|state| {
        *state.borrow_mut() = Some(Selection {
            candidate: None,
            result: None,
            windows: Vec::new(),
            outlines: Vec::new(),
            pressed: false,
            error: None,
        })
    });
    unsafe {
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
            lpszClassName: w!("CasualRecordWindowPicker"),
            hCursor: LoadCursorW(None, IDC_CROSS).map_err(|e| e.to_string())?,
            ..Default::default()
        };
        let _ = RegisterClassW(&class);
        for monitor in windows_capture::monitor::Monitor::enumerate().map_err(|e| e.to_string())? {
            let rect = targets::monitor_rect(monitor)?;
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                w!("CasualRecordWindowPicker"),
                w!("点击目标窗口 · Esc / 右键取消"),
                WS_POPUP,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                None,
                None,
                None,
                None,
            )
            .map_err(|e| e.to_string())?;
            SELECTION.with(|state| {
                if let Some(state) = state.borrow_mut().as_mut() {
                    state.windows.push(hwnd);
                }
            });
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA)
                .map_err(|e| e.to_string())?;
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            // Opaque ink on a black color-key layer; input remains with the alpha=1
            // overlay below, so the border and instruction never eat the hit test.
            let outline = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE,
                w!("CasualRecordWindowPicker"),
                w!("窗口选择提示"),
                WS_POPUP,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                None,
                None,
                None,
                None,
            )
            .map_err(|e| e.to_string())?;
            SELECTION.with(|state| {
                if let Some(state) = state.borrow_mut().as_mut() {
                    state.windows.push(outline);
                    state.outlines.push(outline);
                }
            });
            SetLayeredWindowAttributes(outline, COLORREF(0), 255, LWA_COLORKEY)
                .map_err(|e| e.to_string())?;
            let _ = ShowWindow(outline, SW_SHOWNOACTIVATE);
        }
        let first = SELECTION
            .with(|state| {
                state
                    .borrow()
                    .as_ref()
                    .and_then(|state| state.windows.first().copied())
            })
            .ok_or("没有可用的显示器。")?;
        let _ = SetForegroundWindow(first);
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(first));
        if SetTimer(Some(first), 1, 40, None) == 0 {
            return Err("无法启动窗口选择。".into());
        }
        update_candidate();
        let mut message = MSG::default();
        loop {
            let status = GetMessageW(&mut message, None, 0, 0).0;
            if status == -1 {
                return Err("窗口选择消息循环异常。".into());
            }
            if status == 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    SELECTION.with(|state| {
        let mut state = state.borrow_mut();
        let state = state.as_mut().ok_or("窗口选择已结束。")?;
        if let Some(error) = state.error.take() {
            return Err(error);
        }
        // Resolve once more; a window can disappear between hover and mouse-up.
        state
            .result
            .take()
            .map(|target| targets::resolve(&target.id))
            .transpose()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_and_null_are_not_recording_windows() {
        assert!(from_hit(HWND::default()).is_none());
        assert!(from_hit(unsafe { GetDesktopWindow() }).is_none());
    }
    #[test]
    fn physical_hit_bounds_support_negative_monitors() {
        let rect = RECT {
            left: -1600,
            top: -200,
            right: -200,
            bottom: 900,
        };
        assert!(contains(rect, POINT { x: -1600, y: -200 }));
        assert!(contains(rect, POINT { x: -201, y: 899 }));
        assert!(!contains(rect, POINT { x: -200, y: 20 }));
        assert!(!contains(rect, POINT { x: -1601, y: 20 }));
        assert!(!contains(rect, POINT { x: -500, y: 900 }));
    }
    #[test]
    fn initial_button_release_is_not_a_new_pick() {
        let mut state = Selection {
            candidate: Some(Target {
                id: "window:123".into(),
                kind: "window".into(),
                name: "Test".into(),
                width: 640,
                height: 360,
                x: 0,
                y: 0,
            }),
            result: None,
            windows: Vec::new(),
            outlines: Vec::new(),
            pressed: false,
            error: None,
        };
        assert!(!state.finish_click());
        assert!(state.result.is_none());
        state.pressed = true;
        assert!(state.finish_click());
        assert_eq!(state.result.as_ref().unwrap().id, "window:123");
        assert!(!state.finish_click());
    }
    #[test]
    fn clicking_empty_desktop_does_not_finish_selection() {
        let mut state = Selection {
            candidate: None,
            result: None,
            windows: Vec::new(),
            outlines: Vec::new(),
            pressed: true,
            error: None,
        };
        assert!(!state.finish_click());
        assert!(state.result.is_none());
        assert!(!state.pressed);
    }
}
