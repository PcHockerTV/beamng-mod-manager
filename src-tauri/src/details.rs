//! Infos zu installierten Mods, nur aus den Dateien des Mods selbst (keine Netzabfrage).
//!
//! Mods aus dem offiziellen Repo bringen `mod_info/<ID>/info.json` mit: Titel, Autor, Version, Kategorie
//! und die Kennzeichnung des Autors (`prefix_title`: Alpha, Beta, Experimental, Outdated).
//! Fehlt die Datei, wird die Kategorie am Inhalt erkannt. Den Status raten wir nie.

use crate::checks::is_main_part;
use crate::mods::ModInfo;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

/// `mod_info` enthält Prüfsummen aller Dateien und wird bei großen Karten mehrere hundert KB groß
const MAX_JSON: u64 = 8 * 1024 * 1024;
const MAX_JBEAM: u64 = 4 * 1024 * 1024;
const MAX_ITEMS: usize = 30;

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Vehicle {
    pub name: String,
    /// Wie im Spiel: Car, Truck, Trailer, Prop …
    pub kind: Option<String>,
    pub years: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModDetails {
    /// Kategorie mit denselben Namen wie im Mod-Index, `None` = nicht erkennbar
    pub category: Option<String>,
    /// Kategorie am Inhalt erkannt statt vom Autor angegeben
    pub category_guessed: bool,
    /// Kennzeichnung des Autors, z.B. "Beta"
    pub status: Option<String>,
    /// Der Mod bringt Repo-Daten mit
    pub from_repo: bool,
    pub title: Option<String>,
    pub author: Option<String>,
    pub version: Option<String>,
    pub tag_line: Option<String>,
    pub resource_id: Option<u64>,
    /// Unix-Zeit
    pub first_release: Option<u64>,
    pub last_update: Option<u64>,
    pub rating: Option<f64>,
    pub rating_count: u64,
    pub vehicles: Vec<Vehicle>,
    pub maps: Vec<String>,
    /// Anzahl Fahrzeugkonfigurationen (.pc)
    pub configs: usize,
}

/// Kategorie-IDs von beamng.com
fn repo_category(id: u64) -> Option<&'static str> {
    Some(match id {
        2 | 3 => "vehicles",
        7 => "mods_of_mods",
        8 => "scenarios",
        9 => "maps",
        10 => "ui_apps",
        12 => "skins",
        13 => "sounds",
        15 => "license_plates",
        16 => "automation",
        17 => "track_builder",
        _ => return None,
    })
}

/// Zip oder entpackter Ordner. Pfade in `files` sind klein geschrieben und relativ zum Mod.
enum Source {
    Zip(Box<zip::ZipArchive<fs::File>>, Vec<usize>),
    Dir(Vec<PathBuf>),
}

struct Content {
    files: Vec<String>,
    source: Source,
}

impl Content {
    fn open(path: &Path) -> Option<Content> {
        let mut files = vec![];
        if path.is_dir() {
            fn walk(base: &Path, dir: &Path, files: &mut Vec<String>, paths: &mut Vec<PathBuf>) {
                let Ok(rd) = fs::read_dir(dir) else { return };
                for e in rd.flatten() {
                    let p = e.path();
                    if e.file_type().is_ok_and(|t| t.is_dir()) {
                        walk(base, &p, files, paths);
                    } else if let Ok(rel) = p.strip_prefix(base) {
                        files.push(rel.to_string_lossy().replace('\\', "/").to_lowercase());
                        paths.push(p);
                    }
                }
            }
            let mut paths = vec![];
            walk(path, path, &mut files, &mut paths);
            return Some(Content { files, source: Source::Dir(paths) });
        }
        let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
        let mut idx = vec![];
        for i in 0..zip.len() {
            let Ok(e) = zip.by_index_raw(i) else { continue };
            if e.is_dir() {
                continue;
            }
            let Ok(name) = e.name().map(|n| n.replace('\\', "/").trim_start_matches('/').to_lowercase()) else { continue };
            files.push(name);
            idx.push(i);
        }
        Some(Content { files, source: Source::Zip(Box::new(zip), idx) })
    }

