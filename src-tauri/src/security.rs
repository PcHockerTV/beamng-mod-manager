//! Einfache Sicherheitsprüfung für Mods. Kein Virenscanner: Es wird nur nach offensichtlichen
//! Warnzeichen gesucht. "Nichts gefunden" heißt nicht "sicher".

use crate::i18n::t;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::Path;

/// Dateiendungen, die ein BeamNG-Mod nie braucht: Programme und Skripte fürs Betriebssystem.
/// (.js fehlt absichtlich: Oberflächen-Mods bringen JavaScript für die Spiel-UI mit.
/// .bin auch: Karten legen dort Rohdaten ab (Höhen-/Tiefenkarten). Echte Programme mit
/// .bin-Endung fängt die MZ/ELF-Kopfprüfung trotzdem.)
const EXEC_EXT: &[&str] = &[
    "exe", "dll", "sys", "drv", "ocx", "cpl", "scr", "com", "pif", "msi", "msp", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "jse", "wsf", "wsh",
    "hta", "reg", "lnk", "jar", "apk", "sh", "bash", "run", "appimage", "so", "dylib", "elf", "application",
    "desktop", "msc", "chm", "scf", "sct", "psd1", "appx", "appxbundle", "msix", "msixbundle", "gadget",
];

const MAX_TOTAL: u64 = 64 * 1024 * 1024 * 1024;
const MAX_RATIO: u64 = 500;

fn ext_of(name: &str) -> String {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    // Windows ignoriert Punkte und Leerzeichen am Ende des Dateinamens
    let file = file.trim_end_matches(|c: char| c == '.' || c.is_whitespace() || c.is_control());
    file.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

pub fn is_exec_name(name: &str) -> bool {
    EXEC_EXT.contains(&ext_of(name).as_str())
}

/// Windows-Programm (MZ), Linux-Programm (ELF) oder Skript mit Startzeile (#!/), egal wie die Datei heißt
fn is_exec_magic(head: &[u8]) -> bool {
    head.starts_with(b"MZ") || head.starts_with(b"\x7fELF") || head.starts_with(b"#!/")
}

/// Die ersten vier Bytes. Ein einzelnes `read` darf weniger liefern, deshalb bis zum Ende lesen.
fn head_of(r: impl Read) -> std::io::Result<Vec<u8>> {
    let mut head = Vec::with_capacity(4);
    r.take(4).read_to_end(&mut head)?;
    Ok(head)
}

/// Sucht in einem entpackten Mod-Ordner nach Programmen (Name oder Inhalt), Pfade relativ zum Ordner
pub fn scan_dir(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(base, &p, out);
                continue;
            }
            let Ok(rel) = p.strip_prefix(base) else { continue };
            let rel = rel.to_string_lossy().replace('\\', "/");
            let head = fs::File::open(&p).and_then(head_of).unwrap_or_default();
            if is_exec_name(&rel) || is_exec_magic(&head) {
                out.push(rel);
            }
        }
    }
    let mut out = vec![];
    walk(root, root, &mut out);
    out
}

pub fn unsafe_path(name: &str) -> bool {
    let n = name.replace('\\', "/");
    n.starts_with('/') || n.split('/').any(|s| s == "..") || n.chars().nth(1) == Some(':')
}

/// Ergebnis der Prüfung einer Zip-Datei
#[derive(Debug, Default, PartialEq)]
pub struct ZipScan {
    /// Programme/Skripte fürs Betriebssystem (Name oder Inhalt) und Dateien, die sich nicht prüfen lassen
    pub executables: Vec<String>,
}

/// Entpackt absurd groß im Verhältnis zur gepackten Größe?
pub fn is_zip_bomb(total: u64, packed: u64) -> bool {
    total > MAX_TOTAL || (total > 1024 * 1024 * 1024 && total / packed.max(1) > MAX_RATIO)
}

pub fn zip_bomb_message() -> String {
    t("Abgelehnt: Die Zip würde entpackt absurd groß (Zip-Bombe?).", "Rejected: the zip would be absurdly large when unpacked (zip bomb?).").into()
}

