use super::targets::{handle, Crop, Target};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, GUID, HRESULT},
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem},
        DirectX::DirectXPixelFormat,
    },
    Win32::{
        Foundation::HWND,
        Graphics::Direct3D11::{ID3D11Texture2D, D3D11_TEXTURE2D_DESC},
        System::WinRT::{
            Direct3D11::IDirect3DDxgiInterfaceAccess, RoInitialize, RoUninitialize,
            RO_INIT_MULTITHREADED,
        },
        UI::WindowsAndMessaging::IsWindow,
    },
};
use windows_capture::{frame::Frame, settings::ColorFormat};

unsafe extern "C" {
    fn casual_capture_item(
        target: *mut std::ffi::c_void,
        monitor: i32,
        iid: *const GUID,
        item: *mut *mut std::ffi::c_void,
    ) -> HRESULT;
}
unsafe extern "C" {
    fn casual_desktop_available() -> i32;
}
pub fn ensure_desktop() -> Result<(), String> {
    if unsafe { casual_desktop_available() } == 0 {
        return Err("当前处于 Windows 锁屏或安全桌面，无法录制；请返回桌面后重试。".into());
    }
    Ok(())
}
fn item(target: &Target) -> Result<GraphicsCaptureItem, String> {
    let mut raw = std::ptr::null_mut();
    let mut result = HRESULT(0);
    for _ in 0..5 {
        result = unsafe {
            casual_capture_item(
                handle(&target.id)? as *mut _,
                i32::from(target.kind == "screen"),
                &GraphicsCaptureItem::IID,
                &mut raw,
            )
        };
        if result.is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    result
        .ok()
        .map_err(|e| format!("目标窗口暂不可采集，请重新选择：{e}"))?;
    if raw.is_null() {
        return Err("Windows 没有返回可采集目标。".into());
    }
    Ok(unsafe { GraphicsCaptureItem::from_raw(raw) })
}

#[cfg(test)]
pub(super) fn synthetic(flags: Flags) -> Control {
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    let thread = thread::spawn(move || {
        let mut pixels = vec![0; flags.width as usize * flags.height as usize * 4];
        for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
            pixel.copy_from_slice(&[(i % 251) as u8, ((i / 251) % 251) as u8, 100, 255]);
        }
        flags.latest.lock().unwrap().frame = Some(Arc::new(pixels));
        while !signal.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(2));
        }
        flags.ended.store(true, Ordering::Release);
    });
    Control {
        stop,
        thread: Some(thread),
    }
}

