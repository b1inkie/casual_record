mod commands;
mod portable;
mod settings;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_portable_state,
            commands::save_settings,
        ])
        .setup(|app| {
            let store = portable::PortableStore::load()?;
            let cache = store.cache_path().to_path_buf();
            tauri::Manager::manage(app, store);
            tauri::WebviewWindowBuilder::new(
                app,
                "main",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("轻录 · Casual Record")
            .inner_size(880.0, 650.0)
            .min_inner_size(740.0, 600.0)
            .decorations(false)
            // Windows 10 never rounds a frameless window (DWM corner preference is Win11-only), so the
            // page paints the silhouette: a transparent WebView + clip-path on the shell reveals the desktop
            // at the four corners. Same approach as dst_asset_view; no system shadow comes with it.
            .transparent(true)
            .shadow(false)
            .data_directory(cache)
            .center()
            .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("无法启动轻录，请确认系统已安装 WebView2，且程序目录可写。");
}