/// Prüft eine Zip vor dem Installieren. `Err` = auf keinen Fall installieren (kaputt, Pfad-Trick, Zip-Bombe).
pub fn scan_zip(path: &Path) -> Result<ZipScan, String> {
    let packed = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut zip = zip::ZipArchive::new(fs::File::open(path).map_err(|e| e.to_string())?)
        .map_err(|_| t("Die Datei ist keine gültige Zip.", "The file is not a valid zip.").to_string())?;
    let mut scan = ZipScan::default();
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        // Name und Größe stehen im Verzeichnis der Zip und sind auch lesbar, wenn der Inhalt es nicht ist
        let (name, size, is_dir) = match zip.by_index_raw(i) {
            Ok(e) => (e.name().map(|n| n.to_string()).unwrap_or_else(|_| String::from_utf8_lossy(e.name_raw()).into_owned()), e.size(), e.is_dir()),
            Err(_) => return Err(t("Die Datei ist keine gültige Zip.", "The file is not a valid zip.").into()),
        };
        if unsafe_path(&name) {
            return Err(format!(
                "{} ({name})",
                t("Abgelehnt: Die Zip enthält Pfade, die aus dem Mod-Ordner ausbrechen würden.", "Rejected: the zip contains paths that would escape the mods folder.")
            ));
        }
        total = total.saturating_add(size);
        if is_dir {
            continue;
        }
        if is_exec_name(&name) {
            scan.executables.push(name);
            continue;
        }
        match zip.by_index(i).map_err(std::io::Error::other).and_then(head_of) {
            Ok(head) if is_exec_magic(&head) => scan.executables.push(name),
            Ok(_) => {}
            Err(_) => scan.executables.push(format!("{name} ({})", t("nicht prüfbar", "cannot be checked"))),
        }
    }
    if is_zip_bomb(total, packed) {
        return Err(zip_bomb_message());
    }
    Ok(scan)
}

