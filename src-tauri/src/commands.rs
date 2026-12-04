use crate::{
    portable::{PortableState, PortableStore},
    settings::Settings,
};

#[tauri::command]
pub(crate) fn get_portable_state(
    state: tauri::State<'_, PortableStore>,
) -> Result<PortableState, String> {
    state.snapshot()
}

#[tauri::command]
pub(crate) fn save_settings(
    settings: Settings,
    state: tauri::State<'_, PortableStore>,
) -> Result<(), String> {
    state.save(settings)
}

fn prepare_output_directory(directory: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    if !directory.is_absolute() || directory.as_os_str().encode_wide().any(|unit| unit == 0) {
        return Err("保存位置必须是有效的绝对文件夹路径。".into());
    }
    std::fs::create_dir_all(directory).map_err(|e| format!("无法访问或创建保存文件夹：{e}"))?;
    if !directory.is_dir() {
        return Err("保存位置不是文件夹。".into());
    }
    Ok(())
}

fn explorer_command(directory: &std::path::Path) -> Result<std::process::Command, String> {
    let windows = std::env::var_os("SystemRoot").ok_or("无法定位 Windows 文件资源管理器。")?;
    let mut command =
        std::process::Command::new(std::path::PathBuf::from(windows).join("explorer.exe"));
    // One literal argument: spaces, Unicode and shell metacharacters are not commands.
    command.arg(directory);
    Ok(command)
}

#[tauri::command]
pub(crate) async fn open_output_directory(directory: std::path::PathBuf) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        prepare_output_directory(&directory)?;
        explorer_command(&directory)?
            .spawn()
            .map_err(|e| format!("无法启动文件资源管理器：{e}"))?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_missing_output_folder_and_accepts_existing_folder() {
        let root = std::env::temp_dir().join(format!(
            "casual-open-folder-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let directory = root.join("录制 & 演示").join("New folder");
        prepare_output_directory(&directory).unwrap();
        assert!(directory.is_dir());
        prepare_output_directory(&directory).unwrap();
        let file = root.join("file.mp4");
        std::fs::write(&file, b"test").unwrap();
        assert!(prepare_output_directory(&file).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_relative_or_invalid_paths_without_opening_explorer() {
        for directory in [
            "",
            "Recordings",
            "C:relative",
            "https://example.com",
            "C:\\bad\0path",
        ] {
            assert!(prepare_output_directory(std::path::Path::new(directory)).is_err());
        }
    }

    #[test]
    fn explorer_receives_one_literal_directory_argument() {
        let directory = std::path::Path::new("C:\\录制 & 演示\\new folder");
        let command = explorer_command(directory).unwrap();
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![directory.as_os_str()]
        );
        assert!(std::path::Path::new(command.get_program()).is_absolute());
        assert!(std::path::Path::new(command.get_program()).ends_with("explorer.exe"));
    }
}