    fn read(&mut self, i: usize, max: u64) -> Option<String> {
        let mut buf = vec![];
        match &mut self.source {
            Source::Zip(zip, idx) => zip.by_index(idx[i]).ok()?.take(max + 1).read_to_end(&mut buf).ok()?,
            Source::Dir(paths) => fs::File::open(&paths[i]).ok()?.take(max + 1).read_to_end(&mut buf).ok()?,
        };
        (buf.len() as u64 <= max).then(|| String::from_utf8_lossy(&buf).trim_start_matches('\u{feff}').to_string())
    }
}

/// Textfeld aus einer info.json. BeamNG verzeiht fehlende Kommas und Kommentare, serde_json nicht,
/// deshalb wird bei kaputtem JSON direkt nach dem Feld gesucht.
fn text_field(json: &Option<Value>, raw: &str, key: &str) -> Option<String> {
    let s = match json {
        Some(v) => v.get(key)?.as_str()?.to_string(),
        None => Regex::new(&format!(r#""{key}"\s*:\s*"([^"\\]*)""#)).ok()?.captures(raw)?[1].to_string(),
    };
    clean(&s)
}

fn clean(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.chars().take(300).collect())
}

fn years(json: &Option<Value>, raw: &str) -> Option<String> {
    let (min, max) = match json {
        Some(v) => {
            let y = v.get("Years")?;
            (y.get("min").and_then(Value::as_i64), y.get("max").and_then(Value::as_i64))
        }
        None => {
            static BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""Years"\s*:\s*\{([^}]*)\}"#).unwrap());
            static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""(min|max)"\s*:\s*(\d{4})"#).unwrap());
            let block = BLOCK.captures(raw)?;
            let get = |k: &str| NUM.captures_iter(&block[1]).find(|c| &c[1] == k).and_then(|c| c[2].parse().ok());
            (get("min"), get("max"))
        }
    };
    match (min, max) {
        (Some(a), Some(b)) if a != b => Some(format!("{a}–{b}")),
        (Some(a), _) | (None, Some(a)) => Some(a.to_string()),
        _ => None,
    }
}

/// Alpha, Beta usw. in der Versionsangabe ("0.60 Beta", "0.5.2-alpha"). Das schreibt der Autor selbst dazu.
/// Titel bleiben außen vor: "Early Ibishu Pigeon" und "Alpha's Mod" sind keine Testversionen.
fn status_in_version(version: &str) -> Option<&'static str> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:^|[^a-z])(?:open)?(alpha|beta|wip|pre-?release|experimental)(?:$|[^a-z])").unwrap());
    Some(match WORD.captures(version)?[1].to_lowercase().as_str() {
        "alpha" => "Alpha",
        "beta" => "Beta",
        "wip" => "WIP",
        "experimental" => "Experimental",
        _ => "Pre-Release",
    })
}

fn read_repo_info(d: &mut ModDetails, info: &Value) {
    let text = |k: &str| info.get(k).and_then(Value::as_str).and_then(clean);
    let num = |k: &str| info.get(k).and_then(Value::as_u64).filter(|n| *n > 0);
    d.from_repo = true;
    d.title = text("title");
    d.author = text("username");
    d.version = text("version_string");
    d.tag_line = text("tag_line");
    d.status = text("prefix_title").or_else(|| d.version.as_deref().and_then(status_in_version).map(Into::into));
    d.category = num("resource_category_id").and_then(repo_category).map(Into::into);
    d.resource_id = num("resource_id");
    d.first_release = num("resource_date");
    d.last_update = num("last_update");
    d.rating_count = num("review_count").unwrap_or(0);
    d.rating = info.get("rating_avg").and_then(Value::as_f64).filter(|r| *r > 0.0 && d.rating_count > 0);
}

