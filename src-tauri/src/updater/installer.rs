//! Portable replacement helper. Runs from a unique sibling staging directory after parent exit.
//! It replaces exactly one EXE; data, WebView cache, recordings and README are never touched.
use super::manifest::{config, SignedManifest};
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
#[cfg(test)]
use std::path::PathBuf;
use std::{
    fs,
    path::Path,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

pub const STAGE_PREFIX: &str = ".casual-update-";
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub target_name: String,
    pub parent_pid: u32,
}
fn read_signed(stage: &Path) -> Result<SignedManifest, String> {
    let c = config();
    SignedManifest::parse(
        fs::read(stage.join("update.json")).map_err(|e| e.to_string())?,
        fs::read_to_string(stage.join("update.json.sig")).map_err(|e| e.to_string())?,
        &c.public_key,
        &c.repository,
    )
}
fn single_exe(name: &str) -> bool {
    !name.is_empty()
        && name.len() < 200
        && !name.contains(['/', '\\', ':'])
        && name.to_ascii_lowercase().ends_with(".exe")
        && !name.starts_with('.')
}
fn stage_name(name: &str) -> bool {
    name.starts_with(STAGE_PREFIX)
        && name.len() < 100
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'.')
        && !name.contains("..")
}
fn regular(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err("更新文件类型不安全。".into());
    }
    Ok(())
}

pub fn launch(stage: &Path, parent: u32, target_name: &str) -> Result<Child, String> {
    if !single_exe(target_name) {
        return Err("程序文件名无效。".into());
    }
    let request = Request {
        target_name: target_name.into(),
        parent_pid: parent,
    };
    fs::write(
        stage.join("request.json"),
        serde_json::to_vec(&request).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let helper = stage.join("helper.exe");
    fs::copy(std::env::current_exe().map_err(|e| e.to_string())?, &helper)
        .map_err(|e| format!("无法准备更新辅助程序：{e}"))?;
    let mut child = Command::new(helper)
        .arg("--apply-portable-update")
        .current_dir(stage)
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|e| format!("无法启动更新辅助程序：{e}"))?;
    let deadline = Instant::now();
    while deadline.elapsed() < Duration::from_secs(8) {
        if stage.join("helper-ready").is_file() {
            return Ok(child);
        }
        if let Some(code) = child.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("更新辅助程序启动失败：{code}"));
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("更新辅助程序未就绪，当前程序未关闭。".into())
}

fn replace_with_rollback(
    target: &Path,
    payload: &Path,
    backup: &Path,
    launch: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if backup.exists() {
        return Err("备份位置已存在，未覆盖任何文件。".into());
    }
    fs::rename(target, backup)
        .map_err(|e| format!("原程序可能仍在运行或目录不可写，未安装更新：{e}"))?;
    if let Err(e) = fs::rename(payload, target) {
        fs::rename(backup, target).map_err(|r| {
            format!(
                "替换失败 {e}；恢复失败 {r}。原程序保留在 {}",
                backup.display()
            )
        })?;
        return Err(format!("替换失败，已恢复原版：{e}"));
    }
    if let Err(error) = launch() {
        fs::rename(target, payload).map_err(|e| {
            format!(
                "新版启动失败 {error}；无法移回新版 {e}，旧版保留在 {}",
                backup.display()
            )
        })?;
        fs::rename(backup, target).map_err(|e| {
            format!(
                "新版启动失败 {error}；恢复旧版失败 {e}，旧版保留在 {}",
                backup.display()
            )
        })?;
        return Err(format!("新版启动失败，已恢复原版：{error}"));
    }
    Ok(())
}

