//! Online-Quellen: eingebauter Browser (beamng.com oder eine eigene Adresse), der Downloads
//! abfängt, plus Herkunfts-Notizen und Update-Prüfung.
//!
//! Warum ein Browser statt Scraping? Viele Seiten erzeugen Download-Links per JavaScript und
//! leiten zu Datei-Hostern mit Wartezeiten weiter. Im echten Browserfenster klickt der Nutzer
//! wie gewohnt, wir fangen nur die fertige Datei ab.

use crate::i18n::t;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use url::Url;

pub const USER_AGENT: &str =
    concat!("BeamNG-Mod-Manager/", env!("CARGO_PKG_VERSION"), " (+", env!("CARGO_PKG_REPOSITORY"), ")");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Beamng,
    /// Alles außer beamng.com (alte Einträge hießen teils noch anders)
    #[serde(other)]
    Other,
}

/// Was wir uns zu einem selbst installierten Mod merken.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModMeta {
    pub origin: Origin,
    /// Seite, von der der Download kam (für "Seite öffnen")
    pub page_url: Option<String>,
    /// beamng.com: numerische Resource-ID und Versions-ID aus dem Download-Link
    pub resource_id: Option<u64>,
    pub version_id: Option<u64>,
    pub installed_at: u64,
}

/// mods-Ordner -> Dateiname -> Meta
pub type MetaStore = HashMap<String, HashMap<String, ModMeta>>;

pub fn load_meta(file: &Path) -> MetaStore {
    fs::read_to_string(file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_meta(file: &Path, store: &MetaStore) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(store).unwrap()).map_err(|e| e.to_string())?;
    fs::rename(&tmp, file).map_err(|e| e.to_string())
}

pub fn origin_of(url: &Url) -> Origin {
    let host = url.host_str().unwrap_or("").to_lowercase();
    if host == "beamng.com" || host.ends_with(".beamng.com") {
        Origin::Beamng
    } else {
        Origin::Other
    }
}

/// `/resources/<slug>.<id>/...` oder `/resources/<id>/...` -> id
pub fn beamng_resource_id(url: &Url) -> Option<u64> {
    let mut segs = url.path_segments()?;
    if segs.next()? != "resources" {
        return None;
    }
    let seg = segs.next()?;
    seg.rsplit('.').next()?.parse().ok()
}

/// `?version=64469` -> 64469
pub fn beamng_version_param(url: &Url) -> Option<u64> {
    url.query_pairs().find(|(k, _)| k == "version").and_then(|(_, v)| v.parse().ok())
}

/// Neueste Versions-ID aus dem HTML einer Mod-Seite (Download-Button `download?version=N`).
pub fn latest_version_in_html(html: &str) -> Option<u64> {
    html.match_indices("download?version=")
        .filter_map(|(i, m)| {
            let rest = &html[i + m.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse().ok()
        })
        .max()
}

pub fn is_zip(path: &Path) -> bool {
    let mut buf = [0u8; 4];
    fs::File::open(path).and_then(|mut f| f.read_exact(&mut buf)).is_ok() && buf == *b"PK\x03\x04"
}

/// Manche Uploads sind eine Zip, in der nur die eigentliche Mod-Zip steckt.
/// Gibt die Namen der inneren Zips zurück, falls die Datei genau so ein Paket ist.
fn inner_zips(path: &Path) -> Option<Vec<String>> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let mut names = vec![];
    for i in 0..zip.len() {
        let e = zip.by_index_raw(i).ok()?;
        let name = e.name().ok()?.to_string();
        if e.is_dir() {
            continue;
        }
        let lower = name.to_lowercase();
        if lower.ends_with(".zip") && !name.contains('/') {
            names.push(name);
        } else if !(lower.ends_with(".txt") || lower.ends_with(".md") || lower.ends_with(".url")) {
            return None; // echter Mod-Inhalt
        }
    }
    (!names.is_empty()).then_some(names)
}

