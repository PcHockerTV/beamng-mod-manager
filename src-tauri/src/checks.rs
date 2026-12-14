//! Problem-Erkennung: typische Fehler, an denen Mods in BeamNG scheitern.
//! Alles rein statisch (Dateiliste + ein Blick in .jbeam-Dateien), es wird nichts ausgeführt.

use crate::mods::ModInfo;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    /// Stabiler Schlüssel zum Ignorieren
    pub key: String,
    /// Mod-Name wie in der Liste (db.json-Schlüssel) bzw. Datei-/Ordnername
    pub mod_name: String,
    pub file_name: String,
    /// Art des Problems, die Oberfläche übersetzt sie
    pub kind: String,
    /// Betroffene Fahrzeuge, Karten, Ordner …
    pub items: Vec<String>,
}

impl Problem {
    fn new(mod_name: &str, file_name: &str, kind: &str, items: Vec<String>) -> Self {
        Problem { key: format!("{kind}:{file_name}:{}", items.join(",")), mod_name: mod_name.into(), file_name: file_name.into(), kind: kind.into(), items }
    }
}

/// Ordner im Mod, die BeamNG tatsächlich lädt
const CONTENT_DIRS: &[&str] =
    &["vehicles", "levels", "art", "lua", "scripts", "ui", "settings", "gameplay", "core", "campaigns", "shaders", "locales", "trackeditor", "flowgraphs"];
const MAX_JBEAM: u64 = 4 * 1024 * 1024;
const MAX_LUA: u64 = 1024 * 1024;
const MAX_LUA_HINTS: usize = 8;

fn add_lua(lua: &mut Vec<String>, rel: &str, code: &str) {
    for (line, what) in crate::security::lua_hints(code) {
        if lua.len() >= MAX_LUA_HINTS {
            return;
        }
        lua.push(format!("{rel}:{line} ({what})"));
    }
}

struct Content {
    files: Vec<String>,
    /// Auffällige Stellen in Lua-Dateien: "pfad:zeile (grund)"
    lua: Vec<String>,
    /// Fahrzeuge mit einem Hauptteil (`"slotType": "main"`), also echte neue Fahrzeuge
    main_vehicles: BTreeSet<String>,
}

fn is_main_part(text: &str) -> bool {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    t.contains("\"slottype\":\"main\"")
}

fn vehicle_of(path: &str) -> Option<String> {
    let mut segs = path.split('/');
    (segs.next()? == "vehicles").then(|| segs.next().map(str::to_string)).flatten().filter(|v| path.matches('/').count() >= 2 && !v.is_empty())
}

fn read_content(path: &Path) -> Option<Content> {
    let mut files = vec![];
    let mut lua = vec![];
    let mut main_vehicles = BTreeSet::new();
    if path.is_dir() {
        fn walk(base: &Path, dir: &Path, files: &mut Vec<String>, mains: &mut BTreeSet<String>, lua: &mut Vec<String>) {
            let Ok(rd) = fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(base, &p, files, mains, lua);
                } else if let Ok(rel) = p.strip_prefix(base) {
                    let rel = rel.to_string_lossy().replace('\\', "/").to_lowercase();
                    if rel.ends_with(".lua")
                        && e.metadata().map(|m| m.len() <= MAX_LUA).unwrap_or(false)
                        && let Ok(code) = fs::read_to_string(&p)
                    {
                        add_lua(lua, &rel, &code);
                    }
                    if rel.ends_with(".jbeam")
                        && e.metadata().map(|m| m.len() <= MAX_JBEAM).unwrap_or(false)
                        && let Some(v) = vehicle_of(&rel)
                        && fs::read_to_string(&p).map(|s| is_main_part(&s)).unwrap_or(false)
                    {
                        mains.insert(v);
                    }
                    files.push(rel);
                }
            }
        }
        walk(path, path, &mut files, &mut main_vehicles, &mut lua);
        return Some(Content { files, lua, main_vehicles });
    }
    let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    for i in 0..zip.len() {
        let Ok(mut entry) = zip.by_index(i) else { continue };
        if entry.is_dir() {
            continue;
        }
        let Ok(name) = entry.name().map(|n| n.replace('\\', "/").trim_start_matches('/').to_lowercase()) else { continue };
        if name.ends_with(".lua") && entry.size() <= MAX_LUA && lua.len() < MAX_LUA_HINTS {
            let mut s = String::new();
            if entry.read_to_string(&mut s).is_ok() {
                add_lua(&mut lua, &name, &s);
            }
        } else if name.ends_with(".jbeam") && entry.size() <= MAX_JBEAM
            && let Some(v) = vehicle_of(&name)
            && !main_vehicles.contains(&v)
        {
            let mut s = String::new();
            if entry.read_to_string(&mut s).is_ok() && is_main_part(&s) {
                main_vehicles.insert(v);
            }
        }
        files.push(name);
    }
    Some(Content { files, lua, main_vehicles })
}

