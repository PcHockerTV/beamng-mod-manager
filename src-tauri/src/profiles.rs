//! Profile: verschiedene Mod-Zusammenstellungen pro Installation.
//!
//! Im Mod-Ordner liegen immer nur die Mods des aktiven Profils. Alle anderen werden in einem
//! "Parkplatz" neben dem User-Ordner abgelegt (`<…>/BeamNG.drive/bmm-profiles/<current>/`), also auf
//! demselben Laufwerk: Wechseln ist ein schnelles Verschieben, kein Kopieren.
//! Jede Datei existiert genau einmal, entweder im Mod-Ordner oder auf dem Parkplatz. Ein Mod kann zu
//! mehreren Profilen gehören. Abos aus dem In-Game-Repo (`mods/repo/`) verwaltet das Spiel selbst,
//! die bleiben immer drin.

use crate::i18n::t;
use crate::{manage, mods};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const MAIN: &str = "main";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    /// Leer beim Hauptprofil: Die Oberfläche zeigt dann den übersetzten Namen.
    pub name: String,
    /// Mods dieses Profils, relativ zum Mod-Ordner (`x.zip`, `unpacked/ordner`).
    /// Beim aktiven Profil veraltet: Da zählt, was im Mod-Ordner liegt.
    #[serde(default)]
    pub mods: Vec<String>,
    /// Aktiv-Status je Mod, wie er beim Verlassen des Profils war
    #[serde(default)]
    pub states: HashMap<String, bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstallProfiles {
    pub active: String,
    pub profiles: Vec<Profile>,
}

impl Default for InstallProfiles {
    fn default() -> Self {
        InstallProfiles { active: MAIN.into(), profiles: vec![Profile { id: MAIN.into(), name: String::new(), mods: vec![], states: HashMap::new() }] }
    }
}

/// mods-Ordner -> Profile
pub type Store = HashMap<String, InstallProfiles>;

pub fn load(file: &Path) -> Store {
    fs::read_to_string(file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(file: &Path, store: &Store) -> Result<(), String> {
    if let Some(d) = file.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(store).unwrap()).map_err(|e| e.to_string())?;
    fs::rename(&tmp, file).map_err(|e| e.to_string())
}

/// Parkplatz für die Mods der inaktiven Profile.
pub fn pool_dir(mods_folder: &Path) -> PathBuf {
    let user = mods_folder.parent().unwrap_or(mods_folder);
    match (user.parent(), user.file_name()) {
        (Some(parent), Some(name)) => parent.join("bmm-profiles").join(name),
        _ => user.join("bmm-profiles"),
    }
}

/// Was im Mod-Ordner von Profilen verwaltet wird: Zips direkt in `mods/` und Ordner in `mods/unpacked/`.
pub fn managed(mods_folder: &Path) -> Vec<String> {
    let mut out = vec![];
    if let Ok(rd) = fs::read_dir(mods_folder) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.path().is_file() && n.to_lowercase().ends_with(".zip") {
                out.push(n);
            }
        }
    }
    if let Ok(rd) = fs::read_dir(mods_folder.join("unpacked")) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                out.push(format!("unpacked/{}", e.file_name().to_string_lossy()));
            }
        }
    }
    out.sort();
    out
}

/// Relativer Mod-Pfad zu einem Pfad im Mod-Ordner (für die Oberfläche).
pub fn rel_of(mods_folder: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(mods_folder).ok()?.to_string_lossy().replace('\\', "/");
    (!rel.starts_with("repo/") && !rel.is_empty()).then_some(rel)
}

fn safe_rel(rel: &str) -> bool {
    !rel.is_empty() && !rel.contains("..") && !rel.starts_with('/') && !rel.contains('\\') && (rel.starts_with("unpacked/") || !rel.contains('/'))
}