/// Aus einem fremden Namen (Server, Zip, URL) einen harmlosen Dateinamen ohne Pfad machen.
pub fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    // Steuerzeichen für die Schreibrichtung können eine andere Endung vortäuschen
    let bidi = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let s: String = base.chars().map(|c| if c.is_control() || bidi(c) || ":*?\"<>|".contains(c) { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches(['.', ' ']);
    // Gerätenamen, die Windows auch mit Endung nicht als Datei behandelt
    let stem = s.split('.').next().unwrap_or("").to_lowercase();
    let device = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    match s {
        "" => "mod".into(),
        s if device => format!("_{s}"),
        s => s.into(),
    }
}

/// Ist das ein einfacher Dateiname, also kein Pfad?
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

/// Eindeutiger Name für eine Zwischendatei, damit sich gleichzeitige Downloads nicht überschreiben.
pub fn unique_prefix() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!("{}-{}-{}", now(), std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// Referer wie im Browser: auf derselben Seite die volle Adresse, sonst nur die Startseite, von https nach http gar nichts.
fn referer_for(page: &Url, target: &Url) -> Option<String> {
    if !matches!(page.scheme(), "http" | "https") || (page.scheme() == "https" && target.scheme() == "http") {
        return None;
    }
    let mut r = page.clone();
    let _ = r.set_username("");
    let _ = r.set_password(None);
    r.set_fragment(None);
    if page.origin() != target.origin() {
        r.set_path("/");
        r.set_query(None);
    }
    Some(r.into())
}

/// Ersetzt eine vorhandene Datei: alte Version wandert in den Papierkorb.
fn place(src: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        trash::delete(dest).map_err(|e| format!("{}: {e}", t("Alte Version konnte nicht in den Papierkorb", "Old version could not be moved to trash")))?;
    }
    if fs::rename(src, dest).is_err() {
        // anderes Dateisystem: kopieren
        fs::copy(src, dest).map_err(|e| format!("{}: {e}", t("Kopieren fehlgeschlagen", "Copy failed")))?;
        let _ = fs::remove_file(src);
    }
    Ok(())
}

/// Ergebnis eines Installationsversuchs
#[derive(Debug, PartialEq)]
pub enum Install {
    /// Dateinamen, die jetzt im Mod-Ordner liegen
    Done(Vec<String>),
    /// Nicht installiert: Die Zip enthält Programme/Skripte fürs Betriebssystem. Die Datei bleibt liegen.
    Blocked(Vec<String>),
}

/// Installiert eine heruntergeladene Datei in den Mod-Ordner (alter Weg, Sperre wird zum Fehler).
pub fn install_file(downloaded: &Path, mods_folder: &Path, suggested_name: &str) -> Result<Vec<String>, String> {
    match install_file_checked(downloaded, mods_folder, suggested_name, false)? {
        Install::Done(f) => Ok(f),
        Install::Blocked(list) => Err(blocked_message(&list)),
    }
}

pub fn blocked_message(list: &[String]) -> String {
    let shown: Vec<&str> = list.iter().take(5).map(String::as_str).collect();
    format!(
        "{} {}{}",
        t("Nicht installiert: Der Mod enthält Programme oder Skripte fürs Betriebssystem, die ein BeamNG-Mod nie braucht:", "Not installed: the mod contains programs or scripts for the operating system that a BeamNG mod never needs:"),
        shown.join(", "),
        if list.len() > 5 { " …" } else { "" }
    )
}

/// Installiert eine heruntergeladene Datei in den Mod-Ordner, vorher Sicherheitsprüfung.
/// `force` installiert trotz gefundener Programme (Nutzer hat bestätigt). Pfad-Tricks und Zip-Bomben
/// werden immer abgelehnt.
pub fn install_file_checked(downloaded: &Path, mods_folder: &Path, suggested_name: &str, force: bool) -> Result<Install, String> {
    if !is_zip(downloaded) {
        let msg = if crate::i18n::is_en() {
            format!("“{suggested_name}” is not a zip file. BeamNG only loads .zip mods, the file is at {}", downloaded.display())
        } else {
            format!("„{suggested_name}“ ist keine Zip-Datei. BeamNG lädt nur .zip-Mods, die Datei liegt unter {}", downloaded.display())
        };
        return Err(msg);
    }
    fs::create_dir_all(mods_folder).map_err(|e| e.to_string())?;
    let outer = crate::security::scan_zip(downloaded)?;
    // Kandidaten: die Datei selbst oder die inneren Zips (vorher ausgepackt, damit auch die geprüft werden)
    let mut staged: Vec<(PathBuf, String)> = vec![];
    let cleanup = |staged: &[(PathBuf, String)]| {
        for (p, _) in staged {
            let _ = fs::remove_file(p);
        }
    };
    let mut executables = outer.executables.clone();
    if let Some(inner) = inner_zips(downloaded) {
        let mut zip = zip::ZipArchive::new(fs::File::open(downloaded).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        for name in inner {
            let file_name = safe_file_name(&name);
            let tmp = mods_folder.join(format!(".{file_name}.part"));
            let res = (|| -> Result<(), String> {
                let mut entry = zip.by_name(&name).map_err(|e| e.to_string())?;
                let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
                f.flush().map_err(|e| e.to_string())
            })();
            staged.push((tmp.clone(), file_name.clone()));
            if let Err(e) = res {
                cleanup(&staged);
                return Err(e);
            }
            match crate::security::scan_zip(&tmp) {
                Ok(s) => executables.extend(s.executables.into_iter().map(|e| format!("{file_name}/{e}"))),
                Err(e) => {
                    cleanup(&staged);
                    return Err(e);
                }
            }
        }
    }
    if !executables.is_empty() && !force {
        cleanup(&staged);
        return Ok(Install::Blocked(executables));
    }
    if staged.is_empty() {
        let mut file_name = safe_file_name(suggested_name);
        if !file_name.to_lowercase().ends_with(".zip") {
            file_name.push_str(".zip");
        }
        place(downloaded, &mods_folder.join(&file_name))?;
        return Ok(Install::Done(vec![file_name]));
    }
    let mut out = vec![];
    for (tmp, file_name) in &staged {
        place(tmp, &mods_folder.join(file_name))?;
        out.push(file_name.clone());
    }
    let _ = fs::remove_file(downloaded);
    Ok(Install::Done(out))
}

pub(crate) fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)?.flatten() {
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()))?;
        } else {
            fs::copy(&p, to.join(e.file_name()))?;
        }
    }
    Ok(())
}