/// SHA-256 einer Datei als Hex
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Auffällige Stellen in Lua-Code: `(Zeile, Grund)`. Nur Hinweise, es gibt legitime Gründe für alles davon.
pub fn lua_hints(code: &str) -> Vec<(usize, &'static str)> {
    let mut out = vec![];
    for (i, line) in code.lines().enumerate() {
        let l = line.trim_start();
        if l.starts_with("--") {
            continue;
        }
        let checks: [(&str, &'static str); 6] = [
            ("os.execute", "os.execute"),
            ("io.popen", "io.popen"),
            ("package.loadlib", "package.loadlib"),
            ("require(\"ffi\")", "ffi"),
            ("require('ffi')", "ffi"),
            ("ffi.load", "ffi.load"),
        ];
        for (needle, what) in checks {
            if l.contains(needle) {
                out.push((i + 1, what));
            }
        }
        if (l.contains("loadstring") || l.contains("load(")) && has_blob(l) {
            out.push((i + 1, "load + base64"));
        } else if has_blob(l) && l.len() > 2000 {
            out.push((i + 1, "base64"));
        }
        if let Some(u) = url_in(l) {
            out.push((i + 1, u));
        }
        if out.len() >= 20 {
            break;
        }
    }
    out
}

/// Langer Base64-artiger Block (verschleierter Code)
fn has_blob(l: &str) -> bool {
    let mut run = 0;
    for c in l.chars() {
        if c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '=' {
            run += 1;
            if run >= 400 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

fn url_in(l: &str) -> Option<&'static str> {
    (l.contains("http://") || l.contains("https://")).then_some("URL")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (f, body) in files {
            w.start_file(*f, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(body).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn flags_executables_by_name_and_content() {
        let t = tempfile::tempdir().unwrap();
        let z = t.path().join("m.zip");
        make_zip(&z, &[
            ("vehicles/car/car.jbeam", b"{}"),
            ("ui/modules/app.js", b"angular"),
            ("tools/setup.EXE", b"xx"),
            ("art/fake.png", b"MZ\x90\x00"),
            ("art/real.png", b"\x89PNG"),
        ]);
        assert_eq!(scan_zip(&z).unwrap().executables, vec!["tools/setup.EXE", "art/fake.png"]);
    }

    #[test]
    fn names_and_contents_cannot_hide_programs() {
        assert!(is_exec_name("a/setup.exe.") && is_exec_name("a/setup.exe ") && is_exec_name("a\\setup.exe") && is_exec_name("x.desktop"));
        assert!(!is_exec_name("vehicles/a/exe") && !is_exec_name("ui/app.js"));
        // Liefert jedes read nur ein Byte, muss der Kopf trotzdem vollständig sein
        struct Slow<'a>(&'a [u8]);
        impl Read for Slow<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let n = self.0.len().min(buf.len()).min(1);
                buf[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        assert!(is_exec_magic(&head_of(Slow(b"MZ\x90\x00rest")).unwrap()));
        assert!(is_exec_magic(b"#!/b") && !is_exec_magic(b"#ver"));
    }

    #[test]
    fn unreadable_entries_are_reported() {
        let t = tempfile::tempdir().unwrap();
        let z = t.path().join("m.zip");
        make_zip(&z, &[("a.exe", b"12345678"), ("b.png", b"12345678")]);
        // Kompressionsverfahren in beiden Kopfeinträgen auf ein unbekanntes setzen
        let mut b = fs::read(&z).unwrap();
        for i in 0..b.len() - 4 {
            match &b[i..i + 4] {
                b"PK\x03\x04" => b[i + 8] = 97,
                b"PK\x01\x02" => b[i + 10] = 97,
                _ => {}
            }
        }
        fs::write(&z, b).unwrap();
        let ex = scan_zip(&z).unwrap().executables;
        assert_eq!(ex.len(), 2, "{ex:?}");
        assert!(ex[0] == "a.exe" && ex[1].starts_with("b.png ("), "{ex:?}");
    }

    #[test]
    fn raw_bin_data_is_not_a_program() {
        // Echtes Beispiel: Tiefenkarte einer Karten-Mod, Rohdaten ohne Programmkopf
        let t = tempfile::tempdir().unwrap();
        let z = t.path().join("m.zip");
        make_zip(&z, &[
            ("levels/east_coast/groundModels/depth_baseline.bin", b"\xff\xfe\xff\x00"),
            ("levels/east_coast/sneaky.bin", b"MZ\x90\x00"),
            ("levels/east_coast/also_sneaky.bin", b"\x7fELF"),
        ]);
        assert_eq!(scan_zip(&z).unwrap().executables, vec!["levels/east_coast/sneaky.bin", "levels/east_coast/also_sneaky.bin"]);
    }

    #[test]
    fn scans_unpacked_folders_by_name_and_content() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        fs::create_dir_all(d.join("levels/map/groundModels")).unwrap();
        fs::write(d.join("levels/map/groundModels/depth.bin"), b"\xff\xfe\xff\x00").unwrap();
        fs::write(d.join("levels/map/fake.png"), b"MZ\x90\x00").unwrap();
        fs::write(d.join("levels/map/run.bat"), b"echo").unwrap();
        assert_eq!(scan_dir(d), vec!["levels/map/fake.png", "levels/map/run.bat"]);
    }

    #[test]
    fn rejects_path_tricks() {
        let t = tempfile::tempdir().unwrap();
        let z = t.path().join("m.zip");
        make_zip(&z, &[("../../evil.lua", b"x")]);
        assert!(scan_zip(&z).is_err());
        assert!(unsafe_path("/etc/x") && unsafe_path("C:/x") && unsafe_path("a/../../b") && !unsafe_path("vehicles/a..b/c"));
    }

    #[test]
    fn lua_hints_find_the_usual_suspects() {
        let code = "local x = 1\n-- os.execute('kommentar')\nos.execute('curl x')\nlocal f = io.popen('ls')\nlocal ffi = require(\"ffi\")\nlocal u = 'https://example.com/a'\n";
        let h = lua_hints(code);
        assert_eq!(h, vec![(3, "os.execute"), (4, "io.popen"), (5, "ffi"), (6, "URL")]);
        let blob = format!("loadstring(dec('{}'))()", "QUJD".repeat(150));
        assert_eq!(lua_hints(&blob), vec![(1, "load + base64")]);
        assert!(lua_hints("guihooks.trigger('x')\nbe:getPlayerVehicle(0)").is_empty());
    }

    #[test]
    fn hashes_files() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("a.txt");
        fs::write(&f, b"abc").unwrap();
        assert_eq!(sha256_file(&f).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
