//! Lesen des Mod-Ordners und der `mods/db.json`, die BeamNG selbst pflegt.
//!
//! `db.json` hat die Form `{ "mods": { "<modname>": { "active": bool,
//! "dirname": "/mods/repo/", "filename": "...", "fullpath": "...", ... } } }`.
//! Unbekannte Felder werden ignoriert, damit Spiel-Updates nichts kaputt machen.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize, Default)]
struct ModDb {
    #[serde(default)]
    mods: HashMap<String, DbEntry>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct DbEntry {
    #[serde(default)]
    active: Option<bool>,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default, alias = "modID")]
    mod_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ModSource {
    /// `mods/repo/` – vom Spiel aus dem offiziellen Repo abonniert
    Repo,
    /// direkt in `mods/` abgelegt (z.B. von einer Website)
    Manual,
    /// entpackter Ordner in `mods/unpacked/`
    Unpacked,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModInfo {
    /// Schlüssel in `db.json` (normalerweise Dateiname klein, ohne .zip)
    pub name: String,
    /// Vollständiger Pfad zur Zip-Datei bzw. zum entpackten Ordner
    pub path: PathBuf,
    pub file_name: String,
    pub source: ModSource,
    pub size_bytes: u64,
    /// `None` = Spiel kennt den Mod noch nicht (noch nie gestartet seit Installation)
    pub active: Option<bool>,
    pub repo_id: Option<String>,
}

pub fn mod_key(file_name: &str) -> String {
    file_name.trim_end_matches(".zip").trim_end_matches(".ZIP").to_lowercase()
}

fn dir_size(p: &Path) -> u64 {
    fs::read_dir(p)
        .map(|rd| {
            rd.flatten()
                .map(|e| {
                    let path = e.path();
                    if path.is_dir() { dir_size(&path) } else { e.metadata().map(|m| m.len()).unwrap_or(0) }
                })
                .sum()
        })
        .unwrap_or(0)
}

pub fn list_mods(mods_folder: &Path) -> Result<Vec<ModInfo>, String> {
    if !mods_folder.is_dir() {
        return Ok(vec![]);
    }
    let db: ModDb = fs::read_to_string(mods_folder.join("db.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    // Fallback-Index über den Dateinamen, falls der Schlüssel abweicht
    let by_file: HashMap<String, (&String, &DbEntry)> = db
        .mods
        .iter()
        .filter_map(|(k, e)| e.filename.as_ref().map(|f| (f.rsplit('/').next().unwrap_or(f).to_lowercase(), (k, e))))
        .collect();

    let mut out = vec![];
    let mut scan = |dir: &Path, source: ModSource, want_dirs: bool| {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let path = e.path();
            let file_name = e.file_name().to_string_lossy().to_string();
            let is_zip = path.is_file() && file_name.to_lowercase().ends_with(".zip");
            if !(is_zip || (want_dirs && path.is_dir())) {
                continue;
            }
            let derived = mod_key(&file_name);
            let (name, entry) = match db.mods.get(&derived) {
                Some(e) => (derived, Some(e)),
                None => match by_file.get(&file_name.to_lowercase()) {
                    Some((k, e)) => ((*k).clone(), Some(*e)),
                    None => (derived, None),
                },
            };
            let size_bytes = if is_zip { e.metadata().map(|m| m.len()).unwrap_or(0) } else { dir_size(&path) };
            out.push(ModInfo {
                name,
                path: path.clone(),
                file_name,
                source: source.clone(),
                size_bytes,
                active: entry.and_then(|e| e.active),
                repo_id: entry.and_then(|e| e.mod_id.clone()),
            });
        }
    };
    scan(mods_folder, ModSource::Manual, false);
    scan(&mods_folder.join("repo"), ModSource::Repo, false);
    scan(&mods_folder.join("unpacked"), ModSource::Unpacked, true);
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, write};

    #[test]
    fn lists_mods_with_db_state() {
        let t = tempfile::tempdir().unwrap();
        let m = t.path();
        create_dir_all(m.join("repo")).unwrap();
        create_dir_all(m.join("unpacked/my_wip/vehicles")).unwrap();
        write(m.join("Cool_Car.zip"), b"1234").unwrap();
        write(m.join("repo/map_pack.zip"), b"12").unwrap();
        write(m.join("unpacked/my_wip/vehicles/a.jbeam"), b"123").unwrap();
        write(m.join("readme.txt"), b"x").unwrap();
        write(
            m.join("db.json"),
            r#"{"header":{"version":1.1},"mods":{
                "cool_car":{"active":false,"filename":"/mods/Cool_Car.zip"},
                "map_pack":{"active":true,"modID":"M1A2B3","dirname":"/mods/repo/"}}}"#,
        )
        .unwrap();

        let mods = list_mods(m).unwrap();
        assert_eq!(mods.len(), 3);
        let car = &mods[0];
        assert_eq!((car.name.as_str(), car.active, car.size_bytes), ("cool_car", Some(false), 4));
        assert_eq!(car.source, ModSource::Manual);
        let pack = &mods[1];
        assert_eq!((pack.source.clone(), pack.active, pack.repo_id.as_deref()), (ModSource::Repo, Some(true), Some("M1A2B3")));
        let wip = &mods[2];
        assert_eq!((wip.source.clone(), wip.active, wip.size_bytes), (ModSource::Unpacked, None, 3));
    }

    #[test]
    fn missing_or_broken_db_is_fine() {
        let t = tempfile::tempdir().unwrap();
        write(t.path().join("a.zip"), b"").unwrap();
        write(t.path().join("db.json"), b"{kaputt").unwrap();
        let mods = list_mods(t.path()).unwrap();
        assert_eq!(mods[0].active, None);
        assert!(list_mods(&t.path().join("gibtsnicht")).unwrap().is_empty());
    }
}