/// Kopiert einen Mod (Zip oder entpackter Ordner) in einen anderen Mod-Ordner.
/// Repo-Abos landen dort direkt in `mods/`, weil das Spiel `mods/repo/` selbst verwaltet.
/// Gibt den neuen Dateinamen zurück.
pub fn copy_mod(src: &Path, to_mods_folder: &Path) -> Result<String, String> {
    let name = src.file_name().ok_or(t("Ungültiger Pfad", "Invalid path"))?.to_string_lossy().into_owned();
    let dest = if src.is_dir() { to_mods_folder.join("unpacked").join(&name) } else { to_mods_folder.join(&name) };
    if dest.exists() {
        trash::delete(&dest).map_err(|e| format!("{}: {e}", t("Vorhandene Version konnte nicht in den Papierkorb", "Existing version could not be moved to trash")))?;
    }
    if src.is_dir() {
        copy_dir(src, &dest).map_err(|e| format!("{}: {e}", t("Kopieren fehlgeschlagen", "Copy failed")))?;
    } else {
        fs::create_dir_all(to_mods_folder).map_err(|e| e.to_string())?;
        let tmp = to_mods_folder.join(format!(".{name}.part"));
        fs::copy(src, &tmp).map_err(|e| format!("{}: {e}", t("Kopieren fehlgeschlagen", "Copy failed")))?;
        fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    }
    Ok(name)
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())
}

pub fn resource_page(resource_id: u64) -> String {
    format!("https://www.beamng.com/resources/{resource_id}/")
}

/// Fragt die Mod-Seite ab und liefert die neueste Versions-ID.
pub fn fetch_latest_version(client: &reqwest::blocking::Client, resource_id: u64) -> Result<Option<u64>, String> {
    let html = client
        .get(resource_page(resource_id))
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.text())
        .map_err(|e| format!("{}: {e}", t("beamng.com nicht erreichbar", "beamng.com not reachable")))?;
    Ok(latest_version_in_html(&html))
}

/// Lädt eine bestimmte Version von beamng.com herunter (in `tmp_dir`).
pub fn download_beamng(
    client: &reqwest::blocking::Client,
    resource_id: u64,
    version_id: u64,
    tmp_dir: &Path,
) -> Result<(PathBuf, String), String> {
    let url = format!("https://www.beamng.com/resources/{resource_id}/download?version={version_id}");
    let mut resp = client.get(&url).send().and_then(|r| r.error_for_status()).map_err(|e| format!("{}: {e}", t("Download fehlgeschlagen", "Download failed")))?;
    // Nach der Weiterleitung steht der echte Dateiname im Pfad (…/mods/<ID>/<ver>/<name>.zip)
    let name = resp
        .url()
        .path_segments()
        .and_then(|mut s| s.next_back().map(str::to_string))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("{resource_id}.zip"));
    fs::create_dir_all(tmp_dir).map_err(|e| e.to_string())?;
    let tmp = tmp_dir.join(format!("{}-{resource_id}.download", unique_prefix()));
    let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    resp.copy_to(&mut f).map_err(|e| format!("{}: {e}", t("Download abgebrochen", "Download aborted")))?;
    Ok((tmp, urlencoding_decode(&name)))
}

