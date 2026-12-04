mod audio;
mod audio_formats;
pub(crate) mod auto_stop;
#[cfg(test)]
mod auto_stop_smoke;
mod capture;
mod codecs;
mod encoder;
mod encoder_backend;
#[cfg(test)]
mod fixture;
mod hotkeys;
mod region;
pub(crate) mod region_frame;
mod segment;
#[cfg(test)]
mod smoke;
mod targets;
mod window_picker;

#[tauri::command]
pub async fn recording_video_codecs(
    encoder_mode: Option<crate::settings::EncoderMode>,
) -> Result<Vec<codecs::CodecSupport>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        codecs::capabilities_for(encoder_mode.unwrap_or_default())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn recording_audio_formats() -> Result<Vec<audio_formats::AudioSupport>, String> {
    tauri::async_runtime::spawn_blocking(audio_formats::capabilities)
        .await
        .map_err(|e| e.to_string())?
}

use crate::{
    portable::PortableStore,
    settings::{CaptureMode, Settings},
};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::time::{SystemTime, UNIX_EPOCH};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
pub use targets::{Crop, Target};
use tauri::{Emitter, Manager, State};

trait StateEvents {
    fn state_event(&self, status: Status);
}
impl StateEvents for tauri::AppHandle {
    fn state_event(&self, status: Status) {
        let _ = self.emit("recorder-state", status);
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub phase: String,
    pub elapsed_ms: u64,
    pub frames: u64,
    pub file_size_bytes: Option<u64>,
    pub output: Option<String>,
    pub error: Option<String>,
    pub target: Option<String>,
    pub revision: u64,
    pub stop_reason: Option<String>,
    pub segment_index: u32,
    pub encoder: Option<encoder_backend::EncoderInfo>,
}
impl Default for Status {
    fn default() -> Self {
        Self {
            phase: "idle".into(),
            elapsed_ms: 0,
            frames: 0,
            file_size_bytes: None,
            output: None,
            error: None,
            target: None,
            revision: 0,
            stop_reason: None,
            segment_index: 1,
            encoder: None,
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StartRequest {
    pub settings: Settings,
    pub target_id: String,
    pub crop: Option<Crop>,
    pub output_device: Option<String>,
    pub input_device: Option<String>,
}

#[derive(Default)]
struct Clock {
    start: Option<Instant>,
    paused_at: Option<Instant>,
    paused: Duration,
    stopped: Option<Duration>,
}
impl Clock {
    fn elapsed(&self) -> Duration {
        self.stopped.unwrap_or_else(|| {
            self.start
                .map(|start| {
                    self.paused_at
                        .unwrap_or_else(Instant::now)
                        .saturating_duration_since(start)
                        .saturating_sub(self.paused)
                })
                .unwrap_or_default()
        })
    }
    fn toggle(&mut self) {
        if let Some(at) = self.paused_at.take() {
            self.paused += at.elapsed();
        } else {
            self.paused_at = Some(Instant::now());
        }
    }
}
struct Session {
    stop: AtomicBool,
    clock: Mutex<Clock>,
}
struct RegionLease(Arc<region_frame::Frames>);
impl Drop for RegionLease {
    fn drop(&mut self) {
        self.0.thaw();
    }
}
struct Inner {
    status: Status,
    session: Option<Arc<Session>>,
}
#[derive(Clone)]
pub struct Recorder {
    inner: Arc<Mutex<Inner>>,
    pub hotkeys: Arc<hotkeys::Hotkeys>,
    start_lock: Arc<Mutex<()>>,
}
impl Default for Recorder {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                status: Status::default(),
                session: None,
            })),
            hotkeys: Arc::new(hotkeys::Hotkeys::default()),
            start_lock: Arc::new(Mutex::new(())),
        }
    }
}
impl Recorder {
    pub fn status(&self) -> Status {
        let inner = self.inner.lock().unwrap();
        let mut status = inner.status.clone();
        if let Some(session) = &inner.session {
            status.elapsed_ms = session.clock.lock().unwrap().elapsed().as_millis() as u64;
        }
        status
    }
    pub fn active(&self) -> bool {
        self.inner.lock().unwrap().session.is_some()
    }
    fn publish(&self, app: &impl StateEvents, change: impl FnOnce(&mut Status)) {
        let status = {
            let mut inner = self.inner.lock().unwrap();
            change(&mut inner.status);
            inner.status.revision += 1;
            inner.status.clone()
        };
        app.state_event(status);
    }
    pub fn stop(&self, app: &tauri::AppHandle) -> Status {
        let snapshot = {
            let mut inner = self.inner.lock().unwrap();
            if let Some(session) = &inner.session {
                let mut clock = session.clock.lock().unwrap();
                clock.stopped = Some(clock.elapsed());
                session.stop.store(true, Ordering::Release);
                drop(clock);
                inner.status.phase = "stopping".into();
                inner.status.revision += 1;
            }
            inner.status.clone()
        };
        let _ = app.emit("recorder-state", snapshot);
        self.status()
    }
    fn pause(&self, app: &tauri::AppHandle) -> Result<Status, String> {
        let snapshot = {
            let mut inner = self.inner.lock().unwrap();
            if !matches!(inner.status.phase.as_str(), "recording" | "paused") {
                return Err("当前没有可暂停的录制。".into());
            }
            let session = inner.session.as_ref().ok_or("录制已结束。")?;
            let mut clock = session.clock.lock().unwrap();
            clock.toggle();
            let paused = clock.paused_at.is_some();
            drop(clock);
            inner.status.phase = if paused { "paused" } else { "recording" }.into();
            inner.status.revision += 1;
            inner.status.clone()
        };
        let _ = app.emit("recorder-state", snapshot);
        Ok(self.status())
    }
    fn start(
        &self,
        app: tauri::AppHandle,
        mut request: StartRequest,
        default_output: PathBuf,
        frames: Arc<region_frame::Frames>,
    ) -> Result<Status, String> {
        let _start_guard = self.start_lock.lock().unwrap();
        request.settings.validate()?;
        if request.settings.auto_stop.mode == auto_stop::Mode::Silence
            && !request.settings.system_audio
            && !request.settings.microphone
        {
            return Err("持续静默检测需要开启系统声音或麦克风。".into());
        }
        capture::ensure_desktop()?;
        let target = targets::resolve(&request.target_id)?;
        match request.settings.mode {
            CaptureMode::Window if target.kind != "window" => return Err("请先选择窗口。".into()),
            CaptureMode::Screen | CaptureMode::Region if target.kind != "screen" => {
                return Err("请先选择显示器。".into())
            }
            _ => {}
        }
        let region_lease = if request.settings.mode == CaptureMode::Region {
            if self.active() {
                return Err("已有录制正在进行或保存中。".into());
            }
            let selected = match frames.freeze(target.id.clone()) {
                Ok(Some(crop)) => crop,
                Ok(None) => return Err("没有已显示的录制区域，请先框选并保留区域边框。".into()),
                Err(error) => return Err(error),
            };
            request.crop = Some(selected);
            Some(RegionLease(frames.clone()))
        } else {
            if request.crop.is_some() {
                return Err("只有区域录制可以指定裁切范围。".into());
            }
            frames.clear()?;
            None
        };
        let crop = targets::validate_crop(
            request.crop.unwrap_or(Crop {
                x: 0,
                y: 0,
                width: target.width,
                height: target.height,
            }),
            &target,
        )?;
        let output = request
            .settings
            .output_directory
            .clone()
            .unwrap_or(default_output);
        if !output.is_absolute() {
            return Err("保存位置必须是绝对路径。".into());
        }
        let session = Arc::new(Session {
            stop: AtomicBool::new(false),
            clock: Mutex::new(Clock::default()),
        });
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.session.is_some() {
                return Err("已有录制正在进行或保存中。".into());
            }
            inner.session = Some(session.clone());
            inner.status = Status {
                phase: "starting".into(),
                target: Some(target.name.clone()),
                revision: inner.status.revision + 1,
                ..Status::default()
            };
        }
        let manager = self.clone();
        let region_lease = region_lease;
        thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run(
                    &manager,
                    &app,
                    &session,
                    request,
                    &target,
                    crop,
                    &output,
                    #[cfg(test)]
                    false,
                )
            }));
            let result = result
                .unwrap_or_else(|_| Err("录制线程异常退出。请检查临时文件并重新开始。".into()));
            drop(region_lease);
            let final_size = manager
                .status()
                .output
                .as_deref()
                .and_then(|path| recording_file_size(Path::new(path)));
            let status = {
                let mut inner = manager.inner.lock().unwrap();
                inner.status.elapsed_ms =
                    session.clock.lock().unwrap().elapsed().as_millis() as u64;
                inner.status.phase = if result.is_ok() { "idle" } else { "error" }.into();
                inner.status.error = result.err();
                inner.status.file_size_bytes = final_size;
                inner.status.revision += 1;
                inner.session = None;
                inner.status.clone()
            };
            let _ = app.emit("recorder-state", status);
        });
        Ok(self.status())
    }
}