fn top_dirs(files: &[String]) -> BTreeSet<String> {
    files.iter().filter_map(|f| f.split_once('/').map(|(d, _)| d.to_string())).filter(|d| d != "__macosx").collect()
}

fn check_mod(m: &ModInfo) -> Vec<Problem> {
    let p = |kind: &str, items: Vec<String>| Problem::new(&m.name, &m.file_name, kind, items);
    let Some(c) = read_content(&m.path) else { return vec![p("unreadable", vec![])] };
    if c.files.is_empty() {
        return vec![p("empty", vec![])];
    }
    // Sicherheit zuerst: Programme fürs Betriebssystem, Pfad-Tricks, auffälliges Lua
    let mut out = vec![];
    if m.path.is_file() {
        match crate::security::scan_zip(&m.path) {
            Ok(s) if !s.executables.is_empty() => out.push(p("executables", s.executables.into_iter().take(10).collect())),
            Ok(_) => {}
            Err(_) => out.push(p("unsafe_zip", vec![])),
        }
    } else {
        let ex: Vec<String> = c.files.iter().filter(|f| crate::security::is_exec_name(f)).take(10).cloned().collect();
        if !ex.is_empty() {
            out.push(p("executables", ex));
        }
    }
    if !c.lua.is_empty() {
        out.push(p("lua_suspicious", c.lua.clone()));
    }
    let tops = top_dirs(&c.files);
    let has_content = tops.iter().any(|d| CONTENT_DIRS.contains(&d.as_str()));
    if !has_content {
        let zips: Vec<String> = c.files.iter().filter(|f| f.ends_with(".zip")).map(|f| f.rsplit('/').next().unwrap_or(f).to_string()).collect();
        // Eine Ebene zu tief verpackt? (meinmod/vehicles/… statt vehicles/…)
        let wrapped: Vec<String> = tops
            .iter()
            .filter(|d| c.files.iter().any(|f| f.strip_prefix(&format!("{d}/")).and_then(|r| r.split_once('/')).is_some_and(|(sub, _)| CONTENT_DIRS.contains(&sub))))
            .cloned()
            .collect();
        if !zips.is_empty() {
            out.push(p("nested_zip", zips));
        } else if !wrapped.is_empty() {
            out.push(p("extra_folder", wrapped));
        } else {
            out.push(p("no_content", vec![]));
        }
        return out;
    }

    // Fahrzeuge: neues Fahrzeug (Hauptteil) ohne info.json bzw. ohne Konfiguration
    let mut missing_info = vec![];
    let mut missing_config = vec![];
    for v in &c.main_vehicles {
        let prefix = format!("vehicles/{v}/");
        let in_v: Vec<&String> = c.files.iter().filter(|f| f.starts_with(&prefix)).collect();
        if !in_v.iter().any(|f| {
            let n = &f[prefix.len()..];
            !n.contains('/') && n.starts_with("info") && n.ends_with(".json")
        }) {
            missing_info.push(v.clone());
        }
        if !in_v.iter().any(|f| f.ends_with(".pc")) {
            missing_config.push(v.clone());
        }
    }
    if !missing_info.is_empty() {
        out.push(p("vehicle_missing_info", missing_info));
    }
    if !missing_config.is_empty() {
        out.push(p("vehicle_missing_config", missing_config));
    }

    // Karten: Gelände ohne Hauptdatei bzw. Karte ohne info.json
    let mut levels: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for f in &c.files {
        if let Some(rest) = f.strip_prefix("levels/")
            && let Some((lvl, inner)) = rest.split_once('/')
        {
            levels.entry(lvl.to_string()).or_default().push(inner);
        }
    }
    let mut missing_main = vec![];
    let mut level_missing_info = vec![];
    for (lvl, inner) in &levels {
        let has_ter = inner.iter().any(|f| f.ends_with(".ter"));
        let has_main = inner.iter().any(|f| *f == "main.level.json" || f.ends_with(".mis") || f.starts_with("main/"));
        let has_info = inner.contains(&"info.json");
        if has_ter && !has_main {
            missing_main.push(lvl.clone());
        } else if has_main && has_ter && !has_info {
            level_missing_info.push(lvl.clone());
        }
    }
    if !missing_main.is_empty() {
        out.push(p("level_missing_main", missing_main));
    }
    if !level_missing_info.is_empty() {
        out.push(p("level_missing_info", level_missing_info));
    }
    out
}

/// Dinge im Mod-Ordner, die BeamNG gar nicht lädt: Archive, die keine Zip sind, und Ordner an der falschen Stelle.
fn check_folder(mods_folder: &Path) -> Vec<Problem> {
    let mut out = vec![];
    let Ok(rd) = fs::read_dir(mods_folder) else { return out };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let lower = name.to_lowercase();
        let path = e.path();
        if path.is_dir() {
            if !matches!(lower.as_str(), "repo" | "unpacked" | "multiplayer") && !lower.starts_with('.') {
                out.push(Problem::new(&name, &name, "stray_folder", vec![]));
            }
        } else if [".rar", ".7z", ".tar", ".gz", ".tgz"].iter().any(|x| lower.ends_with(x)) {
            out.push(Problem::new(&name, &name, "not_zip", vec![]));
        }
    }
    out
}

