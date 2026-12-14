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

/// Dateien, die keinen echten Konflikt bedeuten: Doku, Vorschaubilder, Betriebssystem-Müll.
/// Texturen (.dds, Bilder in art/ oder textures/) zählen weiter, die überschreiben wirklich etwas.
fn ignored(path: &str) -> bool {
    // Dateien im Wurzelverzeichnis (readme, info.json …) lädt BeamNG nicht als Inhalt
    if !path.contains('/') || path.starts_with("mod_info/") || path.starts_with("__macosx/") {
        return true;
    }
    let file = path.rsplit('/').next().unwrap_or(path);
    let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    if matches!(file, ".ds_store" | "thumbs.db" | "desktop.ini") {
        return true;
    }
    const DOC_EXT: &[&str] = &["txt", "md", "pdf", "rtf", "doc", "docx", "url", "nfo"];
    const DOC_NAMES: &[&str] = &["readme", "read_me", "license", "licence", "changelog", "credits", "install", "anleitung"];
    if DOC_EXT.contains(&ext) || (ext.is_empty() && DOC_NAMES.iter().any(|n| stem.starts_with(n))) {
        return true;
    }
    const IMG_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];
    if IMG_EXT.contains(&ext) {
        let segs: Vec<&str> = path.split('/').collect();
        let is_texture = segs.iter().any(|s| matches!(*s, "art" | "textures" | "texture" | "materials"));
        let preview_name = ["preview", "thumb", "screenshot", "default"].iter().any(|n| stem.contains(n));
        // vehicles/<auto>/<config>.jpg = Vorschaubild einer Konfiguration
        let vehicle_thumb = segs.len() == 3 && segs[0] == "vehicles";
        // levels/<map>/preview.jpg u.ä.
        let level_preview = segs.len() == 3 && segs[0] == "levels";
        return !is_texture && (preview_name || vehicle_thumb || level_preview);
    }
    false
}

fn normalize(p: &str) -> String {
    p.replace('\\', "/").trim_start_matches('/').to_lowercase()
}

/// Alle Dateien eines Mods (klein geschrieben, mit `/`), ohne Filter. `None`, wenn die Zip kaputt ist.
pub fn raw_files_of(path: &Path) -> Option<Vec<String>> {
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
        } else {
            return None;
        }
    Some(out)
}

pub fn files_of(path: &Path) -> Vec<String> {
    let mut out = raw_files_of(path).unwrap_or_default();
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
    fn ignores_docs_previews_and_junk() {
        for p in [
            "vehicles/pickup/readme.txt",
            "my_mod/README.md",
            "vehicles/pickup/license",
            "vehicles/pickup/sport.jpg",
            "vehicles/pickup/default.png",
            "levels/mymap/preview.jpg",
            "ui/modules/x/screenshot_1.png",
            "__macosx/vehicles/a.jbeam",
            "vehicles/pickup/.ds_store",
        ] {
            assert!(ignored(&p.to_lowercase()), "{p} sollte ignoriert werden");
        }
        for p in [
            "vehicles/pickup/engine.jbeam",
            "vehicles/pickup/sport.pc",
            "vehicles/pickup/textures/body_d.png",
            "vehicles/pickup/body_d.dds",
            "levels/mymap/art/terrain/grass.png",
            "levels/mymap/info.json",
            "lua/ge/extensions/installer.lua",
            "scripts/credits.lua",
        ] {
            assert!(!ignored(p), "{p} ist echter Inhalt");
        }
    }

    #[test]
    fn finds_overlapping_files_between_mods() {
        let t = tempfile::tempdir().unwrap();
        let m = t.path();
        make_zip(&m.join("a.zip"), &["vehicles/pickup/engine.jbeam", "vehicles/pickup/a.pc", "vehicles/pickup/a.jpg", "info.json"]);
        make_zip(&m.join("b.zip"), &["Vehicles/Pickup/Engine.jbeam", "info.json", "mod_info/X/info.json"]);
        make_zip(&m.join("c.zip"), &["levels/mymap/info.json", "info.json", "vehicles/pickup/readme.txt"]);
        make_zip(&m.join("e.zip"), &["vehicles/pickup/readme.txt", "vehicles/pickup/a.jpg"]);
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