// File metadata reflects bytes accepted by the filesystem, not bitrate estimates.
// A missing/unreadable file is unknown rather than a fabricated zero-byte recording.
fn recording_file_size(path: &Path) -> Option<u64> {
    fs::metadata(path)
        .ok()
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len())
}
fn run(
    manager: &Recorder,
    app: &impl StateEvents,
    session: &Session,
    request: StartRequest,
    target: &Target,
    crop: Crop,
    output: &Path,
    #[cfg(test)] synthetic: bool,
) -> Result<(), String> {
    let _apartment = audio::Apartment::new()?;
    // Audio compatibility must be checked before announcing/creating a recording file.
    // It is independent of H.264/H.265; do not blame a video codec for an AAC failure.
    audio_formats::validate(&request.settings)?;
    fs::create_dir_all(output).map_err(|e| format!("无法创建录制目录：{e}"))?;
    let width = (crop.width + 1) & !1;
    let height = (crop.height + 1) & !1;
    let mut segment = Some(segment::Segment::new(
        output,
        width,
        height,
        &request.settings,
        0,
        0,
    )?);
    manager.publish(app, |s| {
        s.output = Some(
            segment
                .as_ref()
                .unwrap()
                .partial
                .to_string_lossy()
                .into_owned(),
        );
        s.file_size_bytes = segment.as_ref().unwrap().size();
        s.encoder = Some(segment.as_ref().unwrap().encoder_info());
    });
    let result = (|| -> Result<(), String> {
        let latest = Arc::new(Mutex::new(capture::Latest {
            frame: None,
            error: None,
        }));
        let ended = Arc::new(AtomicBool::new(false));
        let flags = capture::Flags {
            latest: latest.clone(),
            ended: ended.clone(),
            crop,
            width,
            height,
            interval: Duration::from_secs_f64(0.75 / request.settings.frame_rate as f64),
        };
        #[cfg(not(test))]
        let control = capture::start(target, flags, request.settings.show_cursor)?;
        #[cfg(test)]
        let control = if synthetic {
            capture::synthetic(flags)
        } else {
            capture::start(target, flags, request.settings.show_cursor)?
        };
        let outcome = (|| -> Result<(), String> {
            let deadline = Instant::now();
            loop {
                {
                    let state = latest.lock().unwrap();
                    if let Some(error) = &state.error {
                        return Err(error.clone());
                    }
                    if state.frame.is_some() {
                        break;
                    }
                }
                if session.stop.load(Ordering::Acquire) {
                    return Err("已取消启动录制。".into());
                }
                if ended.load(Ordering::Acquire) || deadline.elapsed() > Duration::from_secs(8) {
                    return Err("未收到目标画面。请确认窗口没有最小化且屏幕未被锁定。".into());
                }
                thread::sleep(Duration::from_millis(10));
            }
            let mut audio = audio::Audio::new(
                &request.settings,
                request.output_device.as_deref(),
                request.input_device.as_deref(),
            )?;
            let snapshot = {
                let mut inner = manager.inner.lock().unwrap();
                if session.stop.load(Ordering::Acquire) {
                    return Err("已取消启动录制。".into());
                }
                session.clock.lock().unwrap().start = Some(Instant::now());
                audio.align(Duration::ZERO);
                inner.status.phase = "recording".into();
                inner.status.revision += 1;
                inner.status.clone()
            };
            app.state_event(snapshot);
            let fps = request.settings.frame_rate as u64;
            let mut count = 0u64;
            let mut last_event = Instant::now();
            let mut was_paused = false;
            let mut segment_start = Duration::ZERO;
            let mut segment_index = 1u32;
            let mut silence = auto_stop::Silence::default();
            let options = &request.settings.auto_stop;
            let mut size_probe = Instant::now();
            let mut written = segment.as_ref().unwrap().size();
            loop {
                let (elapsed, paused) = {
                    let clock = session.clock.lock().unwrap();
                    (clock.elapsed(), clock.paused_at.is_some())
                };
                let stopping =
                    session.stop.load(Ordering::Acquire) || ended.load(Ordering::Acquire);
                if was_paused && !paused {
                    audio.align(elapsed);
                }
                let entering_pause = paused && !was_paused;
                audio.poll(paused && !entering_pause)?;
                was_paused = paused;
                // Freeze the active clock as soon as capture ends or stop is requested.
                if stopping {
                    let mut clock = session.clock.lock().unwrap();
                    clock.stopped = Some(clock.elapsed());
                }
                if !paused || stopping || entering_pause {
                    // CFR output: duplicate the latest frame on a static desktop; never shorten the recording.
                    let due = (elapsed.as_nanos() * fps as u128 / 1_000_000_000) as u64 + 1;
                    if due.saturating_sub(count) > fps * 3 {
                        return Err(
                            "编码速度持续低于所选帧率，已停止录制；请降低帧率或分辨率。".into()
                        );
                    }
                    while count < due {
                        let frame = latest
                            .lock()
                            .unwrap()
                            .frame
                            .clone()
                            .ok_or("录制画面丢失。")?;
                        let time = (count * 10_000_000 / fps) as i64;
                        let next = ((count + 1) * 10_000_000 / fps) as i64;
                        segment.as_mut().unwrap().video(&frame, time, next - time)?;
                        count += 1;
                    }
                    if audio.enabled() {
                        // 30ms holdback gives both WASAPI sources time to deliver the same interval.
                        let desired = (elapsed
                            .saturating_sub(Duration::from_millis(if stopping || paused {
                                0
                            } else {
                                30
                            }))
                            .as_secs_f64()
                            * audio.rate as f64) as u64;
                        while audio.frames < desired {
                            let n = (desired - audio.frames).min(1024) as usize;
                            let at = audio.frames;
                            let pcm = audio.chunk(n);
                            silence.observe(&pcm, audio.channels);
                            let time = (at * 10_000_000 / audio.rate as u64) as i64;
                            let end = (audio.frames * 10_000_000 / audio.rate as u64) as i64;
                            segment.as_ref().unwrap().audio(&pcm, time, end - time)?;
                        }
                    }
                }
                if stopping {
                    break;
                }
                if size_probe.elapsed() >= Duration::from_millis(250) {
                    written = segment.as_ref().unwrap().size();
                    size_probe = Instant::now();
                }
                let trigger = if !paused || options.mode == auto_stop::Mode::Size {
                    auto_stop::reason(
                        options,
                        elapsed.saturating_sub(segment_start),
                        written,
                        &silence,
                        audio.rate,
                    )
                } else {
                    None
                };
                if let Some(reason) = trigger {
                    // A concurrent manual stop wins over continuation. Errors/target closure never restart.
                    if session.stop.load(Ordering::Acquire) || ended.load(Ordering::Acquire) {
                        continue;
                    }
                    manager.publish(app, |s| s.stop_reason = Some(reason.into()));
                    // End both streams at the same video-frame boundary. Keep capture/devices alive.
                    let boundary = count * audio.rate as u64 / fps;
                    if audio.enabled() {
                        while audio.frames < boundary {
                            let n = (boundary - audio.frames).min(1024) as usize;
                            let at = audio.frames;
                            let pcm = audio.chunk(n);
                            let time = (at * 10_000_000 / audio.rate as u64) as i64;
                            let end = (audio.frames * 10_000_000 / audio.rate as u64) as i64;
                            segment.as_ref().unwrap().audio(&pcm, time, end - time)?;
                        }
                    }
                    if options.action == auto_stop::Action::Stop {
                        let mut clock = session.clock.lock().unwrap();
                        clock.stopped = Some(clock.elapsed());
                        break;
                    }
                    let saved = segment.take().unwrap().finish()?;
                    manager.publish(app, |s| {
                        s.output = Some(saved.to_string_lossy().into_owned());
                        s.file_size_bytes = recording_file_size(&saved);
                    });
                    if session.stop.load(Ordering::Acquire) || ended.load(Ordering::Acquire) {
                        break;
                    }
                    let video_origin = (count * 10_000_000 / fps) as i64;
                    let audio_origin = (audio.frames * 10_000_000 / audio.rate as u64) as i64;
                    segment = Some(segment::Segment::new(
                        output,
                        width,
                        height,
                        &request.settings,
                        video_origin,
                        audio_origin,
                    )?);
                    segment_start = Duration::from_secs_f64(count as f64 / fps as f64);
                    segment_index += 1;
                    silence.reset();
                    manager.publish(app, |s| {
                        s.segment_index = segment_index;
                        s.output = Some(
                            segment
                                .as_ref()
                                .unwrap()
                                .partial
                                .to_string_lossy()
                                .into_owned(),
                        );
                        s.file_size_bytes = segment.as_ref().unwrap().size();
                        s.encoder = Some(segment.as_ref().unwrap().encoder_info());
                        s.stop_reason =
                            Some(format!("{reason}，已保存上一段并开始第 {segment_index} 段"));
                    });
                    last_event = Instant::now();
                    written = segment.as_ref().unwrap().size();
                    size_probe = Instant::now();
                }
                if last_event.elapsed() > Duration::from_millis(250) {
                    let written = segment.as_ref().and_then(|s| s.size());
                    manager.publish(app, |s| {
                        s.elapsed_ms = elapsed.as_millis() as u64;
                        s.frames = count;
                        s.file_size_bytes = written;
                    });
                    last_event = Instant::now();
                }
                thread::sleep(Duration::from_millis(2));
            }
            let written = segment.as_ref().and_then(|s| s.size());
            manager.publish(app, |s| {
                s.phase = "stopping".into();
                s.frames = count;
                s.file_size_bytes = written;
            });
            if let Some(error) = latest.lock().unwrap().error.take() {
                return Err(error);
            }
            Ok(())
        })();
        {
            let mut clock = session.clock.lock().unwrap();
            clock.stopped = Some(clock.elapsed());
        }
        let stopped = control.stop().map_err(|e| format!("停止采集失败：{e}"));
        let finalized = if let Some(current) = segment.take() {
            current.finish().map(|saved| {
                manager.publish(app, |s| {
                    s.output = Some(saved.to_string_lossy().into_owned());
                    s.file_size_bytes = recording_file_size(&saved);
                })
            })
        } else {
            Ok(())
        };
        outcome?;
        stopped?;
        finalized?;
        Ok(())
    })();
    if let Err(error) = result {
        return Err(format!("{error}（已完成分段会保留；如有临时文件请勿删除）"));
    }
    Ok(())
}

