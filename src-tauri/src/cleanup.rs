//! Aufräumen: Cache, alte Versionsordner, Update-Backups, Logs und auf Wunsch alle Mods löschen.
//!
//! Hintergrund: Unter Windows hat der BeamNG-Launcher "Clear Cache" und Co., unter Linux startet das
//! Spiel direkt und man kommt da nicht ran. Der Aufbau eines BeamNG-Basisordners:
//!
//! ```text
//! …/BeamNG/BeamNG.drive/          (Windows/Proton: AppData/Local, Linux: ~/.local/share)
//!   current/                      aktiver User-Ordner
//!     temp/  (cache/, cache.*)    Cache, baut das Spiel neu auf
//!     mods/                       alle Mods inkl. repo/ und db.json
//!     backup/                     Dateien, die "Clear Cache" im Launcher weggeräumt hat
//!     *.log, *.dmp                Logs, Absturzberichte
//!   0.31/, 0.32/ …                User-Ordner alter Versionen (altes Layout)
//!   <sonstiges>/                  Backups, die das Spiel bei großen Updates anlegt
//!   bmm-profiles/<current>/       geparkte Mods unserer Profile
//! …/BeamNG.drive/0.30/            noch älteres Layout ohne "BeamNG/" davor
//! steamapps/shadercache/284160/   Shader-Cache von Steam/Proton (nur Proton)
//! ```
//!
//! Sicherheitsregeln:
//! - Gelöscht wird nur, was ein frischer Scan selbst gefunden hat (die Oberfläche schickt nur IDs).
//! - Nie ein User-Ordner einer erkannten Installation oder etwas, das einen enthält.
//! - Ordner neben dem User-Ordner nur, wenn der Basisordner wirklich `BeamNG.drive` heißt.
//! - Verlinkte Ordner werden nicht angeboten, Symlinks nie verfolgt.

use crate::detect::STEAM_APP_ID;
use crate::i18n::t;
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    /// temp/, cache/: baut das Spiel beim nächsten Start neu auf
    Cache,
    /// Steam-Shader-Cache des Proton-Spiels
    ShaderCache,
    /// User-Ordner alter Spielversionen
    OldVersion,
    /// Update-Backups und sonstige Ordner neben dem User-Ordner
    Backup,
    /// Logs und Absturzberichte
    Logs,
    /// Der komplette mods-Ordner
    Mods,
    /// Geparkte Mods anderer Profile
    ProfilePool,
}