/// Soll diese Navigation als Mod-Download abgefangen und von der App selbst geladen werden?
/// - Download-Links von beamng.com
/// - direkte Datei-Links (.zip/.rar/.7z), die der Nutzer auf einer Seite (z.B. Datei-Hoster) angeklickt hat.
///   Die Seite selbst hat er da schon ganz normal im Browser gesehen, wir speichern nur die Datei,
///   weil der eingebaute Linux-Browser das selbst nicht zuverlässig kann.
pub fn is_download_url(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let path = url.path().to_lowercase();
    if origin_of(url) == Origin::Beamng {
        return path.starts_with("/resources/") && path.trim_end_matches('/').ends_with("/download");
    }
    [".zip", ".rar", ".7z"].iter().any(|e| path.ends_with(e))
}

/// Dateiname aus `Content-Disposition: attachment; filename="x.zip"` (auch `filename*=UTF-8''x.zip`).
pub fn filename_from_disposition(h: &str) -> Option<String> {
    let mut plain = None;
    for part in h.split(';').map(str::trim) {
        if let Some(v) = part.strip_prefix("filename*=") {
            let v = v.rsplit("''").next().unwrap_or(v).trim_matches('"');
            return Some(urlencoding_decode(v));
        }
        if let Some(v) = part.strip_prefix("filename=") {
            plain = Some(v.trim_matches('"').to_string());
        }
    }
    plain.filter(|n| !n.is_empty())
}

/// Lädt eine beliebige URL herunter. Liefert Datei und Dateinamen.
pub fn download_url(client: &reqwest::blocking::Client, url: &Url, referer: Option<&Url>, tmp_dir: &Path) -> Result<(PathBuf, String), String> {
    let mut req = client.get(url.as_str());
    if let Some(r) = referer.and_then(|r| referer_for(r, url)) {
        req = req.header(reqwest::header::REFERER, r);
    }
    let mut resp = req.send().and_then(|r| r.error_for_status()).map_err(|e| format!("{}: {e}", t("Download fehlgeschlagen", "Download failed")))?;
    let name = resp
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(filename_from_disposition)
        .or_else(|| resp.url().path_segments().and_then(|mut s| s.next_back().map(urlencoding_decode)).filter(|n| !n.is_empty()))
        .unwrap_or_else(|| "download.zip".into());
    fs::create_dir_all(tmp_dir).map_err(|e| e.to_string())?;
    let tmp = tmp_dir.join(format!("{}.download", unique_prefix()));
    let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    resp.copy_to(&mut f).map_err(|e| format!("{}: {e}", t("Download abgebrochen", "Download aborted")))?;
    Ok((tmp, name))
}

/// Linux/WebKitGTK erwartet als Download-Ziel eine file://-URI, kein nacktes Pfad-Format.
pub fn path_from_maybe_uri(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if s.starts_with("file://")
        && let Ok(u) = Url::parse(&s)
            && let Ok(path) = u.to_file_path() {
                return path;
            }
    p.to_path_buf()
}