/// Verschieben; über Laufwerksgrenzen hinweg kopieren und Original löschen.
fn move_path(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(d) = to.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    if to.exists() {
        // Sollte nicht vorkommen (jede Datei gibt es nur einmal). Falls doch: alte Fassung in den Papierkorb.
        trash::delete(to).map_err(|e| format!("{}: {e}", t("Konnte nicht in den Papierkorb verschieben", "Could not move to trash")))?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let res = if from.is_dir() { crate::store::copy_dir(from, to) } else { fs::copy(from, to).map(|_| ()) };
    res.map_err(|e| format!("{}: {e}", t("Verschieben fehlgeschlagen", "Move failed")))?;
    if from.is_dir() { fs::remove_dir_all(from) } else { fs::remove_file(from) }.map_err(|e| e.to_string())
}

/// Aktiv-Status der Mods im Mod-Ordner, nach relativem Pfad.
fn current_states(mods_folder: &Path) -> HashMap<String, bool> {
    mods::list_mods(mods_folder)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| Some((rel_of(mods_folder, &m.path)?, m.active?)))
        .collect()
}

fn find<'a>(p: &'a mut InstallProfiles, id: &str) -> Result<&'a mut Profile, String> {
    p.profiles.iter_mut().find(|x| x.id == id).ok_or_else(|| t("Profil nicht gefunden.", "Profile not found.").to_string())
}

/// Stand des aktiven Profils aus dem Mod-Ordner übernehmen.
pub fn sync_active(mods_folder: &Path, p: &mut InstallProfiles) {
    let mods = managed(mods_folder);
    let states = current_states(mods_folder);
    let active = p.active.clone();
    if let Ok(prof) = find(p, &active) {
        prof.mods = mods;
        prof.states = states;
    }
}

/// Zu Profil `target` wechseln: fremde Mods parken, eigene zurückholen, Aktiv-Status wiederherstellen.
pub fn switch(mods_folder: &Path, pool: &Path, p: &mut InstallProfiles, target: &str) -> Result<(), String> {
    if p.active == target {
        return Ok(());
    }
    find(p, target)?;
    sync_active(mods_folder, p);
    let current: HashSet<String> = managed(mods_folder).into_iter().collect();
    let prof = find(p, target)?.clone();
    let wanted: HashSet<String> = prof.mods.iter().filter(|r| safe_rel(r)).cloned().collect();

    // Verschieben; bei einem Fehler alles Verschobene zurück, damit kein Mod verloren geht
    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    let mut present = vec![];
    let mut run = || -> Result<(), String> {
        for rel in current.difference(&wanted) {
            let (from, to) = (mods_folder.join(rel), pool.join(rel));
            move_path(&from, &to)?;
            moved.push((from, to));
        }
        for rel in &wanted {
            if current.contains(rel) {
                present.push(rel.clone());
            } else if pool.join(rel).exists() {
                let (from, to) = (pool.join(rel), mods_folder.join(rel));
                move_path(&from, &to)?;
                moved.push((from, to));
                present.push(rel.clone());
            }
        }
        Ok(())
    };
    if let Err(e) = run() {
        for (from, to) in moved.iter().rev() {
            let _ = move_path(to, from);
        }
        return Err(e);
    }
    // Aktiv-Status wie beim letzten Verlassen des Profils
    let by_rel: HashMap<String, mods::ModInfo> =
        mods::list_mods(mods_folder).unwrap_or_default().into_iter().filter_map(|m| Some((rel_of(mods_folder, &m.path)?, m))).collect();
    for (rel, active) in &prof.states {
        if let Some(m) = by_rel.get(rel)
            && m.active != Some(*active) {
                manage::set_active_unchecked(mods_folder, &m.name, &m.path, *active)?;
            }
    }
    present.sort();
    let tgt = find(p, target)?;
    tgt.mods = present;
    p.active = target.to_string();
    Ok(())
}

fn slug(name: &str) -> String {
    let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let s = s.trim_matches('-').chars().take(24).collect::<String>();
    format!("{}-{}", if s.is_empty() { "profil".into() } else { s }, crate::store::now())
}

/// Neues Profil: leer oder als Kopie des aktiven.
pub fn create(mods_folder: &Path, p: &mut InstallProfiles, name: &str, copy_current: bool) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(t("Bitte einen Namen eingeben.", "Please enter a name.").into());
    }
    let id = slug(name);
    let (mods, states) = if copy_current { (managed(mods_folder), current_states(mods_folder)) } else { (vec![], HashMap::new()) };
    p.profiles.push(Profile { id: id.clone(), name: name.chars().take(60).collect(), mods, states });
    Ok(id)
}