pub fn find_problems(mods_folder: &Path, mods: &[ModInfo]) -> Vec<Problem> {
    let mut out = check_folder(mods_folder);
    for m in mods {
        out.extend(check_mod(m));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::list_mods;
    use std::io::Write;

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (f, body) in files {
            w.start_file(*f, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap();
    }

    const MAIN: &str = r#"{ "mycar": { "information": {}, "slotType" : "main" } }"#;

    fn kinds(probs: &[Problem], file: &str) -> Vec<(String, Vec<String>)> {
        probs.iter().filter(|p| p.file_name == file).map(|p| (p.kind.clone(), p.items.clone())).collect()
    }

    #[test]
    fn finds_typical_problems() {
        let t = tempfile::tempdir().unwrap();
        let m = t.path();
        make_zip(&m.join("good_car.zip"), &[("vehicles/mycar/mycar.jbeam", MAIN), ("vehicles/mycar/info.json", "{}"), ("vehicles/mycar/base.pc", "{}")]);
        make_zip(&m.join("bad_car.zip"), &[("vehicles/mycar2/mycar.jbeam", MAIN)]);
        make_zip(&m.join("parts_only.zip"), &[("vehicles/pickup/turbo.jbeam", r#"{"turbo":{"slotType":"pickup_engine"}}"#)]);
        make_zip(&m.join("configs.zip"), &[("vehicles/pickup/drift.pc", "{}"), ("vehicles/pickup/info_drift.json", "{}")]);
        make_zip(&m.join("wrapped.zip"), &[("MyMod/vehicles/x/a.jbeam", "{}"), ("readme.txt", "hi")]);
        make_zip(&m.join("zipinzip.zip"), &[("real_mod.zip", "x"), ("readme.txt", "hi")]);
        make_zip(&m.join("nothing.zip"), &[("readme.txt", "hi")]);
        make_zip(&m.join("map.zip"), &[("levels/mymap/terrain.ter", "x"), ("levels/mymap/art/a.dds", "x")]);
        make_zip(&m.join("map2.zip"), &[("levels/m2/terrain.ter", "x"), ("levels/m2/main.level.json", "{}")]);
        make_zip(&m.join("prefab_addon.zip"), &[("levels/italy/prefabs/x.prefab", "x")]);
        fs::write(m.join("broken.zip"), b"not a zip").unwrap();
        make_zip(&m.join("sus.zip"), &[("lua/ge/extensions/x.lua", "local a = 1\nos.execute('del')\n"), ("vehicles/pickup/a.pc", "{}"), ("tool.exe", "MZ")]);
        fs::write(m.join("pack.rar"), b"x").unwrap();
        fs::create_dir_all(m.join("extracted_mod/vehicles")).unwrap();
        fs::create_dir_all(m.join("repo")).unwrap();

        let mods = list_mods(m).unwrap();
        let p = find_problems(m, &mods);
        let k = |f| kinds(&p, f);
        assert!(k("good_car.zip").is_empty());
        assert_eq!(k("bad_car.zip"), vec![("vehicle_missing_info".into(), vec!["mycar2".into()]), ("vehicle_missing_config".into(), vec!["mycar2".into()])]);
        assert!(k("parts_only.zip").is_empty(), "Teile für vorhandene Autos sind ok");
        assert!(k("configs.zip").is_empty(), "Konfigurationspakete sind ok");
        assert_eq!(k("wrapped.zip"), vec![("extra_folder".into(), vec!["mymod".into()])]);
        assert_eq!(k("zipinzip.zip"), vec![("nested_zip".into(), vec!["real_mod.zip".into()])]);
        assert_eq!(k("nothing.zip"), vec![("no_content".into(), vec![])]);
        assert_eq!(k("map.zip"), vec![("level_missing_main".into(), vec!["mymap".into()])]);
        assert_eq!(k("map2.zip"), vec![("level_missing_info".into(), vec!["m2".into()])]);
        assert!(k("prefab_addon.zip").is_empty(), "Erweiterungen vorhandener Karten sind ok");
        assert_eq!(k("broken.zip"), vec![("unreadable".into(), vec![])]);
        assert_eq!(
            k("sus.zip"),
            vec![("executables".into(), vec!["tool.exe".into()]), ("lua_suspicious".into(), vec!["lua/ge/extensions/x.lua:2 (os.execute)".into()])]
        );
        assert!(k("good_car.zip").is_empty());
        assert_eq!(k("pack.rar"), vec![("not_zip".into(), vec![])]);
        assert_eq!(k("extracted_mod"), vec![("stray_folder".into(), vec![])]);
        assert!(p.iter().all(|x| x.file_name != "repo"));
        assert_eq!(p.iter().find(|x| x.file_name == "map.zip").unwrap().key, "level_missing_main:map.zip:mymap");
    }
}
