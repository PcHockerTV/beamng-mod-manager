mod launch;
mod anon;
mod backup;
mod bookmarks;
mod checks;
mod cleanup;
mod browser;
mod conflicts;
mod details;
mod detect;
mod i18n;
mod index_api;
mod manage;
mod mods;
mod profiles;
mod security;
mod settings;
mod store;
mod thumbs;
mod webkit;

use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{Emitter, Manager};

/// Ergebnis einer Aktion ins Log: Erfolg als Info, Fehler als Warnung.
pub(crate) fn logged<T>(what: impl std::fmt::Display, r: Result<T, String>) -> Result<T, String> {
    match &r {
        Ok(_) => log::info!("{what}: ok"),
        Err(e) => log::warn!("{what}: {e}"),
    }
    r
}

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
    /// Profile und Ignorier-Liste nur nacheinander anfassen
    pub profile_lock: Mutex<()>,
    /// Zurückgehaltene Downloads (andere Webseite oder Programme darin), warten auf Entscheidung
    pub quarantine: Mutex<Vec<browser::Quarantined>>,
    /// Mod-Übersicht in der App (Zwischenspeicher + Anfragezähler)
    pub index: index_api::IndexApi,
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
        // Dateien würde das System mit ihrem Standardprogramm öffnen oder ausführen
        if !Path::new(&path).is_dir() {
            return Err(i18n::t("Ordner existiert nicht.", "Folder does not exist.").to_string());
        }
        launch::open_path(Path::new(&path)).map_err(|e| format!("{}: {e}", i18n::t("Ordner ließ sich nicht öffnen", "Could not open folder")))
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
            .map_err(|e| e.to_string())
            .or_else(|_| launch::open_path(p.parent().unwrap_or(&p)))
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