#[tauri::command]
pub fn recording_status(recorder: State<'_, Recorder>) -> Status {
    recorder.status()
}
#[tauri::command]
pub async fn recording_targets() -> Result<Vec<Target>, String> {
    tauri::async_runtime::spawn_blocking(targets::list)
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn recording_audio_devices() -> Result<Vec<audio::AudioDevice>, String> {
    tauri::async_runtime::spawn_blocking(audio::devices)
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn recording_start(
    app: tauri::AppHandle,
    request: StartRequest,
) -> Result<Status, String> {
    let store = app.state::<PortableStore>();
    let output = store.default_output_directory().to_path_buf();
    let recorder = app.state::<Recorder>().inner().clone();
    let frames = app.state::<Arc<region_frame::Frames>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let updater = app.state::<crate::updater::Updater>();
        let _gate = updater.gate.lock().map_err(|_| "更新状态正在恢复。")?;
        if updater.installing.load(Ordering::Acquire) {
            return Err("正在安装更新，暂时不能开始录制。".into());
        }
        recorder.start(app.clone(), request, output, frames)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn recording_stop(app: tauri::AppHandle, recorder: State<'_, Recorder>) -> Status {
    recorder.stop(&app)
}
#[tauri::command]
pub fn recording_pause(
    app: tauri::AppHandle,
    recorder: State<'_, Recorder>,
) -> Result<Status, String> {
    recorder.pause(&app)
}
#[tauri::command]
pub async fn recording_pick_region(
    app: tauri::AppHandle,
    target_id: String,
) -> Result<Option<Crop>, String> {
    if app.state::<Recorder>().active() {
        return Err("请先停止当前录制再框选区域。".into());
    }
    let frames = app.state::<Arc<region_frame::Frames>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let target = targets::resolve(&target_id)?;
        let Some(crop) = region::pick(&target)? else {
            return Ok(None);
        };
        frames.show(target, crop)?;
        Ok(Some(crop))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn recording_region_clear(app: tauri::AppHandle) -> Result<(), String> {
    if app.state::<Recorder>().active() {
        return Err("录制中不能更改区域。".into());
    }
    let frames = app.state::<Arc<region_frame::Frames>>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || frames.clear())
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn recording_pick_window(app: tauri::AppHandle) -> Result<Option<Target>, String> {
    if app.state::<Recorder>().active() {
        return Err("请先停止当前录制再选择窗口。".into());
    }
    // Preflight before hiding the app; RAII restores it on success, cancel, or failure.
    capture::ensure_desktop()?;
    let window = app.get_webview_window("main").ok_or("主窗口已关闭。")?;
    struct Restore(tauri::WebviewWindow);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = self.0.show();
            let _ = self.0.set_focus();
        }
    }
    let restore = Restore(window);
    restore.0.hide().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let _restore = restore;
        window_picker::pick()
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn recording_hotkeys(
    recorder: State<'_, Recorder>,
    record: Option<String>,
    pause: Option<String>,
) -> Result<(), String> {
    let hotkeys = recorder.hotkeys.clone();
    tauri::async_runtime::spawn_blocking(move || hotkeys.configure(record, pause))
        .await
        .map_err(|e| e.to_string())?
}

pub fn install(app: &tauri::AppHandle) {
    hotkeys::install(app.clone(), app.state::<Recorder>().hotkeys.clone());
}
pub(crate) fn install_frames(app: &tauri::AppHandle) -> Arc<region_frame::Frames> {
    let frames = Arc::new(region_frame::Frames::default());
    region_frame::install(app.clone(), &frames);
    frames
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn size_reads_file_growth_and_final_rename_without_estimating() {
        let root = std::env::temp_dir().join(format!(
            "casual-record-size-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let partial = root.join("test.partial.mp4");
        let final_path = root.join("test.mp4");
        assert_eq!(recording_file_size(&partial), None);
        assert_eq!(recording_file_size(&root), None);
        fs::write(&partial, []).unwrap();
        assert_eq!(recording_file_size(&partial), Some(0));
        fs::write(&partial, vec![0; 1536]).unwrap();
        assert_eq!(recording_file_size(&partial), Some(1536));
        fs::rename(&partial, &final_path).unwrap();
        assert_eq!(recording_file_size(&partial), None);
        assert_eq!(recording_file_size(&final_path), Some(1536));
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(recording_file_size(&final_path), None);
    }
    #[test]
    fn pause_excludes_wall_time() {
        let mut c = Clock {
            start: Some(Instant::now() - Duration::from_secs(5)),
            ..Default::default()
        };
        c.toggle();
        let before = c.elapsed();
        thread::sleep(Duration::from_millis(15));
        assert_eq!(before, c.elapsed());
        c.toggle();
        assert!(c.elapsed() < Duration::from_secs(6));
    }
    #[test]
    fn stopped_clock_excludes_file_finalization() {
        let mut clock = Clock {
            start: Some(Instant::now() - Duration::from_secs(2)),
            ..Default::default()
        };
        clock.stopped = Some(clock.elapsed());
        let duration = clock.elapsed();
        thread::sleep(Duration::from_millis(15));
        assert_eq!(clock.elapsed(), duration);
    }
    #[test]
    fn idle_clock_is_zero() {
        assert_eq!(Clock::default().elapsed(), Duration::ZERO);
    }
    #[test]
    fn independent_state() {
        let r = Recorder::default();
        assert_eq!(r.status().phase, "idle");
        assert!(!r.active());
    }
    #[test]
    fn start_lock_serializes_cloned_recorder_requests() {
        let recorder = Recorder::default();
        let _guard = recorder.start_lock.lock().unwrap();
        assert!(recorder.clone().start_lock.try_lock().is_err());
    }
    #[test]
    fn unsafe_or_unknown_start_fields_are_rejected() {
        let request = serde_json::json!({"settings":Settings::default(),"targetId":"screen:1","crop":null,"outputDevice":null,"inputDevice":null,"command":"shell"});
        assert!(serde_json::from_value::<StartRequest>(request).is_err());
    }
}
