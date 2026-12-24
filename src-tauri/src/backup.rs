//! Backup: kompletter Mod-Ordner (Zips, entpackte Mods, Repo-Abos, db.json) in eine Datei,
//! plus die Herkunfts-Notizen der App. Mods sind meist schon Zips, daher ohne Kompression.
//!
//! Aufbau der Backup-Datei (.zip):
//!   bmm-backup.json   – Kennung + Version
//!   bmm-meta.json     – Herkunft je Mod (Dateiname -> ModMeta)
//!   mods/...          – Inhalt des Mod-Ordners

use crate::i18n::t;
use crate::manage::{mods_map, read_db, write_db};
use crate::store::{self, ModMeta};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

const MARKER: &str = "bmm-backup.json";
const META: &str = "bmm-meta.json";
const ALIASES: &str = "bmm-aliases.json";
/// Obergrenze für die JSON-Dateien im Backup, die komplett in den Speicher gelesen werden
const MAX_JSON: u64 = 64 * 1024 * 1024;

/// Dateien, die nicht ins Backup gehören (temporär oder von uns erzeugt).
fn skip(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.ends_with(".tmp") || name.ends_with(".part") || name == "db.json.bak"
}

fn collect(base: &Path, dir: &Path, out: &mut Vec<(PathBuf, String, u64)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(base, &p, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            let rel = rel.to_string_lossy().replace('\\', "/");
            if !skip(&rel) {
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                out.push((p, rel, size));
            }
        }
    }
}

pub fn export(
    mods_folder: &Path,
    dest: &Path,
    meta: &HashMap<String, ModMeta>,
    aliases: &HashMap<String, String>,
    progress: impl Fn(u64, u64),
) -> Result<usize, String> {
    if !mods_folder.is_dir() {
        return Err(t("Mod-Ordner existiert nicht.", "Mods folder does not exist.").into());
    }
    let mut files = vec![];
    collect(mods_folder, mods_folder, &mut files);
    let total: u64 = files.iter().map(|f| f.2).sum();

    let tmp = dest.with_extension("part");
    let mut w = zip::ZipWriter::new(fs::File::create(&tmp).map_err(|e| format!("{}: {e}", t("Zieldatei nicht schreibbar", "Target file not writable")))?);
    let small = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    w.start_file(MARKER, small).map_err(|e| e.to_string())?;
    w.write_all(json!({ "format": "beamng-mod-manager-backup", "version": 1, "created": store::now(), "files": files.len() }).to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    w.start_file(META, small).map_err(|e| e.to_string())?;
    w.write_all(serde_json::to_string(meta).unwrap().as_bytes()).map_err(|e| e.to_string())?;
    w.start_file(ALIASES, small).map_err(|e| e.to_string())?;
    w.write_all(serde_json::to_string(aliases).unwrap().as_bytes()).map_err(|e| e.to_string())?;

    let mut done = 0u64;
    let mut buf = vec![0u8; 1 << 20];
    for (path, rel, size) in &files {
        let opts = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .large_file(*size >= u32::MAX as u64);
        w.start_file(format!("mods/{rel}"), opts).map_err(|e| e.to_string())?;
        let mut f = fs::File::open(path).map_err(|e| format!("{rel}: {}: {e}", t("nicht lesbar", "not readable")))?;
        loop {
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n]).map_err(|e| format!("{}: {e}", t("Schreiben fehlgeschlagen (Platte voll?)", "Write failed (disk full?)")))?;
            done += n as u64;
            progress(done, total);
        }
    }
    w.finish().map_err(|e| e.to_string())?;
    fs::rename(&tmp, dest).map_err(|e| e.to_string())?;
    Ok(files.len())
}

pub struct Imported {
    pub files: usize,
    pub meta: HashMap<String, ModMeta>,
    pub aliases: HashMap<String, String>,
}