/// Kategorie am Inhalt erkennen, wenn der Autor keine angegeben hat.
fn guess_category(c: &mut Content, d: &ModDetails) -> Option<&'static str> {
    if !d.maps.is_empty() {
        return Some("maps");
    }
    if !d.vehicles.is_empty() {
        return Some("vehicles");
    }
    let any = |p: &str| c.files.iter().any(|f| f.starts_with(p));
    if any("vehicles/") {
        if c.files.iter().filter(|f| f.starts_with("vehicles/")).all(|f| f.starts_with("vehicles/common/licenseplates/")) {
            return Some("license_plates");
        }
        static SLOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)"slotType"\s*:\s*"([^"]+)""#).unwrap());
        let jbeams: Vec<usize> = (0..c.files.len()).filter(|i| c.files[*i].starts_with("vehicles/") && c.files[*i].ends_with(".jbeam")).collect();
        let mut slots = BTreeSet::new();
        for i in jbeams {
            let Some(text) = c.read(i, MAX_JBEAM) else { continue };
            if is_main_part(&text) {
                return Some("vehicles");
            }
            slots.extend(SLOT.captures_iter(&text).map(|m| m[1].to_lowercase()));
        }
        let only_paint = !slots.is_empty() && slots.iter().all(|s| s.contains("paint_design") || s.starts_with("skin"));
        return Some(if only_paint { "skins" } else { "mods_of_mods" });
    }
    if any("levels/") || any("gameplay/missions/") || any("campaigns/") {
        return Some("scenarios");
    }
    if any("ui/modules/apps/") {
        return Some("ui_apps");
    }
    if any("trackeditor/") {
        return Some("track_builder");
    }
    if any("lua/") || any("scripts/") || any("ui/") {
        return Some("mods_of_mods");
    }
    any("art/sound").then_some("sounds")
}

fn read_details(path: &Path) -> Option<ModDetails> {
    let mut c = Content::open(path)?;
    let mut d = ModDetails::default();
    let mut vehicle_infos = vec![];
    let mut with_jbeam = BTreeSet::new();
    // Karte -> (hat Hauptdatei, Index der info.json)
    let mut levels: BTreeMap<String, (bool, Option<usize>)> = BTreeMap::new();
    let mut repo_info = None;
    for (i, f) in c.files.iter().enumerate() {
        let segs: Vec<&str> = f.split('/').collect();
        match segs.as_slice() {
            ["mod_info", _, "info.json"] if repo_info.is_none() => repo_info = Some(i),
            ["vehicles", v, "info.json"] => vehicle_infos.push((v.to_string(), i)),
            ["vehicles", v, .., last] if last.ends_with(".jbeam") => {
                with_jbeam.insert(v.to_string());
            }
            ["vehicles", _, .., last] if last.ends_with(".pc") => d.configs += 1,
            ["levels", l, rest @ ..] if !rest.is_empty() => {
                let e = levels.entry(l.to_string()).or_default();
                match rest {
                    ["info.json"] => e.1 = Some(i),
                    ["main.level.json"] | ["main", _, ..] => e.0 = true,
                    [last] if last.ends_with(".mis") => e.0 = true,
                    _ => {}
                }
            }
            _ => {}
        }
    }

    if let Some(info) = repo_info.and_then(|i| c.read(i, MAX_JSON)).and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
        read_repo_info(&mut d, &info);
    }
    // Ohne .jbeam ist es nur eine geänderte Beschreibung eines vorhandenen Fahrzeugs
    for (folder, i) in vehicle_infos.into_iter().filter(|(v, _)| with_jbeam.contains(v)).take(MAX_ITEMS) {
        let raw = c.read(i, MAX_JSON).unwrap_or_default();
        let json = serde_json::from_str(&raw).ok();
        let name = [text_field(&json, &raw, "Brand"), text_field(&json, &raw, "Name")].into_iter().flatten().collect::<Vec<_>>().join(" ");
        d.vehicles.push(Vehicle { name: clean(&name).unwrap_or(folder), kind: text_field(&json, &raw, "Type"), years: years(&json, &raw) });
        if d.author.is_none() && !d.from_repo {
            d.author = text_field(&json, &raw, "Author");
        }
    }
    for (folder, (_, info)) in levels.into_iter().filter(|(_, (main, _))| *main).take(MAX_ITEMS) {
        let raw = info.and_then(|i| c.read(i, MAX_JSON)).unwrap_or_default();
        // Oft steht hier nur ein Übersetzungsschlüssel ("levels.italy.info.title")
        let title = text_field(&serde_json::from_str(&raw).ok(), &raw, "title").filter(|t| !t.starts_with("levels."));
        d.maps.push(title.unwrap_or(folder));
    }
    if d.category.is_none() {
        d.category = guess_category(&mut c, &d).map(Into::into);
        d.category_guessed = d.category.is_some();
    }
    Some(d)
}

