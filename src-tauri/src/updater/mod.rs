mod installer;
mod manifest;
mod package;

use manifest::{config, SignedManifest, MAX_ARTIFACT};
use serde::Serialize;
use std::{
    fs,
    io::{Read, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{Emitter, Manager, State};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    phase: String,
    version: Option<String>,
    notes: Option<String>,
    published_at: Option<String>,
    downloaded: u64,
    total: u64,
    error: Option<String>,
    pub installing: bool,
    can_install: bool,
    revision: u64,
}
impl Default for Status {
    fn default() -> Self {
        Self {
            phase: "idle".into(),
            version: None,
            notes: None,
            published_at: None,
            downloaded: 0,
            total: 0,
            error: None,
            installing: false,
            can_install: !cfg!(debug_assertions) && cfg!(target_arch = "x86_64"),
            revision: 0,
        }
    }
}
#[derive(Default)]
struct Inner {
    status: Status,
    update: Option<SignedManifest>,
}
#[derive(Default)]
pub struct Updater {
    inner: Mutex<Inner>,
    busy: AtomicBool,
    // Serializes install intent with the start of a new recording, including global hotkeys.
    pub gate: Mutex<()>,
    pub installing: AtomicBool,
}
struct Busy<'a>(&'a AtomicBool);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
impl Updater {
    fn snapshot(&self) -> Status {
        self.inner.lock().unwrap().status.clone()
    }
    fn publish(&self, app: &tauri::AppHandle, update: impl FnOnce(&mut Status)) -> Status {
        let s = {
            let mut inner = self.inner.lock().unwrap();
            update(&mut inner.status);
            inner.status.revision += 1;
            inner.status.clone()
        };
        let _ = app.emit("app-update", &s);
        s
    }
    fn error(&self, app: &tauri::AppHandle, error: String) -> Status {
        self.publish(app, |s| {
            s.phase = "error".into();
            s.error = Some(error);
            s.installing = false;
        })
    }
    fn check(&self, app: &tauri::AppHandle) -> Status {
        if self.busy.swap(true, Ordering::AcqRel) {
            return self.snapshot();
        }
        let _busy = Busy(&self.busy);
        self.publish(app, |s| {
            s.phase = "checking".into();
            s.error = None;
        });
        match fetch_update(&app.package_info().version.to_string()) {
            Ok(update) => {
                let manifest = update.as_ref().map(|u| u.manifest.clone());
                self.inner.lock().unwrap().update = update;
                self.publish(app, |s| {
                    s.phase = if manifest.is_some() {
                        "available"
                    } else {
                        "current"
                    }
                    .into();
                    s.version = manifest.as_ref().map(|m| m.version.clone());
                    s.notes = manifest.as_ref().map(|m| m.notes.clone());
                    s.published_at = manifest.as_ref().map(|m| m.published_at.clone());
                    s.total = manifest.map(|m| m.size).unwrap_or(0);
                    s.downloaded = 0;
                })
            }
            Err(e) => self.error(app, e),
        }
    }
    fn install(&self, app: &tauri::AppHandle) -> Result<(), String> {
        if cfg!(debug_assertions) {
            return Err("开发预览不替换程序，请在发布的便携版中安装更新。".into());
        }
        if !cfg!(target_arch = "x86_64") {
            return Err("当前自动更新仅支持 Windows x64。".into());
        }
        if self.busy.swap(true, Ordering::AcqRel) {
            return Err("更新检查或下载正在进行。".into());
        }
        let _busy = Busy(&self.busy);
        {
            let _gate = self.gate.lock().unwrap();
            if app.state::<crate::recording::Recorder>().active() {
                return Err("请先停止录制并等待保存完成，再安装更新。".into());
            }
            if self.installing.swap(true, Ordering::AcqRel) {
                return Err("更新安装已经开始。".into());
            }
        }
        let result = self.download_and_launch(app);
        if let Err(error) = result {
            self.installing.store(false, Ordering::Release);
            self.error(app, error.clone());
            return Err(error);
        }
        app.exit(0);
        Ok(())
    }
    fn download_and_launch(&self, app: &tauri::AppHandle) -> Result<(), String> {
        let signed = self
            .inner
            .lock()
            .unwrap()
            .update
            .clone()
            .ok_or("请先检查更新。")?;
        if !signed.newer_than(&app.package_info().version.to_string())? {
            return Err("没有更高版本可安装。".into());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let root = exe.parent().ok_or("无法定位程序目录。")?;
        let name = exe
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("程序文件名无效。")?;
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let stage = root.join(format!(
            "{}{}-{nonce}",
            installer::STAGE_PREFIX,
            std::process::id()
        ));
        fs::create_dir(&stage).map_err(|e| format!("程序目录不可写，无法执行便携更新：{e}"))?;
        let result = (|| {
            fs::write(stage.join("update.json"), &signed.raw).map_err(|e| e.to_string())?;
            fs::write(stage.join("update.json.sig"), &signed.signature)
                .map_err(|e| e.to_string())?;
            self.publish(app, |s| {
                s.phase = "downloading".into();
                s.installing = true;
                s.downloaded = 0;
                s.error = None;
            });
            let mut response = client()?
                .get(&signed.manifest.url)
                .send()
                .map_err(|e| format!("下载更新失败：{e}"))?
                .error_for_status()
                .map_err(|e| format!("下载更新失败：{e}"))?;
            if response
                .content_length()
                .is_some_and(|n| n != signed.manifest.size)
            {
                return Err("服务器文件长度与签名清单不一致。".into());
            }
            let payload = stage.join(if signed.is_zip() {
                "package.zip"
            } else {
                "next.exe"
            });
            let mut output = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&payload)
                .map_err(|e| e.to_string())?;
            let mut buffer = [0; 64 * 1024];
            let mut received = 0u64;
            let mut last = Instant::now();
            loop {
                let n = response
                    .read(&mut buffer)
                    .map_err(|e| format!("下载中断：{e}"))?;
                if n == 0 {
                    break;
                }
                received += n as u64;
                if received > signed.manifest.size || received > MAX_ARTIFACT {
                    return Err("下载文件超出签名清单大小。".into());
                }
                output
                    .write_all(&buffer[..n])
                    .map_err(|e| format!("无法写入更新文件（请检查磁盘空间）：{e}"))?;
                if last.elapsed() > Duration::from_millis(150) {
                    self.publish(app, |s| s.downloaded = received);
                    last = Instant::now();
                }
            }
            output.sync_all().map_err(|e| e.to_string())?;
            drop(output);
            self.publish(app, |s| {
                s.phase = "verifying".into();
                s.downloaded = received;
            });
            signed.verify_file(&payload)?;
            self.publish(app, |s| s.phase = "installing".into());
            let _helper = installer::launch(&stage, std::process::id(), name)?;
            Ok(())
        })();
        // Never install partial downloads. Only this unique staging directory is removed.
        if result.is_err() {
            let _ = fs::remove_dir_all(&stage);
        }
        result
    }
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("CasualRecord/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            let allowed = matches!(
                url.host_str(),
                Some(
                    "github.com"
                        | "release-assets.githubusercontent.com"
                        | "objects.githubusercontent.com"
                        | "github-releases.githubusercontent.com"
                )
            );
            if attempt.previous().len() >= 5 || url.scheme() != "https" || !allowed {
                attempt.error("Unsafe update redirect")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|e| e.to_string())
}
fn read_small(response: reqwest::blocking::Response, max: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    response
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err("更新响应过大。".into());
    }
    Ok(bytes)
}
fn fetch_update(current: &str) -> Result<Option<SignedManifest>, String> {
    let c = config();
    let client = client()?;
    let endpoint = format!(
        "https://github.com/{}/releases/latest/download/update.json",
        c.repository
    );
    let response = client
        .get(&endpoint)
        .timeout(Duration::from_secs(25))
        .send()
        .map_err(|e| format!("检查更新失败，请稍后重试：{e}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let bytes = read_small(
        response
            .error_for_status()
            .map_err(|e| format!("更新服务器不可用：{e}"))?,
        256 * 1024,
    )?;
    let signature = read_small(
        client
            .get(format!("{endpoint}.sig"))
            .timeout(Duration::from_secs(25))
            .send()
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| format!("缺少更新签名，已拒绝此更新：{e}"))?,
        2048,
    )?;
    let signed = SignedManifest::parse(
        bytes,
        String::from_utf8(signature).map_err(|_| "更新签名不是有效文本。")?,
        &c.public_key,
        &c.repository,
    )?;
    Ok(if signed.newer_than(current)? {
        Some(signed)
    } else {
        None
    })
}