pub fn helper() -> Result<(), String> {
    use windows::Win32::{
        Foundation::{CloseHandle, WAIT_OBJECT_0},
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let stage = exe.parent().ok_or("更新目录无效。")?.to_path_buf();
    let name = stage
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("更新目录名无效。")?;
    if !stage_name(name)
        || exe.file_name().is_none_or(|s| s != "helper.exe")
        || fs::symlink_metadata(&stage)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_symlink()
    {
        return Err("更新辅助程序位置无效。".into());
    }
    let root = stage.parent().ok_or("更新目录无效。")?;
    let request: Request =
        serde_json::from_slice(&fs::read(stage.join("request.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if !single_exe(&request.target_name) || request.parent_pid == std::process::id() {
        return Err("更新请求无效。".into());
    }
    let target = root.join(&request.target_name);
    let payload = stage.join("next.exe");
    let backup = stage.join("previous.exe");
    regular(&target)?;
    let signed = read_signed(&stage)?;
    if !signed.newer_than(env!("CARGO_PKG_VERSION"))? {
        return Err("拒绝安装旧版本或同版本。".into());
    }
    if signed.is_zip() {
        regular(&stage.join("package.zip"))?;
    }
    signed.prepare_payload(&stage)?;
    regular(&payload)?;
    // Open a process handle BEFORE readiness, preventing PID-reuse races.
    let parent = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, request.parent_pid) }
        .map_err(|e| format!("无法确认旧程序状态：{e}"))?;
    let ready = fs::write(stage.join("helper-ready"), b"ready");
    if let Err(e) = ready {
        unsafe {
            let _ = CloseHandle(parent);
        }
        return Err(e.to_string());
    }
    let stopped = unsafe { WaitForSingleObject(parent, 30_000) };
    unsafe {
        let _ = CloseHandle(parent);
    }
    if stopped != WAIT_OBJECT_0 {
        return Err("原程序未按时退出，未替换文件。".into());
    }
    let health = stage.join("healthy");
    let result = replace_with_rollback(&target, &payload, &backup, || {
        let mut child = Command::new(&target)
            .arg("--updated-from")
            .arg(name)
            .current_dir(root)
            .spawn()
            .map_err(|e| e.to_string())?;
        let deadline = Instant::now();
        while deadline.elapsed() < Duration::from_secs(30) {
            if fs::read_to_string(&health).is_ok_and(|v| v == signed.manifest.version) {
                return Ok(());
            }
            if let Some(code) = child.try_wait().map_err(|e| e.to_string())? {
                return Err(format!("新版提前退出：{code}"));
            }
            thread::sleep(Duration::from_millis(100));
        }
        child
            .kill()
            .map_err(|e| format!("新版未就绪且无法终止：{e}"))?;
        let _ = child.wait();
        Err("新版启动检查超时。".into())
    });
    if let Err(error) = &result {
        let _ = fs::write(stage.join("update-error.txt"), error);
        if !backup.exists() && target.is_file() {
            let _ = Command::new(&target).current_dir(root).spawn();
        }
    } else {
        let _ = fs::write(stage.join("installed"), signed.manifest.version);
    }
    result
}

pub fn acknowledge_startup() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 3 || args[1] != "--updated-from" {
        return;
    }
    let Some(name) = args[2].to_str() else {
        return;
    };
    if !stage_name(name) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(root) = exe.parent() else {
        return;
    };
    let stage = root.join(name);
    if stage.is_dir() {
        if let Ok(signed) = read_signed(&stage) {
            if signed.manifest.version == env!("CARGO_PKG_VERSION") {
                let _ = fs::write(stage.join("healthy"), env!("CARGO_PKG_VERSION"));
            }
        }
    }
}

pub fn result_notice() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let root = exe.parent()?;
    let mut stages: Vec<_> = fs::read_dir(root)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_str().is_some_and(stage_name) && e.path().is_dir())
        .collect();
    stages.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
    for entry in stages.into_iter().take(5) {
        let error = entry.path().join("update-error.txt");
        if let Ok(message) = fs::read_to_string(&error) {
            let _ = fs::rename(&error, entry.path().join("update-error-read.txt"));
            return Some(message.chars().take(2000).collect());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "casual-replace-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        p
    }
    #[test]
    fn replacement_preserves_data_and_recordings() {
        let r = root();
        fs::create_dir(r.join("data")).unwrap();
        fs::write(r.join("data/config.json"), b"user").unwrap();
        fs::create_dir(r.join("Recordings")).unwrap();
        fs::write(r.join("Recordings/video.mp4"), b"video").unwrap();
        let target = r.join("app.exe");
        let payload = r.join("next.exe");
        let backup = r.join("old.exe");
        fs::write(&target, b"old").unwrap();
        fs::write(&payload, b"new").unwrap();
        replace_with_rollback(&target, &payload, &backup, || Ok(())).unwrap();
        assert_eq!(fs::read(target).unwrap(), b"new");
        assert_eq!(fs::read(backup).unwrap(), b"old");
        assert_eq!(fs::read(r.join("data/config.json")).unwrap(), b"user");
        assert_eq!(fs::read(r.join("Recordings/video.mp4")).unwrap(), b"video");
        fs::remove_dir_all(r).unwrap();
    }
    #[test]
    fn startup_failure_restores_old_program() {
        let r = root();
        let t = r.join("app.exe");
        let n = r.join("next.exe");
        let b = r.join("old.exe");
        fs::write(&t, b"old").unwrap();
        fs::write(&n, b"new").unwrap();
        assert!(replace_with_rollback(&t, &n, &b, || Err("failed to launch".into())).is_err());
        assert_eq!(fs::read(t).unwrap(), b"old");
        assert_eq!(fs::read(n).unwrap(), b"new");
        fs::remove_dir_all(r).unwrap();
    }
    #[test]
    fn missing_payload_restores_old_program() {
        let r = root();
        let t = r.join("app.exe");
        fs::write(&t, b"old").unwrap();
        assert!(
            replace_with_rollback(&t, &r.join("missing"), &r.join("old.exe"), || Ok(())).is_err()
        );
        assert_eq!(fs::read(t).unwrap(), b"old");
        fs::remove_dir_all(r).unwrap();
    }
    #[test]
    fn invalid_target_and_stage_names_rejected() {
        for name in ["../app.exe", "a/b.exe", "C:\\app.exe", "app.cmd", ".exe"] {
            assert!(!single_exe(name));
        }
        for name in ["../data", ".casual-update-../data", "data"] {
            assert!(!stage_name(name));
        }
        assert!(single_exe("CasualRecord.exe"));
        assert!(stage_name(".casual-update-123-456"));
    }
}