fn read_json<T: serde::de::DeserializeOwned + Default>(zip: &mut zip::ZipArchive<fs::File>, name: &str) -> T {
    zip.by_name(name)
        .ok()
        .and_then(|f| {
            let mut s = String::new();
            f.take(MAX_JSON).read_to_string(&mut s).ok()?;
            serde_json::from_str(&s).ok()
        })
        .unwrap_or_default()
}

pub fn import(mods_folder: &Path, src: &Path, progress: impl Fn(u64, u64)) -> Result<Imported, String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(src).map_err(|e| format!("{}: {e}", t("Backup nicht lesbar", "Backup not readable")))?)
        .map_err(|_| t("Das ist keine gültige Backup-Datei.", "This is not a valid backup file.").to_string())?;
    if zip.by_name(MARKER).is_err() {
        return Err(t("Das ist kein Backup dieser App (bmm-backup.json fehlt).", "This is not a backup of this app (bmm-backup.json missing).").into());
    }
    let mut meta: HashMap<String, ModMeta> = read_json(&mut zip, META);
    let mut aliases: HashMap<String, String> = read_json(&mut zip, ALIASES);
    // Die Notizen gehören zu Dateien im Mod-Ordner, Pfade haben darin nichts verloren
    meta.retain(|k, _| store::is_plain_name(k));
    aliases.retain(|k, _| store::is_plain_name(k));

    let total: u64 = (0..zip.len()).filter_map(|i| zip.by_index_raw(i).ok().map(|e| e.size())).fold(0, u64::saturating_add);
    if crate::security::is_zip_bomb(total, fs::metadata(src).map(|m| m.len()).unwrap_or(0)) {
        return Err(crate::security::zip_bomb_message());
    }
    fs::create_dir_all(mods_folder).map_err(|e| e.to_string())?;
    let mut done = 0u64;
    let mut count = 0;
    let mut backup_db: Option<Value> = None;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        // Schutz vor "../"-Tricks: nur sauber eingeschlossene Pfade unter mods/
        let Some(path) = entry.enclosed_name() else { continue };
        let Ok(rel) = path.strip_prefix("mods") else { continue };
        if entry.is_dir() || rel.as_os_str().is_empty() {
            continue;
        }
        if rel == Path::new("db.json") {
            let mut s = String::new();
            entry.take(MAX_JSON).read_to_string(&mut s).map_err(|e| e.to_string())?;
            backup_db = serde_json::from_str(&s).ok();
            continue;
        }
        let dest = mods_folder.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = dest.with_file_name(format!(".{}.part", dest.file_name().unwrap().to_string_lossy()));
        {
            let mut out = fs::File::create(&tmp).map_err(|e| format!("{}: {e}", t("Schreiben fehlgeschlagen", "Write failed")))?;
            std::io::copy(&mut entry, &mut out).map_err(|e| format!("{}: {e}", t("Schreiben fehlgeschlagen (Platte voll?)", "Write failed (disk full?)")))?;
        }
        if dest.exists() && trash::delete(&dest).is_err() {
            let _ = fs::remove_file(&dest);
        }
        fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
        done += entry.size();
        count += 1;
        progress(done, total);
    }

    // Aktiv-Status aus dem Backup übernehmen, vorhandene andere Einträge behalten
    if let Some(mut bdb) = backup_db {
        let mut db = read_db(mods_folder)?;
        let target = mods_map(&mut db);
        for (k, v) in std::mem::take(mods_map(&mut bdb)) {
            target.insert(k, v);
        }
        write_db(mods_folder, &db)?;
    }
    Ok(Imported { files: count, meta, aliases })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, write};

    #[test]
    fn import_drops_notes_with_paths() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("b.zip");
        let note = r#"{"origin":"beamng","pageUrl":null,"resourceId":1,"versionId":1,"installedAt":1}"#;
        let mut w = zip::ZipWriter::new(fs::File::create(&file).unwrap());
        for (n, body) in [
            (MARKER, "{}".to_string()),
            (META, format!(r#"{{"ok.zip":{note},"../../x":{note},"/etc/x":{note}}}"#)),
            (ALIASES, r#"{"ok.zip":"Ok","../x":"X"}"#.to_string()),
            ("mods/ok.zip", "x".to_string()),
        ] {
            w.start_file(n, SimpleFileOptions::default()).unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap();
        let imp = import(&t.path().join("mods"), &file, |_, _| {}).unwrap();
        assert_eq!(imp.files, 1);
        assert_eq!(imp.meta.keys().collect::<Vec<_>>(), ["ok.zip"]);
        assert_eq!(imp.aliases.keys().collect::<Vec<_>>(), ["ok.zip"]);
    }

    #[test]
    fn export_then_import_roundtrip() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("a/mods");
        create_dir_all(src.join("repo")).unwrap();
        create_dir_all(src.join("unpacked/wip/vehicles")).unwrap();
        write(src.join("car.zip"), b"car").unwrap();
        write(src.join("repo/map.zip"), b"map").unwrap();
        write(src.join("unpacked/wip/vehicles/x.jbeam"), b"x").unwrap();
        write(src.join("db.json.bak"), b"alt").unwrap();
        write(src.join("db.json"), r#"{"mods":{"car":{"active":false},"map":{"active":true}}}"#).unwrap();
        let mut meta = HashMap::new();
        meta.insert("car.zip".to_string(), ModMeta { origin: store::Origin::Other, page_url: None, resource_id: None, version_id: None, installed_at: 1 });

        let file = t.path().join("backup.zip");
        let mut aliases = HashMap::new();
        aliases.insert("car.zip".to_string(), "Mein Auto".to_string());
        let n = export(&src, &file, &meta, &aliases, |_, _| {}).unwrap();
        assert_eq!(n, 4); // car, map, x.jbeam, db.json (ohne .bak)

        // Ziel hat schon einen anderen Mod und einen eigenen db-Eintrag
        let dst = t.path().join("b/mods");
        create_dir_all(&dst).unwrap();
        write(dst.join("other.zip"), b"o").unwrap();
        write(dst.join("db.json"), r#"{"mods":{"other":{"active":true},"car":{"active":true}}}"#).unwrap();

        let imp = import(&dst, &file, |_, _| {}).unwrap();
        assert_eq!(imp.files, 3);
        assert_eq!(imp.meta, meta);
        assert_eq!(imp.aliases, aliases);
        assert_eq!(fs::read(dst.join("car.zip")).unwrap(), b"car");
        assert_eq!(fs::read(dst.join("repo/map.zip")).unwrap(), b"map");
        assert!(dst.join("unpacked/wip/vehicles/x.jbeam").exists());
        assert!(dst.join("other.zip").exists());
        let db: Value = serde_json::from_str(&fs::read_to_string(dst.join("db.json")).unwrap()).unwrap();
        assert_eq!(db["mods"]["car"]["active"], false, "Backup gewinnt");
        assert_eq!(db["mods"]["other"]["active"], true, "Rest bleibt");
    }

    #[test]
    fn rejects_foreign_zip() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("x.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&f).unwrap());
        w.start_file("mods/../../evil.txt", SimpleFileOptions::default()).unwrap();
        w.write_all(b"x").unwrap();
        w.finish().unwrap();
        assert!(import(&t.path().join("m"), &f, |_, _| {}).is_err());
    }

    #[test]
    fn ignores_path_traversal_entries() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("x.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&f).unwrap());
        w.start_file(MARKER, SimpleFileOptions::default()).unwrap();
        w.write_all(b"{}").unwrap();
        w.start_file("mods/../../evil.txt", SimpleFileOptions::default()).unwrap();
        w.write_all(b"x").unwrap();
        w.start_file("mods/ok.zip", SimpleFileOptions::default()).unwrap();
        w.write_all(b"x").unwrap();
        w.finish().unwrap();
        let m = t.path().join("deep/m");
        let imp = import(&m, &f, |_, _| {}).unwrap();
        assert_eq!(imp.files, 1);
        assert!(m.join("ok.zip").exists());
        assert!(!t.path().join("evil.txt").exists());
    }
}
