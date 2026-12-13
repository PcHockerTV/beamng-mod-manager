mod backup;
mod bookmarks;
mod browser;
mod conflicts;
mod detect;
mod i18n;
mod manage;
mod mods;
mod store;
mod thumbs;

use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Emitter, Manager};

#[derive(Default)]
pub(crate) struct AppState {
    /// Ziel-Mod-Ordner für Downloads aus dem Browserfenster
    pub target: Mutex<Vec<PathBuf>>,
    /// Zuletzt geöffnete Seite im Browserfenster (für Herkunft/Referer)
    pub page: Mutex<Option<url::Url>>,
    pub pending: Mutex<HashMap<PathBuf, browser::Pending>>,
    pub meta_lock: Mutex<()>,
    /// Downloads dieser Sitzung (nur im Speicher)
    pub downloads: Mutex<Vec<browser::DownloadEntry>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoreEvent {
    pub ok: bool,
    pub message: String,
    pub mods_folder: String,
    pub files: Vec<String>,
}

pub(crate) fn meta_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("installed.json"))
}

pub(crate) fn tmp_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_cache_dir().map_err(|e| e.to_string())?.join("downloads"))
}

pub(crate) fn record_meta(app: &tauri::AppHandle, mods_folder: &std::path::Path, files: &[String], meta: store::ModMeta) -> Result<(), String> {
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

pub(crate) fn alias_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("aliases.json"))
}

type Aliases = HashMap<String, HashMap<String, String>>;

fn load_aliases(app: &tauri::AppHandle) -> Aliases {
    alias_file(app)
        .ok()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_aliases(app: &tauri::AppHandle, a: &Aliases) -> Result<(), String> {
    let f = alias_file(app)?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&f, serde_json::to_string_pretty(a).unwrap()).map_err(|e| e.to_string())
}

/// Anzeigename ändern/übertragen. `alias: None` entfernt ihn.
pub(crate) fn set_alias_inner(app: &tauri::AppHandle, mods_folder: &str, file_name: &str, alias: Option<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _g = state.meta_lock.lock().unwrap();
    let mut all = load_aliases(app);
    let m = all.entry(mods_folder.to_string()).or_default();
    match alias.map(|a| a.trim().to_string()).filter(|a| !a.is_empty()) {
        Some(a) => {
            m.insert(file_name.to_string(), a);
        }
        None => {
            m.remove(file_name);
        }
    }
    save_aliases(app, &all)
}

fn get_alias(app: &tauri::AppHandle, mods_folder: &str, file_name: &str) -> Option<String> {
    load_aliases(app).get(mods_folder).and_then(|m| m.get(file_name)).cloned()
}

#[tauri::command]
fn get_aliases(app: tauri::AppHandle, mods_folder: String) -> HashMap<String, String> {
    load_aliases(&app).remove(&mods_folder).unwrap_or_default()
}

#[tauri::command]
fn set_alias(app: tauri::AppHandle, mods_folder: String, file_name: String, alias: Option<String>) -> Result<(), String> {
    set_alias_inner(&app, &mods_folder, &file_name, alias)
}