impl Category {
    /// Standardmäßig angehakt? Nur was garantiert nicht gebraucht wird.
    fn preselect(self) -> bool {
        matches!(self, Category::Cache | Category::OldVersion | Category::Logs)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupItem {
    pub id: String,
    /// User-Ordner der Installation, zu der das gehört
    pub user_folder: String,
    pub category: Category,
    /// Name zum Anzeigen (Ordnername, Version …)
    pub label: String,
    pub paths: Vec<PathBuf>,
    pub size_bytes: u64,
    pub files: u64,
    pub preselect: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResult {
    pub deleted: usize,
    pub freed_bytes: u64,
    pub errors: Vec<String>,
    /// User-Ordner, deren Profil-Parkplatz gelöscht wurde (Profile zurücksetzen)
    pub pools_removed: Vec<String>,
}

fn is_version_name(name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    parts.len() >= 2 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn is_cache_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n == "temp" || n == "cache" || n.starts_with("cache.")
}

fn is_log_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".log") || n.ends_with(".dmp") || n.starts_with("beamng.log")
}

/// Größe und Dateizahl, ohne Symlinks zu folgen.
pub fn measure(p: &Path) -> (u64, u64) {
    let Ok(md) = fs::symlink_metadata(p) else { return (0, 0) };
    if md.is_dir() {
        let mut total = (0, 0);
        if let Ok(rd) = fs::read_dir(p) {
            for e in rd.flatten() {
                let (s, f) = measure(&e.path());
                total.0 += s;
                total.1 += f;
            }
        }
        total
    } else {
        (md.len(), 1)
    }
}

fn eq_name(p: &Path, name: &str) -> bool {
    p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
}

fn dirs_in(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(p)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// Steam-Bibliothek aus einem Pfad im Proton-Prefix (`<lib>/steamapps/compatdata/284160/…`).
fn steam_library_of(user_folder: &Path) -> Option<PathBuf> {
    let comps: Vec<Component> = user_folder.components().collect();
    let i = comps.windows(3).position(|w| {
        w[0].as_os_str().eq_ignore_ascii_case("steamapps") && w[1].as_os_str() == "compatdata" && w[2].as_os_str() == STEAM_APP_ID
    })?;
    Some(comps[..i].iter().collect())
}

/// Findet alles, was sich bei diesen User-Ordnern aufräumen lässt.
/// `protect`: alle bekannten User-Ordner (auch nicht ausgewählte), die nie angefasst werden.
pub fn scan(user_folders: &[PathBuf], protect: &[PathBuf]) -> Vec<CleanupItem> {
    let mut out: Vec<CleanupItem> = vec![];
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let protect: Vec<PathBuf> = protect.iter().chain(user_folders).map(|p| fs::canonicalize(p).unwrap_or_else(|_| p.clone())).collect();

    for uf in user_folders {
        let ufs = uf.to_string_lossy().into_owned();
        let mut add = |category: Category, label: String, paths: Vec<PathBuf>, id: Option<String>| {
            let paths: Vec<PathBuf> = paths
                .into_iter()
                .filter(|p| {
                    let c = fs::canonicalize(p).unwrap_or_else(|_| p.clone());
                    // nie einen User-Ordner oder dessen Eltern
                    !protect.iter().any(|u| u.starts_with(&c)) && seen.insert(c)
                })
                .collect();
            if paths.is_empty() {
                return;
            }
            let (size_bytes, files) = paths.iter().map(|p| measure(p)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            let id = id.unwrap_or_else(|| paths[0].to_string_lossy().into_owned());
            out.push(CleanupItem { id, user_folder: ufs.clone(), category, label, paths, size_bytes, files, preselect: category.preselect() });
        };

        // Im User-Ordner
        for d in dirs_in(uf) {
            let name = d.file_name().unwrap().to_string_lossy().into_owned();
            if is_cache_name(&name) {
                add(Category::Cache, name, vec![d], None);
            } else if name.eq_ignore_ascii_case("backup") {
                add(Category::Backup, name, vec![d], None);
            }
        }
        let logs: Vec<PathBuf> = fs::read_dir(uf)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file()) && is_log_name(&p.file_name().unwrap().to_string_lossy()))
                    .collect()
            })
            .unwrap_or_default();
        if !logs.is_empty() {
            let mut logs = logs;
            logs.sort();
            add(Category::Logs, format!("{} ×", logs.len()), logs, Some(format!("{ufs}#logs")));
        }
        let mods = uf.join("mods");
        // verlinkter mods-Ordner (z. B. auf anderer Platte): Finger weg
        if fs::symlink_metadata(&mods).is_ok_and(|m| m.is_dir()) {
            add(Category::Mods, "mods".into(), vec![mods], None);
        }

        // Neben dem User-Ordner, nur in einem echten BeamNG.drive-Basisordner
        let Some(base) = uf.parent().filter(|b| eq_name(b, "BeamNG.drive")) else { continue };
        let uf_name = uf.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for d in dirs_in(base) {
            let name = d.file_name().unwrap().to_string_lossy().into_owned();
            if d == *uf || name.eq_ignore_ascii_case("current") {
                continue;
            }
            if name == "bmm-profiles" {
                let pool = d.join(&uf_name);
                if pool.is_dir() {
                    add(Category::ProfilePool, uf_name.clone(), vec![pool], None);
                }
            } else if is_version_name(&name) {
                add(Category::OldVersion, name, vec![d], None);
            } else if is_cache_name(&name) {
                add(Category::Cache, name, vec![d], None);
            } else {
                add(Category::Backup, name, vec![d], None);
            }
        }
        // Älteres Layout: …/BeamNG.drive/<version> ohne "BeamNG/" davor
        if let Some(parent) = base.parent().filter(|p| eq_name(p, "BeamNG")) {
            if let Some(legacy) = parent.parent().map(|p| p.join("BeamNG.drive")).filter(|l| l.is_dir() && l != base) {
                for d in dirs_in(&legacy) {
                    let name = d.file_name().unwrap().to_string_lossy().into_owned();
                    if is_version_name(&name) {
                        add(Category::OldVersion, name, vec![d], None);
                    } else if is_cache_name(&name) {
                        add(Category::Cache, name, vec![d], None);
                    }
                }
            }
        }
        // Proton: Shader-Cache von Steam
        if let Some(lib) = steam_library_of(uf) {
            let sc = lib.join("steamapps/shadercache").join(STEAM_APP_ID);
            if sc.is_dir() {
                add(Category::ShaderCache, STEAM_APP_ID.into(), vec![sc], None);
            }
        }
    }
    out
}

