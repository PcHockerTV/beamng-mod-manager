//! Schreibende Aktionen: Mods aktivieren/deaktivieren und löschen.
//!
//! Sicherheitsregeln:
//! - Nichts anfassen, solange BeamNG läuft (das Spiel überschreibt `db.json` beim Beenden).
//! - Vor jedem Schreiben `db.json.bak` anlegen, atomar schreiben (tmp + rename).
//! - Nur Pfade innerhalb des Mod-Ordners löschen, und zwar in den Papierkorb.

use crate::i18n::t;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub fn game_running() -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};
    // Wenn die Prozessliste nicht lesbar ist, lieber "läuft nicht" annehmen als die App zu blockieren.
    let Ok(mut sys) = System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing())) else {
        return false;
    };
    let _ = sys.refresh_processes(ProcessesToUpdate::All, true);
    sys.processes().values().any(|p| is_game_process(&p.name().to_string_lossy()))
}

pub fn is_game_process(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with("beamng.drive") || n.starts_with("beamng.x64") || n.starts_with("beamng.drive.x64")
}

pub(crate) fn ensure_not_running() -> Result<(), String> {
    if game_running() {
        Err(t("BeamNG läuft gerade. Bitte erst das Spiel schließen, sonst überschreibt es die Änderungen.", "BeamNG is running. Please close the game first, otherwise it overwrites the changes.").into())
    } else {
        Ok(())
    }
}

pub(crate) fn read_db(mods_folder: &Path) -> Result<Value, String> {
    let p = mods_folder.join("db.json");
    if !p.exists() {
        return Ok(json!({ "mods": {} }));
    }
    let s = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", t("db.json nicht lesbar", "db.json is not readable")))?;
    serde_json::from_str(&s).map_err(|e| format!("{}: {e}", t("db.json ist kaputt, ich fasse sie lieber nicht an", "db.json is broken, not touching it")))
}

pub(crate) fn write_db(mods_folder: &Path, db: &Value) -> Result<(), String> {
    let p = mods_folder.join("db.json");
    if p.exists() {
        fs::copy(&p, mods_folder.join("db.json.bak")).map_err(|e| format!("{}: {e}", t("Backup fehlgeschlagen", "Backup failed")))?;
    }
    let tmp = mods_folder.join("db.json.tmp");
    let data = serde_json::to_string_pretty(db).map_err(|e| e.to_string())?;
    fs::write(&tmp, data).map_err(|e| format!("{}: {e}", t("Schreiben fehlgeschlagen", "Write failed")))?;
    fs::rename(&tmp, &p).map_err(|e| format!("{}: {e}", t("Schreiben fehlgeschlagen", "Write failed")))
}

pub(crate) fn mods_map(db: &mut Value) -> &mut Map<String, Value> {
    if !db.is_object() {
        *db = json!({});
    }
    let obj = db.as_object_mut().unwrap();
    if !obj.get("mods").is_some_and(Value::is_object) {
        obj.insert("mods".into(), json!({}));
    }
    obj.get_mut("mods").unwrap().as_object_mut().unwrap()
}

/// Pfad relativ zum User-Ordner im BeamNG-Format, z.B. `/mods/repo/x.zip`.
fn game_path(mods_folder: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(mods_folder).unwrap_or(path);
    let rel = rel.to_string_lossy().replace('\\', "/");
    format!("/mods/{rel}")
}

/// Prüft, dass `path` wirklich im Mod-Ordner liegt (Schutz vor Unfug).
fn inside(mods_folder: &Path, path: &Path) -> Result<PathBuf, String> {
    let base = fs::canonicalize(mods_folder).map_err(|e| format!("{}: {e}", t("Mod-Ordner nicht gefunden", "Mods folder not found")))?;
    let p = fs::canonicalize(path).map_err(|e| format!("{}: {e}", t("Mod nicht gefunden", "Mod not found")))?;
    if p.starts_with(&base) && p != base {
        Ok(p)
    } else {
        Err(t("Pfad liegt nicht im Mod-Ordner.", "Path is not inside the mods folder.").into())
    }
}