#[tauri::command]
async fn open_folder(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| format!("{}: {e}", i18n::t("Ordner ließ sich nicht öffnen", "Could not open folder")))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Mod im Dateimanager zeigen.
/// Linux: Den Ordner, in dem der Mod liegt, normal öffnen. Das "Datei markieren" über D-Bus
/// (FileManager1) meldet bei manchen Dateimanagern Erfolg, ohne ein Fenster zu zeigen.
/// Windows: Explorer öffnen und die Datei markieren.
#[tauri::command]
async fn reveal_mod(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = PathBuf::from(&path);
        // Erst mit Markierung (FileManager1/Explorer); klappt das nicht, einfach den Ordner öffnen.
        tauri_plugin_opener::reveal_item_in_dir(&p)
            .or_else(|_| tauri_plugin_opener::open_path(p.parent().unwrap_or(&p), None::<&str>))
            .map_err(|e| format!("{}: {e}", i18n::t("Ließ sich nicht anzeigen", "Could not show it")))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Vorschaubilder für alle Mods eines Ordners (Dateiname -> Pfad im Cache).
#[tauri::command]
async fn get_thumbs(app: tauri::AppHandle, mods_folder: String) -> Result<HashMap<String, String>, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("thumbs");
    tauri::async_runtime::spawn_blocking(move || {
        let mods = mods::list_mods(&PathBuf::from(mods_folder))?;
        Ok(mods
            .into_iter()
            .filter_map(|m| thumbs::thumbnail(&m.path, &cache).map(|p| (m.file_name, p.to_string_lossy().into_owned())))
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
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
        return Err(i18n::t("Ordner existiert nicht.", "Folder does not exist.").into());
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
        drop(_g);
        set_alias_inner(&app, &mods_folder, &file, None)?;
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
fn install_from_file(mods_folders: Vec<String>, path: String) -> Result<Vec<String>, String> {
    let src = PathBuf::from(&path);
    let name = src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let folders: Vec<PathBuf> = mods_folders.into_iter().map(PathBuf::from).collect();
    let first = folders.first().ok_or(i18n::t("Kein Ziel gewählt.", "No target selected."))?;
    // Kopie, damit die Originaldatei des Nutzers liegen bleibt
    let tmp = std::env::temp_dir().join(format!("bmm-{}-{name}", store::now()));
    std::fs::copy(&src, &tmp).map_err(|e| format!("{}: {e}", i18n::t("Datei nicht lesbar", "File not readable")))?;
    let res = store::install_file(&tmp, first, &name);
    let _ = std::fs::remove_file(&tmp);
    let files = res?;
    for other in &folders[1..] {
        for f in &files {
            store::copy_mod(&first.join(f), other)?;
        }
    }
    Ok(files)
}

/// Mod in eine andere Installation kopieren (inkl. Herkunfts-Notiz).
#[tauri::command]
fn copy_mod(app: tauri::AppHandle, from_folder: String, path: String, to_folder: String) -> Result<String, String> {
    let src = PathBuf::from(&path);
    if !src.starts_with(&from_folder) {
        return Err(i18n::t("Pfad liegt nicht im Mod-Ordner.", "Path is not inside the mods folder.").into());
    }
    let name = store::copy_mod(&src, &PathBuf::from(&to_folder))?;
    let file = src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some(m) = store::load_meta(&meta_file(&app)?).get(&from_folder).and_then(|m| m.get(&file)).cloned() {
        record_meta(&app, &PathBuf::from(&to_folder), std::slice::from_ref(&name), m)?;
    }
    if let Some(a) = get_alias(&app, &from_folder, &file) {
        set_alias_inner(&app, &to_folder, &name, Some(a))?;
    }
    Ok(name)
}

/// Downloadziele des Browserfensters ändern (auch während es offen ist).
#[tauri::command]
fn set_store_targets(app: tauri::AppHandle, mods_folders: Vec<String>) {
    browser::set_targets(&app, mods_folders.into_iter().map(PathBuf::from).collect());
}

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: u64,
    label: &'static str,
}

fn progress_emitter(app: &tauri::AppHandle, label: &'static str) -> impl Fn(u64, u64) + Send + 'static {
    let app = app.clone();
    let last = Mutex::new(std::time::Instant::now() - std::time::Duration::from_secs(1));
    move |done, total| {
        let mut l = last.lock().unwrap();
        if l.elapsed().as_millis() >= 200 || done == total {
            *l = std::time::Instant::now();
            let _ = app.emit_to("main", "backup-progress", Progress { done, total, label });
        }
    }
}

#[tauri::command]
async fn export_backup(app: tauri::AppHandle, mods_folder: String, dest: String) -> Result<usize, String> {
    let meta = store::load_meta(&meta_file(&app)?).remove(&mods_folder).unwrap_or_default();
    let aliases = load_aliases(&app).remove(&mods_folder).unwrap_or_default();
    let progress = progress_emitter(&app, i18n::t("Backup wird erstellt", "Creating backup"));
    tauri::async_runtime::spawn_blocking(move || backup::export(&PathBuf::from(mods_folder), &PathBuf::from(dest), &meta, &aliases, progress))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn import_backup(app: tauri::AppHandle, mods_folder: String, src: String) -> Result<usize, String> {
    manage::ensure_not_running()?;
    let progress = progress_emitter(&app, i18n::t("Backup wird eingespielt", "Restoring backup"));
    let folder = PathBuf::from(&mods_folder);
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let imp = backup::import(&folder, &PathBuf::from(src), progress)?;
        for (file, m) in imp.meta {
            record_meta(&app2, &folder, std::slice::from_ref(&file), m)?;
        }
        for (file, a) in imp.aliases {
            set_alias_inner(&app2, &mods_folder, &file, Some(a))?;
        }
        Ok(imp.files)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Öffnet (oder fokussiert) das Browserfenster: beamng.com oder eine beliebige Adresse.
/// Muss async sein: Unter Windows (WebView2) blockiert das Erstellen eines Fensters in einem
/// synchronen Befehl den Hauptthread, Ergebnis ist ein weißes, eingefrorenes Fenster.
#[tauri::command]
async fn open_store(app: tauri::AppHandle, mods_folders: Vec<String>, url: Option<String>) -> Result<(), String> {
    let start = match url {
        Some(u) => bookmarks::normalize_url(&u).ok_or(i18n::t("Das ist keine gültige Adresse.", "That is not a valid address."))?,
        None => browser::BEAMNG_START.parse().unwrap(),
    };
    browser::open(&app, start, mods_folders.into_iter().map(PathBuf::from).collect())
}

#[tauri::command]
fn get_downloads(app: tauri::AppHandle) -> Vec<browser::DownloadEntry> {
    app.state::<AppState>().downloads.lock().unwrap().clone()
}

/// Fertige und fehlgeschlagene Einträge entfernen, laufende bleiben.
#[tauri::command]
async fn clear_downloads(app: tauri::AppHandle) {
    app.state::<AppState>().downloads.lock().unwrap().retain(|d| d.status == browser::DlStatus::Running);
    browser::downloads_changed(&app);
}

#[tauri::command]
fn set_language(lang: String) {
    i18n::set(&lang);
}

#[tauri::command]
fn get_bookmarks(app: tauri::AppHandle) -> Vec<bookmarks::Bookmark> {
    bookmarks::load(&app)
}

#[tauri::command]
fn add_bookmark(app: tauri::AppHandle, url: String, title: Option<String>) -> Result<Vec<bookmarks::Bookmark>, String> {
    let u = bookmarks::normalize_url(&url).ok_or(i18n::t("Das ist keine gültige Adresse.", "That is not a valid address."))?;
    bookmarks::add(&app, &u, title.as_deref())
}

#[tauri::command]
fn remove_bookmark(app: tauri::AppHandle, url: String) -> Result<Vec<bookmarks::Bookmark>, String> {
    bookmarks::remove(&app, &url)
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
        .ok_or(i18n::t("Keine Herkunftsdaten für diesen Mod.", "No source data for this mod."))?;
    let rid = meta.resource_id.ok_or(i18n::t("Mod stammt nicht von beamng.com.", "Mod is not from beamng.com."))?;
    let tmp = tmp_dir(&app)?;
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let client = store::http()?;
        let latest = store::fetch_latest_version(&client, rid)?.ok_or(i18n::t("Keine Download-Version gefunden.", "No download version found."))?;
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
        // Anzeigename auf den neuen Dateinamen übertragen
        if let (Some(a), Some(new)) = (get_alias(&app2, &mods_folder, &file_name), files.first())
            && *new != file_name {
                set_alias_inner(&app2, &mods_folder, &file_name, None)?;
                set_alias_inner(&app2, &mods_folder, new, Some(a))?;
            }
        Ok(files)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    i18n::init_from_env();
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
            copy_mod,
            set_store_targets,
            export_backup,
            import_backup,
            get_aliases,
            set_alias,
            open_folder,
            reveal_mod,
            get_thumbs,
            open_store,
            set_language,
            get_downloads,
            clear_downloads,
            get_bookmarks,
            add_bookmark,
            remove_bookmark,
            check_updates,
            update_mod
        ])
        .run(tauri::generate_context!())
        .expect("Fehler beim Starten der Anwendung");
}
