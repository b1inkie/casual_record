//! Persistent physical-pixel region indicator. The aperture is a real window-region
//! hole: clicks reach the captured application, only the title/border belong to us.
use super::targets::{self, Crop, Target};
use serde::Serialize;
use std::{
    cell::RefCell,
    sync::{mpsc, Mutex},
    thread,
    time::Duration,
};
use tauri::Emitter;
use windows::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        UI::{
            HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
            WindowsAndMessaging::*,
        },
    },
};
// A wider input rim keeps edges easy to grab; painting uses a thin inner outline.
const BORDER: i32 = 6;
const TITLE: i32 = 28;
const MIN_TITLE_WIDTH: i32 = 180;
const MIN_CROP: i64 = 2;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    None,
    Move,
    Close,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}
fn resize_edges(hit: Hit) -> (bool, bool, bool, bool) {
    (
        matches!(hit, Hit::Left | Hit::TopLeft | Hit::BottomLeft),
        matches!(hit, Hit::Right | Hit::TopRight | Hit::BottomRight),
        matches!(hit, Hit::Top | Hit::TopLeft | Hit::TopRight),
        matches!(hit, Hit::Bottom | Hit::BottomLeft | Hit::BottomRight),
    )
}
fn pointer_for(hit: Hit) -> windows::core::PCWSTR {
    match hit {
        Hit::Move => IDC_SIZEALL,
        Hit::Close => IDC_HAND,
        Hit::Left | Hit::Right => IDC_SIZEWE,
        Hit::Top | Hit::Bottom => IDC_SIZENS,
        Hit::TopLeft | Hit::BottomRight => IDC_SIZENWSE,
        Hit::TopRight | Hit::BottomLeft => IDC_SIZENESW,
        Hit::None => IDC_ARROW,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Header {
    Above,
    Below,
    Inside,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    hole_x: i32,
    hole_y: i32,
    header_y: i32,
    header: Header,
}
fn layout(target: &Target, crop: Crop) -> Layout {
    let content_width = crop.width as i32 + 2 * BORDER;
    let width = content_width.max(MIN_TITLE_WIDTH.min(target.width as i32 + 2 * BORDER));
    let side_pad = (width - content_width) / 2;
    let above = crop.y >= (TITLE + BORDER) as u32;
    let below = target
        .height
        .saturating_sub(crop.y.saturating_add(crop.height))
        >= (TITLE + BORDER) as u32;
    let header = if above {
        Header::Above
    } else if below {
        Header::Below
    } else {
        Header::Inside
    };
    let left = target.x + crop.x as i32;
    let top = target.y + crop.y as i32;
    let (y, hole_y, header_y, height) = match header {
        Header::Above => (
            top - TITLE - BORDER,
            TITLE + BORDER,
            0,
            crop.height as i32 + TITLE + 2 * BORDER,
        ),
        Header::Below => (
            top - BORDER,
            BORDER,
            BORDER + crop.height as i32 + BORDER,
            crop.height as i32 + TITLE + 2 * BORDER,
        ),
        // The title overlays the top of a full-height selection; it must not shift the crop.
        Header::Inside => (
            top - BORDER,
            BORDER,
            BORDER,
            crop.height as i32 + 2 * BORDER,
        ),
    };
    let x = (left - side_pad - BORDER).clamp(
        target.x - BORDER,
        target.x + target.width as i32 + BORDER - width,
    );
    Layout {
        x,
        y,
        width,
        height,
        hole_x: left - x,
        hole_y,
        header_y,
        header,
    }
}
fn header_rect(l: Layout) -> RECT {
    RECT {
        left: 0,
        top: l.header_y,
        // Keep the close button clear of the top-right grip when the title is inside.
        right: if l.header == Header::Inside {
            l.width - 2 * BORDER
        } else {
            l.width
        },
        bottom: l.header_y + TITLE,
    }
}
fn contains(rect: RECT, p: POINT) -> bool {
    p.x >= rect.left && p.x < rect.right && p.y >= rect.top && p.y < rect.bottom
}
fn handles(target: &Target, crop: Crop, l: Layout) -> [(Hit, RECT); 8] {
    let (left, top) = (l.hole_x, l.hole_y);
    let (right, bottom) = (left + crop.width as i32, top + crop.height as i32);
    let (min_x, min_y) = ((target.x - l.x).max(0), (target.y - l.y).max(0));
    let max_x = (target.x + target.width as i32 - l.x).min(l.width);
    let max_y = (target.y + target.height as i32 - l.y).min(l.height);
    let (w, h) = (BORDER.min(max_x - min_x), BORDER.min(max_y - min_y));
    [
        (Hit::TopLeft, left - BORDER, top - BORDER),
        (Hit::TopRight, right, top - BORDER),
        (Hit::BottomLeft, left - BORDER, bottom),
        (Hit::BottomRight, right, bottom),
        (Hit::Left, left - BORDER, (top + bottom - h) / 2),
        (Hit::Right, right, (top + bottom - h) / 2),
        (Hit::Top, (left + right - w) / 2, top - BORDER),
        (Hit::Bottom, (left + right - w) / 2, bottom),
    ]
    .map(|(hit, x, y)| {
        // Edge/corner grips remain reachable even when the selection touches a monitor edge.
        let x = x.clamp(min_x, max_x - w);
        let y = y.clamp(min_y, max_y - h);
        (
            hit,
            RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
        )
    })
}
fn hit_test(target: &Target, crop: Crop, p: POINT, locked: bool) -> Hit {
    if locked {
        return Hit::None;
    }
    let l = layout(target, crop);
    let header = header_rect(l);
    if contains(header, p) && p.x >= header.right - 28 {
        return Hit::Close;
    }
    if let Some((hit, _)) = handles(target, crop, l)
        .into_iter()
        .find(|(_, rect)| contains(*rect, p))
    {
        return hit;
    }
    let (left, top) = (l.hole_x, l.hole_y);
    let (right, bottom) = (left + crop.width as i32, top + crop.height as i32);
    let inner = RECT {
        left,
        top,
        right,
        bottom,
    };
    let outer = RECT {
        left: left - BORDER,
        top: top - BORDER,
        right: right + BORDER,
        bottom: bottom + BORDER,
    };
    if contains(outer, p) && !contains(inner, p) {
        let near_left = p.x < left + 12;
        let near_right = p.x >= right - 12;
        let near_top = p.y < top + 12;
        let near_bottom = p.y >= bottom - 12;
        let horizontal = if near_left && (!near_right || (p.x - left).abs() <= (p.x - right).abs())
        {
            -1
        } else if near_right {
            1
        } else {
            0
        };
        let vertical = if near_top && (!near_bottom || (p.y - top).abs() <= (p.y - bottom).abs()) {
            -1
        } else if near_bottom {
            1
        } else {
            0
        };
        return match (horizontal, vertical) {
            (-1, -1) => Hit::TopLeft,
            (1, -1) => Hit::TopRight,
            (-1, 1) => Hit::BottomLeft,
            (1, 1) => Hit::BottomRight,
            (-1, _) => Hit::Left,
            (1, _) => Hit::Right,
            (_, -1) => Hit::Top,
            (_, 1) => Hit::Bottom,
            _ => Hit::None,
        };
    }
    if contains(header, p) {
        Hit::Move
    } else {
        Hit::None
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionUpdate {
    pub target_id: String,
    pub crop: Option<Crop>,
}
struct Frame {
    hwnd: HWND,
    target: Target,
    crop: Crop,
    drag: Option<(POINT, Crop, Hit)>,
    locked: bool,
    app: tauri::AppHandle,
}
thread_local! {static FRAME:RefCell<Option<Frame>>=const{RefCell::new(None)};}
enum Action {
    Show(Target, Crop),
    Clear,
    Freeze(String),
    Thaw,
}
struct Request {
    action: Action,
    reply: mpsc::SyncSender<Result<Option<Crop>, String>>,
}
#[derive(Default)]
pub struct Frames {
    sender: Mutex<Option<mpsc::Sender<Request>>>,
}
impl Frames {
    fn request(&self, action: Action) -> Result<Option<Crop>, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.sender
            .lock()
            .unwrap()
            .as_ref()
            .ok_or("区域边框尚未就绪。")?
            .send(Request { action, reply: tx })
            .map_err(|_| "区域边框线程已退出。")?;
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|_| "区域边框响应超时。")?
    }
    pub fn show(&self, target: Target, crop: Crop) -> Result<Option<Crop>, String> {
        self.request(Action::Show(target, crop))
    }
    pub fn clear(&self) -> Result<(), String> {
        self.request(Action::Clear).map(|_| ())
    }
    pub fn freeze(&self, target: String) -> Result<Option<Crop>, String> {
        self.request(Action::Freeze(target))
    }
    pub fn thaw(&self) {
        let _ = self.request(Action::Thaw);
    }
}
// Keep the selected content fixed in size, and clamp movement to its monitor.
fn moved(target: &Target, crop: Crop, dx: i32, dy: i32) -> Crop {
    Crop {
        x: (i64::from(crop.x) + i64::from(dx))
            .clamp(0, i64::from(target.width.saturating_sub(crop.width))) as u32,
        y: (i64::from(crop.y) + i64::from(dy))
            .clamp(0, i64::from(target.height.saturating_sub(crop.height))) as u32,
        ..crop
    }
}
fn resized(target: &Target, crop: Crop, hit: Hit, dx: i32, dy: i32) -> Crop {
    let (resize_left, resize_right, resize_top, resize_bottom) = resize_edges(hit);
    let (mut left, mut top) = (i64::from(crop.x), i64::from(crop.y));
    let (mut right, mut bottom) = (left + i64::from(crop.width), top + i64::from(crop.height));
    if resize_left {
        left = (left + i64::from(dx)).clamp(0, right - MIN_CROP);
    }
    if resize_right {
        right = (right + i64::from(dx)).clamp(left + MIN_CROP, i64::from(target.width));
    }
    if resize_top {
        top = (top + i64::from(dy)).clamp(0, bottom - MIN_CROP);
    }
    if resize_bottom {
        bottom = (bottom + i64::from(dy)).clamp(top + MIN_CROP, i64::from(target.height));
    }
    Crop {
        x: left as u32,
        y: top as u32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    }
}
fn freeze_match(selected: &str, target: &str, locked: bool) -> Result<bool, String> {
    if locked {
        return Err("区域正在录制中，不能重复启动录制。".into());
    }
    Ok(selected == target)
}
fn emit(frame: &Frame, crop: Option<Crop>) {
    let _ = frame.app.emit(
        "recorder-region",
        RegionUpdate {
            target_id: frame.target.id.clone(),
            crop,
        },
    );
}
// A selected, draggable frame must be visible to normal desktop/remote viewers.
// Exclude it only while recording, then explicitly restore WDA_NONE on stop/error.
unsafe fn set_recording_visibility(hwnd: HWND, recording: bool) -> Result<(), String> {
    if recording {
        let mut affinity = 0;
        let excluded = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok()
            && GetWindowDisplayAffinity(hwnd, &mut affinity).is_ok()
            && affinity == WDA_EXCLUDEFROMCAPTURE.0;
        if !excluded {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return Ok(());
        }
    } else {
        SetWindowDisplayAffinity(hwnd, WDA_NONE)
            .map_err(|e| format!("无法恢复区域边框显示：{e}"))?;
    }
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    let _ = InvalidateRect(Some(hwnd), None, true);
    Ok(())
}
unsafe fn frame_region(target: &Target, crop: Crop) -> Result<HRGN, String> {
    let l = layout(target, crop);
    // Shape only the outline/title/grips, not the unused space around a narrow crop.
    let outer = CreateRectRgn(
        l.hole_x - BORDER,
        l.hole_y - BORDER,
        l.hole_x + crop.width as i32 + BORDER,
        l.hole_y + crop.height as i32 + BORDER,
    );
    let hole = CreateRectRgn(
        l.hole_x,
        l.hole_y,
        l.hole_x + crop.width as i32,
        l.hole_y + crop.height as i32,
    );
    if outer.0.is_null() || hole.0.is_null() {
        let _ = DeleteObject(outer.into());
        let _ = DeleteObject(hole.into());
        return Err("无法创建区域边框。".into());
    }
    let result = CombineRgn(Some(outer), Some(outer), Some(hole), RGN_DIFF);
    let _ = DeleteObject(hole.into());
    if result == RGN_ERROR {
        let _ = DeleteObject(outer.into());
        return Err("无法裁切区域边框。".into());
    }
    for rect in std::iter::once(header_rect(l))
        .chain(handles(target, crop, l).into_iter().map(|(_, rect)| rect))
    {
        let part = CreateRectRgn(rect.left, rect.top, rect.right, rect.bottom);
        if part.0.is_null() {
            let _ = DeleteObject(outer.into());
            return Err("无法创建选区调整手柄。".into());
        }
        let result = CombineRgn(Some(outer), Some(outer), Some(part), RGN_OR);
        let _ = DeleteObject(part.into());
        if result == RGN_ERROR {
            let _ = DeleteObject(outer.into());
            return Err("无法合并选区调整手柄。".into());
        }
    }
    Ok(outer)
}
unsafe fn position(frame: &Frame) -> Result<(), String> {
    let l = layout(&frame.target, frame.crop);
    SetWindowPos(
        frame.hwnd,
        Some(HWND_TOPMOST),
        l.x,
        l.y,
        l.width,
        l.height,
        SWP_NOACTIVATE,
    )
    .map_err(|e| e.to_string())?;
    let region = frame_region(&frame.target, frame.crop)?;
    if SetWindowRgn(frame.hwnd, Some(region), true) == 0 {
        let _ = DeleteObject(region.into());
        return Err("无法裁切区域边框。".into());
    }
    let _ = InvalidateRect(Some(frame.hwnd), None, true);
    Ok(())
}
unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SETCURSOR => {
            let mut point = POINT::default();
            let mut cursor = IDC_ARROW;
            if GetCursorPos(&mut point).is_ok() && ScreenToClient(hwnd, &mut point).as_bool() {
                FRAME.with(|state| {
                    if let Some(f) = state.borrow().as_ref() {
                        let hit = if f.locked {
                            Hit::None
                        } else {
                            f.drag
                                .map(|(_, _, hit)| hit)
                                .unwrap_or_else(|| hit_test(&f.target, f.crop, point, false))
                        };
                        cursor = pointer_for(hit);
                    }
                });
            }
            SetCursor(LoadCursorW(None, cursor).ok());
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            let point = POINT {
                x: lparam.0 as u16 as i16 as i32,
                y: (lparam.0 >> 16) as u16 as i16 as i32,
            };
            let mut hit = Hit::None;
            let mut capture = false;
            FRAME.with(|state| {
                if let Some(f) = state.borrow_mut().as_mut() {
                    hit = hit_test(&f.target, f.crop, point, f.locked);
                    if !matches!(hit, Hit::None | Hit::Close) {
                        let mut start = POINT::default();
                        if GetCursorPos(&mut start).is_ok() {
                            f.drag = Some((start, f.crop, hit));
                            capture = true;
                        }
                    }
                }
            });
            if hit == Hit::Close {
                clear(true);
            } else if capture {
                SetCursor(LoadCursorW(None, pointer_for(hit)).ok());
                SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let changed = FRAME.with(|state| {
                let mut state = state.borrow_mut();
                let f = state.as_mut()?;
                if f.locked {
                    return None;
                }
                let (start, crop, hit) = f.drag?;
                let mut p = POINT::default();
                GetCursorPos(&mut p).ok()?;
                let next = if hit == Hit::Move {
                    moved(&f.target, crop, p.x - start.x, p.y - start.y)
                } else {
                    resized(&f.target, crop, hit, p.x - start.x, p.y - start.y)
                };
                if (next.x, next.y, next.width, next.height)
                    == (f.crop.x, f.crop.y, f.crop.width, f.crop.height)
                {
                    return None;
                }
                f.crop = next;
                SetCursor(LoadCursorW(None, pointer_for(hit)).ok());
                Some(f.hwnd)
            });
            // SetWindowPos/painting can dispatch synchronously: never hold RefCell across them.
            if changed.is_some() {
                reposition();
            }
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            let had = FRAME.with(|s| {
                s.borrow_mut()
                    .as_mut()
                    .is_some_and(|f| f.drag.take().is_some())
            });
            if msg == WM_LBUTTONUP {
                let _ = ReleaseCapture();
            }
            if had {
                FRAME.with(|s| {
                    if let Some(f) = s.borrow().as_ref() {
                        emit(f, Some(f.crop));
                    }
                });
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            clear(true);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let brush = CreateSolidBrush(COLORREF(0x202020));
            FillRect(dc, &rect, brush);
            let _ = DeleteObject(brush.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xeaeaea));
            let font = SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
            FRAME.with(|s| {
                if let Some(f) = s.borrow().as_ref() {
                    let l = layout(&f.target, f.crop);
                    let header = header_rect(l);
                    let (left, top) = (l.hole_x, l.hole_y);
                    let (right, bottom) = (left + f.crop.width as i32, top + f.crop.height as i32);
                    let gold = CreateSolidBrush(COLORREF(0x4db6e0));
                    for line in [
                        RECT {
                            left: left - 2,
                            top: top - 2,
                            right: right + 2,
                            bottom: top,
                        },
                        RECT {
                            left: left - 2,
                            top: bottom,
                            right: right + 2,
                            bottom: bottom + 2,
                        },
                        RECT {
                            left: left - 2,
                            top,
                            right: left,
                            bottom,
                        },
                        RECT {
                            left: right,
                            top,
                            right: right + 2,
                            bottom,
                        },
                    ] {
                        FillRect(dc, &line, gold);
                    }
                    if !f.locked {
                        for (_, grip) in handles(&f.target, f.crop, l) {
                            FillRect(dc, &grip, gold);
                        }
                    }
                    let _ = DeleteObject(gold.into());
                    let label = format!(
                        "录制区域  {} × {} · {}",
                        f.crop.width,
                        f.crop.height,
                        if f.locked {
                            "录制中 · 已锁定"
                        } else {
                            "拖标题移动 · 拖边角缩放"
                        }
                    );
                    let text: Vec<u16> = label.encode_utf16().collect();
                    let clip = SaveDC(dc);
                    IntersectClipRect(dc, 8, header.top, header.right - 32, header.bottom);
                    let _ = TextOutW(dc, 8, header.top + 7, &text);
                    let _ = RestoreDC(dc, clip);
                    if !f.locked {
                        let _ = TextOutW(dc, header.right - 21, header.top + 7, &[0x00d7]);
                    }
                }
            });
            SelectObject(dc, font);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
fn reposition() {
    // Reentrant callbacks may paint; temporarily extract state, then restore it.
    let frame = FRAME.with(|s| s.borrow_mut().take());
    if let Some(frame) = frame {
        unsafe {
            let _ = position(&frame);
        }
        FRAME.with(|s| *s.borrow_mut() = Some(frame));
    }
}
fn clear(notify: bool) {
    let frame = FRAME.with(|s| {
        let mut s = s.borrow_mut();
        if s.as_ref().is_some_and(|f| f.locked) {
            return None;
        }
        s.take()
    });
    if let Some(frame) = frame {
        if notify {
            emit(&frame, None);
        }
        unsafe {
            let _ = DestroyWindow(frame.hwnd);
        }
    }
}
pub fn install(app: tauri::AppHandle, frames: &Frames) {
    let (tx, rx) = mpsc::channel::<Request>();
    *frames.sender.lock().unwrap() = Some(tx);
    thread::spawn(move || unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("CasualRecordRegionFrame"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        let _ = RegisterClassW(&class);
        loop {
            match rx.recv_timeout(Duration::from_millis(10)) {
                Ok(request) => {
                    let result = (|| -> Result<Option<Crop>, String> {
                        match request.action {
                            Action::Show(target, crop) => {
                                if FRAME.with(|s| s.borrow().as_ref().is_some_and(|f| f.locked)) {
                                    return Err("录制中不能更改区域。".into());
                                }
                                targets::validate_crop(crop, &target)?;
                                clear(false);
                                let hwnd = CreateWindowExW(
                                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                                    w!("CasualRecordRegionFrame"),
                                    w!("录制区域"),
                                    WS_POPUP,
                                    0,
                                    0,
                                    0,
                                    0,
                                    None,
                                    None,
                                    None,
                                    None,
                                )
                                .map_err(|e| e.to_string())?;
                                let frame = Frame {
                                    hwnd,
                                    target,
                                    crop,
                                    drag: None,
                                    locked: false,
                                    app: app.clone(),
                                };
                                if let Err(e) = position(&frame) {
                                    let _ = DestroyWindow(hwnd);
                                    return Err(e);
                                }
                                FRAME.with(|s| *s.borrow_mut() = Some(frame));
                                if let Err(error) = set_recording_visibility(hwnd, false) {
                                    clear(false);
                                    return Err(error);
                                }
                                Ok(Some(crop))
                            }
                            Action::Clear => {
                                clear(false);
                                Ok(None)
                            }
                            Action::Freeze(target) => {
                                let info =
                                    FRAME.with(|s| -> Result<Option<(Crop, HWND)>, String> {
                                        let mut s = s.borrow_mut();
                                        let Some(f) = s.as_mut() else { return Ok(None) };
                                        if !freeze_match(&f.target.id, &target, f.locked)? {
                                            return Ok(None);
                                        }
                                        f.locked = true;
                                        f.drag = None;
                                        Ok(Some((f.crop, f.hwnd)))
                                    })?;
                                if let Some((crop, hwnd)) = info {
                                    let _ = ReleaseCapture();
                                    set_recording_visibility(hwnd, true)?;
                                    Ok(Some(crop))
                                } else {
                                    Ok(None)
                                }
                            }
                            Action::Thaw => {
                                let hwnd = FRAME.with(|s| {
                                    let mut s = s.borrow_mut();
                                    let f = s.as_mut()?;
                                    f.locked = false;
                                    Some(f.hwnd)
                                });
                                if let Some(hwnd) = hwnd {
                                    set_recording_visibility(hwnd, false)?;
                                }
                                Ok(None)
                            }
                        }
                    })();
                    let _ = request.reply.send(result);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    FRAME.with(|s| {
                        if let Some(f) = s.borrow_mut().as_mut() {
                            f.locked = false;
                        }
                    });
                    clear(false);
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Target {
        Target {
            id: "test".into(),
            kind: "screen".into(),
            name: "test".into(),
            x: -1920,
            y: -100,
            width: 1920,
            height: 1080,
        }
    }

    #[test]
    fn selected_and_restored_frames_are_visible_without_capture_exclusion() {
        unsafe extern "system" fn test_proc(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
        ) -> LRESULT {
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        struct Window(HWND);
        impl Drop for Window {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(test_proc),
                lpszClassName: w!("CasualRegionFrameVisibilityTest"),
                ..Default::default()
            };
            let _ = RegisterClassW(&class);
            // Offscreen, non-activating test window: never move/capture a user's window.
            let window = Window(
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    w!("CasualRegionFrameVisibilityTest"),
                    w!("录制区域 · 测试"),
                    WS_POPUP,
                    -32000,
                    -32000,
                    320,
                    220,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap(),
            );
            set_recording_visibility(window.0, false).unwrap();
            let mut affinity = u32::MAX;
            GetWindowDisplayAffinity(window.0, &mut affinity).unwrap();
            assert_eq!(affinity, WDA_NONE.0);
            assert!(IsWindowVisible(window.0).as_bool());
            set_recording_visibility(window.0, true).unwrap();
            if IsWindowVisible(window.0).as_bool() {
                GetWindowDisplayAffinity(window.0, &mut affinity).unwrap();
                assert_eq!(affinity, WDA_EXCLUDEFROMCAPTURE.0);
            }
            // Stop/error thaw must clear exclusion as well as re-show the frame.
            for _ in 0..2 {
                set_recording_visibility(window.0, false).unwrap();
                GetWindowDisplayAffinity(window.0, &mut affinity).unwrap();
                assert_eq!(affinity, WDA_NONE.0);
                assert!(IsWindowVisible(window.0).as_bool());
            }
        }
    }

    #[test]
    fn move_clamps_to_monitor_and_keeps_size() {
        let crop = Crop {
            x: 400,
            y: 200,
            width: 640,
            height: 480,
        };
        let result = moved(&target(), crop, -999, 9999);
        assert_eq!(
            (result.x, result.y, result.width, result.height),
            (0, 600, 640, 480)
        );
        let result = moved(&target(), crop, 120, -100);
        assert_eq!((result.x, result.y), (520, 100));
    }

    fn crop(x: u32, y: u32, width: u32, height: u32) -> Crop {
        Crop {
            x,
            y,
            width,
            height,
        }
    }
    #[test]
    fn all_eight_handles_resize_only_the_requested_edges() {
        let crop = crop(400, 200, 640, 480);
        for (hit, expected) in [
            (Hit::Left, (520, 200, 520, 480)),
            (Hit::Right, (400, 200, 760, 480)),
            (Hit::Top, (400, 100, 640, 580)),
            (Hit::Bottom, (400, 200, 640, 380)),
            (Hit::TopLeft, (520, 100, 520, 580)),
            (Hit::TopRight, (400, 100, 760, 580)),
            (Hit::BottomLeft, (520, 200, 520, 380)),
            (Hit::BottomRight, (400, 200, 760, 380)),
        ] {
            let result = resized(&target(), crop, hit, 120, -100);
            assert_eq!(
                (result.x, result.y, result.width, result.height),
                expected,
                "{hit:?}"
            );
        }
    }
    #[test]
    fn resizing_clamps_to_monitor_and_never_inverts_or_loses_the_opposite_anchor() {
        let target = target();
        for crop in [
            crop(400, 200, 640, 480),
            crop(0, 0, 1920, 1080),
            crop(1918, 1078, 2, 2),
        ] {
            for hit in [
                Hit::Left,
                Hit::Right,
                Hit::Top,
                Hit::Bottom,
                Hit::TopLeft,
                Hit::TopRight,
                Hit::BottomLeft,
                Hit::BottomRight,
            ] {
                for dx in [i32::MIN, -2000, 0, 2000, i32::MAX] {
                    for dy in [i32::MIN, -2000, 0, 2000, i32::MAX] {
                        let result = resized(&target, crop, hit, dx, dy);
                        assert!(
                            targets::validate_crop(result, &target).is_ok(),
                            "{hit:?} {dx} {dy}"
                        );
                        let (left, right, top, bottom) = resize_edges(hit);
                        if left {
                            assert_eq!(result.x + result.width, crop.x + crop.width);
                        }
                        if right {
                            assert_eq!(result.x, crop.x);
                        }
                        if top {
                            assert_eq!(result.y + result.height, crop.y + crop.height);
                        }
                        if bottom {
                            assert_eq!(result.y, crop.y);
                        }
                        if !left && !right {
                            assert_eq!((result.x, result.width), (crop.x, crop.width));
                        }
                        if !top && !bottom {
                            assert_eq!((result.y, result.height), (crop.y, crop.height));
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn grips_title_close_and_capture_hole_have_distinct_hit_targets() {
        let target = target();
        for crop in [
            crop(400, 200, 640, 480),
            crop(0, 0, 1920, 1080),
            crop(0, 0, 64, 48),
            crop(1856, 1032, 64, 48),
        ] {
            let l = layout(&target, crop);
            for (expected, grip) in handles(&target, crop, l) {
                let point = POINT {
                    x: (grip.left + grip.right) / 2,
                    y: (grip.top + grip.bottom) / 2,
                };
                assert_eq!(hit_test(&target, crop, point, false), expected);
                assert_eq!(hit_test(&target, crop, point, true), Hit::None);
                assert!(l.x + grip.left >= target.x && l.y + grip.top >= target.y);
                assert!(l.x + grip.right <= target.x + target.width as i32);
                assert!(l.y + grip.bottom <= target.y + target.height as i32);
            }
            let header = header_rect(l);
            let center_y = header.top + TITLE / 2;
            for (x, expected) in [
                (header.right - 14, Hit::Close),
                (header.right / 2, Hit::Move),
            ] {
                let point = POINT { x, y: center_y };
                assert_eq!(hit_test(&target, crop, point, false), expected);
            }
            let center = POINT {
                x: l.hole_x + crop.width as i32 / 2,
                y: l.hole_y + crop.height as i32 / 2,
            };
            assert_eq!(hit_test(&target, crop, center, false), Hit::None);
        }
    }
    #[test]
    fn native_window_region_keeps_content_click_through_and_grips_interactive() {
        let target = target();
        let crop = crop(400, 200, 64, 48);
        let l = layout(&target, crop);
        unsafe {
            let region = frame_region(&target, crop).unwrap();
            assert!(!PtInRegion(region, l.hole_x + 32, l.hole_y + 24).as_bool());
            assert!(!PtInRegion(region, 0, l.hole_y + 24).as_bool());
            let title = header_rect(l);
            assert!(PtInRegion(region, title.right / 2, title.top + TITLE / 2).as_bool());
            for (_, grip) in handles(&target, crop, l) {
                let x = (grip.left + grip.right) / 2;
                let y = (grip.top + grip.bottom) / 2;
                assert!(PtInRegion(region, x, y).as_bool());
            }
            let _ = DeleteObject(region.into());
        }
    }
    #[test]
    fn resizing_keeps_the_aperture_exact_as_title_changes_sides() {
        let target = target();
        let original = crop(400, 200, 640, 480);
        for crop in [
            original,
            resized(&target, original, Hit::Top, 0, -1000),
            resized(&target, original, Hit::BottomRight, 9999, 9999),
            crop(0, 0, target.width, target.height),
        ] {
            let l = layout(&target, crop);
            assert_eq!(
                (l.x + l.hole_x, l.y + l.hole_y),
                (target.x + crop.x as i32, target.y + crop.y as i32)
            );
            let header = header_rect(l);
            assert!(l.y + header.top >= target.y);
            assert!(l.y + header.bottom <= target.y + target.height as i32);
        }
    }
    #[test]
    fn freeze_only_the_matching_unlocked_target() {
        assert!(freeze_match("screen:1", "screen:1", false).unwrap());
        assert!(!freeze_match("screen:1", "screen:2", false).unwrap());
        assert!(freeze_match("screen:1", "screen:1", true).is_err());
    }
    #[test]
    fn region_frame_keeps_visible_title_and_exact_aperture_at_monitor_edges() {
        let target = target();
        let top = layout(
            &target,
            Crop {
                x: 0,
                y: 0,
                width: 640,
                height: 480,
            },
        );
        assert_eq!(top.header, Header::Below);
        assert_eq!(
            (top.x + top.hole_x, top.y + top.hole_y),
            (target.x, target.y)
        );
        assert!(top.header_y >= top.hole_y + 480);
        let bottom = layout(
            &target,
            Crop {
                x: 120,
                y: 600,
                width: 640,
                height: 480,
            },
        );
        assert_eq!(bottom.header, Header::Above);
        assert_eq!(
            (bottom.x + bottom.hole_x, bottom.y + bottom.hole_y),
            (target.x + 120, target.y + 600)
        );
        let full = layout(
            &target,
            Crop {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
        );
        assert_eq!(full.header, Header::Inside);
        assert!(full.header_y + TITLE < full.hole_y + 1080);
        assert!(full.width >= MIN_TITLE_WIDTH);
    }
    #[test]
    fn small_selection_has_a_grabbable_title_without_changing_its_crop() {
        let target = target();
        let crop = Crop {
            x: 600,
            y: 300,
            width: 64,
            height: 48,
        };
        let rect = layout(&target, crop);
        assert_eq!(rect.width, MIN_TITLE_WIDTH);
        assert_eq!(rect.hole_x + rect.x, target.x + 600);
        assert_eq!(rect.hole_y + rect.y, target.y + 300);
        assert!(rect.header_y >= 0);
    }
}