/// Infos zu allen Mods eines Ordners: Kategorie, Status, Version, Autor … (Pfad -> Infos).
#[tauri::command]
async fn get_details(mods_folder: String) -> Result<HashMap<String, details::ModDetails>, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(details::all(&mods::list_mods(&PathBuf::from(mods_folder))?)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn detect_installs() -> Vec<detect::GameInstall> {
    let found = detect::detect();
    log::info!("Installationen gefunden: {}", found.len());
    for i in &found {
        log::info!("  {:?}: {} (mods-Ordner vorhanden: {})", i.kind, i.mods_folder.display(), i.mods_folder_exists);
    }
    found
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
    logged(format!("{} {name}", if active { "Aktivieren" } else { "Deaktivieren" }), manage::set_active(&PathBuf::from(mods_folder), &name, &PathBuf::from(path), active))
}

#[tauri::command]
fn delete_mod(app: tauri::AppHandle, mods_folder: String, name: String, path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    logged(format!("Löschen {}", p.display()), manage::delete(&PathBuf::from(&mods_folder), &name, &p))?;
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
fn install_from_file(app: tauri::AppHandle, mods_folders: Vec<String>, path: String, force: Option<bool>) -> Result<InstallResult, String> {
    let what = format!("Zip installieren {path} -> {} (trotz Warnung: {})", mods_folders.join(", "), force.unwrap_or(false));
    logged(what, install_from_file_inner(&tmp_dir(&app)?, mods_folders, path, force.unwrap_or(false)))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallResult {
    files: Vec<String>,
    /// Gesperrt: gefundene Programme/Skripte (dann ist nichts installiert)
    blocked: Vec<String>,
}

fn install_from_file_inner(tmp_dir: &Path, mods_folders: Vec<String>, path: String, force: bool) -> Result<InstallResult, String> {
    let src = PathBuf::from(&path);
    let name = src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let folders: Vec<PathBuf> = mods_folders.into_iter().map(PathBuf::from).collect();
    let first = folders.first().ok_or(i18n::t("Kein Ziel gewählt.", "No target selected."))?;
    // Kopie, damit die Originaldatei des Nutzers liegen bleibt
    std::fs::create_dir_all(tmp_dir).map_err(|e| e.to_string())?;
    let tmp = tmp_dir.join(format!("{}.import", store::unique_prefix()));
    std::fs::copy(&src, &tmp).map_err(|e| format!("{}: {e}", i18n::t("Datei nicht lesbar", "File not readable")))?;
    if let Ok(h) = security::sha256_file(&tmp) {
        log::info!("{name}: SHA-256 {h}");
    }
    let res = store::install_file_checked(&tmp, first, &name, force);
    let _ = std::fs::remove_file(&tmp);
    let files = match res? {
        store::Install::Done(f) => f,
        store::Install::Blocked(blocked) => {
            log::warn!("{name}: gesperrt, enthält {}", blocked.join(", "));
            return Ok(InstallResult { files: vec![], blocked });
        }
    };
    for other in &folders[1..] {
        for f in &files {
            store::copy_mod(&first.join(f), other)?;
        }
    }
    Ok(InstallResult { files, blocked: vec![] })
}

#[tauri::command]
fn get_quarantine(app: tauri::AppHandle) -> Vec<browser::Quarantined> {
    app.state::<AppState>().quarantine.lock().unwrap().clone()
}

#[tauri::command]
async fn resolve_quarantine(app: tauri::AppHandle, id: u64, install: bool, remember: Option<bool>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || browser::resolve_quarantine(&app, id, install, remember.unwrap_or(false)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_ask_other_sites(app: tauri::AppHandle) -> bool {
    settings::load(&app).ask_other_sites
}

#[tauri::command]
fn set_ask_other_sites(app: tauri::AppHandle, ask: bool) -> Result<(), String> {
    logged(format!("Nachfrage bei anderen Webseiten: {ask}"), settings::set_ask_other_sites(&app, ask))
}

/// VirusTotal-Suche für eine schon bekannte Prüfsumme öffnen (gesperrte Downloads).
#[tauri::command]
async fn virustotal_hash(hash: String) -> Result<(), String> {
    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(i18n::t("Ungültige Prüfsumme.", "Invalid checksum.").into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        launch::open_url(&format!("https://www.virustotal.com/gui/file/{hash}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Prüfsumme berechnen und die Suche bei VirusTotal im Browser öffnen (es wird nichts hochgeladen).
#[tauri::command]
async fn virustotal(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = PathBuf::from(&path);
        if !p.is_file() {
            return Err(i18n::t("Geht nur für Zip-Dateien, nicht für entpackte Ordner.", "Only works for zip files, not unpacked folders.").into());
        }
        let h = security::sha256_file(&p)?;
        log::info!("VirusTotal-Suche {path}: {h}");
        launch::open_url(&format!("https://www.virustotal.com/gui/file/{h}"))?;
        Ok(h)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Mod in eine andere Installation kopieren (inkl. Herkunfts-Notiz).
#[tauri::command]
fn copy_mod(app: tauri::AppHandle, from_folder: String, path: String, to_folder: String) -> Result<String, String> {
    let what = format!("Kopieren {path} -> {to_folder}");
    logged(what, copy_mod_inner(app, from_folder, path, to_folder))
}

fn copy_mod_inner(app: tauri::AppHandle, from_folder: String, path: String, to_folder: String) -> Result<String, String> {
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
    let what = format!("Backup exportieren {mods_folder} -> {dest}");
    let r = tauri::async_runtime::spawn_blocking(move || backup::export(&PathBuf::from(mods_folder), &PathBuf::from(dest), &meta, &aliases, progress))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    logged(what, r)
}

#[tauri::command]
async fn import_backup(app: tauri::AppHandle, mods_folder: String, src: String) -> Result<usize, String> {
    let what = format!("Backup einspielen {src} -> {mods_folder}");
    logged(what, import_backup_inner(app, mods_folder, src).await)
}

async fn import_backup_inner(app: tauri::AppHandle, mods_folder: String, src: String) -> Result<usize, String> {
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

/// Mod-Übersicht in der App: eine Seite aus dem Mod-Index. `category: None` = alle außer Automation-Exporten.
#[tauri::command]
async fn index_list(app: tauri::AppHandle, query: String, category: Option<String>, sort: index_api::Sort, page: usize) -> Result<index_api::IndexPage, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<AppState>().index.list(&query, category.as_deref(), sort, page))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn index_detail(app: tauri::AppHandle, id: u64) -> Result<index_api::IndexDetail, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<AppState>().index.detail(id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn index_key_status(app: tauri::AppHandle) -> index_api::KeyStatus {
    app.state::<AppState>().index.key_status()
}

/// Eigenen API-Schlüssel prüfen und speichern; `None` entfernt ihn. Der Schlüssel kommt nie ins Log.
#[tauri::command]
async fn set_index_key(app: tauri::AppHandle, key: Option<String>) -> Result<index_api::KeyStatus, String> {
    let what = if key.is_some() { "Mod-Index: eigenen API-Schlüssel speichern" } else { "Mod-Index: eigenen API-Schlüssel entfernen" };
    let r = tauri::async_runtime::spawn_blocking(move || app.state::<AppState>().index.set_key(key.as_deref())).await.map_err(|e| e.to_string())?;
    logged(what, r)
}

#[tauri::command]
async fn open_index_link(link: index_api::Link) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || launch::open_url(&link.url())).await.map_err(|e| e.to_string())?
}

/// Mod aus der Übersicht installieren: Download direkt von beamng.com, danach derselbe Weg wie im Browserfenster.
#[tauri::command]
fn install_resource(app: tauri::AppHandle, id: u64, title: String, mods_folders: Vec<String>) {
    browser::install_resource(app, id, title, mods_folders.into_iter().map(PathBuf::from).collect());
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

// ---- Profile ----

fn profiles_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("profiles.json"))
}

/// Profile einer Installation laden, ändern und speichern (unter Sperre).
fn with_profiles<T>(app: &tauri::AppHandle, mods_folder: &str, f: impl FnOnce(&std::path::Path, &mut profiles::InstallProfiles) -> Result<T, String>) -> Result<(T, profiles::InstallProfiles), String> {
    let state = app.state::<AppState>();
    let _g = state.profile_lock.lock().unwrap();
    let file = profiles_file(app)?;
    let mut all = profiles::load(&file);
    let mut p = all.get(mods_folder).cloned().unwrap_or_default();
    let folder = PathBuf::from(mods_folder);
    let res = f(&folder, &mut p)?;
    profiles::sync_active(&folder, &mut p);
    all.insert(mods_folder.to_string(), p.clone());
    profiles::save(&file, &all)?;
    Ok((res, p))
}

#[tauri::command]
async fn get_profiles(app: tauri::AppHandle, mods_folder: String) -> Result<profiles::InstallProfiles, String> {
    tauri::async_runtime::spawn_blocking(move || with_profiles(&app, &mods_folder, |_, _| Ok(())).map(|(_, p)| p))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn switch_profile(app: tauri::AppHandle, mods_folder: String, id: String) -> Result<profiles::InstallProfiles, String> {
    manage::ensure_not_running()?;
    tauri::async_runtime::spawn_blocking(move || {
        let what = format!("Profil wechseln zu {id} ({mods_folder})");
        logged(what, with_profiles(&app, &mods_folder, |folder, p| profiles::switch(folder, &profiles::pool_dir(folder), p, &id)).map(|(_, p)| p))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn create_profile(app: tauri::AppHandle, mods_folder: String, name: String, copy_current: bool, switch_to: bool) -> Result<profiles::InstallProfiles, String> {
    if switch_to {
        manage::ensure_not_running()?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let what = format!("Profil anlegen „{name}“ (Kopie: {copy_current}, wechseln: {switch_to})");
        let r = with_profiles(&app, &mods_folder, |folder, p| {
            let id = profiles::create(folder, p, &name, copy_current)?;
            if switch_to {
                profiles::switch(folder, &profiles::pool_dir(folder), p, &id)?;
            }
            Ok(())
        })
        .map(|(_, p)| p);
        logged(what, r)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn rename_profile(app: tauri::AppHandle, mods_folder: String, id: String, name: String) -> Result<profiles::InstallProfiles, String> {
    tauri::async_runtime::spawn_blocking(move || with_profiles(&app, &mods_folder, |_, p| profiles::rename(p, &id, &name)).map(|(_, p)| p))
        .await
        .map_err(|e| e.to_string())?
}

/// Löscht ein inaktives Profil; gibt zurück, wie viele Mods (nur dort vorhanden) im Papierkorb landeten.
#[tauri::command]
async fn delete_profile(app: tauri::AppHandle, mods_folder: String, id: String) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let what = format!("Profil löschen {id} ({mods_folder})");
        logged(what, with_profiles(&app, &mods_folder, |folder, p| profiles::delete(&profiles::pool_dir(folder), p, &id)).map(|(n, _)| n))
    })
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn assign_profile(app: tauri::AppHandle, mods_folder: String, path: String, id: String, member: bool) -> Result<profiles::InstallProfiles, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let what = format!("Profil-Zuordnung {path} -> {id}: {member}");
        let r = with_profiles(&app, &mods_folder, |folder, p| {
            let rel = profiles::rel_of(folder, &PathBuf::from(&path)).ok_or(i18n::t("Repo-Abos verwaltet das Spiel selbst.", "Repository subscriptions are managed by the game."))?;
            if id == p.active && !member {
                manage::ensure_not_running()?;
            }
            profiles::assign(folder, &profiles::pool_dir(folder), p, &rel, &id, member)
        })
        .map(|(_, p)| p);
        logged(what, r)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- Probleme und Ignorieren ----

#[tauri::command]
async fn find_problems(mods_folder: String) -> Result<Vec<checks::Problem>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let folder = PathBuf::from(mods_folder);
        let mods = mods::list_mods(&folder)?;
        Ok(checks::find_problems(&folder, &mods))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn ignored_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("ignored.json"))
}

type Ignored = HashMap<String, Vec<String>>;

fn load_ignored(app: &tauri::AppHandle) -> Ignored {
    ignored_file(app).ok().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

#[tauri::command]
fn get_ignored(app: tauri::AppHandle, mods_folder: String) -> Vec<String> {
    load_ignored(&app).remove(&mods_folder).unwrap_or_default()
}

#[tauri::command]
fn set_ignored(app: tauri::AppHandle, mods_folder: String, key: String, ignored: bool) -> Result<Vec<String>, String> {
    let state = app.state::<AppState>();
    let _g = state.profile_lock.lock().unwrap();
    let mut all = load_ignored(&app);
    let list = all.entry(mods_folder.clone()).or_default();
    list.retain(|k| *k != key);
    if ignored {
        list.push(key);
    }
    let f = ignored_file(&app)?;
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&f, serde_json::to_string_pretty(&all).unwrap()).map_err(|e| e.to_string())?;
    Ok(all.remove(&mods_folder).unwrap_or_default())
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
            if !store::is_plain_name(&file_name) || !PathBuf::from(&mods_folder).join(&file_name).exists() {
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
    let what = format!("Update {file_name} in {mods_folder}");
    logged(what, update_mod_inner(app, mods_folder, file_name).await)
}

async fn update_mod_inner(app: tauri::AppHandle, mods_folder: String, file_name: String) -> Result<Vec<String>, String> {
    if !store::is_plain_name(&file_name) {
        return Err(i18n::t("Ungültiger Pfad", "Invalid path").into());
    }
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
        // Andere Profile, die den Mod auch haben, kennen jetzt den neuen Dateinamen
        if let Some(new) = files.first()
            && *new != file_name {
                let st = app2.state::<AppState>();
                let _g = st.profile_lock.lock().unwrap();
                let pf = profiles_file(&app2)?;
                let mut all = profiles::load(&pf);
                if let Some(p) = all.get_mut(&mods_folder) {
                    profiles::rename_mod(p, &file_name, new);
                    profiles::save(&pf, &all)?;
                }
            }
        Ok(files)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- Log ----

/// Meldungen aus der Oberfläche (Fehler, die als Hinweis angezeigt wurden) ins Log schreiben.
// ---- Aufräumen ----

fn to_paths(v: &[String]) -> Vec<PathBuf> {
    v.iter().map(PathBuf::from).collect()
}

/// Was lässt sich bei diesen User-Ordnern aufräumen? `all_user_folders`: alle bekannten, die tabu sind.
#[tauri::command]
async fn scan_cleanup(user_folders: Vec<String>, all_user_folders: Vec<String>) -> Result<Vec<cleanup::CleanupItem>, String> {
    tauri::async_runtime::spawn_blocking(move || cleanup::scan(&to_paths(&user_folders), &to_paths(&all_user_folders)))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_cleanup(app: tauri::AppHandle, ids: Vec<String>, user_folders: Vec<String>, all_user_folders: Vec<String>, to_trash: bool) -> Result<cleanup::CleanupResult, String> {
    manage::ensure_not_running()?;
    tauri::async_runtime::spawn_blocking(move || {
        log::info!("Aufräumen: {} Einträge, Papierkorb: {to_trash}", ids.len());
        let res = cleanup::delete(&ids, &to_paths(&user_folders), &to_paths(&all_user_folders), to_trash);
        // Parkplatz weg -> Profile dieser Installation zurücksetzen, sonst zeigen sie ins Leere
        if !res.pools_removed.is_empty() {
            let state = app.state::<AppState>();
            let _g = state.profile_lock.lock().unwrap();
            if let Ok(file) = profiles_file(&app) {
                let mut all = profiles::load(&file);
                for uf in &res.pools_removed {
                    all.remove(&PathBuf::from(uf).join("mods").to_string_lossy().into_owned());
                }
                if let Err(e) = profiles::save(&file, &all) {
                    log::warn!("Profile zurücksetzen: {e}");
                }
            }
        }
        for e in &res.errors {
            log::warn!("Aufräumen: {e}");
        }
        Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn log_message(level: String, message: String) {
    let msg: String = message.chars().take(4000).collect();
    match level.as_str() {
        "error" => log::error!(target: "ui", "{msg}"),
        "warn" => log::warn!(target: "ui", "{msg}"),
        _ => log::info!(target: "ui", "{msg}"),
    }
}

#[tauri::command]
async fn open_log_folder(app: tauri::AppHandle) -> Result<(), String> {
    let dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        launch::open_path(&dir).map_err(|e| format!("{}: {e}", i18n::t("Ordner ließ sich nicht öffnen", "Could not open folder")))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Befehle der App sind nur für das Hauptfenster da, nie für das Browserfenster mit fremden Webseiten.
fn main_window_only(handler: impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static) -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    move |invoke| {
        let label = invoke.message.webview_ref().label();
        if label != "main" {
            log::warn!("Befehl {} aus Fenster „{label}“ abgelehnt", invoke.message.command());
            invoke.resolver.reject("not allowed");
            return true;
        }
        handler(invoke)
    }
}

fn log_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};
    tauri_plugin_log::Builder::new()
        .clear_targets()
        .targets([Target::new(TargetKind::LogDir { file_name: Some("beamng-mod-manager".into()) }), Target::new(TargetKind::Stdout)])
        .level(log::LevelFilter::Info)
        // Bibliotheken nur, wenn etwas schiefgeht
        .level_for("reqwest", log::LevelFilter::Warn)
        .level_for("hyper", log::LevelFilter::Warn)
        .level_for("hyper_util", log::LevelFilter::Warn)
        .level_for("rustls", log::LevelFilter::Warn)
        .level_for("tao", log::LevelFilter::Warn)
        .level_for("wry", log::LevelFilter::Warn)
        .max_file_size(2_000_000)
        .rotation_strategy(RotationStrategy::KeepSome(3))
        .timezone_strategy(TimezoneStrategy::UseLocal)
        // muss nach timezone_strategy kommen, das setzt das Format sonst zurück
        .format(|out, message, record| {
            let t = TimezoneStrategy::UseLocal.get_now();
            out.finish(format_args!(
                "[{:04}-{:02}-{:02}][{:02}:{:02}:{:02}][{}][{}] {}",
                t.year(),
                u8::from(t.month()),
                t.day(),
                t.hour(),
                t.minute(),
                t.second(),
                record.level(),
                record.target(),
                // Benutzerordner und -name nie ins Log schreiben
                anon::anonymize(&message.to_string())
            ))
        })
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    i18n::init_from_env();
    // Logs aus älteren Versionen nachträglich anonymisieren, bevor der Logger sie öffnet
    if let Some(dir) = anon::log_dir("dev.pchocker.beamngmm") {
        anon::scrub_log_dir(&dir);
    }
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("Absturz: {info}");
        default_hook(info);
    }));
    tauri::Builder::default()
        .plugin(log_plugin())
        .setup(|app| {
            log::info!(
                "Start: BeamNG Mod Manager {} auf {} ({})",
                env!("CARGO_PKG_VERSION"),
                sysinfo::System::long_os_version().unwrap_or_default(),
                std::env::consts::ARCH
            );
            if let Ok(dir) = app.path().app_data_dir() {
                app.state::<AppState>().index.load_key(dir.join("index-api-key"));
            }
            webkit::catch_downloads(app.handle());
            Ok(())
        })
        // Fenstergröße, -position und Maximiert-Zustand merken (Hauptfenster + Mod-Browser).
        // Sichtbarkeit/Rahmen bewusst nicht, sonst bleibt ein beim Beenden verstecktes Fenster unsichtbar.
        // Unter Wayland ignoriert der Compositor gesetzte Positionen; Größe klappt trotzdem.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(main_window_only(tauri::generate_handler![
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
            get_details,
            open_store,
            set_language,
            log_message,
            get_quarantine,
            resolve_quarantine,
            get_ask_other_sites,
            set_ask_other_sites,
            virustotal,
            virustotal_hash,
            open_log_folder,
            get_profiles,
            switch_profile,
            create_profile,
            rename_profile,
            delete_profile,
            assign_profile,
            find_problems,
            get_ignored,
            set_ignored,
            index_list,
            index_detail,
            index_key_status,
            set_index_key,
            open_index_link,
            install_resource,
            get_downloads,
            clear_downloads,
            get_bookmarks,
            add_bookmark,
            remove_bookmark,
            check_updates,
            update_mod,
            scan_cleanup,
            run_cleanup
        ]))
        .build(tauri::generate_context!())
        .expect("Fehler beim Starten der Anwendung")
        .run(|app, event| webkit::on_run_event(app, &event));
}
