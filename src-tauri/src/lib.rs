mod commands;
mod folders;
mod hotkey;
mod portable;
mod recording;
mod settings;
mod updater;

pub fn run() {
    if updater::run_helper_if_requested() {
        return;
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_portable_state,
            commands::save_settings,
            commands::open_output_directory,
            updater::update_status,
            updater::check_for_updates,
            updater::install_update,
            updater::open_project_page,
            folders::browse_folders,
            folders::create_folder,
            recording::recording_status,
            recording::recording_targets,
            recording::recording_audio_devices,
            recording::recording_video_codecs,
            recording::recording_audio_formats,
            recording::recording_start,
            recording::recording_stop,
            recording::recording_pause,
            recording::recording_pick_region,
            recording::recording_region_clear,
            recording::recording_pick_window,
            recording::recording_hotkeys,
        ])
        .setup(|app| {
            let store = portable::PortableStore::load()?;
            let cache = store.cache_path().to_path_buf();
            tauri::Manager::manage(app, store);
            tauri::Manager::manage(app, recording::Recorder::default());
            tauri::Manager::manage(app, updater::install_state());
            let frames = recording::install_frames(app.handle());
            tauri::Manager::manage(app, frames);
            recording::install(app.handle());
            tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("轻录 · Casual Record")
            .icon(tauri::include_image!("icons/icon.png"))?
            .inner_size(815.0, 687.0)
            .resizable(false)
            .maximizable(false)
            .decorations(false)
            // Windows 10 never rounds a frameless window (DWM corner preference is Win11-only), so the
            // page paints the silhouette: a transparent WebView + clip-path on the shell reveals the desktop
            // at the four corners. Same approach as dst_asset_view; no system shadow comes with it.
            .transparent(true)
            .shadow(false)
            .data_directory(cache)
            .center()
            .build()?;
            let handle = app.handle().clone();
            if let Some(window) = tauri::Manager::get_webview_window(app, "main") {
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        let recorder = tauri::Manager::state::<recording::Recorder>(&handle);
                        if recorder.active() {
                            api.prevent_close();
                            recorder.stop(&handle);
                        }
                    }
                });
            }
            updater::acknowledge_startup();
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("无法启动轻录，请确认系统已安装 WebView2，且程序目录可写。");
}
