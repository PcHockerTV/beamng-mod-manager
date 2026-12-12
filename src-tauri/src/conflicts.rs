//! Konflikterkennung: Welche Mods liefern dieselben Dateien?
//! Der Mod, der später geladen wird, gewinnt – das ist für Nutzer selten gewollt.

use crate::mods::ModInfo;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub mod_a: String,
    pub mod_b: String,
    pub file_count: usize,
    /// Die ersten betroffenen Dateien (gekürzt)
    pub files: Vec<String>,
}

const MAX_FILES: usize = 30;

/// Dateien, die praktisch jeder Mod hat und die keinen echten Konflikt bedeuten.
fn ignored(path: &str) -> bool {
    !path.contains('/') // Dateien im Wurzelverzeichnis (readme, info.json …) lädt BeamNG nicht als Inhalt
        || path.starts_with("mod_info/")
}

fn normalize(p: &str) -> String {
    p.replace('\\', "/").trim_start_matches('/').to_lowercase()
}

pub fn files_of(path: &Path) -> Vec<String> {
    let mut out = vec![];
    if path.is_dir() {
        fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
            let Ok(rd) = fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(base, &p, out);
                } else if let Ok(rel) = p.strip_prefix(base) {
                    out.push(normalize(&rel.to_string_lossy()));
                }
            }
        }
        walk(path, path, &mut out);
    } else if let Ok(f) = fs::File::open(path)
        && let Ok(mut zip) = zip::ZipArchive::new(f) {
            for i in 0..zip.len() {
                if let Ok(entry) = zip.by_index_raw(i)
                    && !entry.is_dir()
                        && let Ok(name) = entry.name() {
                            out.push(normalize(&name));
                        }
            }
        }
    out.retain(|p| !ignored(p));
    out
}

pub fn find_conflicts(mods: &[ModInfo]) -> Vec<Conflict> {
    let mut owners: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, m) in mods.iter().enumerate() {
        for f in files_of(&m.path) {
            let v = owners.entry(f).or_default();
            if !v.contains(&i) {
                v.push(i);
            }
        }
    }
    let mut pairs: BTreeMap<(usize, usize), Vec<String>> = BTreeMap::new();
    for (file, idx) in owners {
        for a in 0..idx.len() {
            for b in a + 1..idx.len() {
                let key = (idx[a].min(idx[b]), idx[a].max(idx[b]));
                pairs.entry(key).or_default().push(file.clone());
            }
        }
    }
    pairs
        .into_iter()
        .map(|((a, b), mut files)| {
            files.sort();
            let file_count = files.len();
            files.truncate(MAX_FILES);
            Conflict { mod_a: mods[a].name.clone(), mod_b: mods[b].name.clone(), file_count, files }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::list_mods;
    use std::io::Write;

    fn make_zip(path: &Path, files: &[&str]) {
        let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for f in files {
            w.start_file(*f, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(b"x").unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn finds_overlapping_files_between_mods() {
        let t = tempfile::tempdir().unwrap();
        let m = t.path();
        make_zip(&m.join("a.zip"), &["vehicles/pickup/engine.jbeam", "vehicles/pickup/a.pc", "info.json"]);
        make_zip(&m.join("b.zip"), &["Vehicles/Pickup/Engine.jbeam", "info.json", "mod_info/X/info.json"]);
        make_zip(&m.join("c.zip"), &["levels/mymap/info.json", "info.json"]);
        fs::create_dir_all(m.join("unpacked/d/vehicles/pickup")).unwrap();
        fs::write(m.join("unpacked/d/vehicles/pickup/a.pc"), "x").unwrap();

        let mods = list_mods(m).unwrap();
        let c = find_conflicts(&mods);
        assert_eq!(
            c,
            vec![
                Conflict { mod_a: "a".into(), mod_b: "b".into(), file_count: 1, files: vec!["vehicles/pickup/engine.jbeam".into()] },
                Conflict { mod_a: "a".into(), mod_b: "d".into(), file_count: 1, files: vec!["vehicles/pickup/a.pc".into()] },
            ]
        );
    }
}