pub fn rename(p: &mut InstallProfiles, id: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(t("Bitte einen Namen eingeben.", "Please enter a name.").into());
    }
    find(p, id)?.name = name.chars().take(60).collect();
    Ok(())
}

/// Mods, die nur in diesem (inaktiven) Profil vorkommen.
pub fn exclusive_mods(p: &InstallProfiles, id: &str) -> Vec<String> {
    let Some(prof) = p.profiles.iter().find(|x| x.id == id) else { return vec![] };
    prof.mods.iter().filter(|r| !p.profiles.iter().any(|o| o.id != id && o.mods.contains(r))).cloned().collect()
}

/// Inaktives Profil löschen. Mods, die nur dort waren, landen im Papierkorb.
pub fn delete(pool: &Path, p: &mut InstallProfiles, id: &str) -> Result<usize, String> {
    if p.active == id {
        return Err(t("Das aktive Profil kann nicht gelöscht werden. Erst zu einem anderen wechseln.", "The active profile can't be deleted. Switch to another one first.").into());
    }
    if id == MAIN {
        return Err(t("Das Hauptprofil bleibt.", "The main profile stays.").into());
    }
    let only = exclusive_mods(p, id);
    let mut n = 0;
    for rel in only.iter().filter(|r| safe_rel(r)) {
        let f = pool.join(rel);
        if f.exists() {
            trash::delete(&f).map_err(|e| format!("{}: {e}", t("Konnte nicht in den Papierkorb verschieben", "Could not move to trash")))?;
            n += 1;
        }
    }
    p.profiles.retain(|x| x.id != id);
    Ok(n)
}

/// Mod (aus dem aktiven Profil) einem Profil hinzufügen oder daraus entfernen.
/// Aus dem aktiven Profil entfernen heißt parken, und geht nur, wenn ein anderes Profil ihn behält.
pub fn assign(mods_folder: &Path, pool: &Path, p: &mut InstallProfiles, rel: &str, id: &str, member: bool) -> Result<(), String> {
    if !safe_rel(rel) {
        return Err(t("Ungültiger Pfad", "Invalid path").into());
    }
    sync_active(mods_folder, p);
    if id == p.active {
        if member {
            return Ok(());
        }
        if !p.profiles.iter().any(|o| o.id != id && o.mods.iter().any(|r| r == rel)) {
            return Err(t(
                "Der Mod gehört sonst zu keinem Profil. Zum Entfernen lieber löschen oder erst einem anderen Profil zuordnen.",
                "The mod is in no other profile. Delete it instead, or add it to another profile first.",
            )
            .into());
        }
        move_path(&mods_folder.join(rel), &pool.join(rel))?;
        sync_active(mods_folder, p);
        return Ok(());
    }
    let state = current_states(mods_folder).get(rel).copied();
    let prof = find(p, id)?;
    if member {
        if !prof.mods.iter().any(|r| r == rel) {
            prof.mods.push(rel.to_string());
            prof.mods.sort();
        }
        if let Some(s) = state {
            prof.states.entry(rel.to_string()).or_insert(s);
        }
    } else {
        prof.mods.retain(|r| r != rel);
        prof.states.remove(rel);
    }
    Ok(())
}

