//! Owned test content only: never capture unrelated desktop windows during regression.
use super::targets::Target;
use std::{sync::mpsc, thread};
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::*,
    },
};
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut paint);
            let colors = [0x0000ff, 0x00ff00, 0xff0000, 0xffffff];
            for (index, color) in colors.into_iter().enumerate() {
                let brush = CreateSolidBrush(COLORREF(color));
                FillRect(
                    dc,
                    &RECT {
                        left: index as i32 * 160,
                        top: 0,
                        right: (index as i32 + 1) * 160,
                        bottom: 360,
                    },
                    brush,
                );
                let _ = DeleteObject(brush.into());
            }
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
pub struct Fixture {
    pub target: Target,
    hwnd: usize,
    thread: Option<thread::JoinHandle<()>>,
}
impl Fixture {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = thread::spawn(move || unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                lpszClassName: w!("CasualRecordTestFixture"),
                ..Default::default()
            };
            let _ = RegisterClassW(&class);
            let monitors = windows_capture::monitor::Monitor::enumerate().unwrap();
            for monitor in &monitors {
                eprintln!(
                    "MONITOR {:?} {:?}",
                    monitor.name(),
                    super::targets::monitor_rect(*monitor)
                );
            }
            let rect = super::targets::monitor_rect(*monitors.last().unwrap()).unwrap();
            let hwnd = CreateWindowExW(
                WS_EX_APPWINDOW,
                w!("CasualRecordTestFixture"),
                w!("Casual Record · 录制自测色条"),
                WS_POPUP | WS_VISIBLE,
                rect.left + 40,
                rect.top + 40,
                640,
                360,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = tx.send(hwnd.0 as usize);
            SetTimer(Some(hwnd), 1, 33, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
        let hwnd = rx.recv().unwrap();
        thread::sleep(std::time::Duration::from_millis(750));
        Self {
            target: Target {
                id: format!("window:{hwnd}"),
                kind: "window".into(),
                name: "Owned test pattern".into(),
                width: 640,
                height: 360,
                x: 40,
                y: 40,
            },
            hwnd,
            thread: Some(thread),
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.hwnd as *mut _)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
