mod conflicts;
mod detect;
mod manage;
mod mods;

use std::path::PathBuf;

#[tauri::command]
fn detect_installs() -> Vec<detect::GameInstall> {
    detect::detect()
}

/// Ordner von Hand auswählen: akzeptiert User-Ordner oder direkt den `mods`-Ordner.
#[tauri::command]
fn inspect_folder(path: String) -> Result<detect::GameInstall, String> {
    let p = PathBuf::from(path);
    if !p.is_dir() {
        return Err("Ordner existiert nicht.".into());
    }
    let user_folder = if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("mods")) {
        p.parent().map(PathBuf::from).unwrap_or(p)
    } else {
        p
    };
    Ok(detect::GameInstall::new(detect::InstallKind::Custom, None, user_folder))
}

#[tauri::command]
fn list_mods(mods_folder: String) -> Result<Vec<mods::ModInfo>, String> {
    mods::list_mods(&PathBuf::from(mods_folder))
}

#[tauri::command]
fn game_running() -> bool {
    manage::game_running()
}

#[tauri::command]
fn set_mod_active(mods_folder: String, name: String, path: String, active: bool) -> Result<(), String> {
    manage::set_active(&PathBuf::from(mods_folder), &name, &PathBuf::from(path), active)
}

#[tauri::command]
fn delete_mod(mods_folder: String, name: String, path: String) -> Result<(), String> {
    manage::delete(&PathBuf::from(mods_folder), &name, &PathBuf::from(path))
}

#[tauri::command]
async fn find_conflicts(mods_folder: String) -> Result<Vec<conflicts::Conflict>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mods = mods::list_mods(&PathBuf::from(mods_folder))?;
        Ok(conflicts::find_conflicts(&mods))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            detect_installs,
            inspect_folder,
            list_mods,
            game_running,
            set_mod_active,
            delete_mod,
            find_conflicts
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Starten der Anwendung");
}