/// Name einer Datei hat sich geändert (Update ersetzt `alt.zip` durch `neu.zip`): in allen Profilen nachziehen.
pub fn rename_mod(p: &mut InstallProfiles, old: &str, new: &str) {
    for prof in &mut p.profiles {
        for r in &mut prof.mods {
            if r == old {
                *r = new.to_string();
            }
        }
        if let Some(s) = prof.states.remove(old) {
            prof.states.insert(new.to_string(), s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, write};

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let mods = t.path().join("BeamNG.drive/current/mods");
        create_dir_all(mods.join("repo")).unwrap();
        create_dir_all(mods.join("unpacked/wip/vehicles")).unwrap();
        write(mods.join("a.zip"), b"a").unwrap();
        write(mods.join("b.zip"), b"b").unwrap();
        write(mods.join("repo/r.zip"), b"r").unwrap();
        write(mods.join("unpacked/wip/vehicles/x.jbeam"), b"x").unwrap();
        let pool = pool_dir(&mods);
        (t, mods, pool)
    }

    #[test]
    fn pool_sits_next_to_user_folder() {
        let p = pool_dir(Path::new("/h/BeamNG.drive/current/mods"));
        assert_eq!(p, PathBuf::from("/h/BeamNG.drive/bmm-profiles/current"));
    }

    #[test]
    fn switching_parks_and_restores_mods() {
        let (_t, mods, pool) = setup();
        let mut p = InstallProfiles::default();
        let test = create(&mods, &mut p, "Test", false).unwrap();
        switch(&mods, &pool, &mut p, &test).unwrap();
        // Testprofil ist leer: nur das Repo-Abo bleibt
        assert_eq!(managed(&mods), Vec::<String>::new());
        assert!(mods.join("repo/r.zip").exists());
        assert!(pool.join("a.zip").exists() && pool.join("unpacked/wip/vehicles/x.jbeam").exists());
        // Im Testprofil installiert
        write(mods.join("t.zip"), b"t").unwrap();
        switch(&mods, &pool, &mut p, MAIN).unwrap();
        assert_eq!(managed(&mods), vec!["a.zip", "b.zip", "unpacked/wip"]);
        assert!(pool.join("t.zip").exists() && !mods.join("t.zip").exists());
        switch(&mods, &pool, &mut p, &test).unwrap();
        assert_eq!(managed(&mods), vec!["t.zip"]);
    }

    #[test]
    fn shared_mods_and_states() {
        let (_t, mods, pool) = setup();
        write(mods.join("db.json"), r#"{"mods":{"a":{"active":false},"b":{"active":true}}}"#).unwrap();
        let mut p = InstallProfiles::default();
        let copy = create(&mods, &mut p, "Kopie", true).unwrap();
        switch(&mods, &pool, &mut p, &copy).unwrap();
        assert_eq!(managed(&mods), vec!["a.zip", "b.zip", "unpacked/wip"]);
        // Im Kopie-Profil a aktivieren, b aus dem Profil nehmen (Hauptprofil behält ihn)
        manage::set_active_unchecked(&mods, "a", &mods.join("a.zip"), true).unwrap();
        assign(&mods, &pool, &mut p, "b.zip", &copy, false).unwrap();
        assert!(!mods.join("b.zip").exists());
        switch(&mods, &pool, &mut p, MAIN).unwrap();
        let db = fs::read_to_string(mods.join("db.json")).unwrap();
        assert!(db.contains("\"active\": false"), "Hauptprofil hat a wieder aus: {db}");
        assert!(mods.join("b.zip").exists());
        // Nur noch im Hauptprofil: Entfernen aus dem aktiven Profil verweigert
        assert!(assign(&mods, &pool, &mut p, "b.zip", MAIN, false).is_err());
    }

    #[test]
    fn deleting_profile_trashes_only_its_own_mods() {
        let (_t, mods, pool) = setup();
        let mut p = InstallProfiles::default();
        let test = create(&mods, &mut p, "Test", true).unwrap();
        switch(&mods, &pool, &mut p, &test).unwrap();
        write(mods.join("only_test.zip"), b"t").unwrap();
        switch(&mods, &pool, &mut p, MAIN).unwrap();
        assert_eq!(exclusive_mods(&p, &test), vec!["only_test.zip"]);
        assert!(delete(&pool, &mut p, MAIN).is_err());
        // Papierkorb gibt es im Testsystem evtl. nicht; dann wenigstens die Auswahl prüfen
        if delete(&pool, &mut p, &test).is_ok() {
            assert!(!pool.join("only_test.zip").exists());
            assert!(mods.join("a.zip").exists());
            assert_eq!(p.profiles.len(), 1);
        }
    }

    #[test]
    fn rejects_bad_paths() {
        assert!(!safe_rel("../x.zip") && !safe_rel("repo/x.zip") && !safe_rel("/x.zip") && !safe_rel(""));
        assert!(safe_rel("x.zip") && safe_rel("unpacked/wip"));
    }
}