pub struct Latest {
    pub frame: Option<Arc<Vec<u8>>>,
    pub error: Option<String>,
}
#[derive(Clone)]
pub struct Flags {
    pub latest: Arc<Mutex<Latest>>,
    pub ended: Arc<AtomicBool>,
    pub crop: Crop,
    pub width: u32,
    pub height: u32,
    pub interval: Duration,
}
pub struct Control {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Control {
    #[cfg(test)]
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(|t| t.is_finished())
    }
    pub fn stop(mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_| "采集线程异常退出。".to_string())?;
        }
        Ok(())
    }
}
impl Drop for Control {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub fn start(target: &Target, flags: Flags, cursor: bool) -> Result<Control, String> {
    let target = target.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    let thread = thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run(&target, &flags, cursor, &signal, &tx)
        }))
        .unwrap_or_else(|_| Err("采集线程异常退出，已停止录制。".into()));
        if let Err(error) = result {
            let _ = tx.try_send(Err(error.clone()));
            flags.latest.lock().unwrap().error = Some(error);
        }
        flags.ended.store(true, Ordering::Release);
    });
    match rx.recv() {
        Ok(Ok(())) => Ok(Control {
            stop,
            thread: Some(thread),
        }),
        other => {
            stop.store(true, Ordering::Release);
            let _ = thread.join();
            Err(other
                .unwrap_or_else(|_| Err("采集线程未能启动。".into()))
                .unwrap_err())
        }
    }
}
fn run(
    target: &Target,
    flags: &Flags,
    cursor: bool,
    stop: &AtomicBool,
    ready: &mpsc::SyncSender<Result<(), String>>,
) -> Result<(), String> {
    ensure_desktop()?;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).map_err(|e| e.to_string())?;
    }
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                RoUninitialize();
            }
        }
    }
    let _apartment = Apartment;
    let item = item(target)?;
    let (device, context) =
        windows_capture::d3d11::create_d3d_device().map_err(|e| e.to_string())?;
    let direct =
        windows_capture::d3d11::create_direct3d_device(&device).map_err(|e| e.to_string())?;
    let mut size = item.Size().map_err(|e| e.to_string())?;
    #[cfg(test)]
    eprintln!(
        "WGC item {} size={}x{}",
        target.name, size.Width, size.Height
    );
    // Free-threaded pools do not depend on a dispatcher/COM event callback. Polling also
    // keeps all D3D resources on one thread and bounds storage to the latest frame.
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &direct,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        2,
        size,
    )
    .map_err(|e| e.to_string())?;
    let session = pool
        .CreateCaptureSession(&item)
        .map_err(|e| e.to_string())?;
    session
        .SetIsCursorCaptureEnabled(cursor)
        .map_err(|e| format!("系统不支持所选鼠标指针配置：{e}"))?;
    session.StartCapture().map_err(|e| e.to_string())?;
    let _ = ready.send(Ok(()));
    let mut last = None;
    let mut scratch = Vec::new();
    let mut desktop_check = Instant::now();
    let result = (|| -> Result<(), String> {
        while !stop.load(Ordering::Acquire) {
            if desktop_check.elapsed() > Duration::from_millis(500) {
                ensure_desktop()?;
                desktop_check = Instant::now();
            }
            if target.kind == "window"
                && !unsafe { IsWindow(Some(HWND(handle(&target.id)? as *mut _))) }.as_bool()
            {
                break;
            }
            let capture = match pool.TryGetNextFrame() {
                Ok(frame) => frame,
                Err(error) => {
                    if error.code().0 != 0
                        && error.code() != windows::core::HRESULT(0x80004003u32 as i32)
                    {
                        return Err(format!("读取 WGC 帧失败：{error}"));
                    }
                    thread::sleep(Duration::from_millis(2));
                    continue;
                }
            };
            struct FrameGuard(windows::Graphics::Capture::Direct3D11CaptureFrame);
            impl Drop for FrameGuard {
                fn drop(&mut self) {
                    let _ = self.0.Close();
                }
            }
            let _frame_guard = FrameGuard(capture.clone());
            let content = capture.ContentSize().map_err(|e| e.to_string())?;
            if content.Width != size.Width || content.Height != size.Height {
                drop(capture);
                drop(_frame_guard);
                size = content;
                if size.Width < flags.crop.x as i32 + flags.crop.width as i32
                    || size.Height < flags.crop.y as i32 + flags.crop.height as i32
                {
                    return Err("目标尺寸已缩小，请按新尺寸重新开始录制。".into());
                }
                pool.Recreate(&direct, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)
                    .map_err(|e| e.to_string())?;
                continue;
            }
            if last.is_some_and(|at: Instant| at.elapsed() < flags.interval) {
                drop(capture);
                continue;
            }
            last = Some(Instant::now());
            let surface = capture.Surface().map_err(|e| e.to_string())?;
            let access = surface
                .cast::<IDirect3DDxgiInterfaceAccess>()
                .map_err(|e| e.to_string())?;
            let texture: ID3D11Texture2D =
                unsafe { access.GetInterface().map_err(|e| e.to_string())? };
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            unsafe {
                texture.GetDesc(&mut desc);
            }
            let mut frame = Frame::new(
                capture,
                &device,
                surface,
                texture,
                &context,
                desc,
                ColorFormat::Bgra8,
                None,
            );
            let c = flags.crop;
            if c.x + c.width > frame.width() || c.y + c.height > frame.height() {
                return Err("采集区域已超出目标画面。".into());
            }
            let buffer = frame
                .buffer_crop(c.x, c.y, c.x + c.width, c.y + c.height)
                .map_err(|e| e.to_string())?;
            let raw = buffer.as_nopadding_buffer(&mut scratch);
            let w = flags.width as usize;
            let h = flags.height as usize;
            let mut padded = vec![0; w * h * 4];
            for y in 0..c.height as usize {
                let src = y * c.width as usize * 4;
                let dest = y * w * 4;
                padded[dest..dest + c.width as usize * 4]
                    .copy_from_slice(&raw[src..src + c.width as usize * 4]);
            }
            flags.latest.lock().unwrap().frame = Some(Arc::new(padded));
        }
        Ok(())
    })();
    let _ = session.Close();
    let _ = pool.Close();
    result
}