fn remove(p: &Path, to_trash: bool) -> Result<(), String> {
    let md = fs::symlink_metadata(p).map_err(|e| e.to_string())?;
    if to_trash {
        return trash::delete(p).map_err(|e| e.to_string());
    }
    if md.is_dir() {
        fs::remove_dir_all(p).map_err(|e| e.to_string())
    } else {
        fs::remove_file(p).map_err(|e| e.to_string())
    }
}

/// Löscht die gewählten Einträge. Erlaubt ist nur, was ein frischer Scan wieder findet.
pub fn delete(ids: &[String], user_folders: &[PathBuf], protect: &[PathBuf], to_trash: bool) -> CleanupResult {
    let items = scan(user_folders, protect);
    let mut res = CleanupResult::default();
    for id in ids {
        let Some(item) = items.iter().find(|i| &i.id == id) else {
            res.errors.push(format!("{}: {id}", t("Nicht (mehr) gefunden, übersprungen", "Not found (anymore), skipped")));
            continue;
        };
        let mut ok = true;
        for p in &item.paths {
            if let Err(e) = remove(p, to_trash) {
                ok = false;
                res.errors.push(format!("{}: {e}", p.display()));
            }
        }
        if ok {
            res.deleted += 1;
            res.freed_bytes += item.size_bytes;
            if item.category == Category::ProfilePool {
                res.pools_removed.push(item.user_folder.clone());
            }
        }
        log::info!("Aufräumen {:?} {} ({} Bytes): {}", item.category, item.label, item.size_bytes, if ok { "ok" } else { "Fehler" });
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, write};

    fn find<'a>(items: &'a [CleanupItem], cat: Category, label: &str) -> Option<&'a CleanupItem> {
        items.iter().find(|i| i.category == cat && i.label == label)
    }

    fn setup() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let local = t.path().join("AppData/Local");
        let base = local.join("BeamNG/BeamNG.drive");
        let uf = base.join("current");
        create_dir_all(uf.join("temp/vehicles")).unwrap();
        write(uf.join("temp/vehicles/a.cache"), vec![0u8; 100]).unwrap();
        create_dir_all(uf.join("mods/repo")).unwrap();
        write(uf.join("mods/repo/x.zip"), b"zip").unwrap();
        create_dir_all(uf.join("settings")).unwrap();
        write(uf.join("settings/game.json"), b"{}").unwrap();
        write(uf.join("beamng.log"), b"log").unwrap();
        write(uf.join("crash.dmp"), b"dump").unwrap();
        create_dir_all(base.join("0.32/mods")).unwrap();
        write(base.join("0.32/mods/old.zip"), vec![0u8; 50]).unwrap();
        create_dir_all(base.join("backup_2024-05-01_0.32")).unwrap();
        create_dir_all(base.join("bmm-profiles/current")).unwrap();
        create_dir_all(local.join("BeamNG.drive/0.30")).unwrap();
        (t, uf)
    }

    #[test]
    fn finds_everything_with_safe_defaults() {
        let (_t, uf) = setup();
        let items = scan(&[uf.clone()], &[]);
        let cache = find(&items, Category::Cache, "temp").unwrap();
        assert!(cache.preselect);
        assert_eq!((cache.size_bytes, cache.files), (100, 1));
        assert!(find(&items, Category::OldVersion, "0.32").unwrap().preselect);
        assert!(find(&items, Category::OldVersion, "0.30").is_some());
        assert!(!find(&items, Category::Backup, "backup_2024-05-01_0.32").unwrap().preselect);
        assert!(!find(&items, Category::Mods, "mods").unwrap().preselect);
        assert!(!find(&items, Category::ProfilePool, "current").unwrap().preselect);
        let logs = items.iter().find(|i| i.category == Category::Logs).unwrap();
        assert_eq!(logs.paths.len(), 2);
        // Einstellungen und der User-Ordner selbst tauchen nie auf
        assert!(!items.iter().any(|i| i.paths.iter().any(|p| p.ends_with("settings") || *p == uf)));
    }

    #[test]
    fn never_touches_protected_user_folders() {
        let (_t, uf) = setup();
        // Alte Version ist zufällig auch eine erkannte Installation -> tabu
        let other = uf.parent().unwrap().join("0.32");
        let items = scan(&[uf.clone()], &[other.clone()]);
        assert!(find(&items, Category::OldVersion, "0.32").is_none());
    }

    #[test]
    fn foreign_base_folder_is_left_alone() {
        let t = tempfile::tempdir().unwrap();
        let uf = t.path().join("Spiele/meinordner");
        create_dir_all(uf.join("temp")).unwrap();
        create_dir_all(t.path().join("Spiele/0.99")).unwrap();
        create_dir_all(t.path().join("Spiele/Fotos")).unwrap();
        let items = scan(&[uf], &[]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].category, Category::Cache);
    }

    #[test]
    fn deletes_only_scanned_ids() {
        let (_t, uf) = setup();
        let ids = vec![uf.join("temp").to_string_lossy().into_owned(), format!("{}#logs", uf.display()), uf.join("settings").to_string_lossy().into_owned()];
        let r = delete(&ids, &[uf.clone()], &[], false);
        assert_eq!(r.deleted, 2);
        assert_eq!(r.errors.len(), 1);
        assert!(!uf.join("temp").exists() && !uf.join("beamng.log").exists());
        assert!(uf.join("settings/game.json").exists() && uf.join("mods/repo/x.zip").exists());
    }

    #[test]
    fn reports_removed_profile_pool() {
        let (_t, uf) = setup();
        // einzeln joinen, sonst gemischte Trenner unter Windows und die ID passt nicht
        let pool = uf.parent().unwrap().join("bmm-profiles").join("current");
        let r = delete(&[pool.to_string_lossy().into_owned()], &[uf.clone()], &[], false);
        assert_eq!(r.pools_removed, vec![uf.to_string_lossy().into_owned()]);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_not_followed() {
        let (t, uf) = setup();
        let outside = t.path().join("wichtig");
        create_dir_all(&outside).unwrap();
        write(outside.join("datei"), b"x").unwrap();
        std::os::unix::fs::symlink(&outside, uf.parent().unwrap().join("link_backup")).unwrap();
        // verlinkte Ordner werden gar nicht erst angeboten
        let items = scan(&[uf.clone()], &[]);
        assert!(!items.iter().any(|i| i.label == "link_backup"));
        let link = uf.parent().unwrap().join("link_backup");
        let r = delete(&[link.to_string_lossy().into_owned()], &[uf], &[], false);
        assert_eq!(r.deleted, 0);
        assert!(outside.join("datei").exists() && link.exists());
    }

    #[test]
    fn finds_proton_shader_cache() {
        let t = tempfile::tempdir().unwrap();
        let lib = t.path().join("SteamLibrary");
        let uf = lib.join("steamapps/compatdata/284160/pfx/drive_c/users/steamuser/AppData/Local/BeamNG/BeamNG.drive/current");
        create_dir_all(&uf).unwrap();
        create_dir_all(lib.join("steamapps/shadercache/284160/fozpipelinesv6")).unwrap();
        let items = scan(&[uf], &[]);
        let sc = items.iter().find(|i| i.category == Category::ShaderCache).unwrap();
        assert!(!sc.preselect);
    }

    #[test]
    fn version_names() {
        assert!(is_version_name("0.32") && is_version_name("0.18.4.6"));
        assert!(!is_version_name("current") && !is_version_name("0.") && !is_version_name("12"));
    }
}
