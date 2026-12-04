use crate::settings::Settings;
use serde::Serialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

struct PortablePaths {
    config: PathBuf,
    cache: PathBuf,
    recordings: PathBuf,
}

impl PortablePaths {
    fn from_directory(directory: &Path, development: bool) -> Self {
        let data = directory.join("data");
        Self {
            config: data.join("config.json"),
            cache: data.join("webview"),
            recordings: if development {
                data.join("Recordings")
            } else {
                directory.join("Recordings")
            },
        }
    }

    fn discover() -> Result<Self, String> {
        let directory = if cfg!(debug_assertions) {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .ok_or("无法定位开发项目目录。")?
                .to_path_buf()
        } else {
            std::env::current_exe()
                .map_err(|e| format!("无法定位程序：{e}"))?
                .parent()
                .ok_or("无法定位程序所在目录。")?
                .to_path_buf()
        };
        Ok(Self::from_directory(&directory, cfg!(debug_assertions)))
    }
}

pub(crate) struct PortableStore {
    paths: PortablePaths,
    settings: Mutex<Settings>,
    warning: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableState {
    settings: Settings,
    config_path: PathBuf,
    cache_path: PathBuf,
    default_output_directory: PathBuf,
    warning: Option<String>,
}

fn read_settings(path: &Path) -> Result<Settings, String> {
    match fs::read(path) {
        Ok(bytes) => {
            let settings: Settings =
                serde_json::from_slice(&bytes).map_err(|e| format!("配置文件无法解析：{e}"))?;
            settings.validate()?;
            Ok(settings)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(format!("配置文件无法读取：{e}")),
    }
}

impl PortableStore {
    pub fn load() -> Result<Self, String> {
        Self::open(PortablePaths::discover()?)
    }

    fn open(paths: PortablePaths) -> Result<Self, String> {
        fs::create_dir_all(&paths.cache)
            .map_err(|e| format!("数据目录不可写，请将程序或项目放到有写入权限的位置：{e}"))?;
        let (settings, warning) = match read_settings(&paths.config) {
            Ok(settings) => (settings, None),
            Err(error) => (
                Settings::default(),
                Some(format!("{error}；当前使用默认配置。")),
            ),
        };
        Ok(Self {
            paths,
            settings: Mutex::new(settings),
            warning,
        })
    }

    pub fn cache_path(&self) -> &Path {
        &self.paths.cache
    }

    pub fn default_output_directory(&self) -> &Path {
        &self.paths.recordings
    }

    pub fn snapshot(&self) -> Result<PortableState, String> {
        let settings = self
            .settings
            .lock()
            .map_err(|_| "配置正在恢复，请重新打开程序。")?;
        Ok(PortableState {
            settings: settings.clone(),
            config_path: self.paths.config.clone(),
            cache_path: self.paths.cache.clone(),
            default_output_directory: self.paths.recordings.clone(),
            warning: self.warning.clone(),
        })
    }

    pub fn save(&self, settings: Settings) -> Result<(), String> {
        settings.validate()?;
        let mut current = self
            .settings
            .lock()
            .map_err(|_| "配置正在恢复，请重新打开程序。")?;
        let bytes = serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?;
        let temporary = self.paths.config.with_extension("json.tmp");
        let write_result = (|| -> std::io::Result<()> {
            let mut file = fs::File::create(&temporary)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, &self.paths.config)
        })();
        write_result.map_err(|e| format!("无法保存配置，请确认数据目录可写：{e}"))?;
        *current = settings;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            Self(std::env::temp_dir().join(format!(
                "casual-record-test-{}-{stamp}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )))
        }
        fn paths(&self) -> PortablePaths {
            PortablePaths::from_directory(&self.0, false)
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn portable_release_data_stays_beside_the_executable() {
        let root = Path::new("portable-app");
        let paths = PortablePaths::from_directory(root, false);
        assert_eq!(paths.config, root.join("data/config.json"));
        assert_eq!(paths.cache, root.join("data/webview"));
        assert_eq!(paths.recordings, root.join("Recordings"));
    }

    #[test]
    fn development_data_is_collected_under_the_project_data_directory() {
        let root = Path::new("workspace");
        let paths = PortablePaths::from_directory(root, true);
        assert_eq!(paths.config, root.join("data/config.json"));
        assert_eq!(paths.cache, root.join("data/webview"));
        assert_eq!(paths.recordings, root.join("data/Recordings"));
    }

    #[test]
    fn saved_settings_round_trip_and_invalid_updates_preserve_the_file() {
        let directory = TestDirectory::new();
        let store = PortableStore::open(directory.paths()).unwrap();
        let mut settings = Settings::default();
        settings.frame_rate = 59;
        settings.rate_control = crate::settings::RateControl::Bitrate;
        settings.bitrate = 18_500_000;
        settings.microphone = true;
        store.save(settings.clone()).unwrap();
        let bytes = fs::read(&store.paths.config).unwrap();
        let reloaded = PortableStore::open(directory.paths()).unwrap();
        assert_eq!(reloaded.snapshot().unwrap().settings, settings);
        settings.frame_rate = 241;
        assert!(store.save(settings).is_err());
        assert_eq!(fs::read(&store.paths.config).unwrap(), bytes);
        assert!(!store.paths.config.with_extension("json.tmp").exists());
    }

    #[test]
    fn switching_themes_persists_without_resetting_recording_preferences() {
        let directory = TestDirectory::new();
        let store = PortableStore::open(directory.paths()).unwrap();
        let mut settings = Settings::default();
        settings.frame_rate = 59;
        settings.microphone = true;
        for theme in [
            crate::settings::Theme::Paper,
            crate::settings::Theme::Dusk,
            crate::settings::Theme::Sand,
            crate::settings::Theme::Apollo,
            crate::settings::Theme::Obsidian,
        ] {
            settings.theme = theme;
            store.save(settings.clone()).unwrap();
            let reloaded = PortableStore::open(directory.paths()).unwrap();
            assert_eq!(reloaded.snapshot().unwrap().settings, settings);
        }
    }

    #[test]
    fn corrupt_configuration_warns_without_overwriting_the_original() {
        let directory = TestDirectory::new();
        let paths = directory.paths();
        fs::create_dir_all(paths.config.parent().unwrap()).unwrap();
        fs::write(&paths.config, b"{broken").unwrap();
        let store = PortableStore::open(paths).unwrap();
        let snapshot = store.snapshot().unwrap();
        assert_eq!(snapshot.settings, Settings::default());
        assert!(snapshot.warning.is_some());
        assert_eq!(fs::read(&store.paths.config).unwrap(), b"{broken");
    }
}
