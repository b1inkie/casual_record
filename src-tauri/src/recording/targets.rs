use serde::{Deserialize, Serialize};
use windows::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO},
        UI::WindowsAndMessaging::IsIconic,
    },
};
use windows_capture::{monitor::Monitor, window::Window};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
}

pub fn monitor_rect(monitor: Monitor) -> Result<RECT, String> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(HMONITOR(monitor.as_raw_hmonitor()), &mut info) }.as_bool() {
        return Err("显示器已断开。".into());
    }
    Ok(info.rcMonitor)
}
pub fn list() -> Result<Vec<Target>, String> {
    let mut targets = Vec::new();
    for (index, monitor) in Monitor::enumerate()
        .map_err(|e| e.to_string())?
        .into_iter()
        .enumerate()
    {
        let r = monitor_rect(monitor)?;
        targets.push(Target {
            id: format!("screen:{}", monitor.as_raw_hmonitor() as usize),
            kind: "screen".into(),
            name: format!(
                "显示器 {} · {}",
                index + 1,
                monitor.name().unwrap_or_default()
            ),
            width: (r.right - r.left) as u32,
            height: (r.bottom - r.top) as u32,
            x: r.left,
            y: r.top,
        });
    }
    for window in Window::enumerate().map_err(|e| e.to_string())? {
        let title = window.title().unwrap_or_default();
        if title.trim().is_empty()
            || window.process_id().unwrap_or(0) == std::process::id()
            || unsafe { IsIconic(HWND(window.as_raw_hwnd())) } == BOOL(1)
        {
            continue;
        }
        // WGC window items use visible DWM bounds, not the invisible resize border in GetWindowRect.
        let mut bounds = RECT::default();
        if unsafe {
            windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(
                HWND(window.as_raw_hwnd()),
                windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut bounds as *mut _ as *mut _,
                std::mem::size_of::<RECT>() as u32,
            )
        }
        .is_err()
        {
            continue;
        }
        let width = bounds.right - bounds.left;
        let height = bounds.bottom - bounds.top;
        if width < 2 || height < 2 {
            continue;
        }
        targets.push(Target {
            id: format!("window:{}", window.as_raw_hwnd() as usize),
            kind: "window".into(),
            name: title,
            width: width as u32,
            height: height as u32,
            x: bounds.left,
            y: bounds.top,
        });
    }
    Ok(targets)
}
pub fn resolve(id: &str) -> Result<Target, String> {
    list()?
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| "录制目标已关闭或断开，请重新选择。".into())
}
pub fn handle(id: &str) -> Result<usize, String> {
    id.split_once(':')
        .and_then(|(_, n)| n.parse().ok())
        .ok_or_else(|| "无效录制目标。".into())
}
pub fn validate_crop(crop: Crop, target: &Target) -> Result<Crop, String> {
    if crop.width < 2
        || crop.height < 2
        || crop
            .x
            .checked_add(crop.width)
            .is_none_or(|x| x > target.width)
        || crop
            .y
            .checked_add(crop.height)
            .is_none_or(|y| y > target.height)
    {
        return Err("区域必须在所选显示器内，且至少为 2 × 2 像素。".into());
    }
    Ok(crop)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crop_bounds() {
        let t = Target {
            id: "".into(),
            kind: "screen".into(),
            name: "".into(),
            width: 1920,
            height: 1080,
            x: -1920,
            y: 0,
        };
        assert!(validate_crop(
            Crop {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080
            },
            &t
        )
        .is_ok());
        assert!(validate_crop(
            Crop {
                x: u32::MAX,
                y: 0,
                width: 2,
                height: 2
            },
            &t
        )
        .is_err());
        assert!(validate_crop(
            Crop {
                x: 0,
                y: 0,
                width: 0,
                height: 100
            },
            &t
        )
        .is_err());
    }
}
