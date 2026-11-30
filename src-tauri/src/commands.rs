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
