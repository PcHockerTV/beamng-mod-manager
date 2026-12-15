//! Ordner und Webseiten mit dem Standardprogramm öffnen.
//!
//! Im AppImage zeigen LD_LIBRARY_PATH, XDG_DATA_DIRS, GIO/GTK-Pfade usw. in den eingehängten
//! AppImage-Ordner. Startet xdg-open damit den Dateimanager (z. B. Dolphin über kde-open), lädt der
//! die falschen Bibliotheken und bricht ab ("ExitStatus 4"). Deshalb bekommt xdg-open im AppImage
//! eine bereinigte Umgebung. In .rpm/.deb und unter Windows bleibt alles beim Opener-Plugin.

use std::path::Path;

#[cfg(target_os = "linux")]
fn appdir() -> Option<String> {
    std::env::var("APPDIR").ok().filter(|d| !d.is_empty() && std::env::var_os("APPIMAGE").is_some())
}

/// xdg-open mit einer Umgebung ohne AppImage-Spuren starten.
#[cfg(target_os = "linux")]
fn xdg_open_clean(target: &std::ffi::OsStr, appdir: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("xdg-open");
    cmd.arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    for (k, v) in std::env::vars_os() {
        let (Some(k), Some(v)) = (k.to_str(), v.to_str()) else { continue };
        // GTK_THEME setzt das AppImage leer ("Custom themes are broken"), das soll der Dateimanager nicht erben
        if matches!(k, "APPDIR" | "APPIMAGE" | "ARGV0" | "OWD") || (k == "GTK_THEME" && v.is_empty()) {
            cmd.env_remove(k);
            continue;
        }
        if !v.contains(appdir) {
            continue;
        }
        // Pfadlisten (PATH, XDG_DATA_DIRS, LD_LIBRARY_PATH …): nur die AppImage-Einträge raus
        let kept: Vec<&str> = v.split(':').filter(|p| !p.is_empty() && !p.starts_with(appdir)).collect();
        if kept.is_empty() {
            cmd.env_remove(k);
        } else {
            cmd.env(k, kept.join(":"));
        }
    }
    // PATH darf nie leer werden, sonst findet xdg-open nichts
    if std::env::var("PATH").map(|p| p.split(':').all(|e| e.starts_with(appdir))).unwrap_or(true) {
        cmd.env("PATH", "/usr/local/bin:/usr/bin:/bin");
    }
    let status = cmd.status().map_err(|e| format!("xdg-open: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("xdg-open: {status}"))
    }
}

pub fn open_path(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if let Some(dir) = appdir() {
        return xdg_open_clean(path.as_os_str(), &dir);
    }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|e| e.to_string())
}

pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if let Some(dir) = appdir() {
        return xdg_open_clean(std::ffi::OsStr::new(url), &dir);
    }
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
}
