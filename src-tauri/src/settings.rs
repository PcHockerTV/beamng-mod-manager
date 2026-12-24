//! Einstellungen, die auch das Backend kennen muss. Liegen in settings.json im App-Datenordner.
//! (Sprache, Design usw. merkt sich die Oberfläche selbst.)

use crate::i18n::t;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::Manager;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Vor dem Installieren nachfragen, wenn ein Download nicht von beamng.com kommt
    pub ask_other_sites: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { ask_other_sites: true }
    }
}

/// Fehlt die Datei oder ist sie kaputt, gelten die Standardwerte, also lieber einmal zu oft fragen.
fn read(f: &Path) -> Settings {
    std::fs::read_to_string(f).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn write(f: &Path, s: &Settings) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", t("Speichern fehlgeschlagen", "Saving failed"));
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(fail)?;
    }
    let tmp = f.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(s).unwrap()).map_err(fail)?;
    std::fs::rename(&tmp, f).map_err(fail)
}

fn file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json"))
}

pub fn load(app: &tauri::AppHandle) -> Settings {
    file(app).map(|f| read(&f)).unwrap_or_default()
}

pub fn set_ask_other_sites(app: &tauri::AppHandle, ask: bool) -> Result<(), String> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap();
    let f = file(app)?;
    let mut s = read(&f);
    s.ask_other_sites = ask;
    write(&f, &s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_unless_switched_off() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("sub/settings.json");
        assert!(read(&f).ask_other_sites);
        write(&f, &Settings { ask_other_sites: false }).unwrap();
        assert!(!read(&f).ask_other_sites);
        std::fs::write(&f, "{kaputt").unwrap();
        assert!(read(&f).ask_other_sites);
        std::fs::write(&f, "{}").unwrap();
        assert!(read(&f).ask_other_sites);
    }
}
