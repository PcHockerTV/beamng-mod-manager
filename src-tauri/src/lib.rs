mod conflicts;
mod detect;
mod manage;
mod mods;
mod store;

use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder, webview::DownloadEvent};

/// Laufender Download aus dem Browserfenster
struct Pending {
    url: url::Url,
    page: Option<url::Url>,
    name: String,
    mods_folder: PathBuf,
}

#[derive(Default)]
struct AppState {
    /// Ziel-Mod-Ordner für Downloads aus dem Browserfenster
    target: Mutex<Option<PathBuf>>,
    pending: Mutex<HashMap<PathBuf, Pending>>,
    meta_lock: Mutex<()>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoreEvent {
    ok: bool,
    message: String,
    mods_folder: String,
    files: Vec<String>,
}

fn meta_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("installed.json"))
}

fn tmp_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_cache_dir().map_err(|e| e.to_string())?.join("downloads"))
}

fn record_meta(app: &tauri::AppHandle, mods_folder: &std::path::Path, files: &[String], meta: store::ModMeta) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _g = state.meta_lock.lock().unwrap();
    let f = meta_file(app)?;
    let mut all = store::load_meta(&f);
    let entry = all.entry(mods_folder.to_string_lossy().into_owned()).or_default();
    for name in files {
        entry.insert(name.clone(), meta.clone());
    }
    store::save_meta(&f, &all)
}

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
fn delete_mod(app: tauri::AppHandle, mods_folder: String, name: String, path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    manage::delete(&PathBuf::from(&mods_folder), &name, &p)?;
    // Herkunfts-Notiz mit aufräumen
    if let Some(file) = p.file_name().map(|f| f.to_string_lossy().into_owned()) {
        let state = app.state::<AppState>();
        let _g = state.meta_lock.lock().unwrap();
        let f = meta_file(&app)?;
        let mut all = store::load_meta(&f);
        if all.get_mut(&mods_folder).and_then(|m| m.remove(&file)).is_some() {
            store::save_meta(&f, &all)?;
        }
    }
    Ok(())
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

#[tauri::command]
fn get_meta(app: tauri::AppHandle, mods_folder: String) -> Result<HashMap<String, store::ModMeta>, String> {
    Ok(store::load_meta(&meta_file(&app)?).remove(&mods_folder).unwrap_or_default())
}

/// Eine Zip-Datei von der Platte installieren (z.B. wenn der Browser-Download nicht klappt).
#[tauri::command]
fn install_from_file(mods_folder: String, path: String) -> Result<Vec<String>, String> {
    let src = PathBuf::from(&path);
    let name = src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    // Kopie, damit die Originaldatei des Nutzers liegen bleibt
    let tmp = std::env::temp_dir().join(format!("bmm-{}-{name}", store::now()));
    std::fs::copy(&src, &tmp).map_err(|e| format!("Datei nicht lesbar: {e}"))?;
    let res = store::install_file(&tmp, &PathBuf::from(mods_folder), &name);
    let _ = std::fs::remove_file(&tmp);
    res
}

/// Öffnet (oder fokussiert) das Browserfenster für beamng.com bzw. Modland.
#[tauri::command]
fn open_store(app: tauri::AppHandle, site: String, mods_folder: String, url: Option<String>) -> Result<(), String> {
    let start = match (url, site.as_str()) {
        (Some(u), _) => u,
        (None, "modland") => "https://www.modland.net/beamng.drive-mods".to_string(),
        _ => "https://www.beamng.com/resources/".to_string(),
    };
    let start: url::Url = start.parse().map_err(|e| format!("Ungültige Adresse: {e}"))?;
    *app.state::<AppState>().target.lock().unwrap() = Some(PathBuf::from(&mods_folder));

    if let Some(w) = app.get_webview_window("store") {
        w.navigate(start).map_err(|e| e.to_string())?;
        let _ = w.set_focus();
        return Ok(());
    }

    let handle = app.clone();
    WebviewWindowBuilder::new(&app, "store", WebviewUrl::External(start))
        .title("Mods finden – Downloads landen automatisch im Mod-Ordner")
        .inner_size(1200.0, 820.0)
        .on_download(move |webview, event| {
            let state = handle.state::<AppState>();
            match event {
                DownloadEvent::Requested { url, destination } => {
                    let Some(mods_folder) = state.target.lock().unwrap().clone() else { return false };
                    let Ok(dir) = tmp_dir(&handle) else { return false };
                    let _ = std::fs::create_dir_all(&dir);
                    let name = destination
                        .file_name()
                        .map(|f| f.to_string_lossy().into_owned())
                        .filter(|n| !n.is_empty())
                        .or_else(|| url.path_segments().and_then(|mut s| s.next_back().map(store::urlencoding_decode)))
                        .unwrap_or_else(|| "download.zip".into());
                    let dest = dir.join(format!("{}-{name}", store::now()));
                    *destination = dest.clone();
                    state.pending.lock().unwrap().insert(
                        dest,
                        Pending { url: url.clone(), page: webview.url().ok(), name, mods_folder },
                    );
                    let _ = handle.emit_to("main", "store-progress", "Download läuft …");
                    true
                }
                DownloadEvent::Finished { url, path, success } => {
                    let pending = {
                        let mut map = state.pending.lock().unwrap();
                        let key = path
                            .clone()
                            .filter(|p| map.contains_key(p))
                            .or_else(|| map.iter().find(|(_, p)| p.url == url).map(|(k, _)| k.clone()));
                        key.and_then(|k| map.remove(&k).map(|p| (k, p)))
                    };
                    let Some((file, p)) = pending else { return true };
                    let handle = handle.clone();
                    std::thread::spawn(move || {
                        let folder = p.mods_folder.to_string_lossy().into_owned();
                        let result = if success {
                            store::install_file(&file, &p.mods_folder, &p.name)
                        } else {
                            Err(format!("Download von „{}“ fehlgeschlagen.", p.name))
                        };
                        let ev = match result {
                            Ok(files) => {
                                let page = p.page.clone();
                                let origin = page.as_ref().map(store::origin_of).filter(|o| *o != store::Origin::Other)
                                    .unwrap_or_else(|| store::origin_of(&p.url));
                                let resource_id = store::beamng_resource_id(&p.url)
                                    .or_else(|| page.as_ref().and_then(store::beamng_resource_id));
                                let meta = store::ModMeta {
                                    origin: origin.clone(),
                                    page_url: page.map(|u| u.to_string()),
                                    resource_id: if origin == store::Origin::Beamng { resource_id } else { None },
                                    version_id: if origin == store::Origin::Beamng { store::beamng_version_any(&p.url) } else { None },
                                    installed_at: store::now(),
                                };
                                let _ = record_meta(&handle, &p.mods_folder, &files, meta);
                                StoreEvent { ok: true, message: format!("Installiert: {}", files.join(", ")), mods_folder: folder, files }
                            }
                            Err(e) => StoreEvent { ok: false, message: e, mods_folder: folder, files: vec![] },
                        };
                        let _ = handle.emit_to("main", "store-installed", ev);
                    });
                    true
                }
                _ => true,
            }
        })
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    file_name: String,
    resource_id: u64,
    installed: Option<u64>,
    latest: u64,
}

/// Prüft alle über beamng.com installierten Mods auf neuere Versionen.
/// (Mods aus dem In-Game-Repo in `mods/repo/` aktualisiert das Spiel selbst.)
#[tauri::command]
async fn check_updates(app: tauri::AppHandle, mods_folder: String) -> Result<Vec<UpdateInfo>, String> {
    let metas = store::load_meta(&meta_file(&app)?).remove(&mods_folder).unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let client = store::http()?;
        let mut out = vec![];
        for (file_name, m) in metas {
            let Some(rid) = m.resource_id else { continue };
            if !PathBuf::from(&mods_folder).join(&file_name).exists() {
                continue;
            }
            if let Some(latest) = store::fetch_latest_version(&client, rid)?
                && m.version_id != Some(latest) {
                    out.push(UpdateInfo { file_name, resource_id: rid, installed: m.version_id, latest });
                }
            std::thread::sleep(std::time::Duration::from_millis(800)); // höflich bleiben
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn update_mod(app: tauri::AppHandle, mods_folder: String, file_name: String) -> Result<Vec<String>, String> {
    let f = meta_file(&app)?;
    let meta = store::load_meta(&f)
        .get(&mods_folder)
        .and_then(|m| m.get(&file_name).cloned())
        .ok_or("Keine Herkunftsdaten für diesen Mod.")?;
    let rid = meta.resource_id.ok_or("Mod stammt nicht von beamng.com.")?;
    let tmp = tmp_dir(&app)?;
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let client = store::http()?;
        let latest = store::fetch_latest_version(&client, rid)?.ok_or("Keine Download-Version gefunden.")?;
        let (file, name) = store::download_beamng(&client, rid, latest, &tmp)?;
        let folder = PathBuf::from(&mods_folder);
        // alte Datei weg, falls der neue Name anders ist
        let old = folder.join(&file_name);
        let files = store::install_file(&file, &folder, &name)?;
        if !files.contains(&file_name) && old.exists() {
            let _ = trash::delete(&old);
        }
        {
            let state = app2.state::<AppState>();
            let _g = state.meta_lock.lock().unwrap();
            let mut all = store::load_meta(&f);
            if let Some(m) = all.get_mut(&mods_folder) {
                m.remove(&file_name);
            }
            store::save_meta(&f, &all)?;
        }
        record_meta(&app2, &folder, &files, store::ModMeta { version_id: Some(latest), installed_at: store::now(), ..meta })?;
        Ok(files)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            detect_installs,
            inspect_folder,
            list_mods,
            game_running,
            set_mod_active,
            delete_mod,
            find_conflicts,
            get_meta,
            install_from_file,
            open_store,
            check_updates,
            update_mod
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Starten der Anwendung");
}
