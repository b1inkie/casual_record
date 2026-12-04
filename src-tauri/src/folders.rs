//! Directory-only browser for the themed React picker. No native chooser or shell commands.
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FolderEntry {
    name: String,
    path: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FolderListing {
    path: Option<PathBuf>,
    parent: Option<PathBuf>,
    entries: Vec<FolderEntry>,
    shortcuts: Vec<FolderEntry>,
}

fn checked_path(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let text = path.to_string_lossy();
    if !path.is_absolute()
        || path.as_os_str().encode_wide().any(|c| c == 0)
        || text.starts_with(r"\\.\")
        || text.to_uppercase().starts_with(r"\\?\GLOBALROOT")
    {
        return Err("请输入完整的文件夹路径，例如 C:\\Recordings。".into());
    }
    Ok(())
}

fn shortcuts() -> Vec<FolderEntry> {
    let mut result = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        for (name, path) in [
            ("用户目录", home.clone()),
            ("桌面", home.join("Desktop")),
            ("下载", home.join("Downloads")),
            ("视频", home.join("Videos")),
        ] {
            if path.is_dir() {
                result.push(FolderEntry {
                    name: name.into(),
                    path,
                });
            }
        }
    }
    result
}

fn browse(directory: Option<PathBuf>) -> Result<FolderListing, String> {
    let shortcuts = shortcuts();
    let Some(directory) = directory else {
        let entries = (b'A'..=b'Z')
            .filter_map(|letter| {
                let path = PathBuf::from(format!("{}:\\", char::from(letter)));
                path.is_dir().then(|| FolderEntry {
                    name: format!("本地磁盘 ({}:)", char::from(letter)),
                    path,
                })
            })
            .collect();
        return Ok(FolderListing {
            path: None,
            parent: None,
            entries,
            shortcuts,
        });
    };
    checked_path(&directory)?;
    let directory = fs::canonicalize(&directory).map_err(|e| format!("无法打开文件夹：{e}"))?;
    if !directory.is_dir() {
        return Err("该路径不是文件夹。".into());
    }
    // Keep normal DOS/UNC spelling in the UI and portable config, not \\?\ prefixes.
    let directory = display_path(directory);
    let reader =
        fs::read_dir(&directory).map_err(|e| format!("无法读取文件夹，可能没有访问权限：{e}"))?;
    let mut entries = Vec::new();
    for entry in reader {
        let entry = entry.map_err(|e| format!("读取目录条目失败：{e}"))?;
        // Follow junctions/symlinks for navigation; broken/inaccessible links are omitted.
        if !entry.path().is_dir() {
            continue;
        }
        entries.push(FolderEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry.path(),
        });
    }
    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.name.cmp(&b.name))
    });
    Ok(FolderListing {
        parent: directory.parent().map(Path::to_path_buf),
        path: Some(directory),
        entries,
        shortcuts,
    })
}

fn display_path(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(dos) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(dos);
    }
    path
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.trim() != name
        || name.ends_with('.')
        || name.len() > 240
        || name.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c))
    {
        return Err(
            "文件夹名称不能留空、以空格或句点结尾，也不能包含 \\ / : * ? \" < > |。".into(),
        );
    }
    let stem = name.split('.').next().unwrap_or_default().to_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(prefix).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    }) {
        return Err("该名称是 Windows 保留名称，请换一个。".into());
    }
    Ok(())
}

fn create(directory: PathBuf, name: String) -> Result<PathBuf, String> {
    checked_path(&directory)?;
    validate_name(&name)?;
    let parent = fs::canonicalize(&directory).map_err(|e| format!("无法打开上级文件夹：{e}"))?;
    if !parent.is_dir() {
        return Err("上级路径不是文件夹。".into());
    }
    let path = parent.join(name);
    // Never replace a file/folder and never accept multiple path components in name.
    fs::create_dir(&path).map_err(|e| format!("无法新建文件夹（可能已存在或没有权限）：{e}"))?;
    Ok(display_path(path))
}

#[tauri::command]
pub(crate) async fn browse_folders(directory: Option<PathBuf>) -> Result<FolderListing, String> {
    tauri::async_runtime::spawn_blocking(move || browse(directory))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn create_folder(directory: PathBuf, name: String) -> Result<PathBuf, String> {
    tauri::async_runtime::spawn_blocking(move || create(directory, name))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "casual-folders-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn browses_only_sorted_folders_and_never_changes_files() {
        let temp = Temp::new();
        for name in ["Zulu", "alpha", "录制 & 演示"] {
            fs::create_dir(temp.0.join(name)).unwrap();
        }
        fs::write(temp.0.join("video.mp4"), b"untouched").unwrap();
        let list = browse(Some(temp.0.clone())).unwrap();
        assert_eq!(
            list.entries
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            vec!["alpha", "Zulu", "录制 & 演示"]
        );
        // Windows TEMP may use an 8.3 alias (RUNNER~1) while browse returns its long path.
        let canonical = display_path(fs::canonicalize(&temp.0).unwrap());
        assert_eq!(list.path, Some(canonical.clone()));
        assert_eq!(list.parent, canonical.parent().map(Path::to_path_buf));
        assert_eq!(fs::read(temp.0.join("video.mp4")).unwrap(), b"untouched");
    }
    #[test]
    fn creates_exactly_one_child_and_does_not_overwrite() {
        let temp = Temp::new();
        let child = create(temp.0.clone(), "新建 & 演示".into()).unwrap();
        assert!(child.is_dir());
        assert!(create(temp.0.clone(), "新建 & 演示".into()).is_err());
        for name in [
            "",
            "..",
            ".",
            "../escape",
            "a\\b",
            "C:\\escape",
            "name.",
            " name",
            "CON",
            "nul.txt",
            "COM1",
            "LPT9.log",
            "bad\0name",
        ] {
            assert!(create(temp.0.clone(), name.into()).is_err(), "{name:?}");
        }
    }
    #[test]
    fn refuses_missing_or_non_directory_paths() {
        let temp = Temp::new();
        let file = temp.0.join("file");
        fs::write(&file, b"test").unwrap();
        for path in [PathBuf::from("relative"), temp.0.join("missing"), file] {
            assert!(browse(Some(path)).is_err());
        }
    }
    #[test]
    fn converts_extended_dos_and_unc_paths_for_display() {
        assert_eq!(
            display_path(PathBuf::from(r"\\?\C:\录制")),
            PathBuf::from(r"C:\录制")
        );
        assert_eq!(
            display_path(PathBuf::from(r"\\?\UNC\server\share")),
            PathBuf::from(r"\\server\share")
        );
    }
}