pub fn set_active_unchecked(mods_folder: &Path, key: &str, path: &Path, active: bool) -> Result<(), String> {
    inside(mods_folder, path)?;
    let mut db = read_db(mods_folder)?;
    let mods = mods_map(&mut db);
    match mods.get_mut(key).and_then(Value::as_object_mut) {
        Some(entry) => {
            entry.insert("active".into(), Value::Bool(active));
        }
        None => {
            // Spiel kennt den Mod noch nicht: Minimal-Eintrag, den BeamNG beim Start ergänzt.
            let gp = game_path(mods_folder, path);
            let dirname = format!("{}/", gp.rsplit_once('/').map(|(d, _)| d).unwrap_or("/mods"));
            mods.insert(
                key.to_string(),
                json!({ "active": active, "modname": key, "filename": gp, "fullpath": gp, "dirname": dirname }),
            );
        }
    }
    write_db(mods_folder, &db)
}

pub fn set_active(mods_folder: &Path, key: &str, path: &Path, active: bool) -> Result<(), String> {
    ensure_not_running()?;
    set_active_unchecked(mods_folder, key, path, active)
}

pub fn delete_unchecked(mods_folder: &Path, key: &str, path: &Path) -> Result<(), String> {
    let p = inside(mods_folder, path)?;
    trash::delete(&p).map_err(|e| format!("{}: {e}", t("Konnte nicht in den Papierkorb verschieben", "Could not move to trash")))?;
    let mut db = read_db(mods_folder)?;
    if mods_map(&mut db).remove(key).is_some() {
        write_db(mods_folder, &db)?;
    }
    Ok(())
}

pub fn delete(mods_folder: &Path, key: &str, path: &Path) -> Result<(), String> {
    ensure_not_running()?;
    delete_unchecked(mods_folder, key, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, write};

    fn setup() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        create_dir_all(t.path().join("repo")).unwrap();
        write(t.path().join("car.zip"), b"x").unwrap();
        write(t.path().join("repo/map.zip"), b"x").unwrap();
        write(
            t.path().join("db.json"),
            r#"{"header":{"version":1.1},"mods":{"car":{"active":true,"filename":"/mods/car.zip","stat":{"x":1}}}}"#,
        )
        .unwrap();
        t
    }

    fn db(t: &tempfile::TempDir) -> Value {
        serde_json::from_str(&fs::read_to_string(t.path().join("db.json")).unwrap()).unwrap()
    }

    #[test]
    fn toggles_existing_entry_and_keeps_other_fields() {
        let t = setup();
        set_active_unchecked(t.path(), "car", &t.path().join("car.zip"), false).unwrap();
        let d = db(&t);
        assert_eq!(d["mods"]["car"]["active"], false);
        assert_eq!(d["mods"]["car"]["stat"]["x"], 1);
        assert_eq!(d["header"]["version"], 1.1);
        assert!(t.path().join("db.json.bak").exists());
    }

    #[test]
    fn adds_minimal_entry_for_unknown_mod() {
        let t = setup();
        set_active_unchecked(t.path(), "map", &t.path().join("repo/map.zip"), false).unwrap();
        let d = db(&t);
        assert_eq!(d["mods"]["map"]["active"], false);
        assert_eq!(d["mods"]["map"]["dirname"], "/mods/repo/");
        assert_eq!(d["mods"]["map"]["filename"], "/mods/repo/map.zip");
    }

    #[test]
    fn refuses_paths_outside_mods_folder() {
        let t = setup();
        let outside = tempfile::NamedTempFile::new().unwrap();
        assert!(set_active_unchecked(t.path(), "x", outside.path(), true).is_err());
        assert!(delete_unchecked(t.path(), "x", outside.path()).is_err());
        assert!(delete_unchecked(t.path(), "x", t.path()).is_err());
    }

    #[test]
    fn broken_db_is_not_overwritten() {
        let t = setup();
        write(t.path().join("db.json"), "{kaputt").unwrap();
        assert!(set_active_unchecked(t.path(), "car", &t.path().join("car.zip"), false).is_err());
        assert_eq!(fs::read_to_string(t.path().join("db.json")).unwrap(), "{kaputt");
    }

    #[test]
    fn recognizes_game_process_names() {
        assert!(is_game_process("BeamNG.drive.x64"));
        assert!(is_game_process("BeamNG.drive.x64.exe"));
        assert!(!is_game_process("beamng-mod-manager"));
        assert!(!is_game_process("steam"));
    }
}