type Cache = HashMap<PathBuf, (u64, SystemTime, ModDetails)>;

/// Infos zu allen Mods (Pfad -> Infos). Zips, die sich nicht geändert haben, werden nur einmal gelesen.
pub fn all(mods: &[ModInfo]) -> HashMap<String, ModDetails> {
    static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);
    let mut out = HashMap::new();
    for m in mods {
        // Bei Ordnern sagt die Änderungszeit nichts über den Inhalt, die werden immer neu gelesen
        let stamp = fs::metadata(&m.path).ok().filter(|md| md.is_file()).and_then(|md| Some((md.len(), md.modified().ok()?)));
        let known = stamp.and_then(|(len, at)| CACHE.lock().unwrap().get(&m.path).filter(|c| (c.0, c.1) == (len, at)).map(|c| c.2.clone()));
        let Some(d) = known.or_else(|| read_details(&m.path)) else { continue };
        if let Some((len, at)) = stamp {
            CACHE.lock().unwrap().insert(m.path.clone(), (len, at, d.clone()));
        }
        out.insert(m.path.to_string_lossy().into_owned(), d);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn details(files: &[(&str, &str)]) -> ModDetails {
        let t = tempfile::tempdir().unwrap();
        let z = t.path().join("m.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&z).unwrap());
        for (f, body) in files {
            w.start_file(*f, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(body.as_bytes()).unwrap();
            let p = t.path().join("dir").join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, body).unwrap();
        }
        w.finish().unwrap();
        let d = read_details(&z).unwrap();
        assert_eq!(read_details(&t.path().join("dir")).unwrap(), d, "Zip und entpackter Ordner liefern dasselbe");
        d
    }
    fn category(files: &[(&str, &str)]) -> Option<String> {
        details(files).category
    }

    #[test]
    fn reads_repo_info() {
        let info = r#"{"resource_id":37333,"version_string":"4.2","last_update":1796040667,"rating_avg":4.83333,"rating_count":0,"resource_category_id":3,
            "resource_date":1772191017,"review_count":13,"tag_line":"A buggy","title":"B-10 Buggy!","username":"OffTrailZ","prefix_title":"Beta","category_title":""}"#;
        let d = details(&[("mod_info/M5FSJVNA1/info.json", info), ("vehicles/b10/a.jbeam", "{}"), ("vehicles/b10/x.pc", "{}")]);
        assert_eq!((d.title.as_deref(), d.author.as_deref(), d.version.as_deref()), (Some("B-10 Buggy!"), Some("OffTrailZ"), Some("4.2")));
        assert_eq!((d.category.as_deref(), d.category_guessed, d.status.as_deref()), (Some("vehicles"), false, Some("Beta")));
        assert_eq!((d.resource_id, d.rating_count, d.configs, d.last_update), (Some(37333), 13, 1, Some(1796040667)));
        // Unbekannte Kategorie-ID: dann entscheidet der Inhalt
        let d = details(&[("mod_info/X/info.json", r#"{"resource_category_id":99,"prefix_title":"","rating_avg":0}"#), ("lua/ge/a.lua", "")]);
        assert_eq!((d.category.as_deref(), d.category_guessed, d.status, d.rating), (Some("mods_of_mods"), true, None, None));
    }

    #[test]
    fn status_only_from_clear_words() {
        for (v, s) in [("0.60 Beta", "Beta"), ("0.5.2-alpha", "Alpha"), ("1.1_Beta", "Beta"), ("0.2 WIP", "WIP"), ("openBeta 2", "Beta"), ("1.0 pre-release", "Pre-Release")] {
            assert_eq!(status_in_version(v), Some(s), "{v}");
        }
        for v in ["1.0", "0.1", "Release 2027.1", "Alphabet 2", "0.1.5 DEMO"] {
            assert_eq!(status_in_version(v), None, "{v}");
        }
    }

    #[test]
    fn reads_vehicles_even_from_sloppy_json() {
        let sloppy = "{\n \"Author\":\"LJ\",\n \"Brand\":\"Ibishu\",\n \"Name\":\"Claria\",\n \"Type\":\"Car\",\n \"Years\":{ \"max\":1978, \"min\":1975 }\n \"x\":1 }";
        let d = details(&[("vehicles/claria/info.json", sloppy), ("vehicles/claria/a.jbeam", "{}")]);
        assert_eq!(d.vehicles, [Vehicle { name: "Ibishu Claria".into(), kind: Some("Car".into()), years: Some("1975–1978".into()) }]);
        assert_eq!((d.author.as_deref(), d.category.as_deref(), d.category_guessed), (Some("LJ"), Some("vehicles"), true));
        let d = details(&[("vehicles/pickup/info.json", r#"{"Name":"x"}"#), ("vehicles/pickup/a.pc", "{}")]);
        assert!(d.vehicles.is_empty(), "ohne .jbeam kein eigenes Fahrzeug");
    }

    #[test]
    fn guesses_category_from_content() {
        let cat = |f: &[(&str, &str)]| category(f).unwrap_or_default();
        let level = [("levels/m/main.level.json", "{}"), ("levels/m/info.json", r#"{"title":"My Map"}"#), ("vehicles/v/a.pc", "")];
        assert_eq!(cat(&level), "maps");
        assert_eq!(details(&level).maps, ["My Map"]);
        assert_eq!(details(&[("levels/m/a.mis", ""), ("levels/m/info.json", r#"{"title":"levels.m.info.title"}"#)]).maps, ["m"]);
        assert_eq!(cat(&[("levels/italy/scenarios/a.json", "{}")]), "scenarios");
        assert_eq!(cat(&[("vehicles/v/a.jbeam", r#"{"v":{"slotType":"main"}}"#)]), "vehicles");
        assert_eq!(cat(&[("vehicles/v/a.jbeam", r#"{"v":{"slotType":"v_engine"},"s":{"slotType":"paint_design"}}"#)]), "mods_of_mods");
        assert_eq!(cat(&[("vehicles/v/a.jbeam", r#"{"s":{"slotType" : "paint_design"},"t":{"slotType":"skin_box"}}"#)]), "skins");
        assert_eq!(cat(&[("vehicles/common/licenseplates/x/a.json", "{}")]), "license_plates");
        assert_eq!(cat(&[("ui/modules/apps/x/app.js", ""), ("lua/ge/a.lua", "")]), "ui_apps");
        assert_eq!(cat(&[("art/sound/a.ogg", "")]), "sounds");
        assert_eq!(category(&[("readme.txt", "hi")]), None);
    }

    #[test]
    fn broken_mods_are_skipped_and_changes_are_noticed() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("broken.zip"), b"nope").unwrap();
        let write = |body: &str| {
            let mut w = zip::ZipWriter::new(fs::File::create(t.path().join("a.zip")).unwrap());
            w.start_file("mod_info/A/info.json", zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(body.as_bytes()).unwrap();
            w.finish().unwrap();
        };
        let titles = || all(&crate::mods::list_mods(t.path()).unwrap()).into_values().map(|d| d.title.unwrap()).collect::<Vec<_>>();
        write(r#"{"title":"Old"}"#);
        assert_eq!(titles(), ["Old"]);
        write(r#"{"title":"Longer"}"#);
        assert_eq!(titles(), ["Longer"]);
    }
}
