mod detect;
mod mods;

use std::path::PathBuf;

#[tauri::command]
fn detect_installs() -> Vec<detect::GameInstall> {
    detect::detect()
}

#[tauri::command]
fn list_mods(mods_folder: String) -> Result<Vec<mods::ModInfo>, String> {
    mods::list_mods(&PathBuf::from(mods_folder))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![detect_installs, list_mods])
        .run(tauri::generate_context!())
        .expect("Fehler beim Starten der Anwendung");
}