#[tauri::command]
pub fn update_status(state: State<'_, Updater>) -> Status {
    state.snapshot()
}
#[tauri::command]
pub async fn check_for_updates(app: tauri::AppHandle) -> Result<Status, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || handle.state::<Updater>().check(&handle))
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<Updater>().install(&app))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn open_project_page() -> Result<(), String> {
    let windows = std::env::var_os("SystemRoot").ok_or("无法定位资源管理器。")?;
    std::process::Command::new(std::path::PathBuf::from(windows).join("explorer.exe"))
        .arg(format!("https://github.com/{}", config().repository))
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn acknowledge_startup() {
    installer::acknowledge_startup();
}
pub fn install_state() -> Updater {
    let updater = Updater::default();
    if let Some(notice) = installer::result_notice() {
        updater.inner.lock().unwrap().status.error = Some(notice);
        updater.inner.lock().unwrap().status.phase = "error".into();
    }
    updater
}
pub fn run_helper_if_requested() -> bool {
    if std::env::args_os()
        .nth(1)
        .is_none_or(|a| a != "--apply-portable-update")
    {
        return false;
    }
    if let Err(error) = installer::helper() {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(stage) = exe.parent() {
                let _ = fs::write(stage.join("update-error.txt"), error);
            }
        }
    }
    true
}
