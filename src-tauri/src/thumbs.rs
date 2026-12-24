//! Vorschaubilder: das passendste Bild aus einer Mod-Zip (oder einem entpackten Mod) holen
//! und im Cache-Ordner ablegen. Das Ergebnis wird über Pfad/Größe/Änderungszeit gecacht.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// Wie gut eignet sich diese Datei als Vorschaubild? 0 = gar nicht.
pub fn score(path: &str) -> u32 {
    let p = path.to_lowercase().replace('\\', "/");
    let (file, ext) = match p.rsplit('/').next().and_then(|f| f.rsplit_once('.').map(|(_, e)| (f, e))) {
        Some((f, e)) => (f, e),
        None => return 0,
    };
    if !matches!(ext, "jpg" | "jpeg" | "png" | "webp") {
        return 0;
    }
    let segs: Vec<&str> = p.split('/').collect();
    let stem = file.rsplit_once('.').map(|(s, _)| s).unwrap_or(file);
    if segs.iter().any(|s| matches!(*s, "art" | "textures" | "materials" | "__macosx")) {
        return 0;
    }
    if segs.first() == Some(&"mod_info") {
        return if stem == "icon" { 100 } else { 90 };
    }
    if segs.len() == 3 && segs[0] == "vehicles" && stem == "default" {
        return 80;
    }
    if segs.first() == Some(&"levels") && stem.contains("preview") {
        return 75;
    }
    if stem.contains("preview") || stem.contains("thumb") {
        return 60;
    }
    if segs.len() == 3 && segs[0] == "vehicles" {
        return 50; // Bild einer Fahrzeugkonfiguration
    }
    if segs.len() == 3 && segs[0] == "levels" {
        return 40;
    }
    0
}

fn cache_key(path: &Path) -> String {
    let mut h = DefaultHasher::new();
    path.hash(&mut h);
    if let Ok(m) = fs::metadata(path) {
        m.len().hash(&mut h);
        m.modified().ok().hash(&mut h);
    }
    format!("{:016x}", h.finish())
}

fn best_in_zip(path: &Path) -> Option<(Vec<u8>, String)> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let mut best: Option<(u32, usize, String)> = None;
    for i in 0..zip.len() {
        let Ok(e) = zip.by_index_raw(i) else { continue };
        if e.is_dir() || e.size() > MAX_BYTES {
            continue;
        }
        let Ok(name) = e.name() else { continue };
        let s = score(&name);
        if s > 0 && best.as_ref().is_none_or(|b| s > b.0) {
            best = Some((s, i, name.to_string()));
        }
    }
    let (_, idx, name) = best?;
    let e = zip.by_index(idx).ok()?;
    let mut buf = Vec::with_capacity(e.size() as usize);
    e.take(MAX_BYTES).read_to_end(&mut buf).ok()?;
    Some((buf, name))
}

fn best_in_dir(base: &Path) -> Option<(Vec<u8>, String)> {
    fn walk(base: &Path, dir: &Path, best: &mut Option<(u32, PathBuf, String)>, depth: u32) {
        if depth > 6 {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, best, depth + 1);
            } else if let Ok(rel) = p.strip_prefix(base) {
                let rel = rel.to_string_lossy().replace('\\', "/");
                let s = score(&rel);
                if s > 0 && best.as_ref().is_none_or(|b| s > b.0) && e.metadata().map(|m| m.len() <= MAX_BYTES).unwrap_or(false) {
                    *best = Some((s, p.clone(), rel));
                }
            }
        }
    }
    let mut best = None;
    walk(base, base, &mut best, 0);
    let (_, p, rel) = best?;
    Some((fs::read(p).ok()?, rel))
}

/// Liefert den Pfad des gecachten Vorschaubilds oder `None`, wenn der Mod keins hat.
pub fn thumbnail(mod_path: &Path, cache_dir: &Path) -> Option<PathBuf> {
    let key = cache_key(mod_path);
    let _ = fs::create_dir_all(cache_dir);
    for ext in ["jpg", "png", "webp"] {
        let p = cache_dir.join(format!("{key}.{ext}"));
        if p.exists() {
            return Some(p);
        }
    }
    let none_marker = cache_dir.join(format!("{key}.none"));
    if none_marker.exists() {
        return None;
    }
    let found = if mod_path.is_dir() { best_in_dir(mod_path) } else { best_in_zip(mod_path) };
    match found {
        Some((bytes, name)) => {
            let ext = match name.rsplit('.').next().map(str::to_lowercase).as_deref() {
                Some("png") => "png",
                Some("webp") => "webp",
                _ => "jpg",
            };
            let out = cache_dir.join(format!("{key}.{ext}"));
            fs::write(&out, bytes).ok()?;
            Some(out)
        }
        None => {
            let _ = fs::write(none_marker, b"");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn scores_candidates() {
        assert_eq!(score("mod_info/ABC/icon.jpg"), 100);
        assert_eq!(score("vehicles/pickup/default.png"), 80);
        assert_eq!(score("levels/mymap/mymap_preview.jpg"), 75);
        assert_eq!(score("vehicles/pickup/sport.jpg"), 50);
        assert_eq!(score("vehicles/pickup/textures/body_d.png"), 0);
        assert_eq!(score("vehicles/pickup/body.dds"), 0);
        assert_eq!(score("readme.txt"), 0);
    }

    #[test]
    fn extracts_and_caches_best_image() {
        let t = tempfile::tempdir().unwrap();
        let z = t.path().join("car.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&z).unwrap());
        for (n, d) in [("vehicles/car/sport.jpg", b"sport".as_slice()), ("vehicles/car/default.png", b"default"), ("vehicles/car/textures/a.png", b"tex")] {
            w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(d).unwrap();
        }
        w.finish().unwrap();
        let cache = t.path().join("cache");
        let p = thumbnail(&z, &cache).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"default");
        assert!(p.extension().unwrap() == "png");
        assert_eq!(thumbnail(&z, &cache), Some(p), "zweiter Aufruf aus dem Cache");

        let empty = t.path().join("none.zip");
        zip::ZipWriter::new(fs::File::create(&empty).unwrap()).finish().unwrap();
        assert_eq!(thumbnail(&empty, &cache), None);
    }
}