/// `%20` usw. in Dateinamen aus URLs zurückwandeln.
pub fn urlencoding_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Versions-ID aus einem beamng-Download-Link, egal ob Original (`?version=N`)
/// oder nach der Weiterleitung zum Speicher (`/mods/<MODID>/<N>/<datei>.zip`).
pub fn beamng_version_any(url: &Url) -> Option<u64> {
    beamng_version_param(url).or_else(|| {
        let segs: Vec<&str> = url.path_segments()?.collect();
        let i = segs.iter().position(|s| *s == "mods")?;
        segs.get(i + 2)?.parse().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_beamng_urls() {
        let u = Url::parse("https://www.beamng.com/resources/6x6-d-series.22055/download?version=64469").unwrap();
        assert_eq!(origin_of(&u), Origin::Beamng);
        assert_eq!(beamng_resource_id(&u), Some(22055));
        assert_eq!(beamng_version_param(&u), Some(64469));
        let u = Url::parse("https://beamng.com/resources/22055/").unwrap();
        assert_eq!(beamng_resource_id(&u), Some(22055));
        assert_eq!(beamng_version_param(&u), None);
        let u = Url::parse("https://mods.example.net/cars/x.html").unwrap();
        assert_eq!(origin_of(&u), Origin::Other);
        assert_eq!(beamng_resource_id(&u), None);
        assert_eq!(origin_of(&Url::parse("https://evil-beamng.com/").unwrap()), Origin::Other);
        let r2 = Url::parse("https://abc.r2.cloudflarestorage.com/mods/MFVPTJ79K/64469/6x6_dseries.zip?X-Amz=1").unwrap();
        assert_eq!(beamng_version_any(&r2), Some(64469));
        assert_eq!(urlencoding_decode("my%20mod%2B.zip"), "my mod+.zip");
        assert_eq!(urlencoding_decode("100%"), "100%");
        assert_eq!(urlencoding_decode("%äb.zip"), "%äb.zip");
    }

    #[test]
    fn detects_download_links() {
        let yes = [
            "https://www.beamng.com/resources/6x6-d-series.22055/download?version=64469",
            "https://beamng.com/resources/22055/download",
            "https://cdn.example.org/files/My%20Mod.ZIP?token=1",
            "https://modsfire.com/d/abc/mod.rar",
        ];
        let no = [
            "https://www.beamng.com/resources/6x6-d-series.22055/",
            "https://mods.example.net/cars/x.html",
            "https://www.beamng.com/download/",
            "file:///tmp/x.zip",
        ];
        for u in yes {
            assert!(is_download_url(&Url::parse(u).unwrap()), "{u}");
        }
        for u in no {
            assert!(!is_download_url(&Url::parse(u).unwrap()), "{u}");
        }
    }

    #[test]
    fn old_origin_values_still_load() {
        let m: ModMeta = serde_json::from_str(r#"{"origin":"irgendwas-altes","pageUrl":null,"resourceId":null,"versionId":null,"installedAt":1}"#).unwrap();
        assert_eq!(m.origin, Origin::Other);
    }

    #[test]
    fn user_agent_names_project() {
        assert!(USER_AGENT.starts_with("BeamNG-Mod-Manager/"));
        assert!(USER_AGENT.contains("github.com/PcHockerTV/beamng-mod-manager"));
    }

    #[test]
    fn parses_content_disposition() {
        assert_eq!(filename_from_disposition(r#"attachment; filename="cool car.zip""#).as_deref(), Some("cool car.zip"));
        assert_eq!(filename_from_disposition("attachment; filename*=UTF-8''k%C3%A4fer.zip").as_deref(), Some("käfer.zip"));
        assert_eq!(filename_from_disposition("inline"), None);
    }

    #[cfg(unix)]
    #[test]
    fn converts_file_uris() {
        assert_eq!(path_from_maybe_uri(Path::new("file:///tmp/a%20b.zip")), PathBuf::from("/tmp/a b.zip"));
        assert_eq!(path_from_maybe_uri(Path::new("/tmp/x.zip")), PathBuf::from("/tmp/x.zip"));
    }

    #[test]
    fn finds_latest_version_in_html() {
        let html = r#"<a href="resources/x.1/download?version=64469" class="inner">Download</a>
                      <a href="resources/x.1/download?version=60001">old</a>"#;
        assert_eq!(latest_version_in_html(html), Some(64469));
        assert_eq!(latest_version_in_html("nix"), None);
    }

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (n, data) in files {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn installs_plain_zip_and_rejects_non_zip() {
        let t = tempfile::tempdir().unwrap();
        let mods = t.path().join("mods");
        let dl = t.path().join("dl.tmp");
        make_zip(&dl, &[("vehicles/car/a.jbeam", b"x")]);
        assert_eq!(install_file(&dl, &mods, "Cool Car.zip").unwrap(), vec!["Cool Car.zip"]);
        assert!(mods.join("Cool Car.zip").exists());
        assert!(!dl.exists());

        let rar = t.path().join("x.rar");
        fs::write(&rar, b"Rar!\x1a\x07").unwrap();
        assert!(install_file(&rar, &mods, "x.rar").is_err());
        assert!(rar.exists(), "Nicht-Zips bleiben liegen");
    }

    #[test]
    fn unpacks_zip_in_zip() {
        let t = tempfile::tempdir().unwrap();
        let mods = t.path().join("mods");
        let inner = t.path().join("inner.zip");
        make_zip(&inner, &[("vehicles/car/a.jbeam", b"x")]);
        let outer = t.path().join("outer.zip");
        make_zip(&outer, &[("real_mod.zip", &fs::read(&inner).unwrap()), ("readme.txt", b"hi")]);
        assert_eq!(install_file(&outer, &mods, "pack.zip").unwrap(), vec!["real_mod.zip"]);

        // Programme im Mod: erst gesperrt, Datei bleibt liegen; mit Bestätigung installiert
        let bad = t.path().join("bad.download");
        {
            let mut w = zip::ZipWriter::new(fs::File::create(&bad).unwrap());
            w.start_file("vehicles/x/a.jbeam", zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(b"{}").unwrap();
            w.start_file("cheat.exe", zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(b"MZ").unwrap();
            w.finish().unwrap();
        }
        assert_eq!(install_file_checked(&bad, &mods, "bad.zip", false).unwrap(), Install::Blocked(vec!["cheat.exe".into()]));
        assert!(bad.exists() && !mods.join("bad.zip").exists());
        assert!(install_file(&bad, &mods, "bad.zip").is_err());
        assert_eq!(install_file_checked(&bad, &mods, "bad.zip", true).unwrap(), Install::Done(vec!["bad.zip".into()]));
        assert!(is_zip(&mods.join("real_mod.zip")));
        assert!(!mods.join("pack.zip").exists());
    }

    #[test]
    fn copies_zip_and_unpacked_mods() {
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("a");
        fs::create_dir_all(a.join("repo")).unwrap();
        fs::create_dir_all(a.join("unpacked/wip/vehicles")).unwrap();
        fs::write(a.join("repo/map.zip"), b"m").unwrap();
        fs::write(a.join("unpacked/wip/vehicles/x.jbeam"), b"x").unwrap();
        let b = t.path().join("b");
        assert_eq!(copy_mod(&a.join("repo/map.zip"), &b).unwrap(), "map.zip");
        assert_eq!(fs::read(b.join("map.zip")).unwrap(), b"m");
        assert_eq!(copy_mod(&a.join("unpacked/wip"), &b).unwrap(), "wip");
        assert!(b.join("unpacked/wip/vehicles/x.jbeam").exists());
    }

    #[test]
    fn sanitizes_names() {
        assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_file_name("a:b?.zip"), "a_b_.zip");
        assert_eq!(safe_file_name("..\\..\\x.zip. "), "x.zip");
        assert_eq!(safe_file_name("a/.."), "mod");
        assert_eq!(safe_file_name("mod\u{202e}piz.exe"), "mod_piz.exe");
        assert_eq!((safe_file_name("CON.zip"), safe_file_name("com1.zip"), safe_file_name("comet.zip")), ("_CON.zip".into(), "_com1.zip".into(), "comet.zip".into()));
        assert!(is_plain_name("Mein Mod.zip") && !is_plain_name("../x") && !is_plain_name("..") && !is_plain_name("C:\\x") && !is_plain_name("/x"));
        assert_ne!(unique_prefix(), unique_prefix());
    }

    #[test]
    fn referer_does_not_leak_the_page() {
        let u = |s: &str| Url::parse(s).unwrap();
        let page = u("https://a.example/mods/x?token=1#y");
        assert_eq!(referer_for(&page, &u("https://a.example/f.zip")).as_deref(), Some("https://a.example/mods/x?token=1"));
        assert_eq!(referer_for(&page, &u("https://cdn.example/f.zip")).as_deref(), Some("https://a.example/"));
        assert_eq!(referer_for(&page, &u("http://a.example/f.zip")), None);
    }

    #[test]
    fn meta_roundtrip() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("sub/meta.json");
        let mut s = MetaStore::new();
        s.entry("/m".into()).or_default().insert(
            "a.zip".into(),
            ModMeta { origin: Origin::Beamng, page_url: None, resource_id: Some(1), version_id: Some(2), installed_at: 3 },
        );
        save_meta(&f, &s).unwrap();
        assert_eq!(load_meta(&f), s);
    }
}
